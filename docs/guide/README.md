# Adoption guide

Status: Proposed
Owner: agent
Date: 2026-12-13

Use this guide to install the harness and give an agent its first task.
The harness supplies rules with IDs, checks, quality measures and continuous integration (CI).
It also supplies instructions for Claude Code and Codex.
For the reasons behind these choices, read [design.md](../design.md) and [rulings.md](../rulings.md).
The [quick start](../../README.md#quick-start) gives the shortest installation procedure.
To use only the instruction text, with no runner, see the [text-only start](text-only-start.md).

## Local work with existing checks

For a local folder without Git, first try the project command alone.
In a [small Python comparison](../research/measurement/results/2026-12-13-short-map.md), this approach used the fewest tokens.
The tasks already specified a regression test and required the project checks.

If agents need a checklist, use the [ten-line example](short-agent-map.txt) in a disposable copy.

1. Identify the project command. The example uses `make check`.
2. Run it on a healthy copy. Match the test IDs to the affected packages.
   If a package is missing, find its test command and run it too.
   For example, keep `make check` for formatting and use `make test` for tests.
3. Change one expected value. Run the command that covers that test.
   Require a nonzero exit and the full ID of the failed test.
4. Restore the original value. Run the same command and confirm the test passes.
   For shared code, repeat steps 3 and 4 for each affected package in turn.
5. For a folder with no instructions, copy the example to `AGENTS.md`.
   Use the command from step 1. List any separate test commands from step 2.
   Keep local rules and approvals.
   If the project has a rules file, replace `local rules` in line 1 of the copy
   with its name, or for a file in a subfolder its path from the project root,
   for example `Work here. Read the task and CONTRIBUTING.md.`
   In a [trial with one rules file](../research/measurement/results/2026-12-19-checklist-named-file.md),
   Claude Code read that file only when the text named it.
   Name each rules file, or name one file that gives the path of each other rules file.
   In a [trial with two rules files](../research/measurement/results/2026-12-19-checklist-two-rules-files.md),
   each answer followed the two rules with each file named (60 of 60).
   With only one named in place of `local rules`, and no file that names the other, no answer followed the rule in the other file (0 of 120).
   In Codex, with `local rules` unchanged, 29 of 40 answers followed the two rules;
   with one name, 0 of 40 followed the other rule.
   In a [trial with a rules file in a subfolder](../research/measurement/results/2026-12-20-checklist-subfolder-rules-file.md),
   Claude Code followed the rule in that file in 24 of 24 answers with the path `docs/notes.md` and in 2 of 24 with the bare name `notes.md`.
   With only `CONTRIBUTING.md` named in line 1 and one line in it that gives that path, each answer in the two clients followed the two rules (48 of 48).
   This was tested with one such line, "- More rules are in docs/notes.md.", as the last line of a short file. The second file named no further file.
6. In the disposable copy, add a unique label to `AGENTS.md`. Start each client
   in that folder. Ask for the label without tools. If Claude Code misses it,
   add `@AGENTS.md` on its own line in `CLAUDE.md`. Keep any existing notes.
   Start a fresh session and check again. Remove the label.

Reuse a test that exposes the failure. Run the project command after repair.
Check the test IDs. Run any affected tests it missed. If results are missing
or disputed, repeat the check in isolation. In a [local trial](../research/measurement/results/2026-12-15-local-checks.md),
this example reduced duplicate runs. The small repairs took longer overall.

If `make check` reports that `check` is up to date, a file with that name can prevent the tests from running.
For a command target in GNU Make, use [`.PHONY: check`](https://www.gnu.org/software/make/manual/html_node/Phony-Targets.html).
Repeat the test with the incorrect value.

The example installs no checks, permissions or merge controls. It gives no authority to publish or merge.
Keep the full controls in a managed project. Use the procedure below for team adoption.

## 1. What you get

| Part | Location | Who changes it |
| --- | --- | --- |
| Agent instructions | `AGENTS.md`, `CLAUDE.md` | The project maintains its text. The runner generates the managed block. |
| Standards with rule IDs | `docs/standards/agent-conduct.md`; the rest of `docs/standards/` with the opt-in `standards` pack; `docs/standards/<pack>/` | The template and packs supply them. The project keeps local edits. |
| Skills and subagents | `.agents/skills/`, `.agents/agents/` | The template supplies them. Links in `.claude/` point to them. |
| Instructions for specific paths | `.claude/rules/` and nested `AGENTS.md` files | The template and packs |
| Gate runner | The `harness` binary | The template repository only (design D-7) |
| Checks, quality measures and tool versions | `harness/gates.toml`, `harness/quality.toml`, `harness/tools.toml` | The project starts with values from the packs. |
| Autonomy policy | `harness/policy.toml` | The owner (T3) |
| Agent settings, Git hooks, CODEOWNERS and CI | Files that `harness sync` writes | Change the source settings. Run `harness sync`. |
| Installation record | `harness/harness.lock` | The `init` and `upgrade` commands |

The lock assigns each file to a class. A **template** or **pack** file starts as a copy from that source.
For a **merged** file, the runner combines project text with the supplied lines.
The runner checks **generated** files against the output of `harness sync`.
The project owns **local** files. An upgrade keeps them.

### Find a rule or measure offline

A new project gets only `agent-conduct.md` of the standards (R-342). To add the other rule files, run `harness upgrade --packs standards`, or name the pack at install: `harness init --packs <language packs>,standards`.
A project installed before the move keeps them: its upgrade adds the pack.
The same holds for the docs scaffolding (R-343): a new project gets `docs/owner-queue.md` and no other doc template. Add the doc index, ADR and plan templates, runbooks, product pages, `ARCHITECTURE.md`, `SECURITY.md` and `THREATS.md` with `harness upgrade --packs docs`. Upgrade a project made before the move with a runner that has R-343: the runner before it gives the moved local files class `pack` and replaces a `SECURITY.md` or other local file that the project had before `init`.

1. In a trusted template clone, run `template=$PWD`.
2. In the installed project root, run `python3 -B "$template/tools/read_standard.py" docs/standards TEST-04 QM-41`.
   Expect `### TEST-04 Production code never knows it is under test` and a `Planned measure` for `QM-41`.
3. Open the listed files at the line numbers. Read the surrounding text for exceptions and pack requirements.

The optional tool reads local Markdown files in the template format. It skips symbolic links.
Use exact IDs, including suffixes such as `QM-40.approved`. A parent ID does not select its parts.
For a measure, read the `Section notes` with the row. The line number identifies the start of each group.
The tool shows notes under the same heading once. It can omit other sections and lists for other IDs.
A retired section can supply history only. Exit 0 means each ID has a definition. It gives no evidence that a check runs.
Exit 1 means at least one definition is missing. Exit 2 indicates invalid input or a read error.

## 2. Install the runner

Follow the [runner installation steps](../../README.md#1-install-the-runner-once-per-machine).
If the binary paths differ, check the order of the folders on PATH.

If Cargo reports an old compiler, run `rustup show active-toolchain` in the clone's `runner/` folder.
The `--path` option alone does not select the toolchain.
Compare the result with [rust-toolchain.toml](../../runner/rust-toolchain.toml).
Check for [rustup overrides](https://rust-lang.github.io/rustup/overrides.html), including `RUSTUP_TOOLCHAIN`.

Outside a harness project, `harness doctor` reports the runner version and Git availability.
Repeat the command in the project after installation. It checks the toolchain, tool versions and Git hooks.
A missing tool can block setup. The message `git hooks: off` alone does not cause a failure.

Use `harness sync --check` to check generated files.
For an installed runner, `verify --ci` checks the version against the trusted `[project] runner_version` pin when present (R-81).

By default, CI clones `[harness] template_repo` and installs the runner at `[harness] runner_rev` (R-94).
For a [required binary](ci-tools.md#require-a-verified-runner), clear `[ci] install_harness`. Otherwise, a custom install takes precedence.
The `init` command uses the template clone to set these values.
Check for a warning if the remote lacks the commit.
An empty revision selects the tag `v<runner_version>`. A tag can move.
If CI has no installation source, the install step fails and gives the fix.

## 3. Start a project

### Compare project permissions before adoption

1. Set `original` to the unchanged project root. Set `candidate` to a separate private copy.
2. Install or upgrade in the copy. Keep both `.claude/settings.json` files stable. Keep logs private.
3. Run this command from the trusted template clone with Python 3.11 or later on macOS or Linux.

```sh
python3 -B tools/compare_permissions.py "$original" "$candidate"
```

| Exit | Result | Action |
| --- | --- | --- |
| 0 | `project settings match` after JSON parsing | Check actual agent behavior separately. |
| 1 | Settings differ | Inspect the listed positions privately. Resolve team rules with the owner before adoption. |
| 2 | Comparison unavailable | Check inputs, permissions and the 1 MiB file limit. |

Each count includes all occurrences. The report lists the first five positions, starting at one.
Use the original for removals and the candidate for additions, changes in retained order and new overlaps.
The reader compares exact strings. The [runner model](../../runner/src/policy/claude.rs) checks denials first.
Check hooks, broad grants and local overrides separately. Repeat after sync and upgrade.
Keep team restrictions in shared configuration.

### Check existing settings before installation

If the project has a `harness/` folder, look for `gates.toml`, `quality.toml` and `tools.toml`.
The runner keeps these files. It can write the lock and change permissions before it reports a tool error.
An upgrade preview can say `up to date` with invalid settings.

For an optional local check on macOS or Linux, start in the project root.
Use a trusted clone at the revision you plan to install.
Set `runner` to the absolute path of the binary you checked in section 2.
With Python 3.11 or later, include `--step-settings` to compare the retained steps with the tool pins.
You can combine this option with `--unit-paths`. For an earlier Python version, use the basic check without options for steps, units or packs.
The basic check reads each file separately. It can miss a step that names an unknown tool.

```sh
template=~/src/agent-harness-template
runner=~/.cargo/bin/harness
python3 -I -B "$template/tools/check_existing.py" --runner "$runner" --step-settings "$PWD"
```

If you omit `--runner`, the [check](../../tools/check_existing.py) uses `runner/target/debug/harness` in the clone.
It copies each of the three files separately into a private temporary folder.
It does not run project commands. Keep the inputs stable. Do not supply files that contain secrets.

- Exit 0 means the runner parsed the listed files or found none in scope.
  Check the list against the project. Test the complete installation in a disposable copy.
- Exit 1 identifies a file the runner rejected. The line can identify the step that contains the error.
  Compare that section with the runner's requirements. Queue only new T3 decisions.
- Exit 2 means the trial could not confirm the result. Follow the help line.
  Use regular files of at most 1 MiB each. Review larger files separately.

With `--step-settings`, exit 1 can also indicate a conflict with this template's [step rules](../../packs/standards/docs/harness.md#5-harnessgatestoml).
Count all steps from 1 within each tier, including built-in checks.
For example, this result identifies a missing tool row for the first `[[scheduled]]` step.

```text
tier `scheduled` step `1` (settings-pin)
```

The report gives at most five positions per problem and the total for that problem.

| Result | Action |
| --- | --- |
| `settings-pin` | Compare the step's `tool` with the keys under `[tool]` in `tools.toml`. |
| `settings-ci-only` | Check that a step with a CI-only tool has `defer_to_ci = true`. |
| `settings-step-timeout` | Review each `timeout_s` above 3,600 seconds with the owner. |
| `settings-tool-keys` | Review the top-level keys outside `[tool]` with the owner. |

If a file is absent, exit 0 can include `tool comparison unavailable`.
Repeat the comparison in the disposable copy after installation. An upgrade preview can miss a conflict.
If Python cannot parse a file that the runner accepts, the check returns 2.
Resolve each conflict before installation in the working project. Repeat the check after each repair.

The check stops if a runner command exceeds 10 seconds or sends more than 4,096 bytes to standard error.
The check cannot prove that the settings work together, that a tool exists or that the project passes its checks.

### Preview a folder installation

Use Python 3.11 or later. Give the same pack list that you plan to use with `init --layout folder`.
For example, to check a folder with Go and Python, run this command from the project root.

```sh
python3 -I -B "$template/tools/check_existing.py" --runner "$runner" --preview-packs go,python "$PWD"
```

The runner generates settings in a private temporary folder. The preview keeps each local settings file in full.
If `gates.toml` is missing, the preview uses empty files to represent pack markers.
For the Python pack, it also checks which units contain Python code.
It records the presence of code with an empty file. It does not read the source or manifest contents.
The marker and Python scans each have a limit of 100,000 entries. The marker limit is 4,096.
If a scan stops, check the installation in a private disposable copy.
It uses generated files only for missing files. It includes the checks from `--step-settings`.
Check each `preview supplies` line. The command leaves the project unchanged.

The preview also compares tools that have the same key in both files.
For example, if the first local tool has a different version, expect this line.

```text
tool row `1` differs in `version` (settings-override)
```

Count from 1 in the order of the local keys under `[tool]`.
The report shows up to five rows and the total with differences.
An override alone keeps exit 0. Check whether each difference is intentional.
A missing tool reference or a CI-only conflict gives exit 1. An incomplete preview gives exit 2.

This preview checks settings for explicit packs. It cannot confirm unit placement or predict the result of `upgrade --packs`.
For an upgrade, use a disposable copy. Repeat the check after you add the pack.
The upgrade can add steps that use a local tool. Test those steps with the installed version.

### Check unit paths before installation

1. For a new monorepo, use Python 3.11 or later. Set the paths as above.
2. Run the command from the project root.

```sh
python3 -I -B "$template/tools/check_existing.py" --runner "$runner" --unit-paths "$PWD"
```

3. Compare the unit count with the expected layout. For one unit at `apps/cart`, expect this line.

```text
checked 1 unit for unquoted spaces and tabs in CI folder changes
```

The separate trial puts empty files at the pack marker paths in a temporary folder.
It lets `init` select the units. It reads the generated setup without running it.
It does not read the contents of the markers or print the unit names.

- Exit 0 means the checks found no listed problem. Check the unit count. A root pack can hide nested markers.
- Exit 1 can also mean that a generated step ID failed or that a CI folder change uses an unquoted space or tab.
  For `settings-unit-name`, check the unit names against the step ID rules.
  For `settings-unit-path`, find the numbered `[[unit]]` in a disposable install. Start at 1 in `harness/project.toml`.
  Check the matching `cd` in both CI jobs. Resolve the path with the owner before you use the workflow.
- Exit 2 means the check is incomplete. Use a stable copy without links. For a timeout, retry with a release build.
  For `settings-unit-copy`, use a system that preserves the case of each folder name.
  Each scan allows 100,000 entries and 4,096 markers. The generated project file must fit in 1 MiB.

The trial checks the root and two folder levels. It checks the current packs' `cd` commands for spaces and tabs only.
It cannot validate shell syntax, existing project settings, explicit pack choices or upgrades.

### Install the files

Run `init` at the project root. Replace `my-login` with the GitHub login of the owner.
For a project without GitHub, omit `--owner my-login`.

```bash
harness init --from ~/src/agent-harness-template --name myproj --owner my-login
```

The runner detects packs from files such as `Cargo.toml`, `pyproject.toml`, `package.json` and `go.mod`.
To select packs, add an option such as `--packs rust,typescript`.

| Layout | Use it for | Options |
| --- | --- | --- |
| folder | A folder without Git | `--layout folder --vcs none` |
| repo | One Git repository | Default |
| monorepo | One repository with several units | Use `--layout monorepo`. Add `[[unit]]` rows to `harness/project.toml`. |
| multi-repo | A folder of repositories | Use `--layout multi-repo` at the root. Run `init` in each repository without a harness. |

**Check the default branch before the first merge.** In Git, `init` uses the current branch name.
If that name is unavailable, it uses `main`. On a work branch, this can give CI the wrong target.
Check `[workspace] default_branch` in `harness/project.toml` and `[repo] default_branch` in `harness/gates.toml`.
The owner can correct both files before the first merge.

Read the installation report. Resolve conflicts as described in section 3.1.
If you keep a local installation guide, merge the links to the core files into that guide.
Then run these commands.

```bash
harness sync
harness sync --check
harness tools install
harness doctor
harness check-harness
harness verify fast
harness verify full
```

Look for `doctor: ok`, `harness: ok` and `0 failed, 0 unknown` in each gate summary.
The fast and full tiers select separate lists of steps. Both include common harness checks.
A full run alone does not cover every fast step.
Check the rows for steps that did not run.
Check the [core instructions](../../packs/docs/project/docs/runbooks/install-harness.md#core-instructions).

If the fast step timeouts total more than 480 seconds, `init` prints a warning.
A fast run with a planned budget above that deadline also reports the budget.
A step still running at the deadline fails.

### 3.1 A project with its own files

Compare the report with the files you had before installation.

| Existing file | What `init` does | What to check |
| --- | --- | --- |
| `CLAUDE.md` | Adds `@AGENTS.md` at the top. | Remove lines that duplicate `AGENTS.md`. Stay within `[agents] max_lines`. |
| `AGENTS.md` | Adds the managed block and missing sections. Renames duplicate headings. Lists project sections under `[agents] sections`. | Remove duplicate lines. Stay within `[agents] max_lines`. |
| One file with a link under the other name | Keeps the text in `AGENTS.md`. Makes `CLAUDE.md` import it. | Check the import. |
| `.codex/config.toml` | Keeps existing top-level values and adds missing policy settings. | Check each reported difference. A project value can give more or less access. |
| `.claude/settings.json` | Keeps existing deny rules in `[agents] own_deny` in `harness/project.toml`. Replaces other permission rules from the policy. | Compare [project permissions](#compare-project-permissions-before-adoption). Check the retained hooks. |
| CI workflow with the same name | Keeps the workflow and writes a `.harness-new` copy. | Rename the original. Run `harness sync`. Compare the files before you remove the copy. |
| `pre-commit` or `commit-msg` in `.githooks/` | Keeps the hook and writes a `.harness-new` copy. | Preserve existing behavior before you install the new hook. The owner can instead remove its name from `[git] hooks` before the first merge. Remove the spare copy. |
| Active hooks in `.git/hooks` or another `core.hooksPath` | Keeps the Git setting. | Call the harness from those hooks or let the owner switch the hook folder. |

Invalid JSON in agent settings can stop `init` before it writes files.
An error in `harness/tools.toml` can occur after it writes the lock. Check the files even if the command fails.
After a later failure, look for `harness/harness.lock`.
If the file is absent, correct the cause and repeat `init`.
If the file exists, correct the reported hook or tool error. Use `harness sync --check` and `harness doctor`.
An unresolved workflow or hook conflict fails `generated-drift`.

The command `harness tools install` installs pinned tools in `.harness/tools/bin/`.
The `install` field in `harness/tools.toml` selects `cargo`, `npm`, `pypi`, `go` or a binary download with a SHA-256 check.
Python tools use `uv` or `pipx`. Toolchain programs such as `go`, `gofmt` and `npm` have no separate pin.
To reuse verified executables on isolated CI workers, see [Rust and Go tool setup](ci-tools.md).

For an early result, install the tools for the fast tier.

```sh
harness tools install --tier fast
harness verify fast
```

For example, the Rust pack needs `cargo-nextest` for the fast tier.
The installer can defer `cargo-deny`, `cargo-llvm-cov` and `lychee`.
Keep the default Cargo settings. The first build can take several minutes.
For the next edit, repeat only the affected step first. Run the complete fast tier before handover.

Run `harness tools install` before you use `harness doctor` or run all tiers.
Otherwise, the doctor command can report missing tools.
See [tool selection](../packs.md#tool-selection) for custom steps and linked worktrees.

### 3.2 Python tools

**If `py-test` passes but `py-types` cannot import `pytest`**, examine the Python environments.
The fallback tools have separate environments. The test runner can find a module that the type checker cannot find.

1. Check the [tool selection rules](../packs.md#tool-selection) for the affected unit.
2. Use the project setup command to install its approved test and type tools together in the project environment.
   Check the [target environment](https://docs.astral.sh/uv/concepts/projects/config/#project-environment-path) first.
   Synchronization can remove packages. Stop if the target is shared or outside the project.
   Use `uv sync --locked` only if the existing lock includes both tools in the default groups.
3. Confirm that `.venv` contains both mypy and pytest. Keep the environment out of Git.
4. Run `harness verify fast`. Confirm that both steps ran and passed. Investigate any skipped step.

#### Tests for a shared Python change

If workers can reuse code, use the [private cache procedure](../../template/.agents/skills/ship-a-change/SKILL.md#check-restored-python-inputs) for all affected tests.
Also use it after a restore, rapid edits or a native rebuild.
This includes missing tests in step 3. The ordinary command below can reuse old bytecode.
If the project installs a wheel, compare it with the intended build. Two builds can have the same version.
See the [Python cache trial](../plans/active/production-readiness.md#can-python-run-old-code-after-a-fast-edit).

A [worker trial](../plans/active/production-readiness.md#can-a-complete-test-report-hide-an-old-worker) found all test IDs even when one worker used an old build.
Match each result to the test group, worker and code in memory.
For example, compare a build ID from the running extension with the expected ID.
A new process ID alone cannot confirm the build. A fork can inherit the old code.
If the build is uncertain, repeat the group with a fresh interpreter in a private environment.
Leave shared workers running.

The [Python trial](../research/measurement/results/2026-12-13-shared-python.md#can-the-fast-check-miss-a-consumer) shows how `py-test` can pass when pytest omits a package.
Two packages can also have tests with the same name.

1. Identify the affected packages, including packages that use the changed code indirectly.
2. Compare the expected tests with the results for this run. Include the file path in each test ID.
3. If a result is missing, use the test command for that package.
   For pytest in a local `.venv`, set `test_id` to the full ID, for example `consumer/test_consumer.py::test_quantity`.
   Use the folder where the project runs pytest. Make the path in the ID relative to that folder.
   Only use this command if the cache is reliable.

```sh
.venv/bin/python -m pytest -v "$test_id"
```

4. Find that ID and its result. Only `PASSED` confirms a pass. Report each missing or skipped test.
5. Examine the project settings, including `testpaths`. After repair, repeat the affected tests and `harness verify fast`.
   Confirm that the expected tests ran and passed in each package.

### 3.3 Verification history

**With Git**, local verification uses `origin/HEAD` when available.
Otherwise it uses the default branch in the project file or the gates file.
If that fallback points to the current branch, the runner treats this as a first run.
A missing merge base can also cause a local first run.
The runner compares with an empty tree and uses the branch steps.
Checks that need history show `SKIP` with a reason.

**Without Git**, edit in place. Each tier compares files with its own last successful complete run.
Failure or a run with `--step` leaves that snapshot in place. The workspace uses the same history for each child.
The first run of each tier after the change from shared history sees all current files.
In a core project, the fast tier skips `commits` with `no VCS`.
The local full tier defers `protected-diff` to CI. Neither result proves that the check passed.
See [layouts.md](../../packs/docs/project/docs/layouts.md) for workspace checks.

## 4. How agents work in the project

1. Read the root and nearest `AGENTS.md` and the active plan or issue. Check the project and policy settings.
2. Reuse the worktree for this change. For a new one, run `harness workon feat/<name>`.
   At a multi-repo root, use `harness workon <repo> feat/<name>`. Without Git, work in place.
3. For a bug or behavior change, reproduce the failure. Use `write-test` for missing coverage.
   If a test already fails for the right reason, fix the code. For a missing input, prefer a row in an existing case table.
4. Repeat the focused check and examine a nearby valid case. For a refactor, compare existing results.
   For a prose change, check the text and links. Keep required checks for every change.
5. After a timeout or cancellation, use the [interruption procedure](../../template/.agents/skills/ship-a-change/SKILL.md#after-an-interruption) before a retry.
   For tests, [separate the reports](../../template/.agents/skills/ship-a-change/SKILL.md#check-test-reports) before each attempt.
   For example, collect `retry/unit.xml` alone. A pattern such as `*/unit.xml` can include the first result.
   See the [JUnit trial](../plans/active/production-readiness.md#can-a-retry-use-another-attempts-report).
   For a failed step, run `harness verify <tier> --step <id>`. Run `harness verify fast` before handover.
   If no unit changed, try `--all-units`. A [path filter](../plans/active/production-readiness.md#can-a-stopped-verifier-change-a-later-result) can still skip the test. Confirm each affected result.
   The installed pre-commit hook runs `harness verify fast --staged --pre-commit`: the in-process checks except `commits` (it judges commits that exist, so a fix to an earlier message is not blocked) and the format step. Tests and lint run in `harness verify fast` and CI.
   An upgraded project adds `pre_commit = true` to its format step in `harness/gates.toml`; without it the hook runs only the built-in checks.
6. In Git, use a Conventional Commits header. If `[commits] harness_change_globs` lists paths, add a `Harness-change:` trailer to a commit that changes one; a new project lists none (R-344).
7. On GitHub, push your branch and open a pull request. Use `review-change` for independent review in all layouts.
8. At T2, merge only when CI `required` passes and the independent review has no open blocker.

Check the tier before you act. An architecture decision record (ADR) documents a design decision.

| Tier | Examples | Who acts |
| --- | --- | --- |
| T0 | Read files, run tests, use scratch files | Agent |
| T1 | Edit, branch, commit | Agent |
| T2 | Push own branch, open a pull request, merge after checks and review | Agent |
| T3 | Change a threshold. Approve a new dependency or accept an ADR. | Owner, in one group of decisions |
| T4 | Publish, tag, release, change forge settings, handle secrets or money | Owner only |

For T0 to T2, proceed independently. Use decisions in approved plans and accepted ADRs.
Include protected changes in PR review. Check project rules before merge.
An agent must never approve a pull request.

For each new T3 decision, use the [owner queue](../../template/docs/owner-queue.md#how-to-add-an-item).
Give the choice, cost and work it blocks.
Continue independent work. Check `docs/owner-queue.md` on other active branches too.
The queue commands read the current page. Two branches can use the same ID.
Only when pending decisions block all remaining work, use `harness owner-queue ask` to prepare one question.
If no person can answer, deny actions that need a reply. Record the stop with `harness blocked "<reason>"`.

**Local permissions.** The harness installs no agent hooks (R-92 and R-93). It keeps the project's own hooks.
The command `harness sync` translates `harness/policy.toml` into settings for each agent.
The template sets `unmatched = "allow"` for shell commands in Claude Code.
The template leaves Git commands to the user and branch rules to the forge. Other deny rules still apply. They match the first words of a command.
A later flag or wrapper can escape a match.

A new project runs the shell commands of Claude Code in its sandbox (R-384).
A sandboxed command writes only in the project and a temporary folder. It cannot stop a program outside.
Claude can run a command again outside the sandbox. `gh` always runs outside.
To change this, edit the `sandbox` block in `.claude/settings.json`. `harness sync` keeps your block.
For a dev server on macOS, add `"network": {"allowLocalBinding": true}` to the block.
Other tools can still ask for permission.

An upgrade keeps the project's policy. Before the owner switches from `"ask"` to `"allow"`, check the missing deny rules in the upgrade report.
Copy the relevant patterns from the template. After the owner changes the setting, run `harness sync`.

**CI and review.** Local permissions, Git hooks and the ledger can catch mistakes.
A local writer can bypass these checks or replace their records.
CI and code owner review depend on the forge settings in section 5.

- With an installed runner, CI uses the pinned binary and the default branch definitions for core checks (R-28).
- With a local runner crate, the branch build can start a separate build at the merge base.
  That build covers the configured `commits`, `test-integrity` and `protected-diff` steps.
  The branch pass handles `test-lists`. Review changes to the runner itself.
  For a clean build comparison, keep separate Cargo target and build folders for each checkout.
  A fixed `build.build-dir` in `$CARGO_HOME/config.toml` can put intermediate files in one folder.
  See the [two-build trial](../research/measurement/2026-12-13-ci-builds.md#controls-for-misleading-times).
- The protected path check uses the policy at the merge base. The default reports protected and core changes for review.
  The test list check reads `[[test_list]]` from the project file at the merge base.

**Settings that control CI.** When a trusted project file exists, `harness sync` reads these settings from the merge base (R-80).

| Section of `harness/project.toml` | Settings |
| --- | --- |
| `[ci]`, `[harness]`, `[forge]` | All keys. For CODEOWNERS, the renderer uses the branch value of `[harness] crate_dir`. |
| `[project]` | `runner`, `runner_version` |
| `[git]` | `hooks_path`, `hooks` |
| `[owner]` | `login`, `bot_login` |
| `[workspace]` | `default_branch` |
| `[agents]` | `own_deny`. A branch can add rules. |

A `held:` line means the runner used a setting from the trusted copy.
Expect this in the first pull request in section 5. After merge, check `origin/HEAD` and the merge base.
Compare them with the default branch on the forge. Run `harness sync` and review the workflow.
Use `harness sync --check --fail-held` to return 1 for held keys or file differences.
Plain `--check` returns 1 only for file differences. Neither check fetches remote changes.

**Proposed (R-333).** To change job setup in one pull request, the owner sets `[ci] one_pr_changes = true` once. That pull request changes no generated file, since the switch renders nothing, so it needs no second one.
After that merges, a branch's `[ci]` setup, tool, schedule, cache, job and review-trigger keys render the workflow in the same pull request. `sync` writes the workflow and `generated-drift` passes, so the default branch stays green.
The runner install and pin keys, `rust_toolchain` and the switch itself stay held. The workflow change is a core change, so review it as one.

### Stage a CI change

**Proposed (R-262).** Keep the default branch in sync during a runner or setup change.
Both runners must support `[next_ci]` and match `[project] runner_version` if set.
For an older runner, check the [binary upgrade procedure](#upgrade-an-older-binary).
For a version change, use the [standard procedure](#5-the-owners-job).
Use Git, the installed `harness` and the default installer.

| PR | Change in `harness/project.toml` | Check |
| --- | --- | --- |
| 1 | Add `[next_ci]`. Leave active settings and workflows unchanged. | Review every proposed value. Run `harness sync --check --fail-held`. |
| 2 | Move the merged proposal to the sections below on a fresh branch. Remove `[next_ci]`. | Run [`harness sync --pinned`](#regenerate-with-the-pinned-runner) with the target runner. Commit the settings, workflows and lock together. |

Expect `sync: <count> generated files up to date` in both PRs.
Put the full lowercase commit ID in `[next_ci] runner_rev`. Move it to `[harness]` in PR 2.
The optional keys below move to `[ci]`. Omit a key to keep its active value.

| Key | Value |
| --- | --- |
| `runner_fingerprint` | Use a new [fingerprint](ci-tools.md) when a pinned binary changes revision. |
| `runner_archive` | Use the archive pin for that binary. |
| `require_runner_binary` | Keep both binaries available until queued jobs finish. |
| `rust_on_runner_miss` | [Delay Rust setup](ci-tools.md#delay-rust-setup) if both runners support this key. |
| `setup` | Supply the complete ordered list of shared commands. |
| `setup_fast`, `setup_full` | Supply extra commands for the named job. Both runners must support [job setup](ci-tools.md#select-setup-and-tools-by-job). |
| `tool_install` | Use `"shared"` for regular pins or `"tier"` for [tier selection](../packs.md#tool-selection). |

Run required CI and obtain an independent review for each PR. Verify each merge.
To cancel before activation, remove only the proposal. To roll back after activation, stage the old values.
Use an explicit default such as `false` when you need to restore a previously omitted switch.
If the proposal changes, update the activation branch and check it again.

### Upgrade an older binary

**Proposed (R-284).** Use this once if the installed runner rejects `[next_ci]`.
The old runner must accept the policy table below. The target must support R-284.
Keep the same runner version and default installer. Prepare [verified binaries](ci-tools.md#reuse-the-installed-runner) for both revisions.

1. In PR 1, add only `[core.runner_upgrade]` to `harness/policy.toml`. Use the fields below.
   Review the values. The old runner ignores them. Check `harness sync --check --fail-held` and `harness verify fast`.
2. After merge, start a fresh branch. Remove that table. Apply its values to `harness/project.toml`.
3. With the target binary, run `harness sync --pinned`, then `harness sync --check --fail-held`.
   Check the workflows, lock and both verification tiers. Commit all changes together in PR 2.
4. Require independent review and green required CI for each PR. Verify both merges.
   To cancel before activation, remove just the proposal. For later upgrades, use [staged CI settings](#stage-a-ci-change).

| Policy field | Value | PR 2 destination |
| --- | --- | --- |
| `from` | Exact active runner commit | Remove |
| `runner_rev` | Full lowercase target commit | `[harness]` |
| `runner_fingerprint` | New binary fingerprint | `[ci]` |
| `runner_archive` | New archive pin with a different digest | `[ci]` |
| `rust_on_runner_miss` | Optional boolean | `[ci]` |

Keep every other trusted setting unchanged. Do not mix the two proposal formats.
If the old runner rejects the policy table, use the [standard procedure](#5-the-owners-job).

### Regenerate with the pinned runner

**Proposed (R-260).** Use `harness sync --pinned` for the second PR when the project pins a runner commit.
Use a clean checkout with one writer. Update the branch after the settings merge.
The command uses the same trusted settings as ordinary sync. It does not fetch or install a runner.

| Condition | Result |
| --- | --- |
| A setting is held | Stop before writing. Check the merge base. |
| Missing or invalid `runner_rev`, unknown build or different commit | Stop before writing. Check `harness --version` and the trusted pin. |
| Sync would keep a different file as the project's own | Stop before writing. Resolve the file first. |
| Checks pass | Write the files and run the equivalent of `sync --check --fail-held`. |

A failed precondition returns 1. Configuration or I/O errors can stop the command separately.
A write error or failed final check can leave changes. Inspect the diff before retrying.
The build revision excludes local edits. Verify the binary separately.
For an older runner, check the exact revision first, then run plain sync and the file check.

### Run the required job on a separate worker

**Proposed.** First measure the wait from the end of both checks to the start of the required job.
If the wait is long, test spare capacity. Keep the same build workers.

1. Upgrade the runner first. Versions before 0.2.0 reject `required_runner`.
2. Confirm that an available worker matches **all** the labels. Its default shell must support
   `test "$RESULTS" = "success success"`. Check custom labels in the actionlint configuration too.
3. Use the two pull requests in section 5. For example, add `required_runner = ["ubuntu-latest"]` under `[forge]`
   only if the project can use that worker. Use literal labels without outer spaces.
4. After sync, check the workflow and its hash. Only the required job's `runs-on` line must change in CI.
   Compare the wait, total run time and cost.

To restore `ci_runner`, remove the key with the same procedure.
Keep the selected worker available until rollback finishes. The first rollback PR still needs it.
If the job stays queued, restore a matching worker before retrying.

### Report one Git check

Use the [reader](../../tools/report_gate.py) in a trusted template clone on macOS or Linux.
Start in the project root. Use Python 3.11 or later. Give the expected tier and full commit ID.
Set `run_folder` to the folder from the original command. A later retry can check different steps.

```sh
template=~/src/agent-harness-template
python3 -B "$template/tools/report_gate.py" fast "$(git rev-parse HEAD)" "$run_folder"
```

The first line gives the recorded gate exit. The next lines separate PASS from REPORT in the printed count.
Give the original command with this report. Review the reasons and each skipped or deferred step.
If the report gives a line index, read that item in the JSON array privately. The first index is zero.

- Exit 0 means the reader found PASS rows and no issue that requires extra inspection. Check findings even on PASS rows.
- Exit 1 calls for inspection. Look for failure, uncertainty, a changed gate, an advisory exception or no PASS rows.
- Exit 2 means the reader could not use this record. Check the original file and scope.

The reader expects a regular UTF-8 `gate.json` of at most 8 MiB in a timestamped run folder.
Keep the folder name and any numeric suffix when you copy a record.
Use step and unit IDs with ASCII letters, digits, dots, underscores or hyphens. The reader accepts `step@unit`.
Use the [delivery procedure](../../template/.agents/skills/ship-a-change/SKILL.md#reporting) for other formats and scopes.
This local summary cannot authenticate a record, confirm the last command or prove CI coverage.

## 5. The owner's job

After `harness sync`, check the configured job name on a PR.
GitHub can [accept a skipped job](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-jobs-with-conditions).
Submitted review comments use separate job names and a separate concurrency group.
If verification failed, rerun verification. A comment cannot supply the result.

For a GitHub project, complete these steps after `init`.

1. Use the project merge process to put the installation or at least CODEOWNERS on the default branch.
   The runner needs a code owner for each path before it can count an approval (R-29).
2. Protect the default branch. Require the `required` status check and a pull request with code owner review.
   Dismiss stale approvals after a new push.
3. Check Git hooks in each clone. Git uses one hook folder.
   At a checkout root, a person who runs `init` without other active hooks sets `core.hooksPath` to `.githooks`.
   For a new project inside another repository, run `git init` in the project folder before you set hooks.
   With `--vcs git` before `git init`, the project uses its own settings and leaves the parent hooks unchanged.
   If Git cannot confirm the checkout root for an existing `.git` entry, check `git status` and finish Git setup.
   An agent gets the command for the owner to run (R-9).
   If the project has other hooks, follow section 3.1 before you change the setting.

```bash
git config core.hooksPath .githooks
```

The template repository chose to require only the `required` check (R-88).
A pull request can change its own workflow and make that check pass without `protected-diff`.
A separate code owner review protects against this case. An owner cannot review a pull request under the same account.

**Review a protected change.** The default reports changed paths. The forge enforces its own rules.
For an accepted ADR or a project with strict path checks, a code owner must review the current head.
The runner ignores comments and statuses.

**Upgrade an existing project.** Keep project rules unless the owner requested the new defaults.
Follow the current merge process while the old runner or stages still apply.

1. Compare the project policy with the new template. Keep custom restrictions and secret rules.
   To adopt the defaults, remove the template's Git denials, `skip-hooks`, `gh-owner-approval` and `harness-judges`.
   Keep the Git allow rule. Review `[agents] own_deny` separately.
2. Copy the report rows for `QM-108.unapproved` and `QM-108.core` from the core pack. Keep `QM-108` as a gate.
3. After the new runner and settings take effect, review and remove the old generated owner-approval workflow.
   Preserve any project-specific work. Sync reports a remaining file and leaves it intact.
4. Run `harness sync`. Check the generated permissions, workflow and CODEOWNERS diff before merge.

**Other decisions.** Answer pending T3 items together. Accept or reject plans and ADRs.
Review the project's rulings. Only the owner performs T4 actions.

**Changes to settings in section 4.** Use two pull requests.

1. Review and merge the change to the trusted setting.
2. Update the branch from the default branch. [Use the pinned runner](#regenerate-with-the-pinned-runner) or run `harness sync` for an unpinned project.
3. Review and merge the generated CI, CODEOWNERS or hook changes next.

Between the merges, `generated-drift` can fail on branches from the new default branch.
For supported runners, [stage a CI change](#stage-a-ci-change) to avoid this gap.

**Without Git**, review the policy, gates and quality files.
Run `harness trust` at a terminal to pin their digests in your configuration folder (R-31).
While the files match, verification reports `no VCS, policy pinned`.
Without a matching pin, the result is advisory. Pinning cannot supply Git history.

### Inspect GitHub merge settings

Use this optional report before a team trial on GitHub.com. It changes no settings.
Use a trusted copy of this template repository on macOS or Linux.
Use Python 3.11 or later and [GitHub CLI](https://cli.github.com/manual/gh_api) with read access.

1. Set `repository` to the exact `OWNER/REPO` name. Set `branch` to its default branch.
   Use a branch name that starts with an ASCII letter, digit or underscore.
   Other permitted characters include a slash, period and hyphen. The limit is 255 characters.
2. Set `tip` to the full lowercase commit ID you expect on that branch.
3. From the template root, run the [report](../../tools/probe_protection.py).

   ```sh
   python3 -B tools/probe_protection.py "$repository" "$branch" "$tip"
   ```

4. Compare the first three settings with step 2 of section 5.
   For each observed setting, the line names the source, such as `required check: classic`.
   [Active rulesets](https://docs.github.com/en/rest/repos/rules#get-rules-for-a-branch) can add requirements to classic branch protection.
   The report shows strict status checks and the classic `isAdminEnforced` flag separately.

| Exit | Meaning | Next action |
| --- | --- | --- |
| 0 | The responses show all three settings. | Verify actual enforcement in the team trial. |
| 1 | At least one setting is missing. | Show the gaps to the owner. |
| 2 | Evidence is incomplete. | Follow the help line. Confirm the target and access before another attempt. |

If GitHub returns no classic rule, only positive results from rulesets count. Other settings remain unknown.
The report compares two reads of each source. A change in the response order can also give exit 2.
Matching reads cannot exclude changes between them.
The command passes only the search path, home folder and GitHub CLI configuration and authentication variables.
It disables interactive prompts. If your connection requires other settings, inspect the controls directly on GitHub.

Before you rely on the controls, verify the check provider, owner coverage for workflow files and exceptions for specific accounts.
If the forge requires a review, confirm that a missing review stops the merge. The report gives no merge authority.

### Inspect a merged push

Use the same tools, repository and branch as above.

1. Set `pr` to the pull request number.
2. Set `merge` to the full merge commit ID from the [closed pull request](https://docs.github.com/en/rest/pulls/pulls#get-a-pull-request).
3. Find the push in the [list of rule suites](https://docs.github.com/en/rest/repos/rule-suites#list-repository-rule-suites).
   Match `ref`, `after_sha` and `pushed_at`. Set `suite` to its numeric `id`.
4. Run the report from the template root.

   ```sh
   python3 -B tools/probe_protection.py "$repository" "$branch" "$merge" --merged "$pr" "$suite"
   ```

5. Check the first line. Example for a pass on pull request 7 with suite 83 and ruleset 16.

   `PR 7, suite 83, push pass, ruleset 16, status rule pass`

| Exit | Observation | Next action |
| --- | --- | --- |
| 0 | The push and one active status rule passed. | Check job names, providers and approvals separately. |
| 1 | GitHub recorded a bypass. | Read the status result. Another rule can account for the bypass. Tell the owner. |
| 2 | Evidence is incomplete. | Check both records and access. Inspect ambiguous cases manually. |

The two records must agree on the repository, branch and commits before and after the push.
The tool accepts a push in the merge second or the preceding second. Other times need manual review.
It requires exactly one active ruleset status rule. This report covers one selected push.
It cannot prove that a later merge will stop.

## 6. The harness improves itself

Start with a short experiment. Record a prediction, a failure and the closest valid case.
Change one item and repeat the two checks. Look for an independent case that could disprove the result.
Use the [improvement procedure](../../packs/docs/project/docs/improve.md) for the evidence and decision.

```bash
harness ledger verify
harness improve --max 0
harness stats
```

The runner records verification results and blocked work in `.harness/ledger/`.
The hash chain and the anchor at `.harness/state/ledger-anchor` can reveal accidental changes.
A local writer can change both. The command `harness ledger add` accepts notes only.
The proposal command excludes notes from its evidence. A failed ledger check stops proposal creation.

**Run the analysis where the records exist.** Git ignores the local ledger.
A fresh CI checkout normally has none of the local records.
The generated scheduled job runs `harness improve` in its own checkout.
It can upload proposal files as an artifact. It changes no file on the default branch.
An empty result in CI gives no evidence about local failures.

Use `harness improve --max 0` for inspection. To write proposals, run `harness improve`.
The default limit is three per run. Use `--max N` to set the limit and `--since YYYY-MM-DD` to set the start date.
A linked worktree can write proposals in the main checkout.
The runner skips an existing proposal name in `docs/harness/proposals/`.
Each proposal covers one change. It gives evidence, a prediction and a check date 14 days after creation.

| Observation | Possible action |
| --- | --- |
| One failure | Fix the cause. The runner prints it without a proposal. |
| Same failure on one clean commit | Reproduce it in a clean checkout. |
| Two separate observations for one repository, class and rule or step ID | Confirm independent incidents before proposing a rule, gate, ratchet or fix. |
| At least ten clean executions and no other recorded outcome in the period | Propose a test with a planted fault. |
| An existing proposal for that test | Keep the test pending. A proposal gives no evidence that the check missed the fault. |

For a given cause, the runner counts each clean commit once. Without a clean commit, it counts each named session once.
It excludes attempts with neither identity. Compare the original logs to distinguish tasks within a session.
Legacy passes can include warnings. Use `--since YYYY-MM-DD` for a period with complete evidence after the upgrade.
Record the period before the comparison. Include every warning and failure in that period.

A proposal does not change policy. Include a planted violation and the closest valid input with each new check.
Start the check as a report. Use the normal review and approval process.

Keep one harness change open at a time in `docs/harness/in-flight.md`.
Give each entry `Status:` and `Branch:` lines.
An open entry stops new proposals. Only a person at a terminal outside an agent session can use `--force`.
The `in-flight` check reports conflicts with the merge base. It does not block a merge.
It is no default step (R-344): a project that keeps this file adds the step and its `QM-91.in-flight` row, as [improve.md](../../packs/docs/project/docs/improve.md#one-change-in-flight) shows.

Agents can propose changes to project settings, packs, skills, rules and documentation.
To propose a runner change, use `harness upstream <proposal> --to <template-dir>`.
It writes to `docs/harness/upstream/` there and never pushes.

**Read rates with care.** The command `harness stats` counts failures by class.
It reports questions and policy denials per session.
It estimates interventions per merged pull request from queue items and blocked records.
It counts each PR number once per repository in first-parent history.
It recognizes a final `(#N)` or a two-parent merge with the prefix `Merge pull request #N`.
Other formats can be absent. A local subject cannot establish the forge result.

Run `harness ledger verify` first. The statistics exclude notes. Events without a session contribute only to totals.
With a denominator below ten, a rate shows `not enough data`.
Compare the records with actual questions and pull requests before you draw conclusions.

## 7. Upgrade a project

1. Inspect the plan with `harness upgrade --from ~/src/agent-harness-template --check`.
   Exit 1 can mean that an upgrade is due. Read the notices even on exit 0.
   Check for new pack defaults even if the version stays the same.
   For `pending-copy`, review the existing proposal and move it aside. Then repeat the preview.
   Check the working tree after an error. Earlier steps can have changed files.
2. If the runner requests a new pin, merge that change first in a separate pull request.
   Update the work branch from the default branch. Repeat the preview.
3. Identify every missing target, including `add` paths and missing `update` paths such as `.gitignore`.
   Check the old lock, project history, planned moves and backups. In Git, always check the index, even for a new path.
   If the path is new to the project, check the template content.
4. Recover accidental deletions from the latest verified project copy. An upgrade cannot recover lost edits.
   Resolve intentional deletions separately before you proceed.
   If you cannot verify the missing content, stop the upgrade and report the gap.
5. Compare each restored file with its last verified project copy. Stop if the contents differ.
   Repeat the preview. Expect no `add` row for a restored path. Review any remaining updates.
6. Apply the reviewed plan with `harness upgrade --from ~/src/agent-harness-template`.
   Confirm that the result retains the local edits and includes only the planned changes.
7. Read the `held:` lines even on exit 0. Check the runner revision in CI after merge.
8. Compare the project’s `How to work` section with the [current map](../../template/AGENTS.md#how-to-work).
   Upgrade keeps the project text outside the managed block. If the old instructions still require
   a new test for every edit, adapt the [test selection steps](#4-how-agents-work-in-the-project).
   Retain stricter local requirements.

### Recover a missing working copy from the Git index

Use a checkout with no other writers. Stop on any command error. Follow the [autonomy tiers](../../template/docs/standards/agent-conduct.md#autonomy-tiers) for protected files.
For a staged deletion, use a verified earlier revision or backup. Without Git, use the project backup.

1. Set `file` to one missing regular file, such as `file=docs/product/vision.md`. Run this command at the project root.

```bash
git --literal-pathspecs ls-files --deleted -- "$file"
```

2. Check for one line with that exact path. Stop if the result differs.
   Read the [index entry](https://git-scm.com/docs/git-ls-files) for this file.

```bash
git --literal-pathspecs ls-files --stage -- "$file"
```

3. Save the single output line. Stop for multiple entries or an unexpected field.
   Expect mode `100644` or `100755`, an object ID, stage `0` and the exact path.
   Set `oid` to that full object ID. Read the [object size](https://git-scm.com/docs/git-cat-file) in bytes.

```bash
git cat-file -s "$oid"
```

4. Check for a positive size. Use a verified backup for an empty file.
   Verify the intended version and mode. Stop if a check fails or the path now exists.

```bash
git --literal-pathspecs checkout-index -- "$file"
```

5. Expect exit 0. If the command fails, keep both versions and inspect the cause. Never force the copy.
   Read the index entry again.

```bash
git --literal-pathspecs ls-files --stage -- "$file"
```

6. Compare the entire line with the saved line. Stop if the entry changed.
   Inspect the file type and permissions without following a symbolic link.

```bash
ls -ld -- "$file"
```

7. Expect `-` at the start of the line for a regular file.
   Check the fourth character. Expect `x` for mode `100755` and `-` for mode `100644`.
   Compare the file with the verified working copy. Stop if the type, permission or content differs.

The [index trial](../plans/active/production-readiness.md#can-the-index-change-during-recovery) found a wrong copy between two identical readings.
An edit that you never staged can be missing. The staged size can differ after [line ending conversion](https://git-scm.com/docs/gitattributes).

In the [recovery trial](../plans/active/production-readiness.md#can-an-upgrade-restore-the-wrong-content),
the copy stopped when another writer created the file. See [Git checkout-index](https://git-scm.com/docs/git-checkout-index).

### Review the upgrade results

The runner compares project files with the digests in `harness/harness.lock`.

- It updates unchanged template files. It keeps local files.
- If you edited a template file, the runner can write a new copy as `<file>.harness-new`.
  The preview reports copies beside files in the lock, even when the template is up to date.
  Merge the changes. Remove the extra file after you check the result.
- If the template drops a file, look for `leave-edited` and `leave-linked` in the preview.
  The project keeps edited files and the Markdown files that retained documents link to.
  The runner removes their entries from the lock. It removes unrelated, unchanged copies from disk.
  The [upgrade design](../design.md#d-3-upgrades-use-a-lock-file-not-copier) gives the scan limits.
- Check links in local notes. The normal links check can exclude research.
  For an earlier deletion, recover the missing file from project history.
  The original studies are in `docs/archive/background/` in the template repository.
- Migrations in `migrations/<version>.toml` can rename files or move keys.
  The runner rejects absolute paths, `..` components and folder links that leave the project.
- For a generated CI workflow or Git hook, the runner checks the digest of the last generated copy.
  It keeps a project edit and writes the generated copy beside it (R-82). It never writes through a link.

Use the `upgrade-harness` skill to resolve differences.
Run `harness sync --check` and both gate tiers. Follow the tier and review rules in section 4.
The CI upgrade check reports differences from the configured template revision.

## 8. Customize

| Need | Action |
| --- | --- |
| New program step | Add a `[[fast]]` or `[[full]]` row in `harness/gates.toml`. Set `parser` and `measure`. Add a row in `harness/quality.toml`. Parser examples include `exit-code`, `junit`, `sarif`, `lines` and `test-output`. |
| Linux-only code | Add a `[[full]]` step with `dir` set to the unit folder and `defer_to_ci = true`. A local run shows DEFER and the CI `full` job runs the step. Limits: a Linux computer also gets no local run, and a `{packages}` step still runs that unit locally. |
| Add a pack | Use `harness upgrade --from <template> --packs python`. See [packs.md](../packs.md#add-a-pack-later). |
| New language | Write `packs/<name>/pack.toml` as described in [packs.md](../packs.md). Propose it upstream. |
| New rule | Use the next free ID in the applicable `docs/standards/` file. Add a `Checked by` line. |
| Change a limit | Get an owner decision on the ADR (T3). After acceptance, update the enforcing check or tool setting, its QM row and `harness/quality.toml` together. |
| Add a command rule | Include `match` and `not_match` examples in a `[[command]]` row in `harness/policy.toml`. Run `harness sync`. |

Check the tier of the action and follow the project rules.

## 9. Move an existing harness to this template

For a project with an existing harness, such as nexo, compare both versions before removal.

1. Run `harness init` on a branch with the applicable packs. Check both default branch settings.
2. Compare `harness verify fast` with the old gate on the same commit.
3. Move local rules into `docs/standards/` with their IDs. Move local steps into `harness/gates.toml`.
4. Repeat the comparison. Check that the rows agree.
5. Remove the old harness code in one pull request after both versions agree.

## 10. Commands

| Command | Purpose |
| --- | --- |
| `harness init` | Install the template and packs. |
| `harness sync [--check [--fail-held]]` | Write or check generated files. Optionally fail the check for held keys. |
| `harness upgrade [--check \| --packs <a,b>]` | Inspect an upgrade, apply it or add packs. |
| `harness verify fast\|full [--ci]` | Run one tier. |
| `harness verify fast --step <id>` | Repeat one fast step. |
| `harness verify full --step lint --all-units` | Repeat a full `lint` step for all applicable units. Use the ID from the gates file. |
| `harness check <id>` | Run one built-in check. |
| `harness doctor` | Inspect tools and Git hooks in a project. |
| `harness tools install` | Install pinned tools. For a first check, add `--tier fast`. See [tool selection](../packs.md#tool-selection) for other options. |
| `harness workon [<repo>] <type>/<name>` | Start a worktree. |
| `harness lease take\|release\|list` | Reserve paths for a session. |
| `harness ledger verify\|list` | Check or read the local ledger. |
| `harness improve [--max N]` | Write up to N proposals. Use zero for inspection. |
| `harness owner-queue add\|list\|ask` | Record decisions for the owner and prepare one question. |
| `harness upstream <proposal> [--to <dir>]` | Export a runner proposal to the template repository. |
| `harness stats` | Show event counts and rates. |
| `harness blocked "<reason>"` | Record why the work stopped. |
| `harness trust` | Let a person pin policy, gates and quality files without Git. |
