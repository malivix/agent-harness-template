# agent-harness-template

Give a coding agent a task, a way to check the result and clear authority to act.
The Rust runner installs project instructions, checks, Git hooks and workflows for continuous integration (CI).
Claude Code and Codex share the instructions. Their permission systems differ.

**Status** · Version 0.2.2. Use a disposable project for an initial trial.
The [feedback plan](docs/plans/done/2026-12-12-feedback.md) tracks the fixes for the [four review findings](docs/research/measurement/2026-12-12-project-review.md).
To repeat the experiment, build the local runner and use `python3 tools/probe_feedback.py`.
The probe uses temporary projects. It needs no network, agent hook or owner reply.
See the [pack trials and next steps](docs/plans/done/2026-12-12-pack-integration.md) for setup times and short checks.

## Choose a starting point

- For local edits in a folder with reliable checks, start with the project's own command.
  If agents need instructions, try the [ten-line example](docs/guide/README.md#local-work-with-existing-checks).
- For shared policy, language checks and CI, use the installation below.
  See [production readiness](docs/plans/active/production-readiness.md) before a team pilot.

## Quick start

### 1. Install the runner (once per machine)

[Download a release](https://github.com/malivix/agent-harness-template/releases) and [install the binary and resources](RELEASE.md).
See the [changelog](CHANGELOG.md) for upgrade notes. The binary install needs no Rust compiler.

To build from source, use rustup. Start Cargo in `runner/` so rustup can find the project's
[toolchain file](runner/rust-toolchain.toml). The target project can use another language.

```sh
git clone https://github.com/malivix/agent-harness-template.git ~/src/agent-harness-template &&
    (cd ~/src/agent-harness-template/runner && cargo install --locked --path . --bin harness) &&
    export HARNESS_TEMPLATE_DIR="$HOME/src/agent-harness-template" &&
    command -v harness
```

Stop if a command fails. Compare the last path with the file that Cargo installed.
If the paths match, run `harness doctor` outside a project. Check the version and `doctor: ok`.
Resolve any difference before you continue.
For compiler errors, see the [installation guide](docs/guide/README.md#2-install-the-runner).

### 2. Add the harness to a project

1. Record your existing checks and settings. For Git, identify the actual default branch.
   If the project has a `harness/` folder, [check its settings](docs/guide/README.md#check-existing-settings-before-installation) first.
2. At the project root, run the command below. Replace the sample name and owner login.

```sh
harness init --name my-project --owner @my-github-login
```

3. For packaged resources, apply the [matching CI pins](RELEASE.md#ci-without-a-runner-build) before pushing. Check the report for files that need attention. Check the owner and both default branch settings.
   The runner takes the current branch name. A work branch can give the wrong default.
4. Compare the generated agent permissions with the previous settings.
   See the [adoption guide](docs/guide/README.md#31-a-project-with-its-own-files) for existing projects.

| Layout | Options |
| --- | --- |
| Folder without Git | `--layout folder --vcs none` |
| One Git repository | No extra option |
| Monorepo | `--layout monorepo`. Check the units in `harness/project.toml`. |
| Folder of projects | `--layout multi-repo`. Repeat the installation in each project. |

To choose packs yourself, add `--packs rust,typescript`. To add one later, run
`harness upgrade --packs python`.

### 3. Install the pinned tools and run the checks

For an early result, run `harness tools install --tier fast` and then `harness verify fast`.
The installer lists the tools it defers. To complete setup, run the following commands.

```sh
harness tools install
harness doctor
harness sync --check
harness verify fast
```

Check for zero failures and unknowns. Read the skipped and deferred rows in the run record.
A core installation checks harness files. Add the appropriate language pack for code checks.

### 4. Turn on the owner-only parts

For Git, follow the hook instructions from `init`. Preserve existing hooks.
For GitHub, the owner configures the default branch and code owner reviews.
See the [owner procedure](docs/guide/README.md#5-the-owners-job).

The template adds no agent hook. Git hooks run at commit time when the project enables them.
Local rules cannot prevent every mistake. The owner selects the merge requirements on the forge.
Agents can include policy and workflow edits in a pull request. CI lists these changes for review.

### 5. Hand work to agents

Describe the outcome and any limits. For example, “Preserve local notes during an upgrade. Show that an unchanged file still updates.”

The agent selects a focused test, makes a reversible change and checks it.
For a pull request, the agent needs independent review and a successful `required` result for the current commit.
The agent can merge ordinary changes without a new owner decision.

For an owner decision, the agent records a recommendation and continues independent work.
Check the queue on the relevant branch. A different checkout can show a different queue.

## Everyday commands

| Task | Command |
| --- | --- |
| Repeat one step | `harness verify <tier> --step <id>` |
| Check before delivery | `harness verify fast` |
| Run the separate full tier | `harness verify full` |
| Compare generated files | `harness sync --check` |
| Preview an upgrade | `harness upgrade --check` |
| Inspect local requests | `harness owner-queue list` |
| Inspect local evidence without new proposals | `harness ledger verify`, then `harness improve --max 0` |

## Learn more

- [Adoption guide](docs/guide/README.md) and [language packs](docs/packs.md)
- [Design](docs/design.md) and [proposed rulings](docs/rulings.md)
- [Earlier acceptance results](docs/guide/acceptance.md)
- [Setup times, upgrade checks and next experiments](docs/plans/done/2026-12-12-short-setup.md)
- [Reference size and the optional standards comparison](docs/plans/done/2026-12-12-reference-scope.md)
- [Unit retries and offline upgrade trials](docs/plans/done/2026-12-12-unit-retries.md)
- [Verification times and failure reports](docs/plans/done/2026-12-12-fast-cycle.md)
- [Short experiments](docs/research/measurement/2026-12-12-learning-loops.md)
- [Writing guide](template/docs/standards/writing.md) for instructions, reports and documentation

## Status

The [six goals](docs/research/measurement/2026-12-10-good-version-plan.md) define readiness.
See the [production readiness plan](docs/plans/active/production-readiness.md) for measured results and open risks.
The tests on small projects do not establish a general gain in productivity.

## License

The owner has not selected a license. All rights reserved.
