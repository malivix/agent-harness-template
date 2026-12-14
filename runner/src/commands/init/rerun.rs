//! An `init` that cannot read a file stops before it writes, and one that fails later can run
//! again: nothing of the project's is lost in between.

use super::*;
use crate::commands::sync::{Mode, run_in as sync_in};
use crate::fixture::Fixture;

const CI: &str = ".github/workflows/ci.yml";
const HOOK: &str = ".githooks/pre-commit";
const SETTINGS: &str = ".claude/settings.json";

fn options() -> Options {
    Options {
        from: Some(source::built_in()),
        yes: true,
        owner: Some("me".to_owned()),
        ..Options::default()
    }
}

fn init(fixture: &Fixture) -> Result<Report, HarnessError> {
    run_in(fixture.root(), &options(), Who::Agent)
}

fn read(fixture: &Fixture, path: &str) -> String {
    std::fs::read_to_string(fixture.root().join(path)).unwrap()
}

/// A git project with its own workflow, hook and deny rule.
fn project(name: &str) -> Fixture {
    let fixture = Fixture::new(name);
    fixture.git_init();
    fixture.write(CI, "name: ours\n");
    fixture.write(HOOK, "#!/bin/sh\necho ours\n");
    fixture.write(
        SETTINGS,
        "{\"permissions\":{\"deny\":[\"Read(./prod/**)\"]}}",
    );
    fixture
}

fn assert_ours(fixture: &Fixture) {
    assert_eq!(read(fixture, CI), "name: ours\n");
    assert_eq!(read(fixture, HOOK), "#!/bin/sh\necho ours\n");
    assert!(read(fixture, SETTINGS).contains("Read(./prod/**)"));
}

#[test]
fn a_file_init_cannot_parse_stops_it_before_it_writes() {
    for (index, (path, text)) in [
        (SETTINGS, "// mine\n{}"),
        (SETTINGS, "[]"),
        (".codex/hooks.json", "{"),
        (".codex/config.toml", "model = \n"),
        ("harness/project.toml", "name = \n"),
    ]
    .into_iter()
    .enumerate()
    {
        let fixture = Fixture::new(&format!("rerun_parse_{index}"));
        fixture.git_init();
        fixture.write(path, text);
        let error = init(&fixture).unwrap_err();
        assert_eq!(error.exit_code(), ExitCode::Config, "{error}");
        let told = error.to_string();
        assert!(told.contains(path), "{told}");
        assert!(told.contains("harness init"), "{told}");
        let status = fixture.git(&["status", "--porcelain", "--untracked-files=all"]);
        assert_eq!(status, format!("?? {path}"));
    }
}

/// A byte order mark or an empty file is no reason to stop, and no rule is lost to one.
#[test]
fn a_byte_order_mark_or_an_empty_file_is_read() {
    let rule = "{\"permissions\":{\"deny\":[\"Read(./prod/**)\"]}}";
    let marked = Fixture::new("rerun_bom");
    marked.write(SETTINGS, &format!("\u{feff}{rule}"));
    marked.write(".codex/hooks.json", "\u{feff}{}");
    marked.write(
        ".codex/config.toml",
        "\u{feff}sandbox_mode = \"read-only\"\n",
    );
    init(&marked).unwrap();
    assert!(read(&marked, SETTINGS).contains("Read(./prod/**)"));
    let config = read(&marked, ".codex/config.toml");
    let config: toml::Table = config.parse().unwrap();
    assert_eq!(config["sandbox_mode"].as_str(), Some("read-only"));
    let check = sync_in(marked.root(), Mode::Check).unwrap();
    assert_eq!(check.code, ExitCode::Success, "{:?}", check.lines);

    let empty = Fixture::new("rerun_empty");
    for path in [SETTINGS, ".codex/hooks.json", ".codex/config.toml"] {
        empty.write(path, "\n");
    }
    init(&empty).unwrap();
}

/// A file an earlier version wrote, with the byte order mark behind its block, heals.
#[test]
fn a_byte_order_mark_behind_the_codex_block_goes() {
    let fixture = Fixture::new("rerun_bom_behind");
    init(&fixture).unwrap();
    let block = read(&fixture, ".codex/config.toml");
    fixture.write(
        ".codex/config.toml",
        &format!("{block}\n\u{feff}model = \"m\"\n"),
    );
    sync_in(fixture.root(), Mode::Write).unwrap();
    let config: toml::Table = read(&fixture, ".codex/config.toml").parse().unwrap();
    assert_eq!(config["model"].as_str(), Some("m"));
}

/// Where init stops half way, sync refuses to go on from there, and init runs again.
#[test]
fn a_failed_init_runs_again_and_loses_nothing() {
    let fixture = project("rerun_failed_init");
    let map = "# Mine\n\n## Testing\n\nOurs.\n";
    fixture.write("AGENTS.md", map);

    // A folder where init wants to write makes it fail after the project file is written.
    std::fs::create_dir_all(fixture.root().join("harness/harness.lock")).unwrap();
    init(&fixture).unwrap_err();
    assert!(fixture.root().join("harness/project.toml").is_file());
    let refused = sync_in(fixture.root(), Mode::Write)
        .unwrap_err()
        .to_string();
    assert!(refused.contains("harness init"), "{refused}");
    assert_ours(&fixture);
    std::fs::remove_dir(fixture.root().join("harness/harness.lock")).unwrap();
    init(&fixture).unwrap();
    assert_ours(&fixture);
    assert!(read(&fixture, &format!("{HOOK}.harness-new")).contains("verify fast"));
    let file = read(&fixture, "harness/project.toml");
    assert!(file.contains("\"Read(./prod/**)\""), "{file}");
    assert!(file.contains("\"Testing\""), "{file}");
    assert!(!fixture.root().join(".harness").exists());
    sync_in(fixture.root(), Mode::Write).unwrap();
    assert_ours(&fixture);
}

/// `--vcs git` before `git init` installs everything and names the step left.
#[test]
fn git_may_come_after_init() {
    for who in [Who::Agent, Who::Person] {
        let folder = std::env::temp_dir().join(format!(
            "harness-init-before-git-{who:?}-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&folder).unwrap();
        let answers = Options {
            vcs: Some("git".to_owned()),
            ..options()
        };
        let report = run_in(&folder, &answers, who);
        std::fs::remove_dir_all(&folder).unwrap();
        let text = report.unwrap().lines.join("\n");
        assert!(
            text.contains("git config core.hooksPath .githooks"),
            "{text}"
        );
    }
}

fn make_nested_project(name: &str, who: Who) -> (Fixture, String, Report) {
    let parent = Fixture::new(name);
    parent.git_init();
    parent.git(&["switch", "-c", "outer"]);
    let outer = Options {
        owner: Some("outer-owner".to_owned()),
        ..options()
    };
    run_in(parent.root(), &outer, Who::Agent).unwrap();
    let settings = read(&parent, PROJECT).replace("setup = []", "setup = ['echo outer-only']");
    assert!(settings.contains("echo outer-only"));
    parent.write(PROJECT, &settings);
    parent.commit("outer settings");
    parent.write("child/README.md", "child\n");
    let config = read(&parent, ".git/config");
    let answers = Options {
        vcs: Some("git".to_owned()),
        ..options()
    };
    let report = run_in(&parent.root().join("child"), &answers, who).unwrap();
    (parent, config, report)
}

#[test]
fn nested_init_leaves_parent_hooks_alone() {
    let (parent, original, report) = make_nested_project("init_nested_hooks", Who::Person);
    assert_eq!(read(&parent, ".git/config"), original);
    assert!(
        report
            .lines
            .iter()
            .any(|line| line.contains("after `git init`")),
        "{report:?}"
    );
}

#[test]
fn nested_init_uses_the_child_branch_default() {
    let (parent, _, _) = make_nested_project("init_nested_branch", Who::Agent);
    let project = crate::config::project::Project::load(&parent.root().join("child")).unwrap();
    assert_eq!(project.workspace.default_branch.as_deref(), Some("main"));
}

#[test]
fn nested_init_keeps_the_parent_out_of_generated_ci() {
    let (parent, _, _) = make_nested_project("init_nested_ci", Who::Agent);
    let child = parent.root().join("child");
    let ci = std::fs::read_to_string(child.join(CI)).unwrap();
    assert!(ci.contains("harness verify fast --ci") && !ci.contains("outer-only"));
    let owners = std::fs::read_to_string(child.join(".github/CODEOWNERS")).unwrap();
    assert!(owners.contains("@me") && !owners.contains("outer-owner"));
}

#[test]
fn nested_init_stops_before_writing_with_an_empty_git_folder() {
    let parent = Fixture::new("init_nested_interrupted");
    parent.git_init();
    run_in(parent.root(), &options(), Who::Agent).unwrap();
    parent.commit("settings on main");
    let child = parent.root().join("child");
    std::fs::create_dir_all(child.join(".git")).unwrap();
    let config = read(&parent, ".git/config");
    let error = run_in(&child, &options(), Who::Person).unwrap_err();
    assert!(error.to_string().contains("checkout root"), "{error}");
    assert!(!child.join("harness").exists());
    assert_eq!(read(&parent, ".git/config"), config);
}
