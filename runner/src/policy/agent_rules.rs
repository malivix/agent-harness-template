//! What the files of `harness sync` let each agent do: the lists of `.claude/settings.json` and
//! the entries of `.codex/rules/project.rules`.

use std::path::Path;

use super::claude::{self, Permissions};
use super::codex::{self, PrefixRule};
use super::{Decision, FILE, Policy};
use crate::config::project::Project;
use crate::fixture::Fixture;
use crate::sync::{Inputs, settings};

const TEMPLATE: &str = include_str!("../../../template/harness/policy.toml");

// A project may keep its own Git rules. Exercise this repo's stricter local policy too.
const LOCAL: &str = include_str!("../../../harness/policy.toml");

/// The rules `harness sync` writes for a project with the Rust pack and the policy `text`.
fn written(name: &str, policy: &str) -> (Permissions, Vec<PrefixRule>) {
    let fixture = Fixture::new(name);
    let policy = Policy::parse(policy, Path::new(FILE)).unwrap();
    let mut project = Project::default();
    project.project.packs = vec!["rust".to_owned()];
    let inputs = Inputs {
        root: fixture.root(),
        project: &project,
        raw: &toml::Table::new(),
        policy: &policy,
        git: true,
    };
    let text = settings::render(&inputs).unwrap().text;
    let claude = Permissions {
        allow: settings::rules(&text, "allow"),
        ask: settings::rules(&text, "ask"),
        deny: settings::rules(&text, "deny"),
    };
    let codex = codex::prefix_rules(&policy, &project.all_packs(), "main");
    let files = crate::sync::codex::render(&inputs).unwrap();
    let rules = files
        .iter()
        .find(|file| file.path == crate::sync::codex::RULES)
        .unwrap();
    assert!(!codex.is_empty() && rules.text.contains(&codex::render(&codex)));
    (claude, codex)
}

/// Everyday commands, Git's included, need no question; the forge guards its branches.
#[test]
fn new_projects_leave_everyday_commands_alone() {
    let (claude, codex) = written("policy_allowed", TEMPLATE);
    assert_eq!(claude.ask, Vec::<String>::new());
    for command in [
        "ls -la docs",
        "rg QM-10 docs/standards",
        "jq . harness/report.json",
        "mkdir -p docs/plans/active",
        "sed -i s/a/b/ file",
        "python3 build.py",
        "make | tee log",
        "git status",
        "git commit -m 'fix: x'",
        "git push -u origin feat/x",
        "git push --force-with-lease origin feat/x",
        "git push --force origin feat/x",
        "git push origin +feat/x",
        "git push origin main",
        "git push --delete origin feat/x",
        "git branch -D feat/old",
        "git branch -u main",
        "git merge --ff-only origin/main",
        "git rebase origin/main",
        "git clean -fdx",
        "git reset --hard HEAD",
        "git restore .",
        "git checkout .",
        "git config --global user.name example",
        "git config core.hooksPath .githooks",
        "git -c core.pager=less log",
        "git config alias.x status",
        "git commit --no-verify",
        "git tag --list",
        "gh pr create --fill",
        "gh pr view 12",
        "gh pr merge 12 --squash --auto",
        "gh pr review --comment 12 -b ok",
        "gh run view 99",
        "gh repo view",
        "gh release view v1.0.0",
        "gh release list",
        "gh release -R o/r view v1",
        "gh api repos/o/r/pulls/12/comments",
        "gh api repos/o/r/pulls --paginate --jq .[].number",
        "gh api -X GET repos/o/r/issues",
        "gh api --method GET repos/o/r/rules/branches/main",
        "gh auth status",
        "gh auth setup-git",
        "gh secret list",
        "gh secret list -R o/r",
        "gh variable list",
        "rm -r target/tmp",
        "rm -rf target/tmp",
        "rm ~/notes.txt",
        "pgrep -f cat",
        "kill 12345",
        "cargo nextest run --locked -p core parses_header",
        "cargo build --locked",
        "cargo +stable build",
        "cargo package --list",
        "rustfmt --check src/lib.rs",
        "npm pack",
        "uv build",
        "poetry install",
    ] {
        assert_eq!(
            claude::decide(&claude, command, Decision::Ask),
            Decision::Allow,
            "{command}"
        );
        assert!(!codex::forbids(&codex, command), "{command}");
    }
}

/// The owner's acts, and what cannot be undone, are denied to both agents (R-92). A rule that
/// loses a pattern, or a compiler that loses a form, fails here.
#[test]
fn both_agents_refuse_what_the_policy_denies() {
    let template: &[&str] = &[
        "rm -r /",
        "rm --recursive $HOME/",
        "rm -R ~",
        "rm -rf ~",
        "rm -rf /",
        "rm -fr $HOME",
        "pkill -f cat",
        "pkill node",
        "git status; pkill -x node",
        "killall node",
        "killall -9 node",
        "gh api -X DELETE repos/o/r",
        "gh api --method DELETE repos/o/r",
        "gh api -X POST repos/o/r/issues",
        "gh api --method PUT repos/o/r/pulls/1/merge",
        "gh api -f query=x graphql",
        "gh api --input body.json repos/o/r/rulesets",
        "gh pr review --approve 12",
        "gh pr review -a",
        "gh ruleset check main",
        "gh auth login --with-token",
        "gh repo delete o/r",
        "gh release create v1.0.0",
        "gh release upload v1.0.0 a.tar.gz",
        "make && gh release create v1",
        "gh repo edit --visibility public",
        "gh secret set TOKEN",
        "gh secret delete TOKEN",
        "gh variable set NAME",
        "gh variable delete NAME",
        "gh auth token",
        "gh auth status --show-token",
        "gh auth git-credential get",
        "cargo publish -p core",
        "npm publish --access public",
        "yarn npm publish",
        "twine upload dist/x.whl",
        "python3 -m twine upload dist/x.whl",
        "uv publish",
    ];
    // This repo's own policy refuses all of that, and these Git commands.
    let git: &[&str] = &[
        "git push --force origin feat/x",
        "git push -f",
        "git push --mirror",
        "git push --all origin",
        "git push --delete origin feat/x",
        "git push -d origin feat/x",
        "git push origin main",
        "git push -u origin main",
        "git push origin HEAD:main",
        "git reset --hard origin/main",
        "git reset --hard HEAD~1",
        "git clean -f",
        "git clean --force -d",
        "git clean -fdx",
        "git checkout .",
        "git restore :/",
        "git commit -n -m x",
        "git push --no-verify",
        "git config core.hooksPath /dev/null",
        "git config --global user.name x",
        "git config --system core.editor vi",
        "git tag v1.0.0",
    ];
    let local = [template, git].concat();
    for (name, text, commands) in [
        ("policy_denied", TEMPLATE, template),
        ("policy_denied_local", LOCAL, &local),
    ] {
        let (claude, codex) = written(name, text);
        for command in commands {
            assert_eq!(
                claude::decide(&claude, command, Decision::Allow),
                Decision::Deny,
                "{name}: {command}"
            );
            assert!(codex::forbids(&codex, command), "{name}: {command}");
        }
    }
}

/// The stricter Git rules here do not reach the near forms that an agent needs.
#[test]
fn the_local_policy_denies_no_everyday_git_command() {
    let (claude, codex) = written("policy_local", LOCAL);
    for command in [
        "git push origin feat/x",
        "git push --force-with-lease origin feat/x",
        "git push origin main:feat/x",
        "git reset --soft HEAD~1",
        "git clean -n",
        "git commit -m x",
        "git switch feat/x",
        "pgrep -f cat",
    ] {
        assert_ne!(
            claude::decide(&claude, command, Decision::Ask),
            Decision::Deny,
            "{command}"
        );
        assert!(!codex::forbids(&codex, command), "{command}");
    }
}

#[test]
fn new_projects_allow_pr_edits_but_keep_secret_rules() {
    let rules = written("policy_pr_edits", TEMPLATE).0.deny;
    for path in [
        "/harness/policy.toml",
        "/.github/workflows/**",
        "/harness/quality.toml",
        "/.github/CODEOWNERS",
    ] {
        assert!(!rules.contains(&format!("Edit({path})")), "{path}");
    }
    for path in ["**/.env", "**/*.pem", "**/*.key"] {
        assert!(rules.contains(&format!("Edit({path})")), "{path}");
    }
    let globs = rules
        .iter()
        .filter_map(|rule| rule.strip_prefix("Edit(")?.strip_suffix(')'))
        .map(|glob| globset::Glob::new(glob).unwrap().compile_matcher());
    let globs: Vec<_> = globs.collect();
    let denied = |path: &str| globs.iter().any(|glob| glob.is_match(path));
    assert!(!denied(".env.example") && !denied("app/.env.example"));
    for path in [".env", "app/.env.local", ".env.production", ".env.e2e"] {
        assert!(denied(path), "{path}");
    }
}

/// A policy that still asks gets no rule that allows every command.
#[test]
fn an_asking_policy_still_asks() {
    let text = TEMPLATE.replace("unmatched = \"allow\"", "unmatched = \"ask\"");
    assert_ne!(text, TEMPLATE);
    let (claude, _) = written("policy_asks", &text);
    assert_eq!(
        claude::decide(&claude, "python3 build.py", Decision::Ask),
        Decision::Ask
    );
}

fn method_spellings(method: &str) -> impl Iterator<Item = String> {
    (0..(1_usize << method.len())).map(move |mask| {
        method
            .chars()
            .enumerate()
            .map(|(index, ch)| {
                if mask & (1 << index) == 0 {
                    ch
                } else {
                    ch.to_ascii_lowercase()
                }
            })
            .collect()
    })
}

/// Both agents compare literal words. Each spelling of a write method needs a rule.
#[test]
fn api_write_methods_are_denied_in_every_letter_case() {
    for (name, policy) in [("api_template", TEMPLATE), ("api_local", LOCAL)] {
        let (claude, codex) = written(name, policy);
        for method in ["POST", "PUT", "PATCH", "DELETE"] {
            for spelling in method_spellings(method) {
                for flag in ["-X", "--method"] {
                    let command = format!("gh api {flag} {spelling} repos/o/r/issues");
                    assert_eq!(
                        claude::decide(&claude, &command, Decision::Allow),
                        Decision::Deny,
                        "{name}: {command}"
                    );
                    assert!(codex::forbids(&codex, &command), "{name}: {command}");
                }
            }
        }
    }
}
