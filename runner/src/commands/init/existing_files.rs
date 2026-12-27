//! A project's existing files survive `init` and a later `sync`, and the project can reach a
//! green gate.

use super::*;
use crate::checks::{CheckOutput, test_support};
use crate::commands::sync::{Mode, run_in as sync_in};
use crate::fixture::Fixture;

/// A project file from before `init`.
const PROJECT: &str = "version = 1\n[project]\nname = \"demo\"\ndescription = \"d\"\n\
                   [workspace]\nvcs = \"none\"\ndefault_branch = \"main\"\n";

fn options(owner: Option<&str>) -> Options {
    Options {
        from: Some(source::built_in()),
        yes: true,
        owner: owner.map(str::to_owned),
        ..Options::default()
    }
}

fn read(fixture: &Fixture, path: &str) -> String {
    std::fs::read_to_string(fixture.root().join(path)).unwrap()
}

/// Runs `init` and returns its lines as one text.
fn init(fixture: &Fixture) -> String {
    let report = run_in(fixture.root(), &options(Some("me"))).unwrap();
    assert_eq!(report.code, ExitCode::Success, "{:?}", report.lines);
    report.lines.join("\n")
}

/// A second sync writes nothing, and `--check` is clean.
fn assert_settled(fixture: &Fixture) {
    let again = sync_in(fixture.root(), Mode::Write).unwrap().lines;
    assert!(
        again.iter().any(|line| line.starts_with("sync: 0 of")),
        "{again:?}"
    );
    let check = sync_in(fixture.root(), Mode::Check).unwrap();
    assert_eq!(check.code, ExitCode::Success, "{:?}", check.lines);
}

fn messages(output: &CheckOutput) -> Vec<&str> {
    let found = output.findings.iter();
    found.map(|finding| finding.message.as_str()).collect()
}

/// The findings of `agents-md` on the fixture with its own project file.
fn agents_md(fixture: &Fixture) -> CheckOutput {
    test_support::run_project(crate::checks::agents_md::run, fixture)
}

#[test]
fn a_claude_file_keeps_every_line() {
    let fixture = Fixture::new("existing_claude_keeps_every_line");
    let ours = "Never commit to prod.\n\nUse tabs.\n";
    fixture.write("CLAUDE.md", ours);
    init(&fixture);
    assert_eq!(read(&fixture, "CLAUDE.md"), format!("@AGENTS.md\n\n{ours}"));
    assert_settled(&fixture);
}

/// A file that is not UTF-8 is the project's, not a missing one.
#[test]
fn a_claude_file_that_is_not_utf8_is_kept() {
    let fixture = Fixture::new("existing_claude_not_utf8");
    let ours: &[u8] = b"Regeln f\xfcr alle\n";
    std::fs::write(fixture.root().join("CLAUDE.md"), ours).unwrap();
    let text = init(&fixture);
    let now = std::fs::read(fixture.root().join("CLAUDE.md")).unwrap();
    assert_eq!(now, ours);
    assert!(text.contains("CLAUDE.md.harness-new"), "{text}");
}

#[test]
fn an_owner_with_an_at_sign_owns_without_a_comment_job() {
    let fixture = Fixture::new("existing_owner_at_sign");
    fixture.git_init();
    let assert_owned = || {
        let owners = read(&fixture, ".github/CODEOWNERS");
        assert!(owners.contains("/AGENTS.md @me\n"), "{owners}");
        assert!(
            !fixture
                .root()
                .join(".github/workflows/owner-approval.yml")
                .exists()
        );
    };
    let report = run_in(fixture.root(), &options(Some("@me"))).unwrap();
    assert!(!report.lines.join("\n").contains("--owner"));
    assert!(read(&fixture, "harness/project.toml").contains("login = \"me\""));
    assert_owned();
    // The project file of an older init holds the at sign.
    let file = read(&fixture, "harness/project.toml");
    let old = file.replace("login = \"me\"", "login = \" @me\"");
    fixture.write("harness/project.toml", &old);
    sync_in(fixture.root(), Mode::Write).unwrap();
    assert_owned();
    let empty = Fixture::new("existing_owner_empty");
    run_in(empty.root(), &options(Some("@"))).unwrap_err();
}

#[test]
fn init_without_an_owner_warns() {
    let fixture = Fixture::new("existing_no_owner");
    fixture.git_init();
    let report = run_in(fixture.root(), &options(None)).unwrap();
    let text = report.lines.join("\n");
    assert!(text.contains("init: warning: no owner is set"), "{text}");
    assert!(text.contains("[owner] login"), "{text}");
    let sync = sync_in(fixture.root(), Mode::Write).unwrap().lines;
    assert!(sync.join("\n").contains("sync: warning: no owner is set"));
    // The template's placeholder owner counts as unset, however it is spelled.
    for login in ["owner-login", "@Owner-Login", ""] {
        let file = read(&fixture, "harness/project.toml");
        let line = file.lines().find(|line| line.starts_with("login = "));
        let line = line.unwrap();
        fixture.write(
            "harness/project.toml",
            &file.replace(line, &format!("login = \"{login}\"")),
        );
        sync_in(fixture.root(), Mode::Write).unwrap();
        let owners = read(&fixture, ".github/CODEOWNERS");
        assert!(owners.contains("\n/AGENTS.md\n"), "{owners}");
        assert!(!owners.contains('@'), "{owners}");
        assert!(
            !fixture
                .root()
                .join(".github/workflows/owner-approval.yml")
                .exists()
        );
    }
}

#[test]
fn sync_reports_a_legacy_workflow_without_overwriting_it() {
    let fixture = Fixture::new("legacy_workflow");
    fixture.git_init();
    init(&fixture);
    let path = ".github/workflows/owner-approval.yml";
    fixture.write(path, "# project workflow\n");
    let report = sync_in(fixture.root(), Mode::Write).unwrap();
    assert!(
        report
            .lines
            .join("\n")
            .contains("review and remove the retired")
    );
    assert_eq!(read(&fixture, path), "# project workflow\n");
}

#[test]
fn sync_warns_when_the_owner_cannot_review() {
    let fixture = Fixture::new("invalid_owner_for_reviews");
    fixture.git_init();
    init(&fixture);
    let path = "harness/project.toml";
    let project = read(&fixture, path);
    let login = project
        .lines()
        .find(|line| line.starts_with("login = "))
        .unwrap();
    fixture.write(path, &project.replace(login, "login = \"bad login\""));
    let report = sync_in(fixture.root(), Mode::Write).unwrap();
    assert!(report.lines.join("\n").contains("invalid owner login"));
}

/// A project's own map passes `agents-md` after `init`, with all of its text.
#[test]
fn an_agents_file_passes_agents_md() {
    let fixture = Fixture::new("existing_agents_passes");
    fixture.write(
        "AGENTS.md",
        "Read this first.\n\n```sh\n# not a title\n## nor a section\n```\n\n## Commands\n\n\
         make test\n\n## Testing \"x\"\n\nTest it.\n\n## Testing \"x\"\n\nTwice.\n\n\
         ## Done means\n\nMerged.\n",
    );
    let text = init(&fixture);
    let map = read(&fixture, "AGENTS.md");
    for kept in [
        "\n\nRead this first.\n\n```sh\n# not a title\n## nor a section\n```\n",
        "\n## Commands (project)\n\nmake test\n",
        "\n## Testing \"x\"\n\nTest it.\n",
        "\n## Testing \"x\" (2)\n\nTwice.\n",
        "\n## Done means\n\nMerged.\n",
        "\n## Where things live\n",
    ] {
        assert!(map.contains(kept), "{kept:?} in {map}");
    }
    let output = agents_md(&fixture);
    assert_eq!(messages(&output), Vec::<&str>::new(), "{map}");
    assert!(text.contains("Commands (project)"), "{text}");
    assert!(text.contains("[agents] sections"), "{text}");
    assert_settled(&fixture);
    // The sections stay required: a map that loses one fails.
    fixture.write("AGENTS.md", &map.replace("## How to work", "## Testing"));
    assert!(messages(&agents_md(&fixture)).contains(&"no `## How to work` section"));
}

/// A new project's map is the measured short core (R-339) and passes `agents-md`: the
/// required sections the core lacks are kept as small as the check allows.
#[test]
fn a_new_map_is_the_short_core_and_passes_agents_md() {
    let fixture = Fixture::new("existing_agents_short_core");
    fixture.write("harness/project.toml", PROJECT);
    init(&fixture);
    let map = read(&fixture, "AGENTS.md");
    let tail = map.split_once(crate::sync::agents_md::END).unwrap().1;
    let how = tail.split_once("## How to work\n\n").unwrap().1;
    assert!(
        how.starts_with("Work here. Read the task and local rules.\n"),
        "{tail}"
    );
    assert!(
        how.contains(
            "\nSend independent reads, searches and checks in one step, and run slow \
             independent commands at the same time.\n"
        ),
        "{tail}"
    );
    assert!(
        how.contains(
            "\nBefore handover, check other callers and copies of the faulty code with a \
             nearby valid input. Search the project for documents and messages that state \
             the changed behavior, and run the local, harmless examples they show. If the \
             project keeps a changelog, add an entry.\n"
        ),
        "{tail}"
    );
    // A project without a remote can still meet "Done means": commit first (R-361). The
    // review skill is named, because clients seldom start a skill that no text names.
    let done = tail.split_once("\n## Done means\n\n").unwrap().1;
    assert!(
        done.starts_with("`harness verify` must end with `verify passed`. Commit your work"),
        "{done}"
    );
    let place = |words: &str| done.find(words).unwrap_or(usize::MAX);
    assert!(
        place("Commit your work") < place("`review-change`")
            && place("`review-change`") < place("If the project has a remote")
            && place("If the project has a remote") < place("**Not checked**")
            && place("**Not checked**") < usize::MAX,
        "{done}"
    );
    assert!(!tail.contains("## Rules easy to get wrong here"), "{tail}");
    assert!(!tail.contains("1. "), "{tail}");
    assert_eq!(messages(&agents_md(&fixture)), Vec::<&str>::new(), "{map}");
}

/// What an agent loads stays short. One skill once grew from 247 to 2,116 words, and agents
/// read it for each change. To add a rule, cut one that changes no behavior.
#[test]
fn installed_agent_text_stays_within_its_word_budget() {
    let template = Path::new(env!("CARGO_MANIFEST_DIR")).join("../template");
    let words = |path: &Path| {
        std::fs::read_to_string(path)
            .unwrap()
            .split_whitespace()
            .count()
    };
    assert!(words(&template.join("AGENTS.md")) <= 550);
    assert!(words(&template.join("docs/standards/agent-conduct.md")) <= 650);
    let mut total = 0;
    for skill in std::fs::read_dir(template.join(".agents/skills")).unwrap() {
        let path = skill.unwrap().path().join("SKILL.md");
        let count = words(&path);
        assert!(count <= 450, "{}: {count} words, over 450", path.display());
        total += count;
    }
    assert!(
        (1..=2800).contains(&total),
        "all skills: {total} words, over 2800"
    );
}

/// The texts name one local check, `harness verify`, and no command that is gone
/// (ruling `one-local-check`). CI, a Git hook and a run without CI still name a tier.
#[test]
fn installed_text_names_only_the_commands_that_stay() {
    fn read_all(path: &Path, found: &mut Vec<(String, String)>) {
        if path.is_dir() {
            for entry in std::fs::read_dir(path).unwrap() {
                read_all(&entry.unwrap().path(), found);
            }
        } else if let Ok(text) = std::fs::read_to_string(path) {
            found.push((path.display().to_string(), text));
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    for part in [
        "template",
        "packs",
        "docs/guide",
        "docs/packs.md",
        "README.md",
        "AGENTS.md",
        "harness/templates",
    ] {
        read_all(&root.join(part), &mut found);
    }
    assert!(found.len() > 50, "{}", found.len());
    let gone = [
        "verify fast",
        "verify full",
        "verify scheduled",
        "verify <tier>",
        "debug-a-failure",
        "harness ledger",
        "harness owner-queue",
    ];
    let allowed = ["--ci", "--staged", "HARNESS_CI_UNAVAILABLE=1"];
    let old: Vec<String> = found
        .iter()
        .flat_map(|(path, text)| text.lines().map(move |line| format!("{path}: {line}")))
        .filter(|line| gone.iter().any(|words| line.contains(words)))
        .filter(|line| !allowed.iter().any(|words| line.contains(words)))
        .collect();
    assert_eq!(old, Vec::<String>::new());
}

/// An unknown step is a usage error, so each step that the installed text names is one that a
/// pack ships.
#[test]
fn installed_text_names_steps_that_exist() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let packs: String = std::fs::read_dir(root.join("packs"))
        .unwrap()
        .map(|pack| std::fs::read_to_string(pack.unwrap().path().join("pack.toml")).unwrap())
        .collect();
    let mut named = 0;
    for skill in std::fs::read_dir(root.join("template/.agents/skills")).unwrap() {
        let path = skill.unwrap().path().join("SKILL.md");
        let text = std::fs::read_to_string(&path).unwrap();
        for command in text.split("`harness verify ").skip(1) {
            let steps = command.split('`').next().unwrap();
            for step in steps.split_whitespace() {
                let id = format!("\nid = \"{step}\"\n");
                assert!(packs.contains(&id), "{}: {step}", path.display());
                named += 1;
            }
        }
    }
    assert!(named >= 4, "{named}");
}

/// The managed Safety section tells an agent to correct a test that contradicts the
/// specification when nothing newer in the project supports the test, and to stop
/// only when the specification looks wrong (R-340, R-341).
#[test]
fn the_managed_block_corrects_a_test_that_contradicts_the_spec() {
    let fixture = Fixture::new("existing_agents_wrong_test");
    fixture.write("harness/project.toml", PROJECT);
    init(&fixture);
    let map = read(&fixture, "AGENTS.md");
    let block = map
        .split_once(crate::sync::agents_md::START)
        .and_then(|(_, rest)| rest.split_once(crate::sync::agents_md::END))
        .unwrap()
        .0;
    assert!(
        block.contains(
            "\n- If a test contradicts the specification and nothing newer in the project \
             supports the test, correct the test and say so in your report. If the \
             specification looks wrong, use `harness blocked \"<reason>\"`. Stop.\n"
        ),
        "{block}"
    );
    assert!(
        !block.contains("If a test or specification looks wrong"),
        "{block}"
    );
    assert_eq!(messages(&agents_md(&fixture)), Vec::<&str>::new(), "{map}");
}

/// A project file that was there first is not edited; the report names the sections to list.
#[test]
fn an_agents_file_with_a_kept_project_file_names_the_next_step() {
    let fixture = Fixture::new("existing_agents_kept_project");
    fixture.write("harness/project.toml", PROJECT);
    fixture.write("AGENTS.md", "# Demo\n\n## Testing\n\nTest it.\n");
    let text = init(&fixture);
    assert_eq!(read(&fixture, "harness/project.toml"), PROJECT);
    assert!(
        text.contains("{ name = \"Testing\", required = false }"),
        "{text}"
    );
}

/// One text under both names stays whole, and each agent still reads it.
#[cfg(unix)]
#[test]
fn a_map_and_a_claude_file_that_are_one_file_are_parted() {
    for (real, link) in [("AGENTS.md", "CLAUDE.md"), ("CLAUDE.md", "AGENTS.md")] {
        let fixture = Fixture::new(&format!("existing_one_file_{real}"));
        fixture.write(real, "# Demo\n\nOurs.\n");
        std::os::unix::fs::symlink(real, fixture.root().join(link)).unwrap();
        let text = init(&fixture);
        assert!(text.contains("were one file"), "{text}");
        assert!(read(&fixture, "AGENTS.md").contains("\nOurs.\n"));
        assert_eq!(read(&fixture, "CLAUDE.md"), "@AGENTS.md\n");
        assert_eq!(messages(&agents_md(&fixture)), Vec::<&str>::new());
        assert_settled(&fixture);
    }
}

/// A project without Claude Code keeps a Claude file that imports the map.
#[cfg(unix)]
#[test]
fn a_linked_claude_file_imports_the_map_for_codex_only() {
    let fixture = Fixture::new("existing_one_file_codex_only");
    let project = format!("{PROJECT}[agents]\ntools = [\"codex\"]\n");
    fixture.write("harness/project.toml", &project);
    fixture.write("AGENTS.md", "# Demo\n\nOurs.\n");
    std::os::unix::fs::symlink("AGENTS.md", fixture.root().join("CLAUDE.md")).unwrap();
    init(&fixture);
    assert_eq!(read(&fixture, "CLAUDE.md"), "@AGENTS.md\n");
    assert_eq!(messages(&agents_md(&fixture)), Vec::<&str>::new());
}

/// A Codex table of the project's that holds the policy's value needs no note.
#[test]
fn a_codex_table_with_the_policys_value_needs_no_note() {
    let fixture = Fixture::new("existing_codex_table_agrees");
    let ours = "[sandbox_workspace_write]\nnetwork_access = true\nwritable_roots = [\"/x\"]\n";
    fixture.write(".codex/config.toml", ours);
    let text = init(&fixture);
    assert!(!text.contains("config.toml: kept"), "{text}");
    assert!(read(&fixture, ".codex/config.toml").ends_with(ours));
}

/// The gate names a step that works for a file sync keeps, never `harness sync` alone.
#[test]
fn a_kept_workflow_says_how_to_settle() {
    let fixture = Fixture::new("existing_workflow");
    fixture.git_init();
    fixture.write(".github/workflows/ci.yml", "name: ours\n");
    let text = init(&fixture);
    let drift = test_support::run_project(crate::checks::generated_drift::run, &fixture);
    let fixes: Vec<&str> = drift.findings.iter().map(|one| one.fix.as_str()).collect();
    let wanted = "move .github/workflows/ci.yml to another name";
    assert!(text.contains(wanted), "{text}");
    assert!(fixes.iter().any(|fix| fix.contains(wanted)), "{fixes:?}");
    // The step, as a person would take it.
    let at = |path: &str| fixture.root().join(path);
    std::fs::rename(
        at(".github/workflows/ci.yml"),
        at(".github/workflows/ci-project.yml"),
    )
    .unwrap();
    sync_in(fixture.root(), Mode::Write).unwrap();
    assert!(read(&fixture, ".github/workflows/ci.yml").contains("verify fast --ci"));
    assert_eq!(
        read(&fixture, ".github/workflows/ci-project.yml"),
        "name: ours\n"
    );
    assert_settled(&fixture);
}

/// The managed block never repeats a key the project set, however it is spelled.
#[test]
fn a_codex_config_stays_valid_toml() {
    for (name, ours, omitted) in [
        (
            "plain",
            "model = \"m\"\nsandbox_mode = \"read-only\"\n[mcp_servers.x]\nsandbox_mode = \"y\"\n",
            "sandbox_mode = \"workspace-write\"",
        ),
        (
            "table",
            "[sandbox_workspace_write]\nwritable_roots = [\"/x\"]\n",
            "sandbox_workspace_write = {",
        ),
        (
            "dotted",
            "sandbox_workspace_write.writable_roots = [\"/x\"]\n",
            "sandbox_workspace_write = {",
        ),
        (
            "quoted",
            "\"approval_policy\" = \"never\"\n",
            "approval_policy = \"on-request\"",
        ),
    ] {
        let fixture = Fixture::new(&format!("existing_codex_config_{name}"));
        fixture.write(".codex/config.toml", ours);
        let text = init(&fixture);
        let now = read(&fixture, ".codex/config.toml");
        toml::from_str::<toml::Table>(&now).unwrap();
        assert!(now.ends_with(ours), "{now}");
        assert!(!now.contains(omitted), "{now}");
        assert!(
            text.contains("init: .codex/config.toml: kept the project's"),
            "{text}"
        );
        assert_settled(&fixture);
        let check = sync_in(fixture.root(), Mode::Check).unwrap().lines;
        assert!(check.join("\n").contains("note: .codex/config.toml: kept"));
    }
}

#[test]
fn init_says_what_it_changed_in_the_claude_settings() {
    let fixture = Fixture::new("existing_claude_settings");
    fixture.write(
        ".claude/settings.json",
        "{\"permissions\":{\"allow\":[\"Bash(make:*)\",\"Edit\"],\"ask\":[\"WebFetch\"],\
         \"deny\":[\"Read(./prod/**)\"]},\"env\":{\"A\":\"1\"}}",
    );
    let text = init(&fixture);
    for wanted in [
        // The project asks before WebFetch, and an ask rule wins over an allow rule.
        "init: .claude/settings.json: agents may now use WebSearch, Write, Bash without",
        "added rules: 4 allow, ",
        "allow Bash(make:*). ",
        "kept the project's ask rules, now in [agents] own_ask of harness/project.toml: WebFetch",
        ".claude/settings.local.json",
    ] {
        assert!(text.contains(wanted), "{wanted} in {text}");
    }
    assert!(!text.contains("deny Read("), "{text}");
    assert!(read(&fixture, ".claude/settings.json").contains("\"A\": \"1\""));
}

/// Without its own ask rule, a project's agent pushes without the question the owner wants.
#[test]
fn the_projects_ask_rules_stay() {
    let own = ["Bash(git push *)", "WebFetch"];
    let fixture = Fixture::new("existing_ask");
    let settings = serde_json::json!({"permissions": {"ask": own}});
    fixture.write(".claude/settings.json", &settings.to_string());
    let assert_kept = || {
        let text = read(&fixture, ".claude/settings.json");
        assert_eq!(crate::sync::settings::rules(&text, "ask"), own);
    };
    let text = init(&fixture);
    assert!(!text.contains("removed rules"), "{text}");
    assert_kept();
    assert_settled(&fixture);
    let source = source::resolve(Some(&source::built_in())).unwrap();
    let mode = crate::commands::upgrade::Mode::Apply;
    crate::commands::upgrade::run_in(fixture.root(), &source, mode).unwrap();
    assert_kept();
    assert_settled(&fixture);
}

/// The deny rules of the Claude settings.
fn denied(fixture: &Fixture) -> Vec<String> {
    let text = read(fixture, ".claude/settings.json");
    let settings: serde_json::Value = serde_json::from_str(&text).unwrap();
    let rules = settings["permissions"]["deny"].as_array().unwrap().iter();
    rules
        .map(|rule| rule.as_str().unwrap().to_owned())
        .collect()
}

/// The project's own deny rules outlive init, sync and upgrade, once each; a deny rule that
/// only the policy gave goes with the policy's rule.
#[test]
fn the_projects_deny_rules_stay() {
    let own = [
        "Read(./prod/**)",
        "Bash(say \"a\\b\")",
        "Bash(git push --force)",
    ];
    for project_file in [None, Some(PROJECT)] {
        let fixture = Fixture::new(&format!("existing_deny_{}", project_file.is_some()));
        let settings = serde_json::json!({"permissions": {"deny": own}});
        fixture.write(".claude/settings.json", &settings.to_string());
        if let Some(text) = project_file {
            fixture.write("harness/project.toml", text);
        }
        let assert_kept = || {
            let rules = denied(&fixture);
            for rule in own {
                let count = rules.iter().filter(|one| *one == rule).count();
                assert_eq!(count, 1, "{rule} in {rules:?}");
            }
        };
        let text = init(&fixture);
        assert!(text.contains("[agents] own_deny"), "{text}");
        assert!(!text.contains("removed rules"), "{text}");
        assert_kept();
        assert_settled(&fixture);
        let source = source::resolve(Some(&source::built_in())).unwrap();
        let mode = crate::commands::upgrade::Mode::Apply;
        crate::commands::upgrade::run_in(fixture.root(), &source, mode).unwrap();
        assert_kept();
        assert_settled(&fixture);
        // The policy loses a rule; the generated copy of it goes, the project's stay.
        assert!(denied(&fixture).contains(&"Bash(twine upload)".to_owned()));
        let policy = read(&fixture, "harness/policy.toml");
        let policy = policy.replace("twine upload", "twine unload");
        fixture.write("harness/policy.toml", &policy);
        sync_in(fixture.root(), Mode::Write).unwrap();
        assert!(!denied(&fixture).contains(&"Bash(twine upload)".to_owned()));
        assert_kept();
    }
}

/// A project file with no `own_deny` still loads, and a second init takes no generated rule
/// for the project's own.
#[test]
fn a_second_init_takes_no_generated_deny_rule() {
    let fixture = Fixture::new("existing_deny_second_init");
    init(&fixture);
    let file = read(&fixture, "harness/project.toml").replace("own_deny = []\n", "");
    assert!(!file.contains("own_deny ="), "{file}");
    fixture.write("harness/project.toml", &file);
    sync_in(fixture.root(), Mode::Write).unwrap();
    std::fs::remove_file(fixture.root().join(crate::scaffold::lock::FILE)).unwrap();
    init(&fixture);
    assert_eq!(read(&fixture, "harness/project.toml"), file);
}

/// Git takes the last rule that matches, so the rules of the project must stay last.
#[test]
fn the_projects_git_rules_still_win() {
    let fixture = Fixture::new("init_the_projects_git_rules_still_win");
    fixture.git(&["init", "--quiet", "--template="]);
    fixture.write(".gitattributes", "*.bat text eol=crlf\n*.dat -text\n");
    fixture.write(".gitignore", ".env*\n!.env.public\n");
    init(&fixture);
    for (file, wanted) in [("a.bat", "eol: crlf"), ("a.dat", "text: unset")] {
        let got = fixture.git(&["check-attr", "text", "eol", "--", file]);
        assert!(got.contains(wanted), "{file}: {got}");
    }
    fixture.write(".env.public", "A=1\n");
    let seen = fixture.git(&["status", "--porcelain", "--untracked-files=all"]);
    assert!(seen.contains(".env.public"), "{seen}");
}

/// GitHub reads only the first file that it finds, `.github/` before the root.
#[test]
fn owners_go_into_the_file_that_the_project_has() {
    let fixture = Fixture::new("init_owners_go_into_the_file_that_the_project_has");
    fixture.git(&["init", "--quiet", "--template="]);
    fixture.write("CODEOWNERS", "* @team\n");
    let said = init(&fixture);
    assert!(said.contains("the last line that matches"), "{said}");
    let text = read(&fixture, "CODEOWNERS");
    assert!(text.starts_with("* @team\n\n"), "{text}");
    assert!(text.contains("\n/harness/"), "{text}");
    assert!(!fixture.root().join(".github/CODEOWNERS").exists());
    assert_settled(&fixture);
}

/// A map can explain the markers in a code block.
#[test]
fn a_marker_in_an_example_is_no_marker() {
    let fixture = Fixture::new("init_a_marker_in_an_example_is_no_marker");
    let example =
        "```md\n<!-- harness:managed:start -->\nmine\n<!-- harness:managed:end -->\n```\n";
    fixture.write("AGENTS.md", &format!("# T\n\n{example}"));
    init(&fixture);
    let text = read(&fixture, "AGENTS.md");
    assert!(text.contains(example), "{text}");
    assert_eq!(text.matches("harness:managed:start").count(), 2, "{text}");
    assert_settled(&fixture);
}
