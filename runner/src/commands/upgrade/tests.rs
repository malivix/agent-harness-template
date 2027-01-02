use super::*;
use crate::commands::init::{self, Options};
use crate::fixture::Fixture;
use crate::scaffold::lock::Class;

mod adopt;
mod light;
mod placement;
mod preflight;

const AGENTS: &str =
    "<!-- harness:managed:start -->\n# {{project.name}}\n<!-- harness:managed:end -->\n";

/// A small template source of `version` with `docs` files, beside the shipped core pack.
fn source_at(fixture: &Fixture, dir: &str, version: &str, docs: &[(&str, &str)]) -> Source {
    fixture.write(&format!("{dir}/VERSION"), &format!("{version}\n"));
    fixture.write(&format!("{dir}/template/AGENTS.md"), AGENTS);
    fixture.write(
        &format!("{dir}/template/harness/project.toml"),
        include_str!("../../../../template/harness/project.toml"),
    );
    fixture.write(
        &format!("{dir}/template/harness/policy.toml"),
        include_str!("../../../../template/harness/policy.toml"),
    );
    fixture.write(
        &format!("{dir}/packs/core/pack.toml"),
        include_str!("../../../../packs/core/pack.toml"),
    );
    fixture.write(
        &format!("{dir}/harness-template.toml"),
        "version = 1\nlocal = [\"harness/project.toml\", \"harness/policy.toml\"]\n",
    );
    for (path, text) in docs {
        fixture.write(&format!("{dir}/template/{path}"), text);
    }
    source::open(&fixture.root().join(dir)).unwrap()
}

fn read(fixture: &Fixture, path: &str) -> String {
    std::fs::read_to_string(fixture.root().join("app").join(path)).unwrap()
}

/// A project installed from v1 with two local edits, and the v2 source with a rename.
fn v1_project_and_v2(fixture: &Fixture) -> (PathBuf, Source) {
    let v1 = source_at(
        fixture,
        "v1",
        "0.1.0",
        &[
            ("docs/a.md", "a1\n"),
            ("docs/b.md", "b1\n"),
            ("docs/gone.md", "g1\n"),
            ("docs/kept-gone.md", "k1\n"),
        ],
    );
    let root = fixture.root().join("app");
    std::fs::create_dir_all(&root).unwrap();
    let options = Options {
        from: Some(v1.dir),
        packs: Some(Vec::new()),
        yes: true,
        ..Options::default()
    };
    init::run_in(&root, &options).unwrap();
    fixture.write("app/docs/b.md", "b local\n");
    fixture.write("app/docs/kept-gone.md", "k local\n");
    let v2 = source_at(
        fixture,
        "v2",
        "0.2.0",
        &[
            ("docs/a2.md", "a2\n"),
            ("docs/b.md", "b2\n"),
            ("docs/c.md", "c2\n"),
        ],
    );
    fixture.write(
        "v2/migrations/0.2.0.toml",
        "version = 1\n[[rename]]\nfrom = \"docs/a.md\"\nto = \"docs/a2.md\"\n",
    );
    (root, v2)
}

#[test]
fn v1_to_v2_updates_keeps_edits_and_removes_dropped_files() {
    let fixture = Fixture::new("upgrade_v1_v2");
    let (root, v2) = v1_project_and_v2(&fixture);
    let check = run_in(&root, &v2, Mode::Check).unwrap();
    let planned = check.lines().join("\n");
    assert_eq!(check.code, ExitCode::Failed, "{planned}");
    for line in [
        "migrate: 0.2.0 would run",
        "skip-edited  docs/b.md",
        "add          docs/c.md",
        "remove       docs/gone.md",
        "leave-edited docs/kept-gone.md",
    ] {
        assert!(planned.contains(line), "{line} in\n{planned}");
    }
    assert_eq!(
        read(&fixture, "docs/gone.md"),
        "g1\n",
        "check changes nothing"
    );

    let report = run_in(&root, &v2, Mode::Apply).unwrap();
    let text = report.lines().join("\n");
    assert!(
        text.contains("migrate: renamed docs/a.md to docs/a2.md"),
        "{text}"
    );
    assert!(text.contains("update       docs/a2.md"), "{text}");
    assert_eq!(read(&fixture, "docs/a2.md"), "a2\n");
    assert_eq!(read(&fixture, "docs/b.md"), "b local\n");
    assert_eq!(read(&fixture, "docs/b.md.harness-new"), "b2\n");
    assert_eq!(read(&fixture, "docs/c.md"), "c2\n");
    assert!(!root.join("docs/gone.md").exists());
    assert_eq!(read(&fixture, "docs/kept-gone.md"), "k local\n");
    let lock = Lock::load(&root).unwrap().unwrap();
    assert_eq!(lock.template_version, "0.2.0");
    assert_eq!(
        lock.entry("docs/a2.md").map(|entry| entry.class),
        Some(Class::Template)
    );
    assert!(lock.entry("docs/gone.md").is_none() && lock.entry("docs/kept-gone.md").is_none());
    let outputs = crate::sync::render(&root).unwrap();
    assert_eq!(crate::sync::drift(&root, &outputs), Vec::<String>::new());

    // A kept local edit against an unchanged template is no drift.
    std::fs::remove_file(root.join("docs/b.md.harness-new")).unwrap();
    let again = run_in(&root, &v2, Mode::Check).unwrap();
    assert_eq!(again.code, ExitCode::Success, "{:?}", again.lines());
    assert_eq!(read(&fixture, "docs/b.md"), "b local\n");
}

#[test]
fn preview_names_pending_copies_even_when_the_template_is_current() {
    let fixture = Fixture::new("upgrade_pending_copy");
    let (root, v2) = v1_project_and_v2(&fixture);
    run_in(&root, &v2, Mode::Apply).unwrap();
    let lock = read(&fixture, "harness/harness.lock");
    fixture.write("app/unrelated.harness-new", "outside the lock\n");
    let preview = run_in(&root, &v2, Mode::Check).unwrap();
    assert_eq!(preview.code, ExitCode::Success, "{:?}", preview.lines());
    assert!(
        preview
            .lines()
            .iter()
            .any(|line| line == "upgrade: review docs/b.md.harness-new"),
        "{:?}",
        preview.lines()
    );
    assert_eq!(read(&fixture, "docs/b.md"), "b local\n");
    assert_eq!(read(&fixture, "docs/b.md.harness-new"), "b2\n");
    assert_eq!(read(&fixture, "harness/harness.lock"), lock);
    fixture.write("app/harness/gates.toml.harness-new", "pack changes\n");
    let several = run_in(&root, &v2, Mode::Check).unwrap();
    assert!(
        several
            .lines()
            .iter()
            .any(|line| line.contains("review 2 copies")),
        "{:?}",
        several.lines()
    );
    for path in ["docs/b.md.harness-new", "harness/gates.toml.harness-new"] {
        std::fs::remove_file(root.join(path)).unwrap();
    }
    let after = run_in(&root, &v2, Mode::Check).unwrap();
    assert_eq!(after.code, ExitCode::Success);
    assert!(!after.lines().join("\n").contains(".harness-new"));
}

#[test]
fn a_project_without_a_lock_is_a_usage_error() {
    let fixture = Fixture::new("upgrade_no_lock");
    let source = source_at(&fixture, "v1", "0.1.0", &[]);
    let error = run_in(fixture.root(), &source, Mode::Check).unwrap_err();
    assert!(matches!(error, HarnessError::Usage(_)), "{error}");
    assert!(matches!(
        parse(&["--from".to_owned()]),
        Err(HarnessError::Usage(_))
    ));
    assert_eq!(
        parse(&["dir".to_owned(), "--check".to_owned()]).unwrap(),
        (Some(PathBuf::from("dir")), Mode::Check)
    );
}

#[test]
fn pack_units_never_give_a_glob_as_a_unit_folder() {
    let fixture = Fixture::new("upgrade_pack_units");
    fixture.write("services/api/go.mod", "module api\n");
    fixture.write("services/worker/go.mod", "module worker\n");
    let mut project = crate::config::project::Project::default();
    let unit = |name: &str, path: &str, packs: &[&str]| crate::config::project::Unit {
        name: name.to_owned(),
        path: path.to_owned(),
        packs: packs.iter().map(|pack| (*pack).to_owned()).collect(),
    };
    project.units = vec![
        unit("web", "apps/web/**", &["typescript"]),
        unit("services", "services/*", &["go"]),
        unit("docs", "docs", &[]),
    ];
    let found: Vec<(String, String, Vec<String>)> = pack_units(fixture.root(), &project)
        .unwrap()
        .into_iter()
        .map(|(found, packs)| (found.name, found.path, packs.to_vec()))
        .collect();
    let row = |name: &str, path: &str, pack: &str| {
        (name.to_owned(), path.to_owned(), vec![pack.to_owned()])
    };
    assert_eq!(
        found,
        [
            row("web", "apps/web", "typescript"),
            row("api", "services/api", "go"),
            row("worker", "services/worker", "go"),
        ]
    );
}

/// An upgrade never deletes a real folder that stands where the template has a link: the
/// plan says skip-edited, and the report says how to settle it.
#[test]
fn upgrade_keeps_a_real_folder_where_the_template_wants_a_link() {
    let fixture = Fixture::new("upgrade_keeps_a_real_skills_folder");
    let root = fixture.root().join("app");
    std::fs::create_dir_all(&root).unwrap();
    let options = Options {
        from: Some(source::built_in()),
        yes: true,
        ..Options::default()
    };
    init::run_in(&root, &options).unwrap();
    let skills = root.join(".claude/skills");
    assert!(
        std::fs::symlink_metadata(&skills)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    std::fs::remove_file(&skills).unwrap();
    fixture.write("app/.claude/skills/mine/SKILL.md", "my skill\n");
    let source = source::open(&source::built_in()).unwrap();
    let check = run_in(&root, &source, Mode::Check).unwrap();
    let planned = check.lines().join("\n");
    assert!(planned.contains("skip-edited  .claude/skills"), "{planned}");
    let report = run_in(&root, &source, Mode::Apply).unwrap();
    let text = report.lines().join("\n");
    assert_eq!(read(&fixture, ".claude/skills/mine/SKILL.md"), "my skill\n");
    assert!(text.contains(".claude/skills is a real folder"), "{text}");
    assert!(!root.join(".claude/skills.harness-new").exists());
}

#[test]
fn an_upgrade_keeps_the_existing_decision_policy() {
    for name in ["upgrade_old_policy", "upgrade_own_decisions"] {
        let fixture = Fixture::new(name);
        let (root, v2) = v1_project_and_v2(&fixture);
        let path = "harness/policy.toml";
        let original = read(&fixture, path);
        let (old, _) = original
            .split_once("# Name the reviewer in CODEOWNERS.")
            .unwrap();
        let mut policy = old.to_owned();
        if name == "upgrade_own_decisions" {
            policy.push_str(
                "\n[[deny_content]]\nid = 'own'\ntier = 'T3'\npaths = ['design/*.md']\n\
                 adds_line = 'approved'\nreason = 'local policy'\n",
            );
        }
        fixture.write(&format!("app/{path}"), &policy);
        for mode in [Mode::Check, Mode::Apply] {
            run_in(&root, &v2, mode).unwrap();
            assert_eq!(read(&fixture, path), policy);
        }
    }
}

/// The project's policy file is its own: an upgrade leaves it, and says in both modes which of
/// the template's refusals it lacks. The notice alone makes no upgrade due.
#[test]
fn upgrade_names_the_refusals_the_policy_lacks() {
    let fixture = Fixture::new("upgrade_policy_notice");
    let (root, v2) = v1_project_and_v2(&fixture);
    run_in(&root, &v2, Mode::Apply).unwrap();
    let path = "harness/policy.toml";
    let ours =
        read(&fixture, path).replace("create|new|delete|delete-asset", "create|new|delete-asset");
    fixture.write(&format!("app/{path}"), &ours);
    let check = run_in(&root, &v2, Mode::Check).unwrap();
    let applied = run_in(&root, &v2, Mode::Apply).unwrap();
    for report in [&check, &applied] {
        let notes: Vec<_> = report
            .lines()
            .into_iter()
            .filter(|line| line.contains("rules to copy: publish-package."))
            .collect();
        assert_eq!(notes.len(), 1, "{:?}", report.lines());
    }
    assert_eq!(check.code, applied.code, "{:?}", check.lines());
    assert_eq!(read(&fixture, path), ours);
}

/// The pack list is the one `harness sync` compiles rules for, not the lock's, which `init`
/// wrote and nothing updates.
#[test]
fn the_notice_uses_the_packs_of_the_project_file() {
    let fixture = Fixture::new("upgrade_policy_notice_packs");
    let (root, v2) = v1_project_and_v2(&fixture);
    let path = "harness/policy.toml";
    let ours = read(&fixture, path).replace("[\"cargo publish\"]", "[\"cargo yank\"]");
    fixture.write(&format!("app/{path}"), &ours);
    assert_eq!(
        policy_notice::with_project(&root, &v2, crate::config::project::Project::load(&root)),
        Vec::<String>::new()
    );
    let project_path = "harness/project.toml";
    let project = read(&fixture, project_path);
    let line = project
        .lines()
        .find(|line| line.starts_with("packs = "))
        .unwrap();
    let edited = project.replacen(line, "packs = [\"core\", \"rust\"]", 1);
    fixture.write(&format!("app/{project_path}"), &edited);
    let lines =
        policy_notice::with_project(&root, &v2, crate::config::project::Project::load(&root));
    assert!(lines[0].contains("rules to copy: publish."), "{lines:?}");
}

/// A newer template may hold a policy key this runner does not know. The upgrade still runs to
/// its end and says that it compared nothing.
#[test]
fn an_unreadable_policy_never_stops_the_upgrade() {
    let fixture = Fixture::new("upgrade_policy_notice_unreadable");
    let (root, v2) = v1_project_and_v2(&fixture);
    let newer = include_str!("../../../../template/harness/policy.toml").to_owned()
        + "\n[future]\nkey = 1\n";
    fixture.write("v2/template/harness/policy.toml", &newer);
    for mode in [Mode::Check, Mode::Apply] {
        let report = run_in(&root, &v2, mode).unwrap();
        let text = report.lines().join("\n");
        assert!(
            text.contains("could not compare harness/policy.toml"),
            "{text}"
        );
    }
    let lock = Lock::load(&root).unwrap().unwrap();
    assert_eq!(lock.template_version, "0.2.0");
}

/// Runs `git args` in `dir` with the settings of the test only.
fn git_in(dir: &Path, args: &[&str]) {
    let mut command = std::process::Command::new("git");
    let output = crate::scaffold::source::own_repo(&mut command)
        .current_dir(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.test"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}");
}

/// Makes `source` a clone of `url` that has the commit it returns.
fn publish(source: &Source, url: &str) -> String {
    git_in(&source.dir, &["init", "--quiet"]);
    git_in(&source.dir, &["add", "-A"]);
    git_in(&source.dir, &["commit", "--quiet", "-m", "v2"]);
    git_in(&source.dir, &["remote", "add", "origin", url]);
    git_in(&source.dir, &["update-ref", ORIGIN_MAIN, "HEAD"]);
    source.published_commit().unwrap()
}

const ORIGIN_MAIN: &str = "refs/remotes/origin/main";

/// Sets `[harness] key` in the project file of `app`.
fn set_harness(fixture: &Fixture, key: &str, value: &str) {
    let path = "harness/project.toml";
    let value = crate::pack::render::string(value);
    let edited = crate::scaffold::toml_text::set_key(&read(fixture, path), "harness", key, &value);
    fixture.write(&format!("app/{path}"), &edited);
}

/// The upgrade proposes a new pin. Only a sync after the merge installs it.
#[test]
fn the_trusted_runner_checks_the_upgrade_until_merge() {
    let fixture = Fixture::new("upgrade_runner_after_merge");
    let (root, v2) = v1_project_and_v2(&fixture);
    let url = "https://example.test/org/template";
    let commit = publish(&v2, url);
    let git = |args: &[&str]| git_in(&root, args);
    let file = "harness/project.toml";
    let project = read(&fixture, file).replace("vcs = \"none\"", "vcs = \"git\"");
    fixture.write(&format!("app/{file}"), &project);
    for (key, value) in [("template_repo", url), ("runner_rev", &"a".repeat(40))] {
        set_harness(&fixture, key, value);
    }
    git(&["init", "--quiet", "-b", "main"]);
    crate::commands::sync::run_in(&root, crate::commands::sync::Mode::Write).unwrap();
    git(&["add", "--all"]);
    git(&["commit", "--quiet", "-m", "chore: start"]);
    git(&["switch", "--quiet", "-c", "upgrade"]);

    let check = run_in(&root, &v2, Mode::Check).unwrap().lines().join("\n");
    assert!(
        check.contains("would pin runner_version = \"0.2.0\""),
        "{check}"
    );
    assert!(
        check.contains("merge only the runner settings first"),
        "{check}"
    );
    assert_eq!(read(&fixture, file).matches("0.2.0").count(), 0);
    let done = run_in(&root, &v2, Mode::Apply).unwrap().lines().join("\n");
    assert!(
        done.contains("held: harness/project.toml `harness.runner_rev`"),
        "{done}"
    );
    let ci = read(&fixture, ".github/workflows/ci.yml");
    assert!(
        !ci.contains(&commit) && ci.contains(&"a".repeat(40)),
        "{ci}"
    );
    let pinned = crate::config::project::Project::load(&root).unwrap();
    assert_eq!(pinned.project.runner_version.as_deref(), Some("0.2.0"));
    assert_eq!(pinned.harness.runner_rev, commit);
    git(&["add", "--all"]);
    git(&["commit", "--quiet", "-m", "chore: upgrade"]);
    // As CI compares: the settings of the merge base still have the old pin.
    let rendered = crate::sync::render_held(&root, Some("main")).unwrap();
    assert_eq!(
        crate::sync::drift(&root, &rendered.outputs),
        Vec::<String>::new()
    );
    git(&["switch", "--quiet", "main"]);
    git(&["merge", "--quiet", "--ff-only", "upgrade"]);
    git(&["switch", "--quiet", "-c", "refresh"]);
    crate::commands::sync::run_in(&root, crate::commands::sync::Mode::Write).unwrap();
    let after = read(&fixture, ".github/workflows/ci.yml");
    assert!(
        after.contains(&commit) && !after.contains(&"a".repeat(40)),
        "{after}"
    );
    let refreshed = crate::sync::render_held(&root, Some("main")).unwrap();
    assert_eq!(refreshed.held, Vec::<String>::new());
    assert_eq!(
        crate::sync::drift(&root, &refreshed.outputs),
        Vec::<String>::new()
    );
    let again = run_in(&root, &v2, Mode::Check).unwrap();
    assert_eq!(again.code, ExitCode::Success, "{:?}", again.lines());
}

/// The copied install command moves in the project file before it moves in the workflow.
#[test]
fn an_upgrade_moves_the_commit_in_a_copied_install_line() {
    let fixture = Fixture::new("upgrade_own_install");
    let (root, v2) = v1_project_and_v2(&fixture);
    let url = "https://example.test/org/template";
    let commit = publish(&v2, url);
    let git = |args: &[&str]| git_in(&root, args);
    let file = "harness/project.toml";
    let project = read(&fixture, file).replace("vcs = \"none\"", "vcs = \"git\"");
    fixture.write(&format!("app/{file}"), &project);
    set_harness(&fixture, "template_repo", url);
    set_harness(&fixture, "runner_rev", &"a".repeat(40));
    let start = crate::config::project::Project::load(&root).unwrap();
    let line = crate::sync::ci::install_line(&start);
    assert!(line.contains(&"a".repeat(40)), "{line}");
    let own = |shell: &str| {
        let value = crate::pack::render::string(shell);
        let text = read(&fixture, file);
        let text = crate::scaffold::toml_text::set_key(&text, "ci", "install_harness", &value);
        fixture.write(&format!("app/{file}"), &text);
    };
    own(&line);
    git(&["init", "--quiet", "-b", "main"]);
    crate::commands::sync::run_in(&root, crate::commands::sync::Mode::Write).unwrap();
    git(&["add", "--all"]);
    git(&["commit", "--quiet", "-m", "chore: start"]);
    git(&["switch", "--quiet", "-c", "upgrade"]);
    let done = run_in(&root, &v2, Mode::Apply).unwrap().lines().join("\n");
    assert!(
        done.contains("held: harness/project.toml `ci.install_harness`"),
        "{done}"
    );
    let ci = read(&fixture, ".github/workflows/ci.yml");
    assert!(ci.contains(&line) && !ci.contains(&commit), "{ci}");
    let pinned = crate::config::project::Project::load(&root).unwrap();
    assert_eq!(
        pinned.ci.install_harness,
        line.replace(&"a".repeat(40), &commit)
    );

    // The template folder has no commit to name.
    git_in(&v2.dir, &["update-ref", "-d", ORIGIN_MAIN]);
    let said_with = |merged: &str, shell: &str| {
        git(&["checkout", "--quiet", "main", "--", file]);
        own(shell);
        let now = crate::config::project::Project::load(&root).unwrap();
        let pins = super::pins_for(&now, merged, &v2, "0.1.0").unwrap();
        pins.lines(Mode::Apply).join("\n")
    };
    let said = |shell: &str| said_with(shell, shell);
    let open = said(&line);
    assert!(
        open.contains("in install_harness under [ci] the commit of tag v0.2.0"),
        "{open}"
    );
    assert!(open.contains("in this same pull request"), "{open}");
    let two = said("make install-harness");
    assert!(two.contains("needs two pull requests"), "{two}");
    assert!(!two.contains("in this same pull request"), "{two}");
    // Such a line does not say what it installs.
    assert!(two.contains("When it already installs 0.2.0"), "{two}");
    let (old, new) = (
        "get-harness --version 0.1.0",
        "get-harness --version v0.2.0",
    );
    let waits = said_with(old, new);
    assert!(
        waits.contains("needs two pull requests"),
        "not merged: {waits}"
    );
    assert!(!waits.contains("When it already"), "{waits}");
    for almost in [
        "get-harness 0.2.01",
        "get-harness 10.2.0",
        "get-harness 0.2.0-rc.1",
    ] {
        assert!(said(almost).contains("needs two pull requests"), "{almost}");
    }
    assert_eq!(
        said(new).matches("pull request").count(),
        0,
        "{}",
        said(new)
    );
}

/// The first pull request is merged, so the next check asks only for the second one.
#[test]
fn the_notice_of_two_pull_requests_ends_with_the_first() {
    let fixture = Fixture::new("upgrade_first_merged");
    let (root, v2) = v1_project_and_v2(&fixture);
    let git = |args: &[&str]| git_in(&root, args);
    let file = "harness/project.toml";
    let project = read(&fixture, file).replace("vcs = \"none\"", "vcs = \"git\"");
    let with = |version: &str| {
        let line = crate::pack::render::string(&format!("get-harness {version}"));
        let set = crate::scaffold::toml_text::set_key;
        fixture.write(
            &format!("app/{file}"),
            &set(&project, "ci", "install_harness", &line),
        );
    };
    let check = || run_in(&root, &v2, Mode::Check).unwrap().lines().join("\n");
    with("0.1.0");
    git(&["init", "--quiet", "-b", "main"]);
    git(&["add", "--all"]);
    git(&["commit", "--quiet", "-m", "chore: start"]);
    git(&["switch", "--quiet", "-c", "first"]);
    assert!(check().contains("needs two pull requests"), "{}", check());
    with("0.2.0");
    git(&["commit", "--quiet", "-am", "ci: install 0.2.0"]);
    assert!(check().contains("needs two pull requests"), "{}", check());
    git(&["switch", "--quiet", "main"]);
    git(&["merge", "--quiet", "--ff-only", "first"]);
    git(&["switch", "--quiet", "-c", "second"]);
    assert!(!check().contains("two pull requests"), "{}", check());
}

/// The jobs `fast` and `full` of older workflows are gone, so the owner of the branch rules must
/// know it.
#[test]
fn an_upgrade_says_what_changes_in_ci() {
    let fixture = Fixture::new("upgrade_ci_jobs");
    let (root, v2) = v1_project_and_v2(&fixture);
    let head = "# Written by `harness sync` from harness/project.toml\n";
    let old = format!("{head}jobs:\n  fast:\n    a: b\n\n  full:\n    a: b\n");
    let said = || run_in(&root, &v2, Mode::Check).unwrap().lines().join("\n");
    let words = ["in place of `fast` and `full`", "no nightly run is set up"];
    assert!(
        words.iter().all(|word| !said().contains(word)),
        "{}",
        said()
    );
    fixture.write("app/.github/workflows/ci.yml", &old);
    fixture.write("app/.github/workflows/scheduled.yml", head);
    assert!(words.iter().all(|word| said().contains(word)), "{}", said());
    // A workflow of the project's own is not ours to speak of.
    fixture.write(
        "app/.github/workflows/ci.yml",
        &old.replace("# Written", "# Ours"),
    );
    fixture.write("app/.github/workflows/scheduled.yml", "name: nightly\n");
    assert!(
        words.iter().all(|word| !said().contains(word)),
        "{}",
        said()
    );
}

/// A project pins the commit of the template that it was installed from.
#[test]
fn init_pins_the_commit_of_the_template() {
    let fixture = Fixture::new("init_runner_pin");
    let (_, v2) = v1_project_and_v2(&fixture);
    let commit = publish(&v2, "https://example.test/org/template");
    // `init` pins the commit, and warns when the template folder has none to pin.
    let warning = "CI cannot install this template's runner";
    for (from, rev, warns) in [
        (&v2.dir, commit.as_str(), false),
        (&fixture.root().join("v1"), "", true),
    ] {
        let app = fixture.root().join(if warns { "warned" } else { "pinned" });
        std::fs::create_dir_all(&app).unwrap();
        git_in(&app, &["init", "--quiet", "-b", "main"]);
        let options = Options {
            from: Some(from.clone()),
            packs: Some(Vec::new()),
            yes: true,
            ..Options::default()
        };
        let installed = init::run_in(&app, &options).unwrap();
        let project = crate::config::project::Project::load(&app).unwrap();
        assert_eq!(project.harness.runner_rev, rev);
        let said = installed.lines().join("\n");
        assert_eq!(said.contains(warning), warns, "{said}");
    }
}

/// A clone cannot name the commit of another repository, nor one that it did not fetch as a
/// branch. The tag of the version names it then.
#[test]
fn an_upgrade_names_the_tag_when_the_clone_has_no_commit_to_name() {
    let fixture = Fixture::new("upgrade_runner_tag");
    let (root, v2) = v1_project_and_v2(&fixture);
    let url = "https://example.test/org/template";
    let commit = publish(&v2, url);
    let notice = |repo: &str| {
        set_harness(&fixture, "template_repo", repo);
        let project = crate::config::project::Project::load(&root).unwrap();
        let pins = super::pins_for(&project, "", &v2, "0.1.0").unwrap();
        pins.lines(Mode::Apply).join("\n")
    };
    let by_tag = "runner_rev = the commit of tag v0.2.0";
    set_harness(&fixture, "runner_rev", &"a".repeat(64));
    let other = notice("https://example.test/org/other");
    assert!(other.contains(by_tag), "{other}");
    assert!(!other.contains(&commit), "{other}");
    let spelled = notice(&format!("{url}.git"));
    assert!(spelled.contains(&commit), "the same repository: {spelled}");
    git_in(&v2.dir, &["update-ref", "-d", ORIGIN_MAIN]);
    let shallow = notice(url);
    assert!(shallow.contains(by_tag), "{shallow}");
}

/// What the upgrade sets, and what it asks for in the same pull request, by how CI installs.
#[test]
fn an_upgrade_from_a_release_folder_sets_what_it_knows() {
    let fixture = Fixture::new("upgrade_release_pin");
    let (_, v2) = v1_project_and_v2(&fixture);
    let pins = |tables: &str| {
        let project = crate::config::project::Project::parse(tables, Path::new("project.toml"));
        super::pins_for(&project.unwrap(), "", &v2, "0.1.0")
    };
    let url = "template_repo = \"https://example.test/org/template\"\n";
    let rev = format!("runner_rev = \"{}\"\n", "a".repeat(64));
    let old = "[project]\nrunner_version = \"0.1.0\"\n[harness]\ncrate_dir = \"\"\n";
    let bare = "[harness]\ncrate_dir = \"\"\n";
    let digest = format!("[ci]\nrunner_fingerprint = \"{}\"\n", "b".repeat(64));
    let version = vec![("project", "runner_version", "0.2.0".to_owned())];
    for (tables, open) in [
        (old.to_owned(), &[][..]),
        (format!("{old}{url}"), &[]),
        (format!("{old}{url}{rev}"), &["commit of tag v0.2.0"]),
        (format!("{bare}{url}{rev}"), &["commit of tag v0.2.0"]),
        (format!("{old}{url}{digest}"), &["runner_fingerprint"]),
    ] {
        let found = pins(&tables).unwrap();
        assert_eq!(found.set, version, "{tables}");
        assert_eq!(found.open.len(), open.len(), "{tables}: {found:?}");
        let said = found.lines(Mode::Apply).join("\n");
        assert!(open.iter().all(|part| said.contains(part)), "{said}");
        assert_eq!(said.contains("in this same pull request"), !open.is_empty());
    }
    let own_crate = old.replace("crate_dir = \"\"", "crate_dir = \"runner\"");
    let current = old.replace("0.1.0", "0.2.0");
    for quiet in [bare, &own_crate, &current, &format!("{current}{url}{rev}")] {
        assert_eq!(pins(quiet).unwrap(), Pins::default(), "{quiet}");
    }
    let newer = pins(&old.replace("0.1.0", "0.10.0")).unwrap_err();
    assert!(newer.contains("older than the runner"), "{newer}");
}

/// Hooks of an older version run the new program on the old files, which stops each commit,
/// also the one that changes the pin.
#[test]
fn the_check_names_old_git_hooks_before_the_first_commit() {
    let fixture = Fixture::new("upgrade_old_hooks");
    let (root, v2) = v1_project_and_v2(&fixture);
    let git = |args: &[&str]| git_in(&root, args);
    git(&["init", "--quiet", "-b", "main"]);
    let file = "harness/project.toml";
    let project = read(&fixture, file).replace("vcs = \"none\"", "vcs = \"git\"");
    fixture.write(&format!("app/{file}"), &project);
    let named = || {
        let report = run_in(&root, &v2, Mode::Check).unwrap();
        report
            .lines()
            .join("\n")
            .contains("git config --unset core.hooksPath")
    };
    fixture.write(
        "app/.githooks/pre-commit",
        "exec harness verify fast --staged\n",
    );
    assert!(!named(), "Git does not run them");
    git(&["config", "core.hooksPath", ".githooks"]);
    assert!(named());
    fixture.write("app/.githooks/pre-commit", "exec ./own-check\n");
    assert!(!named(), "a hook of the project");
    fixture.write(
        "app/.githooks/pre-commit",
        "exec harness verify fast --staged\n",
    );
    run_in(&root, &v2, Mode::Apply).unwrap();
    assert!(!named(), "the files are new now");
}

/// The page is the project's own, so the upgrade names the command that is gone and edits nothing.
#[test]
fn an_owner_queue_that_names_the_removed_command_is_named() {
    let fixture = Fixture::new("upgrade_owner_queue");
    let (root, v2) = v1_project_and_v2(&fixture);
    let page = "docs/owner-queue.md";
    let named = |mode| {
        let report = run_in(&root, &v2, mode).unwrap();
        report
            .lines()
            .join("\n")
            .contains("removed command `harness owner-queue`")
    };
    assert!(!named(Mode::Check));
    let old = "3. Run `harness owner-queue add --item \"x\"`.\n";
    fixture.write(&format!("app/{page}"), old);
    assert!(named(Mode::Check) && named(Mode::Apply));
    assert_eq!(read(&fixture, page), old);
}

/// The upgrade runs in a worktree, and the setting can name the folder of the main checkout.
#[test]
fn the_check_in_a_worktree_names_the_hooks_of_the_main_checkout() {
    let fixture = Fixture::new("upgrade_old_hooks_worktree");
    let (root, v2) = v1_project_and_v2(&fixture);
    let git = |args: &[&str]| git_in(&root, args);
    git(&["init", "--quiet", "-b", "main"]);
    let file = "harness/project.toml";
    let project = read(&fixture, file).replace("vcs = \"none\"", "vcs = \"git\"");
    fixture.write(&format!("app/{file}"), &project);
    let hook = "exec harness verify fast --staged\n";
    fixture.write("app/.githooks/pre-commit", hook);
    git(&["add", "-A"]);
    git(&["commit", "--quiet", "-m", "base"]);
    let folder = root.join(".githooks").display().to_string();
    git(&["config", "core.hooksPath", &folder]);
    let tree = fixture.root().join("tree");
    git(&["worktree", "add", "--quiet", &tree.to_string_lossy()]);
    let shown = || run_in(&tree, &v2, Mode::Check).unwrap().lines().join("\n");
    let shared = shown();
    assert!(shared.contains("--unset core.hooksPath"), "{shared}");

    // A setting of this worktree alone, which the main checkout does not see.
    git(&["config", "--unset", "core.hooksPath"]);
    git(&["config", "extensions.worktreeConfig", "true"]);
    let own = ["config", "--worktree", "core.hooksPath", ".githooks"];
    git_in(&tree, &own);
    let alone = shown();
    assert!(
        alone.contains("--worktree --unset core.hooksPath"),
        "{alone}"
    );
}

/// An older program cannot read what a newer template adds, so it says what to install.
#[test]
fn a_program_older_than_the_template_folder_asks_for_the_newer_one() {
    let error = super::check_program("0.10.0", "0.9.0").unwrap_err();
    let text = error.to_string();
    for part in ["0.10.0", "0.9.0", "install"] {
        assert!(text.contains(part), "no {part:?} in {text}");
    }
    for source in ["0.9.0", "0.8.9"] {
        assert!(super::check_program(source, "0.9.0").is_ok(), "{source}");
    }
}

/// A project installed from the shipped template with no language pack.
fn core_project(fixture: &Fixture) -> Source {
    let options = Options {
        packs: Some(Vec::new()),
        yes: true,
        ..Options::default()
    };
    init::run_in(fixture.root(), &options).unwrap();
    source::open(&source::built_in()).unwrap()
}

/// An earlier version generated git hooks. Its project file, lock rows and hook files stay as
/// they are, and the rows do no harm once the owner deletes the files.
#[test]
fn a_lock_with_git_hooks_still_syncs_and_upgrades() {
    use crate::commands::sync::{Mode as Sync, run_in as sync};
    let fixture = Fixture::new("upgrade_old_git_hooks");
    fixture.git_init();
    let source = core_project(&fixture);
    let root = fixture.root();
    let file = std::fs::read_to_string(root.join("harness/project.toml")).unwrap();
    let old = "[git]\nhooks_path = \".githooks\"\nhooks = [\"pre-commit\", \"commit-msg\"]\n";
    fixture.write("harness/project.toml", &format!("{file}\n{old}"));
    let hooks = [
        (
            ".githooks/commit-msg",
            "#!/bin/sh\nexec harness commit-msg \"$1\"\n",
        ),
        (".githooks/pre-commit", "#!/bin/sh\necho ours\n"),
    ];
    let mut lock = Lock::load(root).unwrap().unwrap();
    for (path, text) in hooks {
        fixture.write(path, text);
        lock.set(upgrade::generated(path, "what an earlier sync wrote\n"));
    }
    lock.write(root).unwrap();
    let all_pass = || {
        for mode in [Sync::Check, Sync::Write] {
            let report = sync(root, mode).unwrap();
            assert_eq!(report.code, ExitCode::Success, "{:?}", report.lines());
        }
        for mode in [Mode::Check, Mode::Apply] {
            let report = run_in(root, &source, mode).unwrap();
            assert_eq!(report.code, ExitCode::Success, "{:?}", report.lines());
        }
    };
    all_pass();
    for (path, text) in hooks {
        assert_eq!(std::fs::read_to_string(root.join(path)).unwrap(), text);
        assert!(!root.join(format!("{path}{NEW_SUFFIX}")).exists());
    }
    std::fs::remove_dir_all(root.join(".githooks")).unwrap();
    all_pass();
    assert!(!root.join(".githooks").exists());
}

#[test]
fn nested_go_modules_keep_their_own_tests_on_init_and_pack_addition() {
    for add_later in [false, true] {
        let fixture = Fixture::new("nested_go");
        let root = fixture.root();
        let source = add_later.then(|| core_project(&fixture));
        for folder in ["", "apps/", "apps/api/", "vendor/copy/"] {
            fixture.write(&format!("{folder}go.mod"), "module example.test/demo\n");
        }
        if let Some(source) = source {
            run_with(root, &source, Mode::Apply, &["go".to_owned()]).unwrap();
        } else {
            let options = Options {
                yes: true,
                ..Options::default()
            };
            init::run_in(root, &options).unwrap();
        }
        let project = crate::config::project::Project::load(root).unwrap();
        assert!(project.project.packs.iter().any(|name| name == "go"));
        let gates = crate::config::gates::GatesFile::load(root).unwrap();
        for (steps, prefix) in [(&gates.fast, "go-test"), (&gates.full, "go-lint")] {
            let folders: Vec<_> = steps
                .iter()
                .filter(|step| step.id.starts_with(prefix))
                .map(|step| step.dir.as_deref().unwrap_or("."))
                .collect();
            assert_eq!(
                folders,
                [".", "apps", "apps/api"],
                "{prefix}, add later: {add_later}"
            );
        }
    }
}

/// A pack whose files are in folders goes on those folders, as `init` would put it: on a new
/// unit, and on one the project already names.
/// The copy beside the file has many lines, so the run names what is new in it.
#[test]
fn an_upgrade_names_the_steps_that_the_project_lacks() {
    let fixture = Fixture::new("upgrade_new_steps");
    let (root, v2) = v1_project_and_v2(&fixture);
    let gates = root.join("harness/gates.toml");
    let text = std::fs::read_to_string(&gates).unwrap();
    let at = text.find("[[fast]]\nid = \"measures\"").unwrap();
    let end = text[at + 1..]
        .find("[[")
        .map_or(text.len(), |end| at + 1 + end);
    let old = format!("{}{}", &text[..at], &text[end..]);
    std::fs::write(&gates, &old).unwrap();
    let mut lock = Lock::load(&root).unwrap().unwrap();
    lock.set(seed_entry("harness/gates.toml", digest(old.as_bytes())));
    lock.write(&root).unwrap();
    std::fs::write(&gates, format!("{old}# ours\n")).unwrap();
    for mode in [Mode::Check, Mode::Apply] {
        let lines = run_in(&root, &v2, mode).unwrap().lines().join("\n");
        let named = "do not have the steps measures; to turn one on, copy it from \
                     harness/gates.toml.harness-new";
        assert!(lines.contains(named), "{lines}");
        // The packs give no row for this step, so there is no such copy.
        assert!(!lines.contains("quality.toml"), "{lines}");
    }
    assert!(!root.join("harness/quality.toml.harness-new").exists());
}

/// The project has the step in its default run, and the new one is for the scheduled run.
#[test]
fn an_upgrade_names_a_scheduled_step_of_a_known_name() {
    let fixture = Fixture::new("upgrade_new_scheduled");
    let (root, v2) = v1_project_and_v2(&fixture);
    let gates = root.join("harness/gates.toml");
    let text = std::fs::read_to_string(&gates).unwrap();
    let at = text.find("[[scheduled]]\nid = \"measures\"").unwrap();
    let end = text[at + 1..]
        .find("[[")
        .map_or(text.len(), |end| at + 1 + end);
    let old = format!("{}{}", &text[..at], &text[end..]);
    std::fs::write(&gates, &old).unwrap();
    let mut lock = Lock::load(&root).unwrap().unwrap();
    lock.set(seed_entry("harness/gates.toml", digest(old.as_bytes())));
    lock.write(&root).unwrap();
    std::fs::write(&gates, format!("{old}# ours\n")).unwrap();
    for mode in [Mode::Check, Mode::Apply] {
        let lines = run_in(&root, &v2, mode).unwrap().lines().join("\n");
        let named = "do not have the steps measures (scheduled); to turn one on, copy it from \
                     harness/gates.toml.harness-new";
        assert!(lines.contains(named), "{lines}");
        // The packs give no row for this step, so there is no such copy.
        assert!(!lines.contains("quality.toml"), "{lines}");
    }
    assert!(!root.join("harness/quality.toml.harness-new").exists());
}

/// The copy of the rows is named only when it is written and has a row of a new step.
#[test]
fn an_upgrade_names_the_rows_of_a_new_step_where_they_are() {
    fn change<'a>(path: &str, text: &'a str) -> SeedChange<'a> {
        SeedChange {
            entry: seed_entry(path, String::new()),
            put: Put::Copy(format!("{path}.harness-new"), text),
        }
    }

    let fixture = Fixture::new("upgrade_new_rows");
    let gates = "version = 1\n[repo]\ndefault_branch = \"main\"\n";
    fixture.write("harness/gates.toml", gates);
    let offered = format!("{gates}[[fast]]\nid = \"links\"\ncheck = \"links\"\n");
    let row = |step: &str| {
        format!(
            "version = 1\n[[row]]\nqm = \"QM-82\"\nstep = \"{step}\"\ntier = \"fast\"\n\
             mode = \"gate\"\nstage = \"gate\"\nthreshold = \"0\"\ndirection = \"down\"\n\
             tool = \"harness\"\n"
        )
    };
    for (step, has_rows) in [("links", true), ("other", false)] {
        let quality = row(step);
        let changes = [
            change("harness/gates.toml", offered.as_str()),
            change("harness/quality.toml", quality.as_str()),
        ];
        let line = new_steps(fixture.root(), &changes).unwrap();
        let named = line.contains(", and its rows from harness/quality.toml.harness-new");
        assert_eq!(named, has_rows, "{line}");
    }
}

#[test]
fn a_pack_is_added_to_the_units_that_hold_its_files() {
    let fixture = Fixture::new("upgrade_packs_units");
    let source = core_project(&fixture);
    let path = fixture.root().join("harness/project.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    let row = "[[unit]]\nname = \"api\"\npath = \"apps/api\"\npacks = [\"go\"]\n";
    std::fs::write(&path, crate::scaffold::toml_text::append(&text, row)).unwrap();
    fixture.write("apps/api/go.mod", "module x\n");
    fixture.write("apps/api/pyproject.toml", "[project]\nname = \"api\"\n");
    fixture.write("apps/job/pyproject.toml", "[project]\nname = \"job\"\n");
    run_with(fixture.root(), &source, Mode::Apply, &["python".to_owned()]).unwrap();
    let project = crate::config::project::Project::load(fixture.root()).unwrap();
    let units: Vec<(&str, Vec<&str>)> = project
        .units
        .iter()
        .map(|unit| {
            let packs = unit.packs.iter().map(String::as_str).collect();
            (unit.path.as_str(), packs)
        })
        .collect();
    assert_eq!(
        units,
        [
            ("apps/api", vec!["go", "python"]),
            ("apps/job", vec!["python"])
        ]
    );
    assert_eq!(project.project.packs, ["core"]);
    let gates = std::fs::read_to_string(fixture.root().join("harness/gates.toml")).unwrap();
    // The unit's `go` pack was named and not installed, so it is added too.
    for id in ["py-test-api", "py-test-job", "go-test-api"] {
        assert!(gates.contains(&format!("id = \"{id}\"")), "{id} in {gates}");
    }
    crate::config::gates::GatesFile::load(fixture.root()).unwrap();
}

/// A pack that a person writes into `packs` is added by a plain upgrade, and `--check` says so
/// and changes nothing.
#[test]
fn a_pack_named_in_the_project_file_is_added() {
    let fixture = Fixture::new("upgrade_packs_named");
    let source = core_project(&fixture);
    let path = fixture.root().join("harness/project.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    let packs = "[\"python\", \"core\"]";
    let edited = crate::scaffold::toml_text::set_key(&text, "project", "packs", packs);
    std::fs::write(&path, edited).unwrap();
    let gates = || std::fs::read_to_string(fixture.root().join("harness/gates.toml")).unwrap();
    let before = gates();
    let check = run_in(fixture.root(), &source, Mode::Check).unwrap();
    assert_eq!((check.code, gates()), (ExitCode::Failed, before));
    let said = check.lines().join("\n");
    assert!(said.contains("packs: python would be added"), "{said}");
    run_in(fixture.root(), &source, Mode::Apply).unwrap();
    assert!(gates().contains("id = \"py-test\""));
    let again = run_in(fixture.root(), &source, Mode::Check).unwrap();
    assert_eq!(again.code, ExitCode::Success, "{:?}", again.lines());
}

#[test]
fn packs_need_names_and_no_check() {
    let parse = |line: &str| {
        let args: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        parse_packs(&args)
    };
    let (rest, packs) = parse("--packs go,python --from x").unwrap();
    assert_eq!(rest, ["--from", "x"]);
    assert_eq!(packs, ["go", "python"]);
    for bad in [
        "--packs",
        "--packs --from x",
        "--packs go --check",
        "--packs ,",
    ] {
        assert!(matches!(parse(bad), Err(HarnessError::Usage(_))), "{bad}");
    }
}

/// Only code that was there gets the relaxed steps: not a pack added before any code, not a
/// new project that an upgrade reaches later, and not an install from before they existed.
#[test]
fn an_upgrade_keeps_a_strict_project_strict() {
    let fixture = Fixture::new("upgrade_strict");
    let source = core_project(&fixture);
    let add = |names: &[&str]| {
        let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        run_with(fixture.root(), &source, Mode::Apply, &names).unwrap()
    };
    let uses = |id: &str| {
        let gates = GatesFile::load(fixture.root()).unwrap();
        let mut steps = gates.fast.into_iter().chain(gates.full);
        steps.find(|step| step.id == id).unwrap().uses
    };
    add(&["python"]);
    assert_eq!(uses("py-types"), Vec::<String>::new());
    // Code comes later: what an upgrade offers to merge is still the strict one.
    fixture.write("app/main.py", "x = 1\n");
    fixture.write("calc.go", "package calc\n");
    add(&["go"]);
    assert_eq!(uses("go-lint"), [".golangci.*"]);
    let packed = seeds(
        fixture.root(),
        &source,
        &Lock::load(fixture.root()).unwrap().unwrap(),
        None,
    );
    let offered = GatesFile::from_toml(&packed.unwrap().gates).unwrap();
    let step = offered
        .fast
        .iter()
        .find(|step| step.id == "py-types")
        .unwrap();
    assert!(step.uses.is_empty(), "{:?}", step.uses);
}

#[test]
fn preview_reports_a_lock_change_even_when_all_files_stay() {
    let fixture = Fixture::new("upgrade_preview_retained");
    let previous = source_at(
        &fixture,
        "a",
        "0.1.0",
        &[("guide.md", "old\n"), ("details.md", "keep this\n")],
    );
    let root = fixture.root().join("app");
    std::fs::create_dir_all(&root).unwrap();
    let options = Options {
        from: Some(previous.dir),
        packs: Some(Vec::new()),
        yes: true,
        ..Options::default()
    };
    init::run_in(&root, &options).unwrap();
    fixture.write("app/guide.md", "See [details](details.md).\n");
    let next = source_at(&fixture, "b", "0.1.0", &[("guide.md", "old\n")]);
    let check = run_in(&root, &next, Mode::Check).unwrap();
    let text = check.lines().join("\n");
    assert!(text.contains("leave-linked details.md"), "{text}");
    assert_eq!(check.code, ExitCode::Failed, "{text}");
    assert!(
        Lock::load(&root)
            .unwrap()
            .unwrap()
            .entry("details.md")
            .is_some()
    );
    run_in(&root, &next, Mode::Apply).unwrap();
    assert_eq!(read(&fixture, "details.md"), "keep this\n");
    assert!(
        Lock::load(&root)
            .unwrap()
            .unwrap()
            .entry("details.md")
            .is_none()
    );
    let repeat = run_in(&root, &next, Mode::Check).unwrap();
    assert_eq!(repeat.code, ExitCode::Success, "{:?}", repeat.lines());
}

#[test]
fn preview_names_file_moves_before_the_link_plan() {
    let fixture = Fixture::new("upgrade_preview_rename");
    let (root, source) = v1_project_and_v2(&fixture);
    fixture.write("app/local.md", "[A](docs/a.md)\n");
    let report = run_in(&root, &source, Mode::Check).unwrap();
    let text = report.lines().join("\n");
    let (before, _) = text.split_once("leave-linked docs/a.md").unwrap();
    assert!(before.contains("docs/a.md to docs/a2.md"), "{text}");
    assert!(before.contains("before file moves"), "{text}");
    assert!(before.contains("Check links"), "{text}");
    assert_eq!(read(&fixture, "docs/a.md"), "a1\n");
    assert!(!root.join("docs/a2.md").exists());
}

/// The new setup reached main, but origin/HEAD still selects an older branch.
/// An upgrade must report the held settings even when there is no template drift.
#[test]
fn upgrade_reports_held_settings_until_the_trusted_base_changes() {
    use crate::commands::sync;
    use crate::scaffold::toml_text::set_key;

    let fixture = Fixture::new("upgrade_held_pin");
    fixture.git_init();
    let root = fixture.root();
    let source = core_project(&fixture);
    let path = root.join("harness/project.toml");
    let ci = root.join(".github/workflows/ci.yml");
    let put = |table, key, value: &str| {
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, set_key(&text, table, key, value)).unwrap();
    };
    let old = "1".repeat(40);
    put("harness", "template_repo", "\"https://example.test/t\"");
    put("harness", "runner_rev", &format!("\"{old}\""));
    sync::run_in(root, sync::Mode::Write).unwrap();
    let base = fixture.commit("old pin");
    fixture.git(&["update-ref", "refs/remotes/origin/earlier", &base]);
    put("ci", "setup", "[\"echo private-marker\"]");
    fixture.commit("new setup");
    fixture.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let select = |name| {
        fixture.git(&["symbolic-ref", "refs/remotes/origin/HEAD", name]);
    };
    select("refs/remotes/origin/earlier");
    let before = std::fs::read_to_string(&ci).unwrap();
    assert!(before.contains(&old));
    for mode in [Mode::Check, Mode::Apply, Mode::Check] {
        let report = run_in(root, &source, mode).unwrap();
        let text = report.lines().join("\n");
        assert_eq!(report.code, ExitCode::Success, "{text}");
        let held = "held: harness/project.toml `ci.setup`";
        assert_eq!(text.matches(held).count(), 1, "{text}");
        assert!(!text.contains("private-marker"), "{text}");
        assert!(!text.contains("upgrade: up to date"), "{text}");
        assert!(
            report.lines().last().unwrap().contains("origin/HEAD"),
            "{text}"
        );
        assert_eq!(std::fs::read_to_string(&ci).unwrap(), before);
    }
    for mode in [sync::Mode::Check, sync::Mode::Write] {
        let report = sync::run_in(root, mode).unwrap();
        assert_eq!(report.code, ExitCode::Success);
        assert!(
            report.lines().last().unwrap().contains("origin/HEAD"),
            "{:?}",
            report.lines()
        );
        assert_eq!(std::fs::read_to_string(&ci).unwrap(), before);
    }
    select("refs/remotes/origin/main");
    let report = run_in(root, &source, Mode::Apply).unwrap();
    assert!(!report.lines().join("\n").contains("held:"));
    let after = std::fs::read_to_string(ci).unwrap();
    assert!(after.contains("private-marker"));
}

/// The instructions below the managed block reach a project that never edited them.
#[test]
fn an_upgrade_brings_the_new_instructions() {
    let fixture = Fixture::new("upgrade_instructions");
    let old = source_at(&fixture, "v1", "0.1.0", &[]);
    let block = "<!-- harness:managed:start -->\nb\n<!-- harness:managed:end -->\n";
    let map = |how: &str, done: &str| {
        format!(
            "# {{{{project.name}}}}\n\n{block}\n## How to work\n\n{how}\n\n## Done means\n\n{done}\n"
        )
    };
    fixture.write("v1/template/AGENTS.md", &map("Run `{{runner}} a`.", "Old."));
    let root = fixture.root().join("app");
    std::fs::create_dir_all(&root).unwrap();
    let options = Options {
        from: Some(old.dir),
        packs: Some(Vec::new()),
        yes: true,
        ..Options::default()
    };
    init::run_in(&root, &options).unwrap();
    let edited = read(&fixture, "AGENTS.md").replace("Old.", "Our rule.");
    fixture.write("app/AGENTS.md", &edited);
    let new = source_at(&fixture, "v2", "0.1.0", &[]);
    fixture.write("v2/template/AGENTS.md", &map("Run `{{runner}} b`.", "New."));
    let shipped = digest(b"Run `harness a`.");
    fixture.write(
        "v2/migrations/agents-md-sections.txt",
        &format!("{} How to work\n", &shipped[..16]),
    );
    let check = run_in(&root, &new, Mode::Check).unwrap();
    assert_eq!(check.code, ExitCode::Failed);
    let told = check.lines().join("\n");
    assert!(told.contains("AGENTS.md: How to work\n"), "{told}");
    assert!(
        told.contains("keeps your own text in: Done means."),
        "{told}"
    );
    assert_eq!(read(&fixture, "AGENTS.md"), edited);

    // The harness writes through no link, and the upgrade still ends.
    #[cfg(unix)]
    {
        std::fs::rename(root.join("AGENTS.md"), root.join("OURS.md")).unwrap();
        std::os::unix::fs::symlink("OURS.md", root.join("AGENTS.md")).unwrap();
        let linked = run_in(&root, &new, Mode::Apply).unwrap().lines().join("\n");
        assert!(
            linked.contains("AGENTS.md is a link, so the upgrade leaves these sections alone: How to work, Done means."),
            "{linked}"
        );
        assert_eq!(read(&fixture, "OURS.md"), edited);
        std::fs::rename(root.join("OURS.md"), root.join("AGENTS.md")).unwrap();
    }

    run_in(&root, &new, Mode::Apply).unwrap();
    let text = read(&fixture, "AGENTS.md");
    assert!(
        text.ends_with("\n## How to work\n\nRun `harness b`.\n\n## Done means\n\nOur rule.\n"),
        "{text}"
    );
    assert_eq!(
        run_in(&root, &new, Mode::Check).unwrap().code,
        ExitCode::Success
    );
}
