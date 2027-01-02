//! The light default (ruling `light-by-default`): an upgrade takes out the long text that nobody
//! edited, and keeps each file that the project changed.

use super::*;

const BLOCK_OLD: &str = "# {{project.name}}\n\n<!-- harness:managed:start -->\n\
    See [tiers](docs/standards/conduct.md).\n<!-- harness:managed:end -->\n";
const QUEUE: &str = "# Queue\n\nSee the [tiers](standards/conduct.md).\n";
const LOCAL: &str = "version = 1\nlocal = [\"harness/project.toml\", \"harness/policy.toml\", \
    \"docs/queue.md\"]\n";

/// A project of an old template, whose map and queue page link to a rule file, and the new source
/// that ships none of the three texts.
fn old_project(name: &str) -> (Fixture, PathBuf, Source) {
    let fixture = Fixture::new(name);
    let docs = [
        ("docs/standards/conduct.md", "tiers\n"),
        ("docs/queue.md", QUEUE),
        (".claude/rules/tests.md", "rules\n"),
        (".agents/skills/old/SKILL.md", "old\n"),
    ];
    let v1 = source_at(&fixture, "v1", "0.1.0", &docs);
    fixture.write("v1/template/AGENTS.md", BLOCK_OLD);
    fixture.write("v1/harness-template.toml", LOCAL);
    let root = fixture.root().join("app");
    std::fs::create_dir_all(&root).unwrap();
    let options = Options {
        from: Some(v1.dir),
        packs: Some(Vec::new()),
        yes: true,
        ..Options::default()
    };
    init::run_in(&root, &options).unwrap();
    let v2 = source_at(&fixture, "v2", "0.1.0", &[]);
    fixture.write("v2/harness-template.toml", LOCAL);
    let shipped = digest(QUEUE.as_bytes());
    let row = format!("{} docs/queue.md\n", &shipped[..16]);
    fixture.write("v2/migrations/local-files.txt", &row);
    (fixture, root, v2)
}

const GONE: [&str; 4] = [
    "docs/standards/conduct.md",
    "docs/queue.md",
    ".claude/rules/tests.md",
    ".agents/skills/old/SKILL.md",
];

#[test]
fn an_upgrade_removes_the_old_text_that_nobody_edited() {
    let (fixture, root, v2) = old_project("upgrade_light_unedited");
    let check = run_in(&root, &v2, Mode::Check).unwrap().lines().join("\n");
    for path in GONE {
        assert!(check.contains(&format!("remove       {path}")), "{check}");
        assert!(root.join(path).is_file(), "a check changes nothing");
    }
    let told = run_in(&root, &v2, Mode::Apply).unwrap().lines().join("\n");
    for path in GONE {
        assert!(!root.join(path).exists(), "{path}: {told}");
    }
    assert!(!read(&fixture, "AGENTS.md").contains("conduct.md"));
    let again = run_in(&root, &v2, Mode::Check).unwrap();
    assert_eq!(again.code, ExitCode::Success, "{:?}", again.lines());
}

/// A page with rows is the project's, and the file that it links to stays with it.
#[test]
fn an_upgrade_keeps_each_old_text_that_the_project_edited() {
    let (fixture, root, v2) = old_project("upgrade_light_edited");
    let page = format!("{QUEUE}\n| OQ-1 | ours |\n");
    fixture.write("app/docs/queue.md", &page);
    fixture.write("app/.claude/rules/tests.md", "ours\n");
    run_in(&root, &v2, Mode::Apply).unwrap();
    assert_eq!(read(&fixture, "docs/queue.md"), page);
    assert_eq!(read(&fixture, ".claude/rules/tests.md"), "ours\n");
    assert_eq!(read(&fixture, "docs/standards/conduct.md"), "tiers\n");
    assert!(!root.join(".agents/skills/old/SKILL.md").exists());
}

/// A link that the project wrote below the managed block keeps its file.
#[test]
fn a_link_of_the_project_in_its_map_keeps_the_file() {
    let (fixture, root, v2) = old_project("upgrade_light_linked");
    let map = read(&fixture, "AGENTS.md");
    let map = format!("{map}\n## Ours\n\n[Rules](docs/standards/conduct.md)\n");
    fixture.write("app/AGENTS.md", &map);
    run_in(&root, &v2, Mode::Apply).unwrap();
    assert!(root.join("docs/standards/conduct.md").is_file());
}

/// The template of 0.5.0 had these two files. A project with them is no user of the pack.
#[test]
fn the_moved_conduct_page_does_not_bring_the_standards_pack() {
    let fixture = Fixture::new("upgrade_light_no_pack");
    let docs = [("docs/standards/agent-conduct.md", "tiers\n")];
    let v1 = source_at(&fixture, "v1", "0.1.0", &docs);
    let root = fixture.root().join("app");
    std::fs::create_dir_all(&root).unwrap();
    let options = Options {
        from: Some(v1.dir),
        packs: Some(vec!["python".to_owned()]),
        yes: true,
        ..Options::default()
    };
    // The small source has the core pack only, so the shipped packs go beside it.
    let packs = source::built_in().join("packs/python");
    adopt::copy_tree(&packs, &fixture.root().join("v1/packs/python"));
    init::run_in(&root, &options).unwrap();
    let new = source::open(&source::built_in()).unwrap();
    let told = run_in(&root, &new, Mode::Apply).unwrap().lines().join("\n");
    assert!(!told.contains("adopt pack"), "{told}");
    assert!(
        !root
            .join("docs/standards")
            .join("agent-conduct.md")
            .exists()
    );
    let lock = Lock::load(&root).unwrap().unwrap();
    assert_eq!(lock.packs, ["python", "core"]);
}

/// What a project gets by default: one page, three skills, one reviewer, no other text.
#[test]
fn a_new_project_gets_one_page_and_three_skills() {
    let fixture = Fixture::new("init_light");
    let options = |packs: &[&str]| Options {
        packs: Some(packs.iter().map(|pack| (*pack).to_owned()).collect()),
        yes: true,
        ..Options::default()
    };
    let texts = |root: &Path| -> Vec<String> {
        let found = crate::walk::files(root, &["**/*.md"]).unwrap();
        let found = found.into_iter().map(|path| path.display().to_string());
        found.collect()
    };
    let plain = fixture.root().join("plain");
    std::fs::create_dir_all(plain.join("crates")).unwrap();
    init::run_in(&plain, &options(&["rust", "python", "typescript", "go"])).unwrap();
    assert_eq!(
        texts(&plain),
        [
            ".agents/agents/reviewer.md",
            ".agents/skills/review-change/SKILL.md",
            ".agents/skills/ship-a-change/SKILL.md",
            ".agents/skills/verify/SKILL.md",
            "AGENTS.md",
            "CLAUDE.md",
            "README.md",
        ]
    );
    let full = fixture.root().join("full");
    std::fs::create_dir_all(&full).unwrap();
    init::run_in(&full, &options(&["python", "standards"])).unwrap();
    for path in [
        "docs/standards/agent-conduct.md",
        "docs/standards/python/python.md",
        "docs/owner-queue.md",
    ] {
        assert!(full.join(path).is_file(), "{path}");
    }
}
