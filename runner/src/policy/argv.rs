//! Splits a shell command line into its simple commands, each a list of words, for the policy
//! matchers and the policy hook. It never runs or expands anything.
//!
//! Two views:
//!
//! - [`split`] is what an agent's own permission matcher sees: the line split on `;`, `&`, `|`,
//!   `(`, `)` and new lines, with quotes and backslashes read and here-document bodies skipped.
//!   The Claude Code and Codex models of [`super::claude`] and [`super::codex`] use it.
//! - [`commands`] and [`normalize`] are what the policy hook judges (finding S7, review finding
//!   5): [`split`], then each simple command with its wrappers taken off, so a deny rule sees the
//!   program that runs. It drops redirections, leading `NAME=value` words, shell keywords and
//!   `function NAME`; takes a path down to its last part (`/usr/bin/gh` is `gh`); strips the
//!   wrappers (`env`, `sudo`, `xargs`, `timeout`, runners such as `caffeinate` and `chrt`) with their options (short options glued together included, as `sudo -iu
//!   root`); reads the script of a shell's `-c`, of `eval`, `trap`, `watch`, `su -c`, `script`,
//!   `env -S`, of `$(...)`, backticks, process substitutions, `${...}` and `$((...))`, of an
//!   unquoted here-document body, and of a here-document or here-string a shell reads; reads the
//!   command of `find -exec` and of git's program-running options (`rebase --exec`, `bisect
//!   run`, `submodule foreach`, `filter-branch --*-filter`, `difftool --extcmd` and more); and
//!   drops git's global options. Each `git -c <key>=<value>` (and `--config-env=<key>=<var>`)
//!   also yields a command `git -c <key>=<value>`, so a rule on the key sees it.
//!   Programs that run their trailing words past options the hook does not model (`tmux`,
//!   `parallel`, `uv run`, `npx`, ...) have each suffix of those words judged (`RUNNERS`).
//!   A line longer or nested deeper than the lexer reads ([`lex::MAX_LINE`],
//!   [`lex::MAX_NESTING`]), or scripts nested past `MAX_DEPTH`, are refused.
//!
//! The judged line also carries what the hook checks besides the rules ([`Judged`]): the paths
//! the line writes (redirections and writer programs, [`writes`]), the code of inline
//! interpreters (`python -c`, `node -e`, `perl -e`, ...), patch inputs, `cd` folders, and the
//! refusals: a command word the shell decides when it runs (an expansion, a glob, a brace list,
//! unbalanced quotes), a script a shell reads from stdin, and a git setting passed in the
//! environment ([`EXEC_ENV`]). The hook fails closed on each refusal.
//!
//! Known gaps, left to the sandbox, CI on the merge-base build and review: a script read from a
//! file (`sh script.sh`, `python tool.py`), and words a variable decides outside the positions
//! a rule reads.

pub mod lex;
pub mod writes;

pub use lex::{Dyn, Kind, Tok};

/// Nesting depth past which a script is not read further; deeper nesting is refused.
const MAX_DEPTH: usize = 8;

/// The variables the hook reads a path or a `cd` with, from its own environment.
pub const PATH_VARIABLES: &[&str] = &["HOME", "TMPDIR", "XDG_CONFIG_HOME", "OLDPWD", "CDPATH"];

/// The most words the hook judges for one line, wrappers and runners included; past it the
/// line is refused, so a line whose wrappers or runners fan out cannot hang the hook.
const MAX_WORK: usize = 1 << 22;

/// The ID of the refusal of a command the hook cannot judge.
pub const DYNAMIC: &str = "dynamic-command";

/// The ID of the refusal of a git setting passed in the environment.
pub const EXEC_ENV: &str = "git-exec-env";

/// The reason of a [`DYNAMIC`] refusal.
pub const DYNAMIC_REASON: &str = "cannot judge a dynamic command; run it plainly";

/// The programs that run a script given with `-c`.
const SHELLS: &[&str] = &[
    "sh", "bash", "zsh", "dash", "ksh", "fish", "csh", "tcsh", "ash", "mksh", "yash", "posh",
    "rbash", "nu",
];

/// Words that open or join a compound command and run nothing themselves.
const KEYWORDS: &[&str] = &[
    "if", "then", "else", "elif", "fi", "do", "done", "while", "until", "{", "}", "!",
];

/// Command words that hold glob characters but name a builtin.
const BUILTIN_GLOBS: &[&str] = &["[", "[[", "]]"];

/// One simple command as the hook judges it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Command {
    /// The words, the program first.
    pub words: Vec<String>,
    /// How much of each word the shell decides.
    pub dynamic: Vec<Dyn>,
}

impl Command {
    /// The command of `toks`.
    #[must_use]
    pub fn of(toks: &[Tok]) -> Self {
        Self {
            words: toks.iter().map(|tok| tok.text.clone()).collect(),
            dynamic: toks.iter().map(|tok| tok.dynamic).collect(),
        }
    }

    /// A command of literal words.
    #[must_use]
    pub fn literal(words: &[String]) -> Self {
        Self {
            words: words.to_vec(),
            dynamic: vec![Dyn::Static; words.len()],
        }
    }

    /// The words joined by spaces.
    #[must_use]
    pub fn line(&self) -> String {
        self.words.join(" ")
    }
}

/// How far a write reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// The path itself.
    File,
    /// The path and everything under it: a recursive delete, copy or move.
    Tree,
}

/// A path a command writes, as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Write {
    /// The path text, relative to the command's folder unless absolute.
    pub path: String,
    /// How far it reaches.
    pub reach: Reach,
    /// How much of the path the shell decides.
    pub dynamic: Dyn,
    /// Folders git resolves it against (`git -C <dir>`), besides the command's folder.
    pub dirs: Vec<String>,
}

/// A patch a command applies: a file to read, or text it reads on stdin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Patch {
    /// A patch file.
    File(String),
    /// The patch text of a here-document.
    Text(String),
}

/// A refusal: the check ID and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// The check ID.
    pub id: &'static str,
    /// Why.
    pub reason: String,
}

/// A line as the policy hook judges it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Judged {
    /// The simple commands, wrappers off.
    pub commands: Vec<Command>,
    /// The paths the line writes.
    pub writes: Vec<Write>,
    /// The code of inline interpreters and of `sed` and `awk` programs.
    pub code: Vec<String>,
    /// The patches the line applies.
    pub patches: Vec<Patch>,
    /// The folders of each `cd` and `pushd`, in order.
    pub dirs: Vec<String>,
    /// The variables of [`PATH_VARIABLES`] the line may set, export or unset: a path read
    /// with one of them is decided when the line runs (PR 6 review finding S3).
    pub shadowed: Vec<String>,
    /// The words judged so far, against [`MAX_WORK`].
    work: usize,
    /// What the hook cannot judge.
    pub refusals: Vec<Refusal>,
}

impl Judged {
    fn refuse(&mut self, id: &'static str, reason: impl Into<String>) {
        self.refusals.push(Refusal {
            id,
            reason: reason.into(),
        });
    }

    /// The words of each command joined by spaces.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        self.commands.iter().map(Command::line).collect()
    }
}

/// What a command reads on stdin, when the line says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    /// A file an input redirection names.
    File(String),
    /// The text of a here-document or here-string.
    Text(String),
}

/// The raw simple commands of `line`, each a non-empty list of words. Here-document operators
/// and bodies are left out; other redirections stay as words.
#[must_use]
pub fn split(line: &str) -> Vec<Vec<String>> {
    lex::lex(line)
        .commands
        .into_iter()
        .map(|toks| {
            let mut words = Vec::new();
            let mut heredoc = false;
            for tok in toks {
                let skip = (tok.kind == Kind::Redirect && tok.text.contains("<<"))
                    || (heredoc && tok.kind == Kind::Stdin);
                heredoc = tok.kind == Kind::Redirect && tok.text.ends_with("<<");
                if !skip {
                    words.push(tok.text);
                }
            }
            words
        })
        .filter(|words| !words.is_empty())
        .collect()
}

/// The line `line` as the policy hook judges it.
#[must_use]
pub fn commands(line: &str) -> Judged {
    let mut out = Judged::default();
    commands_at(line, 0, &mut out);
    out
}

/// One argv, as Codex may send it, as the policy hook judges it: each word stays one word.
#[must_use]
pub fn normalize(words: &[String]) -> Judged {
    let mut out = Judged::default();
    let toks = words.iter().map(|word| Tok::word(word)).collect();
    normalize_at(toks, 0, &mut out);
    out
}

fn commands_at(line: &str, depth: usize, out: &mut Judged) {
    if depth > MAX_DEPTH {
        out.refuse(DYNAMIC, "cannot judge a script nested this deep");
        return;
    }
    let lexed = lex::lex(line);
    if lexed.oversized {
        out.refuse(
            DYNAMIC,
            "cannot judge a line this long or nested this deep; run it in plainer steps",
        );
        return;
    }
    if lexed.unbalanced {
        out.refuse(
            DYNAMIC,
            "cannot judge a line with an open quote or parenthesis",
        );
    }
    for command in lexed.commands {
        normalize_at(command, depth, out);
    }
    for script in lexed.nested {
        commands_at(&script, depth + 1, out);
    }
}

/// True for a leading `NAME=value` word.
fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        let name = name.strip_suffix('+').unwrap_or(name);
        !name.is_empty()
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !name.starts_with(|c: char| c.is_ascii_digit())
    })
}

/// The last part of a program path.
fn base_name(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

/// The environment variables whose value git or gh runs as a program, with the values that
/// run nothing; an empty list means no value is safe.
const EXEC_VARIABLES: &[(&str, &[&str])] = &[
    ("GIT_PAGER", PAGERS),
    ("PAGER", PAGERS),
    ("GH_PAGER", PAGERS),
    ("GIT_EDITOR", PAGERS),
    ("GIT_SEQUENCE_EDITOR", PAGERS),
    ("EDITOR", PAGERS),
    ("VISUAL", PAGERS),
    ("GH_EDITOR", PAGERS),
    ("GIT_SSH_COMMAND", &[]),
    ("GIT_SSH", &[]),
    ("GIT_EXTERNAL_DIFF", &[]),
    ("GIT_ASKPASS", &[]),
    ("SSH_ASKPASS", &[]),
    ("GIT_PROXY_COMMAND", &[]),
    ("GIT_EXEC_PATH", &[]),
    ("GIT_CONFIG_PARAMETERS", &[]),
    ("GIT_CONFIG_COUNT", &["0"]),
    ("GIT_CONFIG_GLOBAL", &["/dev/null"]),
    ("GIT_CONFIG_SYSTEM", &["/dev/null"]),
    ("GIT_CONFIG", &["/dev/null"]),
    ("BASH_ENV", &[]),
    ("GIT_WORK_TREE", &[]),
    ("GIT_DIR", &[]),
];

/// The values of a pager or editor variable that run nothing past the deny rules.
const PAGERS: &[&str] = &["", "cat", "less", "more", "true", ":"];

/// Records each of [`PATH_VARIABLES`] the word `text` may set: the name alone (`unset HOME`,
/// `read HOME`, `for HOME in`), an assignment of it, a name reference to it (`declare -n
/// x=HOME`) or an assigning expansion (`${HOME:=x}`). A word that only names one may set
/// nothing, which only makes a path read with it dynamic.
fn note_shadowed(text: &str, out: &mut Judged) {
    for name in PATH_VARIABLES {
        let set = text == *name
            || text
                .strip_prefix(name)
                .is_some_and(|rest| rest.starts_with('=') || rest.starts_with("+="))
            || text.ends_with(&format!("={name}"))
            || text.contains(&format!("{{{name}="))
            || text.contains(&format!("{{{name}:="));
        if set && !out.shadowed.iter().any(|have| have == name) {
            out.shadowed.push((*name).to_owned());
        }
    }
}

/// The refusal of the assignment `word`, when it passes a program to git or gh.
fn check_assignment(tok: &Tok, out: &mut Judged) {
    note_shadowed(&tok.text, out);
    let Some((name, value)) = tok.text.split_once('=') else {
        return;
    };
    let name = name.to_ascii_uppercase();
    let keyed = name.starts_with("GIT_CONFIG_KEY_") || name.starts_with("GIT_CONFIG_VALUE_");
    let safe = EXEC_VARIABLES
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, safe)| *safe);
    let Some(safe) = safe.or(keyed.then_some(&[][..])) else {
        return;
    };
    let first = value.split_whitespace().next().unwrap_or_default();
    if tok.dynamic == Dyn::Static && safe.contains(&first) {
        return;
    }
    out.refuse(
        EXEC_ENV,
        format!("`{name}` passes a program or a setting to git past the deny rules"),
    );
}

/// One wrapper taken off a command.
struct Wrapper {
    /// The program.
    name: &'static str,
    /// Its options that take the next word (a short one may be glued to its value).
    with_value: &'static [&'static str],
    /// How many plain words after the options it consumes (the duration of `timeout`).
    plain: usize,
}

/// The options of `sudo` and `doas` that take a value.
const SUDO_VALUES: &[&str] = &[
    "-u",
    "-g",
    "-h",
    "-p",
    "-C",
    "-D",
    "-r",
    "-t",
    "-U",
    "-T",
    "-R",
    "--user",
    "--group",
    "--host",
    "--prompt",
    "--chdir",
    "--chroot",
    "--role",
    "--type",
    "--other-user",
    "--close-from",
    "--command-timeout",
];

/// The options of `env` that take a value.
const ENV_VALUES: &[&str] = &["-u", "--unset", "-C", "--chdir", "-P"];

/// The options of `xargs` that take a value.
const XARGS_VALUES: &[&str] = &[
    "-I",
    "-n",
    "-P",
    "-d",
    "-E",
    "-L",
    "-s",
    "-a",
    "--delimiter",
    "--max-args",
    "--max-lines",
    "--max-procs",
    "--max-chars",
    "--arg-file",
    "--process-slot-var",
];

/// The options of `flock` that take a value.
const FLOCK_VALUES: &[&str] = &[
    "-w",
    "--wait",
    "--timeout",
    "-E",
    "--conflict-exit-code",
    "-c",
    "--command",
];

/// The wrappers taken off a command.
const WRAPPERS: &[Wrapper] = &[
    Wrapper {
        name: "env",
        with_value: ENV_VALUES,
        plain: 0,
    },
    Wrapper {
        name: "command",
        with_value: &[],
        plain: 0,
    },
    Wrapper {
        name: "builtin",
        with_value: &[],
        plain: 0,
    },
    Wrapper {
        name: "time",
        with_value: &["-f", "-o", "--format", "--output"],
        plain: 0,
    },
    Wrapper {
        name: "nohup",
        with_value: &[],
        plain: 0,
    },
    Wrapper {
        name: "setsid",
        with_value: &[],
        plain: 0,
    },
    Wrapper {
        name: "exec",
        with_value: &["-a"],
        plain: 0,
    },
    Wrapper {
        name: "nice",
        with_value: &["-n", "--adjustment"],
        plain: 0,
    },
    Wrapper {
        name: "timeout",
        with_value: &["-s", "--signal", "-k", "--kill-after"],
        plain: 1,
    },
    Wrapper {
        name: "stdbuf",
        with_value: &["-i", "-o", "-e"],
        plain: 0,
    },
    Wrapper {
        name: "sudo",
        with_value: SUDO_VALUES,
        plain: 0,
    },
    Wrapper {
        name: "doas",
        with_value: SUDO_VALUES,
        plain: 0,
    },
    Wrapper {
        name: "xargs",
        with_value: XARGS_VALUES,
        plain: 0,
    },
    Wrapper {
        name: "caffeinate",
        with_value: &["-t", "-w"],
        plain: 0,
    },
    Wrapper {
        name: "arch",
        with_value: &["-arch", "-e", "-d"],
        plain: 0,
    },
    Wrapper {
        name: "chrt",
        with_value: &[
            "-T",
            "-P",
            "-D",
            "--sched-runtime",
            "--sched-period",
            "--sched-deadline",
        ],
        plain: 1,
    },
    Wrapper {
        name: "ionice",
        with_value: &["-c", "-n", "-p", "-P", "-u", "--class", "--classdata"],
        plain: 0,
    },
    Wrapper {
        name: "taskset",
        with_value: &[],
        plain: 1,
    },
    Wrapper {
        name: "busybox",
        with_value: &[],
        plain: 0,
    },
    Wrapper {
        name: "coproc",
        with_value: &[],
        plain: 0,
    },
    Wrapper {
        name: "chroot",
        with_value: &["--userspec", "--groups"],
        plain: 1,
    },
    Wrapper {
        name: "unbuffer",
        with_value: &[],
        plain: 0,
    },
    Wrapper {
        name: "pkexec",
        with_value: &["--user"],
        plain: 0,
    },
    Wrapper {
        name: "flock",
        with_value: FLOCK_VALUES,
        plain: 1,
    },
    Wrapper {
        name: "strace",
        with_value: &[
            "-a",
            "-b",
            "-e",
            "-E",
            "-I",
            "-o",
            "-O",
            "-p",
            "-P",
            "-s",
            "-S",
            "-u",
            "-U",
            "-X",
            "--output",
            "--attach",
            "--env",
            "--user",
            "--trace",
            "--trace-path",
            "--signal",
            "--status",
            "--string-limit",
            "--summary-sort-by",
            "--columns",
            "--detach-on",
        ],
        plain: 0,
    },
    Wrapper {
        name: "ltrace",
        with_value: &[
            "-a",
            "-A",
            "-D",
            "-e",
            "-F",
            "-l",
            "-n",
            "-o",
            "-p",
            "-s",
            "-u",
            "-w",
            "-x",
            "--output",
            "--library",
            "--align",
            "--indent",
            "--config",
        ],
        plain: 0,
    },
    Wrapper {
        name: "sandbox-exec",
        with_value: &["-f", "-n", "-p", "-D"],
        plain: 0,
    },
];

/// How a [`RUNNERS`] program reads the words after it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Runs {
    /// It runs them as a program and its arguments, after options the hook does not model.
    Argv,
    /// It may also run any one of them as a shell script (`tmux new '<script>'`).
    Script,
}

/// Programs that run the words after them, or after one of their subcommands (none listed:
/// any), past options the hook does not model (PR 6 review finding S6). Each suffix of their
/// words that starts at a plain word is judged as a command, so the program is found whatever
/// options sit before it. The list cannot be complete (ruling R-68).
const RUNNERS: &[(&str, &[&str], Runs)] = &[
    ("tmux", &[], Runs::Script),
    ("screen", &[], Runs::Script),
    ("parallel", &[], Runs::Script),
    ("nix-shell", &[], Runs::Script),
    ("hyperfine", &[], Runs::Script),
    ("watchexec", &[], Runs::Script),
    ("entr", &[], Runs::Script),
    ("uv", &["run", "tool"], Runs::Argv),
    ("uvx", &[], Runs::Argv),
    ("npx", &[], Runs::Argv),
    ("pnpx", &[], Runs::Argv),
    ("bunx", &[], Runs::Argv),
    ("npm", &["exec", "x"], Runs::Argv),
    ("pnpm", &["exec", "dlx"], Runs::Argv),
    ("yarn", &["exec", "dlx"], Runs::Argv),
    ("bun", &["x"], Runs::Argv),
    ("pipx", &["run"], Runs::Argv),
    ("poetry", &["run"], Runs::Argv),
    ("pdm", &["run"], Runs::Argv),
    ("hatch", &["run"], Runs::Argv),
    ("rye", &["run"], Runs::Argv),
    ("bundle", &["exec"], Runs::Argv),
    ("mise", &["exec", "x"], Runs::Argv),
    ("direnv", &["exec"], Runs::Argv),
    ("conda", &["run"], Runs::Argv),
    ("nix", &["shell", "develop", "run"], Runs::Argv),
];

/// The tmux commands that type text into a pane, where a shell may run it.
const TMUX_TYPING: &[&str] = &["send-keys", "send", "paste-buffer", "pasteb"];

/// The words that give GNU `parallel` its arguments; without one it reads them from stdin.
const PARALLEL_INPUTS: &[&str] = &[":::", ":::+", "::::", "::::+", "-a", "--arg-file"];

/// Spends `words` of the line's work budget; false, with one refusal, once it is spent.
fn spend(out: &mut Judged, words: usize) -> bool {
    if out.work > MAX_WORK {
        return false;
    }
    out.work += words.max(1);
    if out.work > MAX_WORK {
        out.refuse(
            DYNAMIC,
            "cannot judge a line that takes this much work; run it in plainer steps",
        );
        return false;
    }
    true
}

/// True when the word at `at` of `words` may be the value of the option before it.
fn may_be_value(words: &[Tok], at: usize) -> bool {
    at.checked_sub(1)
        .and_then(|before| words.get(before))
        .is_some_and(|before| {
            before.text.starts_with('-') && before.text != "--" && !before.text.contains('=')
        })
}

/// The indexes of the plain words of `tail` that may be the program a runner runs: each one
/// up to and including the first that cannot be the value of an option.
fn program_candidates(tail: &[Tok]) -> Vec<usize> {
    let mut out = Vec::new();
    for (at, word) in tail.iter().enumerate() {
        if word.text.starts_with('-') {
            continue;
        }
        out.push(at);
        if !may_be_value(tail, at) {
            break;
        }
    }
    out
}

/// The index after the first of `subcommands` in `words`, past the program's options and
/// their values; `None` when another subcommand comes first.
fn subcommand_end(words: &[Tok], subcommands: &[&str]) -> Option<usize> {
    for (at, word) in words.iter().enumerate().skip(1) {
        if word.text.starts_with('-') {
            continue;
        }
        if subcommands.contains(&word.text.as_str()) {
            return Some(at + 1);
        }
        if !may_be_value(words, at) {
            return None;
        }
    }
    None
}

/// The `-c` (`--command`) script of a wrapper whose options taking a value are
/// `with_value`: among its own options, or among the options right after its first plain
/// word (its file), never in the program it wraps.
fn own_command(words: &[Tok], with_value: &[&str]) -> Option<Tok> {
    let mut at = 1;
    let mut file = false;
    while let Some(word) = words.get(at) {
        let text = word.text.as_str();
        if text == "-c" || text == "--command" {
            return words.get(at + 1).cloned();
        }
        if let Some(value) = text.strip_prefix("--command=") {
            return Some(Tok {
                text: value.to_owned(),
                ..word.clone()
            });
        }
        if text == "--" {
            return None;
        }
        if text.starts_with('-') {
            at += if takes_value(text, with_value) { 2 } else { 1 };
            continue;
        }
        if file {
            return None;
        }
        file = true;
        at += 1;
    }
    None
}

/// True for a word of short options glued together, such as `-iu`.
fn is_cluster(word: &str) -> bool {
    word.len() > 2
        && word.starts_with('-')
        && !word.starts_with("--")
        && word[1..].chars().all(|c| c.is_ascii_alphabetic())
}

/// True when the option `word` takes the next word as its value under `with_value`: it is one
/// of them, or a cluster whose last letter is one (`-iu`). A letter before the last that takes
/// a value has the rest of the cluster as its value.
#[must_use]
pub fn takes_value(word: &str, with_value: &[impl AsRef<str>]) -> bool {
    let listed = |name: &str| with_value.iter().any(|item| item.as_ref() == name);
    if listed(word) {
        return true;
    }
    if !is_cluster(word) {
        return false;
    }
    let letters: Vec<char> = word[1..].chars().collect();
    for (index, letter) in letters.iter().enumerate() {
        if listed(&format!("-{letter}")) {
            return index + 1 == letters.len();
        }
    }
    false
}

/// How many words of `words` (the program first) `wrapper` takes: the program, its options
/// (`--` ends them) and its plain words.
fn wrapper_length(words: &[Tok], wrapper: &Wrapper) -> usize {
    let mut at = 1;
    while let Some(word) = words.get(at) {
        let text = word.text.as_str();
        if text == "--" {
            at += 1;
            break;
        }
        if !text.starts_with('-') || text == "-" {
            break;
        }
        at += if takes_value(text, wrapper.with_value) {
            2
        } else {
            1
        };
    }
    (at + wrapper.plain).min(words.len())
}

/// `words` after `env -S <text>` (also `-S<text>`, `--split-string[=]<text>`): the split text,
/// then the rest, when the command has one.
fn env_split_string(words: &[Tok]) -> Option<Vec<Tok>> {
    let mut at = 1;
    while let Some(word) = words.get(at) {
        let text = word.text.as_str();
        let (script, dynamic, rest) = if text == "-S" || text == "--split-string" {
            let value = words.get(at + 1)?;
            (value.text.clone(), value.dynamic, at + 2)
        } else if let Some(value) = text.strip_prefix("--split-string=") {
            (value.to_owned(), word.dynamic, at + 1)
        } else if let Some(value) = text.strip_prefix("-S") {
            (value.to_owned(), word.dynamic, at + 1)
        } else if text.starts_with('-') {
            at += if takes_value(text, ENV_VALUES) { 2 } else { 1 };
            continue;
        } else {
            return None;
        };
        // A split string the shell decides may hold any command: its program is refused.
        let mut out: Vec<Tok> = if dynamic == Dyn::Static {
            lex::lex(&script)
                .commands
                .into_iter()
                .next()
                .unwrap_or_default()
        } else {
            vec![Tok {
                text: script,
                dynamic: Dyn::Bare,
                kind: Kind::Word,
            }]
        };
        out.extend(words.iter().skip(rest).cloned());
        return Some(out);
    }
    None
}

/// The replace string of an `xargs` command, when it has one.
fn xargs_replace(words: &[Tok]) -> Option<String> {
    for (at, word) in words.iter().enumerate().skip(1) {
        let text = word.text.as_str();
        if !text.starts_with('-') {
            return None;
        }
        if text == "-I" {
            return words.get(at + 1).map(|value| value.text.clone());
        }
        if let Some(value) = text
            .strip_prefix("-I")
            .or_else(|| text.strip_prefix("--replace="))
        {
            return Some(value.to_owned());
        }
        if text == "-i" || text == "--replace" {
            return Some("{}".to_owned());
        }
    }
    None
}

/// Takes `xargs` and its options off `words`: a word holding the replace string is decided by
/// the input, and with no replace string the input is appended as words of its own.
fn strip_xargs(words: &mut Vec<Tok>, length: usize) {
    let replace = xargs_replace(words);
    words.drain(..length);
    match replace {
        Some(replace) if !replace.is_empty() => {
            for word in words.iter_mut() {
                if word.text.contains(&replace) {
                    word.dynamic = word.dynamic.max(Dyn::Quoted);
                }
            }
        }
        _ => words.push(Tok {
            text: "{xargs input}".to_owned(),
            dynamic: Dyn::Bare,
            kind: Kind::Word,
        }),
    }
}

/// The judged commands of one simple command, from its tokens.
fn normalize_at(toks: Vec<Tok>, depth: usize, out: &mut Judged) {
    for tok in toks.iter().filter(|tok| tok.kind != Kind::Stdin) {
        note_shadowed(&tok.text, out);
    }
    let mut stdin = None;
    let mut words = Vec::new();
    for tok in toks {
        match tok.kind {
            Kind::Word => words.push(tok),
            Kind::Write => out.writes.push(Write {
                path: tok.text,
                reach: Reach::File,
                dynamic: tok.dynamic,
                dirs: Vec::new(),
            }),
            Kind::Read => stdin = Some(Input::File(tok.text)),
            Kind::Stdin => stdin = Some(Input::Text(tok.text)),
            Kind::Redirect => {}
        }
    }
    strip(words, stdin.as_ref(), depth, out);
}

/// Takes the leading assignments, keywords and wrappers off `words`, then judges the rest.
fn strip(mut words: Vec<Tok>, stdin: Option<&Input>, depth: usize, out: &mut Judged) {
    if depth > MAX_DEPTH {
        out.refuse(DYNAMIC, "cannot judge a command nested this deep");
        return;
    }
    loop {
        if !spend(out, words.len()) {
            return;
        }
        let start = words
            .iter()
            .position(|word| !is_assignment(&word.text) && !KEYWORDS.contains(&word.text.as_str()))
            .unwrap_or(words.len());
        for word in &words[..start] {
            check_assignment(word, out);
        }
        words.drain(..start);
        if words.first().is_some_and(|word| word.text == "function") {
            words.drain(..2.min(words.len()));
            continue;
        }
        let Some(first) = words.first_mut() else {
            return;
        };
        if first.dynamic != Dyn::Static && !BUILTIN_GLOBS.contains(&first.text.as_str()) {
            out.refuse(DYNAMIC, DYNAMIC_REASON);
            out.commands.push(Command::of(&words));
            return;
        }
        let base = base_name(&first.text).to_owned();
        first.text.clone_from(&base);
        let program = base.to_ascii_lowercase();
        if program == "env"
            && let Some(split) = env_split_string(&words)
        {
            words = split;
            continue;
        }
        if program == "flock"
            && let Some(script) = own_command(&words, FLOCK_VALUES)
        {
            return script_word(&script, depth, out);
        }
        let Some(wrapper) = WRAPPERS.iter().find(|wrapper| wrapper.name == program) else {
            return judged(&program, words, stdin, depth, out);
        };
        let length = wrapper_length(&words, wrapper);
        if program == "xargs" {
            strip_xargs(&mut words, length);
        } else {
            words.drain(..length);
        }
        if program == "coproc" && words.get(1).is_some_and(|word| word.text == "{") {
            words.drain(..1);
        }
    }
}

/// The programs whose arguments are assignments.
const DECLARERS: &[&str] = &["export", "declare", "typeset", "readonly", "local"];

/// Judges the words a [`RUNNERS`] program runs; false when `program` is none of them, or runs
/// nothing with this subcommand.
fn runner(program: &str, words: &[Tok], depth: usize, out: &mut Judged) -> bool {
    let Some((_, subcommands, runs)) = RUNNERS.iter().find(|(name, _, _)| *name == program) else {
        return false;
    };
    let start = if subcommands.is_empty() {
        1
    } else if let Some(end) = subcommand_end(words, subcommands) {
        end
    } else {
        return false;
    };
    let tail = &words[start..];
    let typing = program == "tmux"
        && tail
            .iter()
            .any(|word| TMUX_TYPING.contains(&word.text.as_str()));
    let unfed = program == "parallel"
        && !tail.iter().any(|word| {
            PARALLEL_INPUTS.contains(&word.text.as_str()) || word.text.starts_with("--arg-file=")
        });
    if typing || unfed {
        out.refuse(
            DYNAMIC,
            format!("cannot judge the commands `{program}` takes from its input or types"),
        );
        return true;
    }
    // A script runner may run any plain word, as a script or as the start of a command
    // (tmux chains commands); another runs the first plain word no option takes.
    let candidates: Vec<usize> = if *runs == Runs::Script {
        (0..tail.len())
            .filter(|at| !tail[*at].text.starts_with('-'))
            .collect()
    } else {
        program_candidates(tail)
    };
    for at in candidates {
        let word = &tail[at];
        if *runs == Runs::Script {
            script_word(word, depth, out);
        } else if word.dynamic != Dyn::Static {
            out.refuse(DYNAMIC, DYNAMIC_REASON);
        }
        if word.dynamic == Dyn::Static {
            strip(tail[at..].to_vec(), None, depth + 1, out);
        }
    }
    true
}

/// Judges a simple command whose wrappers are off.
fn judged(program: &str, words: Vec<Tok>, stdin: Option<&Input>, depth: usize, out: &mut Judged) {
    if runner(program, &words, depth, out) {
        out.commands.push(Command::of(&words));
        return;
    }
    match program {
        "eval" => return script_word(&joined(&words[1..]), depth, out),
        "watch" => {
            let length = wrapper_length(&words, &WATCH);
            return script_word(&joined(&words[length..]), depth, out);
        }
        "trap" => {
            if let Some(action) = words
                .iter()
                .skip(1)
                .find(|word| !word.text.starts_with('-'))
            {
                script_word(action, depth, out);
            }
        }
        "script" => return script_command(&words, depth, out),
        "su" | "runuser" => {
            if let Some(found) = option_value(&words, &["-c", "--command"]) {
                script_word(&found, depth, out);
            }
        }
        "find" => find_exec(&words, depth, out),
        "git" => return git(words, stdin, depth, out),
        "cd" | "pushd" => {
            let target = words
                .iter()
                .skip(1)
                .find(|word| !word.text.starts_with('-') || word.text == "-");
            out.dirs
                .push(target.map_or_else(|| "~".to_owned(), |word| word.text.clone()));
        }
        shell if SHELLS.contains(&shell) => return shell_command(&words, stdin, depth, out),
        declarer if DECLARERS.contains(&declarer) => {
            for word in words.iter().skip(1) {
                check_assignment(word, out);
            }
        }
        _ => {}
    }
    writes::of(program, &words, stdin, out);
    if let Some(code) = writes::interpreter_code(program, &words, stdin_text(stdin)) {
        match code {
            writes::Code::Text(texts) => out.code.extend(texts),
            writes::Code::Stdin => out.refuse(
                DYNAMIC,
                "cannot judge a script an interpreter reads from stdin; pass it with -c or -e",
            ),
        }
    }
    out.commands.push(Command::of(&words));
}

/// The text of a here-document or here-string on stdin.
fn stdin_text(stdin: Option<&Input>) -> Option<&str> {
    match stdin {
        Some(Input::Text(text)) => Some(text),
        Some(Input::File(_)) | None => None,
    }
}

/// `watch` with its options.
const WATCH: Wrapper = Wrapper {
    name: "watch",
    with_value: &["-n", "--interval", "-q", "--equexit", "--errexit"],
    plain: 0,
};

/// The value of the first of `names` in `words`, as the next word or glued with `=`.
fn option_value(words: &[Tok], names: &[&str]) -> Option<Tok> {
    words.iter().enumerate().find_map(|(at, word)| {
        names.iter().find_map(|name| {
            if word.text == *name {
                words.get(at + 1).cloned()
            } else {
                word.text
                    .strip_prefix(&format!("{name}="))
                    .map(|value| Tok {
                        text: value.to_owned(),
                        ..word.clone()
                    })
            }
        })
    })
}

/// `words` as one word: their texts joined by spaces, as dynamic as the most dynamic of them.
fn joined(words: &[Tok]) -> Tok {
    Tok {
        text: words
            .iter()
            .map(|word| word.text.as_str())
            .collect::<Vec<_>>()
            .join(" "),
        dynamic: words
            .iter()
            .map(|word| word.dynamic)
            .max()
            .unwrap_or_default(),
        kind: Kind::Word,
    }
}

/// Judges the script a program reads from the word `script` (PR 6 review finding S2): a word
/// the shell, `xargs` or `find` decides may hold any script, so it is refused.
fn script_word(script: &Tok, depth: usize, out: &mut Judged) {
    if script.dynamic != Dyn::Static {
        out.refuse(
            DYNAMIC,
            "cannot judge a script the shell decides when it runs; pass it as literal text",
        );
        return;
    }
    commands_at(&script.text, depth + 1, out);
}

/// `script`: GNU reads `-c <command>` among its options; BSD runs the words after its output
/// file. Both are judged, and a `-c` of the program BSD runs is that program's own.
fn script_command(words: &[Tok], depth: usize, out: &mut Judged) {
    let options = Wrapper {
        name: "script",
        with_value: &[
            "-t",
            "-T",
            "-F",
            "-E",
            "-I",
            "-O",
            "-B",
            "-c",
            "--command",
            "--log-in",
            "--log-out",
        ],
        plain: 1,
    };
    if let Some(found) = own_command(words, options.with_value) {
        script_word(&found, depth, out);
    }
    let length = wrapper_length(words, &options);
    strip(words[length..].to_vec(), None, depth + 1, out);
}

/// A shell: its `-c` script, else the here-document or here-string it reads; a shell that reads
/// a pipe is refused, one that runs a script file is left to review.
fn shell_command(words: &[Tok], stdin: Option<&Input>, depth: usize, out: &mut Judged) {
    if let Some(script) = shell_script(words) {
        return script_word(script, depth, out);
    }
    let file = words
        .iter()
        .skip(1)
        .any(|word| !word.text.starts_with('-') && !word.text.starts_with('+'));
    let version = words
        .iter()
        .any(|word| matches!(word.text.as_str(), "--version" | "--help"));
    match stdin {
        _ if file || version => out.commands.push(Command::of(words)),
        Some(Input::Text(text)) => commands_at(text, depth + 1, out),
        Some(Input::File(_)) => out.commands.push(Command::of(words)),
        None => out.refuse(
            DYNAMIC,
            "cannot judge a script a shell reads from stdin; pass it with -c",
        ),
    }
}

/// The script of `<shell> [options] -c <script>`: an option word holding `c` takes the next
/// word that is not an option.
fn shell_script(words: &[Tok]) -> Option<&Tok> {
    let mut wants_script = false;
    let mut at = 1;
    while let Some(word) = words.get(at) {
        let text = word.text.as_str();
        at += 1;
        if matches!(text, "-o" | "+o" | "--rcfile" | "--init-file") {
            at += 1;
            continue;
        }
        if text.starts_with('-') && !text.starts_with("--") {
            wants_script |= text[1..].contains('c');
            continue;
        }
        if text.starts_with("--") {
            continue;
        }
        return wants_script.then_some(word);
    }
    None
}

/// The commands of each `-exec`, `-execdir`, `-ok` and `-okdir` of a `find` command. A `{}` is
/// decided by the files found.
fn find_exec(words: &[Tok], depth: usize, out: &mut Judged) {
    let mut at = 0;
    while let Some(word) = words.get(at) {
        at += 1;
        if matches!(word.text.as_str(), "-exec" | "-execdir" | "-ok" | "-okdir") {
            let rest = &words[at..];
            let end = rest
                .iter()
                .position(|item| item.text == ";" || item.text == "+")
                .unwrap_or(rest.len());
            let mut command = rest[..end].to_vec();
            for item in &mut command {
                if item.text.contains("{}") {
                    item.dynamic = item.dynamic.max(Dyn::Quoted);
                }
            }
            strip(command, None, depth + 1, out);
            at += end;
        }
    }
}

/// Git's global options that take the next word as their value.
pub const GIT_VALUE_OPTIONS: &[&str] = &[
    "-C",
    "--git-dir",
    "--work-tree",
    "--namespace",
    "--super-prefix",
    "--exec-path",
    "--list-cmds",
    "--attr-source",
];

/// The options of git subcommands whose value git runs as a command, by subcommand.
const GIT_PROGRAM_OPTIONS: &[(&str, &[&str])] = &[
    ("rebase", &["-x", "--exec"]),
    ("difftool", &["-x", "--extcmd"]),
    ("mergetool", &["--tool"]),
    ("grep", &["-O", "--open-files-in-pager"]),
    (
        "send-email",
        &["--to-cmd", "--cc-cmd", "--header-cmd", "--sendmail-cmd"],
    ),
    (
        "filter-branch",
        &[
            "--env-filter",
            "--tree-filter",
            "--index-filter",
            "--parent-filter",
            "--msg-filter",
            "--commit-filter",
            "--tag-name-filter",
        ],
    ),
    ("fetch", &["--upload-pack"]),
    ("pull", &["--upload-pack"]),
    ("clone", &["-u", "--upload-pack"]),
    ("ls-remote", &["--upload-pack"]),
    ("push", &["--receive-pack", "--exec"]),
    ("archive", &["--exec"]),
];

/// The scripts a git subcommand `sub` (its words after the subcommand name in `rest`) runs.
fn git_scripts(sub: &str, rest: &[Tok]) -> Vec<Tok> {
    match sub {
        "bisect" if rest.first().is_some_and(|word| word.text == "run") => {
            return vec![joined(&rest[1..])];
        }
        "submodule" if rest.first().is_some_and(|word| word.text == "foreach") => {
            let start = rest
                .iter()
                .skip(1)
                .position(|word| !word.text.starts_with('-'))
                .map_or(rest.len(), |offset| offset + 1);
            return vec![joined(&rest[start..])];
        }
        _ => {}
    }
    let Some((_, options)) = GIT_PROGRAM_OPTIONS.iter().find(|(name, _)| *name == sub) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (at, word) in rest.iter().enumerate() {
        for option in *options {
            let glued = |value: &str| Tok {
                text: value.to_owned(),
                ..word.clone()
            };
            if word.text == *option {
                out.extend(rest.get(at + 1).cloned());
            } else if let Some(value) = word.text.strip_prefix(&format!("{option}=")) {
                out.push(glued(value));
            } else if option.len() == 2
                && let Some(value) = word.text.strip_prefix(option).filter(|v| !v.is_empty())
            {
                out.push(glued(value));
            }
        }
    }
    out
}

/// A git command without its global options, after one `git -c <setting>` command per
/// setting; the scripts its subcommand runs are judged too.
fn git(words: Vec<Tok>, stdin: Option<&Input>, depth: usize, out: &mut Judged) {
    let mut settings = Vec::new();
    let mut dirs = Vec::new();
    // The folder the `-C` options lead to, and the work tree (PR 6 review finding S4).
    let mut place: Option<String> = None;
    let mut work_tree: Option<String> = None;
    let mut at = 1;
    while let Some(word) = words.get(at) {
        let text = word.text.as_str();
        if text == "--work-tree" {
            work_tree = words.get(at + 1).map(|dir| dir.text.clone());
            at += 2;
        } else if let Some(value) = text.strip_prefix("--work-tree=") {
            work_tree = Some(value.to_owned());
            at += 1;
        } else if text == "-c" {
            settings.extend(words.get(at + 1).cloned());
            at += 2;
        } else if text == "--config-env" {
            settings.extend(words.get(at + 1).map(config_env_key));
            at += 2;
        } else if let Some(value) = text.strip_prefix("--config-env=") {
            settings.push(config_env_key(&Tok::word(value)));
            at += 1;
        } else if let Some(value) = text.strip_prefix("-c").filter(|value| !value.is_empty()) {
            settings.push(Tok::word(value));
            at += 1;
        } else if text == "-C" {
            if let Some(dir) = words.get(at + 1) {
                let joined = under(place.as_deref(), &dir.text);
                dirs.push(joined.clone());
                place = Some(joined);
            }
            at += 2;
        } else if GIT_VALUE_OPTIONS.contains(&text) {
            at += 2;
        } else if text.starts_with('-') {
            at += 1;
        } else {
            break;
        }
    }
    for setting in &settings {
        let text = setting.text.as_str();
        let (key, value) = text.split_once('=').unwrap_or((text, "$VALUE"));
        if key.eq_ignore_ascii_case("core.worktree") {
            // A value from `--config-env` names a variable: the shell decides the folder.
            work_tree = Some(value.to_owned());
        }
    }
    if let Some(work_tree) = work_tree {
        dirs.push(under(place.as_deref(), &work_tree));
    }
    for setting in settings {
        out.commands
            .push(Command::of(&[Tok::word("git"), Tok::word("-c"), setting]));
    }
    let mut command = vec![Tok::word("git")];
    command.extend(words.into_iter().skip(at));
    if let Some(sub) = command.get(1).map(|word| word.text.to_ascii_lowercase()) {
        for script in git_scripts(&sub, &command[2..]) {
            script_word(&script, depth, out);
        }
        writes::git(&sub, &command[2..], &dirs, stdin, out);
    }
    out.commands.push(Command::of(&command));
}

/// The folder `dir` read from `base` (the command's folder when `None`).
fn under(base: Option<&str>, dir: &str) -> String {
    match base {
        Some(base) if !dir.starts_with(['/', '~', '$']) => format!("{base}/{dir}"),
        _ => dir.to_owned(),
    }
}

/// The key of a `--config-env=<key>=<variable>` value.
fn config_env_key(value: &Tok) -> Tok {
    let text = value.text.as_str();
    Tok::word(text.rsplit_once('=').map_or(text, |(key, _)| key))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(found: Vec<Vec<String>>) -> Vec<String> {
        found.into_iter().map(|command| command.join(" ")).collect()
    }

    #[test]
    fn split_reads_operators_quotes_and_heredocs() {
        assert_eq!(
            show(split(
                "cd a && GH_HOST=x gh api -X 'POST' \"repos/o/r\" | jq .; git -C ../w push"
            )),
            [
                "cd a",
                "GH_HOST=x gh api -X POST repos/o/r",
                "jq .",
                "git -C ../w push"
            ]
        );
        assert_eq!(
            show(split("git commit -m 'fix: a; b'")),
            ["git commit -m fix: a; b"]
        );
        assert_eq!(
            show(split("cat <<-'EOF' > f\n\tgit push -f\n\tEOF\nls")),
            ["cat > f", "ls"]
        );
        assert_eq!(split("  # only a comment"), Vec::<Vec<String>>::new());
    }

    #[test]
    fn commands_take_off_wrappers_and_read_nested_scripts() {
        assert_eq!(
            commands("cd a && GH_HOST=x gh api -X 'POST' \"repos/o/r\" | jq .; git -C ../w push")
                .lines(),
            ["cd a", "gh api -X POST repos/o/r", "jq .", "git push"]
        );
        assert_eq!(
            commands("sudo -u me env -i A=1 /usr/bin/timeout 5 bash -lc 'x && y'").lines(),
            ["x", "y"]
        );
        assert_eq!(
            commands("git -c a.b=1 --no-pager -C d log").lines(),
            ["git -c a.b=1", "git log"]
        );
        assert_eq!(
            commands("echo \"$(date)\" `id`").lines(),
            ["echo date id", "date", "id"]
        );
    }

    #[test]
    fn redirections_leave_the_words_and_become_writes() {
        let judged = commands(">/dev/null gh release create v1 2>&1 >> out.log");
        assert_eq!(judged.lines(), ["gh release create v1"]);
        let paths: Vec<&str> = judged.writes.iter().map(|w| w.path.as_str()).collect();
        assert_eq!(paths, ["/dev/null", "out.log"]);
    }

    #[test]
    fn short_options_glued_together_take_their_value() {
        assert!(takes_value("-iu", SUDO_VALUES));
        assert!(!takes_value("-ui", SUDO_VALUES));
        assert!(!takes_value("-i", SUDO_VALUES));
        assert!(takes_value("--user", SUDO_VALUES));
    }
}
