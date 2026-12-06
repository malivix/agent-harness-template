# S1 notes: template content

Status: **Proposed**
Owner: agent
Date: 2026-12-05

What stage S1 wrote, what it did not place, where it left the design, and the questions for the owner. The runner (`runner/`) is out of scope.

## Files written

- `template/docs/standards/`: README.md, writing.md, agent-conduct.md, done.md, git-review.md, harness.md, quality-measures.md, code.md, testing.md, performance.md, security.md, docs.md, research.md, async.md, api-design.md, compatibility.md, observability.md, licensing.md, design.md.
- `packs/rust/standards/`: api-design.md, async.md, code.md, compatibility.md, design.md, docs.md, harness.md, performance.md, quality-measures.md, security.md, testing.md.
- `packs/rust/`: AGENTS.md (installs at `crates/AGENTS.md`), rules/rust.md, rules/crates.md, docs/research/rust-quality.md (copy with one header line), files/ (clippy.toml, clippy.pure-crate.toml, rustfmt.toml, deny.toml, .config/nextest.toml, .cargo/config.toml, Cargo.toml.fragment, rust-toolchain.toml, .gitignore.fragment, supply-chain/exceptions.toml with no entries).
- `template/docs/`: README.md, owner-queue.md, decisions/ (README.md, _template.md), plans/ (_template.md, active/, done/), research/ (README.md, open-spikes.md, topics/, tools/, spikes/, background/ with 18 quality notes and ci-cache.md), runbooks/ (README.md, install-harness.md), architecture/architecture.md, product/ (vision.md, features.md, roadmap.md), quality/history.jsonl (empty).
- Root: AGENTS.md, CLAUDE.md, ARCHITECTURE.md, THREATS.md, SECURITY.md, README.md, .gitattributes, .gitignore, .worktreeinclude.
- `template/.agents/skills/`: address-pr-comments, debug-a-failure, review-change, ship-a-change, write-docs, write-test, improve-harness (new), upgrade-harness (new). `template/.agents/agents/`: reviewer.md, fresh-reader.md. `template/.claude/rules/`: docs.md, tests.md, harness.md, dependencies.md. Symlinks `template/.claude/skills` and `template/.claude/agents` point into `.agents/`.
- `template/harness/`: project.toml, policy.toml.

## Checks run

Scripts in the S1 scratchpad; each printed the result given here.

- ID placement: 0 errors. Every keep, pack and proposed rule in `docs/provenance.toml` has exactly one `### ID` heading, in the file its target names; no heading has an ID that provenance lacks. Every retired rule is in a Retired IDs table and every dropped rule in a Not in the template table. Every keep and pack QM row has exactly one catalogue row in its target file; retired QM rows are in the table at the top of section 3, dropped ones in section 8. The never-used numbers QM-115 to QM-129 and QM-187 are named in prose, not rows.
- Pack lists: every pack rule and QM row is listed, by ID or range, in its template file's pack table, and no range there covers a non-pack ID. Every template rule with a `pack:lint` token has a row in a rust supplement's checks table.
- Dangling IDs: no retired or dropped ID is cited outside the end tables, and no template file links a pack ID.
- Titles and marks: every `### ID Title` equals the provenance title. Every rule Proposed in the source stays Proposed (DOC-12, DOC-14 and DOC-15 lost only their roadmap citations).
- Links: every relative link and anchor in template/ and packs/ resolves, except the four links in `packs/rust/AGENTS.md` to `../.claude/rules/`, which resolve after install at `crates/AGENTS.md`.
- Leaks: no source-project name outside research copies; product terms (gateway, handshake, registry entry) replaced in QM-79, PERF-07 and OBS-01. No placeholder outside the AGENTS.md managed section and `rust-toolchain.toml`. No em or en dash.
- Limits: AGENTS.md 50 lines, Safety 10 lines; nested maps and rule checklists at most 29 lines.
- `docs/provenance.toml` diff changes only `target` lines and still parses.

## Rules not placed

None. Every rule and QM row has a home, a dropped entry or a retired entry.

## Files not written

- `packs/rust/harness/architecture.toml` (provenance row `harness/architecture.toml`): the source file holds one product's layers and units. code.md describes the unit keys; the runner or `harness init` should write a starter file.
- `packs/*/pack.toml` seeds for gates, quality and tools: the runner's format, not S1 content.

## Deviations from the design

1. One DOC-02 header form for every doc: `Status`, `Owner`, `Date` lines (resolution 6.2).
2. Retired IDs are rows in a per-file Retired IDs table, not `###` headings. STD-01 now says a retired rule "keeps its ID in the file's Retired IDs table".
3. Each standards file ends with up to three tables: Rules in language packs, Not in the template, Retired IDs.
4. Section renumbering to close gaps (resolution 6.5): harness.md (12 sections), security.md (12), docs.md (rustdoc section moved to the pack).
5. AGT-07 rewritten for autonomy tiers. The owner queue, the one consolidated question and the plan or ADR cover are marked **Proposed** (design D-6). The source rule asked one question per decision.
6. New `Checked by` token `pack:<role>` with roles `lint`, `test`, `test-all`, `doctest`, `deps-policy` and `diff-coverage`; template rules use it in place of `check:clippy`, `check:test` and the other pack steps. The rust harness supplement maps each role to its step; the other rust supplements map template rules to lints.
7. QM tool cells name a role and give the Rust tool as an example, such as "pack lint (rust: clippy `too_many_lines`)".
8. QM section 2.1 (starting gate set) and section 6 (quality history) rewritten for a new project. Section 4.2 adds a scheduled link check (resolution 6.10).
9. Citations of retired IDs, of the source roadmap's owner questions and of dropped QM rows were removed or rewritten (OBS-06 now cites the `harness/telemetry.toml` limit; PERF-07 asks the project to add a startup row).
10. Template files cite pack rules by ID in plain text, never by link, since a pack's install path is not fixed.
11. The AGENTS.md managed section spans the title, Safety and Commands, because those parts hold the `{{runner}}` and `{{workspace.default_branch}}` placeholders. The design names the managed section without saying where it ends.
12. AGENTS.md Safety summarizes T0 to T4 and links the owner text in agent-conduct.md.
13. Skills: ship-a-change has a tier step; review-change writes the diff to `.harness/out/pr.diff`; improve-harness and upgrade-harness set `disable-model-invocation: true`; improve-harness finds open harness pull requests with `gh pr list --search "harness in:title"`.
14. `policy.toml` tags cargo command rules with `pack = "rust"` and adds a protected group `rust-config`. It replaces `harness/protected.toml`.
15. `install-harness.md` installs the runner with `cargo install --path runner`, since the runner is a Rust binary. Its flags are marked unverified until the runner exists.
16. The thiserror "pre-approved" note in the Rust rules was dropped; every new dependency needs the owner.

## Provenance changes

Targets changed: the 18 `docs/research/topics/quality-*.md` rows and two runbook rows now name exact files; `harness/protected.toml` now targets `template/harness/policy.toml [[protected]]`; item 6.10 now targets quality-measures.md section 4.2.

Not changed, for the coordinator:

- `crates/AGENTS.md` is `drop`, but `packs/rust/AGENTS.md` generalizes it. The action may need to become `pack`.
- `crates/nexo-*/clippy.toml` rows are `drop`; their pattern lives on in `packs/rust/files/clippy.pure-crate.toml`.
- `harness/architecture.toml` targets `packs/rust/harness/architecture.toml`, which S1 did not write (see Files not written).
- `.claude/settings.json` and `.codex/` stay generated from `policy.toml`; S1 wrote no copy.

## Questions for the owner

0. For the coordinator first: the AGENTS.md managed section now holds Safety and Commands. If `harness sync` builds that block from `project.toml` rather than rendering the template text between the markers, it will overwrite Safety; then Safety must move out and use literal `harness` and "the default branch". `runner/` does not settle this yet.
1. API-10 cites constants generated from one source. Should the runner have a `gen` command?
2. Where do pack standards install: beside the template file, or under `docs/standards/<pack>/`?
3. QM-11 counts bools at 1 in the row, but clippy config sets 0. Which value?
4. `policy.toml` allows `gh api` broadly. Narrow it?
5. Add a T4 deny group for forge settings (`gh repo edit`, `gh secret`, `gh ruleset`, `gh auth`)?
6. Tests and decisions are review-only (T2) paths, not T3. Keep that?
7. Keep `clippy.pure-crate.toml` as a pack file for pure units?
8. Keep the global `std::thread::sleep` ban in `clippy.toml`, or limit it to async units?
9. Should `harness init` set `core.hooksPath`, or only print the command?
10. Should `.gitignore` ignore `*.harness-new` files?
11. Is "harness" in the title the right marker for harness pull requests?
12. Should the source project's spikes (`SQ-NN`) be re-run for a new project, or kept as background?
