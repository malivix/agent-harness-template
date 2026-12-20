//! `[[adopt_pack]]` (ruling R-342): template files that moved into a pack stay in a project
//! whose lock holds them, with no content change and no removal.

use super::*;

const MOVED: &str = "version = 1\n[[adopt_pack]]\npack = \"extra\"\n";

const EXTRA: &str = "version = 1\n[pack]\nname = \"extra\"\nversion = \"0.1.0\"\n\
                     description = \"Moved docs.\"\n[files]\n\
                     \"docs/a.md\" = \"docs/rules/a.md\"\n\"docs/b.md\" = \"docs/rules/b.md\"\n";

fn planned(report: &Report) -> String {
    report.lines.join("\n")
}

/// The template moves two files into the pack `extra` at the same version; the project edited
/// one of them. The upgrade adopts the pack: both files stay as they are, the lock rows become
/// pack rows, the seed files do not change, and a second upgrade finds nothing to do.
#[test]
fn adopt_pack_keeps_locked_files_without_drift() {
    let fixture = Fixture::new("upgrade_adopt_pack");
    let docs = [
        ("docs/rules/a.md", "a\n"),
        ("docs/rules/b.md", "b\n"),
        ("docs/rules/kept.md", "k\n"),
    ];
    let v1 = source_at(&fixture, "v1", "0.1.0", &docs);
    let root = fixture.root().join("app");
    std::fs::create_dir_all(&root).unwrap();
    let options = Options {
        from: Some(v1.dir),
        packs: Some(Vec::new()),
        yes: true,
        ..Options::default()
    };
    init::run_in(&root, &options, Who::Agent).unwrap();
    fixture.write("app/docs/rules/b.md", "b local\n");
    let seeds: Vec<String> = ["gates", "quality", "tools"]
        .iter()
        .map(|name| read(&fixture, &format!("harness/{name}.toml")))
        .collect();

    let v2 = source_at(&fixture, "v2", "0.1.0", &[("docs/rules/kept.md", "k\n")]);
    fixture.write("v2/packs/extra/pack.toml", EXTRA);
    fixture.write("v2/packs/extra/docs/a.md", "a\n");
    fixture.write("v2/packs/extra/docs/b.md", "b\n");
    fixture.write("v2/migrations/0.2.0.toml", MOVED);

    let check = run_in(&root, &v2, Mode::Check).unwrap();
    let text = planned(&check);
    assert!(text.contains("migrate: adopt pack extra"), "{text}");
    assert!(text.contains("remove 0, leave-edited 0"), "{text}");
    assert!(!text.contains("\nremove "), "{text}");

    let report = run_in(&root, &v2, Mode::Apply).unwrap();
    let applied = planned(&report);
    assert!(applied.contains("remove 0, leave-edited 0"), "{applied}");
    assert_eq!(read(&fixture, "docs/rules/a.md"), "a\n");
    assert_eq!(read(&fixture, "docs/rules/b.md"), "b local\n");
    assert!(!root.join("docs/rules/b.md.harness-new").exists());
    for (name, before) in ["gates", "quality", "tools"].iter().zip(&seeds) {
        let path = format!("harness/{name}.toml");
        assert_eq!(&read(&fixture, &path), before, "{path}");
        assert!(!root.join(format!("{path}.harness-new")).exists(), "{path}");
    }
    let lock = Lock::load(&root).unwrap().unwrap();
    assert_eq!(lock.packs, ["extra", "core"]);
    for path in ["docs/rules/a.md", "docs/rules/b.md"] {
        assert_eq!(lock.entry(path).map(|entry| entry.class), Some(Class::Pack));
    }
    let project = crate::config::project::Project::load(&root).unwrap();
    assert_eq!(project.project.packs, ["extra", "core"]);

    let again = run_in(&root, &v2, Mode::Check).unwrap();
    assert_eq!(again.code, ExitCode::Success, "{}", planned(&again));
    assert!(!planned(&again).contains("adopt"), "{}", planned(&again));
}

/// The manifest of a source whose `OWN.md` is a local file, wherever it comes from.
const LOCAL_OWN: &str =
    "version = 1\nlocal = [\"harness/project.toml\", \"harness/policy.toml\", \"OWN.md\"]\n";

/// A local file that moves into a pack stays the project's own (ruling R-343): the project
/// had its own `OWN.md` before `init`, and the upgrade that adopts the pack neither replaces
/// it nor proposes a copy, even when the pack's text differs; the lock row stays `local`.
/// A new project that asks for the pack and has its own copy keeps it the same way.
#[test]
fn a_local_file_in_a_pack_stays_the_projects_own() {
    let fixture = Fixture::new("upgrade_adopt_pack_local");
    let v1 = source_at(
        &fixture,
        "v1",
        "0.1.0",
        &[("docs/rules/a.md", "a\n"), ("OWN.md", "own template\n")],
    );
    fixture.write("v1/harness-template.toml", LOCAL_OWN);
    let v1 = source::open(&v1.dir).unwrap();
    let root = fixture.root().join("app");
    fixture.write("app/OWN.md", "ours\n");
    let options = Options {
        from: Some(v1.dir),
        packs: Some(Vec::new()),
        yes: true,
        ..Options::default()
    };
    init::run_in(&root, &options, Who::Agent).unwrap();
    assert_eq!(read(&fixture, "OWN.md"), "ours\n");

    let v2 = source_at(&fixture, "v2", "0.1.0", &[]);
    fixture.write("v2/harness-template.toml", LOCAL_OWN);
    fixture.write(
        "v2/packs/extra/pack.toml",
        "version = 1\n[pack]\nname = \"extra\"\nversion = \"0.1.0\"\n\
         description = \"Moved docs.\"\n[files]\n\
         \"docs/a.md\" = \"docs/rules/a.md\"\n\"root/OWN.md\" = \"OWN.md\"\n",
    );
    fixture.write("v2/packs/extra/docs/a.md", "a\n");
    fixture.write("v2/packs/extra/root/OWN.md", "own template, new text\n");
    fixture.write("v2/migrations/0.2.0.toml", MOVED);
    let v2 = source::open(&v2.dir).unwrap();

    let report = run_in(&root, &v2, Mode::Apply).unwrap();
    let applied = planned(&report);
    assert!(applied.contains("migrate: adopt pack extra"), "{applied}");
    assert_eq!(read(&fixture, "OWN.md"), "ours\n", "{applied}");
    assert!(!root.join("OWN.md.harness-new").exists(), "{applied}");
    let lock = Lock::load(&root).unwrap().unwrap();
    assert_eq!(
        lock.entry("OWN.md").map(|entry| entry.class),
        Some(Class::Local)
    );
    assert_eq!(
        lock.entry("docs/rules/a.md").map(|entry| entry.class),
        Some(Class::Pack)
    );
    let again = run_in(&root, &v2, Mode::Check).unwrap();
    assert_eq!(again.code, ExitCode::Success, "{}", planned(&again));

    let fresh = fixture.root().join("fresh");
    fixture.write("fresh/OWN.md", "theirs\n");
    let asked = Options {
        from: Some(v2.dir),
        packs: Some(vec!["extra".to_owned()]),
        yes: true,
        ..Options::default()
    };
    let init = init::run_in(&fresh, &asked, Who::Agent).unwrap();
    assert_eq!(
        std::fs::read_to_string(fresh.join("OWN.md")).unwrap(),
        "theirs\n"
    );
    assert!(
        !fresh.join("OWN.md.harness-new").exists(),
        "{:?}",
        init.lines
    );
    let fresh_lock = Lock::load(&fresh).unwrap().unwrap();
    assert_eq!(
        fresh_lock.entry("OWN.md").map(|entry| entry.class),
        Some(Class::Local)
    );
}

/// A project that never held the moved files is not given the pack.
#[test]
fn adopt_pack_skips_a_project_without_the_files() {
    let fixture = Fixture::new("upgrade_adopt_pack_none");
    let v1 = source_at(&fixture, "v1", "0.1.0", &[("docs/rules/kept.md", "k\n")]);
    let root = fixture.root().join("app");
    std::fs::create_dir_all(&root).unwrap();
    let options = Options {
        from: Some(v1.dir.clone()),
        packs: Some(Vec::new()),
        yes: true,
        ..Options::default()
    };
    init::run_in(&root, &options, Who::Agent).unwrap();
    fixture.write("v1/packs/extra/pack.toml", EXTRA);
    fixture.write("v1/packs/extra/docs/a.md", "a\n");
    fixture.write("v1/packs/extra/docs/b.md", "b\n");
    fixture.write("v1/migrations/0.2.0.toml", MOVED);
    let report = run_in(&root, &v1, Mode::Apply).unwrap();
    assert!(!planned(&report).contains("adopt"), "{}", planned(&report));
    assert!(!root.join("docs/rules/a.md").exists());
    assert_eq!(Lock::load(&root).unwrap().unwrap().packs, ["core"]);
}

/// Copies the folder `from` to `to`, links as links.
#[cfg(unix)]
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let (path, target) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type().unwrap();
        if kind.is_symlink() {
            std::os::unix::fs::symlink(std::fs::read_link(&path).unwrap(), &target).unwrap();
        } else if kind.is_dir() {
            copy_tree(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

/// The shipped template before the packs `moved`: their files back under `template/`, the
/// packs gone, and no migration.
#[cfg(unix)]
fn template_before(fixture: &Fixture, moved: &[&str]) -> Source {
    let shipped = source::built_in();
    let old = fixture.root().join("old");
    for part in ["template", "packs"] {
        copy_tree(&shipped.join(part), &old.join(part));
    }
    for file in ["VERSION", "harness-template.toml"] {
        std::fs::copy(shipped.join(file), old.join(file)).unwrap();
    }
    for name in moved {
        let pack = crate::pack::load(&shipped.join("packs"), name).unwrap();
        for (from, target) in &pack.files {
            let crate::pack::Target::Path(to) = target else {
                panic!("{from}: the {name} pack installs each file at one path");
            };
            let to = old.join("template").join(to);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::copy(pack.dir.join(from), to).unwrap();
        }
        std::fs::remove_dir_all(old.join("packs").join(name)).unwrap();
    }
    source::open(&old).unwrap()
}

/// The shipped template before the standards pack.
#[cfg(unix)]
fn template_before_the_pack(fixture: &Fixture) -> Source {
    template_before(fixture, &["standards"])
}

/// A project made by the template before the move, with one standards file edited, upgrades
/// to the shipped template with no removal, and each of the 18 moved files byte-identical. The
/// pack is added; `agent-conduct.md` stays a template file and takes its new text.
#[cfg(unix)]
#[test]
fn the_standards_move_removes_no_file_from_an_adopted_project() {
    let fixture = Fixture::new("upgrade_standards_move");
    let old = template_before_the_pack(&fixture);
    let root = fixture.root().join("app");
    std::fs::create_dir_all(&root).unwrap();
    let options = Options {
        from: Some(old.dir),
        packs: Some(Vec::new()),
        yes: true,
        ..Options::default()
    };
    init::run_in(&root, &options, Who::Agent).unwrap();
    fixture.write("app/docs/standards/code.md", "# our own code rules\n");
    let standards = |dir: &Path| -> std::collections::BTreeMap<String, Vec<u8>> {
        std::fs::read_dir(dir.join("docs/standards"))
            .unwrap()
            .flatten()
            .filter(|entry| entry.path().is_file())
            .map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                (name, std::fs::read(entry.path()).unwrap())
            })
            .collect()
    };
    let before = standards(&root);
    assert_eq!(before.len(), 19);

    let new = source::open(&source::built_in()).unwrap();
    let check = run_in(&root, &new, Mode::Check).unwrap();
    let text = planned(&check);
    assert!(text.contains("migrate: adopt pack standards"), "{text}");
    assert!(
        text.contains("remove 0, leave-edited 0, leave-linked 0"),
        "{text}"
    );

    let report = run_in(&root, &new, Mode::Apply).unwrap();
    let applied = planned(&report);
    assert!(
        applied.contains("remove 0, leave-edited 0, leave-linked 0"),
        "{applied}"
    );
    let after = standards(&root);
    assert_eq!(after.len(), 19, "{applied}");
    for (name, bytes) in &before {
        if name != "agent-conduct.md" {
            assert_eq!(after.get(name), Some(bytes), "{name} changed");
        }
    }
    assert!(!root.join("docs/standards/code.md.harness-new").exists());
    let lock = Lock::load(&root).unwrap().unwrap();
    assert_eq!(lock.packs, ["standards", "core"]);
    for name in before.keys() {
        let class = lock
            .entry(&format!("docs/standards/{name}"))
            .map(|entry| entry.class);
        let want = if name == "agent-conduct.md" {
            Class::Template
        } else {
            Class::Pack
        };
        assert_eq!(class, Some(want), "{name}");
    }
    let again = run_in(&root, &new, Mode::Check).unwrap();
    assert_eq!(again.code, ExitCode::Success, "{}", planned(&again));
}

/// A new project gets only `agent-conduct.md` of the standards, and an upgrade does not add
/// the pack to it.
#[test]
fn a_new_project_gets_agent_conduct_only_and_keeps_its_packs() {
    let fixture = Fixture::new("upgrade_standards_new");
    let source = core_project(&fixture);
    let names: Vec<String> = std::fs::read_dir(fixture.root().join("docs/standards"))
        .unwrap()
        .flatten()
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["agent-conduct.md"]);
    let report = run_in(fixture.root(), &source, Mode::Apply).unwrap();
    assert!(!planned(&report).contains("adopt"), "{}", planned(&report));
    let lock = Lock::load(fixture.root()).unwrap().unwrap();
    assert_eq!(lock.packs, ["core"]);
}

/// The install paths of the shipped docs pack.
fn docs_paths() -> Vec<String> {
    let pack = crate::pack::load(&source::built_in().join("packs"), "docs").unwrap();
    pack.files
        .values()
        .map(|target| match target {
            crate::pack::Target::Path(to) | crate::pack::Target::When { to, .. } => to.clone(),
        })
        .collect()
}

/// The bytes of each of `paths` under `root`; `None` for a missing file.
fn contents(root: &Path, paths: &[String]) -> Vec<(String, Option<Vec<u8>>)> {
    paths
        .iter()
        .map(|path| (path.clone(), std::fs::read(root.join(path)).ok()))
        .collect()
}

/// A project made by the template before the docs pack (ruling R-343), with one template file
/// and one local file of the pack edited, upgrades with no removal and every moved file
/// byte-identical. The pack is added; its template files become pack rows and its local files
/// stay local rows.
#[cfg(unix)]
#[test]
fn the_docs_move_removes_no_file_from_an_adopted_project() {
    let fixture = Fixture::new("upgrade_docs_move");
    let old = template_before(&fixture, &["docs"]);
    let root = fixture.root().join("app");
    std::fs::create_dir_all(&root).unwrap();
    let options = Options {
        from: Some(old.dir),
        packs: Some(Vec::new()),
        yes: true,
        ..Options::default()
    };
    init::run_in(&root, &options, Who::Agent).unwrap();
    fixture.write("app/docs/improve.md", "# our own improvement notes\n");
    fixture.write("app/ARCHITECTURE.md", "# our architecture\n");
    let paths = docs_paths();
    assert_eq!(paths.len(), 24);
    let before = contents(&root, &paths);
    assert!(
        before.iter().all(|(_, bytes)| bytes.is_some()),
        "{before:?}"
    );

    let new = source::open(&source::built_in()).unwrap();
    let check = run_in(&root, &new, Mode::Check).unwrap();
    let text = planned(&check);
    assert!(text.contains("migrate: adopt pack docs"), "{text}");
    assert!(!text.contains("adopt pack standards"), "{text}");
    assert!(
        text.contains("remove 0, leave-edited 0, leave-linked 0"),
        "{text}"
    );

    let report = run_in(&root, &new, Mode::Apply).unwrap();
    let applied = planned(&report);
    assert!(
        applied.contains("remove 0, leave-edited 0, leave-linked 0"),
        "{applied}"
    );
    assert_eq!(contents(&root, &paths), before, "{applied}");
    for path in &paths {
        let copy = root.join(format!("{path}.harness-new"));
        assert!(!copy.exists(), "{path}: {applied}");
    }
    let lock = Lock::load(&root).unwrap().unwrap();
    assert_eq!(lock.packs, ["docs", "core"]);
    let manifest = crate::scaffold::manifest::Manifest::load(&new.dir).unwrap();
    for path in &paths {
        let want = if manifest.class_of(path) == Class::Local {
            Class::Local
        } else {
            Class::Pack
        };
        assert_eq!(
            lock.entry(path).map(|entry| entry.class),
            Some(want),
            "{path}"
        );
    }
    let again = run_in(&root, &new, Mode::Check).unwrap();
    assert_eq!(again.code, ExitCode::Success, "{}", planned(&again));
    assert!(!planned(&again).contains("adopt"), "{}", planned(&again));
}

/// A project made before both moves (rulings R-342 and R-343) adopts both packs in one
/// upgrade and keeps every file of both.
#[cfg(unix)]
#[test]
fn a_project_two_moves_behind_adopts_both_packs() {
    let fixture = Fixture::new("upgrade_both_moves");
    let old = template_before(&fixture, &["standards", "docs"]);
    let root = fixture.root().join("app");
    std::fs::create_dir_all(&root).unwrap();
    let options = Options {
        from: Some(old.dir),
        packs: Some(Vec::new()),
        yes: true,
        ..Options::default()
    };
    init::run_in(&root, &options, Who::Agent).unwrap();
    let standards = crate::pack::load(&source::built_in().join("packs"), "standards").unwrap();
    let mut paths = docs_paths();
    paths.extend(standards.files.values().map(|target| match target {
        crate::pack::Target::Path(to) | crate::pack::Target::When { to, .. } => to.clone(),
    }));
    assert_eq!(paths.len(), 42);
    let before = contents(&root, &paths);

    let new = source::open(&source::built_in()).unwrap();
    let report = run_in(&root, &new, Mode::Apply).unwrap();
    let applied = planned(&report);
    assert!(
        applied.contains("migrate: adopt pack standards"),
        "{applied}"
    );
    assert!(applied.contains("migrate: adopt pack docs"), "{applied}");
    assert!(
        applied.contains("remove 0, leave-edited 0, leave-linked 0"),
        "{applied}"
    );
    assert_eq!(contents(&root, &paths), before, "{applied}");
    let lock = Lock::load(&root).unwrap().unwrap();
    assert_eq!(lock.packs, ["standards", "docs", "core"]);
    let again = run_in(&root, &new, Mode::Check).unwrap();
    assert_eq!(again.code, ExitCode::Success, "{}", planned(&again));
}

/// A new project gets none of the docs pack's files unless it asks for the pack, and an
/// upgrade does not add the pack.
#[test]
fn a_new_project_gets_the_docs_scaffolding_only_when_asked() {
    let fixture = Fixture::new("upgrade_docs_new");
    let source = core_project(&fixture);
    let paths = docs_paths();
    let found: Vec<&String> = paths
        .iter()
        .filter(|path| fixture.root().join(path).exists())
        .collect();
    assert!(found.is_empty(), "{found:?}");
    assert!(fixture.root().join("docs/owner-queue.md").is_file());
    let report = run_in(fixture.root(), &source, Mode::Apply).unwrap();
    assert!(!planned(&report).contains("adopt"), "{}", planned(&report));

    let asked = fixture.root().join("asked");
    let options = Options {
        packs: Some(vec!["docs".to_owned()]),
        yes: true,
        ..Options::default()
    };
    init::run_in(&asked, &options, Who::Agent).unwrap();
    let missing: Vec<&String> = paths
        .iter()
        .filter(|path| !asked.join(path).is_file())
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
    let lock = Lock::load(&asked).unwrap().unwrap();
    assert_eq!(
        lock.entry("SECURITY.md").map(|entry| entry.class),
        Some(Class::Local)
    );
    assert_eq!(
        lock.entry("docs/improve.md").map(|entry| entry.class),
        Some(Class::Pack)
    );
}
