//! Exercise the upgrade preview and the apply step with dropped documents.

use super::*;
use crate::fixture::Fixture;

fn doc(path: &str, body: &str) -> Item {
    Item {
        path: path.to_owned(),
        body: Body::Bytes(body.as_bytes().to_vec()),
        class: Class::Template,
        source: format!("template/{path}"),
    }
}

fn install(root: &Path, items: &[Item]) -> Lock {
    let mut lock = Lock {
        version: 1,
        template_version: "0.1.0".to_owned(),
        packs: Vec::new(),
        files: Vec::new(),
    };
    let initial = plan(root, items, &lock, &Coming::default()).unwrap();
    apply(root, &initial, &mut lock).unwrap();
    lock
}

fn action(steps: &[Planned], path: &str) -> &'static str {
    steps
        .iter()
        .find(|step| step.path == path)
        .unwrap()
        .action
        .as_str()
}

#[test]
fn an_edited_document_keeps_its_dropped_markdown_targets_only() {
    let fixture = Fixture::new("upgrade_edited_document");
    let root = fixture.root();
    let mut lock = install(
        root,
        &[
            doc("docs/old.md", "old\n"),
            doc("docs/notes.md", "# Notes\n"),
            doc("docs/unrelated.md", "unused\n"),
        ],
    );
    let edit = "Local edit with a [link](notes.md#notes).\n";
    fixture.write("docs/old.md", edit);
    let steps = plan(root, &[], &lock, &Coming::default()).unwrap();
    assert_eq!(action(&steps, "docs/old.md"), "leave-edited");
    assert_eq!(action(&steps, "docs/notes.md"), "leave-linked");
    assert_eq!(action(&steps, "docs/unrelated.md"), "remove");
    assert!(root.join("docs/unrelated.md").is_file());

    apply(root, &steps, &mut lock).unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join("docs/old.md")).unwrap(),
        edit
    );
    assert_eq!(
        std::fs::read_to_string(root.join("docs/notes.md")).unwrap(),
        "# Notes\n"
    );
    assert!(!root.join("docs/unrelated.md").exists());
    assert_eq!(lock.files, Vec::<Entry>::new());
    assert_eq!(
        plan(root, &[], &lock, &Coming::default()).unwrap(),
        Vec::<Planned>::new()
    );
}

#[test]
fn retained_edits_keep_only_reachable_documents_even_in_cycles() {
    let fixture = Fixture::new("upgrade_edited_link_chain");
    let root = fixture.root();
    let mut lock = install(
        root,
        &[
            doc("docs/same.md", "old\n"),
            doc("docs/changed.md", "old\n"),
            doc(
                "docs/first link.md",
                "See [second](../steps/second.md?raw#two).\n",
            ),
            doc("steps/second.md", "[Back](/docs/first%20link.md).\n"),
            doc("docs/other.md", "other\n"),
            doc("docs/drop.md", "[orphan](unused.md)\n"),
            doc("docs/unused.md", "[orphan](drop.md)\n"),
            doc("docs/drop.txt", "unused\n"),
        ],
    );
    fixture.write("docs/same.md", "[guide][a]\n\n[a]: <./first link.md>\n");
    fixture.write(
        "docs/changed.md",
        concat!(
            "[other](other.md)\n",
            "[external](https://host/docs/drop.md) [escape](../../docs/drop.md)\n",
            "`[span](unused.md)` [other file](drop.txt)\n",
            "```\n[fenced](drop.md)\n```\n",
        ),
    );
    let desired = [
        doc("docs/same.md", "old\n"),
        doc("docs/changed.md", "new\n"),
    ];
    let steps = plan(root, &desired, &lock, &Coming::default()).unwrap();
    assert_eq!(action(&steps, "docs/same.md"), "keep");
    assert_eq!(action(&steps, "docs/changed.md"), "skip-edited");
    for path in ["docs/first link.md", "steps/second.md", "docs/other.md"] {
        assert_eq!(action(&steps, path), "leave-linked", "{path}");
    }
    for path in ["docs/drop.md", "docs/unused.md", "docs/drop.txt"] {
        assert_eq!(action(&steps, path), "remove", "{path}");
    }
    apply(root, &steps, &mut lock).unwrap();
    assert!(root.join("steps/second.md").is_file());
    assert!(!root.join("docs/drop.md").exists());
    let again = plan(root, &desired, &lock, &Coming::default()).unwrap();
    assert!(again.iter().all(|step| !step.action.is_drift()));
}

/// An edited skill stays, so the script that it runs stays with it.
#[test]
fn an_edited_skill_keeps_the_files_of_its_folder() {
    let fixture = Fixture::new("upgrade_edited_skill");
    let root = fixture.root();
    let (edited, dropped) = (".agents/skills/dream", ".agents/skills/dream-old");
    let mut files = Vec::new();
    for folder in [edited, dropped] {
        files.push(doc(
            &format!("{folder}/SKILL.md"),
            "Run `scripts/review`.\n",
        ));
        files.push(doc(&format!("{folder}/scripts/review"), "print()\n"));
    }
    let lock = install(root, &files);
    fixture.write(&format!("{edited}/SKILL.md"), "Our own text.\n");
    let steps = plan(root, &[], &lock, &Coming::default()).unwrap();
    assert_eq!(
        action(&steps, &format!("{edited}/SKILL.md")),
        "leave-edited"
    );
    assert_eq!(
        action(&steps, &format!("{edited}/scripts/review")),
        "leave-linked"
    );
    for file in ["SKILL.md", "scripts/review"] {
        assert_eq!(
            action(&steps, &format!("{dropped}/{file}")),
            "remove",
            "{file}"
        );
    }
}

/// A skill that a document of the project links to stays, and its script stays with it.
#[test]
fn a_linked_skill_keeps_the_files_of_its_folder() {
    let fixture = Fixture::new("upgrade_linked_skill");
    let root = fixture.root();
    let folder = ".agents/skills/dream";
    let files = ["SKILL.md", "scripts/review"].map(|file| format!("{folder}/{file}"));
    let lock = install(root, &files.each_ref().map(|file| doc(file, "text\n")));
    fixture.write("notes.md", &format!("[skill]({folder}/SKILL.md)\n"));
    let steps = plan(root, &[], &lock, &Coming::default()).unwrap();
    for file in &files {
        assert_eq!(action(&steps, file), "leave-linked", "{file}");
    }
}

/// A document that stays only with its skill can link to a dropped document, which stays too.
#[test]
fn a_kept_skill_leaves_no_dead_link() {
    let fixture = Fixture::new("upgrade_linked_skill_chain");
    let root = fixture.root();
    let files = [
        doc("old/SKILL.md", "Read `references/a.md`.\n"),
        doc("old/references/a.md", "[more](../../docs/more.md)\n"),
        doc("docs/more.md", "more\n"),
        doc("docs/unused.md", "unused\n"),
    ];
    let lock = install(root, &files);
    fixture.write("notes.md", "[skill](old/SKILL.md)\n");
    let steps = plan(root, &[], &lock, &Coming::default()).unwrap();
    for file in &files[..3] {
        assert_eq!(action(&steps, &file.path), "leave-linked", "{}", file.path);
    }
    assert_eq!(action(&steps, "docs/unused.md"), "remove");
}

#[test]
fn a_guide_that_left_the_lock_protects_its_links_in_later_upgrades() {
    let fixture = Fixture::new("upgrade_guide_left_lock");
    let root = fixture.root();
    let first = [doc("guide.md", "old\n"), doc("details.md", "details\n")];
    let mut lock = install(root, &first);
    fixture.write("guide.md", "[Details](details.md)\n");
    let steps = plan(root, &first[1..], &lock, &Coming::default()).unwrap();
    assert_eq!(action(&steps, "guide.md"), "leave-edited");
    apply(root, &steps, &mut lock).unwrap();
    assert!(lock.entry("guide.md").is_none());

    let next = plan(root, &[], &lock, &Coming::default()).unwrap();
    assert_eq!(action(&next, "details.md"), "leave-linked");
    apply(root, &next, &mut lock).unwrap();
    assert!(root.join("details.md").is_file());
    assert_eq!(
        plan(root, &[], &lock, &Coming::default()).unwrap(),
        Vec::<Planned>::new()
    );
}

#[test]
fn preview_reports_the_transfer_of_edited_or_linked_files_to_the_project() {
    let fixture = Fixture::new("upgrade_transfer_drift");
    let root = fixture.root();
    let lock = install(root, &[doc("a.md", "a\n"), doc("b.md", "b\n")]);
    fixture.write("a.md", "[B](b.md)\n");
    let steps = plan(root, &[], &lock, &Coming::default()).unwrap();
    assert_eq!(action(&steps, "a.md"), "leave-edited");
    assert_eq!(action(&steps, "b.md"), "leave-linked");
    for step in steps {
        assert!(step.action.is_drift(), "{}", step.action.as_str());
    }
}

#[test]
fn only_links_in_the_project_after_the_upgrade_keep_dropped_documents() {
    let fixture = Fixture::new("upgrade_project_notes");
    let root = fixture.root();
    let lock = install(
        root,
        &[
            doc("agents-guide.md", "guide\n"),
            doc("notes.md", "notes\n"),
            doc("obsolete.md", "obsolete\n"),
            doc("replacement.md", "replacement\n"),
            doc("new.md", "new\n"),
            doc("unused.md", "unused\n"),
            doc("index.md", "[Old](obsolete.md)\n"),
        ],
    );
    fixture.write("AGENTS.md", "[Guide](agents-guide.md)\n");
    fixture.write("docs/project.MD", "[Notes](../notes.md)\n");
    fixture.write("nested/harness/project.toml", "");
    fixture.write("cache/CACHEDIR.TAG", "");
    for path in ["nested/guide.md", "cache/note.md", ".artifacts/draft.md"] {
        fixture.write(path, "[Unused](../unused.md)\n");
    }
    let desired = [
        doc("index.md", "[Replacement](replacement.md)\n"),
        doc("readme.md", "[New](new.md)\n"),
    ];
    let steps = plan(root, &desired, &lock, &Coming::default()).unwrap();
    for path in ["agents-guide.md", "notes.md", "replacement.md", "new.md"] {
        assert_eq!(action(&steps, path), "leave-linked", "{path}");
    }
    for path in ["obsolete.md", "unused.md"] {
        assert_eq!(action(&steps, path), "remove", "{path}");
    }
}

#[test]
fn a_target_can_start_on_the_next_line_of_prose() {
    let fixture = Fixture::new("upgrade_continued_links");
    let root = fixture.root();
    let lock = install(
        root,
        &[
            doc("details.md", "details\n"),
            doc("reference.md", "reference\n"),
            doc("unused.md", "unused\n"),
        ],
    );
    fixture.write(
        "guide.md",
        concat!(
            "See [details](\ndetails.md) and [item].\n\n",
            "[item]:\n  reference.md\n\n",
            "[blank](\n\nunused.md)\n\n",
            "[code]:\n```\nunused.md\n```\nunused.md\n",
            "`[span](\nunused.md)`\n",
        ),
    );
    let steps = plan(root, &[], &lock, &Coming::default()).unwrap();
    assert_eq!(action(&steps, "details.md"), "leave-linked");
    assert_eq!(action(&steps, "reference.md"), "leave-linked");
    assert_eq!(action(&steps, "unused.md"), "remove");
}

#[test]
fn an_encoding_error_does_not_hide_a_link() {
    let fixture = Fixture::new("upgrade_non_utf8");
    let root = fixture.root();
    let lock = install(
        root,
        &[doc("guide.md", "old\n"), doc("notes.md", "notes\n")],
    );
    std::fs::write(root.join("guide.md"), b"\xff\n[Notes](notes.md)\n").unwrap();
    let steps = plan(root, &[], &lock, &Coming::default()).unwrap();
    assert_eq!(action(&steps, "notes.md"), "leave-linked");
}

#[cfg(unix)]
#[test]
fn a_link_to_a_markdown_file_is_not_read_as_an_edited_document() {
    let fixture = Fixture::new("upgrade_edited_link_file");
    let outside = Fixture::new("upgrade_edited_link_file_elsewhere");
    let root = fixture.root();
    let mut lock = install(
        root,
        &[doc("old.md", "old\n"), doc("unused.md", "unused\n")],
    );
    std::fs::remove_file(root.join("old.md")).unwrap();
    outside.write("other.md", "[Link](unused.md)\n");
    std::os::unix::fs::symlink(outside.root().join("other.md"), root.join("old.md")).unwrap();
    let steps = plan(root, &[], &lock, &Coming::default()).unwrap();
    assert_eq!(action(&steps, "old.md"), "leave-edited");
    assert_eq!(action(&steps, "unused.md"), "remove");
    apply(root, &steps, &mut lock).unwrap();
    assert!(root.join("old.md").is_symlink());
    assert!(!root.join("unused.md").exists());
    assert!(outside.root().join("other.md").is_file());
}

#[cfg(unix)]
#[test]
fn a_dropped_markdown_file_cannot_use_a_redirected_folder() {
    let fixture = Fixture::new("upgrade_edited_link_folder");
    let root = fixture.root();
    let lock = install(
        root,
        &[doc("old/a.md", "text\n"), doc("notes.md", "notes\n")],
    );
    std::fs::rename(root.join("old"), root.join("new")).unwrap();
    std::os::unix::fs::symlink("new", root.join("old")).unwrap();
    fixture.write("new/a.md", "Local [notes](../notes.md)\n");
    let error = plan(root, &[], &lock, &Coming::default()).unwrap_err();
    assert!(error.to_string().contains("old/a.md"), "{error}");
    assert!(root.join("new/a.md").is_file());
    assert!(root.join("notes.md").is_file());
}
