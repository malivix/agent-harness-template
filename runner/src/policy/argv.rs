//! Splits a shell command line into its simple commands, each a list of words, for the policy
//! matchers and the policy hook. It never runs or expands anything.
//!
//! Two views:
//!
//! - [`split`] is what an agent's own permission matcher sees: the line split on `;`, `&`, `|`,
//!   `(`, `)` and new lines, with quotes and backslashes read and here-document bodies skipped.
//!   The Claude Code and Codex models of [`super::claude`] and [`super::codex`] use it.
//! - [`commands`] and [`normalize`] are what the policy hook judges (finding S7): [`split`],
//!   then each simple command with its wrappers taken off, so a deny rule sees the program that
//!   runs. It drops leading `NAME=value` words and shell keywords; takes a path down to its
//!   last part (`/usr/bin/gh` is `gh`); strips `env`, `command`, `builtin`, `exec`, `nice`,
//!   `nohup`, `time`, `timeout`, `stdbuf`, `sudo`, `doas` and `xargs` with their options; reads
//!   the script of `sh|bash|zsh|dash|ksh|fish -c`, of `eval`, of `$(...)` and of backticks as
//!   more commands; reads the command of `find -exec`; and drops git's global options. Each
//!   `git -c <key>=<value>` (and `--config-env=<key>=<var>`) also yields a command
//!   `git -c <key>=<value>`, so a rule on the key sees it.
//!
//! Known gaps, left to the sandbox and review: a script read from a file or from stdin
//! (`sh script.sh`, `... | sh`, `sh <<EOF`), and a command built from variables.

/// Nesting depth past which a script is not read further.
const MAX_DEPTH: usize = 8;

/// The programs that run a script given with `-c`.
const SHELLS: &[&str] = &["sh", "bash", "zsh", "dash", "ksh", "fish"];

/// Words that open or join a compound command and run nothing themselves.
const KEYWORDS: &[&str] = &[
    "if", "then", "else", "elif", "fi", "do", "done", "while", "until", "{", "}", "!",
];

/// The raw simple commands of `line`, each a non-empty list of words.
#[must_use]
pub fn split(line: &str) -> Vec<Vec<String>> {
    lex(line).commands
}

/// The normalized simple commands of `line` that the policy hook judges.
#[must_use]
pub fn commands(line: &str) -> Vec<Vec<String>> {
    commands_at(line, 0)
}

/// The normalized simple commands of one argv, as Codex may send it.
#[must_use]
pub fn normalize(words: &[String]) -> Vec<Vec<String>> {
    normalize_at(words.to_vec(), 0)
}

fn commands_at(line: &str, depth: usize) -> Vec<Vec<String>> {
    let lexed = lex(line);
    let mut out = Vec::new();
    for command in lexed.commands {
        out.extend(normalize_at(command, depth));
    }
    if depth < MAX_DEPTH {
        for script in lexed.nested {
            out.extend(commands_at(&script, depth + 1));
        }
    }
    out
}

/// What [`lex`] found: the simple commands, and the scripts of `$(...)` and backticks.
#[derive(Default)]
struct Lexed {
    commands: Vec<Vec<String>>,
    nested: Vec<String>,
}

/// The word being built, and the command it joins.
#[derive(Default)]
struct Builder {
    commands: Vec<Vec<String>>,
    words: Vec<String>,
    word: String,
    started: bool,
}

impl Builder {
    fn end_word(&mut self) {
        if self.started {
            self.words.push(std::mem::take(&mut self.word));
            self.started = false;
        }
    }

    fn end_command(&mut self) {
        self.end_word();
        let words = std::mem::take(&mut self.words);
        if !words.is_empty() {
            self.commands.push(words);
        }
    }

    fn push(&mut self, c: char) {
        self.started = true;
        self.word.push(c);
    }
}

/// The text after `$(` at `chars[start..]` up to its closing `)`, counting parentheses, and the
/// index after it. Quotes are not read, so a stray `)` ends the script early rather than
/// swallowing the rest of the line.
fn capture_parens(chars: &[char], start: usize) -> (String, usize) {
    let mut depth = 1;
    let mut at = start;
    let mut text = String::new();
    while let Some(&c) = chars.get(at) {
        at += 1;
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return (text, at);
                }
            }
            _ => {}
        }
        text.push(c);
    }
    (text, at)
}

/// The text after a backtick at `chars[start..]` up to the next backtick, and the index after it.
fn capture_backtick(chars: &[char], start: usize) -> (String, usize) {
    let mut at = start;
    let mut text = String::new();
    while let Some(&c) = chars.get(at) {
        at += 1;
        if c == '`' {
            return (text, at);
        }
        text.push(c);
    }
    (text, at)
}

/// Reads the delimiter of a here-document after `<<` at `chars[start..]`: an optional `-`,
/// blanks, then one word whose quotes are dropped. Returns the delimiter, whether tabs are
/// stripped, and the index after it.
fn heredoc_delimiter(chars: &[char], start: usize) -> (String, bool, usize) {
    let mut at = start;
    let strip = chars.get(at) == Some(&'-');
    if strip {
        at += 1;
    }
    while chars.get(at).is_some_and(|c| *c == ' ' || *c == '\t') {
        at += 1;
    }
    let mut delimiter = String::new();
    while let Some(&c) = chars.get(at) {
        if c.is_whitespace() || matches!(c, ';' | '&' | '|' | '(' | ')' | '<' | '>') {
            break;
        }
        if c != '\'' && c != '"' && c != '\\' {
            delimiter.push(c);
        }
        at += 1;
    }
    (delimiter, strip, at)
}

/// The index after the lines of the pending here-documents, which start at `chars[start..]`.
fn skip_heredocs(chars: &[char], start: usize, pending: &[(String, bool)]) -> usize {
    let mut at = start;
    for (delimiter, strip) in pending {
        loop {
            if at >= chars.len() {
                return at;
            }
            let end = chars[at..]
                .iter()
                .position(|c| *c == '\n')
                .map_or(chars.len(), |offset| at + offset);
            let line: String = chars[at..end].iter().collect();
            at = (end + 1).min(chars.len());
            let line = if *strip {
                line.trim_start_matches('\t')
            } else {
                line.as_str()
            };
            if line.trim_end() == delimiter {
                break;
            }
        }
    }
    at
}

/// Reads a double-quoted word from `chars[at..]` into `build`, collecting its `$(...)` and
/// backtick scripts into `nested`. Returns the index after the closing quote.
fn read_double(
    chars: &[char],
    start: usize,
    build: &mut Builder,
    nested: &mut Vec<String>,
) -> usize {
    let mut at = start;
    build.started = true;
    while let Some(&next) = chars.get(at) {
        at += 1;
        let (script, after) = match next {
            '"' => return at,
            '\\' => {
                build.word.extend(chars.get(at));
                at = (at + 1).min(chars.len());
                continue;
            }
            '$' if chars.get(at) == Some(&'(') => capture_parens(chars, at + 1),
            '`' => capture_backtick(chars, at),
            other => {
                build.word.push(other);
                continue;
            }
        };
        build.word.push_str(&script);
        nested.push(script);
        at = after;
    }
    at
}

/// The index of the next `stop` at or after `at`, or the end.
fn find_from(chars: &[char], at: usize, stop: char) -> usize {
    chars
        .get(at..)
        .and_then(|rest| rest.iter().position(|next| *next == stop))
        .map_or(chars.len(), |offset| at + offset)
}

/// Splits `line` into simple commands and collects the scripts nested in it.
fn lex(line: &str) -> Lexed {
    let chars: Vec<char> = line.chars().collect();
    let mut nested = Vec::new();
    let mut build = Builder::default();
    let mut pending: Vec<(String, bool)> = Vec::new();
    let mut at = 0;
    while let Some(&c) = chars.get(at) {
        at += 1;
        let (script, after) = match c {
            '\'' => {
                let end = find_from(&chars, at, '\'');
                build.started = true;
                build.word.extend(chars.get(at..end).unwrap_or_default());
                at = (end + 1).min(chars.len());
                continue;
            }
            '"' => {
                at = read_double(&chars, at, &mut build, &mut nested);
                continue;
            }
            '$' if chars.get(at) == Some(&'(') => capture_parens(&chars, at + 1),
            '`' => capture_backtick(&chars, at),
            '\\' => {
                if let Some(&escaped) = chars.get(at).filter(|next| **next != '\n') {
                    build.push(escaped);
                }
                at = (at + 1).min(chars.len());
                continue;
            }
            // `<<<` is a here-string: the next word is data on the same line.
            '<' if chars.get(at) == Some(&'<') && chars.get(at + 1) == Some(&'<') => {
                build.end_word();
                at += 2;
                continue;
            }
            '<' if chars.get(at) == Some(&'<') => {
                build.end_word();
                let (delimiter, strip, next) = heredoc_delimiter(&chars, at + 1);
                if !delimiter.is_empty() {
                    pending.push((delimiter, strip));
                }
                at = next;
                continue;
            }
            '#' if !build.started => {
                at = find_from(&chars, at, '\n');
                continue;
            }
            '\n' => {
                build.end_command();
                at = skip_heredocs(&chars, at, &std::mem::take(&mut pending));
                continue;
            }
            ';' | '&' | '|' | '(' | ')' => {
                build.end_command();
                continue;
            }
            blank if blank.is_whitespace() => {
                build.end_word();
                continue;
            }
            other => {
                build.push(other);
                continue;
            }
        };
        build.started = true;
        build.word.push_str(&script);
        nested.push(script);
        at = after;
    }
    build.end_command();
    Lexed {
        commands: build.commands,
        nested,
    }
}

/// True for a leading `NAME=value` word.
fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !name.starts_with(|c: char| c.is_ascii_digit())
    })
}

/// The last part of a program path.
fn base_name(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

/// The options of `sudo` and `doas` that take a value.
const SUDO_VALUES: &[&str] = &[
    "-u", "-g", "-h", "-p", "-C", "-D", "-r", "-t", "-U", "-T", "--user", "--group", "--host",
    "--prompt", "--chdir",
];

/// One wrapper taken off a command.
struct Wrapper {
    /// The program.
    name: &'static str,
    /// Its options that take the next word.
    with_value: &'static [&'static str],
    /// How many plain words after the options it consumes (the duration of `timeout`).
    plain: usize,
}

/// The wrappers taken off a command.
const WRAPPERS: &[Wrapper] = &[
    Wrapper {
        name: "env",
        with_value: &["-u", "--unset", "-C", "--chdir"],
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
        with_value: &[
            "-I",
            "-n",
            "-P",
            "-d",
            "-E",
            "-L",
            "-s",
            "-a",
            "--delimiter",
        ],
        plain: 0,
    },
];

/// How many words of `words` (the program first) `wrapper` takes: the program, its options
/// (any `-` word not in `with_value` is a flag; `--` ends them) and its plain words.
fn wrapper_length(words: &[String], wrapper: &Wrapper) -> usize {
    let mut at = 1;
    while let Some(word) = words.get(at) {
        if word == "--" {
            at += 1;
            break;
        }
        if !word.starts_with('-') {
            break;
        }
        at += if wrapper.with_value.contains(&word.as_str()) {
            2
        } else {
            1
        };
    }
    (at + wrapper.plain).min(words.len())
}

/// `words` after `env -S <text>`: the split text, then the rest, when the command has one.
fn env_split_string(words: &[String]) -> Option<Vec<String>> {
    let at = words
        .iter()
        .position(|word| word == "-S" || word == "--split-string")?;
    let script = words.get(at + 1)?;
    let mut out: Vec<String> = script.split_whitespace().map(str::to_owned).collect();
    out.extend(words.iter().skip(at + 2).cloned());
    Some(out)
}

/// The judged commands of one simple command.
fn normalize_at(words: Vec<String>, depth: usize) -> Vec<Vec<String>> {
    let mut words = words;
    loop {
        let start = words
            .iter()
            .position(|word| !is_assignment(word) && !KEYWORDS.contains(&word.as_str()))
            .unwrap_or(words.len());
        words.drain(..start);
        let Some(first) = words.first_mut() else {
            return Vec::new();
        };
        let base = base_name(first).to_owned();
        first.clone_from(&base);
        let program = base.to_ascii_lowercase();
        if program == "env"
            && let Some(split) = env_split_string(&words)
        {
            words = split;
            continue;
        }
        if let Some(wrapper) = WRAPPERS.iter().find(|wrapper| wrapper.name == program) {
            let length = wrapper_length(&words, wrapper);
            words.drain(..length);
            continue;
        }
        return judged(&program, words, depth);
    }
}

/// The judged commands of a simple command whose wrappers are off.
fn judged(program: &str, words: Vec<String>, depth: usize) -> Vec<Vec<String>> {
    let deeper = depth < MAX_DEPTH;
    match program {
        "eval" if deeper => commands_at(&words.get(1..).unwrap_or_default().join(" "), depth + 1),
        "find" => {
            let mut out = find_exec(&words, depth);
            out.push(words);
            out
        }
        "git" => git(words),
        shell if SHELLS.contains(&shell) => match shell_script(&words) {
            Some(script) if deeper => commands_at(&script, depth + 1),
            Some(_) => Vec::new(),
            None => vec![words],
        },
        "eval" => Vec::new(),
        _ => vec![words],
    }
}

/// The script of `<shell> [options] -c <script>`: an option word holding `c` takes the next
/// word that is not an option.
fn shell_script(words: &[String]) -> Option<String> {
    let mut wants_script = false;
    let mut at = 1;
    while let Some(word) = words.get(at) {
        at += 1;
        if matches!(word.as_str(), "-o" | "+o" | "--rcfile" | "--init-file") {
            at += 1;
            continue;
        }
        if word.starts_with('-') && !word.starts_with("--") {
            wants_script |= word[1..].contains('c');
            continue;
        }
        if word.starts_with("--") {
            continue;
        }
        return wants_script.then(|| word.clone());
    }
    None
}

/// The commands of each `-exec`, `-execdir`, `-ok` and `-okdir` of a `find` command.
fn find_exec(words: &[String], depth: usize) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(word) = words.get(at) {
        at += 1;
        if matches!(word.as_str(), "-exec" | "-execdir" | "-ok" | "-okdir") {
            let rest = &words[at..];
            let end = rest
                .iter()
                .position(|item| item == ";" || item == "+")
                .unwrap_or(rest.len());
            if depth < MAX_DEPTH {
                out.extend(normalize_at(rest[..end].to_vec(), depth + 1));
            }
            at += end;
        }
    }
    out
}

/// Git's global options that take the next word as their value.
const GIT_VALUE_OPTIONS: &[&str] = &[
    "-C",
    "--git-dir",
    "--work-tree",
    "--namespace",
    "--super-prefix",
    "--exec-path",
    "--list-cmds",
    "--attr-source",
];

/// A git command without its global options, after one `git -c <setting>` command per
/// setting.
fn git(words: Vec<String>) -> Vec<Vec<String>> {
    let mut settings = Vec::new();
    let mut at = 1;
    while let Some(word) = words.get(at) {
        if word == "-c" {
            settings.extend(words.get(at + 1).cloned());
            at += 2;
        } else if word == "--config-env" {
            settings.extend(words.get(at + 1).map(|value| config_env_key(value)));
            at += 2;
        } else if let Some(value) = word.strip_prefix("--config-env=") {
            settings.push(config_env_key(value));
            at += 1;
        } else if let Some(value) = word.strip_prefix("-c").filter(|value| !value.is_empty()) {
            settings.push(value.to_owned());
            at += 1;
        } else if GIT_VALUE_OPTIONS.contains(&word.as_str()) {
            at += 2;
        } else if word.starts_with('-') {
            at += 1;
        } else {
            break;
        }
    }
    let mut out: Vec<Vec<String>> = settings
        .into_iter()
        .map(|setting| vec!["git".to_owned(), "-c".to_owned(), setting])
        .collect();
    let mut command = vec!["git".to_owned()];
    command.extend(words.into_iter().skip(at));
    out.push(command);
    out
}

/// The key of a `--config-env=<key>=<variable>` value.
fn config_env_key(value: &str) -> String {
    value
        .rsplit_once('=')
        .map_or(value, |(key, _)| key)
        .to_owned()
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
            show(commands(
                "cd a && GH_HOST=x gh api -X 'POST' \"repos/o/r\" | jq .; git -C ../w push"
            )),
            ["cd a", "gh api -X POST repos/o/r", "jq .", "git push"]
        );
        assert_eq!(
            show(commands(
                "sudo -u me env -i A=1 /usr/bin/timeout 5 bash -lc 'x && y'"
            )),
            ["x", "y"]
        );
        assert_eq!(
            show(commands("git -c a.b=1 --no-pager -C d log")),
            ["git -c a.b=1", "git log"]
        );
        assert_eq!(
            show(commands("echo \"$(date)\" `id`")),
            ["echo date id", "date", "id"]
        );
    }
}
