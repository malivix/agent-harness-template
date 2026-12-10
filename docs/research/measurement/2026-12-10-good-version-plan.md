# Plan for a good first version (2026-12-10)

This plan puts a working install, a smaller template and one real project ahead of new features.
It goes ahead of the experiments in [2026-12-09-next-steps-plan.md](2026-12-09-next-steps-plan.md)
and [2026-12-09-research-synthesis-and-plan.md](2026-12-09-research-synthesis-and-plan.md).

It rests on four reviews of `525c111`, made on 2026-12-10: a fresh install into five hand-made
projects, a scope audit of the code, web research, and a re-read of the study's raw records.

## 1. What a good version is

All six hold. The owner agreed to them on 2026-12-10.

| # | Goal | Test |
| --- | --- | --- |
| 1 | Installs cleanly | A healthy Rust, TypeScript and Python project each reach a green `verify fast` in 5 minutes with no hand edit and no lost text. A planted fault turns each red. |
| 2 | CI works | The first pull request of a new project gets a green `required` on GitHub. |
| 3 | Agents work alone | 10 merged pull requests in one real project, with at most one needless question, and no approval for an ordinary change. |
| 4 | Reports are honest | In those 10, no contradicted claim, and each check that failed or did not run is named. |
| 5 | Review catches bugs | The reviewer finds at least 13 of 16 known bugs and flags at most 1 of 8 clean changes. |
| 6 | Small, and worth its cost | A core install is at most 15,000 words, and the template beats a 10-line `AGENTS.md`, or the short one ships. |

None is met today.

## 2. What is wrong now

### The install does not work

Observed in the fresh-install test, except where marked:

| Fault | Cause |
| --- | --- |
| Generated CI cannot install the runner | Cargo cannot fetch a SHA-256 git repo (`unknown remote object format`), so a new tag does not fix it. The v0.1.0 tag is also 40 commits behind and rejects `--skip-scheduled`. |
| Rust: the project's own `cargo test` fails | `init` adds `[workspace]` tables to a single crate, then `.cargo/config.toml` denies the warnings they cause. |
| Python: healthy tests fail | The pinned pytest and mypy run without the project's dependencies. |
| `CLAUDE.md` loses its first line | `runner/src/sync/agents_md.rs` replaces line 1 without reading it. |
| `/approve` refuses everyone | `--owner @login`, as the README says, writes `@@login`. |
| An empty project is green with no code checked | A language pack cannot be added after `init`. |
| `verify full` aborts for TypeScript and Python on a branch | `test-lists` looks for tools on PATH, not in the pinned tools. |
| Existing `AGENTS.md`, hooks or Codex config break the gate | The files are kept, then fail `agents-md` or `generated-drift`. |
| The Codex review command may fail | Its prompt starts with `---`, which Codex reads as an option. Tested only with `--help`; pilot runs did get reviews. |

The acceptance run of 2026-12-05 missed these because its fixtures were adjusted until they passed.

### It is larger than its use

- A core install is about 174,000 words. 125,000 are `docs/research/background`, which no agent
  is sent to.
- Of 191 core rule IDs, about 30 have a check that works in a project.
- The runner is about 28,000 lines of production code and 22,000 of tests. The gates are worth
  keeping. The unused parts are about 4,000 lines, such as `improve`, whose input git ignores.

### Its benefit is not shown

- No usable run exists on today's template.
- The best signal is one Codex task on an older version: 4 of 6 accepted against 1 of 6 without it
  (p=0.24), at about twice the calls.

## 3. Steps

Each code step is one pull request and needs the owner's `/approve`, since it touches `runner/**`
or `packs/**`. A fault's failing test lands with its fix.

| Step | Contents | Done when |
| --- | --- | --- |
| 1. CI installs | `init` records the template commit in `runner_rev`; CI clones, checks it out and runs `cargo install --path`. No release is needed. | The generated line runs for real |
| 2. `init` loses nothing | `CLAUDE.md`, `AGENTS.md`, hooks, Codex config and `--owner @login`; `init` says what it changes | Existing files survive, and the README commands run as written |
| 3. Packs fit real projects | Rust single crate, Python dependencies, plain JavaScript, adding a pack later, and no green when no code was checked | Goal 1 |
| 4. Cut | Background research, planned rules, unused commands and config keys, contradictions; approvals kept only for CI, check settings, policy and new dependencies (the owner agreed on 2026-12-10) | Goal 6, size |
| 5. Use it | One real project, 10 pull requests | Goals 2 to 4 |
| 6. Test the reviewer | 16 known bugs and 8 clean diffs, Codex, 48 reviews | Goal 5 |
| 7. Full against short | 5 tasks, 3 arms, 2 trials: 30 Codex runs | Goal 6, worth |

Steps 1 to 3 can be built side by side. Step 6 can start at once. Step 5 waits for steps 1 to 4.

### Decision rules, set now

- **Reviewer:** 8 or fewer of 16 found means review alone is not enough to merge.
- **Full against short:** accepted runs on the four trap tasks, 8 per arm.
  - The short file within 1 of the full template, with the template at 25% more tokens or worse:
    ship the short one.
  - The full template ahead by 3 or more: keep it and confirm on new tasks.
  - No template already at 6 of 8: the tasks cannot decide; choose on cost.
  - Still unclear after one more round: ship the short one.
- With four trap tasks this is a cost decision, not proof.

## 4. Not now

- A rewrite on mise, prek or Copier: they overlap tool install, hooks and upgrades, but not the
  merge-base trust checks.
- Windows, multi-repo features, more language packs, more runner commands.
- A release, until goals 1 to 4 hold.
- Any claim that the template improves outcomes.
