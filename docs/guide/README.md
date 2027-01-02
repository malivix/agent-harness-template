# Adoption guide

Status: Proposed
Owner: agent
Date: 2026-12-23

This guide takes a project from nothing to a passing check, then to daily use and upgrades. To use only the instruction text, see the [text-only start](text-only-start.md). For trouble, see [section 10](#10-rare-cases-and-trouble).

## 1. What you get

| Part | Location | Who changes it |
| --- | --- | --- |
| Agent instructions | `AGENTS.md`, `CLAUDE.md` | The project. The runner generates the managed block. |
| Three skills (`verify`, `review-change`, `ship-a-change`) and a reviewer | `.agents/`, linked from `.claude/` | The template |
| Checks, limits, tool versions | `gates.toml`, `quality.toml`, `tools.toml` in `harness/` | The project, starting from the packs |
| Project settings | `harness/project.toml` | The project. [Every key](project-settings.md) has a default. |
| Autonomy policy | `harness/policy.toml` | The owner |
| Agent settings, CODEOWNERS, CI | Files that `harness sync` writes | Nobody. Change the source settings and run `harness sync`. |

The rules for agents are one page, `AGENTS.md`. You write no document, no commit trailer and no ruling because of the harness. More text is optional:

- `harness upgrade --packs standards` adds the rule files with their IDs, the tiers of autonomy and a page for owner decisions.
- `harness upgrade --packs docs` adds the skill `write-docs`, ADR and plan templates, runbooks, `ARCHITECTURE.md`, `SECURITY.md` and `THREATS.md`.

## 2. Install the runner

Follow [Install in the README](../../README.md#install), or [install a release](../../RELEASE.md) without a compiler.
Then run `harness doctor`. If `command -v harness` differs from the path that Cargo printed, fix the order of the folders on PATH.

## 3. Start a project

1. Go to the project root, on its **default branch**. If it has a `harness/` folder, first do the check in [section 10](#10-rare-cases-and-trouble).
2. Run `init`. Without GitHub, omit `--owner`. The command finds the languages; `--packs rust,typescript` chooses them. One Git repository needs no other option.

   ```sh
   harness init --from ~/src/agent-harness-template --name my-project --owner @my-github-login
   ```

   | Project | Options to add |
   | --- | --- |
   | A folder without Git | `--layout folder --vcs none` |
   | One repository with several units | `--layout monorepo`. Check the `[[unit]]` rows in `harness/project.toml`. |
   | A folder of repositories | `--layout multi-repo`. Then run `init` in each repository. |

3. Read the report and resolve each conflict in the table below.
4. Check three values. `init` takes the current branch as the default branch, so a work branch gives CI the wrong target.
   - `[workspace] default_branch` in `harness/project.toml`
   - `[repo] default_branch` in `harness/gates.toml`
   - `[workspace] workon_setup`, the install command for each new worktree
5. Get a first result:

   ```sh
   harness tools install --tier fast
   harness verify
   ```

6. Complete the installation:

   ```sh
   harness sync
   harness sync --check
   harness tools install
   harness doctor
   harness verify
   ```

Expect `doctor: ok` and `verify passed`. A check that did not run is not a pass. The line `note: only CI runs:` names the checks that your pull request checks. Without CI, the output gives the command for them.

If you name a required check, for example `harness verify lint`, and the branch removed it, the command says `verify incomplete` and exits with 1. A missing tool stops only its own check. Other checks still run and the command exits with 4 unless a check fails, in which case it exits with 1. An incomplete optional report or a run with `--report-only` still gives 0. Older commands that specify a tier keep their exit codes.

### Find a command or check

Run `harness --help` for the command list. Both `harness help verify` and `harness verify --help` show options and examples, even outside a project.

When a test fails, start with the test name and the file and line under it. A Vitest run can print the same failure during the run and again in its summary. The check counts that test once and keeps the reason from the summary. If a run ends early, check the unfinished tests first.

Run `harness verify --list` in a project to see what the current change selects, what waits for CI and which checks need a matching file. At a workspace root the list covers each registered repository. This preview runs no checks and saves no result. It shows the plan before testing installed tool versions or looking for earlier passes. Use `harness doctor` to check the tools.

### Follow a run

On a terminal, `harness verify` shows the active checks and how long they have run. It prints failures as checks finish when there is room. Read the last line for the result of the entire run. Progress goes to stderr. A redirected log gets one notice when a running check passes a minute.

When many checks fail, the report can drop repeated log paths to stay within 40 lines and 6,000 bytes. It keeps the first finding for each failed check and names all failed checks in the last line, even if those details exceed the limit.

Use `harness verify --color never` for plain output. The default `auto` respects `NO_COLOR`. Use `--color always` to override that setting in a terminal. Redirected output stays plain in every mode.

### Read a marked line

The numbers after a path give the line and, when available, the column. A caret points to the reported text. With `--staged`, read the line as it will appear in the commit. It may differ from the one in your editor.

Clippy, link checks and linters can show the source line. A result without a column has no marker. Short summaries omit the source. Checks for secrets never quote the source. If the file appears to have changed during the check or cannot be read safely, use the location to open it yourself.

When Clippy says the command turned a warning into an error, the note beside the rule explains why the check failed.

### Read a direct check

Run `harness check links` for the link check alone. Read the problem first, then the path after `-->` and the action after `help`. Protected files that need the same review can share one explanation. The last line still says `harness: ok` when nothing blocks the change.

Run `harness doctor` to see which tools need attention. The quiet form prints one line when there is a problem and stays silent when everything is ready.

Scripts that read the old one-line findings should use the exit code. For individual findings, use the JSON records saved by `harness verify`. A direct check alone does not save those records.

### A project with its own files

| Existing file | What `init` does | What to check |
| --- | --- | --- |
| `CLAUDE.md` | Adds `@AGENTS.md` at the top. | Remove lines that repeat `AGENTS.md`. |
| `AGENTS.md` | Adds the managed block. Your text stays as it is. | Remove duplicate lines. |
| `.codex/config.toml` | Keeps top-level values and adds missing policy settings. | Check each reported difference. |
| `.claude/settings.json` | Keeps deny rules in `[agents] own_deny` and ask rules in `own_ask`. Replaces the allow rules from the policy and names each tool that no longer asks. | Compare the permissions ([section 10](#10-rare-cases-and-trouble)). |
| CI workflow with the same name | Keeps it and writes a `.harness-new` copy. | Rename the original. Run `harness sync`. Compare. |
| Git hooks | Keeps them. | Do step 3 of [the owner's job](#5-the-owners-job). |

An unresolved `.harness-new` copy of a workflow fails the `generated-drift` check.

## 4. How agents work in the project

```mermaid
flowchart LR
    task[Task] --> tree[harness workon]
    tree --> edit[Test and edit]
    edit --> verify[harness verify]
    verify -->|fails| edit
    verify --> pr[Pull request]
    pr --> ci[CI: required]
    verify -->|risky change| review[Independent review]
    pr --> next[Next task]
    ci -->|fails| edit
    review -->|blocker| edit
    ci --> merge[Merge]
    review --> pr
```

| Need | Command or rule |
| --- | --- |
| Start a change | `harness workon feat/<name>`. At a multi-repo root, put `<repo>` first. Without Git, work in place. |
| Check the change | `harness verify`. Its last line gives the result and names each failed check. `help:` says what to run next. After a pass, a warning says [what the change made worse](project-settings.md#what-a-change-made-worse). |
| Run some steps, also those of CI | `harness verify <step>...` |
| Doubt a reused pass | `harness verify --rerun` |
| [Count paths through a changed function](paths.md) | `harness verify measures` shows how branches and loops affect the count. |
| [Check a proof](proofs.md) | Count proof lines, check assumptions and see which questions a proof run left open. |
| [Review events from a test](test-events.md) | Find missing steps and compare how workers shared the work. |
| [Compare benchmarks](benchmarks.md) | Check time, work, memory and accuracy under matching conditions. |
| [Try a database constraint](database-checks.md) | Check that the new rule rejects an invalid row and accepts a valid one. |
| [Prepare queries after a migration](prepared-queries.md) | Find a query that still asks for a column the change removed. |
| [Count calls per item](calls-per-item.md) | Check whether a list now makes an extra request for each record. |
| [Try small changes to a query](query-edits.md) | Find a changed query whose tests miss a plausible mistake. |
| [Read PostgreSQL plans](postgres-plans.md) | Check estimates, extra blocks per result and warm execution time. |
| [Try concurrent writes](parallel-rules.md) | See when simultaneous updates break a declared data rule. |
| [Compare lock order](database-locks.md) | Distinguish a possible lock cycle from a deadlock or missing retry. |
| [Check database isolation](database-isolation.md) | Check whether a transaction history fits the declared isolation level. |
| [Check database recovery](database-recovery.md) | Time the last replica and test a backup against its saved contents. |
| [Measure service load](service-load.md) | Include queueing in latency and count valid replies that finish inside the window. |
| [Check recovery after a surge](service-overload.md) | See which replies stayed timely, how long recovery took and where work waited. |
| [Read service traces](service-traces.md) | Find overlapping calls, missing trace parents and undeclared service links. |
| [Check API replies](service-replies.md) | Compare replies with OpenAPI and see which changed operations tests missed. |
| [Check overlapping reads and writes](register.md) | Find recorded values that no valid order of operations explains. |
| [Compare two stores](store-totals.md) | Check whether totals still agree after a local failure and delayed delivery. |
| [Test dependency failures](dependency-failures.md) | Check missing fault tests, optional fallbacks and local alerts. |
| [Check record deletion](record-deletion.md) | Look for a fictitious record in disposable stores after deletion. |
| [Check a data export](data-rows.md) | Count broken rules, missing required values and conflicting records. |
| [Check the latest event](data-rows.md#how-old-is-the-latest-event) | See which partitions are late even after a new import. |
| [Check a queue](operations.md) | See whether delays keep growing or a temporary backlog drains. |
| [Compare fast and full checks](work-records.md) | Find tests that fail repeatedly after a fast pass. |
| [Read completed test reports](named-tests.md) | Set up the optional step and run `harness verify named-tests measures`. |
| Check for [unfinished changes](project-settings.md#check-for-unfinished-changes) | `harness verify measures` runs the extra checks once. |
| Doubt the tests of a change | `harness verify mutants`. It [changes your changed lines](#what-no-test-notices) one by one and names those that no test notices. |
| Commit, review and merge | The skill [ship-a-change](../../template/.agents/skills/ship-a-change/SKILL.md) |
| Which changes need a review | Risky ones only: security, money, concurrency, and code that deletes, migrates or replaces stored data in bulk. An ordinary save does not count. Ask for a review when you want one for another change. |
| A decision for the owner | The agent names it in its report and continues. |
| Nothing can continue, or the spec is wrong | `harness blocked "<reason>"` |

**What protects the project.** CI and the forge settings of section 5 are the real controls. `harness sync` turns `harness/policy.toml` into local permissions, which catch mistakes only: a later flag can escape a deny rule, and a command that no deny rule names runs without a question.

The template's `gh-api-write` rule covers upper, lower and mixed case for POST, PUT, PATCH and DELETE directly after `gh api -X` or `gh api --method`. If an upgrade names this rule, keep your stricter rules and add the missing patterns from the [template](../../template/harness/policy.toml) with the owner's approval. Run `harness sync` to update both agents.
The harness installs no agent hooks and no Git hooks. In a new project, Claude Code runs shell commands in its sandbox (R-384): they write only in the project and a temporary folder and cannot stop a program outside. Claude can run a command again outside it, and `gh` always runs outside. To change this, edit the `sandbox` block in `.claude/settings.json`; `harness sync` keeps your block. For a dev server on macOS, add `"network": {"allowLocalBinding": true}` to it.

**Accept a decision.** New projects check Markdown files under `docs/decisions/`, including subfolders, with or without the docs pack. Set `[owner] login` to a reviewer who can approve the change. Run `harness sync` and merge the owner list first. Leave a proposal at `Status: Proposed`. To accept it, the code owner must approve the commit that adds `Status: Accepted`. A later commit needs another review. CI checks the review on the latest commit.

Upgrades keep your policy. To adopt this rule, check the `decision-records` and `adr-accept` entries in the [template](../../template/harness/policy.toml) against your own rules. Add missing entries with owner approval, run `harness sync` and review CODEOWNERS and the workflow.

**Protected settings.** CI and `harness sync` read these keys of `harness/project.toml` from the merge base (R-80):

- All keys of `[ci]`, `[harness]` and `[forge]`, including the install command, runner commit, digests and build settings. CODEOWNERS uses the branch value of `[harness] crate_dir`. Section 5 describes the optional exception for CI setup.
- `[project] runner` and `runner_version`, `[git] hooks_path` and `hooks`, `[owner] login` and `bot_login`, `[workspace] default_branch`.
- `[agents] own_deny` and `own_ask`. A branch can add rules.

To change one, use the [two pull requests of section 5](#5-the-owners-job). A `held:` line means that sync used the trusted value and not yours. `harness sync --check --fail-held` returns 1 for held keys and for file differences.

### What no test notices

`harness verify mutants` makes one small change after the other in the lines that you changed, runs the tests that reach it and warns when all pass. It never fails a run and never starts by itself, except in a scheduled run.

| Language | Needs |
| --- | --- |
| Rust | Cargo |
| Python | pytest |
| Go | Go |
| TypeScript, JavaScript | Stryker with its adapter for your test runner, in `node_modules` |

- It stops after 60 seconds. `--no-limit` tries all, which can take many minutes.
- It warns only when it asked every test that it can see: also those of other packages, modules and projects that use the changed code or start the program. "Unknown" stands for the rest with the reason, and the tests that were not asked are named. Common reasons: the time was over, or a test does not load, is skipped, already fails, is left out by the settings, or needs another system, feature or build tag.
- Examples in the documentation are asked in Rust. In Python they give "unknown" when your settings let pytest run them and it did not.
- It does not see these, so a warning can be wrong there: a test that ends early without a word, a script whose name does not look like a test, a Rust build with `--cfg` flags of your own, a Rust test that checks something only while a feature is off (it builds with your default features and with all of them), and a test that a macro of your own makes only in another build.
- A warning is a question, not a verdict. In a trial about one in three was worth a test. Before you write one, check that the change makes a difference.
- With Stryker, every test must pass first. When one fails, nothing is tried and that test is named.
- The changed code runs in a copy and in a sandbox: it can write only there and reach no other computer. Your checkout stays as it is.
- The copies stand in `~/Library/Caches/harness/mutants` on macOS and in `~/.cache/harness/mutants` on Linux, or below `XDG_CACHE_HOME`. After each run they take at most 10 GiB together: the oldest go first. You can delete the folder when no run uses it.
- On macOS, two things stay open. A program that a test starts in a session of its own (`setsid`) can go on after the run. And when a test fails without the network, it is asked again with the servers of your own computer in reach, such as a local database. Stryker always has them in reach.
- On Linux the program has no network but its own. It cannot call a server that listens on a socket file and ran before the tests, such as Docker or a local database, unless that server opened its socket by a relative path. Its own localhost needs the command `ip` or `ifconfig`; without one, a test that needs localhost gives "unknown".
- It needs `sandbox-exec` (macOS) or `unshare` (Linux). Some Linux systems, such as Ubuntu 24.04, forbid `unshare` to users until an administrator allows it. Inside of another sandbox, and in many containers, it did not run and says why.
- The scheduled run has a step `mutants` that tries a sample of 100 places of the whole project. In an existing project, `harness upgrade` adds it, or names it when you edited `harness/gates.toml`.

### jj

`harness` also works in a [jj](https://docs.jj-vcs.dev/latest/) repository that keeps `.jj` beside `.git` (R-387). It needs jj 0.48.0 or later. Run `jj git init --colocate` once in the main checkout. A task then takes these commands:

```sh
harness workon feat/<name>
harness verify
jj commit <files> -m "<message>"
jj bookmark set feat/<name> -r @- && jj git push -b feat/<name>
gh pr create --head feat/<name>
```

Put your name, your email address and these lines in your own settings (`jj config edit --user`). A commit then works without the key, and the push signs it or sends nothing. Without them, jj pushes unsigned commits and prints no warning.

```toml
[signing]
behavior = "drop"
backend = "ssh"
key = "<path of the public key>"
[revsets]
git-sign-on-push = "~signed() & mine()"
```

- **New file over 1 MiB:** jj leaves it out and only warns. `jj file track --include-ignored <file>` adds it.
- **Hooks:** jj runs none at a commit or a push. `workon` runs your own `reference-transaction` and `post-index-change` hooks.
- **Plain Git worktree** of a jj repository, as some clients make: use Git there, because jj would change the main checkout. `verify` and `doctor` warn about it.
- **Make a folder** only with `harness workon`. In a jj workspace without `.git`, `verify` reads the checkout around it.
- **Remove a folder** only with `harness workon --remove`. `jj workspace remove` also runs `git worktree prune`.
- **Stale folder:** `jj workspace update-stale` can take unsaved files out of it. `jj log -r 'divergent()' --summary` shows the change that holds them.

## 5. The owner's job

For a GitHub project, do these steps after `init`.

1. Merge the installation, or at least CODEOWNERS, into the default branch.
2. Protect the default branch: require the `required` status check, and block force pushes and deletion. Auto-merge is your choice: agents do not turn it on without you.
   Require a code owner review only when agents push with a separate account in `[owner] bot_login`. GitHub accepts no review by the author, so with one account nobody could merge.
3. Run `harness doctor` in each clone. If it reports `core.hooksPath`, a branch that you check out can run programs. Move your own hooks to `.git/hooks`, then run `git config --unset core.hooksPath`.
4. By default, Claude Code in auto mode [does not merge a pull request that no person approved](https://code.claude.com/docs/en/permission-modes). To allow it, add a rule to `autoMode.allow` in `~/.claude/settings.json` and keep `"$defaults"` in that list. [Project settings do not count](https://code.claude.com/docs/en/auto-mode-config).
5. Open a pull request. Check that the job name in the rule matches the workflow and that the bypass list is empty.

A rule does not prove enforcement: in one project, 3 of 5 merges bypassed it. A pull request can also change its own workflow and pass `required`; only a code owner review protects against that.

**Change a protected setting in two pull requests.**

1. Merge the change to the setting.
2. Update a branch and run `harness sync`. In a project that pins a runner commit, use [the pinned runner](#regenerate-with-the-pinned-runner).
3. Merge the generated CI, CODEOWNERS or settings files.

Between the merges, `generated-drift` names the old files on new branches and fails nothing. After the owner merges `[ci] one_pr_changes = true` once, the setup, tool, schedule, cache, job and review-trigger keys of `[ci]` need only one pull request (R-333).

### Inspect GitHub merge settings

This read-only command lists the rules that apply to the default branch:

```sh
gh api "repos/<owner>/<repo>/rules/branches/<branch>"
```

Look for `required_status_checks` with the context `required`, `non_fast_forward` and `deletion`. If agents push with a separate account, look also for `pull_request` with `require_code_owner_review`. An older branch protection rule is not in this list; see it under Settings, Branches. The [rule suites](https://docs.github.com/en/rest/repos/rule-suites#list-repository-rule-suites) show each bypass.

## 6. Learn from the records

`.harness/ledger/` holds one JSON line per failed check and blocked task, and `harness stats` shows a scorecard. Git ignores these records. They are in the main checkout, also for work in a linked worktree.
Never make one of these numbers a target. Before you propose a new check, confirm two independent failures with the same cause.

## 7. Upgrade a project

In 0.18.0, a finding can span several lines. If your scripts read the old text, use the exit code for success or failure. In an ordinary local run, a required check you name that gives no result now returns 1. If only tools are missing, the command returns 4.

- For ordinary local verification, read `quality/<check>.json` in the run folder under `.artifacts/verify/`.
- For `--report-only`, read `<scratch>/quality-report/<check>.json`. The run folder can still contain results from an earlier ordinary run. Find `scratch` under `[paths]` in `harness/project.toml`. When omitted, it defaults to `target` if the project root has a `Cargo.toml`, otherwise `.harness/out`.

Update the runner locally and in CI before adding new settings. Older runners may reject the new declarations. The [work records](work-records.md), [page](pages.md), [data](data-rows.md), [operations](operations.md), [database](database-checks.md) and [service](service-load.md) checks read optional reports. Run the trusted test step, its report step and `measures` together. The runner never starts a database or sends service requests.

An existing scheduled `measures` step also picks up the [structure checks](../measure-engine.md#which-parts-of-the-structure-changed). You can run `harness verify measures` to see them on demand.

For [proofs](proofs.md), [test events](test-events.md) and [benchmarks](benchmarks.md), run the trusted recorder, the report step and `measures` together. The runner reads the reports without installing or starting the tools that produced them.

If you are upgrading from before 0.10.0, rename any existing project step called `fetch-lists`. The runner reserves that name for the local import.

1. Update the template clone and [install its runner](#2-install-the-runner): an older runner cannot read a newer template. In the project, run `harness workon chore/upgrade-harness`.
2. Preview with `harness upgrade --from ~/src/agent-harness-template --check`. Exit 1 can mean that an upgrade is due. Read the notices on exit 0 too.
3. If a notice names old Git hooks, the owner runs its command before the first commit. Delete the folder `.githooks` with the upgrade. A Git hook of your own that calls `harness` stops commits too, and a notice may not name it: turn that call off until step 5 is done.
4. If an `add` row names a file that you deleted by accident, restore your copy first. An upgrade cannot recover lost edits.
5. Review [the runner change](#upgrade-the-runner) before applying the same command without `--check`. If the old runner cannot read the new settings, merge the runner change first.
6. A line that starts with `ci:` says what changes in CI. If a branch rule requires `fast` or `full`, change it to `required` when you merge.
7. Merge each `.harness-new` file into your edited file and delete the copy. The files `gates.toml`, `quality.toml` and `tools.toml` follow the packs by themselves while nobody edited them. With an edit in one, new checks run only after you merge the copies. No check finds a forgotten copy of these three, but `harness upgrade --check` names it.
8. The upgrade replaces each section of `AGENTS.md` that you never edited, and names those that you did. Compare them with the [current page](../../template/AGENTS.md). All its rules are now in the managed block. In a section that you keep, delete the template lines that link to a removed heading.
9. Run `harness sync --check` and `harness verify`.

The plan shows `leave-edited` or `leave-linked` for a file that the template dropped but the project keeps: you edited it, a kept document links to it, or it belongs to a dropped skill that stays for one of these reasons.

## 8. Customize

| Need | Action |
| --- | --- |
| New program step | Add a `[[fast]]` or `[[full]]` row with `parser` and `measure` in `harness/gates.toml`, and a row in `harness/quality.toml`. |
| Linux-only code | Add a `[[full]]` step with `dir` set to the unit folder and `defer_to_ci = true`. It runs only in CI. |
| New language | [Add a pack](../packs.md#add-a-pack-later), or write `packs/<name>/pack.toml` and propose it upstream. |
| New rule | One line in `AGENTS.md`, outside the managed block. With the pack `standards`, use the next free ID in its `docs/standards/` file. |
| Change a limit | Get an owner decision. Then change the check, its QM row and `harness/quality.toml` together. |
| Command rule | Add a `[[command]]` row in `harness/policy.toml`. Run `harness sync`. |
| Replace another harness | Run `init` on a branch. Move its rules to `AGENTS.md` and its steps to `harness/gates.toml`. Remove it when both gates agree on one commit. |

## 9. Change the CI runner or its setup

[Reuse Rust and Go tools in CI](ci-tools.md) explains the keys.

### Upgrade the runner

In projects already running 0.19.0 or later, the previous runner checks a change to its replacement. The workflow keeps the trusted version even if `one_pr_changes` is on. Review the source and build before merging a runner change.

1. Read the pins in `harness upgrade --check`. Check the version and full commit against the release. Review any custom install line, fingerprint and archive together.
2. If the current runner cannot read the new settings, change only those runner values in `harness/project.toml` first. Leave the checks and workflow as they are. If the settings are compatible, you can apply the upgrade in this change. A `held:` line means the workflow still uses the trusted setting.
3. After merge, start from the updated default branch with the new program installed. Apply any outstanding upgrade. Run `harness sync` or [sync with the pinned build](#regenerate-with-the-pinned-runner). Review and merge the changed workflow and settings. Check the version in the next CI run.

**Coming from 0.18.0.** For the first change, edit only the runner settings in `harness/project.toml`. Leave the workflow unchanged so CI still installs 0.18.0. Use the verified 0.19.0 program locally for `harness sync --check`. The old runner may report the untouched workflow as stale. Running the old program to rewrite it here would install the replacement too early. After merge, start from the updated branch and use 0.19.0 to regenerate the workflow and finish the upgrade.

### Regenerate with the pinned runner

`harness sync --pinned` (R-260) is for the second pull request. Use a clean, updated checkout.
It writes nothing if a setting is held, if the running build is not the trusted `runner_rev`, or if sync would keep a different file as the project's own. The build revision does not show local edits, so verify the binary separately.

### Run the job that collects the results on a separate worker

Only a project with `[[ci.jobs]]` has this job. Do this only if it waits long after the others.

1. Confirm that a worker has **all** the labels and a shell that supports `test "$RESULTS" = "success success"`.
2. With the two pull requests of section 5, add for example `required_runner = ["ubuntu-latest"]` under `[forge]`.

Add custom labels to the actionlint configuration.

## 10. Rare cases and trouble

| Case | Action |
| --- | --- |
| An older project keeps the template's earlier deny rules | An upgrade never changes `harness/policy.toml`. With the owner's approval, remove the template's Git denials, `skip-hooks`, `gh-owner-approval` and `harness-judges`. The [short list](../../template/harness/policy.toml) denies only what cannot be undone, shows a secret, goes round the merge gate or speaks for you. Keep the Git allow rule, the secret rules and your own rules, and copy the deny rules that the upgrade names. Then run `harness sync` and read the diff of `.claude/settings.json`. |
| `init` failed | Without `harness/harness.lock`, fix the cause and repeat `init`. With it, fix the reported error and run `harness sync --check` and `harness doctor`. |
| A step timed out, or its result changes | Repeat it in a [clean copy](../../template/.agents/skills/verify/SKILL.md#clean-copy). |
| `py-test` passes, but `py-types` cannot import `pytest` | Install both tools in the project's `.venv`. |
| `py-test` omits a package that uses the changed code | Check `testpaths`. Run each affected test by its full ID: `.venv/bin/python -m pytest -v "$test_id"`. |
| Python passes after a restore or a rapid edit | Old bytecode can give a false pass. Set `PYTHONPYCACHEPREFIX` to a new empty folder. |
| History checks did not run | There is no merge base, no change on the default branch, or no Git. Without Git, each tier compares with its own last complete pass. |
| You want a Git hook | In `.git/hooks`, run `harness verify --staged --pre-commit`: the built-in checks and the steps with `pre_commit = true`. |
| A tracked file is missing | `git --literal-pathspecs checkout-index -- "$file"` restores the staged version. Edits that you never staged are lost. |

`harness --help` lists the commands. `harness <command> --help` gives the options.
