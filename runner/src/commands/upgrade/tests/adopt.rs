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
