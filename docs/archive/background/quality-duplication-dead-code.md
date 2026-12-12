# Duplication, dead code and unused things: measures and tools for the agent harness

Background research from the nexo project, dated 2026-11-28; kept unchanged. Links to nexo files may not resolve.

Date: 2026-11-28. Status: research note. Every threshold or rule that does not name a source is **Proposed**.

Scope: clone detection (types 1 to 4), dead code, unused dependencies, features, public items, files, stale flags, TODO debt and commented-out code. For each measure the note gives the formula, the evidence, the best Rust tool and the xtask call. It also gives a threshold, a tier, a gate decision and the ways an agent can game it.

This note extends `rust-quality.md` sections 6 and 9. It corrects two claims there (see section 2).

## How to read this

- **[V]** means confirmed today against the tool's own repository, crates.io (API or sparse index), the GitHub API, or official docs. The source is named.
- **[U]** means UNVERIFIED: recall, a search summary only, or a page that did not answer.
- "Verified" covers version, date, flags and documented behavior. **No tool was installed or run on Rust code.** Speed, false-positive rates and Rust parsing quality are open spikes.
- Tiers: **fast** runs after every edit batch and takes under about 30 s. **full** runs before a commit or PR. **scheduled** runs nightly or weekly.
- Every check runs as `cargo xtask <step>`. The xtask spawns the tool with `std::process::Command`, checks that `<tool> --version` matches a pin in `tools.toml`, reads the JSON output with `serde`, and prints one summary line per finding.

## 1. Terms

- **Clone**: two or more code fragments that are the same or similar. A **clone class** is the set of all copies.
- **Token**: the smallest unit a lexer produces (keyword, name, literal, operator). Token-based detectors compare token sequences.
- **AST** (abstract syntax tree): the parsed structure of code. AST-based detectors compare trees, not text.
- **Type 1 clone**: identical code except whitespace, layout and comments.
- **Type 2 clone**: as type 1, but names, literals and types may differ.
- **Type 3 clone**: as type 2, but statements are added, removed or changed.
- **Type 4 clone**: different code that computes the same result.
  - Source for types 1 to 4: Roy, Cordy and Koschke, "Comparison and evaluation of code clone detection techniques and tools", Science of Computer Programming, 2009. Type 3 wording is often credited to Bellon et al., IEEE TSE 2007. [U: definitions read in secondary sources (PeerJ CS-49, arXiv 2006.15682); original not read.]
- **Consistent renaming**: a type 2 match where each name maps to exactly one name on the other side. `d = a + b` matches `s = p + q` but not `x = x + x`. This removes many false type 2 matches (jscpd docs, [V]).
- **Fingerprint**: a hash of a code fragment (or of a subtree). Equal fingerprints mean equal fragments after normalization.
- **Baseline**: a stored list of fingerprints of clones that already exist. A gate on a baseline fails only on new findings.
- **Ratchet**: a threshold that may only move toward stricter values. Each tightening is a reviewed config change.
- **Jaccard index**: `|A and B| / |A or B|` for two sets of fingerprints (shared items over all items).
- **Dice coefficient**: `2 * |A and B| / (|A| + |B|)`.
- **TSED** (tree similarity of edit distance): `max(1 - d / max(n1, n2), 0)`, where d is the tree edit distance and n1, n2 are node counts. Song et al., ACL 2024, arXiv 2404.08817 [V].
- **Embedding**: a vector a model computes for a piece of code. **Cosine similarity** of two vectors is the cosine of the angle between them, from -1 to 1.
- **SARIF**: a standard JSON format for static analysis results. GitHub code scanning reads it.
- **Clippy groups**: `correctness`, `suspicious`, `style`, `complexity`, `perf` are on by default. `pedantic`, `restriction`, `nursery` (unfinished lints) and `cargo` are opt-in.
- **Duplicated lines density**: duplicated lines / lines × 100 (SonarQube metric definition [V]).
- **Dead code**: code that no live path reaches. **Unused code**: code that exists but nothing calls at run time. The first is static; the second needs run-time data.
- **Closed world**: the analysis assumes the workspace contains every caller. Then a `pub` item that no workspace crate uses is dead. A published library cannot assume this.
- **SCIP**: a code index format (symbols, definitions, references) that rust-analyzer can emit with `rust-analyzer scip`.
- **SATD** (self-admitted technical debt): a comment where the author admits a shortcut, such as `TODO`, `FIXME` or `HACK`.
- **Stale feature flag**: a flag whose value no longer changes in practice, so one branch is dead.

## 2. What changed since `rust-quality.md`

1. **jscpd is now a Rust tool.** jscpd 5.x is a Rust engine published on crates.io as `jscpd` 5.4.3 (2026-11-08) [V crates.io; `kucherenko/jscpd` README]. `cargo install jscpd --locked` installs the `jscpd` and `cpd` binaries. It is no longer a Node-only CI tool. The npm package ships the same binary. Do not confuse it with the crate `jscpd-rs` 0.1.12 (2026-06-03, 5 stars), a separate port of the v4 behavior [V crates.io, README].
2. **A Rust-aware clone detector exists.** `rust-quality.md` said none was found. jscpd 5.x parses Rust functions with tree-sitter for `--similarity` [V docs/rust.md]. `cargo-dupes` parses Rust with `syn` [V README]. `similarity-rs` uses tree-sitter [V README].
3. **Cargo now reports unused dependencies.** Rust 1.100.0 (2026-11-12) added the Cargo lint `unused_dependencies`, warn by default [V blog.rust-lang.org/2026/11/12/Rust-1.100.0]. It skips `[dev-dependencies]`. cargo-shear is still needed for dev-dependencies and unlinked files.
4. **Cargo warns about lint inheritance.** The Cargo lint `missing_lints_inheritance` (suspicious, warn) flags a member without a `[lints]` table when `[workspace.lints]` exists [V Cargo lints reference]. That member does not inherit a workspace `deny` either. Whether a warn-level Cargo lint can fail CI is spike 3. Keep check (c) of `xtask check-arch` until then.
5. **rustc has `dead_code_pub_in_binary`.** It is allow by default. It reports unused `pub` items in executable crates [V rustc allowed-by-default listing]. First stable version: [U].
6. **A closed-world `pub` checker exists.** `cargo-hawk` (Astral) reports unused and over-wide `pub` items across a workspace [V]. It is experimental and pinned to Rust 1.100.0 (measure 11).

## 3. What the evidence says

### 3.1 Duplication

- **Clones can cause faults.** Juergens, Deissenboeck, Hummel and Wagner, "Do code clones matter?", ICSE 2009. Inconsistent changes to clones were frequent and caused a significant number of faults [V arXiv 1701.05472 abstract]. Their poster says about half of unintended inconsistencies were faults [U, search summary only].
- **Clones are not always harmful.** Kapser and Godfrey, "Cloning considered harmful considered harmful", EMSE 2008, DOI 10.1007/s10664-008-9076-6. Many clones were deliberate and reasonable [U: search summary].
- **Clones were not more buggy in one study.** Rahman, Bird and Devanbu, "Clones: what is that smell?", MSR 2010 and EMSE 2012. Most bugs were not tied to clones [U: search summary; the PDF did not decode].
- **Decision this supports:** do not gate on total duplication of legacy code. Gate on **new** clones, where the risk is an agent copying code it later edits in one place only. The Juergens result is about inconsistent edits, which is exactly that risk.

### 3.2 Duplication thresholds used in industry

| Source | Minimum block | Threshold | Basis |
|---|---|---|---|
| SIG maintainability model (Heitlager, Kuipers, Visser, QUATIC 2007) | 6 equal lines, leading spaces ignored | rank `++` at 0 to 3%, `+` at 3 to 5%, `o` at 5 to 10%, `-` at 10 to 20%, `--` above 20% | "based on experience" with client systems [V, read from the paper PDF] |
| SonarQube metric | 100 tokens over at least 10 lines (non-Java); 10 statements (Java) | Sonar way gate: duplication on new code at most 3.0%, skipped under 20 new lines | vendor default [V docs.sonarsource.com] |
| PMD CPD | docs examples use `--minimum-tokens 100`; default not confirmed | none | [V examples in pmd `cpd.md`; default U] |
| jscpd 5.x defaults | 50 tokens, 5 lines | no threshold unless `--threshold` | [V docs/rust.md] |
| Super Linter, MegaLinter | jscpd defaults | `threshold: 0` | [V jscpd README] |
| Workspace `.jscpd.json` today | 80 tokens, 8 lines | 3% | [V, `rust-quality.md`] |

No source ties a percentage to defect rates. The 3% number has two independent origins (SIG experience and the Sonar default). The block sizes are conventions.

### 3.3 Dead code

- Romano, Vendome, Scanniello and Poshyvanyk, "A multi-study investigation into dead code", IEEE TSE 46(1), 2020, DOI 10.1109/TSE.2018.2842781. Interviews and four experiments. The authors conclude developers need to avoid dead code and call for detection tools [U: search summary of the abstract]. Effect sizes: [U], the PDF did not load.
- Eder et al., "How much does unused code matter for maintenance?", ICSE 2012. Two-year industrial case study using run-time data. A secondary source quotes 25% of methods never used [U].
- Google "Sensenmann" deletes code that no binary links to and binaries with no recent use. It sends over 1000 deletion changes a week [U: search summary of Google Testing Blog, April 2023].
- Meta SCARF combines static, run-time and application analysis to find dead code and opens changes for review [U: search summary of engineering.fb.com, 2023-10-24].
- **Decision this supports:** static dead code is cheap to gate. Run-time "unused" needs usage data, so it stays a report.

### 3.4 Unused dependencies

- Soto-Valero et al., `A comprehensive study of bloated dependencies in the Maven ecosystem`, EMSE 2021, arXiv 2001.07808. The study covers 9,639 artifacts and 723,444 dependency relationships; 75.1% were bloated [V arXiv abstract]. Most bloat is transitive; 2.7% of direct ones [U: search summary].
- **Decision:** only direct dependencies are in our control. Gate on those. Transitive bloat shows up as unused dependency features (measure 17).

### 3.5 TODO debt and feature flags

- Potdar and Shihab, ICSME 2014, introduced SATD. Bavota and Russo, MSR 2016, studied 159 projects and found SATD grows and persists [V bibliographic; removal percentages U].
- Uber Piranha removes code behind stale flags. Uber reports about 2000 flags removed [U: search summary of the Uber blog, 2020-03-17]. PolyglotPiranha is described in a PLDI 2024 paper, DOI 10.1145/3656429 [V link in repo README].
- **Decision:** a TODO without an owner and an issue rots. Require an issue key on every TODO and gate on that, not on the count.

## 4. Duplication measures

### Measure 1. Exact clones (type 1) on new code

1. **Definition.** A clone is a run of at least `min-tokens` tokens and `min-lines` lines that appears twice. jscpd hashes token windows with a rolling Rabin-Karp hash. A **new clone** is one whose fingerprint is absent from the base branch.
2. **Evidence.** Inconsistent edits to clones cause faults (Juergens 2009). Weakness: many clones are harmless (Kapser 2008, Rahman 2010). Token windows miss macro-generated copies.
3. **Tool.** jscpd 5.4.3, 2026-11-08, `https://github.com/kucherenko/jscpd`, crates.io `jscpd`. Active: last push 2026-11-27, 6.6k stars [V].
4. **xtask call.**
   - Fast: `jscpd --changed --baseline target/jscpd/head-baseline.json --fail-on-new-clones --min-tokens 50 --min-lines 6 --reporters json,ai --output target/jscpd crates/`. Without `--baseline`, `--changed` writes `.jscpd-baseline.json` at the repository root [V].
   - Full: `jscpd --baseline-from-ref origin/main --fail-on-new-clones --reporters json,sarif --output target/jscpd crates/`.
   - Output: `target/jscpd/jscpd-report.json` with per-clone `kind`, `isNew`, and `statistics` (`newClones`, `newDuplicatedLines`) [V]. Exit 1 when a gate fires, 2 on a bad flag [V].
5. **Threshold.** New clones: 0 in non-test code. Total density: at most 3% (SIG rank `++` and Sonar new-code default). Block: 6 lines (SIG) and 50 tokens (jscpd default). These are conventions, not defect-calibrated numbers.
6. **Tier.** Fast (`--changed`) and full (`--baseline-from-ref`).
7. **Gate.** Gate on new clones, because that is the cheap moment to extract a helper. Report total density, because legacy clones are often benign.
8. **Gaming and counter-measure.**
   - Commit first, so `--changed` sees a clean tree and reports nothing: the full tier compares against `origin/main`, not HEAD.
   - Rename names so the copy is type 2: run measure 2 in the same step.
   - Wrap the copy in `// jscpd:ignore-start`: count markers in the suppression inventory (measure 21).
   - Split a copy into pieces under 50 tokens: lower `min-tokens` on changed files only, and run measure 3.
   - Move the copy into `tests/` or a path in `ignore`: protect `.jscpd.json` with the suppression inventory.
   - Hide the copy inside `macro_rules!` bodies: jscpd sees one macro body. Count new `macro_rules!` definitions in the diff (measure 21).

### Measure 2. Renamed clones (type 2) on new code

1. **Definition.** Same as measure 1 after replacing each name with `$id` and each literal with `$str` or `$num`. Consistent renaming is the default for `--ignore-identifiers` in 5.x [V].
2. **Evidence.** Renamed copies are the clones most likely to drift. Weakness: lists of imports and match arms produce false matches; jscpd measured that half of blind matches had no one-to-one name mapping on 24 projects [V docs; vendor-run study].
3. **Tool.** jscpd 5.4.3 with `--ignore-identifiers --ignore-literals --kind renamed` [V].
4. **xtask call.** `jscpd --baseline-from-ref origin/main --ignore-identifiers --ignore-literals --kind exact,renamed --fail-on-new-clones --reporters json`. Keep a separate baseline per mode; the docs say fingerprints differ [V].
5. **Threshold.** No evidence-based threshold, start report-only and ratchet. Proposed target after two weeks: 0 new renamed clones of at least 70 tokens.
6. **Tier.** Full.
7. **Gate.** Report-only at first, because Rust `match` arms and builder chains may match often. Promote to gate after the spike measures noise.
8. **Gaming.** Reorder statements or insert a no-op line: run measure 3 with `--max-gap-lines 2`. Change one call name: function similarity (measure 3) keeps called names, so it still scores high when only locals differ.

### Measure 3. Near-miss clones (type 3)

1. **Definition.** jscpd offers two scores.
   - `gap`: matched tokens divided by tokens of the longer merged span, after merging exact pieces with at most N unmatched lines between them.
   - `ast`: the Jaccard index of subtree fingerprints of two normalized function trees. Called function names and operators are kept; local names and literals become markers [V].
   - cargo-dupes uses the Dice coefficient over normalized `syn` trees. similarity-rs uses TSED.
2. **Evidence.** Bellon et al. 2007 and later benchmarks show type 3 detectors disagree a lot, and the similarity cut-off is a free choice [U, secondary]. Weakness: high false positives on short functions and trait impls.
3. **Tools.**
   - jscpd 5.4.3 `--max-gap-lines`, `--similarity 0.8`, `--min-nodes 20`. Rust units are functions with a body, excluding `#[test]` and `#[cfg(test)]` modules [V].
   - cargo-dupes / code-dupes 0.2.1, 2026-02-17, `https://github.com/mpecan/cargo-dupes`. Defaults: `min_nodes` 10, similarity 0.8. `check --max-exact N`, `--max-exact-percent P`; exit 0, 1 over threshold, 2 error; `--format json` [V README]. Low activity: last push 2026-03-06, 10 stars.
   - similarity-rs 0.5.0, 2026-04-11, `https://github.com/mizchi/similarity`. TSED threshold 0.85, `--min-tokens` 30, `--fail-on-duplicates` exits 1 [V source `main.rs`]. No JSON output in its config struct [V `config.rs`]. Marked "Beta, not production-tested" in its README.
   - rustqual 1.8.3, 2026-09-24: rule `DRY-001` flags functions at 95% token similarity, `DRY-003` flags 6-line fragments [V book `code-reuse.md`]. 17 stars.
4. **xtask call.** `jscpd --max-gap-lines 2 --similarity 0.8 --kind gap,ast --reporters json crates/`. Parse `kind`, `similarity`, `method`. Use cargo-dupes only if the spike shows jscpd's Rust trees are weak.
5. **Threshold.** No evidence-based threshold, start report-only and ratchet. Start at 0.8 (jscpd and cargo-dupes default).
6. **Tier.** Full for changed files; scheduled for the whole tree.
7. **Gate.** Report-only. Two tools give different scores for the same pair, so a fixed bar is arbitrary.
8. **Gaming.** Add filler statements to drop the score: the gap merge counts matched tokens, so filler dilutes the score only slightly. Call a renamed helper: AST similarity keeps call names, so this works. Counter: a reviewer agent reads the scheduled report, and the top pairs become refactor tasks.

### Measure 4. Semantic clones (type 4)

1. **Definition.** Cosine similarity of code embeddings of two functions. jscpd `--semantic` with the CodeRankEmbed model (548 MB, SHA-256 pinned). Calibrated defaults: 0.6375 within one language, 0.4125 across languages [V].
2. **Evidence.** No peer-reviewed defect link found. Embedding scores are similarity, not proof (jscpd docs). Weakness: model-dependent, slow, large download.
3. **Tool.** jscpd 5.4.3 `--semantic` (experimental) [V].
4. **xtask call.** `jscpd --semantic --semantic-scope same --reporters json crates/` after `jscpd --semantic-download` in a cached CI step.
5. **Threshold.** No evidence-based threshold, start report-only and ratchet. Use the model's calibrated values.
6. **Tier.** Scheduled (weekly).
7. **Gate.** Report-only. A model score cannot fail a build without a human check.
8. **Gaming.** Not a gate, so low incentive. Risk: the tool sends code to an embeddings API if `--semantic-url` is set. Allow only the local provider.

### Measure 5. Local duplication lints (clippy)

1. **Definition.** Same-body branches and repeated conditions inside one function. Lints and groups on clippy master [V `rust-clippy/clippy_lints/src`]:
   - `ifs_same_cond` (correctness), `if_same_then_else` (style), `match_same_arms` (pedantic), `same_functions_in_if_condition` (pedantic), `branches_sharing_code` (nursery).
2. **Evidence.** These catch copy-paste slips inside a function. Weakness: `match_same_arms` fires on arms kept apart on purpose for readability; uv, ruff and monty allow it [V, `rust-quality.md`].
3. **Tool.** clippy, shipped with the pinned toolchain.
4. **xtask call.** `cargo clippy --workspace --all-targets --locked --message-format=json -- -D warnings`. Parse `compiler-message` records.
5. **Threshold.** Zero warnings.
6. **Tier.** Fast.
7. **Gate.** Gate `ifs_same_cond`, `if_same_then_else`, `same_functions_in_if_condition`. Gate `match_same_arms` with `#[expect(..., reason)]` as the escape. Keep `branches_sharing_code` report-only because nursery lints are not stable. To keep it out of the gate, leave it unset in `[workspace.lints.clippy]`. Run a second, non-gating pass `cargo clippy --message-format=json -- -A clippy::all -W clippy::branches_sharing_code` and only count its hits.
8. **Gaming.** `#[allow]` on the function: `allow_attributes = "deny"` forces `#[expect]` with a reason, and the inventory counts them.

### Measure 6. Repeated string literals

1. **Definition.** The same string literal of at least L characters appears N or more times in non-test code of one crate. This is the Sonar rule S1192 idea [U: default N = 3 from recall].
2. **Evidence.** None found for defects. Matters for this product: error codes and MCP method names are strings that must stay in sync.
3. **Tool.** No Rust tool found. Small xtask: walk files with `syn`, visit `LitStr` outside `#[cfg(test)]` and attributes, count per crate, report literals at or above N.
4. **xtask call.** `cargo xtask dup-literals --json`.
5. **Threshold.** No evidence-based threshold, start report-only and ratchet. Start with N = 3, L = 8.
6. **Tier.** Full.
7. **Gate.** Report-only. Log messages repeat on purpose.
8. **Gaming.** Build the string with `concat!` or `format!`: count literal fragments too.

### Measure 7. Duplicate dependency versions

1. **Definition.** A crate appears in `Cargo.lock` at more than one version.
2. **Evidence.** Longer builds and larger binaries. Weakness: often caused by third-party crates the project cannot fix.
3. **Tool.** cargo-deny 0.22.2, released 2026-11-27, `https://github.com/EmbarkStudios/cargo-deny`, active (push 2026-11-27, 2.5k stars) [V sparse index, GitHub]. Setting: `bans.multiple-versions = "deny"` with a `skip` list. clippy `multiple_crate_versions` is in group `cargo` [V].
4. **xtask call.** `cargo deny --locked --format json check bans`. `--format json` prints one JSON object per diagnostic line [V cargo-deny `docs/src/cli/common.md`].
5. **Threshold.** Zero unlisted duplicates.
6. **Tier.** Full.
7. **Gate.** Gate, because every exception is then a written `skip` entry.
8. **Gaming.** Add a `skip` entry: the suppression inventory requires a reason and a removal condition (codex rule in `rust-quality.md`).

## 5. Dead code and unused items

### Measure 8. Crate-local dead code (rustc)

1. **Definition.** rustc marks reachable items live, then everything they use, and reports the rest [U: `dead.rs` comment seen in a search summary]. Warn-by-default lints in the `unused` group include `dead_code`, `unused_imports`, `unused_variables`, `unused_mut`, `unused_assignments`, `unused_macros`, `unreachable_code`, `unreachable_patterns` [V warn-by-default listing].
2. **Evidence.** Romano et al. 2020 (section 3.3). Weakness: per crate only; a `pub` item in a library is always live.
3. **Tool.** rustc on the pinned toolchain.
4. **xtask call.** Part of the clippy step. Also raise these allow-by-default lints in `[workspace.lints.rust]`: `unused_macro_rules`, `unused_lifetimes`, `unused_qualifications`, `redundant_imports`, `unused_import_braces`, `unused_extern_crates` [V allowed-by-default listing]. All are `warn`, which `-D warnings` turns into failures.
5. **Threshold.** Zero.
6. **Tier.** Fast.
7. **Gate.** Gate. The compiler has full name resolution, so false positives are rare.
8. **Gaming.**
   - Rename to `_name` to silence the lint: no lint catches an unused `_` item. The inventory (measure 21) counts new `_`-prefixed items and bindings. Clippy `used_underscore_items` only catches the opposite case, a `_` item that is used.
   - `#[allow(dead_code)]`: denied by `allow_attributes`.
   - Make it `pub`: caught by measures 9, 10 and 11.
   - Move it under `#[cfg(test)]`: hawk reports test-only items with `test_only` flags [V hawk `docs/usage.md`]. cargo-shear does not help here; it counts `cfg(test)` uses as normal use [V shear README].

### Measure 9. Unused `pub` items in binaries

1. **Definition.** `dead_code_pub_in_binary`: a `pub` item in an executable crate that nothing uses. In a binary, `pub` cannot reach any other crate [V].
2. **Evidence.** Same as measure 8. Weakness: only binary crates.
3. **Tool.** rustc.
4. **xtask call.** `dead_code_pub_in_binary = "deny"` in the binary crate's `[lints.rust]` or the workspace table.
5. **Threshold.** Zero.
6. **Tier.** Fast.
7. **Gate.** Gate.
8. **Gaming.** Move logic into a library crate where `pub` is always live: measure 11 covers the workspace.

### Measure 10. `pub` items not reachable outside their crate

1. **Definition.** `unreachable_pub`: an item marked `pub` inside a private module, so nothing outside the crate can name it [V].
2. **Evidence.** Intent and reality differ; agents mark everything `pub` to fix compile errors. Weakness: noisy on old code, so rustc keeps it allow by default.
3. **Tool.** rustc. uv and ruff already set it to `warn` [V `rust-quality.md`].
4. **xtask call.** `unreachable_pub = "warn"` plus `-D warnings`.
5. **Threshold.** Zero.
6. **Tier.** Fast.
7. **Gate.** Gate. Do not also enable clippy `redundant_pub_crate` (nursery); it pushes the other way [U: conflict from recall].
8. **Gaming.** Re-export with `pub use` from the crate root to make it reachable: measure 11 then reports it as unused across the workspace.

### Measure 11. Workspace-wide unused `pub` (closed world)

1. **Definition.** Start from the production targets. Walk every reference across all workspace crates. A `pub` item that nothing reaches is dead. A `pub` item used only inside its own crate can be `pub(crate)`.
2. **Evidence.** rustc and clippy cannot do this; clippy closed the request because it does not do workspace analysis (rust-clippy issue 5828, cited by cargo-workspace-unused-pub [V]). Weakness: wrong for crates published for outside users.
3. **Tools.**
   - **cargo-hawk 0.1.18**, 2026-11-16, `https://github.com/astral-sh/hawk` [V crates.io, GitHub release]. Last push 2026-11-17, 346 stars. Lints: `hawk::dead_public`, `hawk::unnecessary_public`, `hawk::unnecessary_restricted_visibility`, optional `hawk::unnecessary_crate_visibility`. Uses `rustc_private` as a `RUSTC_WORKSPACE_WRAPPER`. Models tests, benches, examples and doctests apart from production. `--fix` through `cargo fix`. `--output-format=json` with `schema_version` 5 [V `docs/usage.md`]. The README says it is experimental, written by an AI agent, "use at your own risk".
   - **Constraint:** pinned to Rust **1.100.0**. `rust-quality.md` pins the workspace to 1.100.1. Run it as `cargo +1.100.0 hawk check`. Installing from crates.io needs `RUSTC_BOOTSTRAP=1`; the prebuilt path is a `curl | sh` installer. Both conflict with a strict install policy.
   - warnalyzer: crates.io 0.2.0 from 2021-05-20; the repo (last push 2024-09-10) has a SCIP backend that works on stable [V README]. Not released; stale.
   - cargo-workspace-unused-pub 0.1.0 (crates.io 2025-02-25): SCIP plus text search, methods only [V README]. Stale.
   - rustqual 1.8.3 `DRY-002` and `DRY-006`: name-based call graph from `syn`, no type resolution [V book].
   - unused-pub 0.1.3 (2026-01-23): single crate, 1 star [V crates.io].
   - Stable fallback with no extra tool: measures 9 and 10.
4. **xtask call.** `cargo +1.100.0 hawk check --manifest-path Cargo.toml --output-format=json -D warnings > target/hawk.json`. Declare production targets in `hawk.toml` with a `reason` each.
5. **Threshold.** Zero `dead_public` once adopted. No evidence-based threshold for `unnecessary_public`; start report-only.
6. **Tier.** Scheduled at first (separate toolchain, full build). Full tier later if the spike shows it fits in the PR budget.
7. **Gate.** Report-only until the spike passes, because the tool is experimental and toolchain-coupled. Then gate `dead_public` only.
8. **Gaming.** Call the item from a test: hawk models tests apart and flags `test_only` items. Add an override in `hawk.toml`: overrides carry a `reason`; the inventory counts them. Add a fake production target: `[[production]]` entries are protected config.

### Measure 12. Unlinked source files

1. **Definition.** A `.rs` file under a crate that no `mod` declaration reaches, or an empty file.
2. **Evidence.** Unlinked files are never compiled, so they rot silently. Also they keep dependencies "used" for cargo-shear [V shear README].
3. **Tools.** cargo-shear 1.14.1 reports unlinked and empty files as warnings [V]. cargo-modules 0.28.0 `orphans` does the same per crate [V README].
4. **xtask call.** Part of the cargo-shear step (measure 16) with `--deny-warnings --format=json`.
5. **Threshold.** Zero.
6. **Tier.** Fast.
7. **Gate.** Gate.
8. **Gaming.** Add the file to `ignored-paths`: shear reports redundant ignores, and the inventory counts entries.

### Measure 13. Unreferenced snapshot files

1. **Definition.** An `insta` snapshot file that no test asserted in the last run.
2. **Evidence.** Stale snapshots hide removed tests. No study found.
3. **Tool.** cargo-insta 1.49.0, released 2026-10-03, `https://github.com/mitsuhiko/insta`, active (push 2026-11-28, 3k stars) [V sparse index, GitHub]. Flag `test --unreferenced=reject` (values `ignore`, `warn`, `reject`, `delete`, `auto`; default `ignore`) [V insta.rs/docs/cli].
4. **xtask call.** `cargo insta test --workspace --unreferenced=reject`.
5. **Threshold.** Zero.
6. **Tier.** Full.
7. **Gate.** Gate.
8. **Gaming.** Delete the test and the snapshot together: mutation testing and coverage catch the lost assertion, not this check.

### Measure 14. Zero-coverage functions (run-time hint)

1. **Definition.** Functions with execution count 0 in the test run, from `cargo llvm-cov --json`.
2. **Evidence.** Eder et al. 2012 and Sensenmann use run-time liveness. Weakness: tests are not production, so zero coverage means "untested", not "dead".
3. **Tool.** cargo-llvm-cov 0.9.2, released 2026-11-20, `https://github.com/taiki-e/cargo-llvm-cov`, active (push 2026-11-27) [V sparse index, GitHub].
4. **xtask call.** `cargo llvm-cov nextest --workspace --json --output-path target/cov.json` (`--json` and `--output-path` [V README]); list functions with `count == 0` that are not `#[cfg(test)]`. The JSON field layout is LLVM's export format [U].
5. **Threshold.** No evidence-based threshold, start report-only and ratchet.
6. **Tier.** Scheduled.
7. **Gate.** Report-only. It feeds the coverage and dead-code reviews.
8. **Gaming.** Call the function from a test with no assert: mutation testing catches it.

### Measure 15. Stale suppressions

1. **Definition.** An `#[expect(lint)]` that no longer fires (`unfulfilled_lint_expectations`, warn by default [V]). Also ignore entries that suppress nothing: cargo-shear reports redundant `ignored` entries [V]; cargo-unused-deps reports stale `allowed` names [V].
2. **Evidence.** A dead suppression is dead code in config.
3. **Tool.** rustc; cargo-shear 1.14.1.
4. **xtask call.** Part of the clippy and shear steps.
5. **Threshold.** Zero.
6. **Tier.** Fast.
7. **Gate.** Gate.
8. **Gaming.** Switch to `#[allow]`: denied by `allow_attributes`.

## 6. Unused dependencies and features

### Measure 16. Unused direct dependencies

1. **Definition.** A declared dependency that no compiled unit (or no source reference) uses.
2. **Evidence.** Soto-Valero 2021 (section 3.4). Weakness: each tool sees a different slice.
3. **Tools.**
   - **Cargo lint `unused_dependencies`** (Rust 1.100, style, warn). Uses rustc results after macro expansion. Fires only when every target that could use the entry was built. Skips `[dev-dependencies]` even with `--all-targets` [V Cargo lints reference].
   - **Cargo lint `unused_workspace_dependencies`** (suspicious, warn): `[workspace.dependencies]` entries no member inherits [V].
   - **cargo-shear 1.14.1**, 2026-11-13, `https://github.com/Boshen/cargo-shear`, active (push 2026-11-28) [V]. Parses source with rust-analyzer's parser, checks dev-dependencies, misplaced dependencies, unlinked files. Does not evaluate `cfg`. Misses macro-generated uses unless `--expand` (nightly). `--format=json`; exit 0, 1 issues, 2 error [V README]. Used by uv, ruff, codex, zed [V `rust-quality.md`].
   - cargo-machete 0.10.1, 2026-11-15: regex-based, fast, imprecise, `--json`, `--with-metadata` [V README]. Not needed next to shear.
   - cargo-udeps 0.1.61, 2026-04-29: needs nightly to run; known misses [V README]. Skip.
   - cargo-unused-deps 0.3.0, 2026-11-26, Microsoft `ox-tools`: aggregates rustc's `unused_crate_dependencies` across all units of a package, including doctests. Package checks need nightly [V README]. 29 stars, very new.
4. **xtask call.**
   - In `[workspace.lints.cargo]`: `unused_dependencies = "deny"`, `unused_workspace_dependencies = "deny"`, `missing_lints_inheritance = "deny"`. Run `cargo check --workspace --all-targets --locked`. Whether `-D warnings` on clippy also covers Cargo lints: [U]; the manifest `deny` avoids the question for members that inherit.
   - `cargo shear --deny-warnings --format=json`.
5. **Threshold.** Zero.
6. **Tier.** Fast (shear is static and does not compile). The Cargo lint runs inside the normal check.
7. **Gate.** Gate both. They cover different gaps: Cargo sees macros, shear sees dev-dependencies and all `cfg` branches.
8. **Gaming.** Add `use foo as _;`: grep for `as _;` on extern crates in the diff. Add the crate to `ignored`: inventory. Move it to `target."cfg(false)".dependencies` (the Cargo docs suggest this for version pins): inventory flags new `cfg(false)` tables.

### Measure 17. Unused dependency features

1. **Definition.** A feature enabled on a dependency that the build does not need. cargo-unused-features removes each enabled feature in turn and recompiles; if it still compiles, the feature is a candidate [V README].
2. **Evidence.** Transitive bloat dominates (Soto-Valero 2021). Weakness: a feature can change behavior without breaking the build, so "compiles" is not "unused" (tool README says so).
3. **Tools.** cargo-unused-features 0.2.0, 2023-08-06, last push 2025-02-02: stale [V]. cargo-features-manager 0.12.0, 2026-04-06, hosted on tangled.org [V version only; behavior U].
4. **xtask call.** `unused-features analyze --workspace <path> --report-dir target/unused-features` writes `report.json` (`-w, --workspace` takes a path) [V `src/subcommands/analyze.rs`]. Never run `prune` in CI.
5. **Threshold.** No evidence-based threshold, start report-only and ratchet.
6. **Tier.** Scheduled (one compile per feature; the author reports about an hour for 50 crates).
7. **Gate.** Report-only. Removal needs a human, because behavior can change.
8. **Gaming.** Not a gate.

### Measure 18. Unused own Cargo features and stale feature flags

1. **Definition.**
   - Unused Cargo feature: a feature declared in a workspace crate that no `cfg(feature = "x")`, `cfg_attr`, `cfg!`, other feature list, or dependent manifest references.
   - Stale runtime flag: a flag in the project's flag registry past its expiry date.
2. **Evidence.** Piranha shows stale flags pile up at scale (Uber, section 3.5). Weakness: a feature can exist for downstream users only.
3. **Tools.**
   - **No Rust tool found** for declared-but-unreferenced features. rustc `unexpected_cfgs` (warn) checks the inverse: a `cfg` naming an undeclared feature [V].
   - cargo-hack 0.6.46 `--each-feature` proves each feature builds, not that it is used [V `rust-quality.md`].
   - PolyglotPiranha v0.4.9 (2026-10-20, written in Rust, PyPI `polyglot-piranha`). Its CLI help lists `java`, `swift`, `py`, `kt`, `go`, `tsx`, `ts`. **Rust is not listed** [V POLYGLOT_README]. The README says new languages are unlikely.
   - ast-grep 0.51.3 (2026-11-16) can rewrite Rust with tree-sitter patterns, so it can delete a dead flag branch [V crates.io; Rust rule support U].
   - **xtask algorithm (in words):** read `cargo metadata` for each workspace package's `features`. Parse every source file with `syn`. Collect feature names from `cfg` predicates in attributes, `cfg!` macros and `cfg_attr`. Add names referenced by other features (`"dep:x"`, `"crate/x"`) and by dependent manifests. Exempt forwarding features, whose value list is non-empty (for example `tls = ["dep:x", "y/z"]`), because they act through other crates. Report each remaining declared feature with no reference. For runtime flags, keep `flags.toml` with `name`, `owner`, `issue`, `expires`; fail when today is past `expires`, and when a flag name in code is missing from the file.
4. **xtask call.** `cargo xtask unused-features --json` and `cargo xtask flags --json`.
5. **Threshold.** Zero unreferenced features; zero expired flags. Proposed expiry: 90 days from creation [no evidence; Uber treats flags at 100% rollout as stale].
6. **Tier.** Fast (static scan, no compile).
7. **Gate.** Gate expired flags from day one; the registry is exact. Start unreferenced features as report-only, because the check is unbuilt and its noise is untested (spike 10). Gate after the spike.
8. **Gaming.** Push the expiry date forward: the inventory diff flags changed `expires` values. Reference the feature in a dummy `cfg`: the `cfg` block must contain code; report empty `cfg` blocks.

## 7. Comment debt

### Measure 19. TODO debt (SATD)

1. **Definition.** Count of comments matching `TODO|FIXME|HACK|XXX`. Policy check: each must have the form `TODO(GHA-123): text`, where the key matches the tracker's pattern.
2. **Evidence.** SATD is common and persists (Potdar and Shihab 2014; Bavota and Russo 2016). Weakness: counting rewards deleting the note, not paying the debt.
3. **Tools.**
   - clippy `todo` and `unimplemented` (restriction) catch the macros only, not comments [V].
   - todo-tree 1.1.1, 2026-08-11, `https://github.com/alexandretrotel/todo-tree`: tags, JSON output, `.todorc` config [V README]. Exit code on findings: [U].
   - todo-or-die 0.1.2: last push 2021-09-17, stale [V]. Do not use.
   - Small xtask: line scan of comments in `.rs`, `.toml`, `.md`, with the regex above.
4. **xtask call.** `cargo xtask todo --json`. Optional cross-check against the tracker on a schedule: fail when a referenced issue is closed.
5. **Threshold.** Zero TODOs without an issue key. Total count: report and ratchet down.
6. **Tier.** Fast for the format check; scheduled for the closed-issue check.
7. **Gate.** Gate on format. Report the count.
8. **Gaming.** Rephrase as `NOTE:` or "later": the regex also matches `later`, `temporary`, `workaround` in report mode. Cite a fake issue key: the scheduled check resolves keys.

### Measure 20. Commented-out code

1. **Definition.** A run of consecutive `//` or `/* */` comments (not `///` or `//!` docs) whose text parses as Rust items, statements or an expression.
2. **Evidence.** SonarSource rule S125 and ruff `ERA001` exist because commented code rots. Both report false positives on prose that looks like code. Sources: ruff rule page and issue 4845 [V]; Sonar community threads [U, search summary]. No defect study found.
3. **Tool.** **No Rust tool found.** Clippy's `lint-commented-code` option only controls whether `collapsible_if` fires when comments exist [V `clippy_config/src/conf.rs`]. xtask algorithm, in steps:
   - Group consecutive line comments and strip the markers. Skip doc comments and fenced examples.
   - Try `syn::parse_str` as `File`, then as `Block` contents, then as `Expr`.
   - Flag a group when parsing succeeds and it has a `;`, `{`, `let` or `fn` token, or spans 2 or more lines.
   - Allow `// code-comment: <reason>` as an escape.
4. **xtask call.** `cargo xtask commented-code --changed --json`.
5. **Threshold.** Zero on changed lines.
6. **Tier.** Fast.
7. **Gate.** Report-only for two weeks to measure false positives, then gate on changed lines. Agents often leave old code in comments, so this check pays off.
8. **Gaming.** Break the code so it no longer parses, for example by a word at the start of each line. Counter: also flag groups where more than half the lines end with `;` or `{`. Use the escape: inventory counts escapes.

## 8. Cross-cutting

### Measure 21. Suppression inventory

1. **Definition.** For the diff against the base branch, count every added or changed escape hatch:
   - Code markers: `#[expect]`, `jscpd:ignore-start`, `// code-comment:` escapes, new `macro_rules!`, new `as _;` extern uses, new `_`-prefixed items and bindings.
   - Config entries: `.jscpd.json` ignore globs and thresholds, `[*.metadata.cargo-shear]` entries, `hawk.toml` overrides, `deny.toml` skips and ignores, `flags.toml` expiry changes, new `target."cfg(false)"` dependency tables.
   - Harness changes: `tools.toml` pins and any gate config.
2. **Evidence.** Most gaming in this note goes through config, not code. No study found.
3. **Tool.** No tool. Small xtask: `git diff --unified=0 origin/main...HEAD`, regex per marker, a JSON list of hits.
4. **xtask call.** `cargo xtask suppressions --base origin/main --json`.
5. **Threshold.** Zero unexplained additions. Each addition needs a reason in the same line or entry.
6. **Tier.** Full.
7. **Gate.** Gate on missing reasons. Any change to gate config needs a human approval label, which the xtask checks through the PR metadata in CI.
8. **Gaming.** Edit the xtask itself: protect `xtask/` and `tools.toml` with the same rule (CODEOWNERS or the harness edit guard).

## 9. Ideas from other ecosystems

| Idea | Origin | Rust status | Worth building? |
|---|---|---|---|
| Unused files, exports, dependencies and enum members in one pass | Knip (JS), npm 6.49.0 [V] | hawk plus shear cover most of it | No. Combine existing tools. |
| Confidence score per dead-code finding | vulture (Python) 2.16 [V]; jscpd `basta` [V] | none | Yes, cheap: give each xtask finding a confidence so agents fix sure ones first. |
| "Why is this live?" explanation | Go `deadcode -whylive` (Go blog, 2023-12-12) [V] | hawk JSON has reasons [U detail] | Yes if hawk lacks it: one path from an entry point to the item saves review time. |
| Run-time liveness deletion | Google Sensenmann, Meta SCARF [U: search summaries] | none | Later: nexo's own usage telemetry of commands and MCP tools could flag unused tool adapters. Not before telemetry exists. |
| Duplicated string literals | Sonar S1192 [U] | none | Measure 6, report-only. |
| Code boundaries for clones (logic that must exist once) | jscpd "Boundaries" [V README] | jscpd covers Rust tokens | Yes: declare "auth checks live only in crate X". Spike. |
| Ratchet headroom | jscpd `--history` prints how far `--threshold` can tighten [V] | jscpd covers it | Yes: scheduled job proposes the tighter number. |
| Stale-flag codemods | Uber PolyglotPiranha [V] | Rust not listed | Only if nexo grows runtime flags; ast-grep is the base. |
| Dead code fed from compiler JSON | jscpd `--dead-code --rust-diagnostics` reads `cargo check --message-format=json` [V] | jscpd covers it | Optional: one health number across measures 8 to 12. |

## 10. Proposed xtask layout

- `cargo xtask check --tier fast`: clippy (measures 5, 8, 9, 10, 15), shear (12, 16), jscpd `--changed` (1), unused features and flags (18), TODO format (19), commented code (20).
- `cargo xtask check --tier full`: fast, plus jscpd baseline runs (1, 2, 3 report), dup literals (6), deny bans (7), insta unreferenced (13), suppression inventory (21).
- `cargo xtask check --tier scheduled`: hawk (11), semantic clones (4), whole-tree near-miss (3), zero-coverage (14), dependency features (17), TODO issue resolution (19).
- Install: `cargo binstall` where the crate publishes binstall metadata or release assets. Confirmed for jscpd (`[package.metadata.binstall]` in its `Cargo.toml`) and cargo-shear (README). For cargo-insta, cargo-deny and cargo-llvm-cov: [U]; fall back to `cargo install --locked`. hawk needs its own job with toolchain 1.100.0.

## 11. Summary table

| # | Measure | Aspect | Tool | Version (date) | Tier | Gate or report | Threshold | Verified |
|---|---|---|---|---|---|---|---|---|
| 1 | New exact clones | duplication | jscpd | 5.4.3 (2026-11-08) | fast, full | gate new; report total | 0 new; total at most 3%; 6 lines, 50 tokens | yes |
| 2 | New renamed clones | duplication | jscpd `--ignore-identifiers` | 5.4.3 | full | report, then gate | none; ratchet | yes |
| 3 | Near-miss clones | duplication | jscpd `--similarity`; alt cargo-dupes 0.2.1, similarity-rs 0.5.0 | 5.4.3 | full, scheduled | report | start 0.8 | yes (tools); Rust quality no |
| 4 | Semantic clones | duplication | jscpd `--semantic` | 5.4.3 | scheduled | report | model defaults | yes |
| 5 | Local duplicate branches | duplication | clippy | toolchain | fast | gate (nursery lint report) | 0 | yes |
| 6 | Repeated literals | duplication | xtask (`syn`) | n/a | full | report | start N 3, L 8 | no tool |
| 7 | Duplicate dependency versions | duplication | cargo-deny | 0.22.2 (2026-11-27) | full | gate | 0 unlisted | yes |
| 8 | Crate-local dead code | dead code | rustc lints | toolchain | fast | gate | 0 | yes |
| 9 | Unused `pub` in binaries | dead code | rustc `dead_code_pub_in_binary` | toolchain | fast | gate | 0 | yes (first version no) |
| 10 | Unreachable `pub` | visibility | rustc `unreachable_pub` | toolchain | fast | gate | 0 | yes |
| 11 | Workspace unused `pub` | dead code | cargo-hawk | 0.1.18 (2026-11-16) | scheduled | report, then gate `dead_public` | 0 after spike | docs only; experimental, not run |
| 12 | Unlinked files | unused files | cargo-shear | 1.14.1 (2026-11-13) | fast | gate | 0 | yes |
| 13 | Unreferenced snapshots | unused files | cargo-insta | 1.49.0 (2026-10-03) | full | gate | 0 | yes |
| 14 | Zero-coverage functions | dead code hint | cargo-llvm-cov | 0.9.2 (2026-11-20) | scheduled | report | none; ratchet | yes |
| 15 | Stale suppressions | dead config | rustc, cargo-shear | toolchain, 1.14.1 | fast | gate | 0 | yes |
| 16 | Unused dependencies | dependencies | Cargo lints + cargo-shear | Rust 1.100, 1.14.1 | fast | gate | 0 | yes |
| 17 | Unused dependency features | dependencies | cargo-unused-features | 0.2.0 (2023, stale) | scheduled | report | none; ratchet | yes |
| 18 | Unused own features, stale flags | dead config | xtask | n/a | fast | gate flags; report features, then gate | 0; flag expiry 90 days | no tool |
| 19 | TODO debt | comments | xtask; todo-tree | 1.1.1 | fast, scheduled | gate format; report count | 0 without issue key | yes (exit code no) |
| 20 | Commented-out code | comments | xtask (`syn`) | n/a | fast | report, then gate | 0 on changed lines | no tool |
| 21 | Suppression inventory | anti-gaming | xtask (`git diff`) | n/a | full | gate | 0 without reason | no tool |

## 12. Open spikes

1. **jscpd on Rust.** Run 5.4.3 on two Rust workspaces (for example uv and ripgrep clones). Measure time for `--changed` and full runs, and count false positives for `--ignore-identifiers` and `--similarity` on `match` arms, trait impls and builders.
2. **cargo-hawk fit.** Can it run with a workspace pinned to 1.100.1 through `cargo +1.100.0`? Build time, JSON schema, false positives on `pub use` re-exports and proc-macro output. Decide gate or drop.
3. **Cargo lint and `-D warnings`.** Confirm whether `RUSTFLAGS=-D warnings` or clippy `-D warnings` turns Cargo lints into errors, or only the manifest level does.
4. **First stable version of `dead_code_pub_in_binary`.** Confirm on 1.100.1 with one `cargo check`.
5. **Commented-out code xtask.** Prototype on a seeded corpus; target under 5% false positives before gating.
6. **cargo-dupes versus jscpd `--similarity`.** Same corpus, compare pairs found and time.
7. **cargo-unused-deps (Microsoft).** Does its doctest coverage find anything Cargo plus shear miss? It needs nightly.
8. **Paper numbers.** Read the full texts of Juergens 2009, Romano 2020, Eder 2012 and Bavota 2016 before quoting any figure from them in `docs/standards`.
9. **`redundant_pub_crate` versus `unreachable_pub` conflict.** Confirm on the pinned toolchain.
10. **Unused own Cargo features xtask.** Prototype on two workspaces; count findings that are real versus forwarding or downstream-only features. Gate only if noise is near zero.
11. **Install path.** Confirm binstall support for cargo-insta, cargo-deny and cargo-llvm-cov, and decide how hawk is installed without `curl | sh`.

## 13. Sources

- jscpd: `https://github.com/kucherenko/jscpd` README and `docs/rust.md` (read 2026-11-28); crates.io `jscpd`, `cpd-core`, `cpd-similarity`, `basta`.
- cargo-hawk: `https://github.com/astral-sh/hawk` README, `docs/usage.md`, `docs/architecture.md`; GitHub release 0.1.18.
- cargo-shear: `https://github.com/Boshen/cargo-shear` README.
- cargo-machete: `https://github.com/bnjbvr/cargo-machete` README. cargo-udeps: `https://github.com/est31/cargo-udeps` README.
- cargo-unused-deps: `https://github.com/microsoft/ox-tools/tree/main/crates/cargo-unused-deps` README.
- cargo-unused-features: `https://github.com/TimonPost/cargo-unused-features` README.
- warnalyzer: `https://github.com/est31/warnalyzer` README. cargo-workspace-unused-pub: `https://github.com/cpg314/cargo-workspace-unused-pub` README.
- cargo-dupes: `https://github.com/mpecan/cargo-dupes` README. similarity: `https://github.com/mizchi/similarity` README, `crates/similarity-rs/src/main.rs`, `config.rs`.
- rustqual: `https://github.com/SaschaOnTour/rustqual` README and `book/code-reuse.md`.
- todo-tree: `https://github.com/alexandretrotel/todo-tree` README. todo-or-die: `https://github.com/davidpdrsn/todo-or-die`.
- PolyglotPiranha: `https://github.com/uber/piranha` README and `POLYGLOT_README.md`; Uber blog `https://www.uber.com/blog/piranha/`.
- Rust 1.100.0 release post: `https://blog.rust-lang.org/2026/11/12/Rust-1.100.0/`. Cargo lints: `https://doc.rust-lang.org/stable/cargo/reference/lints.html`.
- rustc lint listings: `https://doc.rust-lang.org/rustc/lints/listing/allowed-by-default.html` and `warn-by-default.html`.
- Clippy master clone (lint groups, `conf.rs`), commit dated 2026-11-27.
- insta CLI: `https://insta.rs/docs/cli/`.
- SonarQube metrics and quality gates: `https://docs.sonarsource.com/sonarqube-server/user-guide/code-metrics/metrics-definition`, `.../introduction-to-quality-gates`.
- Heitlager, Kuipers, Visser, "A practical model for measuring maintainability", QUATIC 2007, `https://www.di.uminho.pt/~joost/publications/HeitlagerKuipersVisser-Quatic2007.pdf`.
- Juergens et al., ICSE 2009, arXiv 1701.05472. Kapser and Godfrey, EMSE 2008, DOI 10.1007/s10664-008-9076-6. Rahman, Bird, Devanbu, MSR 2010.
- Romano et al., IEEE TSE 2020, DOI 10.1109/TSE.2018.2842781. Eder et al., ICSE 2012, DOI 10.1109/ICSE.2012.6227109.
- Soto-Valero et al., EMSE 2021, arXiv 2001.07808. Song et al., ACL 2024, arXiv 2404.08817.
- Go deadcode: `https://go.dev/blog/deadcode`. Google Sensenmann: Google Testing Blog, April 2023. Meta SCARF: `https://engineering.fb.com/2023/10/24/data-infrastructure/automating-dead-code-cleanup/`.
- Ruff ERA001: `https://docs.astral.sh/ruff/rules/commented-out-code`. Sonar S125: `https://rules.sonarsource.com/` (RSPEC-125).
- Version checks: crates.io API and sparse index, GitHub API through `gh`, `npm view knip`, PyPI JSON for vulture.
