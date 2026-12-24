use super::*;
use crate::config::gates::GatesFile;
use crate::config::project::Project;
use crate::fixture::Fixture;

fn options() -> Options {
    Options {
        from: Some(source::built_in()),
        yes: true,
        ..Options::default()
    }
}

fn read(fixture: &Fixture, path: &str) -> String {
    std::fs::read_to_string(fixture.root().join(path)).unwrap()
}

#[test]
fn a_python_folder_without_git_gets_the_python_pack_and_no_drift() {
    let fixture = Fixture::new("init_python_folder");
    fixture.write("pyproject.toml", "[project]\nname = \"demo\"\n");
    fixture.write("README.md", "# my readme\n");
    let report = run_in(fixture.root(), &options()).unwrap();
    assert_eq!(report.code, ExitCode::Success, "{:?}", report.lines);
    let project = Project::load(fixture.root()).unwrap();
    assert_eq!(project.project.packs, ["python", "core"]);
    assert_eq!(
        project.workspace.layout,
        crate::config::project::Layout::Folder
    );
    assert_eq!(
        read(&fixture, "README.md"),
        "# my readme\n",
        "a local file stays"
    );
    let gates = GatesFile::load(fixture.root()).unwrap();
    assert!(gates.fast.iter().any(|step| step.id == "py-test"));
    assert!(gates.full.iter().any(|step| step.id == "test-lists"));
    let outputs = crate::sync::render(fixture.root()).unwrap();
    assert_eq!(
        crate::sync::drift(fixture.root(), &outputs),
        Vec::<String>::new()
    );
    assert!(!fixture.root().join(".github").exists());
    assert!(read(&fixture, "AGENTS.md").starts_with("# init_python_folder\n"));
    assert_eq!(read(&fixture, "CLAUDE.md"), "@AGENTS.md\n");
    assert!(
        fixture
            .root()
            .join("docs/standards/python/python.md")
            .is_file()
    );
    let lock = Lock::load(fixture.root()).unwrap().unwrap();
    assert_eq!(
        lock.template_version,
        source::open(&source::built_in()).unwrap().version
    );
    assert_eq!(
        lock.entry("README.md").map(|entry| entry.class),
        Some(Class::Local)
    );
    assert_eq!(
        lock.entry("AGENTS.md").map(|entry| entry.class),
        Some(Class::Generated)
    );
    let link = std::fs::read_link(fixture.root().join(".claude/skills")).unwrap();
    assert_eq!(link, Path::new("../.agents/skills"));
    let again = run_in(fixture.root(), &options()).unwrap_err();
    assert!(matches!(again, HarnessError::Usage(_)), "{again}");
}

#[test]
fn a_rust_and_typescript_monorepo_gets_a_unit_and_merged_files() {
    let fixture = Fixture::new("init_rust_ts_monorepo");
    fixture.git_init();
    fixture.write("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n");
    fixture.write("crates/a/Cargo.toml", "[package]\nname = \"a\"\n");
    fixture.write("apps/web/package.json", "{}\n");
    fixture.write(".gitignore", "/dist\n");
    fixture.write(
        "docs/standards/agent-conduct.md",
        "# our own conduct rules\n",
    );
    let report = run_in(fixture.root(), &options()).unwrap();
    let text = report.lines.join("\n");
    assert!(
        text.contains("docs/standards/agent-conduct.md.harness-new"),
        "{text}"
    );
    let project = Project::load(fixture.root()).unwrap();
    assert_eq!(project.project.packs, ["rust", "core"]);
    assert_eq!(
        project.units.first().map(|unit| unit.name.as_str()),
        Some("web")
    );
    let gates = GatesFile::load(fixture.root()).unwrap();
    let ts = gates
        .fast
        .iter()
        .find(|step| step.id == "ts-test-web")
        .unwrap();
    assert_eq!(ts.dir.as_deref(), Some("apps/web"));
    let ignore = read(&fixture, ".gitignore");
    assert!(
        ignore.starts_with("/dist\n")
            && ignore.contains("target/")
            && ignore.contains("\n.harness\n")
    );
    // The project's own cargo commands must do what they did, so its files stay as they are.
    assert_eq!(
        read(&fixture, "Cargo.toml"),
        "[workspace]\nmembers = [\"crates/*\"]\n"
    );
    for path in [
        ".cargo/config.toml",
        "rust-toolchain.toml",
        "rustfmt.toml",
        "clippy.toml",
    ] {
        assert!(!fixture.root().join(path).exists(), "{path}");
        assert!(text.contains(path), "{path} in {text}");
    }
    assert!(fixture.root().join("crates/AGENTS.md").is_file());
    assert!(fixture.root().join(".github/workflows/ci.yml").is_file());
    assert!(
        !fixture
            .root()
            .join(".github/workflows/owner-approval.yml")
            .exists()
    );
    let outputs = crate::sync::render(fixture.root()).unwrap();
    assert_eq!(
        crate::sync::drift(fixture.root(), &outputs),
        Vec::<String>::new()
    );
}

/// A new Rust project starts with the strict files, and an upgrade keeps them.
#[test]
fn a_new_rust_project_gets_the_strict_cargo_files() {
    let fixture = Fixture::new("init_new_rust");
    let rust = Options {
        packs: Some(vec!["rust".to_owned(), "python".to_owned()]),
        ..options()
    };
    run_in(fixture.root(), &rust).unwrap();
    let cargo: toml::Table = toml::from_str(&read(&fixture, "Cargo.toml")).unwrap();
    assert!(cargo["workspace"].get("package").is_some(), "{cargo:?}");
    assert!(read(&fixture, "rust-toolchain.toml").contains("channel = \"1.100.0\""));
    assert!(read(&fixture, ".cargo/config.toml").contains("warnings = \"deny\""));
    let source = source::open(&source::built_in()).unwrap();
    let upgrade = crate::commands::upgrade::run_in;
    upgrade(
        fixture.root(),
        &source,
        crate::commands::upgrade::Mode::Apply,
    )
    .unwrap();
    for path in [
        ".cargo/config.toml",
        "rust-toolchain.toml",
        "rustfmt.toml",
        "clippy.toml",
    ] {
        assert!(fixture.root().join(path).is_file(), "{path}");
    }
    // One template gives nothing to merge, with the strict steps of a new project too.
    let copy = fixture.root().join("harness/gates.toml.harness-new");
    assert!(!copy.exists());
}

/// A multi-repo root lists its repos in `harness/workspace.toml`, keeps the repos' packs out of
/// the root, and gets no agent hook.
#[test]
fn a_multi_repo_root_lists_its_repos_in_workspace_toml() {
    let fixture = Fixture::new("init_multi_repo_root");
    fixture.write("repo-a/.git/HEAD", "ref: refs/heads/main\n");
    fixture.write("repo-a/pyproject.toml", "[project]\nname = \"a\"\n");
    fixture.write("repo-b/pyproject.toml", "[project]\nname = \"b\"\n");
    fixture.write("notes/todo.txt", "x\n");
    let multi = Options {
        layout: Some("multi-repo".to_owned()),
        ..options()
    };
    let report = run_in(fixture.root(), &multi).unwrap();
    assert_eq!(report.code, ExitCode::Success, "{:?}", report.lines);
    let loaded = crate::workspace::Workspace::load(fixture.root()).unwrap();
    let names: Vec<String> = loaded.repos().into_iter().map(|repo| repo.name).collect();
    assert_eq!(names, ["repo-a", "repo-b"]);
    let project = Project::load(fixture.root()).unwrap();
    assert_eq!(project.project.packs, ["core"]);
    assert_eq!(project.units, []);
    let settings: serde_json::Value =
        serde_json::from_str(&read(&fixture, ".claude/settings.json")).unwrap();
    assert_eq!(settings.get("hooks"), None, "no agent hook is generated");
    assert_eq!(settings["outputStyle"], "Concise");
    let outputs = crate::sync::render(fixture.root()).unwrap();
    assert_eq!(
        crate::sync::drift(fixture.root(), &outputs),
        Vec::<String>::new()
    );
}

#[test]
fn bad_flags_are_usage_errors() {
    for args in [
        vec!["--vcs".to_owned()],
        vec!["--colour".to_owned(), "x".to_owned()],
    ] {
        assert!(
            matches!(parse(&args), Err(HarnessError::Usage(_))),
            "{args:?}"
        );
    }
    let parsed = parse(&[
        "--packs".to_owned(),
        "rust, go".to_owned(),
        "--yes".to_owned(),
    ])
    .unwrap();
    assert_eq!(parsed.packs, Some(vec!["rust".to_owned(), "go".to_owned()]));
    assert!(parsed.yes);
    let fixture = Fixture::new("init_bad_pack");
    let options = Options {
        packs: Some(vec!["cobol".to_owned()]),
        ..options()
    };
    assert!(matches!(
        run_in(fixture.root(), &options),
        Err(HarnessError::Usage(_))
    ));
}

/// A tracked hooks folder lets a checked-out branch run programs, so init installs no git hook
/// and leaves the git config alone, also when a person runs it.
#[test]
fn init_installs_no_git_hook_and_leaves_the_git_config() {
    let fixture = Fixture::new("init_no_git_hook");
    fixture.git_init();
    let config = read(&fixture, ".git/config");
    let report = run_in(fixture.root(), &options()).unwrap();
    // The fixture's own git calls override core.hooksPath, so read the repository config file.
    assert_eq!(read(&fixture, ".git/config"), config);
    assert!(!fixture.root().join(".githooks").exists());
    let text = report.lines.join("\n");
    assert!(!text.contains("hook"), "{text}");
}

/// Init never writes through a folder that is a link out of the project. It names the path,
/// and runs again once the folder is a real one.
#[cfg(unix)]
#[test]
fn init_refuses_a_linked_folder() {
    for folder in [
        ".claude", ".codex", ".github", ".harness", "docs", "harness",
    ] {
        let fixture = Fixture::new(&format!("init_linked{folder}"));
        fixture.git_init();
        let outside = Fixture::new(&format!("init_linked{folder}_outside"));
        std::os::unix::fs::symlink(outside.root(), fixture.root().join(folder)).unwrap();
        let before = fixture.files();
        let told = run_in(fixture.root(), &options()).unwrap_err().to_string();
        assert!(told.contains(&format!("`{folder}/")), "{folder}: {told}");
        assert!(told.contains("Replace the link"), "{folder}: {told}");
        let written = std::fs::read_dir(outside.root()).unwrap().count();
        assert_eq!(written, 0, "{folder}");
        assert_eq!(fixture.files(), before, "{folder}");
        std::fs::remove_file(fixture.root().join(folder)).unwrap();
        run_in(fixture.root(), &options()).unwrap();
    }
}

/// A linked lock or a path of the project's own settings that init must not write stops it
/// before its first write too.
#[cfg(unix)]
#[test]
fn init_checks_every_path_before_it_writes() {
    let link = |fixture: &Fixture, target: &str, path: &str| {
        std::os::unix::fs::symlink(target, fixture.root().join(path)).unwrap();
    };
    let locked = Fixture::new("init_checks_the_lock");
    locked.write("harness/notes.md", "ours\n");
    link(&locked, "../nowhere", crate::scaffold::lock::FILE);
    let settings = Fixture::new("init_checks_the_settings");
    settings.git_init();
    link(&settings, ".git", "x");
    let file = "version = 1\n[agents]\nclaude_file = \"x/config\"\n";
    settings.write("harness/project.toml", file);
    for (fixture, named) in [(locked, "harness.lock"), (settings, "x/config")] {
        let before = fixture.files();
        let told = run_in(fixture.root(), &options()).unwrap_err().to_string();
        assert!(told.contains(named), "{told}");
        assert!(told.contains("init wrote nothing"), "{told}");
        assert_eq!(fixture.files(), before, "{named}");
    }
}

/// Settings that a project already has and that the runner cannot read stop init before its first
/// write (OQ-006). Before, a bad tools table stopped it after 31 files, and a bad gates or quality
/// file did not stop it at all.
#[test]
fn init_reads_every_kept_setting_before_it_writes() {
    let settings = [
        ("harness/gates.toml", "version = 1\n[[fast]]\nid = \"x\"\n"),
        ("harness/quality.toml", "version = 1\n[[row]]\nqm = \"x\"\n"),
        ("harness/tools.toml", "version = 1\n[tool.x]\nversion = 3\n"),
    ];
    for (path, text) in settings {
        let fixture = Fixture::new(&format!("init_reads_{}", path.replace(['/', '.'], "_")));
        fixture.write(path, text);
        let before = fixture.files();
        let told = run_in(fixture.root(), &options()).unwrap_err().to_string();
        assert!(told.contains(path), "{path}: {told}");
        assert!(told.contains("init wrote nothing"), "{path}: {told}");
        assert_eq!(fixture.files(), before, "{path}");
    }
}

/// Ruling R-17: an `AGENTS.md` with no managed markers keeps its title on line 1; the block
/// goes after it, and the project's own text stays.
#[test]
fn an_agents_md_without_markers_keeps_its_title_first() {
    let fixture = Fixture::new("init_agents_md_without_markers");
    fixture.write("pyproject.toml", "[project]\nname = \"demo\"\n");
    fixture.write(
        "AGENTS.md",
        "# Demo\n\nOur own intro.\n\n## Notes\n\nmine\n",
    );
    let report = run_in(fixture.root(), &options()).unwrap();
    assert_eq!(report.code, ExitCode::Success, "{:?}", report.lines);
    let text = read(&fixture, "AGENTS.md");
    assert!(text.starts_with("# Demo\n\n"), "{text}");
    let marker = text.find(crate::sync::agents_md::START).unwrap();
    assert!(marker > 0, "{text}");
    assert!(
        text.contains("Our own intro.") && text.contains("mine"),
        "{text}"
    );
    let outputs = crate::sync::render(fixture.root()).unwrap();
    assert_eq!(
        crate::sync::drift(fixture.root(), &outputs),
        Vec::<String>::new()
    );
}

/// Ruling R-16: `init` ends with the install command when a pinned tool is missing.
#[test]
fn init_names_the_tools_install_when_pins_are_missing() {
    let fixture = Fixture::new("init_names_the_tools_install");
    fixture.write("pyproject.toml", "[project]\nname = \"demo\"\n");
    let report = run_in(fixture.root(), &options()).unwrap();
    let last = report.lines.last().unwrap();
    assert!(last.contains("pinned tools are not installed"), "{last}");
    assert!(last.contains("ruff 0.17.6"), "{last}");
    assert!(last.ends_with("next: harness tools install"), "{last}");
}

/// Ruling R-19: a pack set whose fast tier sums past the deadline gets a warning, not a
/// refusal.
#[test]
fn a_rust_and_python_monorepo_warns_about_the_fast_budget() {
    let fixture = Fixture::new("init_rust_python_budget");
    fixture.git_init();
    fixture.write("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n");
    fixture.write("crates/a/Cargo.toml", "[package]\nname = \"a\"\n");
    fixture.write("services/ml/pyproject.toml", "[project]\nname = \"ml\"\n");
    let report = run_in(fixture.root(), &options()).unwrap();
    assert_eq!(report.code, ExitCode::Success, "{:?}", report.lines);
    let text = report.lines.join("\n");
    assert!(text.contains("init: warning: the fast steps"), "{text}");
    assert!(text.contains("over the 480 s deadline"), "{text}");
    let gates = GatesFile::load(fixture.root()).unwrap();
    assert!(gates.fast_budget() > crate::config::gates::FAST_DEADLINE_S);
}

/// A crate below the root is the project's own: init writes no cargo file beside or above it.
#[test]
fn a_crate_in_a_subfolder_is_left_alone() {
    let fixture = Fixture::new("init_sub_crate");
    let manifest = "[package]\nname = \"api\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    fixture.write("backend/Cargo.toml", manifest);
    fixture.write("backend/src/lib.rs", "//! Docs.\n");
    let report = run_in(fixture.root(), &options()).unwrap();
    assert_eq!(report.code, ExitCode::Success, "{:?}", report.lines);
    for path in [
        "Cargo.toml",
        "clippy.toml",
        "rustfmt.toml",
        "rust-toolchain.toml",
        ".cargo/config.toml",
    ] {
        assert!(!fixture.root().join(path).exists(), "{path}");
    }
    assert_eq!(read(&fixture, "backend/Cargo.toml"), manifest);
    assert!(read(&fixture, "harness/gates.toml").contains("dir = \"backend\""));
    let text = report.lines.join("\n");
    assert!(text.contains("strict files of the rust pack"), "{text}");
}

/// The generated settings ask for short replies, and a style the project names itself stays.
#[test]
fn init_keeps_the_projects_own_output_style() {
    let fixture = Fixture::new("init_keeps_the_output_style");
    fixture.write(".claude/settings.json", "{\"outputStyle\":\"Default\"}\n");
    run_in(fixture.root(), &options()).unwrap();
    let settings: serde_json::Value =
        serde_json::from_str(&read(&fixture, ".claude/settings.json")).unwrap();
    assert_eq!(settings["outputStyle"], "Default");
}

/// A real `.claude/skills` folder, where the template wants a link, is the project's own: init
/// keeps every file in it, says so with the next step, and installs everything else.
#[test]
fn init_keeps_a_real_folder_where_the_template_wants_a_link() {
    let fixture = Fixture::new("init_keeps_a_real_skills_folder");
    fixture.write(".claude/skills/mine/SKILL.md", "my skill\n");
    let report = run_in(fixture.root(), &options()).unwrap();
    assert_eq!(report.code, ExitCode::Success, "{:?}", report.lines);
    assert_eq!(read(&fixture, ".claude/skills/mine/SKILL.md"), "my skill\n");
    let text = report.lines.join("\n");
    assert!(text.contains(".claude/skills is a real folder"), "{text}");
    assert!(fixture.root().join("AGENTS.md").is_file());
    assert!(!fixture.root().join(".claude/skills.harness-new").exists());
}

/// Finding 10: init keeps the project's own CI workflow. The generated copy goes next to it as
/// `.harness-new`, and the report says so. A later `harness sync` overwrites only a file that
/// still holds what sync last wrote.
#[test]
fn init_keeps_an_existing_ci_workflow() {
    let fixture = Fixture::new("init_keeps_an_existing_ci_workflow");
    fixture.git_init();
    fixture.write(".github/workflows/ci.yml", "name: ours\n");
    let report = run_in(fixture.root(), &options()).unwrap();
    assert_eq!(report.code, ExitCode::Success, "{:?}", report.lines);
    assert_eq!(read(&fixture, ".github/workflows/ci.yml"), "name: ours\n");
    assert!(read(&fixture, ".github/workflows/ci.yml.harness-new").contains("verify fast --ci"));
    let text = report.lines.join("\n");
    assert!(
        text.contains(".github/workflows/ci.yml.harness-new"),
        "{text}"
    );
    // A later sync keeps the project's file again: it never held what sync wrote.
    let again =
        crate::commands::sync::run_in(fixture.root(), crate::commands::sync::Mode::Write).unwrap();
    assert_eq!(read(&fixture, ".github/workflows/ci.yml"), "name: ours\n");
    assert!(
        again
            .lines
            .iter()
            .any(|line| line.contains("ci.yml.harness-new")),
        "{:?}",
        again.lines
    );
    // Once the project takes the generated copy, sync owns the file again.
    let ours = read(&fixture, ".github/workflows/ci.yml.harness-new");
    fixture.write(".github/workflows/ci.yml", &ours);
    std::fs::remove_file(fixture.root().join(".github/workflows/ci.yml.harness-new")).unwrap();
    fixture.write(
        "harness/project.toml",
        &read(&fixture, "harness/project.toml").replace("setup = []", "setup = [\"echo more\"]"),
    );
    crate::commands::sync::run_in(fixture.root(), crate::commands::sync::Mode::Write).unwrap();
    assert!(read(&fixture, ".github/workflows/ci.yml").contains("run: \"echo more\""));
}

/// Finding 15: a link where init writes a seed file, even a broken one, is the project's.
/// Init keeps it and never writes through it.
#[cfg(unix)]
#[test]
fn init_keeps_a_link_at_a_seed_file() {
    let fixture = Fixture::new("init_keeps_a_link_at_a_seed_file");
    std::fs::create_dir_all(fixture.root().join("harness")).unwrap();
    let link = fixture.root().join("harness/quality.toml");
    std::os::unix::fs::symlink("../elsewhere/quality.toml", &link).unwrap();
    let report = run_in(fixture.root(), &options()).unwrap();
    assert_eq!(report.code, ExitCode::Success, "{:?}", report.lines);
    let meta = std::fs::symlink_metadata(&link).unwrap();
    assert!(meta.file_type().is_symlink());
    assert!(!fixture.root().join("elsewhere/quality.toml").exists());
    let text = report.lines.join("\n");
    assert!(
        text.contains("kept the project's harness/quality.toml"),
        "{text}"
    );
}

#[test]
fn init_offers_a_short_setup_only_when_it_saves_installations() {
    for (name, path, body) in [
        ("setup_crate", "Cargo.toml", "[workspace]\nmembers = []\n"),
        (
            "setup_python",
            "pyproject.toml",
            "[project]\nname = \"demo\"\n",
        ),
    ] {
        let fixture = Fixture::new(name);
        fixture.write(path, body);
        let report = run_in(fixture.root(), &options()).unwrap();
        let text = report.lines.join("\n");
        assert!(text.contains("harness tools install --tier fast"), "{text}");
        assert!(text.ends_with("next: harness tools install"), "{text}");

        // Move every full check to fast. Rust can still defer lychee. The Python
        // test list runs project commands, so it must retain every pin.
        let gates = read(&fixture, "harness/gates.toml").replace("[[full]]", "[[fast]]");
        fixture.write("harness/gates.toml", &gates);
        assert_eq!(GatesFile::load(fixture.root()).unwrap().full, Vec::new());
        let first = tools_lines(fixture.root(), "none").unwrap().join("\n");
        assert_eq!(
            first.contains("--tier fast"),
            name == "setup_crate",
            "{first}"
        );
        assert!(!first.contains("lychee"), "{first}");

        // With all checks in fast, neither project can defer a pin.
        fixture.write(
            "harness/gates.toml",
            &gates.replace("[[scheduled]]", "[[fast]]"),
        );
        let complete = tools_lines(fixture.root(), "none").unwrap().join("\n");
        assert!(!complete.contains("--tier fast"), "{complete}");
        assert!(
            complete.ends_with("next: harness tools install"),
            "{complete}"
        );
    }
}

#[test]
fn go_ci_installs_only_the_pack_tools_once() {
    let fixture = Fixture::new("go_ci_setup");
    fixture.git_init();
    fixture.write("go.mod", "module example.test/demo\n\ngo 1.27.5\n");
    run_in(fixture.root(), &options()).unwrap();
    let tools = read(&fixture, "harness/tools.toml");
    for name in ["golangci-lint", "gotestsum", "govulncheck"] {
        assert!(tools.contains(&format!("[tool.{name}]")));
    }
    for (file, installs) in [("ci", 2), ("scheduled", 1)] {
        let workflow = read(&fixture, &format!(".github/workflows/{file}.yml"));
        assert!(!workflow.contains("components:"), "{file}");
        assert!(!workflow.contains("run: go install "), "{file}");
        assert!(workflow.contains("rust-toolchain@"));
        assert_eq!(
            workflow.matches("run: harness tools install").count(),
            installs
        );
    }
}
