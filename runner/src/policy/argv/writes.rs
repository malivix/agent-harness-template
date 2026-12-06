//! The paths a simple command writes, and the code an inline interpreter runs (review finding
//! 2): the policy hook applies the protected-file floor to a shell write as it does to an edit.
//!
//! Writer programs and their targets: `cp`, `mv`, `install`, `ln`, `rsync` and `ditto` (the last
//! plain word or `-t <dir>`, and the name each source takes in it; `mv` moves its sources away,
//! `ln` may not link to a protected file); `tee`; `dd of=`; `truncate`; `rm`, `rmdir`,
//! `unlink`, `shred`; `chmod`, `chown`, `chgrp`, `chflags`; `touch`; `sed -i`, `perl -i`,
//! `ruby -i`, `gawk -i inplace`; `curl -o`, `wget -O`, `sort -o`; editors; compressors that
//! replace their input; `find -delete` and `-fprint`; `patch`; and git's `checkout`, `restore`,
//! `reset --`, `rm`, `mv`, `apply` and `am`; and archive extraction (`tar -x`, `unzip`), which
//! writes unknown names into its folder. A recursive delete, copy, move or extraction reaches
//! the whole tree under its path ([`Reach::Tree`]).

use super::{Dyn, Input, Judged, Patch, Reach, Tok, Write};

/// The parsed arguments of a command, the program left out.
#[derive(Default)]
struct Parsed<'a> {
    /// The option words.
    flags: Vec<&'a str>,
    /// Each option with a value: the option and the value.
    values: Vec<(String, Tok)>,
    /// The plain words.
    plain: Vec<&'a Tok>,
}

impl Parsed<'_> {
    /// True when an option word is `flag`, or a cluster of short options holds its letter.
    fn has(&self, flag: &str) -> bool {
        self.flags.iter().any(|word| flag_in(word, flag))
    }

    /// The values of the options `names`.
    fn values_of(&self, names: &[&str]) -> Vec<&Tok> {
        self.values
            .iter()
            .filter(|(name, _)| names.contains(&name.as_str()))
            .map(|(_, value)| value)
            .collect()
    }
}

/// True when the option word `word` is `flag`, or for a short `flag`, a cluster holding it.
fn flag_in(word: &str, flag: &str) -> bool {
    if word == flag {
        return true;
    }
    let short = flag.len() == 2 && !flag.starts_with("--");
    short && word.starts_with('-') && !word.starts_with("--") && word[1..].contains(&flag[1..])
}

/// The first short option of the option word `text` that takes a value under `with_value`, as
/// getopt reads it: its name, and the rest of the word when the value is glued on.
fn short_value(text: &str, with_value: &[&str]) -> Option<(String, Option<String>)> {
    let letters: Vec<char> = text.get(1..)?.chars().collect();
    letters.iter().enumerate().find_map(|(index, letter)| {
        let name = format!("-{letter}");
        with_value.contains(&name.as_str()).then(|| {
            let rest: String = letters[index + 1..].iter().collect();
            (name, (!rest.is_empty()).then_some(rest))
        })
    })
}

/// A value token with the text `text`, as dynamic as the word it came from.
fn value_tok(text: &str, from: &Tok) -> Tok {
    Tok {
        text: text.to_owned(),
        dynamic: from.dynamic,
        kind: from.kind,
    }
}

/// The option name and glued value of the option word `text`, when it takes a value.
fn option_of(text: &str, with_value: &[&str]) -> Option<(String, Option<String>)> {
    let found = if let Some((name, value)) = text.split_once('=').filter(|_| text.starts_with("--"))
    {
        (name.to_owned(), Some(value.to_owned()))
    } else if text.starts_with("--") {
        (text.to_owned(), None)
    } else {
        short_value(text, with_value)?
    };
    with_value.contains(&found.0.as_str()).then_some(found)
}

/// Splits `args` into options, option values and plain words; `--` ends the options.
fn parse<'a>(args: &'a [Tok], with_value: &[&str]) -> Parsed<'a> {
    let mut out = Parsed::default();
    let mut at = 0;
    let mut options = true;
    while let Some(word) = args.get(at) {
        at += 1;
        let text = word.text.as_str();
        if !options || !text.starts_with('-') || text == "-" {
            out.plain.push(word);
            continue;
        }
        if text == "--" {
            options = false;
            continue;
        }
        out.flags.push(text);
        match option_of(text, with_value) {
            Some((name, Some(value))) => out.values.push((name, value_tok(&value, word))),
            Some((name, None)) => {
                if let Some(value) = args.get(at) {
                    out.values.push((name, value.clone()));
                }
                at += 1;
            }
            None => {}
        }
    }
    out
}

/// Records a write of `path`.
fn write(out: &mut Judged, path: &str, reach: Reach, dynamic: Dyn) {
    out.writes.push(Write {
        path: path.to_owned(),
        reach,
        dynamic,
        dirs: Vec::new(),
    });
}

/// Records a write of each word of `words`.
fn write_all(out: &mut Judged, words: &[&Tok], reach: Reach) {
    for word in words {
        write(out, &word.text, reach, word.dynamic);
    }
}

/// The last part of a path, trailing slashes off.
fn base_name(path: &str) -> &str {
    let trimmed = path.trim_end_matches('/');
    trimmed.rsplit('/').next().unwrap_or(trimmed)
}

/// The editors whose plain words are files they may write.
const EDITORS: &[&str] = &[
    "vi", "vim", "nvim", "ex", "ed", "nano", "pico", "emacs", "joe", "micro", "kak", "hx",
];

/// The compressors that replace the files they are given.
const COMPRESSORS: &[&str] = &[
    "gzip",
    "gunzip",
    "bzip2",
    "bunzip2",
    "xz",
    "unxz",
    "lzma",
    "compress",
    "uncompress",
];

/// Records the writes of the simple command `words` (the program first, its base name
/// `program`) that reads `stdin`.
pub(super) fn of(program: &str, words: &[Tok], stdin: Option<&Input>, out: &mut Judged) {
    let args = words.get(1..).unwrap_or_default();
    match program {
        "cp" | "mv" | "install" | "ln" | "rsync" | "ditto" | "gcp" | "gmv" => {
            copy_like(program, args, out);
        }
        "tee" => write_all(out, &parse(args, &[]).plain, Reach::File),
        "dd" => {
            for word in args {
                if let Some(path) = word.text.strip_prefix("of=") {
                    write(out, path, Reach::File, word.dynamic);
                }
            }
        }
        "truncate" => {
            let parsed = parse(args, &["-s", "--size", "-r", "--reference"]);
            write_all(out, &parsed.plain, Reach::File);
        }
        "rm" | "unlink" | "shred" | "srm" | "rmdir" => remove(program, args, out),
        "chmod" | "chown" | "chgrp" | "chflags" => {
            let parsed = parse(args, &["--reference"]);
            let reach = if parsed.has("-R") || parsed.has("--recursive") {
                Reach::Tree
            } else {
                Reach::File
            };
            let skip = usize::from(parsed.values_of(&["--reference"]).is_empty());
            write_all(out, parsed.plain.get(skip..).unwrap_or_default(), reach);
        }
        "touch" => {
            let parsed = parse(args, &["-t", "-d", "-r", "--date", "--reference"]);
            write_all(out, &parsed.plain, Reach::File);
        }
        "curl" | "wget" | "sort" => {
            let names: &[&str] = match program {
                "wget" => &["-O", "--output-document", "-o", "--output-file"],
                _ => &["-o", "--output"],
            };
            let parsed = parse(args, names);
            for value in parsed.values_of(names) {
                write(out, &value.text, Reach::File, value.dynamic);
            }
        }
        "find" => find(args, out),
        "patch" => patch(args, stdin, out),
        "tar" | "bsdtar" | "gtar" | "unzip" => extract(program, args, out),
        editor if EDITORS.contains(&editor) => {
            write_all(out, &parse(args, &[]).plain, Reach::File);
        }
        compressor if COMPRESSORS.contains(&compressor) => {
            write_all(out, &parse(args, &["-S", "--suffix"]).plain, Reach::File);
        }
        _ => in_place(program, args, out),
    }
}

/// `tar` in extract mode and `unzip`: the folder they extract into (`-C`, `--directory`, `-d`,
/// else the command's folder) reaches the tree, since the archive names the files.
fn extract(program: &str, args: &[Tok], out: &mut Judged) {
    let names: &[&str] = if program == "unzip" {
        &["-d", "-x", "-P"]
    } else {
        &[
            "-C",
            "--directory",
            "-f",
            "--file",
            "-T",
            "-X",
            "-b",
            "-H",
            "--format",
        ]
    };
    let parsed = parse(args, names);
    let old_style = args
        .first()
        .is_some_and(|word| !word.text.starts_with('-') && word.text.contains('x'));
    let extracting = program == "unzip"
        || old_style
        || parsed.has("-x")
        || parsed.has("--extract")
        || parsed.has("--get");
    if !extracting || (program == "unzip" && (parsed.has("-l") || parsed.has("-t"))) {
        return;
    }
    let folder = parsed
        .values_of(&["-C", "--directory", "-d"])
        .last()
        .map(|word| (word.text.clone(), word.dynamic));
    let (path, dynamic) = folder.unwrap_or_else(|| (".".to_owned(), Dyn::Static));
    write(out, &path, Reach::Tree, dynamic);
}

/// `rm`, `unlink`, `shred`, `rmdir`: each plain word; a recursive `rm` and `rmdir` reach the
/// tree.
fn remove(program: &str, args: &[Tok], out: &mut Judged) {
    let parsed = parse(args, &["-n", "--iterations", "-s", "--size"]);
    let recursive = parsed.has("-r") || parsed.has("-R") || parsed.has("--recursive");
    let reach = if recursive || program == "rmdir" {
        Reach::Tree
    } else {
        Reach::File
    };
    write_all(out, &parsed.plain, reach);
}

/// `sed -i`, `perl -i`, `ruby -i`, `gawk -i inplace`: the plain words are files rewritten in
/// place.
fn in_place(program: &str, args: &[Tok], out: &mut Judged) {
    let Some(spec) = interpreter(program) else {
        return;
    };
    if !matches!(spec.name, "sed" | "gsed" | "perl" | "ruby" | "gawk") {
        return;
    }
    let parsed = parse(args, spec.with_value);
    let inplace = match spec.name {
        "gawk" => parsed
            .values_of(&["-i", "--include"])
            .iter()
            .any(|value| value.text == "inplace"),
        _ => {
            parsed.has("-i")
                || parsed
                    .flags
                    .iter()
                    .any(|flag| flag.starts_with("--in-place"))
        }
    };
    if inplace {
        write_all(out, &parsed.plain, Reach::File);
    }
}

/// `cp`, `mv`, `install`, `ln`, `rsync`, `ditto`: the target, and the name each source takes in
/// it. A recursive copy and a move reach the tree; a source that ends in `/` or `/.` copies its
/// contents into the target. `mv` writes its sources (it moves them away), and `ln` may not
/// link to a protected file, so their sources count as writes too.
fn copy_like(program: &str, args: &[Tok], out: &mut Judged) {
    let with_value: &[&str] = match program {
        "rsync" => RSYNC_VALUES,
        "install" => &[
            "-t",
            "--target-directory",
            "-S",
            "--suffix",
            "-m",
            "--mode",
            "-o",
            "--owner",
            "-g",
            "--group",
        ],
        _ => &["-t", "--target-directory", "-S", "--suffix"],
    };
    let parsed = parse(args, with_value);
    if program == "rsync" {
        for shell in parsed.values_of(&["-e", "--rsh"]) {
            super::commands_at(&shell.text, 1, out);
        }
    }
    let named = parsed.values_of(&["-t", "--target-directory"]);
    let (target, sources): (Option<&Tok>, Vec<&Tok>) = match named.first() {
        Some(target) => (Some(*target), parsed.plain.clone()),
        None => match parsed.plain.split_last() {
            Some((last, rest)) if !rest.is_empty() => (Some(*last), rest.to_vec()),
            Some((only, _)) if program == "ln" => (None, vec![*only]),
            _ => (None, parsed.plain.clone()),
        },
    };
    let recursive = matches!(program, "mv" | "gmv" | "rsync" | "ditto")
        || ["-r", "-R", "-a", "--recursive", "--archive"]
            .iter()
            .any(|flag| parsed.has(flag));
    let reach = if recursive { Reach::Tree } else { Reach::File };
    if matches!(program, "mv" | "gmv") {
        write_all(out, &sources, Reach::Tree);
    }
    if program == "ln" {
        write_all(out, &sources, Reach::File);
    }
    let Some(target) = target else {
        for source in &sources {
            write(out, base_name(&source.text), Reach::File, source.dynamic);
        }
        return;
    };
    let target_text = target.text.clone();
    write(out, &target_text, Reach::File, target.dynamic);
    for source in &sources {
        let dynamic = target.dynamic.max(source.dynamic);
        let contents = source.text.ends_with('/') || source.text.ends_with("/.");
        if contents && recursive {
            write(out, &target_text, Reach::Tree, dynamic);
        } else {
            let inside = format!(
                "{}/{}",
                target_text.trim_end_matches('/'),
                base_name(&source.text)
            );
            write(out, &inside, reach, dynamic);
        }
    }
}

/// The options of `rsync` that take a value.
const RSYNC_VALUES: &[&str] = &[
    "-e",
    "--rsh",
    "--rsync-path",
    "-f",
    "--filter",
    "--exclude",
    "--include",
    "--exclude-from",
    "--include-from",
    "--files-from",
    "-T",
    "--temp-dir",
    "--partial-dir",
    "--backup-dir",
    "--log-file",
    "--suffix",
    "--chmod",
    "-B",
    "--block-size",
    "--timeout",
    "--port",
    "--compare-dest",
    "--copy-dest",
    "--link-dest",
    "-t",
    "--target-directory",
];

/// `find`: its starting points reach the tree when it deletes; `-fprint` files are written.
fn find(args: &[Tok], out: &mut Judged) {
    let roots: Vec<&Tok> = args
        .iter()
        .take_while(|word| !word.text.starts_with('-') && !matches!(word.text.as_str(), "(" | "!"))
        .collect();
    if args.iter().any(|word| word.text == "-delete") {
        if roots.is_empty() {
            write(out, ".", Reach::Tree, Dyn::Static);
        }
        write_all(out, &roots, Reach::Tree);
    }
    for (at, word) in args.iter().enumerate() {
        if matches!(
            word.text.as_str(),
            "-fprint" | "-fprint0" | "-fprintf" | "-fls"
        ) && let Some(file) = args.get(at + 1)
        {
            write(out, &file.text, Reach::File, file.dynamic);
        }
    }
}

/// `patch [options] [file [patchfile]]`: the file and `-o` are written; the patch comes from
/// `-i`, the second plain word or stdin.
fn patch(args: &[Tok], stdin: Option<&Input>, out: &mut Judged) {
    let parsed = parse(args, PATCH_VALUES);
    if let Some(file) = parsed.plain.first() {
        write(out, &file.text, Reach::File, file.dynamic);
    }
    for value in parsed.values_of(&["-o", "--output"]) {
        write(out, &value.text, Reach::File, value.dynamic);
    }
    let input = parsed
        .values_of(&["-i", "--input"])
        .first()
        .map(|value| value.text.clone())
        .or_else(|| parsed.plain.get(1).map(|word| word.text.clone()));
    patch_input(input, stdin, "patch", out);
}

/// The options of `patch` that take a value.
const PATCH_VALUES: &[&str] = &[
    "-p",
    "-i",
    "--input",
    "-o",
    "--output",
    "-d",
    "--directory",
    "-r",
    "--reject-file",
    "-B",
    "--prefix",
    "-D",
    "--ifdef",
    "-z",
    "--suffix",
    "-V",
    "-F",
    "--fuzz",
    "-g",
    "-Y",
    "--basename-prefix",
];

/// Records the patch a command applies: the file `input`, else what it reads on stdin; a
/// patch from a pipe is refused.
fn patch_input(input: Option<String>, stdin: Option<&Input>, what: &str, out: &mut Judged) {
    match (input, stdin) {
        (Some(file), _) => out.patches.push(Patch::File(file)),
        (None, Some(Input::File(file))) => out.patches.push(Patch::File(file.clone())),
        (None, Some(Input::Text(text))) => out.patches.push(Patch::Text(text.clone())),
        (None, None) => out.refuse(
            super::DYNAMIC,
            format!("cannot judge a patch `{what}` reads from a pipe; give the patch file"),
        ),
    }
}

/// Records the writes of the git subcommand `sub` with the words `rest` after it, run with
/// `git -C` folders `dirs`.
pub(super) fn git(
    sub: &str,
    rest: &[Tok],
    dirs: &[String],
    stdin: Option<&Input>,
    out: &mut Judged,
) {
    let first = out.writes.len();
    match sub {
        "checkout" | "restore" | "reset" => checkout(sub, rest, out),
        "rm" => {
            let parsed = parse(rest, &["--pathspec-from-file"]);
            let reach = if parsed.has("-r") {
                Reach::Tree
            } else {
                Reach::File
            };
            write_all(out, &parsed.plain, reach);
        }
        "mv" => write_all(out, &parse(rest, &[]).plain, Reach::Tree),
        "apply" | "am" => {
            let parsed = parse(rest, GIT_APPLY_VALUES);
            if parsed.plain.is_empty() {
                patch_input(None, stdin, &format!("git {sub}"), out);
            }
            for file in parsed.plain {
                out.patches.push(Patch::File(file.text.clone()));
            }
        }
        _ => {}
    }
    for item in out.writes.iter_mut().skip(first) {
        item.dirs = dirs.to_vec();
    }
}

/// The options of `git apply` and `git am` that take a value.
const GIT_APPLY_VALUES: &[&str] = &[
    "-p",
    "-C",
    "--exclude",
    "--include",
    "--directory",
    "--whitespace",
    "-S",
    "--patch-format",
];

/// `git checkout`, `restore` and `reset`: the paths after `--`; with no `--`, every plain word of
/// `restore`, and the words of `checkout` after its first (a single word may be a path too).
fn checkout(sub: &str, rest: &[Tok], out: &mut Judged) {
    let with_value: &[&str] = &[
        "-b",
        "-B",
        "--orphan",
        "--conflict",
        "-s",
        "--source",
        "--pathspec-from-file",
        "-U",
    ];
    if rest
        .iter()
        .any(|word| word.text.starts_with("--pathspec-from-file"))
    {
        out.refuse(
            super::DYNAMIC,
            format!("cannot judge the paths `git {sub} --pathspec-from-file` writes; name them"),
        );
        return;
    }
    let dashes = rest.iter().position(|word| word.text == "--");
    let paths: Vec<&Tok> = match (dashes, sub) {
        (Some(at), _) => rest[at + 1..].iter().collect(),
        (None, "restore") => parse(rest, with_value).plain,
        (None, "checkout") => {
            let plain = parse(rest, with_value).plain;
            if plain.len() > 1 {
                plain[1..].to_vec()
            } else {
                plain
            }
        }
        (None, _) => Vec::new(),
    };
    write_all(out, &paths, Reach::Tree);
}

/// An inline interpreter: the options that hold its code, its options that take a value, and
/// whether its first plain word is a program (`awk`, `sed`).
struct Interpreter {
    name: &'static str,
    code: &'static [&'static str],
    with_value: &'static [&'static str],
    program_word: bool,
}

/// The inline interpreters.
const INTERPRETERS: &[Interpreter] = &[
    Interpreter {
        name: "python",
        code: &["-c"],
        with_value: &["-c", "-m", "-W", "-X"],
        program_word: false,
    },
    Interpreter {
        name: "node",
        code: &["-e", "--eval", "-p", "--print"],
        with_value: &[
            "-e",
            "--eval",
            "-p",
            "--print",
            "-r",
            "--require",
            "--import",
        ],
        program_word: false,
    },
    Interpreter {
        name: "bun",
        code: &["-e", "--eval", "-p", "--print"],
        with_value: &["-e", "--eval", "-p", "--print"],
        program_word: false,
    },
    Interpreter {
        name: "perl",
        code: &["-e", "-E"],
        with_value: &["-e", "-E", "-I", "-M", "-m"],
        program_word: false,
    },
    Interpreter {
        name: "ruby",
        code: &["-e"],
        with_value: &["-e", "-I", "-r", "-C"],
        program_word: false,
    },
    Interpreter {
        name: "php",
        code: &["-r"],
        with_value: &["-r", "-d", "-c"],
        program_word: false,
    },
    Interpreter {
        name: "lua",
        code: &["-e"],
        with_value: &["-e", "-l"],
        program_word: false,
    },
    Interpreter {
        name: "osascript",
        code: &["-e"],
        with_value: &["-e", "-l"],
        program_word: false,
    },
    Interpreter {
        name: "rscript",
        code: &["-e"],
        with_value: &["-e"],
        program_word: false,
    },
    Interpreter {
        name: "awk",
        code: &[],
        with_value: AWK_VALUES,
        program_word: true,
    },
    Interpreter {
        name: "gawk",
        code: &[],
        with_value: AWK_VALUES,
        program_word: true,
    },
    Interpreter {
        name: "sed",
        code: &["-e", "--expression"],
        with_value: &["-e", "--expression", "-f", "--file", "-l", "--line-length"],
        program_word: true,
    },
    Interpreter {
        name: "gsed",
        code: &["-e", "--expression"],
        with_value: &["-e", "--expression", "-f", "--file", "-l", "--line-length"],
        program_word: true,
    },
];

/// The options of `awk` that take a value.
const AWK_VALUES: &[&str] = &[
    "-f",
    "--file",
    "-v",
    "--assign",
    "-F",
    "--field-separator",
    "-i",
    "--include",
];

/// The interpreter spec of `program`: `python3.12` is `python`, `nodejs` is `node`, `mawk` and
/// `nawk` are `awk`.
fn interpreter(program: &str) -> Option<&'static Interpreter> {
    let name = if program.starts_with("python") || program == "pypy3" || program == "pypy" {
        "python"
    } else {
        match program {
            "nodejs" | "deno" => "node",
            "mawk" | "nawk" | "busybox-awk" => "awk",
            "luajit" => "lua",
            other => other,
        }
    };
    INTERPRETERS.iter().find(|spec| spec.name == name)
}

/// The code an inline interpreter runs.
pub(super) enum Code {
    /// The code texts.
    Text(Vec<String>),
    /// It reads its code from a pipe.
    Stdin,
}

/// The code the interpreter command `words` runs, when it is one and the code is on the line:
/// the values of its code options, its program word, or the here-document it reads. `None` for
/// a script file, which is left to review.
pub(super) fn interpreter_code(program: &str, words: &[Tok], stdin: Option<&str>) -> Option<Code> {
    let spec = interpreter(program)?;
    let args = words.get(1..).unwrap_or_default();
    let parsed = parse(args, spec.with_value);
    let mut code: Vec<String> = parsed
        .values
        .iter()
        .filter(|(name, _)| spec.code.contains(&name.as_str()))
        .map(|(_, value)| value.text.clone())
        .collect();
    let file = !parsed.values_of(&["-f", "--file"]).is_empty();
    if spec.program_word && code.is_empty() && !file {
        code.extend(parsed.plain.first().map(|word| word.text.clone()));
    }
    if !code.is_empty() {
        return Some(Code::Text(code));
    }
    if spec.program_word {
        return None;
    }
    let reads_stdin = parsed.plain.is_empty() || parsed.plain[0].text == "-";
    match stdin {
        Some(text) if reads_stdin => Some(Code::Text(vec![text.to_owned()])),
        None if words.len() == 1 || parsed.plain.first().is_some_and(|word| word.text == "-") => {
            Some(Code::Stdin)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::commands;
    use super::*;

    fn targets(line: &str) -> Vec<(String, Reach)> {
        commands(line)
            .writes
            .into_iter()
            .map(|item| (item.path, item.reach))
            .collect()
    }

    #[test]
    fn writer_programs_name_their_targets() {
        use Reach::{File, Tree};
        let owned = |items: &[(&str, Reach)]| -> Vec<(String, Reach)> {
            items
                .iter()
                .map(|(path, reach)| ((*path).to_owned(), *reach))
                .collect()
        };
        assert_eq!(
            targets("cp /tmp/p harness/policy.toml"),
            owned(&[
                ("harness/policy.toml", File),
                ("harness/policy.toml/p", File)
            ])
        );
        assert_eq!(
            targets("mv a b"),
            owned(&[("a", Tree), ("b", File), ("b/a", Tree)])
        );
        assert_eq!(targets("tee -a x y"), owned(&[("x", File), ("y", File)]));
        assert_eq!(targets("dd if=a of=b"), owned(&[("b", File)]));
        assert_eq!(targets("rm -rf .github"), owned(&[(".github", Tree)]));
        assert_eq!(
            targets("sed -i '' s/a/b/ f"),
            owned(&[("", File), ("s/a/b/", File), ("f", File)])
        );
        assert_eq!(targets("sed -n 1p f"), owned(&[]));
        assert_eq!(targets("perl -pi -e s/a/b/ f"), owned(&[("f", File)]));
        assert_eq!(
            targets("rsync -a src/ dst"),
            owned(&[("dst", File), ("dst", Tree)])
        );
        assert_eq!(
            targets("git checkout o/x -- .githooks/pre-commit"),
            owned(&[(".githooks/pre-commit", Tree)])
        );
        assert_eq!(targets("git restore --source o/x a"), owned(&[("a", Tree)]));
        assert_eq!(targets("git checkout feat/x"), owned(&[("feat/x", Tree)]));
        assert_eq!(
            targets("ln -sf /tmp/p harness/policy.toml"),
            owned(&[
                ("/tmp/p", File),
                ("harness/policy.toml", File),
                ("harness/policy.toml/p", File)
            ])
        );
        assert_eq!(targets("chmod 644 a"), owned(&[("a", File)]));
        assert_eq!(targets("find .github -delete"), owned(&[(".github", Tree)]));
    }

    #[test]
    fn interpreters_give_their_code() {
        let code = |line: &str| commands(line).code;
        assert_eq!(code("python3 -c 'print(1)'"), ["print(1)"]);
        assert_eq!(code("perl -ne 'print' f"), ["print"]);
        assert_eq!(code("awk -F: '{print $1}' f"), ["{print $1}"]);
        assert_eq!(code("python3 tool.py"), Vec::<String>::new());
        assert_eq!(code("python3 <<'E'\nx = 1\nE"), ["x = 1\n"]);
        assert_eq!(commands("python3").refusals.len(), 1);
        assert_eq!(commands("python3 -m pytest").refusals, Vec::new());
    }
}
