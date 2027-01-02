//! The tests of the `git` module, in their own file.

use super::*;
use crate::fixture::Fixture;

thread_local! {
    // Count only helpers on the calling thread. Other tests create repositories in parallel.
    pub(crate) static CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn has_path_reads_the_given_commit() {
    let (fixture, base) = on_branch("has_path_reads_the_given_commit");
    assert!(has_path(fixture.root(), &base, "README.md").unwrap());
    assert!(!has_path(fixture.root(), &base, "a.rs").unwrap());
    assert!(has_path(fixture.root(), "HEAD", "a.rs").unwrap());
    let error = has_path(fixture.root(), "-x", "a.rs").unwrap_err();
    assert!(
        matches!(&error, HarnessError::Usage(text) if text.contains("is not a revision")),
        "{error}"
    );
}

/// The merge-base checkout runs no hook, also where the repository's own config names a
/// tracked folder of the commit it checks out.
#[cfg(unix)]
#[test]
fn worktree_add_runs_no_hook_of_the_commit() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new("worktree_add_runs_no_hook_of_the_commit");
    fixture.git_init();
    let marker = fixture.root().join("ran");
    for name in ["post-checkout", "reference-transaction"] {
        let path = format!(".githooks/{name}");
        fixture.write(
            &path,
            &format!("#!/bin/sh\necho {name} >>'{}'\n", marker.display()),
        );
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(fixture.root().join(&path), mode).unwrap();
    }
    let base = fixture.commit("hooks");
    fixture.git(&["config", "core.hooksPath", ".githooks"]);
    worktree_add(fixture.root(), &fixture.root().join("base"), &base).unwrap();
    assert_eq!(std::fs::read_to_string(&marker).unwrap_or_default(), "");
}

/// The runner reads a checkout and never commits, so no git command it starts needs a hook or
/// an fsmonitor program. A refreshed index would run `post-index-change`.
#[cfg(unix)]
#[test]
fn no_git_command_runs_a_program_of_the_config() {
    use std::os::unix::fs::PermissionsExt;
    let (fixture, base) = on_branch("git_runs_no_program_of_the_config");
    let marker = fixture.root().join("ran");
    for name in ["post-index-change", "fsmonitor"] {
        let path = format!(".githooks/{name}");
        let text = format!("#!/bin/sh\necho {name} >>'{}'\n", marker.display());
        fixture.write(&path, &text);
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(fixture.root().join(&path), mode).unwrap();
    }
    fixture.commit("hooks");
    fixture.git(&["config", "core.hooksPath", ".githooks"]);
    fixture.git(&["config", "core.fsmonitor", ".githooks/fsmonitor"]);
    let file = std::fs::File::options()
        .write(true)
        .open(fixture.root().join("a.rs"))
        .unwrap();
    file.set_modified(std::time::SystemTime::UNIX_EPOCH)
        .unwrap();
    changed_files(fixture.root(), Some(&base), Changes::WorkingTree).unwrap();
    head_and_clean(fixture.root()).unwrap();
    assert_eq!(std::fs::read_to_string(&marker).unwrap_or_default(), "");
}

#[test]
fn worktree_add_then_remove() {
    let (fixture, base) = on_branch("worktree_add_then_remove");
    let path = fixture.root().join("scratch").join("base");
    worktree_add(fixture.root(), &path, &base).unwrap();
    assert!(path.join("README.md").is_file());
    assert!(
        !path.join("a.rs").exists(),
        "the worktree holds the base commit"
    );
    remove_checkout(fixture.root(), &path).unwrap();
    assert!(!path.exists());
    assert_eq!(
        fixture
            .git(&["worktree", "list", "--porcelain"])
            .lines()
            .count(),
        3
    );
}

fn on_branch(name: &str) -> (Fixture, String) {
    let fixture = Fixture::new(name);
    fixture.git_init();
    fixture.write("README.md", "base\n");
    let base = fixture.commit("base");
    fixture.branch("feat/x");
    fixture.write("a.rs", "fn a() {}\n");
    fixture.commit("add a");
    (fixture, base)
}

/// True when `command` removes the variable `name` from the child env.
fn removes(command: &Command, name: &str) -> bool {
    command
        .get_envs()
        .any(|(key, value)| key == name && value.is_none())
}

/// The value `command` sets for `name`.
fn value(command: &Command, name: &str) -> Option<String> {
    command
        .get_envs()
        .find(|(key, _)| *key == name)
        .and_then(|(_, value)| value.map(|text| text.to_string_lossy().into_owned()))
}

#[test]
fn drops_index_file_except_for_staged() {
    let root = Path::new("/repo");
    assert!(removes(&plain_command(root, Index::Drop), "GIT_INDEX_FILE"));
    let staged = plain_command(root, Index::Keep);
    assert!(!removes(&staged, "GIT_INDEX_FILE"));
    for name in ["GIT_DIR", "GIT_WORK_TREE"] {
        assert!(removes(&staged, name), "{name}");
    }
}

#[test]
fn test_runs_use_the_fixture_env() {
    let root = Path::new("/repo");
    let built = command(root, Index::Keep);
    assert_eq!(value(&built, "HOME").as_deref(), Some("/repo"));
    assert_eq!(value(&built, "GIT_CONFIG_NOSYSTEM").as_deref(), Some("1"));
    assert_eq!(value(&built, "GIT_INDEX_FILE"), None);
}

#[test]
fn merge_base_none_on_first_commit() {
    let fixture = Fixture::new("merge_base_none_on_first_commit");
    fixture.git_init();
    fixture.write("README.md", "base\n");
    fixture.commit("base");
    assert_eq!(merge_base(fixture.root(), "main").unwrap(), None);
}

#[test]
fn merge_base_found_on_branch() {
    let (fixture, base) = on_branch("merge_base_found_on_branch");
    assert_eq!(merge_base(fixture.root(), "main").unwrap(), Some(base));
}

#[test]
fn merge_base_none_without_default_branch() {
    let (fixture, _) = on_branch("merge_base_none_without_default_branch");
    assert_eq!(merge_base(fixture.root(), "trunk").unwrap(), None);
}

#[test]
fn merge_base_none_before_first_commit() {
    let fixture = Fixture::new("merge_base_none_before_first_commit");
    fixture.git_init();
    assert_eq!(merge_base(fixture.root(), "main").unwrap(), None);
}

#[test]
fn branch_commit_finds_local_branch_if_any() {
    let (fixture, base) = on_branch("branch_commit_finds_local_branch_or_none");
    assert_eq!(branch_commit(fixture.root(), "main").unwrap(), Some(base));
    assert_eq!(branch_commit(fixture.root(), "trunk").unwrap(), None);
    assert!(matches!(
        branch_commit(fixture.root(), "--all"),
        Err(HarnessError::Usage(ref text)) if text.contains("is not a revision")
    ));
}

#[test]
fn reads_the_branch_names_of_a_clone() {
    let (source, _) = on_branch("origin_head_and_current_branch_source");
    source.git(&["switch", "--quiet", "main"]);
    let clone = Fixture::new("origin_head_and_current_branch_clone");
    let url = format!("file://{}", source.root().display());
    clone.git(&["clone", "--quiet", &url, "."]);
    assert_eq!(origin_head(clone.root()).unwrap().as_deref(), Some("main"));
    assert_eq!(
        current_branch(clone.root()).unwrap().as_deref(),
        Some("main")
    );
    assert_eq!(origin_head(source.root()).unwrap(), None);
    source.git(&["switch", "--quiet", "--detach", "HEAD"]);
    assert_eq!(current_branch(source.root()).unwrap(), None);
}

#[test]
fn diff_holds_the_branch_change() {
    let (fixture, base) = on_branch("diff_holds_the_branch_change");
    let text = diff(fixture.root(), &base).unwrap();
    assert!(text.contains("+fn a() {}"), "{text}");
}

#[test]
fn is_clean_sees_untracked_files() {
    let (fixture, _) = on_branch("is_clean_sees_untracked_files");
    let head = fixture.git(&["rev-parse", "HEAD"]);
    CALLS.set(0);
    let now = || head_and_clean(fixture.root()).unwrap();
    assert_eq!(now(), (Some(head.clone()), true));
    assert_eq!(CALLS.replace(0), 1, "one call for both answers");
    fixture.write("new.rs", "fn n() {}\n");
    assert_eq!(now(), (Some(head), false));
    let blank = Fixture::new("is_clean_before_the_first_commit");
    blank.git_init();
    assert_eq!(head_and_clean(blank.root()).unwrap(), (None, true));
}

/// Each start of git costs about 8 ms, and every command asks these questions.
#[test]
fn one_call_finds_head_and_the_default_branch() {
    let (fixture, base) = on_branch("one_call_finds_head_and_the_default_branch");
    let root = fixture.root();
    let calls = |ask: &dyn Fn() -> Option<String>| {
        CALLS.set(0);
        (ask(), CALLS.replace(0))
    };
    assert_eq!(
        calls(&|| branch_commit(root, "main").unwrap()),
        (Some(base.clone()), 1)
    );
    // The second call is `git merge-base`.
    assert_eq!(
        calls(&|| merge_base(root, "main").unwrap()),
        (Some(base.clone()), 2)
    );
    assert_eq!(
        calls(&|| merge_base(root, "feat/x").unwrap()),
        (Some(fixture.git(&["rev-parse", "HEAD"])), 1)
    );
    // `origin/main` counts before the local branch.
    fixture.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    assert_ne!(branch_commit(root, "main").unwrap(), Some(base));
    let named = resolve_all(root, ["nope", "HEAD", "HEAD^2"]).unwrap();
    assert!(matches!(named, [None, Some(_), None]), "{named:?}");
    resolve_all(root, ["HEAD\nHEAD"]).unwrap_err();
    let plain = Path::new("/");
    assert_eq!(branch_commit(plain, "main").unwrap(), None);
}

#[test]
fn comment_string_reads_core_config() {
    let (fixture, _) = on_branch("comment_string_reads_core_config");
    assert_eq!(comment_string(fixture.root()).unwrap(), None);
    fixture.git(&["config", "core.commentChar", ";"]);
    assert_eq!(
        comment_string(fixture.root()).unwrap().as_deref(),
        Some(";")
    );
    fixture.git(&["config", "core.commentString", "//"]);
    assert_eq!(
        comment_string(fixture.root()).unwrap().as_deref(),
        Some("//")
    );
}

#[test]
fn changed_files_lists_branch_diff() {
    let (fixture, base) = on_branch("changed_files_lists_branch_diff");
    let files = changed_files(fixture.root(), Some(&base), Changes::WorkingTree).unwrap();
    assert_eq!(files, [PathBuf::from("a.rs")]);
}

#[test]
fn changed_files_staged_only() {
    let fixture = Fixture::new("changed_files_staged_only");
    fixture.git_init();
    fixture.write("README.md", "base\n");
    fixture.commit("base");
    fixture.write("a.rs", "fn a() {}\n");
    fixture.git(&["add", "a.rs"]);
    fixture.write("b.rs", "fn b() {}\n");
    let files = changed_files(fixture.root(), None, Changes::Staged).unwrap();
    assert_eq!(files, [PathBuf::from("a.rs")]);
}

#[test]
fn changed_files_against_head_adds_untracked() {
    let fixture = Fixture::new("changed_files_against_head_adds_untracked");
    fixture.git_init();
    fixture.write("README.md", "base\n");
    fixture.commit("base");
    fixture.write("README.md", "changed\n");
    fixture.write("new dir/b.rs", "fn b() {}\n");
    let files = changed_files(fixture.root(), None, Changes::WorkingTree).unwrap();
    assert_eq!(
        files,
        [PathBuf::from("README.md"), PathBuf::from("new dir/b.rs")]
    );
}

#[test]
fn changed_files_without_commits_lists_tracked() {
    let fixture = Fixture::new("changed_files_without_commits_lists_tracked");
    fixture.git_init();
    fixture.write("a.rs", "fn a() {}\n");
    fixture.git(&["add", "a.rs"]);
    let files = changed_files(fixture.root(), None, Changes::WorkingTree).unwrap();
    assert_eq!(files, [PathBuf::from("a.rs")]);
}

#[test]
fn show_missing_path_is_none() {
    let fixture = Fixture::new("show_missing_path_is_none");
    fixture.git_init();
    fixture.write("README.md", "base\n");
    fixture.commit("base");
    assert_eq!(show(fixture.root(), "main", "nope").unwrap(), None);
    assert_eq!(
        show(fixture.root(), "main", "README.md")
            .unwrap()
            .as_deref(),
        Some("base\n")
    );
}

/// Several checks read the same harness files of the merge base.
#[test]
fn show_asks_once_for_a_harness_file_at_a_full_commit_id() {
    let fixture = Fixture::new("show_asks_once");
    fixture.git_init();
    fixture.write("harness/a.toml", "one\n");
    fixture.write("b.txt", "b\n");
    let first = fixture.commit("base");
    fixture.write("harness/a.toml", "two\n");
    let second = fixture.commit("next");
    let root = fixture.root();
    let calls = |rev: &str, path: &str, text: Option<&str>| {
        CALLS.set(0);
        assert_eq!(show(root, rev, path).unwrap().as_deref(), text);
        CALLS.replace(0)
    };
    assert_eq!(calls(&first, "harness/a.toml", Some("one\n")), 1);
    assert_eq!(calls(&first, "harness/a.toml", Some("one\n")), 0);
    assert_eq!(calls(&second, "harness/a.toml", Some("two\n")), 1);
    assert_eq!(calls(&first, "harness/none.toml", None), 2);
    assert_eq!(calls(&first, "harness/none.toml", None), 0, "absent stays");
    // A branch can move, and other files can be many and large.
    for _ in 0..2 {
        assert_eq!(calls("main", "harness/a.toml", Some("two\n")), 1);
        assert_eq!(calls(&first, "b.txt", Some("b\n")), 1);
    }
    let unknown = "0".repeat(40);
    for _ in 0..2 {
        show(root, &unknown, "harness/a.toml").unwrap_err();
    }
}

#[test]
fn one_listing_can_confirm_both_project_settings_are_absent() {
    let fixture = Fixture::new("absent_project_settings");
    fixture.git_init();
    fixture.write("harness/gates.toml", "version = 1\n");
    let neither = fixture.commit("no custom settings");
    let rules = "harness/measures.toml";
    let declared = "harness/declared.toml";
    let root = fixture.root();
    assert_eq!(show(root, "main", rules).unwrap(), None);
    fixture.write(declared, "first\n");
    let one = fixture.commit("add declarations");
    assert_eq!(
        show(root, "main", declared).unwrap().as_deref(),
        Some("first\n")
    );
    fixture.write(rules, "second\n");
    let both = fixture.commit("add settings");
    let missing = "0".repeat(40);
    for path in [rules, declared] {
        assert!(matches!(
            show(root, &missing, path),
            Err(HarnessError::Environment { .. })
        ));
    }
    assert_eq!(show(root, &neither, rules).unwrap(), None);
    CALLS.set(0);
    assert_eq!(show(root, &neither, declared).unwrap(), None);
    assert_eq!(CALLS.replace(0), 0);
    assert_eq!(show(root, &one, rules).unwrap(), None);
    assert_eq!(
        show(root, &one, declared).unwrap().as_deref(),
        Some("first\n")
    );
    assert_eq!(
        show(root, &both, rules).unwrap().as_deref(),
        Some("second\n")
    );
}

#[test]
fn a_settings_directory_is_still_an_error() {
    let fixture = Fixture::new("settings_directory");
    fixture.git_init();
    fixture.write("harness/measures.toml/nested", "bad\n");
    fixture.write("harness/declared.toml", "present\n");
    let rev = fixture.commit("directory where settings should be");
    assert!(matches!(
        show(fixture.root(), &rev, "harness/measures.toml"),
        Err(HarnessError::Environment { .. })
    ));
    assert_eq!(
        show(fixture.root(), &rev, "harness/declared.toml")
            .unwrap()
            .as_deref(),
        Some("present\n")
    );
}

/// A present file needs one read. The other answers do not change.
#[test]
fn show_reads_a_present_file_once_and_keeps_its_other_answers() {
    let fixture = Fixture::new("show_reads_a_present_file_once");
    fixture.git_init();
    fixture.write("docs/README.md", "base\n");
    fixture.commit("base");
    let root = fixture.root();
    CALLS.set(0);
    assert_eq!(
        show(root, "main", "docs/README.md").unwrap().as_deref(),
        Some("base\n")
    );
    assert_eq!(CALLS.replace(0), 1, "one read");
    assert_eq!(show(root, "main", "docs/nope").unwrap(), None);
    assert_eq!(CALLS.replace(0), 2, "one more says why");
    // A folder is present but is no file: the read error stays an error.
    assert!(matches!(
        show(root, "main", "docs"),
        Err(HarnessError::Environment { ref what, .. }) if what.contains("cat-file blob")
    ));
}

#[test]
fn files_at_lists_the_tree_of_a_revision() {
    let (fixture, base) = on_branch("files_at_lists_the_tree_of_a_revision");
    let at_base = files_at(fixture.root(), &base).unwrap();
    assert_eq!(
        at_base.into_iter().collect::<Vec<_>>(),
        [PathBuf::from("README.md")]
    );
    assert_eq!(files_at(fixture.root(), "HEAD").unwrap().len(), 2);
}

#[test]
fn show_unknown_revision_is_an_error() {
    let fixture = Fixture::new("show_unknown_revision_is_an_error");
    fixture.git_init();
    fixture.write("README.md", "base\n");
    fixture.commit("base");
    assert!(matches!(
        show(fixture.root(), "nope", "README.md"),
        Err(HarnessError::Environment { ref what, .. }) if what.contains("names no commit")
    ));
}

#[test]
fn commits_lists_branch_commits_oldest_first() {
    let (fixture, base) = on_branch("commits_lists_branch_commits_oldest_first");
    fixture.write("b.rs", "fn b() {}\n");
    let head = fixture.commit("add b\n\nWhy: b is needed.");
    let found = commits(fixture.root(), &base).unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].message.trim(), "add a");
    assert_eq!(found[0].files, [PathBuf::from("a.rs")]);
    assert_eq!(found[1].sha, head);
    assert_eq!(found[1].parents.len(), 1);
    assert_eq!(found[1].message.trim(), "add b\n\nWhy: b is needed.");
    assert_eq!(found[1].files, [PathBuf::from("b.rs")]);
}

#[test]
fn commit_history_cost_does_not_grow_one_process_per_commit() {
    let (fixture, base) = on_branch("git_history_cost");
    let first = fixture.git(&["rev-parse", "HEAD"]);
    fixture.commit("empty change");
    fixture.write("b file.rs", "fn b() {}\n");
    let tip = fixture.commit("add b\n\nWhy: b is needed.");
    CALLS.set(0);
    let one = commits_to(fixture.root(), &base, &first).unwrap();
    let short = CALLS.replace(0);
    let all = commits_to(fixture.root(), &base, &tip).unwrap();
    assert_eq!(one, all[..1]);
    assert_eq!(all.len(), 3);
    assert_eq!(all[1].files, Vec::<PathBuf>::new());
    assert_eq!(all[1].message, "empty change\n\n");
    assert_eq!(all[2].files, [PathBuf::from("b file.rs")]);
    assert_eq!(all[2].message, "add b\n\nWhy: b is needed.\n\n");
    assert_eq!(short, 1);
    assert_eq!(
        CALLS.get(),
        short,
        "Git process count for three commits vs one"
    );
}

#[test]
fn history_uses_utf8_even_when_display_uses_utf16() {
    let fixture = Fixture::new("git_history_display_encoding");
    fixture.git_init();
    let base = fixture.commit("base");
    fixture.write("app.rs", "fn start() {}\n");
    let head = fixture.commit("fix: display café");
    fixture.git(&["config", "i18n.logOutputEncoding", "UTF-16"]);
    let history = commits(fixture.root(), &base).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].sha, head);
    assert_eq!(history[0].message, "fix: display café\n\n");
    assert_eq!(history[0].files, [PathBuf::from("app.rs")]);
}

#[test]
fn malformed_history_rejects_the_entire_range() {
    let id = "a".repeat(64);
    let good = format!("\0{id}\0\0root\n\0\nfile\0");
    let parsed = parse_history(&good).unwrap();
    assert_eq!(parsed[0].sha, id);
    for bad in [
        format!("\0{id}\0{}\0message\n\0", "b".repeat(40)),
        format!("\0{id}\0invalid\0message\n\0"),
        format!("\0{id}\0{id}\0message\n\0missing separator\0"),
        format!("\0{id}\0{id}\0message\n\0\npartial"),
        format!("\0{id}\0{id}\0"),
        "\0invalid\0\0message\n\0".to_owned(),
    ] {
        assert!(parse_history(&format!("{good}{bad}")).is_err(), "{bad:?}");
    }
}

#[test]
fn history_preserves_roots_renames_and_merges() {
    let fixture = Fixture::new("git_history_boundaries");
    fixture.git_init();
    let base = fixture.commit("unrelated");
    fixture.git(&["switch", "--quiet", "--orphan", "other"]);
    fixture.write("before", "same contents\n");
    let root = fixture.commit("new root");
    fixture.git(&["mv", "before", "after"]);
    let tip = fixture.commit("rename");
    fixture.git(&["switch", "--quiet", "-c", "side", &root]);
    fixture.write("side", "side change\n");
    fixture.commit("side");
    fixture.git(&["switch", "--quiet", "other"]);
    fixture.git(&["merge", "--quiet", "--no-ff", "-m", "merge side", "side"]);
    let all = commits(fixture.root(), &base).unwrap();
    assert_eq!(all.len(), 4);
    assert_eq!(all[0].sha, root);
    assert_eq!(all[0].parents.len(), 0);
    assert_eq!(all[0].files, [PathBuf::from("before")]);
    let rename = all.iter().find(|c| c.sha == tip).unwrap();
    assert_eq!(
        rename.files,
        [PathBuf::from("after"), PathBuf::from("before")]
    );
    assert_eq!(all[3].parents.len(), 2);
    assert_eq!(all[3].files, Vec::<PathBuf>::new());
    assert_eq!(all[3].message, "merge side\n\n");
    assert_eq!(
        commits(fixture.root(), "HEAD").unwrap(),
        Vec::<Commit>::new()
    );
    commits_to(fixture.root(), &base, "missing").unwrap_err();
}

#[cfg(unix)]
#[test]
fn commit_history_keeps_newlines_tabs_and_spaces_in_paths() {
    let fixture = Fixture::new("git_history_paths");
    fixture.git_init();
    let base = fixture.commit("base");
    let names = ["\nleading", " line\nbreak ", "name\twith tab"];
    for name in names {
        fixture.write(name, "new\n");
    }
    fixture.commit("a message\n\nAnother line.");
    let found = commits(fixture.root(), &base).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].files, names.map(PathBuf::from));
}

#[test]
fn rejects_a_revision_that_reads_as_an_option() {
    let (fixture, _) = on_branch("rejects_a_revision_that_reads_as_an_option");
    assert!(matches!(
        commits(fixture.root(), "--all"),
        Err(HarnessError::Usage(ref text)) if text.contains("is not a revision")
    ));
    assert!(matches!(
        changed_files(fixture.root(), Some("--cached"), Changes::WorkingTree),
        Err(HarnessError::Usage(ref text)) if text.contains("is not a revision")
    ));
}

#[test]
fn main_checkout_of_a_worktree_is_its_origin() {
    let (fixture, base) = on_branch("git_main_checkout_of_a_worktree_is_its_origin");
    let path = fixture.root().join("wt");
    worktree_add(fixture.root(), &path, &base).unwrap();
    let main = std::fs::canonicalize(fixture.root()).unwrap();
    let found = std::fs::canonicalize(main_checkout_of(&path).unwrap()).unwrap();
    assert_eq!(found, main);
    let again = std::fs::canonicalize(main_checkout_of(fixture.root()).unwrap()).unwrap();
    assert_eq!(again, main);
}

#[test]
fn plain_command_drops_attr_source() {
    let command = plain_command(Path::new("."), Index::Drop);
    let removed = command
        .get_envs()
        .any(|(name, value)| name == "GIT_ATTR_SOURCE" && value.is_none());
    assert!(removed);
}

/// A repository with SHA-256 object IDs: 64-hex commits, its own empty tree, and the first-run
/// base [`EMPTY_TREE`] read as that empty tree, so a first run lists every file instead of
/// failing with "bad revision".
#[test]
fn a_sha256_repository_works_end_to_end() {
    let fixture = Fixture::new("git_sha256_repository");
    fixture.git(&["init", "--quiet", "--template=", "--object-format=sha256"]);
    let root = fixture.root();
    assert_eq!(empty_tree(root).unwrap(), EMPTY_TREE_SHA256);
    fixture.write("README.md", "base\n");
    let first = changed_files(root, Some(EMPTY_TREE), Changes::WorkingTree).unwrap();
    assert_eq!(first, [PathBuf::from("README.md")]);
    let base = fixture.commit("base");
    assert!(is_object_id(&base) && base.len() == 64, "{base}");
    fixture.branch("feat/x");
    fixture.write("a.rs", "fn a() {}\n");
    fixture.commit("add a");
    assert_eq!(merge_base(root, "main").unwrap(), Some(base.clone()));
    assert_eq!(
        show(root, &base, "README.md").unwrap().as_deref(),
        Some("base\n")
    );
    let all = changed_files(root, Some(EMPTY_TREE), Changes::WorkingTree).unwrap();
    assert_eq!(all, [PathBuf::from("README.md"), PathBuf::from("a.rs")]);
    let branch = changed_files(root, Some(&base), Changes::WorkingTree).unwrap();
    assert_eq!(branch, [PathBuf::from("a.rs")]);
}

#[test]
fn an_object_id_is_40_or_64_hex_digits() {
    assert!(is_object_id(&"a".repeat(40)));
    assert!(is_object_id(EMPTY_TREE_SHA256));
    assert!(!is_object_id(&"a".repeat(41)));
    assert!(!is_object_id(&"g".repeat(40)));
}

#[test]
fn project_bins_read_only_environment_entries_from_the_current_index() {
    use crate::verify::run_step::{Env, resolve_program, with_project_bins};

    let fixture = Fixture::new("project_bin_index");
    fixture.git_init();
    for index in 0..64 {
        fixture.write(&format!("src/{index}.ts"), "");
    }
    fixture.write("app/node_modules-extra/file", "");
    fixture.write("app/.venv/bin/pytest", "");
    fixture.write("app/Node_Modules/deep/tracked", "");
    fixture.write("node_modules", "tracked file replaced by a directory");
    fixture.git(&["add", "-f", "."]);
    let root = fixture.root();
    std::fs::remove_file(root.join("node_modules")).unwrap();
    let bin = format!("node_modules/.bin/vitest{}", std::env::consts::EXE_SUFFIX);
    fixture.write(&bin, "");
    fixture.write(&format!("app/{bin}"), "");
    let tool = || {
        let env = with_project_bins(Env::new(), (root, &root.join("app")), "vitest").unwrap();
        resolve_program("vitest", &env)
    };
    assert_eq!(tool(), Path::new("vitest"));
    let entries = || tracked_in_folders(root, std::iter::once("node_modules")).unwrap();
    assert_eq!(
        entries(),
        BTreeSet::from([
            PathBuf::from("node_modules"),
            PathBuf::from("app/Node_Modules/deep/tracked"),
        ])
    );

    fixture.git(&["rm", "--cached", "-f", "app/Node_Modules/deep/tracked"]);
    assert_eq!(tool(), root.join("app").join(bin));
    assert_eq!(entries(), BTreeSet::from([PathBuf::from("node_modules")]));
    assert_eq!(tracked_files(root).unwrap().len(), 67);
}

#[test]
fn language_inventory_keeps_git_calls_constant_across_plain_units() {
    use crate::checks::{CheckContext, CheckRun, test_lists};
    use crate::config::project::{DEFAULTS, TestList};

    let fixture = Fixture::new("language_inventory_git_calls");
    fixture.git_init();
    for index in 0..8 {
        fixture.write(&format!("part-{index}/cases"), "keep\ngone\n");
    }
    let base = fixture.commit("test: base");
    for index in 0..8 {
        fixture.write(&format!("part-{index}/cases"), "keep\n");
    }
    let calls = |count: usize| {
        let mut policy = DEFAULTS.clone();
        policy.test_list = (0..count)
            .map(|index| TestList {
                unit: format!("part-{index}"),
                path: format!("part-{index}"),
                argv: vec!["cat".to_owned(), "cases".to_owned()],
                pattern: None,
            })
            .collect();
        let context = CheckContext {
            reading: None,
            project: &policy,
            policy: &policy,
            root: fixture.root(),
            merge_base: Some(&base),
            staged: false,
            ci: false,
            changed_files: &[],
            packages: &[],
            approval: None,
            place: crate::verify::plan::Place::Local,
        };
        CALLS.set(0);
        let output = test_lists::run(&context, &mut CheckRun::default()).unwrap();
        assert_eq!(output.examined, count as u64);
        assert_eq!(output.findings.len(), count);
        for (index, finding) in output.findings.iter().enumerate() {
            assert!(finding.message.contains("`gone`"));
            assert!(finding.message.contains(&format!("part-{index}")));
        }
        CALLS.get()
    };
    // One Git directory lookup, one worktree add and one removal. The last two each read the
    // names of the hooks in the config first.
    assert_eq!(calls(1), 5);
    assert_eq!(calls(8), 5);
}

/// The kept Git must say what a new one says, also about what changed since it started.
#[test]
fn the_kept_reader_answers_as_a_new_git_does() {
    let (fixture, base) = on_branch("the_kept_reader_answers");
    let root = fixture.root();
    let other = Fixture::new("the_kept_reader_other");
    other.git_init();
    other.write("a.txt", "other\n");
    other.commit("other");
    let unknown = "0".repeat(40);
    let ask = || {
        let file = |rev: &str, path: &str| format!("{:?}", show(root, rev, path));
        (
            resolve_all(root, ["HEAD", "HEAD^1", "HEAD^2", "main", "nope"]).unwrap(),
            [&base[..8], "HEAD", "nope", &unknown].map(|rev| commit_of(root, rev).unwrap()),
            [
                file("HEAD", "README.md"),
                file("HEAD", "a.rs"),
                file("HEAD", "b\nc.txt"),
                file("HEAD", "bytes"),
                file("HEAD", "empty"),
                file("HEAD", "none"),
                file("HEAD", ""),
                file("nope", "README.md"),
                file(&unknown, "README.md"),
            ],
            show(other.root(), "HEAD", "a.txt").unwrap(),
        )
    };
    // Each change is made while the reader runs.
    let edits: [&dyn Fn(); 5] = [
        &|| (),
        &|| {
            fixture.write("a.rs", "fn b() {}\n");
            fixture.write("b\nc.txt", "line break\n");
            fixture.write("empty", "");
            std::fs::write(root.join("bytes"), b"\xff\0\n\nHEAD missing\n").unwrap();
            fixture.commit("next");
        },
        &|| drop(fixture.git(&["pack-refs", "--all"])),
        &|| drop(fixture.git(&["repack", "-a", "-d", "-q"])),
        &|| drop(fixture.git(&["checkout", "-q", "--detach", "main"])),
    ];
    let mut seen = Vec::new();
    let _guard = ONE_READER.lock().unwrap();
    reader::serve(root);
    for edit in edits {
        edit();
        CALLS.set(0);
        seen.push(ask());
        reader::stop();
        assert_eq!(seen.last(), Some(&ask()));
        reader::serve(root);
        assert_eq!(
            resolve_all(root, ["HEAD"]).unwrap(),
            [Some(head_of(&fixture))]
        );
    }
    reader::stop();
    assert_ne!(seen[0], seen[1]);
}

fn head_of(fixture: &Fixture) -> String {
    fixture.git(&["rev-parse", "HEAD"])
}

/// A process has one reader. Without this lock a test ends the one of another test.
static ONE_READER: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn the_kept_reader_starts_git_once_for_many_questions() {
    let (fixture, base) = on_branch("the_kept_reader_starts_once");
    let root = fixture.root();
    let _guard = ONE_READER.lock().unwrap();
    reader::serve(root);
    CALLS.set(0);
    for _ in 0..3 {
        assert_eq!(commit_of(root, "main").unwrap(), Some(base.clone()));
        assert_eq!(resolve_all(root, ["HEAD^1"]).unwrap(), [Some(base.clone())]);
        assert_eq!(
            show(root, "HEAD", "a.rs").unwrap().as_deref(),
            Some("fn a() {}\n")
        );
    }
    assert_eq!(CALLS.replace(0), 1);
    // The reader knows that the file is absent. Git says why.
    assert_eq!(show(root, "HEAD", "none").unwrap(), None);
    assert_eq!(CALLS.replace(0), 1);
    reader::stop();
}

/// An older Git ends at once, and a killed one leaves a broken pipe. A new Git then answers.
#[test]
fn a_reader_that_ends_changes_no_answer() {
    let (fixture, base) = on_branch("a_reader_that_ends");
    let root = fixture.root();
    let _guard = ONE_READER.lock().unwrap();
    reader::serve(root);
    assert_eq!(commit_of(root, "main").unwrap(), Some(base.clone()));
    reader::kill();
    assert_eq!(commit_of(root, "main").unwrap(), Some(base));
    assert_eq!(commit_of(root, "nope").unwrap(), None);
    reader::stop();
}
