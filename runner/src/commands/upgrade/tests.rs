use super::*;
use crate::commands::init::{self, Options, Who};
use crate::fixture::Fixture;
use crate::scaffold::lock::Class;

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
    init::run_in(&root, &options, Who::Agent).unwrap();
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
    let planned = check.lines.join("\n");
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
    let text = report.lines.join("\n");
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
    assert_eq!(again.code, ExitCode::Success, "{:?}", again.lines);
    assert_eq!(read(&fixture, "docs/b.md"), "b local\n");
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
    init::run_in(&root, &options, Who::Agent).unwrap();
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
    let planned = check.lines.join("\n");
    assert!(planned.contains("skip-edited  .claude/skills"), "{planned}");
    let report = run_in(&root, &source, Mode::Apply).unwrap();
    let text = report.lines.join("\n");
    assert_eq!(read(&fixture, ".claude/skills/mine/SKILL.md"), "my skill\n");
    assert!(text.contains(".claude/skills is a real folder"), "{text}");
    assert!(!root.join(".claude/skills.harness-new").exists());
}

/// The project's policy file is its own: an upgrade leaves it, and says in both modes which of
/// the template's refusals it lacks. The notice alone makes no upgrade due.
#[test]
fn upgrade_names_the_refusals_the_policy_lacks() {
    let fixture = Fixture::new("upgrade_policy_notice");
    let (root, v2) = v1_project_and_v2(&fixture);
    run_in(&root, &v2, Mode::Apply).unwrap();
    let path = "harness/policy.toml";
    let ours = read(&fixture, path).replace("-fd|-df|", "");
    fixture.write(&format!("app/{path}"), &ours);
    let check = run_in(&root, &v2, Mode::Check).unwrap();
    let applied = run_in(&root, &v2, Mode::Apply).unwrap();
    for report in [&check, &applied] {
        let notes: Vec<_> = report
            .lines
            .iter()
            .filter(|line| line.contains("rules to copy: git-clean."))
            .collect();
        assert_eq!(notes.len(), 1, "{:?}", report.lines);
    }
    assert_eq!(check.code, applied.code, "{:?}", check.lines);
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
    assert_eq!(policy_notice::lines(&root, &v2), Vec::<String>::new());
    let project_path = "harness/project.toml";
    let project = read(&fixture, project_path);
    let line = project
        .lines()
        .find(|line| line.starts_with("packs = "))
        .unwrap();
    let edited = project.replacen(line, "packs = [\"core\", \"rust\"]", 1);
    fixture.write(&format!("app/{project_path}"), &edited);
    let lines = policy_notice::lines(&root, &v2);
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
        let text = report.lines.join("\n");
        assert!(
            text.contains("could not compare harness/policy.toml"),
            "{text}"
        );
    }
    let lock = Lock::load(&root).unwrap().unwrap();
    assert_eq!(lock.template_version, "0.2.0");
}

/// An upgrade names the commit CI must install, once, and only for the project's own template.
#[test]
fn upgrade_names_the_runner_pin_ci_needs() {
    let fixture = Fixture::new("upgrade_runner_pin");
    let (root, v2) = v1_project_and_v2(&fixture);
    let git_in = |dir: &std::path::Path, args: &[&str]| {
        let mut command = std::process::Command::new("git");
        let output = crate::scaffold::source::own_repo(&mut command)
            .current_dir(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.test"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}");
    };
    let git = |args: &[&str]| git_in(&v2.dir, args);
    let url = "https://example.test/org/template";
    git(&["init", "--quiet"]);
    git(&["add", "-A"]);
    git(&["commit", "--quiet", "-m", "v2"]);
    git(&["remote", "add", "origin", url]);
    git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let commit = v2.published_commit().unwrap();
    assert_eq!(super::pin_notice(&root, &v2), None, "another template repo");

    let set = |key: &str, value: &str| {
        let path = "harness/project.toml";
        let text = read(&fixture, path);
        let edited = crate::scaffold::toml_text::set_key(
            &text,
            "harness",
            key,
            &crate::pack::render::string(value),
        );
        fixture.write(&format!("app/{path}"), &edited);
    };
    set("template_repo", url);
    let report = run_in(&root, &v2, Mode::Check).unwrap();
    let text = report.lines.join("\n");
    assert!(
        text.contains(&format!("runner_rev = \"{commit}\"")),
        "{text}"
    );
    assert!(text.contains("runner_version = \"0.2.0\""), "{text}");
    set("runner_rev", &commit);
    assert_eq!(super::pin_notice(&root, &v2), None);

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
        let installed = init::run_in(&app, &options, Who::Agent).unwrap();
        let project = crate::config::project::Project::load(&app).unwrap();
        assert_eq!(project.harness.runner_rev, rev);
        let said = installed.lines.join("\n");
        assert_eq!(said.contains(warning), warns, "{said}");
    }
}
