# Install the harness in a project

Status: **Proposed**
Owner: agent
Date: 2026-12-05

This runbook installs the harness into a project with `harness init`. It follows [DOC-06](../standards/docs.md#doc-06-runbooks-are-numbered-procedures). The `harness` commands come from the runner (stage S3 of the template); the flags below are **unverified** until that stage ships.

## When to use

Use it when a project adopts the harness for the first time. To move an installed project to a newer template, run `harness upgrade` instead (the `upgrade-harness` skill).

## Before you start

- The owner of the project is present. Steps marked (owner) install tools, change git config or change forge settings, so the owner runs them. They are tier T4 acts ([agent-conduct.md](../standards/agent-conduct.md#autonomy-tiers)).
- The `harness` binary is installed and its version matches `runner_version` in the template's `harness/project.toml`. In v1 the owner installs it from a local clone of the template with `cargo install --path runner`.
- You know the layout of the project:

| Layout | What it is | What `init` does |
| --- | --- | --- |
| `folder` | One folder with no version control | Writes the files; checks that need history report SKIP with the reason "no VCS". Changed files come from a snapshot taken at the last green verify. |
| `repo` | One git repository | Writes the files at the repository root. |
| `monorepo` | One repository with several units | Writes one `[[unit]]` table per unit, each with its packs. Steps with `scope = "changed-units"` run per unit. |
| `multi-repo` | A folder that holds several repositories | Writes `harness/workspace.toml` at the root with one `[[repo]]` per repository. Each repository gets its own `harness/project.toml` and gates, and inherits the root standards, skills and policy. |

## Steps

Each step ends with its proof.

1. Read the project's CI, build files and any existing agent files (`AGENTS.md`, `CLAUDE.md`, `.claude/`, `.codex/`). Proof: a list of the commands that pass today, with the file each came from.
2. Run `harness init --layout <layout> --packs core,<language>` at the project root. `init` adds to a file it can extend, such as `AGENTS.md` or `CLAUDE.md`; next to any other existing file it writes a `.harness-new` copy. It prints each change and each step left. Proof: the report, and `git diff` removes no line of the project's except the permission rules the report names and renamed headings.
3. Settle each `.harness-new` file as the report says, then delete the copy. Proof: `git status --short | grep harness-new` prints nothing.
4. Fill `harness/project.toml` with the project's facts: name, description, owner, default branch, units. Fill the project sections of `AGENTS.md`, `ARCHITECTURE.md` and `harness/architecture.toml`. Proof: `harness check-harness` prints `harness: ok`.
5. Run `harness sync`. It writes the generated files: the managed section of `AGENTS.md`, `CLAUDE.md`, `.claude/settings.json`, the `.codex/` files, `CODEOWNERS`, the CI workflow and the git hooks. Proof: a second `harness sync` changes no file.
6. (owner) Run `harness tools install`. Proof: `harness doctor` reports no missing tool.
7. Record old violations. Run `harness verify full`, then `harness ratchet update`, which writes each old finding of a ratchet measure into its ratchet file, so a project with debt can pass. The owner reviews these first entries in the install pull request. Proof: `harness verify full` exits 0 with no `UNKNOWN` row.
8. (owner) Run the `git config core.hooksPath` command that `harness init` printed. Agents are denied this command. Proof: `harness doctor` reports the hooks as on.
9. Test a worktree. Run `harness workon chore/harness-smoke`, then `harness verify fast` in it. Proof: the last line has `0 failed, 0 unknown`. Then remove the worktree with `harness workon --remove chore/harness-smoke`.
10. (owner) In the forge settings, set the rulesets that `harness/project.toml` names in `[forge] rulesets` on the default branch, require the `required` job, and turn on code owner review for `CODEOWNERS`. Proof: the ruleset page lists the `required` check.

## Check

Run `harness doctor` and `harness verify fast`. Expect no missing tool, the hooks as on, no drift from `harness upgrade --check`, and a last line with `0 failed, 0 unknown`.

## If a step fails

| Step | What to do |
| --- | --- |
| 2 | Read the error. A wrong layout or pack name is a usage error (exit 2); fix the flag and rerun. |
| 4 | Fix the reported entry, then run the check again. |
| 5 | A file `sync` cannot write is a config error (exit 3). Fix `harness/project.toml` or `harness/policy.toml`. |
| 6 | Ask the owner. A failed install is an environment problem, never a reason to skip a tool. |
| 7 | A finding that is not old debt is a defect. Fix it or open an issue; never add it to a ratchet. |
| Any other | Stop and run `harness blocked "<reason>"`. |

## Last run

None yet.
