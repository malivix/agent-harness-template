//! The facts of commits, compared with separate calls of plain Git for each one.

use std::collections::BTreeMap;

use super::super::super::answer::{Origin, Reason};
use super::super::super::facts::ChangeStatus;
use super::super::{CommitKind, CommitLines, FileLines, HistoryScope, history};
use super::*;

/// Status with the old path, and the numbers of lines, for each path.
type PlainFiles = BTreeMap<String, (String, Option<(u32, u32)>)>;

/// The files of a commit by `git diff-tree`, which another command and another form of the
/// output give.
fn plain_files(fixture: &Fixture, id: &str) -> PlainFiles {
    let ask = |what: &str| {
        let args = [
            "-c",
            "core.quotePath=false",
            "diff-tree",
            "-r",
            "--root",
            "-M",
            what,
        ];
        let rest = ["--no-commit-id", "-z", id];
        fixture.git(&[&args[..], &rest].concat())
    };
    let status = ask("--name-status");
    let mut words = status.split_terminator('\0');
    let mut files = BTreeMap::new();
    while let Some(letter) = words.next() {
        let old = letter.starts_with('R').then(|| words.next().unwrap());
        let path = words.next().unwrap();
        files.insert(path.to_owned(), (format!("{}{old:?}", &letter[..1]), None));
    }
    let counts = ask("--numstat");
    let mut entries = counts.split_terminator('\0');
    while let Some(entry) = entries.next() {
        let mut parts = entry.splitn(3, '\t');
        let (added, removed) = (parts.next().unwrap(), parts.next().unwrap());
        let path = match parts.next().unwrap() {
            "" => entries.nth(1).unwrap(),
            path => path,
        };
        let lines = added.parse().ok().zip(removed.parse().ok());
        files.get_mut(path).unwrap().1 = lines;
    }
    files
}

#[test]
fn commits_equal_what_plain_git_says() {
    let fixture = Fixture::new("history_equals_git");
    full_repository(&fixture);
    let head = add_hard_files(&fixture);
    let found = fresh_year(fixture.root(), &head);
    let ids = fixture.git(&["rev-list", "HEAD"]);
    let own: Vec<String> = found.commits.iter().map(|it| it.id.to_string()).collect();
    assert_eq!(own, ids.lines().collect::<Vec<_>>());
    assert_eq!((found.complete, found.origin), (true, Origin::Fresh));
    assert_eq!(found.reaches_back_to, 1_767_225_600);
    let mut seen = Vec::new();
    for commit in &found.commits {
        let id = commit.id.to_string();
        let parents = fixture.git(&["rev-list", "--parents", "-n1", &id]);
        let named: Vec<String> = commit.parents.iter().map(ToString::to_string).collect();
        assert_eq!(named, parents.split(' ').skip(1).collect::<Vec<_>>());
        let time = fixture.git(&["log", "-1", "--format=%at", &id]);
        assert_eq!(commit.time.to_string(), time);
        let hash = crate::sha256::digest(b"fixture@example.invalid");
        assert_eq!(commit.author, hash[..8]);
        let letter = |status| match status {
            ChangeStatus::Added => 'A',
            ChangeStatus::Modified => 'M',
            ChangeStatus::Deleted => 'D',
            ChangeStatus::Renamed => 'R',
            ChangeStatus::Copied => 'C',
            ChangeStatus::TypeChanged => 'T',
        };
        let files: BTreeMap<String, _> = commit
            .files
            .iter()
            .map(|file| {
                let old = file.old_path.as_ref().map(|old| old.to_str().unwrap());
                let what = format!("{}{old:?}", letter(file.status));
                (file.path.to_str().unwrap().to_owned(), (what, file.lines))
            })
            .collect();
        // `diff-tree` shows nothing for a merge either.
        assert_eq!(files, plain_files(&fixture, &id), "{id}");
        assert!(commit.files.is_sorted_by(|a, b| a.path < b.path));
        seen.extend(commit.files.iter().map(|file| file.status));
    }
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), 5, "{seen:?}");
}

#[test]
fn kinds_and_reverted_commits_are_known() {
    let fixture = Fixture::new("history_kinds");
    let head = full_repository(&fixture);
    let commits = fresh_year(fixture.root(), &head).commits;
    let kinds: Vec<CommitKind> = commits.iter().map(|commit| commit.kind).collect();
    let count = |kind| kinds.iter().filter(|&&found| found == kind).count();
    assert_eq!(count(CommitKind::Fix), 2);
    assert_eq!(count(CommitKind::Revert), 1);
    assert_eq!(count(CommitKind::Merge), 1);
    assert_eq!(count(CommitKind::Other), 3);
    let revert = commits.iter().find(|it| it.kind == CommitKind::Revert);
    let undone = by_reverts(&fixture);
    assert_eq!(revert.unwrap().reverts.unwrap().to_string(), undone);
}

fn by_reverts(fixture: &Fixture) -> String {
    fixture.git(&["log", "--format=%H", "--grep=^refactor: move"])
}

/// The lines of each file at both ends of a commit, from the files themselves.
#[test]
fn lines_are_those_of_the_patch() {
    let fixture = Fixture::new("history_lines");
    full_repository(&fixture);
    let head = add_hard_files(&fixture);
    let sources = sources(fixture.root(), &head, Err(Reason::NoMergeBase));
    let found = history(&sources, HistoryScope::Year, &off(), &work()).unwrap();
    let lines = commit_lines(&sources, &found, &off(), &work()).unwrap();
    assert_eq!(lines.len(), found.commits.len());
    let of = |path: &str, status: ChangeStatus| {
        let pairs = found.commits.iter().zip(&lines);
        let mut files = pairs.flat_map(|(commit, own)| {
            assert_eq!(commit.id, own.id);
            commit.files.iter().zip(&own.files)
        });
        let is_it =
            |file: &super::super::FileChange| file.path == Path::new(path) && file.status == status;
        files.find(|(file, _)| is_it(file)).unwrap().1
    };
    let hashes = |all: &[&str]| -> Vec<u64> {
        all.iter()
            .map(|line| FileLines::hash(line.as_bytes()))
            .collect()
    };
    let moved = of("c.txt", ChangeStatus::Renamed);
    assert_eq!(moved.removed, hashes(&["line 7"]));
    assert_eq!(moved.added, hashes(&["line seven", "and more"]));
    let odd = of("odd name\t\"ü\"\n.txt", ChangeStatus::Modified);
    assert_eq!(odd.removed, hashes(&["two"]));
    assert_eq!(odd.added, hashes(&["three"]));
    // Lines that look like the head of a patch.
    let heads = hashes(&["@@ -1 +1 @@", "-- a", "+++ b", "diff --git a/x b/x"]);
    assert_eq!(of("side.txt", ChangeStatus::Added).added, heads);
    assert_eq!(of("side.txt", ChangeStatus::Deleted).removed, heads);
    // The note on the missing line end stands between the lines.
    let no_end = of("no end", ChangeStatus::Modified);
    assert_eq!(no_end.removed, hashes(&["one"]));
    assert_eq!(no_end.added, hashes(&["two", "three"]));
    let link = of("sub", ChangeStatus::Modified);
    let target = format!("Subproject commit {}", "0b".repeat(20));
    assert_eq!(link.added, hashes(&[&target]));
    let late = of("late zero", ChangeStatus::Added);
    assert_eq!(late.added[1..], hashes(&["\0", "@@", "end"]));
    assert_eq!(*of("bin.dat", ChangeStatus::Modified), FileLines::default());
    let kind = of("kind", ChangeStatus::TypeChanged);
    assert_eq!(kind.removed, hashes(&["text"]));
    assert_eq!(kind.added, hashes(&["c.txt"]));
}

/// Git counts no lines there, but the patch shows the one of the link.
#[cfg(unix)]
#[test]
fn a_link_that_becomes_a_binary_file_or_the_reverse_has_no_lines() {
    let fixture = Fixture::new("history_link_and_binary");
    fixture.git_init();
    let place = |name: &str| fixture.root().join(name);
    std::os::unix::fs::symlink("c.txt", place("link")).unwrap();
    fixture.write("binary", "\0\u{1}\0");
    fixture.write("text", "a\n");
    fixture.commit("one");
    std::fs::remove_file(place("link")).unwrap();
    fixture.write("link", "\0\u{1}\0");
    make_link(&place("binary"));
    fixture.write("text", "b\n");
    let head = fixture.commit("two");
    let sources = sources(fixture.root(), &head, Err(Reason::NoMergeBase));
    let found = history(&sources, HistoryScope::Year, &off(), &work()).unwrap();
    let lines = commit_lines(&sources, &found, &off(), &work()).unwrap();
    let files = found.commits[0].files.iter().zip(&lines[0].files);
    let files: Vec<_> = files
        .map(|(file, own)| (file.status, own.added.len(), own.removed.len()))
        .collect();
    let changed = (ChangeStatus::TypeChanged, 0, 0);
    assert_eq!(files, [changed, changed, (ChangeStatus::Modified, 1, 1)]);
}

#[test]
fn a_change_has_the_commits_since_all_bases() {
    let fixture = Fixture::new("history_this_change");
    let head = full_repository(&fixture);
    let id = |name: &str| fixture.git(&["rev-parse", name]);
    let year = fresh_year(fixture.root(), &head);
    let ask = |bases: Result<Vec<String>, Reason>| {
        let sources = sources(fixture.root(), &head, bases);
        history(&sources, HistoryScope::ThisChange, &off(), &work())
    };
    let two = ask(Ok(vec![id("HEAD~2")])).unwrap();
    assert_eq!(two.commits, year.commits[..2]);
    let four = ask(Ok(vec![id("HEAD~3^1"), id("side")])).unwrap();
    assert_eq!(four.commits, year.commits[..4]);
    let none = ask(Ok(vec![head.clone()])).unwrap();
    assert_eq!((none.commits.len(), none.reaches_back_to), (0, i64::MAX));
    assert_eq!(ask(Ok(Vec::new())), Err(Reason::NoMergeBase));
    assert_eq!(ask(Err(Reason::TooManyBases)), Err(Reason::TooManyBases));
    assert_eq!(ask(Ok(vec!["0a".repeat(20)])), Err(Reason::Unreadable));
}

#[test]
fn the_work_and_the_time_have_an_end() {
    let fixture = Fixture::new("history_limits");
    let head = full_repository(&fixture);
    let mut sources = sources(fixture.root(), &head, Err(Reason::NoMergeBase));
    let few = Work::new(5, None, FactSet::default());
    let too_much = history(&sources, HistoryScope::Year, &off(), &few);
    assert_eq!(too_much, Err(Reason::WorkLimit));
    let over = Work::new(1 << 40, Some(std::time::Instant::now()), FactSet::default());
    let too_late = history(&sources, HistoryScope::Year, &off(), &over);
    assert_eq!(too_late, Err(Reason::Deadline));
    sources.change.head = None;
    let unborn = history(&sources, HistoryScope::Year, &off(), &work());
    assert_eq!(unborn, Err(Reason::NoMergeBase));
}

/// Settings and attributes that change what `git log` prints. None may change a fact.
#[test]
fn neither_settings_nor_attributes_change_a_fact() {
    let fixture = Fixture::new("history_settings");
    full_repository(&fixture);
    let unsigned = add_hard_files(&fixture);
    // Nobody signed it. Git would start a program to look at it.
    let signed = fixture.git(&["cat-file", "commit", &unsigned]).replacen(
        "\n\n",
        "\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n none\n -----END PGP SIGNATURE-----\n\n",
        1,
    );
    let signed = signed.replace("<fixture@", "<fixtür@");
    let head = add_commit(&fixture, &signed);
    let ran = fixture.root().join(".git/ran");
    let signer = fixture.root().join(".git/signer");
    fixture.write(
        ".git/signer",
        &format!("#!/bin/sh\ntouch '{}'\n", ran.display()),
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&signer, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let signer = signer.to_str().unwrap();
    let sources = sources(fixture.root(), &head, Err(Reason::NoMergeBase));
    let read = || {
        let found = history(&sources, HistoryScope::Year, &off(), &work()).unwrap();
        let lines = commit_lines(&sources, &found, &off(), &work()).unwrap();
        (found, lines)
    };
    let before: (History, Vec<CommitLines>) = read();
    fixture.write(".gitattributes", "*.txt -diff\n*.dat diff\n*.b diff=own\n");
    fixture.write("own-attributes", "* binary\n");
    for (name, value) in [
        ("color.ui", "always"),
        ("core.attributesFile", "own-attributes"),
        ("core.bigFileThreshold", "10"),
        ("core.quotePath", "true"),
        ("diff.algorithm", "patience"),
        ("diff.context", "9"),
        ("diff.external", "false"),
        ("diff.ignoreSubmodules", "all"),
        ("diff.indentHeuristic", "false"),
        ("diff.interHunkContext", "9"),
        ("diff.mnemonicPrefix", "true"),
        ("diff.noPrefix", "true"),
        ("diff.orderFile", "not there"),
        ("diff.own.textconv", "false"),
        ("diff.relative", "true"),
        ("diff.renameLimit", "1"),
        ("diff.renames", "false"),
        ("diff.submodule", "log"),
        ("diff.suppressBlankEmpty", "true"),
        ("format.pretty", "oneline"),
        ("i18n.logOutputEncoding", "ISO-8859-1"),
        ("log.abbrevCommit", "true"),
        ("log.decorate", "full"),
        ("log.diffMerges", "first-parent"),
        ("log.showRoot", "false"),
        ("gpg.program", signer),
        ("log.showSignature", "true"),
        ("core.hooksPath", "hooks"),
    ] {
        fixture.git(&["config", name, value]);
        assert_eq!(read(), before, "{name}");
    }
    // Git reads this file whatever the options say, but no program of its own choice runs.
    fixture.write(".git/info/attributes", "*.txt diff=own\n");
    assert_eq!(read(), before);
    assert!(!ran.exists(), "the program for signatures ran");
    let graft = format!("{head}\n");
    fixture.write(".git/info/grafts", &graft);
    assert_eq!(read(), before, "grafts");
}

/// The mailmap at the root of the checkout joins two addresses of one person. One that only this
/// machine has does not.
#[test]
fn the_mailmap_of_the_project_joins_addresses() {
    let fixture = Fixture::new("history_mailmap");
    fixture.git_init();
    for (file, address) in [("a", "one@example.invalid"), ("b", "two@example.invalid")] {
        fixture.write(file, "x\n");
        fixture.git(&["add", "--all"]);
        let author = format!("--author=A <{address}>");
        fixture.git(&["commit", "--quiet", "--message=feat: a", &author]);
    }
    let head = fixture.git(&["rev-parse", "HEAD"]);
    let map = "A <one@example.invalid> <two@example.invalid>\n";
    let authors = || {
        let (year, _, notes) = with_store(fixture.root(), &head);
        assert_eq!(notes, [""; 0]);
        let authors = year.commits.iter().map(|commit| commit.author);
        authors.collect::<std::collections::BTreeSet<_>>().len()
    };
    assert_eq!(authors(), 2);
    fixture.write("own-map", map);
    let own = fixture.root().join("own-map");
    fixture.git(&["config", "mailmap.file", own.to_str().unwrap()]);
    assert_eq!(authors(), 2);
    // The rows in the store were made without it.
    fixture.write(".mailmap", map);
    assert_eq!(authors(), 1);
}
