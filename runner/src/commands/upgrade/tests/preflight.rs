//! A pack addition keeps local project data and any updates from earlier packs.

use super::*;
use crate::config::project::Project;

const EXTRA: &str = r#"version = 1
[pack]
name = "extra"
version = "0.1.0"
description = "One extra step."

[[gates.fast]]
id = "extra"
program = "example"
parser = "exit-code"
measure = "QM-01"
timeout_s = 1
"#;

fn check_conflict(version: &str) {
    let fixture = Fixture::new(&format!("upgrade_pack_conflict_{version}"));
    let (root, _) = v1_project_and_v2(&fixture);
    let source = source::open(&fixture.root().join(version)).unwrap();
    fixture.write(
        &format!("{version}/packs/extra/pack.toml"),
        &EXTRA.replace("id = \"extra\"", "id = \"links\""),
    );
    let files = [
        "harness/project.toml",
        "harness/harness.lock",
        "harness/gates.toml",
        "harness/quality.toml",
        "harness/tools.toml",
    ];
    let before = files.map(|path| read(&fixture, path));
    let error = run_with(&root, &source, Mode::Apply, &["extra".to_owned()]).unwrap_err();
    let message = error.to_string();
    assert!(
        message.contains("two packs") && message.contains("`links`"),
        "{message}"
    );
    assert!(!root.join("docs/a2.md").exists(), "unexpected migration");
    assert_eq!(read(&fixture, "docs/a.md"), "a1\n");
    for (path, old) in files.into_iter().zip(before) {
        assert!(read(&fixture, path) == old, "unexpected change to {path}");
    }
    // A plain upgrade must still work without the rejected pack.
    run_in(&root, &source, Mode::Apply).unwrap();
    assert_eq!(Project::load(&root).unwrap().project.packs, ["core"]);
}

#[test]
fn a_conflicting_pack_cannot_change_the_project() {
    check_conflict("v1");
}

#[test]
fn a_conflicting_pack_cannot_start_a_migration() {
    check_conflict("v2");
}

#[test]
fn a_pack_addition_keeps_the_result_of_a_project_key_migration() {
    let fixture = Fixture::new("upgrade_pack_move_key");
    let (root, source) = v1_project_and_v2(&fixture);
    fixture.write("v2/packs/extra/pack.toml", EXTRA);
    fixture.write(
        "v2/migrations/0.2.0.toml",
        "version = 1\n[[move_key]]\nfile = \"harness/project.toml\"\n\
         from = \"owner.name\"\nto = \"project.description\"\n",
    );
    let before = Project::load(&root).unwrap();
    assert_ne!(before.owner.name, before.project.description);
    run_with(&root, &source, Mode::Apply, &["extra".to_owned()]).unwrap();
    let after = Project::load(&root).unwrap();
    assert_eq!(after.project.description, before.owner.name);
    assert_eq!(after.project.packs, ["extra", "core"]);
}

#[test]
fn a_pack_can_extend_a_quoted_packs_key() {
    let fixture = Fixture::new("upgrade_pack_quoted");
    let (root, _) = v1_project_and_v2(&fixture);
    let source = source::open(&fixture.root().join("v1")).unwrap();
    fixture.write("v1/packs/extra/pack.toml", EXTRA);
    let edited = read(&fixture, "harness/project.toml").replacen("packs =", "\"packs\" =", 1);
    fixture.write("app/harness/project.toml", &edited);
    assert_eq!(Project::load(&root).unwrap().project.packs, ["core"]);
    run_with(&root, &source, Mode::Apply, &["extra".to_owned()]).unwrap();
    assert_eq!(
        Project::load(&root).unwrap().project.packs,
        ["extra", "core"]
    );
}

#[test]
fn a_bad_pack_list_leaves_the_project_and_pending_migration_alone() {
    let fixture = Fixture::new("upgrade_pack_list");
    let (root, source) = v1_project_and_v2(&fixture);
    let current = source::open(&fixture.root().join("v1")).unwrap();
    fixture.write("v1/packs/extra/pack.toml", EXTRA);
    fixture.write("v2/packs/extra/pack.toml", EXTRA);
    let before = read(&fixture, "harness/project.toml");
    let lock = read(&fixture, "harness/harness.lock");
    let names = ["extra".to_owned(), "absent".to_owned()];
    for template in [&current, &source] {
        let error = run_with(&root, template, Mode::Apply, &names).unwrap_err();
        assert!(error.to_string().contains("no pack `absent`"), "{error}");
        assert_eq!(read(&fixture, "harness/project.toml"), before);
        assert_eq!(read(&fixture, "harness/harness.lock"), lock);
    }
    assert_eq!(read(&fixture, "docs/a.md"), "a1\n");
    assert!(!root.join("docs/a2.md").exists());
    run_in(&root, &source, Mode::Apply).unwrap();
    assert_eq!(read(&fixture, "docs/a2.md"), "a2\n");
    assert!(!read(&fixture, "harness/gates.toml").contains("id = \"extra\""));
}

#[test]
fn a_pack_extends_a_multiline_list_of_probes_once() {
    let fixture = Fixture::new("upgrade_pack_probes");
    let source = core_project(&fixture);
    let root = fixture.root();
    let path = root.join("harness/project.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    let probes = "[\n  [\"local\", \"--version\"],\n  [\"other\"]\n]";
    let edited = crate::scaffold::toml_text::set_key(&text, "doctor", "probes", probes);
    std::fs::write(&path, edited).unwrap();
    assert_eq!(Project::load(root).unwrap().doctor.probes.len(), 2);
    let add = || run_with(root, &source, Mode::Apply, &["python".to_owned()]).unwrap();
    add();
    assert_eq!(
        Project::load(root).unwrap().doctor.probes,
        [
            vec!["local", "--version"],
            vec!["other"],
            vec!["python3", "--version"]
        ]
    );
    let first = std::fs::read(&path).unwrap();
    add();
    assert_eq!(std::fs::read(&path).unwrap(), first);
}

#[test]
fn an_added_pack_keeps_an_update_to_an_installed_pack_at_the_same_version() {
    let fixture = Fixture::new("upgrade_pack_seed_history");
    let (root, _) = v1_project_and_v2(&fixture);
    let source = source::open(&fixture.root().join("v1")).unwrap();
    fixture.write("v1/packs/extra/pack.toml", EXTRA);
    let path = source.packs().join("core/pack.toml");
    let core = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        format!("{core}\n[[gates.fast]]\nid = \"new-core\"\ncheck = \"links\"\n"),
    )
    .unwrap();
    let added = run_with(&root, &source, Mode::Apply, &["extra".to_owned()]).unwrap();
    let local = read(&fixture, "harness/gates.toml");
    assert!(local.contains("id = \"extra\""));
    assert!(!local.contains("id = \"new-core\""));
    let copy = "harness/gates.toml.harness-new";
    assert!(root.join(copy).exists(), "{:?}", added.lines);
    let offered = read(&fixture, copy);
    assert!(offered.contains("id = \"extra\""));
    assert!(offered.contains("id = \"new-core\""));
    assert!(!root.join("harness/tools.toml.harness-new").exists());
    std::fs::remove_file(root.join(copy)).unwrap();
    run_in(&root, &source, Mode::Apply).unwrap();
    assert!(!root.join(copy).exists());
}

fn legacy_project(name: &str) -> (Fixture, PathBuf, Source, String) {
    let fixture = Fixture::new(name);
    let (root, source) = v1_project_and_v2(&fixture);
    fixture.write("v2/packs/extra/pack.toml", EXTRA);
    fixture.write(
        "v2/migrations/0.2.0.toml",
        "version = 1\n[[move_key]]\nfile = \"harness/project.toml\"\n\
         from = \"project.old_description\"\nto = \"project.description\"\n",
    );
    let path = "harness/project.toml";
    let old = read(&fixture, path).replace("description =", "old_description =");
    assert!(old.contains("old_description ="));
    fixture.write("app/harness/project.toml", &old);
    (fixture, root, source, old)
}

#[test]
fn an_obsolete_key_does_not_prevent_its_own_migration() {
    let (fixture, root, source, old) = legacy_project("upgrade_old_plain");
    run_in(&root, &source, Mode::Apply).unwrap();
    assert_eq!(
        read(&fixture, "harness/project.toml"),
        old.replace("old_description", "description")
    );
}

#[test]
fn an_obsolete_key_can_be_previewed_and_upgraded_with_a_pack() {
    let (fixture, root, source, old) = legacy_project("upgrade_old_pack");
    let path = "harness/project.toml";
    let preview = run_in(&root, &source, Mode::Check).unwrap();
    assert_eq!(preview.code, ExitCode::Failed);
    assert_eq!(read(&fixture, path), old);
    let error = run_with(&root, &source, Mode::Apply, &["absent".to_owned()]).unwrap_err();
    assert!(error.to_string().contains("no pack `absent`"), "{error}");
    assert_eq!(read(&fixture, path), old);
    run_with(&root, &source, Mode::Apply, &["extra".to_owned()]).unwrap();
    let project = Project::load(&root).unwrap();
    assert_eq!(project.project.packs, ["extra", "core"]);
    assert!(!read(&fixture, path).contains("old_description"));
}

#[test]
fn an_upgrade_keeps_comments_in_the_root_and_seed_arrays() {
    use crate::scaffold::toml_text::set_key;
    let fixture = Fixture::new("root_array_comments");
    let source = core_project(&fixture);
    let root = fixture.root();
    let path = root.join("harness/project.toml");
    let original = std::fs::read_to_string(&path).unwrap();
    let packs = "[\n  'core', # local rationale\n]";
    let probes = "[\n  ['local', '#'], # first probe\n  ['other'] # other, no comma\n]";
    let edited = set_key(&original, "project", "packs", packs);
    let edited = set_key(&edited, "doctor", "probes", probes);
    std::fs::write(&path, edited).unwrap();
    let add = || run_with(root, &source, Mode::Apply, &["python".to_owned()]).unwrap();
    add();
    let updated = std::fs::read_to_string(&path).unwrap();
    assert!(updated.contains("'core', # local rationale"));
    assert!(updated.contains("['local', '#'], # first probe"));
    assert!(updated.contains("# other, no comma"));
    let project = Project::load(root).unwrap();
    assert_eq!(project.project.packs, ["python", "core"]);
    assert_eq!(project.doctor.probes.len(), 3);
    add();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), updated);
}
