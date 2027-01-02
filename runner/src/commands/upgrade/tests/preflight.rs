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
    edit_gates(&fixture);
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
    assert!(root.join(copy).exists(), "{:?}", added.lines());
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
            .replace("\"0.1.0\"", "\"0.2.0\"")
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

/// [`untouched_defaults`] in a project that edited its gates.
fn revised_defaults(fixture: &Fixture) -> (PathBuf, Source) {
    let found = untouched_defaults(fixture);
    edit_gates(fixture);
    found
}

fn edit_gates(fixture: &Fixture) {
    let path = "harness/gates.toml";
    fixture.write(
        &format!("app/{path}"),
        &format!("{}# ours\n", read(fixture, path)),
    );
}

/// A project whose packs give one step more than at its installation.
fn untouched_defaults(fixture: &Fixture) -> (PathBuf, Source) {
    let (root, _) = v1_project_and_v2(fixture);
    let source = source::open(&fixture.root().join("v1")).unwrap();
    let path = source.packs().join("core/pack.toml");
    let core = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        path,
        format!("{core}\n[[gates.fast]]\nid = \"second-links\"\ncheck = \"links\"\n"),
    )
    .unwrap();
    (root, source)
}

#[test]
fn preview_detects_only_the_pack_defaults_changed() {
    let fixture = Fixture::new("upgrade_pack_only");
    let (root, source) = revised_defaults(&fixture);
    let gates = read(&fixture, "harness/gates.toml");
    let lock = read(&fixture, "harness/harness.lock");
    let copy = "harness/gates.toml.harness-new";
    let check = run_in(&root, &source, Mode::Check).unwrap();
    assert_eq!(check.code, ExitCode::Failed, "{:?}", check.lines());
    assert!(
        check.lines().join("\n").contains(copy),
        "{:?}",
        check.lines()
    );
    assert!(!root.join(copy).exists());
    assert_eq!(read(&fixture, "harness/harness.lock"), lock);
    run_in(&root, &source, Mode::Apply).unwrap();
    assert!(read(&fixture, copy).contains("second-links"));
    assert_eq!(read(&fixture, "harness/gates.toml"), gates);
    assert_eq!(
        run_in(&root, &source, Mode::Check).unwrap().code,
        ExitCode::Success
    );
}

/// Settings that nobody edited follow the packs, so an upgrade brings the project what is new
/// without a copy to merge. One edited file of the three keeps them all, because they fit together.
#[test]
fn an_upgrade_replaces_gates_that_nobody_edited() {
    for (name, edited) in [
        ("upgrade_gates_untouched", None),
        ("upgrade_gates_kept", Some("harness/gates.toml")),
        ("upgrade_gates_kept_by_rows", Some("harness/quality.toml")),
    ] {
        let fixture = Fixture::new(name);
        let (root, source) = untouched_defaults(&fixture);
        if let Some(path) = edited {
            fixture.write(
                &format!("app/{path}"),
                &format!("{}# ours\n", read(&fixture, path)),
            );
        }
        let before = read(&fixture, "harness/gates.toml");
        let check = run_in(&root, &source, Mode::Check).unwrap();
        let planned = check.lines().join("\n");
        let line = "harness/gates.toml, which nobody edited; new steps: second-links";
        assert_eq!(planned.contains(line), edited.is_none(), "{planned}");
        assert_eq!(read(&fixture, "harness/gates.toml"), before);
        let done = run_in(&root, &source, Mode::Apply)
            .unwrap()
            .lines()
            .join("\n");
        assert_eq!(done.contains(line), edited.is_none(), "{done}");
        let after = read(&fixture, "harness/gates.toml");
        assert_eq!(after.contains("second-links"), edited.is_none());
        assert_eq!(after == before, edited.is_some());
        let copy = root.join("harness/gates.toml.harness-new");
        assert_eq!(copy.exists(), edited.is_some());
        let again = run_in(&root, &source, Mode::Check).unwrap();
        assert_eq!(again.code, ExitCode::Success, "{:?}", again.lines());
    }
}

#[test]
fn a_new_pack_default_preserves_an_unresolved_copy() {
    let fixture = Fixture::new("upgrade_pack_edited_copy");
    let (root, source) = revised_defaults(&fixture);
    let copy = "harness/gates.toml.harness-new";
    fixture.write(&format!("app/{copy}"), "# proposed local changes\n");
    let lock = read(&fixture, "harness/harness.lock");
    let applied = run_in(&root, &source, Mode::Apply);
    assert_eq!(read(&fixture, copy), "# proposed local changes\n");
    assert_eq!(read(&fixture, "harness/harness.lock"), lock);
    assert!(applied.unwrap_err().to_string().contains(copy));
}

#[test]
fn preview_reports_a_lock_only_pack_update_without_a_copy() {
    let fixture = Fixture::new("upgrade_pack_digest");
    let (root, source) = revised_defaults(&fixture);
    let lock = Lock::load(&root).unwrap().unwrap();
    let next = seeds(&root, &source, &lock, None).unwrap();
    fixture.write("app/harness/gates.toml", &next.gates);
    let preview = run_in(&root, &source, Mode::Check).unwrap();
    assert_eq!(preview.code, ExitCode::Failed, "{:?}", preview.lines());
    let lines = preview.lines().join("\n");
    assert!(lines.contains("harness/gates.toml"), "{lines}");
    assert!(!lines.contains("gates.toml.harness-new"));
    run_in(&root, &source, Mode::Apply).unwrap();
    assert!(!root.join("harness/gates.toml.harness-new").exists());
    assert_eq!(
        run_in(&root, &source, Mode::Check).unwrap().code,
        ExitCode::Success
    );
}

#[test]
fn another_upgrade_keeps_edits_to_a_template_copy() {
    let fixture = Fixture::new("upgrade_template_copy_conflict");
    let (root, source) = v1_project_and_v2(&fixture);
    fixture.write("app/docs/b.md.harness-new", "in review\n");
    let applied = run_in(&root, &source, Mode::Apply);
    assert_eq!(read(&fixture, "docs/b.md.harness-new"), "in review\n");
    assert_eq!(read(&fixture, "docs/b.md"), "b local\n");
    assert!(
        applied
            .unwrap_err()
            .to_string()
            .contains("docs/b.md.harness-new")
    );
}

#[test]
fn repeated_install_keeps_an_edited_template_copy() {
    let fixture = Fixture::new("install_copy_conflict");
    let (root, source) = v1_project_and_v2(&fixture);
    let mut lock = Lock::load(&root).unwrap().unwrap();
    let items = files::desired(&root, &source, &lock.packs).unwrap();
    fixture.write("app/docs/b.md.harness-new", "review edits\n");
    let result = crate::scaffold::install::install_all(&root, &items, &[], &mut lock);
    assert_eq!(read(&fixture, "docs/b.md.harness-new"), "review edits\n");
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("docs/b.md.harness-new")
    );
}

#[test]
fn repeated_sync_keeps_an_edited_workflow_copy() {
    use crate::sync::{Output, Prior, write_guarded};
    let fixture = Fixture::new("sync_copy_conflict");
    let root = fixture.root();
    let path = ".github/workflows/ci.yml";
    let copy = ".github/workflows/ci.yml.harness-new";
    fixture.write(path, "name: ours\n");
    let outputs = [Output {
        path: path.to_owned(),
        text: "name: generated\n".to_owned(),
        whole: true,
    }];
    let sync = || write_guarded(root, &outputs, Prior::KeepExisting);
    sync().unwrap();
    sync().unwrap();
    fixture.write(copy, "name: review\n");
    let result = sync();
    assert_eq!(
        std::fs::read_to_string(root.join(copy)).unwrap(),
        "name: review\n"
    );
    assert!(result.unwrap_err().to_string().contains(copy));
}

#[test]
fn an_occupied_pack_copy_is_detected_before_template_writes() {
    let fixture = Fixture::new("upgrade_pack_conflict_before_template");
    let (root, source) = revised_defaults(&fixture);
    fixture.write("v1/template/docs/a.md", "updated template\n");
    fixture.write("app/harness/gates.toml.harness-new", "proposal\n");
    let before = read(&fixture, "docs/a.md");
    let result = run_in(&root, &source, Mode::Apply);
    assert_eq!(read(&fixture, "docs/a.md"), before);
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("gates.toml.harness-new")
    );
}

#[cfg(unix)]
#[test]
fn a_link_to_matching_bytes_cannot_stand_in_for_a_pack_copy() {
    let fixture = Fixture::new("upgrade_pack_copy_link");
    let (root, source) = revised_defaults(&fixture);
    let lock = Lock::load(&root).unwrap().unwrap();
    let next = seeds(&root, &source, &lock, None).unwrap();
    fixture.write("app/elsewhere", &next.gates);
    let copy = root.join("harness/gates.toml.harness-new");
    std::os::unix::fs::symlink("../elsewhere", &copy).unwrap();
    let check = run_in(&root, &source, Mode::Check).unwrap();
    assert!(
        check.lines().join("\n").contains("move it aside"),
        "{:?}",
        check.lines()
    );
    let error = run_in(&root, &source, Mode::Apply).unwrap_err();
    assert!(error.to_string().contains("gates.toml.harness-new"));
    assert!(copy.is_symlink());
    assert_eq!(read(&fixture, "elsewhere"), next.gates);
}

#[test]
fn preview_warns_before_a_template_copy_blocks_the_next_update() {
    let fixture = Fixture::new("upgrade_preview_edited_copy");
    let (root, source) = revised_defaults(&fixture);
    fixture.write("v1/template/docs/b.md", "updated template\n");
    fixture.write("v1/template/docs/a.md", "other change\n");
    fixture.write("app/docs/b.md.harness-new", "proposal\n");
    let preview = run_in(&root, &source, Mode::Check).unwrap();
    assert_eq!(preview.code, ExitCode::Failed);
    let text = preview.lines().join("\n");
    assert!(text.contains("move it aside"), "{text}");
    assert!(!text.contains("run harness upgrade"), "{text}");
    let error = run_in(&root, &source, Mode::Apply).unwrap_err();
    assert!(error.to_string().contains("docs/b.md.harness-new"));
    assert_eq!(read(&fixture, "docs/a.md"), "a1\n");
    assert!(!root.join("harness/gates.toml.harness-new").exists());
}

#[test]
fn preview_and_apply_identify_the_pending_copy_and_give_the_same_help() {
    let fixture = Fixture::new("upgrade_copy_help");
    let (root, source) = revised_defaults(&fixture);
    fixture.write("app/harness/gates.toml.harness-new", "proposal\n");
    let preview = run_in(&root, &source, Mode::Check).unwrap();
    let error = run_in(&root, &source, Mode::Apply).unwrap_err();
    let message = "pending-copy: kept `harness/gates.toml.harness-new`\nhelp: review the copy and move it aside before retrying";
    assert_eq!(error.to_string(), message);
    assert_eq!(error.exit_code(), ExitCode::Environment);
    assert!(preview.lines().join("\n").contains(message));
}

/// A folder of the project that is a link out of it stops the upgrade before the first write.
#[cfg(unix)]
#[test]
fn an_upgrade_never_writes_through_a_linked_folder() {
    let fixture = Fixture::new("upgrade_linked_folder");
    let (root, source) = revised_defaults(&fixture);
    fixture.write("v1/template/docs/a.md", "updated template\n");
    std::fs::rename(root.join("docs"), fixture.root().join("outside")).unwrap();
    std::os::unix::fs::symlink("../outside", root.join("docs")).unwrap();
    let before = std::fs::read_to_string(fixture.root().join("outside/a.md")).unwrap();
    for mode in [Mode::Check, Mode::Apply] {
        let error = run_in(&root, &source, mode).unwrap_err().to_string();
        assert!(error.contains("`docs/a.md` is no path inside"), "{error}");
    }
    let after = std::fs::read_to_string(fixture.root().join("outside/a.md")).unwrap();
    assert_eq!(after, before);
    assert!(!root.join("harness/gates.toml.harness-new").exists());
}

/// Each path the upgrade can write is checked before its first change, and `--check` reports
/// the same refusal: a sync output, the lock, a planned file, a migration path and a file that
/// a pack addition edits.
#[cfg(unix)]
#[test]
fn an_upgrade_refuses_a_bad_path_before_its_first_change() {
    for (path, packs) in [
        (".claude", None),
        (".codex", None),
        ("harness/harness.lock", None),
        ("guide", None),
        ("moved", None),
        ("harness/gates.toml", Some("python")),
    ] {
        let fixture = Fixture::new(&format!("upgrade_bad_path_{}", path.replace('/', "_")));
        let (root, source) = v1_project_and_v2(&fixture);
        fixture.write(
            "v2/migrations/0.2.0.toml",
            "version = 1\n[[rename]]\nfrom = \"docs/gone.md\"\nto = \"docs/gone2.md\"\n\
             [[rename]]\nfrom = \"docs/a.md\"\nto = \"moved/a.md\"\n",
        );
        fixture.write("v2/template/guide/new.md", "new\n");
        fixture.write(
            "v2/packs/python/pack.toml",
            include_str!("../../../../../packs/python/pack.toml"),
        );
        let outside = fixture.root().join("outside");
        if root.join(path).exists() {
            std::fs::rename(root.join(path), &outside).unwrap();
        } else {
            std::fs::create_dir(&outside).unwrap();
        }
        std::os::unix::fs::symlink(&outside, root.join(path)).unwrap();
        let packs: Vec<String> = packs.into_iter().map(str::to_owned).collect();
        let before = fixture.files();
        for mode in [Mode::Check, Mode::Apply] {
            match run_with(&root, &source, mode, &packs) {
                Err(error) => assert!(error.to_string().contains(path), "{path}: {error}"),
                Ok(report) => panic!("{path}, {mode:?}: {:?}", report.lines()),
            }
            assert_eq!(fixture.files(), before, "{path}, {mode:?}");
        }
    }
}
