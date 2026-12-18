//! The tests of the `git` module, in their own file.

use super::*;
use crate::fixture::Fixture;

thread_local! {
    // Count only helpers on the calling thread. Other tests create repositories in parallel.
    pub(super) static CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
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
    worktree_remove(fixture.root(), &path).unwrap();
    assert!(!path.exists());
    assert_eq!(
        fixture
            .git(&["worktree", "list", "--porcelain"])
            .lines()
            .count(),
        3
    );
    worktree_remove(fixture.root(), &path).unwrap();
}

fn on_branch(name: &str) -> (Fixture, String) {
    let fixture = Fixture::new(name);
    fixture.git_init();
    fixture.write("README.md", "base\n");
    let base = fixture.commit("base");
    fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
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
fn commit_range_ignores_working_tree() {
    let (fixture, base) = on_branch("commit_range_ignores_working_tree");
    fixture.write("a.rs", "fn edited() {}\n");
    fixture.write("b.rs", "fn b() {}\n");
    let text = diff_commits(fixture.root(), &base, "HEAD").unwrap();
    assert!(text.contains("+fn a() {}"), "{text}");
    assert!(!text.contains("edited"), "{text}");
    let files = changed_commits(fixture.root(), &base, "HEAD").unwrap();
    assert_eq!(files, [PathBuf::from("a.rs")]);
}

#[test]
fn is_clean_sees_untracked_files() {
    let (fixture, _) = on_branch("is_clean_sees_untracked_files");
    assert!(is_clean(fixture.root()).unwrap());
    fixture.write("new.rs", "fn n() {}\n");
    assert!(!is_clean(fixture.root()).unwrap());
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

/// A present file needs one read after the commit lookup. The other answers do not change.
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
    assert_eq!(CALLS.replace(0), 2, "one commit lookup and one read");
    assert_eq!(show(root, "main", "docs/nope").unwrap(), None);
    assert_eq!(CALLS.replace(0), 3);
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
    assert_eq!(found[1].parents, 1);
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
    assert_eq!(all[0].parents, 0);
    assert_eq!(all[0].files, [PathBuf::from("before")]);
    let rename = all.iter().find(|c| c.sha == tip).unwrap();
    assert_eq!(
        rename.files,
        [PathBuf::from("after"), PathBuf::from("before")]
    );
    assert_eq!(all[3].parents, 2);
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
fn tree_of_names_folders_only() {
    let (fixture, base) = on_branch("git_tree_of_names_folders_only");
    fixture.write("sub/b.rs", "fn b() {}\n");
    fixture.commit("add sub");
    let tree = fixture.git(&["rev-parse", "HEAD:sub"]);
    assert_eq!(tree_of(fixture.root(), "HEAD", "sub").unwrap(), Some(tree));
    assert_eq!(tree_of(fixture.root(), "HEAD", "a.rs").unwrap(), None);
    assert_eq!(tree_of(fixture.root(), &base, "sub").unwrap(), None);
    match tree_of(fixture.root(), "--all", "sub") {
        Err(HarnessError::Usage(text)) => assert!(text.contains("--all"), "{text}"),
        other => panic!("expected a usage error, got {other:?}"),
    }
}

#[test]
fn is_clean_at_reads_one_folder() {
    let (fixture, _) = on_branch("git_is_clean_at_reads_one_folder");
    fixture.write("sub/b.rs", "fn b() {}\n");
    assert!(!is_clean_at(fixture.root(), "sub").unwrap());
    assert!(is_clean_at(fixture.root(), "other").unwrap());
    fixture.commit("add sub");
    fixture.write("a.rs", "fn a() { }\n");
    assert!(is_clean_at(fixture.root(), "sub").unwrap());
    assert!(!is_clean_at(fixture.root(), "a.rs").unwrap());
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

/// Review finding 7: the trusted default branch is `origin/HEAD`, else the first branch that
/// exists of `init.defaultBranch`, `main` and `master`; no file of the working tree names it.
#[test]
fn the_trusted_default_branch_comes_from_git() {
    let fixture = Fixture::new("git_trusted_default_branch");
    fixture.git_init();
    let root = fixture.root();
    assert_eq!(trusted_default_branch(root), "main");
    fixture.write("a.md", "a\n");
    fixture.commit("a");
    fixture.git(&["branch", "--quiet", "-m", "master"]);
    assert_eq!(trusted_default_branch(root), "master");
    fixture.git(&["branch", "--quiet", "trunk"]);
    assert_eq!(trusted_default_branch(root), "master");
    fixture.git(&["config", "init.defaultBranch", "trunk"]);
    assert_eq!(trusted_default_branch(root), "trunk");
    fixture.git(&["update-ref", "refs/remotes/origin/dev", "HEAD"]);
    fixture.git(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/dev",
    ]);
    assert_eq!(trusted_default_branch(root), "dev");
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
    fixture.git(&["switch", "--quiet", "-c", "feat/x"]);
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
    // One Git directory lookup, one worktree add and one removal.
    assert_eq!(calls(1), 3);
    assert_eq!(calls(8), 3);
}

#[test]
fn inventory_reads_many_sources_with_constant_git_calls() {
    use crate::checks::test_integrity::merge_base::Revision;

    let fixture = Fixture::new("inventory_reads_many_sources_with_constant_git_calls");
    fixture.git_init();
    for index in 0..24 {
        fixture.write(&format!("part {index}.rs"), &format!("content {index}\n\n"));
    }
    let base = fixture.commit("base");
    let calls = |count| {
        CALLS.set(0);
        let revision = Revision::new(fixture.root(), &base).unwrap();
        for index in 0..count {
            let path = PathBuf::from(format!("part {index}.rs"));
            let text = revision.text(&path).unwrap().unwrap();
            assert_eq!(text, format!("content {index}\n\n"));
        }
        assert!(revision.text(Path::new("absent.rs")).unwrap().is_none());
        CALLS.get()
    };
    // One ls-tree and one cat-file.
    assert_eq!(calls(1), 2);
    assert_eq!(calls(24), 2);
}

#[test]
fn inventory_keeps_the_tree_it_listed_when_a_ref_moves() {
    use crate::checks::test_integrity::merge_base::Revision;

    let (fixture, _) = on_branch("inventory_keeps_the_tree_it_listed_when_a_ref_moves");
    let revision = Revision::new(fixture.root(), "HEAD").unwrap();
    fixture.write("a.rs", "replacement");
    fixture.commit("replace a");
    assert_eq!(
        revision.text(Path::new("a.rs")).unwrap().as_deref(),
        Some("fn a() {}\n")
    );
}

#[cfg(unix)]
#[test]
fn inventory_keeps_raw_names_separate_from_text_names() {
    use crate::checks::test_integrity::merge_base::Revision;
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let fixture = Fixture::new("inventory_keeps_raw_names_separate_from_text_names");
    fixture.git_init();
    fixture.write("a\u{fffd}.rs", "text");
    fixture.write("tab\tand\nnewline.rs", "other");
    fixture.commit("files");
    let raw = OsStr::from_bytes(b"a\xff.rs");
    let id = fixture.git(&["rev-parse", "HEAD:tab\tand\nnewline.rs"]);
    let mut add = Command::new("git");
    add.args(["update-index", "--add", "--cacheinfo", "100644", &id])
        .arg(raw);
    crate::fixture::isolate(&mut add, fixture.root());
    assert!(add.current_dir(fixture.root()).status().unwrap().success());
    fixture.git(&["commit", "-qm", "add raw name"]);
    let revision = Revision::new(fixture.root(), "HEAD").unwrap();
    for (name, expected) in [
        (raw, "other"),
        (OsStr::new("a\u{fffd}.rs"), "text"),
        (OsStr::new("tab\tand\nnewline.rs"), "other"),
    ] {
        assert_eq!(
            revision.text(Path::new(name)).unwrap().as_deref(),
            Some(expected)
        );
    }
}

#[test]
fn inventory_reuses_the_reader_for_changed_manifests() {
    use crate::checks::{CheckContext, test_integrity};
    use crate::config::project::DEFAULTS;
    use crate::verify::plan::Place;

    let fixture = Fixture::new("inventory_reuses_the_reader_for_changed_manifests");
    fixture.git_init();
    fixture.write(
        "Cargo.toml",
        "[workspace]\nmembers=['crates/*']\nresolver='3'\n",
    );
    let manifest = |i| format!("[package]\nname='p{i}'\nedition='2024'\n");
    for i in 0..6 {
        fixture.write(&format!("crates/p{i}/Cargo.toml"), &manifest(i));
        fixture.write(&format!("crates/p{i}/src/lib.rs"), "#[test] fn kept() {}\n");
    }
    let base = fixture.commit("workspace");
    let calls = |count| {
        for i in 0..count {
            let text = format!("{}[lib]\ntest=false\n", manifest(i));
            fixture.write(&format!("crates/p{i}/Cargo.toml"), &text);
        }
        CALLS.set(0);
        let checked = test_integrity::compare(&CheckContext {
            root: fixture.root(),
            merge_base: Some(&base),
            staged: false,
            ci: false,
            changed_files: &[],
            packages: &[],
            approval: None,
            place: Place::Local,
            project: &DEFAULTS,
            policy: &DEFAULTS,
        })
        .unwrap();
        assert_eq!(checked.examined, 6);
        assert_eq!(checked.findings.len(), count, "{checked:?}");
        CALLS.get()
    };
    // The reader plus diff, ls-files and the trailer log.
    assert_eq!(calls(1), 5);
    assert_eq!(calls(6), 5);
}
