//! Tests of `duplicates`: each one changes a repository and reads the findings.

use super::*;
use crate::commands::problem_line;
use crate::config::project::Project;
use crate::fixture::Fixture;

/// A function with 11 lines in its body.
const LOAD: &str = "\
fn load(root: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(root.join(\"names.txt\")).unwrap_or_default();
    let mut names = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        names.push(line.to_ascii_lowercase());
    }
    names.sort();
    names
}
";

const FIX: &str = "call that code, or move it to one function that both places call";

/// A repository whose default branch holds `files`. Returns the merge base.
fn branch(test: &str, files: &[(&str, &str)]) -> (Fixture, String) {
    let fixture = Fixture::new(test);
    fixture.write("README.md", "base\n");
    for (path, text) in files {
        fixture.write(path, text);
    }
    fixture.git_init();
    let base = fixture.commit("chore: start");
    fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
    (fixture, base)
}

/// Runs the check on the working tree of `fixture` with the settings of `toml`.
fn check_with(fixture: &Fixture, base: &str, toml: &str) -> CheckOutput {
    let changes = crate::git::Changes::WorkingTree;
    let changed = crate::git::changed_files(fixture.root(), Some(base), changes).unwrap();
    check_files(fixture, base, toml, &changed)
}

fn check_files(fixture: &Fixture, base: &str, toml: &str, changed: &[PathBuf]) -> CheckOutput {
    let project = Project::parse(toml, "harness/project.toml".as_ref()).unwrap();
    run(&CheckContext {
        reading: None,
        project: &crate::config::project::DEFAULTS,
        policy: &project,
        root: fixture.root(),
        merge_base: Some(base),
        staged: false,
        ci: false,
        changed_files: changed,
        packages: &[],
        approval: None,
        place: crate::verify::plan::Place::Local,
    })
    .unwrap()
}

/// The rows of the check with the default settings, as `verify` prints them.
fn rows(fixture: &Fixture, base: &str) -> Vec<String> {
    let output = check_with(fixture, base, "");
    let row = |finding| problem_line("duplicates", finding);
    output.findings.iter().map(row).collect()
}

#[test]
fn a_copied_block_names_both_places() {
    let (fixture, base) = branch(
        "duplicates_copied_block",
        &[("src/old.rs", LOAD), ("src/new.rs", "fn keep() {}\n")],
    );
    fixture.write("src/new.rs", &format!("fn keep() {{}}\n\n{LOAD}"));
    fixture.commit("feat: copy");
    assert_eq!(
        rows(&fixture, &base),
        [format!(
            "src/new.rs:4: duplicates: lines 4-14 repeat src/old.rs:2-12 (11 lines); {FIX}"
        )]
    );
}

/// The second form of the fault: new names, other white space and comments, a file that git
/// does not track yet.
#[test]
fn a_renamed_copy_in_an_untracked_file_is_found() {
    let (fixture, base) = branch("duplicates_renamed", &[("src/old.rs", LOAD)]);
    let copy = LOAD
        .replace("fn load", "fn read_words")
        .replace("names", "words")
        .replace(
            "            continue;",
            "            // Skip it.\n\n            continue;",
        );
    fixture.write("src/new.rs", &copy);
    assert_eq!(
        rows(&fixture, &base),
        [format!(
            "src/new.rs:2: duplicates: lines 2-14 repeat src/old.rs:2-12 (13 lines); {FIX}"
        )]
    );
}

/// The same block twice in the change, in one file and in a third place: the later copies
/// repeat the first one, and no pair is listed twice.
#[test]
fn a_block_twice_in_the_change_is_one_finding_per_copy() {
    let (fixture, base) = branch("duplicates_twice", &[("src/old.rs", "fn keep() {}\n")]);
    let second = LOAD.replace("fn load", "fn load_again");
    fixture.write("src/a.rs", &format!("{LOAD}{second}"));
    assert_eq!(
        rows(&fixture, &base),
        [format!(
            "src/a.rs:15: duplicates: lines 15-25 repeat src/a.rs:2-12 (11 lines); {FIX}"
        )]
    );
    fixture.write("src/b.rs", LOAD);
    let found = rows(&fixture, &base);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found[1].starts_with("src/b.rs:2: duplicates: lines 2-12 repeat src/a.rs:")
            && found[1].contains("(11 lines), also elsewhere;"),
        "{found:?}"
    );
}

/// A `--staged` run names the staged files only. It lists their copies, not those that the
/// branch holds already.
#[test]
fn a_run_on_some_files_lists_only_their_copies() {
    let (fixture, base) = branch("duplicates_some_files", &[("src/old.rs", LOAD)]);
    fixture.write("src/a.rs", LOAD);
    fixture.write("src/b.rs", LOAD);
    fixture.commit("feat: copy");
    let found = check_files(&fixture, &base, "", &["src/b.rs".into()]).findings;
    let paths: Vec<_> = found
        .iter()
        .filter_map(|finding| finding.path.clone())
        .collect();
    assert_eq!(paths, [PathBuf::from("src/b.rs")]);
}

/// Only new copies count: a block that moved to another file, and two old copies with a
/// changed line next to them, are no findings.
#[test]
fn moved_code_and_old_copies_are_no_findings() {
    let (fixture, base) = branch(
        "duplicates_moved",
        &[("src/old.rs", LOAD), ("src/a.rs", ""), ("src/b.rs", LOAD)],
    );
    fixture.write("src/old.rs", "fn keep() {}\n");
    fixture.write("src/a.rs", LOAD);
    fixture.write("src/b.rs", &format!("fn first() {{}}\n{LOAD}"));
    assert_eq!(rows(&fixture, &base), Vec::<String>::new());
    // The old file keeps its block too, so the block in `a.rs` is a third copy.
    fixture.write("src/old.rs", LOAD);
    assert_eq!(rows(&fixture, &base).len(), 1);
}

/// Git prints no hunk for a new file mode, and it quotes some names. Neither makes old code new.
#[cfg(unix)]
#[test]
fn a_changed_file_without_a_readable_hunk_holds_old_code() {
    use std::os::unix::fs::PermissionsExt as _;
    let quoted = "src/a\"b.rs";
    let (fixture, base) = branch(
        "duplicates_no_hunk",
        &[("src/old.rs", LOAD), ("src/run.rs", LOAD), (quoted, LOAD)],
    );
    let mode = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(fixture.root().join("src/run.rs"), mode).unwrap();
    fixture.write(quoted, &format!("{LOAD}fn keep() {{}}\n"));
    assert_eq!(rows(&fixture, &base), Vec::<String>::new());
    // A new copy is still compared with them.
    fixture.write("src/new.rs", LOAD);
    assert_eq!(rows(&fixture, &base).len(), 1);
}

/// Git keeps the lines that both bodies share, such as `}`, out of the change.
#[test]
fn a_copy_over_an_old_body_is_found() {
    let other = "\
fn other(rows: &[Row]) -> usize {
    let mut total = 0;
    for row in rows {
        if row.open {
            total += row.count;
        }
    }
    report(total);
    total
}
";
    let (fixture, base) = branch(
        "duplicates_replaced_body",
        &[("src/old.rs", LOAD), ("src/other.rs", other)],
    );
    let copy = LOAD.replace("fn load(root: &Path)", "fn other(root: &Path)");
    fixture.write("src/other.rs", &copy);
    assert_eq!(
        rows(&fixture, &base),
        [format!(
            "src/other.rs:2: duplicates: lines 2-12 repeat src/old.rs:2-12 (11 lines); {FIX}"
        )]
    );
}

/// The two places held the same code at the merge base. An edit of both is no new copy, also when
/// it leaves some lines alone.
#[test]
fn one_edit_in_two_old_copies_is_no_new_copy() {
    let other = LOAD.replace("fn load(root: &Path)", "fn other(root: &Path)");
    let (fixture, base) = branch(
        "duplicates_edited_twice",
        &[("src/old.rs", LOAD), ("src/other.rs", &other)],
    );
    for (path, text) in [("src/old.rs", LOAD), ("src/other.rs", &other)] {
        let edited = text
            .replace("unwrap_or_default()", "unwrap_or_else(|_| String::new())")
            .replace("line.trim();", "line.trim().trim_end_matches(';');")
            .replace("names.push(line", "names.push(line.trim_matches('/')")
            .replace("names.sort();", "names.sort_unstable();");
        fixture.write(path, &edited);
    }
    assert_eq!(rows(&fixture, &base), Vec::<String>::new());
}

/// The check compares only some of the functions that share one form. The equal one is in it.
#[test]
fn an_exact_copy_is_found_among_many_functions_of_one_form() {
    let of_table = |at: usize| {
        let mut text = LOAD.to_owned();
        for name in [
            "text", "names", "line", "trim", "push", "sort", "is_empty", "join",
        ] {
            text = text.replace(name, &format!("{name}_{at}"));
        }
        text
    };
    let files: Vec<(String, String)> = (0..20)
        .map(|at| (format!("src/t{at:02}.rs"), of_table(at)))
        .collect();
    let old: Vec<(&str, &str)> = files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let (fixture, base) = branch("duplicates_one_form", &old);
    fixture.write("src/new.rs", &of_table(19));
    let found = rows(&fixture, &base);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("repeat src/t19.rs:2-12"), "{found:?}");
}

/// Both functions are new, but one of them keeps an old line.
#[test]
fn one_pair_is_listed_in_one_direction() {
    let stub = LOAD.lines().take(2).collect::<Vec<_>>().join("\n");
    let (fixture, base) = branch(
        "duplicates_one_direction",
        &[("src/z.rs", &format!("{stub}\n    todo!()\n}}\n"))],
    );
    fixture.write("src/z.rs", LOAD);
    fixture.write("src/a.rs", LOAD);
    let found = rows(&fixture, &base);
    assert_eq!(found.len(), 1, "{found:?}");
}

/// Text that is alike and holds no logic to share: tests, generated files, imports, types,
/// tables and match arms.
#[test]
fn tests_and_tables_are_left_out() {
    let (fixture, base) = branch("duplicates_left_out", &[("src/old.rs", LOAD)]);
    let indented = LOAD.replace('\n', "\n    ");
    fixture.write(
        "src/a.rs",
        &format!(
            "fn keep() {{}}\n#[cfg(test)]\n#[expect(dead_code)]\nmod checks {{\n    {indented}}}\n"
        ),
    );
    fixture.write("tests/cli.rs", LOAD);
    fixture.write("src/a/tests.rs", LOAD);
    fixture.write("App.Tests/Load.cs", LOAD);
    fixture.write("vendor/a/load.rs", LOAD);
    fixture.write("src/out.rs", &format!("// @generated by a tool\n{LOAD}"));
    let names = [
        "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight",
    ];
    let table =
        names.map(|name| format!("    Row {{ id: \"{name}\", run: {name}, limit: 10 }},\n"));
    let arms = names.map(|name| format!("        Kind::{name} => \"{name}\",\n"));
    for file in ["src/t.rs", "src/u.rs"] {
        fixture.write(
            file,
            &format!(
                "use a::b;\nconst ROWS: &[Row] = &[\n{}];\nfn name(kind: Kind) -> &str {{\n    \
                 match kind {{\n{}    }}\n}}\n",
                table.concat(),
                arms.concat()
            ),
        );
    }
    assert_eq!(rows(&fixture, &base), Vec::<String>::new());
    // The rest of a file with a test module is still compared.
    fixture.write("src/a.rs", &format!("#[cfg(test)]\nmod checks;\n{LOAD}"));
    assert_eq!(rows(&fixture, &base).len(), 1);
    // A file with the name of such a folder is the project's own code.
    fixture.write("src/vendor.rs", LOAD);
    fixture.write("src/bench.rs", LOAD);
    assert_eq!(rows(&fixture, &base).len(), 3);
}

/// Two functions of the same form that share few names do different work.
#[test]
fn code_with_the_same_form_and_other_names_is_no_finding() {
    let (fixture, base) = branch("duplicates_same_form", &[("src/old.rs", LOAD)]);
    let mut other = LOAD.replace("fn load", "fn size");
    for (from, to) in [
        ("std::fs::read_to_string", "crate::size::of_folder"),
        ("root.join", "path.push"),
        ("unwrap_or_default", "abs"),
        ("text.lines", "size.parts"),
        ("is_empty", "is_even"),
        ("starts_with", "divides"),
        ("line", "part"),
        ("names", "sum"),
    ] {
        other = other.replace(from, to);
    }
    fixture.write("src/new.rs", &other);
    assert_eq!(rows(&fixture, &base), Vec::<String>::new());
}

/// Three equal steps in a row: a block and its copy do not overlap.
#[test]
fn a_block_that_repeats_itself_does_not_overlap_with_its_copy() {
    let step = "\
    let line = text.lines().nth(at).unwrap_or(\"\");
    if line.is_empty() || line.starts_with('#') {
        return at + 1;
    }
    at += line.len() * 2;
    match kind { Kind::Short => at -= 1, _ => report(&line, &[at, 0])? }
    seen[at] = !line.ends_with(':') && at % 2 == 0;
";
    let (fixture, base) = branch("duplicates_steps", &[]);
    let three = step.repeat(3);
    fixture.write(
        "src/a.rs",
        &format!("fn next(mut at: usize) -> usize {{\n{three}    at\n}}\n"),
    );
    assert_eq!(
        rows(&fixture, &base),
        [
            format!(
                "src/a.rs:9: duplicates: lines 9-15 repeat src/a.rs:2-8 (7 lines), also elsewhere; {FIX}"
            ),
            format!("src/a.rs:16: duplicates: lines 16-22 repeat src/a.rs:2-8 (7 lines); {FIX}"),
        ]
    );
}

/// A long copied function stays a finding when part of it repeats one short form.
#[test]
fn a_long_copy_with_a_table_in_it_is_found() {
    let table = "    set(row, 1);\n".repeat(60);
    let long = LOAD.replace("    names\n}", &format!("{table}    names\n}}"));
    let (fixture, base) = branch("duplicates_long", &[("src/old.rs", &long)]);
    fixture.write("src/new.rs", &long);
    assert_eq!(rows(&fixture, &base).len(), 1);
}

#[test]
fn the_project_sets_the_limits_and_skips_files() {
    let (fixture, base) = branch("duplicates_limits", &[("src/old.rs", LOAD)]);
    fixture.write("src/new.rs", LOAD);
    let count = |toml: &str| check_with(&fixture, &base, toml).findings.len();
    assert_eq!(count(""), 1);
    assert_eq!(count("[duplicates]\nmin_lines = 11\n"), 1);
    assert_eq!(count("[duplicates]\nmin_lines = 12\n"), 0);
    assert_eq!(count("[duplicates]\nmin_tokens = 200\n"), 0);
    // A very high limit turns the check off and costs no time.
    assert_eq!(
        count(&format!("[duplicates]\nmin_tokens = {}\n", i64::MAX)),
        0
    );
    assert_eq!(count("[duplicates]\nskip = [\"src/new.*\"]\n"), 0);
    let low = Project::parse("[duplicates]\nmin_tokens = 5\n", "p.toml".as_ref());
    assert!(low.unwrap_err().to_string().contains("at least 20"));
}

/// The exception is a trailer, as for a changed test: it names a file and says why.
#[test]
fn a_trailer_accepts_the_copy_it_names() {
    let (fixture, base) = branch("duplicates_trailer", &[("src/old.rs", LOAD)]);
    fixture.write("src/new.rs", LOAD);
    fixture.commit("feat: copy\n\nWhy.\n\nDuplicate-code: src/new.rs too short");
    assert_eq!(rows(&fixture, &base).len(), 1);
    fixture.write("src/other.rs", "fn keep() {}\n");
    fixture.commit(
        "feat: other\n\nWhy.\n\n\
         Duplicate-code: src/new.rs the two loaders get different formats next month",
    );
    let output = check_with(&fixture, &base, "");
    assert_eq!(output.findings, Vec::new());
    assert_eq!(
        output.note.as_deref(),
        Some("1 accepted by a Duplicate-code: trailer")
    );
    fixture.write("src/third one.rs", LOAD);
    assert_eq!(rows(&fixture, &base).len(), 1);
    fixture.commit(
        "feat: third\n\nWhy.\n\n\
         Duplicate-code: src/third one.rs the two loaders get different formats next month",
    );
    assert_eq!(rows(&fixture, &base), Vec::<String>::new());
}

/// One block for each kind of syntax, copied in the same change.
#[test]
fn each_language_is_compared() {
    let braces = "{
    const names = [];
    for (const line of read(root, \"names.txt\").split(/[\"\\n{]/)) {
        const text = line.trim();
        if (text === \"\" || text.startsWith('#')) { continue; }
        names.push(text.toLowerCase(), names.length + 1);
    }
    names.sort(); // {
    return names.filter((name) => name !== \"\" && name.length < 80);
}
";
    let python = "(root: str) -> list[str]:
    names = []
    for line in open(root + \"/names.txt\").read().splitlines():
        text = line.strip()
        if text == \"\" or text.startswith(\"#\"):
            continue
        names.append(text.lower() + str(len(names) + 1))
    names.sort()
    return [name for name in names if name and len(name) < 80]
";
    for (file, head, body, tail) in [
        ("a.py", "def ", python, ""),
        ("async.py", "async def ", python, ""),
        (
            "a.go",
            "func ",
            &format!("(m map[string]interface{{}}) interface{{}} {braces}"),
            "",
        ),
        (
            "a.ts",
            "export const load = async ",
            &format!("(root: string): Promise<string[]> => {braces}"),
            "",
        ),
        (
            "a_type.ts",
            "export async function ",
            &format!("(root: string): Promise<{{ names: string[] }}> {braces}"),
            "",
        ),
        ("a.js", "function ", &format!("(root) {braces}"), ""),
        (
            "a.svelte",
            "<p>Don't</p>\n<script lang=\"ts\">\nfunction ",
            &format!("(root) {braces}"),
            "</script>\n",
        ),
        (
            "a.java",
            "class A {\n  List<String> ",
            &format!("(File root) throws IOException, OtherException {braces}"),
            "}\n",
        ),
        (
            "a.cs",
            "class A {\n  List<string> ",
            &format!("<T>(T root) where T : class {braces}"),
            "}\n",
        ),
        (
            "a.c",
            "static char **",
            &format!("(const char *root)\n{braces}"),
            "",
        ),
    ] {
        let name = file.replace('.', "_");
        let (fixture, base) = branch(&format!("duplicates_{name}"), &[]);
        fixture.write(file, &format!("{head}load{body}{tail}"));
        fixture.write(&format!("b/{file}"), &format!("{head}other{body}{tail}"));
        let found = rows(&fixture, &base);
        assert_eq!(found.len(), 1, "{file}: {found:?}");
        assert!(found[0].contains(&format!("repeat {file}:")), "{found:?}");
    }
}

#[test]
fn a_change_with_no_code_is_skipped() {
    let (fixture, base) = branch("duplicates_no_code", &[("src/old.rs", LOAD)]);
    fixture.write("README.md", LOAD);
    let output = check_with(&fixture, &base, "");
    assert_eq!(output.skipped.as_deref(), Some("no compared code changed"));
    fixture.write("src/old.rs", "fn keep() {}\n");
    assert_eq!(check_with(&fixture, &base, "").examined, 1);
}

/// A deleted file, a link to code, and a file name with a space.
#[test]
fn odd_files_do_not_stop_the_check() {
    let (fixture, base) = branch(
        "duplicates_odd_files",
        &[
            ("src/old.rs", LOAD),
            ("src/a b.rs", "fn keep() {}\n"),
            ("src/gone.rs", "fn a() {}\n"),
        ],
    );
    std::fs::remove_file(fixture.root().join("src/gone.rs")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("old.rs", fixture.root().join("src/link.rs")).unwrap();
    assert_eq!(rows(&fixture, &base), Vec::<String>::new());
    fixture.write("src/a b.rs", &format!("fn keep() {{}}\n{LOAD}"));
    let found = rows(&fixture, &base);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("src/a b.rs:3: "), "{found:?}");
}

/// Rust code of more than 1 MiB without a mark that a tool wrote it.
fn long_code() -> String {
    format!("// long\n{}{LOAD}", "const A: u8 = 1;\n".repeat(70_000))
}

fn unread(output: &CheckOutput) -> Vec<(String, crate::engine::answer::Reason)> {
    let gaps = output.unread.iter();
    gaps.map(|gap| (crate::walk::path_text(&gap.path), gap.reason))
        .collect()
}

#[test]
fn a_long_file_of_the_change_counts_as_unread() {
    use crate::engine::answer::Reason::TooLarge;
    let (fixture, base) = branch("duplicates_long_change", &[("src/old.rs", "fn a() {}\n")]);
    fixture.write("src/old.rs", &long_code());
    fixture.write("src/new.rs", &long_code());
    fixture.write("src/made.rs", &format!("// @generated\n{}", long_code()));
    fixture.write("src/short.rs", "fn keep() {}\n");
    let output = check_with(&fixture, &base, "");
    assert_eq!(
        unread(&output),
        [
            ("src/new.rs".to_owned(), TooLarge),
            ("src/old.rs".to_owned(), TooLarge)
        ]
    );
    assert_eq!((output.examined, output.expected), (2, Some(4)));
    // A file that was long at the merge base hides what it held.
    fixture.commit("feat: long");
    let later = fixture.git(&["rev-parse", "HEAD"]);
    fixture.write("src/old.rs", "fn a() {}\n");
    assert_eq!(
        unread(&check_with(&fixture, &later, "")),
        [("src/old.rs".to_owned(), TooLarge)]
    );
}

#[test]
fn an_old_long_file_is_named_and_is_no_gap_of_the_change() {
    let long = long_code();
    let (fixture, base) = branch("duplicates_long_other", &[("src/old.rs", &long)]);
    fixture.write("src/new.rs", LOAD);
    let output = check_with(&fixture, &base, "");
    assert_eq!((output.missed(), unread(&output)), (0, Vec::new()));
    assert_eq!(
        output.note.as_deref(),
        Some("not compared with src/old.rs (too large)")
    );
}
