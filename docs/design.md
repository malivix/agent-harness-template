# Agent harness template: design

Status: **Proposed** (agent, 2026-12-05). The owner can overrule any decision; each is marked D-n.

## 1. Goal

Give any project the harness quality that nexo reached: rules with IDs, checks that enforce
them, skills, subagents, hooks for Claude Code and Codex, a gate runner, quality measures and CI.
The template must:

1. work in any language;
2. work in any layout: a folder with no git, one repo, a monorepo, or a folder of repos;
3. take upgrades without losing local edits;
4. improve itself inside a workspace, safely;
5. let agents work alone, with rare and batched human approval;
6. lose nothing from nexo. Every nexo item maps to a template item or to a stated reason
   (`provenance.toml`).

Inputs: an inventory of nexo and of earlier local harnesses (kept outside this repository), and
the public research in [research/extraction/research.md](research/extraction/research.md).

## 2. Decisions

### D-1 One runner, written in Rust, shipped as one binary

The gate runner is the nexo xtask engine, extracted into the crate `runner/` with the binary
`harness`. A target project needs the binary, not a Rust toolchain.

Why Rust:

- The xtask engine has about 37,000 lines that are tested: typed steps, merge-base trust,
  quality rows, run records. A rewrite would lose tested behavior.
- Hooks run on every tool call. A native binary starts in milliseconds; an interpreter adds
  50 ms to 150 ms per call.
- One static binary has no runtime to install in the target project.
- An earlier local harness product is also Rust, so its lock and plan designs port directly.

Rejected: Python with `uv`. It is easy for agents to edit, but in a workspace the agents
must not edit the engine that judges them (D-7). So that ease is a risk, not a benefit.

Install in v1: `cargo install --path runner` from a local clone. Prebuilt releases come after
the owner publishes the repo. `harness/project.toml` pins `runner_version`, and `doctor`
reports a mismatch. The generated CI installs `[harness] template_repo` at the tag
`v<runner_version>`, and `verify --ci` refuses another runner version (ruling R-30).

### D-2 Policy is data; template files are the same in every project

Today xtask compiles nexo policy in as constants (xtask report section 5). The runner reads
it from these files instead:

| File | Holds | Owner class |
| --- | --- | --- |
| `harness/project.toml` | name, owner, layout, units, VCS, forge, scratch paths, agent file limits, commit types and trailers | local |
| `harness/gates.toml` | steps per tier, with `parser`, `scope` and `measure` | local (seeded from packs) |
| `harness/quality.toml` | quality rows: measure, stage, threshold, direction | local (seeded) |
| `harness/policy.toml` | autonomy tiers, command rules, protected and critical paths | local; read from the merge base |
| `harness/tools.toml` | pinned tools with install kind | local (seeded) |
| `harness/harness.lock` | template version, digest of each installed file | generated |

Template-owned files (standards, skills, agents, runbooks, checklists) carry no placeholders.
They say "the project" and "the owner", and they point to `project.toml` for values. So most
files are byte-identical in every project, and an upgrade can compare digests.

A small set of files is **generated** by `harness sync` from the config: the managed section
of `AGENTS.md`, `CLAUDE.md`, `.claude/settings.json`, the `.codex/` files, `CODEOWNERS`, the
CI workflow and the git hooks. `verify` fails when a generated file differs from what `sync`
would write.

### D-3 Upgrades use a lock file, not Copier

Copier would add a second generator and a Python dependency. Since D-2 leaves almost nothing to
render, `harness upgrade <template-dir|git-ref>` does the work itself, based on an earlier local harness's
ADR-0037:

- `harness.lock` records the template version and each file's digest at install time.
- The upgrade plan sorts every file into one of these actions:
  - `add`: new in the template.
  - `update`: the local file still matches its lock digest.
  - `keep`: no change.
  - `skip-edited`: the local file was edited; a `.harness-new` copy is written next to it.
  - `skip-local`: the file is owner class local.
  - `remove`: dropped from the template and unedited locally.
  - `leave-edited`: dropped from the template but edited locally, so it stays.
- Versioned migrations (`migrations/<version>.toml`) handle renames and moved keys.
- `harness upgrade --check` reports drift. CI runs it and reports: the generated `ci.yml` has an
  `upgrade-check` job against a clone of the pinned template, outside `required` (ruling R-30).

An agent runs the upgrade, settles the `.harness-new` files, and merges on green CI under the
autonomy policy (D-6).

### D-4 Layout is a setting

`project.toml` holds:

```toml
[workspace]
layout = "repo"     # "folder" | "repo" | "monorepo" | "multi-repo"
vcs = "git"         # "git" | "none"
```

- **folder, vcs none**: changed files come from a snapshot (`.harness/state/snapshot.json`, path
  to digest) taken at the last green verify. Checks that need history report SKIP with the
  reason "no VCS", never PASS. Protected policy is pinned by digest in the user's config
  directory, which agents cannot write; without it the policy is marked advisory. `harness
  trust` (a person at a terminal) writes the pin; `verify` ends `no VCS, policy pinned` or
  `advisory: no VCS, policy not pinned` (ruling R-31). A harness root below another git
  checkout's top has no VCS only when that checkout ignores it or a workspace lists it as a
  repo; otherwise it is refused (ruling R-32).
- **repo**: as nexo today.
- **monorepo**: `[[unit]] name, path, packs`. A changed file maps to its unit, and steps with
  `scope = "changed-units"` run per unit. Build inputs that every unit shares mark all units.
- **multi-repo**: the root holds `harness/workspace.toml` with `[[repo]] path`. The root may
  have no git. Each repo has its own `project.toml` and gates. It inherits the root's
  standards, skills and policy unless it overrides them. `harness verify` at the root runs
  every changed repo and prints one report with a row per repo. Agents edit repos only through
  `harness workon <repo> <branch>`, which makes a worktree; a root rule blocks edits to repo
  paths outside worktrees.

### D-5 Language packs

A pack is a folder `packs/<name>/` with `pack.toml`. It holds:

- gate steps;
- quality rows;
- tool pins;
- format and lint hook rules per glob;
- a standards supplement;
- path-scoped checklists.

`init` and `upgrade` merge the chosen packs into the local files.

- `core`: language-neutral, always on.
- `rust`: the full nexo Rust setup — lints, clippy rules, deny, nextest, planted-lint
  fixtures, `unsafe-scope`, Rust `test-integrity` and `fails-first`.
- `python`, `typescript`, `go`: baseline steps with generic parsers.

New runner parsers chosen by `parser =`: `exit-code`, `junit`, `sarif`, `lines` (regex). The
rule that a step which examined nothing is UNKNOWN stays. A language-neutral `test-integrity`
compares test lists from a `list_tests` command between the head and the merge base.

### D-6 Autonomy by reversibility

`harness/policy.toml` defines tiers. It is compiled into Claude permissions and hooks and into
Codex rules and hooks, so the two agents match. A test checks that they match.

| Tier | Meaning | Who acts |
| --- | --- | --- |
| T0 | read, local scratch | agent |
| T1 | reversible local edits, branch, commit | agent |
| T2 | shared and reversible: push own branch, open PR, merge on green CI plus independent review | agent |
| T3 | hard to reverse or affects others: thresholds, protected paths, new dependency, ADR accept | owner, batched |
| T4 | irreversible or external: publish, release, settings, secrets, money | owner only |

Rules:

- A diff is T2 unless it touches a T3 path. A built-in critical list (the policy file, gate
  files, the runner pin, CI, CODEOWNERS) is never below T3, and no config can lower it. The
  runner compiles this list in (`CORE_FLOOR`), and `protected-diff` fails a CI pull request
  that changes a T3 path without the owner's review of its head commit (ruling R-29).
- T3 items go into one owner queue (`docs/owner-queue.md`). The agent asks **one**
  consolidated question when the queue blocks all remaining work, and works on other tasks
  meanwhile.
- An approved plan or ADR covers every step inside it; the agent does not ask again.
- In headless runs "ask" means deny, and the agent records it with `harness blocked`.
- Sandboxing is the default where the agent supports it.

The tiers are enforced in two places of different strength. The security boundary is CI on the
pull request, which runs the core checks from the merge-base copy (D-7 item 5), together with
the forge's required code-owner review of every protected and core path: the branch ruleset
requires the `required` check and a code owner's review, and `protected-diff` fails an
unapproved T3 change in CI (the owner approves by a review, or by the `owner-approved` label or
a `/approve` comment, which the `owner-approval` workflow turns into a commit status; R-87). The agent can reach neither. The policy hook, the local git hooks,
the ledger and `harness trust` run on the agent's machine; they are guard rails against
accidents and casual edits, not against a determined local agent. So the owner sets up the
boundary once per project: land CODEOWNERS on the default branch, protect it with the required
check and code-owner review (stale approvals dismissed), set `core.hooksPath`, and trust the
project's Codex hooks. Without the ruleset the CI rows and CODEOWNERS only report.

`harness sync` keeps to the same line: the project-file keys that decide what CI runs, who owns
a path and what the hooks call render from the merge base's copy, so a branch cannot widen its
own CI or hooks (ruling R-80).

### D-7 Self-improvement loop, report-first

nexo built a Stop hook, a scorecard and evidence gates, then removed them because they caused
friction in the agent's turn (commit bc22ba3). So every new item starts as a report in a
scheduled or CI job, not a gate in the turn.

1. **Ledger.** The runner and hooks append records to `.harness/ledger/*.jsonl`: verify
   failures, hook denials, `blocked` calls and near misses. Each record carries a failure class
   from a closed list, chosen by rule first. The records are hash-chained.
2. **Proposals.** `harness improve` (scheduled) reads the ledger and writes at most N
   proposals. Each proposal changes one item, by rule ID, and states a prediction that can be
   checked later.
3. **Promotion ladder.**
   - A cause seen once gets a fix.
   - Seen twice, it becomes a written rule or a check.
   - A mechanical rule becomes a gate.
   - A directional measure becomes a ratchet.
   - A rule that never fires is proposed for retirement.
   - A check never seen to fail gets a planted test.
4. **Adoption door.** A new check ships with a planted violation it must catch and a nearest
   valid input it must pass. It starts in report stage.
5. **Protect the judges.**
   - Core checks run from the merge-base copy, as nexo does today. A project that installs the
     runner trusts the pinned binary and runs each core step in its default-branch form, so a
     branch cannot delete or weaken it (ruling R-28). A project that holds its harness crate,
     nexo's `xtask` or this repo's `runner/`, builds the merge-base copy of the crate in CI and
     runs the core checks from that build.
   - That build is no sandbox: the branch's own binary starts the merge-base run, and branch
     code builds first. So a change to the engine is a core change (`QM-108.core`, a gate),
     and the owner's required review on the forge is the stop. Local hooks and the ledger are
     guard rails, not the boundary (D-6).
   - A PR may not change the check that grades it.
   - Only one harness change is in flight at a time.
6. **Scope.** Inside a workspace, agents improve config, packs, skills, rules and docs. Engine
   changes go upstream to this template repo (`harness upstream` exports the proposal).
7. **Measures.** Track interventions per merged PR, questions per session, and the catch rate on
   a seeded-defect set kept outside agent context. Report with minimum sample sizes.

This loop follows the two levels of Harness² (Xu et al., arXiv:2610.14224, submitted
2026-10-09; read at the abstract page and the google-research/harness2 README on 2026-12-05):

- **Task-level recursion** proposes edits, probes them on the same task and composes the result.
  Here that is one proposal per PR, checked by the gates and the stated prediction.
- **Harnessing-level recursion** keeps the adopted changes and the lessons that held up. Here that
  is the ledger, the promotion ladder and the retirement of rules.

The template adds what Harness² lacks: protected judges, a sandbox, and rollback through git.

### D-8 Every nexo rule is kept, with a stage per profile

The 223 decided rules and 186 quality rows stay, with the same IDs.

- Rust-only rules move to `packs/rust/standards/` and keep their IDs.
- nexo product rules are dropped, with a reason recorded in `provenance.toml`.
- Each rule has a stage per profile (`baseline`, `strict`): planned, report or gate.

This keeps "lose nothing" without bringing back the friction.

The 15 cases where nexo's docs and repo disagree (standards report, section 6) are resolved in
`provenance.toml` as **Proposed**. The defects in the agent-config and config reports are fixed
in the template, not copied:

- Claude and Codex deny lists that don't match;
- `CARGO_BUILD_WARNINGS` set only in `gates.toml`;
- CODEOWNERS differing from `protected.toml`;
- tests that read nexo's real files.

### D-9 Standalone, borrowing from an earlier local harness

This template is file-based and has no daemon. It borrows that earlier harness's designs: lock and plan
(0037), managed sections (0016), drift check (0024), failure classes (0036), autonomy map
(0048) and coverage proofs (0050). That product can later consume this template as its file
layer.

## 3. Repo layout

```
runner/                 Rust crate, binary `harness` (extracted xtask)
template/               files installed into a project (core pack content)
  AGENTS.md             with a managed section
  docs/standards/       language-neutral standards, rule IDs kept
  docs/{decisions,plans,research,runbooks}/  skeletons and templates
  .agents/{skills,agents}/
  harness/              seed config
packs/{core,rust,python,typescript,go}/
migrations/
fixtures/               acceptance projects
docs/                   this design, the guide, research, provenance.toml
```

## 4. Acceptance tests

1. **Round trip:** the runner on nexo, with a nexo `project.toml`, gives the same `verify fast`
   verdicts as `cargo xtask verify fast` on the same commit.
2. **Layouts:** `init` then `verify` pass on these fixtures:
   - a Python folder with no git;
   - a Rust and TypeScript monorepo;
   - a multi-repo folder with one git repo and one folder with no git.
3. **Upgrade:** install v1, edit a template-owned file, upgrade to v2. The edit survives,
   `.harness-new` is written, and unedited files update.
4. **Policy parity:** the generated Claude and Codex rules agree on every example in
   `policy.toml`.
5. **Provenance:** every tracked non-product nexo file, rule ID, quality row, step, command,
   hook, skill and agent appears in `provenance.toml`. A test checks this against `git ls-files`
   and the ID counts.

## 5. Stages

| Stage | Output |
| --- | --- |
| S0 | this design, `provenance.toml`, research saved |
| S1 | template content: standards made neutral, docs skeleton, skills, agents, policy |
| S2 | runner extracted: `project.toml`, generic parsers, package providers, no-git snapshot |
| S3 | `init`, `sync`, `upgrade`, lock |
| S4 | packs: rust in full, then python, typescript and go |
| S5 | multi-repo layout |
| S6 | ledger, `improve`, owner queue |
| S7 | acceptance tests green, guide written |
