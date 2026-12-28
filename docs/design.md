# Agent harness template: design

Status: **Proposed** (agent)
Owner: agent
Date: 2026-12-23

The owner can overrule decisions D-1 to D-9. A later [ruling](rulings.md) or file in `docs/rulings/` wins over this text; R numbers are rulings.

## 1. Goal

Give any project rules with IDs, checks, skills, a reviewer agent, a gate runner, quality measures and CI. It has five goals.

1. Support every programming language.
2. Support a folder without Git, a single repository, a monorepo and a folder of repositories.
3. Keep local edits during upgrades.
4. Improve the harness safely inside a project.
5. Let agents work alone, and group the few decisions that need the owner.

```mermaid
flowchart LR
  T["template/ and packs/"] -->|init, upgrade| S["harness/*.toml"]
  T -->|init, upgrade| F["skills, agents, standards"]
  S -->|sync| G["AGENTS.md block, .claude, .codex, CODEOWNERS, CI workflows"]
  S -->|steps and stages| V["harness verify"]
  A["agent"] -->|reads| F
  A -->|reads| G
  A -->|runs| V
  V --> P["project programs"]
  V --> C["built-in checks"]
  V -->|records| L["local ledger"]
  L -->|one proposal| R["pull request"]
  R -->|CI runs verify --ci| V
```

## 2. Decisions

### D-1 One runner, written in Rust, shipped as one binary

**Decision.** The crate `runner/` builds one binary, `harness`.

**Reason.** The engine has about 37,000 lines of tested behavior that a rewrite could lose. A native binary starts fast and needs no runtime. An engine in Python would be easier to edit, which conflicts with D-7.

**What binds a change.**

- Build with `(cd runner && cargo install --locked --path . --bin harness)`. In `runner/`, rustup finds the toolchain file.
- CI gets the runner in this order: `[ci] install_harness` when set, else a clone of `[harness] template_repo` at the commit `[harness] runner_rev`, else the tag `v<runner_version>` (R-30, R-81, R-94). `[ci] require_runner_binary` rejects a custom install and a source build (R-254).
- A runner of another version than `[project] runner_version` gives one warning and no failure. CI installs the pinned one.
- Only `release:` and `github:` pins download a runner. Only the owner publishes binaries.
- To reuse a build in CI, see [CI tools](guide/ci-tools.md).

### D-2 Policy is data; template files are the same in every project

**Decision.** The runner reads project data from files.

| File | Contents | Owner class |
| --- | --- | --- |
| `harness/project.toml` | Name, owner, layout, units, forge, CI, file limits, commit rules ([keys](guide/project-settings.md)) | local |
| `harness/gates.toml` | Steps per tier | local, seeded from packs |
| `harness/quality.toml` | Measure, stage, threshold and direction per step | local, seeded |
| `harness/policy.toml` | Command rules, protected and critical paths | local; protected rules come from the merge base |
| `harness/tools.toml` | Pinned tools and how to install them | local, seeded |
| `harness/harness.lock` | Template version and digest of each installed file | generated |

**Reason.** Identical template files let an upgrade compare digests. One policy file gives Claude Code and Codex the same rules.

**What binds a change.**

- Template text has no placeholders. It says "the project" and "the owner".
- `harness sync` generates the managed block of `AGENTS.md`, `CLAUDE.md`, `.claude/settings.json` and files in `.codex/`. Depending on the settings, it also writes `CODEOWNERS` and the CI workflows. `generated-drift` fails when a branch edits one that guards something, such as a workflow or a deny list. It only names a file that is older than its source, and an edit of `AGENTS.md` or `CLAUDE.md` (`stale-is-no-fault`, **Proposed**). So change the source and run `sync`.
- The project's own Codex keys win. Its own Claude deny and ask rules stay in `[agents] own_deny` and `own_ask` (R-95, own-ask-rules-stay). `sync` does not replace an edited workflow (R-82).

### D-3 Upgrades use a lock file, not Copier

**Decision.** `harness upgrade --from <dir>` compares the project with a template folder through `harness.lock`. It takes no Git reference (R-14).

**Reason.** Copier would add a second generator and a Python dependency, and few files need generation.

| Action | Result |
| --- | --- |
| `add` | Install a file that is absent. |
| `update` | Replace a file that still has its recorded digest. In a merged file, add what is missing. |
| `keep` | Leave the file unchanged. |
| `skip-edited` | Keep the local edit and write a `.harness-new` copy beside it. |
| `skip-local` | Keep a file that belongs to the project. |
| `remove` | Delete an unchanged file that the template dropped. |
| `leave-edited` | Keep a dropped file that has local edits. |
| `leave-linked` | Keep a dropped Markdown file that a remaining document needs, or a file of a dropped skill whose `SKILL.md` stays. |

**What binds a change.**

- Every action except `keep` and `skip-local` makes an upgrade due. `--check` prints the plan and then exits 1. Both `leave` actions give the file to the project.
- To rename a template file or move a key, add `migrations/<version>.toml`. Its `[[rename]]`, `[[move_key]]` and `[[adopt_pack]]` rows run before the plan. For a dropped file of class local, add its shipped texts to `migrations/local-files.txt`: the upgrade removes it only while it holds one of them.
- The preview also lists pending `.harness-new` files (R-117) and pack defaults that changed at the same version (R-197). A pending file alone does not make an upgrade due.
- `upgrade-check` runs in the scheduled workflow, outside `required`. A due upgrade fails that run (R-371).
- The runner cannot remove a pack.

### D-4 Layout is a setting

**Decision.** `[workspace] layout` is `folder`, `repo`, `monorepo` or `multi-repo`, and `vcs` is `git` or `none`. The [layout guide](../packs/docs/project/docs/layouts.md) has the settings and commands.

**Reason.** One runner then serves every layout of goal 2.

| Layout | Behavior |
| --- | --- |
| Folder without Git | Each tier compares with its own snapshot in `.harness/state/`. Checks that need history do not run, and `gate.json` says `advisory: no VCS`. |
| Repository | Checks compare with the merge base of the default branch. |
| Monorepo | A changed file selects its `[[unit]]`. A shared build input selects all units. `--all-units` repeats a step for every unit (R-115). |
| Multi-repo | `harness/workspace.toml` lists each `[[repo]]`, and each has its own gates. `harness workon <repo> <branch>` makes a worktree. No hook blocks an edit elsewhere (R-93). |

**What binds a change.**

- `.git` at the root means Git. The runner refuses `vcs = "none"` there, so a branch cannot turn off its history checks. It refuses a nested root unless Git ignores the folder or a workspace lists it (R-32).
- Only a complete, successful tier saves a snapshot. A snapshot stays pending until its gate record is complete (R-129).
- One lock per checkout, `.artifacts/verify.lock`, covers all local runs (R-122).
- A local run reuses a clean pass of a program step for 24 hours while no input that it knows changed: each changed file and most ignored files. CI, `--staged` and the scheduled tier never do (R-372, `reuse-reads-every-file`).
- Each merge-base build and test inventory gets its own new worktree and removes only that one (R-226, R-227).
- In CI on Linux and macOS, each program has its own process group (R-191). At the time limit of the run (`one-run-one-limit`) the runner sends up to two TERM requests, then always KILL (R-209). `HARNESS_SUPERVISE_LOCAL=1` gives a local `verify` the same supervision (R-276).
- A test in another process group can survive. Repeat an interrupted run in an isolated folder (OQ-008).

### D-5 Language packs

**Decision.** `core` is always active, and `rust`, `python`, `typescript` and `go` are detected. `standards` (R-342) and `docs` (R-343) are never detected; a project names them. The rule files of a language pack need the pack `standards`. The schema is in [packs.md](packs.md).

**Reason.** A project gets only the text and steps that it uses, and a new language needs data, not engine code.

**What binds a change.**

- Prefer a generic parser: `exit-code`, `junit`, `sarif`, `lines` or `test-output`.
- A step that should examine inputs and examines none gives `no result`, never a pass (HAR-09).
- Code without a gating program step gives the result `error[code]` (R-98). A part of the project that loses its only test step gives `error[tests]` (`no-part-loses-its-tests`, **Proposed**).
- `test-lists` compares the test names of each `[[test_list]]` at the head and at the merge base. `test-integrity` compares the tests and assertions in the changed files. Neither proves that a test ran. With open edits on the default branch, both compare with `HEAD`.
- `secrets` reads each new or changed file for private keys and provider tokens, also a file that Git does not track yet. A value that the file had at the merge base is no finding. A `Not-a-secret: <path> <why>` commit trailer turns a false alarm into a report line (R-391). With no merge base, the check compares with `HEAD` and reads the trailers of the last 10 commits.
- Every text of `verify` goes through one module, `runner/src/message.rs`: problem, place, note, help, and a last line that names each failed check and is never cut (`output-form`). `gate.json`, `failures.json` and the ledger keep their own words.
- A failed test has its name, place and reason, read by `runner/src/parsers/evidence.rs` from a report or from the text of its runner. After a time limit the tests that never ended stand first (`evidence-of-failed-tests`).
- `duplicates` lists each block of code in the change that the project holds a second time (QM-22). One small reader covers the languages of the packs, C, C++, C# and Java. It only reports (R-385).

### D-6 Autonomy by reversibility

**Decision.** How easily an act can be undone decides who acts. `AGENTS.md` says what the owner decides. The optional pack `standards` holds the tiers T0 to T4 in [agent-conduct.md](../packs/standards/docs/agent-conduct.md#autonomy-tiers). `harness/policy.toml` holds the command rules, and `sync` writes the Claude permissions and the Codex rules from them.

**Reason.** Agents must work without a question for each act.

**What binds a change.**

- An agent names a decision for the owner in its report and continues. With the pack `standards`, it adds the item to `docs/owner-queue.md`.
- A deny rule of the template names only what cannot be undone, shows a secret or goes round the merge gate. Everything else is a rule in `AGENTS.md` or a branch rule of the forge (light-by-default).
- A new project has `unmatched = "allow"`: a command that no deny rule names runs without a question (R-93, owner). This repository has `"ask"`. A headless run treats `ask` as a denial, so the agent records it with `harness blocked`.
- Codex defaults to the `workspace-write` sandbox with network access. In a new project, Claude Code runs shell commands in its sandbox (R-384, owner).
- `CORE_FLOOR` in [protected_diff.rs](../runner/src/checks/protected_diff.rs) names the policy, project, gate, quality and tool settings, the CI workflows, `CODEOWNERS` and `.githooks/`. No setting removes a path from it.
- A hit on a protected or core path is a report. Local state in the diff and an ADR accepted without a real owner review still fail (R-189, owner), the second only where `harness/policy.toml` has the rule `adr-accept`. The template of 0.7.0 has none.
- Keys that decide what CI installs and who owns a path come from the merge base (R-80). A version number, commit ID or digest of the runner counts from the branch, in a checked form, so an upgrade is one pull request (`one-pull-request-upgrade`). `[ci] one_pr_changes` lets setup keys land in one pull request (R-333).

**Limits.**

- Only the forge can block a merge. The owner must require the `required` check and block force pushes and deletion. A required code-owner review needs a separate agent account in `[owner] bot_login`; with one account it blocks every merge.
- This repository requires only `required` (R-88, owner). A pull request that changes its own CI workflow can therefore leave out `protected-diff` and still pass.
- A Codex rule matches whole words, so a pattern that ends in `*` binds only Claude Code. Four Git rules of this repository have such a pattern.
- A local agent with write access can change every local control.

### D-7 Self-improvement loop, report-first

**Decision.** The harness records failures, and an agent or a person proposes one change at a time.

**Reason.** Hooks and evidence gates interrupted the work of agents.

1. **Ledger.** The runner appends to `.harness/ledger/*.jsonl`. Git ignores it, a local writer can change it, and a failed append never changes a verdict. The [improvement guide](../packs/docs/project/docs/improve.md) has the record kinds and failure classes.
2. **Proposal.** One proposal changes one rule ID and predicts a result to check later.
3. **Promotion.** Fix a cause that occurs once. Write a rule or a check for a cause that occurs twice.
   - Make a mechanical rule a gate, and use a ratchet for a measure that must move one way.
   - Propose to retire a rule that never finds anything. Plant a violation for a check that has never failed.
4. **Adoption door.** A new check starts in the report stage. It must detect a planted violation and pass the closest valid input.
5. **Protect the judges.** A pull request must not change the check that grades it.
   - *Installed runner:* the pinned binary judges. The core steps `commits`, `test-integrity`, `test-lists`, `protected-diff` and `secrets` keep their form at the default-branch tip (R-28, R-391).
   - *Runner crate in the project*, as here with `[harness] crate_dir = "runner"`: CI runs the core checks from a runner built at the merge base. It uses the current program instead when that was built from the same runner folder, Cargo files and toolchain file (R-376).
   - One pass reads its gates and quality rows from one target commit, and it stops if the target moves (R-305, R-306).
   - The branch binary builds first and starts the merge-base run. This order does not isolate branch code.
6. **Scope.** Agents improve settings, packs, skills, rules and documents in their project. Engine changes belong in this repository.
7. **Measures.** `harness stats` prints five numbers. None is a gate (ruling `five-numbers`). It withholds a rate with fewer than ten cases. No verified source counts the planted faults that checks miss.

### D-8 Every rule ID is kept

**Decision.** A rule ID and a QM ID are permanent. Never reuse or renumber one.

**Reason.** Code, commits and rulings cite the IDs.

- Rules for one language live in `packs/<language>/standards/` under their original IDs.
- List a rule that no longer applies under "Retired IDs" in its standard.
- A quality row has one of the stages `gate`, `report`, `baseline` or `ratchet`. A measure without a check is in [measures](research/measures.md) only.

### D-9 Standalone

**Decision.** The harness is files and one binary, without a daemon.

**What binds a change.** Do not add a background process, an agent hook (R-92, owner) or a Git hook (R-370). When you remove a command or a check, list it in [retired.rs](../runner/src/retired.rs), because older projects still call it. A retired command prints one line and exits 0, or 2 when a caller relied on its exit 0 (R-369, ruling `fewer-parts`).

## 3. Repo layout

| Folder | Contents |
| --- | --- |
| `runner/` | The Rust crate of `harness` ([notes](../runner/NOTES.md)) |
| `template/` | Files that every project gets |
| `packs/` | `core`, `rust`, `python`, `typescript`, `go`, `standards`, `docs` |
| `migrations/` | Renames and moved keys per template version |
| `fixtures/` | Test projects |
| `tools/` | Helpers for CI, releases and link checks |
| `harness/` | The harness of this repository, written by hand |

## 4. Acceptance tests

Code comments cite these numbers. Numbers 1 and 4 are not in use.

| Test | Goal | Tests that cover a part |
| --- | --- | --- |
| 2 | Layouts: `init`, then `verify`, passes in a Python folder without Git, a Rust and TypeScript monorepo, and a folder with one Git repository and one folder without Git. | `no_vcs.rs`, `monorepo.rs` and `multi_repo.rs` in `runner/tests/` |
| 3 | Upgrade: a local edit survives, `.harness-new` appears and unedited files are updated. | `runner/src/commands/upgrade/tests.rs` |
