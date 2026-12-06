//! The `owner-approval` workflow (ruling R-87): the owner approves the head commit of a pull
//! request with the `owner-approved` label or a `/approve` comment, and the workflow sets the
//! commit status that `protected-diff` and `test-integrity` read
//! ([`crate::github::OWNER_APPROVAL_CONTEXT`]) with its own run as `target_url`, then reruns
//! the failed jobs of the `ci` run of the head.
//!
//! It runs on `pull_request_target` and `issue_comment`, so GitHub takes the workflow file from
//! the default branch and a pull request cannot change it. It never checks out or runs pull
//! request code. The owner login comes from the trusted `[owner] login`, as for CODEOWNERS.
//! Event text reaches the script only through `env`, never inside a `run` line.

use super::{Inputs, Output};

/// The label the owner adds to approve the head.
pub const LABEL: &str = "owner-approved";
/// The workflow path.
pub const PATH: &str = ".github/workflows/owner-approval.yml";

/// `[owner] login` when it is a GitHub login (letters, digits and inner hyphens, at most 39
/// characters), else empty, so the workflow approves nothing.
fn owner_login<'a>(inputs: &Inputs<'a>) -> &'a str {
    let login = inputs.project.owner.login.trim();
    let valid = !login.is_empty()
        && login.len() <= 39
        && !login.starts_with('-')
        && !login.ends_with('-')
        && login
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    if valid { login } else { "" }
}

/// The script of the approve step. It reads the event only from its environment.
const SCRIPT: &str = r#"set -euo pipefail
reply() { gh api --method POST "repos/$GH_REPO/issues/$PR/comments" -f "body=$1" >/dev/null; }
prefix=""
if [ "$EVENT" = issue_comment ]; then
  first=$(printf '%s\n' "$BODY" | head -n 1 | tr -d '\r')
  if [[ ! "$first" =~ ^/approve([[:space:]]+([0-9a-fA-F]{7,}))?[[:space:]]*$ ]]; then
    exit 0
  fi
  prefix=$(printf '%s' "${BASH_REMATCH[2]:-}" | tr '[:upper:]' '[:lower:]')
  via="a /approve comment"
else
  via="the $LABEL label"
fi
lower() { printf '%s' "$1" | tr '[:upper:]' '[:lower:]'; }
if [ -z "$OWNER" ] || [ "$(lower "$SENDER")" != "$(lower "$OWNER")" ]; then
  if [ "$EVENT" = issue_comment ]; then
    reply "Not approved: only the owner named in harness/project.toml can approve."
  else
    gh api --method DELETE "repos/$GH_REPO/issues/$PR/labels/$LABEL" >/dev/null || true
  fi
  exit 0
fi
read -r state head < <(gh api "repos/$GH_REPO/pulls/$PR" --jq '"\(.state) \(.head.sha)"')
if [ "$EVENT" = pull_request_target ]; then
  gh api --method DELETE "repos/$GH_REPO/issues/$PR/labels/$LABEL" >/dev/null || true
fi
if [ "$state" != open ]; then
  reply "Not approved: the pull request is not open."
  exit 0
fi
if [ -n "$prefix" ] && [[ "$head" != "$prefix"* ]]; then
  reply "Not approved: $prefix is not the head commit $head. Check the new commits, then approve again."
  exit 0
fi
gh api --method POST "repos/$GH_REPO/statuses/$head" -f state=success \
  -f context=harness/owner-approval -f "description=Approved by $SENDER via $via" \
  -f "target_url=$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID" >/dev/null
reply "Approved $head (harness/owner-approval). A new push needs a new approval."
run=$(gh api "repos/$GH_REPO/actions/workflows/ci.yml/runs?head_sha=$head&per_page=1" \
  --jq '.workflow_runs[0].id // empty')
if [ -z "$run" ]; then
  echo "no ci run for $head yet; it reads the status when it runs"
  exit 0
fi
if [ "$(gh api "repos/$GH_REPO/actions/runs/$run" --jq .status)" != completed ]; then
  gh run watch "$run" --interval 30 >/dev/null || true
fi
if [ "$(gh api "repos/$GH_REPO/actions/runs/$run" --jq .conclusion)" != success ]; then
  gh run rerun "$run" --failed
fi
"#;

/// The `owner-approval` workflow.
#[must_use]
pub fn render(inputs: &Inputs<'_>) -> Output {
    let script: String = SCRIPT
        .lines()
        .map(|line| {
            if line.is_empty() {
                "\n".to_owned()
            } else {
                format!("          {line}\n")
            }
        })
        .collect();
    let text = format!(
        "# Written by `harness sync` from harness/project.toml [owner] and [forge]; do not edit.\n\
         # The owner approves the head commit of a pull request with the `{LABEL}` label or a\n\
         # `/approve` comment. This workflow sets the `harness/owner-approval` status that\n\
         # protected-diff and test-integrity read, then reruns failed `ci` jobs (R-87). GitHub runs it\n\
         # from the default branch; it never checks out or runs pull request code.\n\
         name: owner-approval\n\non:\n  pull_request_target:\n    types: [labeled]\n  issue_comment:\n    types: [created]\n\n\
         permissions: {{}}\n\n\
         jobs:\n  approve:\n    if: >-\n      (github.event_name == 'pull_request_target' && github.event.label.name == '{LABEL}') ||\n      \
         (github.event_name == 'issue_comment' && github.event.issue.pull_request && startsWith(github.event.comment.body, '/approve'))\n\
         \x20   runs-on: {}\n    timeout-minutes: 150\n    permissions:\n      actions: write\n      contents: read\n      pull-requests: write\n      statuses: write\n    steps:\n\
         \x20     - uses: {}\n        with:\n          version: \"{}\"\n          github-token: ${{{{ github.token }}}}\n\
         \x20     - shell: bash\n        env:\n          GH_TOKEN: ${{{{ github.token }}}}\n          GH_REPO: ${{{{ github.repository }}}}\n\
         \x20         OWNER: \"{}\"\n          LABEL: {LABEL}\n          SENDER: ${{{{ github.event.sender.login }}}}\n          EVENT: ${{{{ github.event_name }}}}\n\
         \x20         PR: ${{{{ github.event.pull_request.number || github.event.issue.number }}}}\n          BODY: ${{{{ github.event.comment.body }}}}\n\
         \x20       run: |\n{script}",
        super::ci::runs_on(inputs),
        super::ci::GH,
        inputs.project.ci.gh_version,
        owner_login(inputs),
    );
    Output {
        path: PATH.to_owned(),
        text,
        executable: false,
        whole: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::project::Project;

    /// The workflow for `login`, rendered in the fixture folder of `test`.
    fn rendered(test: &str, login: &str) -> String {
        let fixture = crate::fixture::Fixture::new(test);
        let mut project = Project::default();
        project.owner.login = login.to_owned();
        let raw = toml::Table::new();
        let policy = crate::policy::Policy::parse(
            include_str!("../../../template/harness/policy.toml"),
            std::path::Path::new("p"),
        )
        .unwrap();
        render(&Inputs {
            root: fixture.root(),
            project: &project,
            raw: &raw,
            policy: &policy,
            git: true,
        })
        .text
    }

    /// The text of the `run: |` block, the lines after it.
    fn script_of(text: &str) -> &str {
        text.split_once("        run: |\n").unwrap().1
    }

    /// The triggers take the workflow file from the default branch, so a pull request cannot
    /// change what approves it.
    #[test]
    fn the_workflow_runs_on_label_and_comment_from_the_default_branch() {
        let text = rendered(
            "owner_approval_the_workflow_runs_on_label_and_comment_from_the_default_branch",
            "octo-owner",
        );
        assert!(
            text.contains(
                "on:\n  pull_request_target:\n    types: [labeled]\n  issue_comment:\n    \
                 types: [created]\n\npermissions: {}\n"
            ),
            "{text}"
        );
        assert!(!text.contains("\n  pull_request:\n"), "{text}");
        assert!(!text.contains("push:"), "{text}");
    }

    #[test]
    fn the_job_asks_only_for_the_permissions_it_uses() {
        let text = rendered(
            "owner_approval_the_job_asks_only_for_the_permissions_it_uses",
            "octo-owner",
        );
        assert!(
            text.contains(
                "    permissions:\n      actions: write\n      contents: read\n      \
                 pull-requests: write\n      statuses: write\n    steps:\n"
            ),
            "{text}"
        );
        assert_eq!(text.matches("permissions:").count(), 2, "{text}");
    }

    /// `pull_request_target` runs with a write token, so the job never checks out or runs
    /// pull request code.
    #[test]
    fn the_workflow_never_checks_out_pull_request_code() {
        let text = rendered(
            "owner_approval_the_workflow_never_checks_out_pull_request_code",
            "octo-owner",
        );
        assert!(!text.contains("checkout"), "{text}");
        assert!(!text.contains("cargo"), "{text}");
        assert!(!script_of(&text).contains("harness "), "{text}");
    }

    /// Event text reaches the script through `env` only, so a comment body cannot inject shell.
    #[test]
    fn event_text_never_sits_inside_the_script() {
        let text = rendered(
            "owner_approval_event_text_never_sits_inside_the_script",
            "octo-owner",
        );
        let script = script_of(&text);
        assert!(!script.contains("${{"), "{script}");
        assert!(
            text.contains("          BODY: ${{ github.event.comment.body }}\n"),
            "{text}"
        );
        assert!(script.contains("set -euo pipefail"), "{script}");
    }

    #[test]
    fn the_status_is_the_one_the_checks_read() {
        let text = rendered(
            "owner_approval_the_status_is_the_one_the_checks_read",
            "octo-owner",
        );
        let script = script_of(&text);
        assert!(
            script.contains(&format!(
                "-f context={}",
                crate::github::OWNER_APPROVAL_CONTEXT
            )),
            "{script}"
        );
        assert!(script.contains("-f state=success"), "{script}");
        assert!(
            script.contains("gh run rerun \"$run\" --failed"),
            "{script}"
        );
        assert_eq!(script.matches("gh run rerun").count(), 1, "{script}");
        assert!(
            script.contains(
                "-f \"target_url=$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID\""
            ),
            "{script}"
        );
        assert!(text.contains("label.name == 'owner-approved'"), "{text}");
    }

    /// The owner login is baked in from the trusted `[owner] login`; a value that is no GitHub
    /// login leaves it empty, and the script then approves nothing.
    #[test]
    fn the_owner_login_is_baked_in_or_left_empty() {
        assert!(
            rendered(
                "owner_approval_the_owner_login_is_baked_in_or_left_empty",
                "octo-owner"
            )
            .contains("          OWNER: \"octo-owner\"\n")
        );
        for bad in [
            "",
            "a b",
            "x\"; rm -rf /",
            "-lead",
            "trail-",
            &"a".repeat(40),
        ] {
            let text = rendered(
                "owner_approval_the_owner_login_is_baked_in_or_left_empty",
                bad,
            );
            assert!(text.contains("          OWNER: \"\"\n"), "{bad}: {text}");
        }
        assert!(
            script_of(&rendered(
                "owner_approval_the_owner_login_is_baked_in_or_left_empty",
                "x"
            ))
            .contains("[ -z \"$OWNER\" ]")
        );
    }
}
