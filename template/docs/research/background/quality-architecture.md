# Architecture, coupling and API measures for the agent harness

Background research from the nexo project, dated 2026-11-28; kept unchanged. Links to nexo files may not resolve.

Status: research notes, 2026-11-28
Scope: which structural measures the `cargo xtask` harness computes, with which tool, at which tier, and which ones fail the build.
Companion: `rust-quality.md` covers lints, complexity, coverage, mutation and supply chain. This note covers structure only and corrects that note where tools changed.

## How to read this

- **[V]** means verified this session in a primary source: the tool's repository, crates.io API, docs.rs, the GitHub API, or the paper text. The source is named.
- **[U]** means UNVERIFIED. It comes from recall, a secondary summary, or a page that did not answer. Treat it as an open question.
- "Tool default" means a number the tool ships with. It is not evidence. Only a number with a cited study counts as evidence.
- Versions and dates come from the crates.io API and `gh api repos/<repo>/releases/latest` on 2026-11-28 [V].
- "Ratchet" means: record today's value in a committed baseline file; fail only when a change makes it worse; tighten the baseline when it improves.

### Terms used below

- **Crate graph**: the directed graph of workspace crates, where an edge A to B means A lists B in `[dependencies]`.
- **Module graph**: the same idea inside one crate, where an edge means one module names an item from another.
- **SCC** (strongly connected component): a set of nodes where each node can reach every other. A cycle is an SCC with more than one node, or a node with a self-edge.
- **DAG**: a directed graph with no cycles.
- **DSM** (design structure matrix): a square matrix where cell (i, j) is 1 when element i depends on element j.
- **rustdoc JSON**: a machine-readable dump of a crate's items that rustdoc emits. Its format is unstable and needs `-Z unstable-options` on nightly [V: cargo docs and semver-checks README].
- **ADP** (Acyclic Dependencies Principle): the dependency graph of components has no cycles (Martin 2002).
- **SDP** (Stable Dependencies Principle): depend in the direction of stability; a component depends only on components more stable than itself (Martin 2002).
- **DOT**: the plain-text graph format that Graphviz reads. One line per edge, such as `a -> b`.
- **SARIF**: a JSON format for static analysis results that GitHub code scanning reads.
- **CODEOWNERS**: a GitHub file that names who must approve changes to given paths.
- **Composition root**: the one place (usually the binary crate) that wires concrete adapters to the domain.
- **Newtype**: a one-field struct that wraps another type to give it a new name and API.
- **Transitive closure**: the set of all nodes reachable from a node by any path. A BFS (breadth-first search) from each node computes it.
- **Union-find**: a small data structure that merges items into groups; used here to count connected components.

## 1. Decisions this note drives

1. **Unit of analysis decides gate or report.** Crate-level numbers come exactly from `cargo metadata`. They are cheap, deterministic and hard to game, so they can gate. Module-level numbers need source parsing by young tools. Those stay report-only and sit behind an xtask wrapper so one tool can be swapped for another.
2. **Crate cycles are almost free to check.** Cargo itself rejects cycles over normal dependencies. guppy's docs say package graph cycles come only from dev-dependencies [V: docs.rs `guppy::graph::Cycles`, read through a page summary]. The real cycle risk is inside crates, between modules.
3. **Write the crate-graph checks ourselves.** We found no maintained Rust tool that computes Ca, Ce, I, A, D, propagation cost and layer rules over the crate graph with JSON output. A small xtask over `guppy` or `krates` does it in well under a second.
4. **Public API is a gate from day one.** `cargo public-api diff --deny=...` and a committed snapshot make every API change visible and blockable. `cargo-semver-checks --baseline-rev` compares against a git revision, so it can likely gate before the first release (spike S11).
5. **Change coupling is scheduled and advisory.** It needs history. A new repo has none. Turn it on after about three months of commits.
6. **Thresholds are rules or ratchets, not science.** Only three gates have a hard zero by definition: layer violations, cycles, and unplanned semver breaks. Every other number below starts report-only and ratchets.

## 2. Tool survey (verified 2026-11-28)

| Tool | Latest | Released | Repo | Maintained | Output | Notes |
|---|---|---|---|---|---|---|
| guppy | 0.19.1 | 2026-09-24 | https://github.com/guppy-rs/guppy | yes, pushed 2026-11-24 | Rust API | Graph of `cargo metadata`; `PackageGraph::cycles()`, `Cycles::all_cycles()` returns SCCs in topological order; feature graph; platform filters [V docs.rs] |
| krates | 0.22.1 | 2026-11-27 | https://github.com/EmbarkStudios/krates | yes | Rust API | Graph library used by cargo-deny [V crates.io] |
| cargo_metadata | 0.23.1 | 2025-11-12 | https://github.com/oli-obk/cargo_metadata | slow: last release a year old, pushed 2026-04-10 | Rust API | Plain typed parse of `cargo metadata --format-version 1` [V] |
| cargo-modules | 0.28.0 | 2026-10-18 | https://github.com/regexident/cargo-modules | yes, pushed 2026-11-25 | text tree, DOT | `dependencies --acyclic` errors on module cycles; `orphans --deny` fails on unlinked files; no JSON; no fan-in or fan-out [V README]. Exact exit codes [U] |
| cargo-depgraph | 1.6.0 | 2023-12-07 | https://git.sr.ht/~jplatte/cargo-depgraph | stale on crates.io; repo activity [U] | DOT | Picture only [V crates.io] |
| cargo-public-api | 0.52.0 | 2026-05-25 | https://github.com/cargo-public-api/cargo-public-api | yes, pushed 2026-11-27 | text, one line per item | `diff <ver>`, `diff latest`, `diff ref1..ref2`; `--deny all,added,changed,removed` [V source `arg_types.rs`, `main.rs`]. Needs nightly-2025-11-22 or later [V README] |
| public-api (library) | 0.52.2 | 2026-09-12 | same | yes | Rust API | For snapshot tests with `assert_eq_or_update` [V README] |
| cargo-semver-checks | 0.51.0 | 2026-10-03 | https://github.com/obi1kenobi/cargo-semver-checks | yes, pushed 2026-11-28 | text plus exit code | 260 lint files (`src/lints/*.ron`) at v0.51.0 [V GitHub API]. Exit 0 pass, 100 break, 101 could not run [V]. Works with current stable and beta [V README]. No JSON output flag found in `src/main.rs` [V absence in that file; other modes U] |
| trustfall-rustdoc-adapter | 61.0.5 | 2026-11-26 | https://github.com/obi1kenobi/trustfall-rustdoc-adapter | yes | Rust API | Query engine under semver-checks; lets an xtask query rustdoc JSON [V crates.io] |
| rustdoc-types | 0.61.0 | 2026-07-29 | https://github.com/rust-lang/rustdoc-types | yes | Rust API | Typed rustdoc JSON [V crates.io] |
| cargo-deny | 0.22.2 | 2026-11-27 | https://github.com/EmbarkStudios/cargo-deny | yes | `--format human,json,sarif` | `bans`: `deny` with `wrappers`, `allow` list, `[[bans.features]]`, `[bans.build]`, `[bans.workspace-dependencies]` [V docs] |
| cargo-coupling | 0.4.1 | 2026-11-20 | https://github.com/nwiizo/cargo-coupling | yes, but README calls it experimental | text, `--json`, `--ai`, Markdown | Khononov balanced coupling; git volatility; `--check` exits 1; `--baseline <ref>` fails only on new findings [V README] |
| rustqual | 1.8.3 | 2026-09-24 | https://github.com/SaschaOnTour/rustqual | active, 17 stars, single author | text, json, github, sarif, html, ai | Module instability, fan-in, fan-out, SDP, LCOM4, layers, forbidden edges; suppression budget [V book] |
| archunit | 0.0.4 | 2026-11-26 | https://github.com/LukasNiessen/ArchUnitRust | new, 81 stars | DOT, Mermaid, D2, CSV, JSON, HTML | Test library: layers, slices, cycles, A, I, D, eight LCOM kinds [V docs.rs] |
| archaven | 1.1.0 | 2026-06-04 | https://github.com/mtanasiewicz/rust-archaven | low activity, 4 stars | panics in tests | Path-pattern module rules in `cargo test`; no metrics [V README] |
| cargo-layers | 0.1.0 | 2026-11-12 | https://github.com/AprilNEA/cargo-layers | new, 0 stars | text; exit 0, 1, 2 | Top-level module layers per crate from `[package.metadata.layers]`; no name resolution [V README] |
| rust_arkitect | 0.3.7 | 2025-01-25 | https://github.com/pfazzi/rust_arkitect | inactive since 2025-01 | test library | Skip [V crates.io, GitHub] |
| kimun (`km`) | 0.53.0 | 2026-11-25 | https://github.com/lnds/kimun | yes, created 2026-02 | `--format json` | `km tc` temporal coupling, `km hotspots`, `km churn`, `km deps` cycles [V README] |
| codelore | 0.30.0 | 2026-09-09 | https://github.com/emrecdr/codelore | young | [U] | Change coupling crossed with the import graph [V search summary only] |
| git-moves-together | 2.8.3 | 2025-08-04 | https://codeberg.org/PurpleBooth/git-moves-together | slow | [U] | File co-change only [V crates.io] |
| rust-code-analysis-cli | 0.0.25 | 2023-01-13 | https://github.com/mozilla/rust-code-analysis | repo active (pushed 2026-11-26), no release since 2023 | JSON | Do not depend on the published binary [V] |

### Corrections to `rust-quality.md`

- `archunit` lives at `LukasNiessen/ArchUnitRust`, not `dragonsec-ai/ArchUnitRust` [V crates.io `repository`].
- `cargo-public-api` 0.52.x needs nightly-2025-11-22 or later, not 2025-08-02. The 0.50 to 0.51 line used nightly-2025-08-02 to 2025-11-21 [V README matrix].
- `cargo-public-api diff` has `--deny` with values `all`, `added`, `changed`, `removed` [V: source on the default branch, not the 0.52.0 tag]. The old note did not list it.
- The repository moved to the `cargo-public-api` GitHub organization [V crates.io].
- "1 in 6" in the semver study counts crates, not releases. Per release the rate is about 1 in 31 (464 of 14,389 releases, 3.22%) [V: predr.ag 2023-09-07].
- The old note says cargo-deny `wrappers` can enforce first-party layer rules. The docs do not say whether `deny` applies to workspace members as targets. That is now spike S1.

## 3. Measures

Each measure has eight fields: definition, evidence, tool, xtask call, threshold, tier, gate, gaming.

### 3.1 Afferent coupling (Ca), crate level

- **Definition.** Number of other workspace crates that depend on this crate. Martin defines it per package as "the number of classes in other packages that depend upon classes within the package" [V: Wikipedia quoting Martin 2002]. For Rust, count crates, not items, because `cargo metadata` gives crate edges exactly. Count normal and build edges; report dev edges apart.
- **Evidence.** Martin, "OO Design Quality Metrics: An Analysis of Dependencies" (1994), and *Agile Software Development: Principles, Patterns, and Practices* (2002, ch. 20) [V citation via Wikipedia and a hosted 1994 copy; text not read]. Weakness: an edge count ignores how much of the target is used. One `use` of a constant weighs the same as a full trait implementation.
- **Tool.** No CLI computes it with JSON. Use `guppy` 0.19.1 or `krates` 0.22.1 inside xtask [V].
- **xtask.** `cargo xtask arch metrics`. Load the graph with guppy's `MetadataCommand` and `build_graph` [U: exact API spelling not fetched]. For each workspace package, count reverse direct links from other workspace packages. Write `target/arch/metrics.json` with one record per crate.
- **Threshold.** No evidence-based threshold, start report-only and ratchet.
- **Tier.** Fast (graph load is under 1 s for a small workspace [U, measure in spike S2]).
- **Gate.** Report-only. High Ca is fine for a domain or types crate. It only matters combined with I and A.
- **Gaming.** An agent merges two crates to remove edges. Counter: also track crate size (lines of Rust) and propagation cost (3.17); a merge that cuts edges but raises crate size shows up.

### 3.2 Efferent coupling (Ce), crate level

- **Definition.** Number of other crates this crate depends on directly. Report two numbers: `ce_internal` (workspace crates) and `ce_external` (registry and git crates).
- **Evidence.** Same sources as Ca. Henry and Kafura (1981) found that fan-out style measures relate to change effort [U: recall of IEEE TSE 7(5)]. Weakness: one heavy dependency (for example `tokio` with all features) counts as 1.
- **Tool.** Same xtask over guppy. `cargo tree --depth 1 -e normal` prints the same list as text.
- **xtask.** Count forward direct links in the same pass as Ca.
- **Threshold.** No evidence-based threshold. Start report-only and ratchet. As a budget, `ce_external` per crate can get a per-crate cap in `architecture.toml`, chosen by a human.
- **Tier.** Fast.
- **Gate.** Report-only for the number. A new external edge goes through `cargo-deny` `bans` and the allow list (3.11), which is a gate.
- **Gaming.** An agent adds a re-export crate so a leaf crate shows Ce of 1. Counter: compute transitive Ce too, and flag crates whose only content is `pub use` (count of items that are re-exports divided by all items, from rustdoc JSON).

### 3.3 Instability (I)

- **Definition.** I = Ce / (Ca + Ce), range 0 to 1. I = 0 is maximally stable, I = 1 maximally unstable [V: Wikipedia quoting Martin 2002]. When Ca + Ce = 0, define I = 0 and flag the crate as isolated. rustqual uses the same ratio per module: `I = fan_out / (fan_in + fan_out)` [V: rustqual `book/coupling-quality.md`].
- **Evidence.** Martin 2002. Hyrynsalmi, Leppänen and Peltonen (2009, "A validation of Martin's metric") say the metric lacked evaluation. They found a weakness in its cohesion definition [V abstract via search]. Elish et al. (2011, Eclipse) found that Martin's suite predicted package faults [U: secondary mention only]. Weakness: I counts edges, not change rate, so a crate with many dependents that never changes is "stable" in name only.
- **Tool.** xtask (crate level). rustqual 1.8.3 (module level) [V].
- **xtask.** Derived from 3.1 and 3.2 in the same JSON record.
- **Threshold.** rustqual's `max_instability = 0.8` is a tool default, not evidence [V]. No evidence-based threshold, start report-only.
- **Tier.** Fast.
- **Gate.** Report-only. The value alone has no meaning. Its use is in the SDP check (3.6).
- **Gaming.** Gaming I directly has no payoff, because it is not a gate. The SDP check is the gate that can be gamed; see 3.6.

### 3.4 Abstractness (A)

- **Definition.** Martin: number of abstract classes and interfaces divided by all classes in the package [V: Wikipedia]. Rust has no abstract classes. We define A per crate as public traits divided by public traits plus public structs, enums, unions and type aliases, counted from rustdoc JSON. archunit uses "ratio of traits to all declared types" [V: docs.rs `DistanceMetric`]. Count only public items, because only those are what dependents can rely on.
- **Evidence.** Martin 2002; Martin, *Clean Architecture* (2017), for the zone names below [U: book not read this session]. Weakness for Rust: generic functions with trait bounds and sealed traits are abstract in practice but are not counted. A crate of generic functions scores A = 0.
- **Tool.** archunit 0.0.4 computes it from source in a test [V]. Better for us: xtask over rustdoc JSON with `rustdoc-types` 0.61.0, which sees the real public set after `cfg` and re-exports [V crate exists].
- **xtask.** `cargo +nightly rustdoc -p <crate> -- -Z unstable-options --output-format json` [U: flag order not tested], then parse `target/doc/<crate>.json` with `rustdoc-types` and count item kinds reachable from the crate root. Pin the nightly in `rust-toolchain`-style config for this step only.
- **Threshold.** No evidence-based threshold, start report-only.
- **Tier.** Full (needs a rustdoc build per crate).
- **Gate.** Report-only.
- **Gaming.** An agent adds empty marker traits to raise A. Counter: count only traits with at least one method or one implementation in the workspace.

### 3.5 Distance from the main sequence (D)

- **Definition.** D = |A + I - 1|, range 0 to 1 [V: Wikipedia]. Martin's 1994 paper also gives a version divided by the square root of 2 [U recall]. Use the 0 to 1 form. Zones: low A with low I is the "zone of pain" (concrete and depended upon). High A with high I is the "zone of uselessness" (abstract and unused). archunit offers zone rules [V]; the zone names come from Martin 2017 [U].
- **Evidence.** Martin 2002. Weakness: Rust's best low-level crates (error types, IDs, protocol structs) are concrete and stable by design, so they land in the zone of pain without being a problem. Martin himself notes that stable concrete code that rarely changes is harmless [U recall].
- **Tool.** xtask, from 3.3 and 3.4. archunit offers the same numbers in a test [V].
- **xtask.** Same JSON record; add `zone` as `pain`, `useless` or `main`.
- **Threshold.** No evidence-based threshold. Start report-only. Mark known zone-of-pain crates (for example `*-types`, `*-protocol`) as `expected_zone = "pain"` in `architecture.toml` so the report stays quiet about them.
- **Tier.** Full.
- **Gate.** Report-only. A gate would push agents to add traits for no reason.
- **Gaming.** Edit `expected_zone` to hide a crate. Counter: `architecture.toml` is a protected file (see section 5).

### 3.6 Stable Dependencies Principle (SDP) violations

- **Definition.** An edge A to B violates SDP when I(B) > I(A) + margin, meaning a stable crate depends on a less stable one. Arcan's "Unstable Dependency" smell flags a component when at least 30% of its dependencies are less stable than itself [V: search summary of Arcan papers; 30% is a tool default].
- **Evidence.** Martin 2002 (principle, not a study). Sas, Avgeriou and Arcelli Fontana (2019) and later Arcan studies link architectural smells to change-proneness in industrial systems [V: titles via search; effect sizes U]. Weakness: I is edge-based, so the check can fire on a dependency that never changes.
- **Tool.** xtask (crate level). rustqual `check_sdp = true` (module level) [V].
- **xtask.** For each internal edge, compare I values from 3.3; list violations with both values.
- **Threshold.** Margin 0.1 as a start value [proposal, no evidence]. For layered code the layer rule (3.9) already encodes direction, so SDP mostly catches edges inside a layer.
- **Tier.** Fast.
- **Gate.** Report-only for three months, then gate on new violations only (ratchet against `target/arch/baseline.json` committed as `docs/quality/arch-baseline.json`).
- **Gaming.** An agent adds dummy dependents to a crate to lower its I. Counter: dev-dependency edges and edges from `xtask` or test-only crates do not count toward Ca.

### 3.7 Crate dependency cycles

- **Definition.** Any SCC of size above 1 in the crate graph including dev edges, or a self-loop.
- **Evidence.** ADP, Martin 2002. Melton and Tempero (2007) found cycles among Java classes are common and often large [U recall]. Rust context: Cargo rejects normal-edge cycles, and guppy says package cycles come only from dev-dependencies [V summary]. Dev cycles are legal but make test builds compile a crate twice and confuse layering.
- **Tool.** guppy `PackageGraph::cycles().all_cycles()` [V docs.rs].
- **xtask.** Call `all_cycles()`; print each SCC; exit non-zero if any SCC contains two workspace crates.
- **Threshold.** Zero. This is a rule by definition, not a measured cutoff.
- **Tier.** Fast.
- **Gate.** Gate. It is exact, cheap, and has no false positives.
- **Gaming.** Move shared test helpers into the crate under test behind `#[cfg(test)]` to dodge the check. That is fine; it is the intended fix.

### 3.8 Module dependency cycles inside a crate

- **Definition.** An SCC of size above 1 in the module graph of one crate.
- **Evidence.** Same ADP argument at a finer grain. Lakos (1996) argues that levelizable (acyclic) designs are cheaper to test in isolation [U recall]. Weakness: Rust modules often have legal two-way references (parent `mod` and child `use super::*`). Count `use super::` from child to parent as an edge, but treat the parent declaring `mod child` as containment, not a dependency.
- **Tool.** `cargo-modules dependencies --acyclic` 0.28.0 returns an error when it finds a cycle [V README]. It uses rust-analyzer, so it resolves names. kimun `km deps` and rustqual also report module cycles from source [V READMEs].
- **xtask.** For each library crate run `cargo modules dependencies --package <p> --lib --acyclic` [V flag names, README] and treat a non-zero exit as failure. Capture stderr for the cycle list. The exact exit code and whether `--no-externs` is needed to avoid noise are spike S3.
- **Threshold.** Zero for new cycles. Existing cycles go in the baseline.
- **Tier.** Full. rust-analyzer loading takes seconds to tens of seconds per crate [U, measure in S3].
- **Gate.** Gate on new cycles (ratchet). Start gate once S3 confirms false-positive rate.
- **Gaming.** Replace a `use` with a fully qualified path in an expression, hoping the tool misses it. Counter: the clippy `absolute_paths` lint from `rust-quality.md` warns on such paths. cargo-modules is believed to resolve names through rust-analyzer crates, which would also catch them [U: the README does not say; spike S3].

### 3.9 Layer rule violations, crate level

- **Definition.** Each crate has a layer in `architecture.toml` (for example `domain` < `ports` < `adapters` < `app` < `bin`). An edge from a lower layer to a higher one is a violation. Also forbidden: an edge not listed in an explicit allow list for that pair of layers.
- **Evidence.** Fitness functions: "An architectural fitness function provides an objective integrity assessment of some architectural characteristic(s)" (Ford, Parsons, Kua, *Building Evolutionary Architectures*, 2017; 2nd ed. 2022) [V: O'Reilly chapter excerpt]. ArchUnit (Java), import-linter (Python), dependency-cruiser (JavaScript), deptrac (PHP) and go-arch-lint (Go) all make this a test [U: names from recall, versions not checked]. Weakness: the rule file is only as good as the design behind it.
- **Tool.** xtask over guppy. No Rust CLI for crate-level layers with a rules file was found this session. codex does it with Python scripts, per `rust-quality.md` section 10 (not re-checked).
- **xtask.** `cargo xtask arch check`. Read `architecture.toml`; for every internal edge (normal and build) look up both layers; fail with the edge, both layers and the rule name. Also fail if a workspace crate is missing from the file.
- **Threshold.** Zero. Rule by definition.
- **Tier.** Fast.
- **Gate.** Gate.
- **Gaming.** The agent edits `architecture.toml` to allow the edge, or moves code into the higher-layer crate. Counter: protect `architecture.toml` (section 5); the xtask prints a diff of the rules file against `origin/main` and fails unless the PR carries a human-applied label.

### 3.10 Layer rule violations, module level

- **Definition.** Inside one crate, modules are layered (for example `model` < `service` < `cli`). A reference from a lower module to a higher one is a violation.
- **Evidence.** Same as 3.9.
- **Tool.** Options, all young: `cargo-layers` 0.1.0 reads `[package.metadata.layers]` and exits 0, 1 or 2; it compares paths as written and misses re-exports and macro output [V README]. rustqual `[architecture.layers]` with `unmatched_behavior = "strict_error"` [V]. archunit layers in a test [V]. `cargo-modules` gives a resolved graph in DOT that xtask could check against rules [V DOT only].
- **xtask.** Preferred long term: run `cargo modules dependencies --package <p> --lib --no-externs` and parse the DOT edges in xtask, then apply the same rule engine as 3.9. Short term: run `cargo layers` and pass through its exit code.
- **Threshold.** Zero new violations.
- **Tier.** Full.
- **Gate.** Report-only until spike S3 picks a tool. Then gate, ratcheted.
- **Gaming.** `pub use` re-exports that tunnel a higher layer into a lower one. Counter: if cargo-modules resolves names (spike S3), the DOT route points a re-export at its true module [U]. cargo-layers does not see through re-exports [V README], so do not rely on it alone.

### 3.11 Forbidden or wrapped third-party edges

- **Definition.** A list of external crates that only named workspace crates may depend on. Example: only `*-transport-http` may use `reqwest`. Add banned features and an allow list for build scripts.
- **Evidence.** Practice, not study: codex, uv and others use cargo-deny, per the `rust-quality.md` survey (not re-checked). Weakness: `wrappers` limits direct use; a wrapper crate that re-exports the banned crate defeats it.
- **Tool.** cargo-deny 0.22.2. `deny = [{ crate = "X", wrappers = ["Y"] }]`, `[[bans.features]]` with `deny`, `allow`, `exact`, `[bans.build] allow-build-scripts` [V docs].
- **xtask.** `cargo deny --format json --locked check bans`; parse one JSON object per line; exit code non-zero on any error [V: `--format json` emits one JSON object per message].
- **Threshold.** Zero.
- **Tier.** Full (fast enough for fast tier offline, but it shares the cargo-deny run that also does advisories).
- **Gate.** Gate.
- **Gaming.** A wrapper crate does `pub use reqwest;`. Counter: the rustdoc JSON check in 3.19 flags external types and modules re-exported in a public API unless listed.

### 3.12 Fan-in and fan-out (module and function)

- **Definition.** Fan-in of a module or function: number of distinct modules or functions that reference it. Fan-out: number it references. Henry and Kafura's information flow complexity is `length × (fan_in × fan_out)^2` [U recall of Henry and Kafura 1981].
- **Evidence.** Henry and Kafura (1981, IEEE TSE) [U]. Zimmermann and Nagappan (2008, ICSE) found that network measures on dependency graphs predicted post-release defects in Windows Server 2003 better than complexity measures [U recall]. Weakness: the squared product exaggerates hubs, and counts depend heavily on how you treat calls through traits.
- **Tool.** rustqual (module level `max_fan_in = 15`, `max_fan_out = 12`, both tool defaults) [V]. cargo-coupling (`--max-deps 15`, `--max-dependents 20`, tool defaults) [V]. Neither reads rust-analyzer; both parse source [U for cargo-coupling internals].
- **xtask.** Run `rustqual . --format json --no-fail` and extract the coupling table, or parse cargo-modules DOT and count in and out degree per module node.
- **Threshold.** No evidence-based threshold, start report-only and ratchet. rustqual's `--init` calibrates to the current code, which is a ratchet start, not evidence [V].
- **Tier.** Full.
- **Gate.** Report-only. The number is noisy and tool-dependent.
- **Gaming.** Splitting a module into many tiny ones to lower each fan-out. Counter: track module count and the share of modules under 20 lines, and compare total edges before and after.

### 3.13 Hub-like dependency

- **Definition.** A module or crate with both high fan-in and high fan-out, so changes ripple in both directions. Arcan defines it as an abstraction with incoming and outgoing dependencies to a large number of other abstractions [V: search summary].
- **Evidence.** Arcan papers (Arcelli Fontana et al. 2017 onward) [V titles]. Weakness: "large" is a tool default, and a composition root is a hub by design.
- **Tool.** No Rust tool names it. xtask derives it from 3.12: flag nodes above the 90th percentile on both fan-in and fan-out within the crate.
- **xtask.** Same pass as 3.12.
- **Threshold.** Percentile rule above is a proposal, no evidence.
- **Tier.** Full.
- **Gate.** Report-only. Exempt the `app` composition root by name in `architecture.toml`.
- **Gaming.** Not worth gaming while report-only.

### 3.14 Module nesting depth

- **Definition.** Longest path from a crate root to a leaf in the module tree. Example: `crate::a::b::c` has depth 3.
- **Evidence.** No study found linking module nesting to defects [U: searched only indirectly]. It is a navigation and readability measure.
- **Tool.** `cargo modules structure --max-depth N` prints the tree [V]. xtask can compute it with `syn` from `mod` declarations, or from rustdoc JSON paths.
- **xtask.** Parse rustdoc JSON `paths` for the crate and take the longest module path.
- **Threshold.** No evidence-based threshold. Start value 4 as report-only [proposal].
- **Tier.** Fast if from `syn`; full if from rustdoc JSON.
- **Gate.** Report-only.
- **Gaming.** Flattening everything into one module. Counter: the file length warning from `rust-quality.md` section 9.

### 3.15 Module depth (interface versus implementation)

- **Definition.** Ousterhout's "deep module": a small interface hiding a large implementation (*A Philosophy of Software Design*, 2018) [U: book not read this session]. He gives no formula. Proxy we define: depth ratio = (non-test lines of code in the module subtree) / (number of public items exposed from it). A shallow module has many public items and little code behind each.
- **Evidence.** Design heuristic only; no validation study found. Weakness: data-type crates are shallow by nature and are still good.
- **Tool.** None in Rust. xtask: public items from rustdoc JSON per module, lines from `syn` or `tokei`-style counting.
- **xtask.** Join the two counts per module; write to the metrics JSON.
- **Threshold.** No evidence-based threshold, report-only.
- **Tier.** Full.
- **Gate.** Report-only. Use it to point reviewers at modules that leak too much.
- **Gaming.** Pad code. Counter: report-only, and the duplication and mutation checks in `rust-quality.md` catch padding.

### 3.16 Cohesion (LCOM kinds)

- **Definitions.** Let a type have m methods and a fields. For Rust, "methods" are all functions in inherent `impl` blocks of one struct, and "fields" are its named fields.
  - LCOM1 (Chidamber and Kemerer 1993/1994): P = method pairs sharing no field, Q = pairs sharing at least one. LCOM = P - Q if P > Q, else 0 [V: aivosto summary].
  - LCOM2 (Henderson-Sellers 1996): 1 - sum(m_A) / (m × a), where m_A is the number of methods that use field A [V: aivosto].
  - LCOM3, also called LCOM* (Henderson-Sellers 1996): (m - sum(m_A)/a) / (m - 1) [V: aivosto].
  - LCOM4 (Hitz and Montazeri 1995): number of connected components in a method graph. Two methods share an edge when they use a common field or one calls the other [V: aivosto].
  - TCC and LCC (Bieman and Kang 1995): direct and indirect connected method pairs over all pairs [V: aivosto].
  - Naming warning: LCOM numbering differs between sources, so always state the formula next to the name. archunit's `Lcom1` to `Lcom4` labels match the list above [V: docs.rs `LcomMetric`].
  - Call edges: archunit describes LCOM4 as "connected components in the shared-field method graph", and rustqual describes it by shared fields only [V docs]. Neither page says whether method calls add edges, as Hitz and Montazeri require [U; spike S5].
- **Evidence.** Basili, Briand and Melo (1996) found CK coupling and response measures predictive of faults, and LCOM weak [U recall]. Weakness for Rust: data lives in many small structs and enums, `impl` blocks spread across files and traits, and getters are rare. LCOM4 is the only kind that stays meaningful; it is what rustqual uses ("LCOM4 > 2" feeds its SRP score) [V].
- **Tool.** rustqual 1.8.3 (LCOM4 per struct, with cluster lists) [V book]. archunit 0.0.4 (eight kinds in tests) [V].
- **xtask.** `rustqual . --format json --no-fail`, then read SRP findings. Or build LCOM4 in xtask with `syn`: collect `impl Type` blocks, record `self.field` uses and `self.method()` calls, then union-find.
- **Threshold.** LCOM4 = 1 is cohesive; 2 or more suggests a split [V: aivosto heuristic, not a study]. rustqual default `lcom4_threshold = 2` [V tool default]. Start report-only.
- **Tier.** Full.
- **Gate.** Report-only. A gate pushes agents to add fake methods (see below).
- **Gaming.** A dummy method that touches every field joins all clusters. Counter: exclude methods with no statements other than field reads, and exclude `new`, `Default`, `Debug`, `Clone` and constructors, as aivosto advises for constructors [V].

### 3.17 Propagation cost

- **Definition.** Build the DSM of elements (files or crates). Compute the visibility matrix V: V[i][j] = 1 when j is reachable from i by any path, including i itself. Propagation cost = (sum of V) / n^2. It is the share of elements that a change to one element could affect, on average. Source: MacCormack, Rusnak, Baldwin, HBS working paper 05-016, published in Management Science 52(7), 2006 [V]. Their worked example counts the diagonal (42% for 6 elements) [V].
- **Evidence.** MacCormack et al. report Mozilla at 17.35% versus Linux at 5.16% before Mozilla's redesign [V paper text]. Weakness: Mo et al. (2016) show the value depends on the number of files and can miss architecture-level differences [V: ICSE 2016 abstract via search].
- **Tool.** No Rust tool. xtask: transitive closure over the crate graph (n is small, so a BFS from each node is fine). At file level, use module edges from cargo-modules DOT.
- **xtask.** `cargo xtask arch metrics` writes `propagation_cost` for the crate graph and for each crate's module graph.
- **Threshold.** No evidence-based threshold. Trend only. A jump of more than 5 points in one PR is a review flag [proposal].
- **Tier.** Fast (crate graph), full (module graph).
- **Gate.** Report-only. Post the before and after numbers in the PR summary.
- **Gaming.** Merging crates lowers n and can lower the value. Counter: report n and edge count with it.

### 3.18 Public API surface and its growth

- **Definition.** Number of public items per published crate, as one line per item from `cargo public-api` [V]. Growth: lines added and removed between `origin/main` and the PR head.
- **Evidence.** Hyrum's Law: with enough users, every observable behavior becomes depended on (Hyrum Wright, hyrumslaw.com) [U]. A smaller public surface means fewer things that can break. No study gives a cutoff.
- **Tool.** cargo-public-api 0.52.0 with `diff origin/main..HEAD --deny=removed,changed`; `public-api` 0.52.2 library for snapshot tests [V].
- **xtask.** Run `cargo public-api -p <crate> diff <base>..<head> --deny=removed --deny=changed` per publishable crate [U: `-p` spelling not fetched]. Count added lines for the report. Also run the snapshot test: a committed `tests/public-api.txt` per crate, compared with `assert_eq_or_update` [V].
- **Threshold.** Removed or changed items: zero without a reviewed snapshot update. Added items: report-only.
- **Tier.** Full (needs a nightly rustdoc build).
- **Gate.** Gate on unreviewed change: the snapshot file differs and the PR lacks a human `api-change` label.
- **Gaming.** An agent sets `UPDATE_SNAPSHOTS=yes` and commits the new snapshot. Counter: CODEOWNERS on `**/public-api.txt`; xtask fails when the snapshot changes without the label. A second trick is `#[doc(hidden)] pub`, which hides items from docs but keeps them public. Counter: xtask counts `doc(hidden)` public items from rustdoc JSON and ratchets that count.

### 3.19 Leaked dependency types in the public API

- **Definition.** A public item in our crate whose signature names a type from an external crate that is not declared public. Example: `pub fn client() -> reqwest::Client` makes `reqwest` part of our semver contract.
- **Evidence.** RFC 3516 (public and private dependencies) proposes the `exported_private_dependencies` lint and `public = true` on dependencies. It is still unstable; cargo's tests are gated on nightly and the 2026 project goal still seeks a minimal stable subset [V: RFC text, rust-project-goals 2026 page]. Weakness: generic bounds and trait impls on foreign types are harder to see than return types.
- **Tool.** Nightly: `cargo +nightly -Zpublic-dependency` plus the rustc lint [V unstable status; flag spelling U]. Stable route: xtask over rustdoc JSON that walks public signatures and collects `crate_id` of every referenced type.
- **xtask.** Parse rustdoc JSON. For each public function, struct field, trait method and impl, collect external crate ids. Compare them with an allow list: `std`, `core`, `alloc`, plus `public_deps` per crate in `architecture.toml`.
- **Threshold.** Zero types outside the allow list. Rule by definition.
- **Tier.** Full.
- **Gate.** Gate for crates with `publish = true`; report-only for internal crates.
- **Gaming.** Wrap the foreign type in a newtype with a `Deref` to it. Counter: flag public `Deref` impls whose target is a foreign type.

### 3.20 Semver breaks

- **Definition.** A change that violates Cargo's semver rules for the declared version bump. cargo-semver-checks has 260 lint definitions at v0.51.0 [V GitHub API count].
- **Evidence.** In the top 1000 crates, 17.2% of crates had at least one release with a violation, and 3.22% of 14,389 releases had one (Gruevski et al., 2023) [V]. Raemaekers, van Deursen and Visser found about a third of Maven releases introduced breaking changes [U recall]. Weakness: the tool misses field and parameter type changes, generic and lifetime changes, and feature-subset breakage [V README].
- **Tool.** cargo-semver-checks 0.51.0. Works on stable and beta; nightly is best effort [V].
- **xtask.** `cargo semver-checks check-release --workspace --baseline-rev origin/main` for each publishable crate before the first release; `--baseline-version` after. Read the exit code: 0 pass, 100 break, 101 could not run [V]. Treat 101 as a failure, not a skip. Output is text only; keep stdout as the report.
- **Threshold.** Zero breaks not matched by the version bump. Rule by definition.
- **Tier.** Full.
- **Gate.** Gate.
- **Gaming.** Lower lint levels in `[workspace.metadata.cargo-semver-checks.lints]`, or bump the major version. Counter: that metadata block and every `version =` line in a published crate are under CODEOWNERS; xtask fails when either changes without a human label.

### 3.21 Crate graph shape

- **Definition.** Report these over the workspace crate DAG (normal edges only):
  - **Depth**: longest path in crates from a binary to a leaf.
  - **Width**: largest number of crates at one level of a topological layering.
  - **Leaf share**: crates with no internal dependencies divided by all crates.
  - **CCD** (Lakos cumulative component dependency): sum over all crates of the number of crates each one needs to build and test, itself included. **ACD** = CCD / n. **NCCD** = CCD divided by the CCD of a balanced binary tree with n nodes. Lakos treats NCCD near 1 as tree-like and above 1 as heavier than a tree [U: recall of Lakos 1996].
- **Evidence.** Lakos, *Large-Scale C++ Software Design* (1996) [U]. Weakness: built for C++ link-time units; Rust crates are also compile units, so the fit is decent, but no Rust study exists.
- **Tool.** None in Rust. xtask over guppy. Sonargraph and Structure101 compute ACD for Java [U].
- **xtask.** Topological sort, longest path by dynamic programming, reachability counts reused from 3.17.
- **Threshold.** No evidence-based threshold, report-only.
- **Tier.** Fast.
- **Gate.** Report-only.
- **Gaming.** Not worth gaming while report-only.

### 3.22 Build critical path

- **Definition.** The longest chain of crate compile times in a clean build. It measures how much the crate graph limits parallel builds.
- **Evidence.** None beyond engineering practice. It matters to agents because the fast tier has a time budget.
- **Tool.** `cargo build --timings` writes an HTML report [U: machine-readable timings may still need `-Z unstable-options`]. 
- **xtask.** Scheduled job: run a clean build with timings and store the report as a CI artifact. Combine with depth from 3.21.
- **Threshold.** No evidence-based threshold, trend only.
- **Tier.** Scheduled (weekly).
- **Gate.** Report-only.
- **Gaming.** None useful.

### 3.23 External dependency count and duplicate versions

- **Definition.** Count of distinct external packages in `Cargo.lock` for the shipped binary target, and count of packages present in more than one version.
- **Evidence.** Supply-chain risk grows with the number of packages (common practice; no cutoff study found). cargo-deny `multiple-versions` and `[bans.workspace-dependencies] duplicates` exist for this [V docs].
- **Tool.** cargo-deny 0.22.2 for duplicates (gate); xtask over guppy for the count.
- **xtask.** `cargo deny --format json check bans`; plus a guppy query from each binary with the release platform filter.
- **Threshold.** Duplicates: zero except listed `skip` entries with a reason. Total count: ratchet.
- **Tier.** Full.
- **Gate.** Gate on duplicates; report-only on the total.
- **Gaming.** Adding `skip` entries. Counter: every `skip` needs a `reason` field, and xtask fails when a `skip` lacks one.

### 3.24 Change coupling (temporal coupling)

- **Definition.** Two files are change-coupled when they often change in the same commit. kimun: strength = shared_commits / min(commits_a, commits_b), with minimum 3 commits per file, minimum 3 shared, and commits touching more than 30 files ignored [V: kimun README]. Tornhill's Code Maat uses shared revisions over the average of the two counts [U recall].
- **Evidence.** Gall, Hajek and Jazayeri (1998) introduced logical coupling from release history [U recall]. D'Ambros, Lanza and Robbes (2009, WCRE) found change coupling correlates with defects in three large systems [V abstract]. Weakness: squash-merge workflows and large refactor commits distort counts; new repos have no history.
- **Tool.** kimun 0.53.0 `km tc --format json` [V]. cargo-coupling uses git history for volatility, not pair coupling [V]. codelore crosses co-change with the import graph [V summary only]. Since kimun is a Rust binary installable with cargo, it fits the harness.
- **xtask.** `km tc --format json` on a scheduled job; xtask joins pairs with the crate map and keeps pairs that cross crates.
- **Threshold.** kimun labels STRONG at 0.5 or more (tool default) [V]. No evidence-based threshold, report-only.
- **Tier.** Scheduled (weekly), from month three.
- **Gate.** Report-only. History-based numbers cannot be fixed inside one PR.
- **Gaming.** Splitting one logical change into many commits. Counter: compute on merged PRs (group by merge commit or PR number), not on raw commits.

### 3.25 Hidden coupling: co-change without a static edge

- **Definition.** File or crate pairs with strong change coupling (3.24) and no path between them in the dependency graph. These point at shared assumptions (formats, protocols, magic strings) that no type expresses.
- **Evidence.** Cataldo et al. (2009, IEEE TSE) found that logical coupling explained failures better than syntactic coupling [U recall]. codelore offers this join [V summary].
- **Tool.** Build in xtask: join the kimun pair list with reachability from 3.17.
- **xtask.** Weekly report section "co-change without dependency".
- **Threshold.** No evidence-based threshold, report-only.
- **Tier.** Scheduled.
- **Gate.** Report-only. Each hit becomes a review item: add a shared type, or accept with a note.
- **Gaming.** None useful.

### 3.26 Cross-crate change spread

- **Definition.** For each merged PR, the number of workspace crates it touches. Track the median and the 90th percentile per month.
- **Evidence.** Proxy for the modularity goal in MacCormack et al. and Mo et al.: changes stay local when modules are well split [V for their goal statements]. No Rust study.
- **Tool.** None. xtask: `git log --name-only` over merge commits, mapped to crates through `cargo metadata` manifest paths. Use `gix` if the harness avoids shelling out.
- **xtask.** Scheduled report.
- **Threshold.** No evidence-based threshold, report-only.
- **Tier.** Scheduled.
- **Gate.** Report-only.
- **Gaming.** Splitting a change into many PRs. Counter: group by linked issue id when PR titles carry one.

### 3.27 Balanced coupling (Khononov)

- **Definition.** cargo-coupling scores each connection on three axes. Strength: intrusive 1.00, functional 0.75, model 0.50, contract 0.25. Distance: same module 0.25, other module in the crate 0.50, external crate 1.00. Volatility comes from git (low, medium, high). Balance: `alignment = |strength - distance|`, `stability = 1 - volatility`, `score = max(alignment, stability)` [V README]. Based on Khononov, *Balancing Coupling in Software Design* (2024) [V citation in README].
- **Evidence.** A design model from a book; no validation study found. The tool itself is labeled experimental [V].
- **Tool.** cargo-coupling 0.4.1 [V].
- **xtask.** `cargo coupling --json ./crates/<p>/src`; or `cargo coupling --check --baseline origin/main` for a ratchet [V flags].
- **Threshold.** Tool defaults only (`--min-grade`, `--max-critical`). No evidence-based threshold.
- **Tier.** Full.
- **Gate.** Report-only. Too new and experimental to block merges.
- **Gaming.** Not worth gaming while report-only.

### 3.28 Orphan source files

- **Definition.** A `.rs` file under `src/` that no `mod` declaration reaches. The compiler never checks it, so agents can leave dead copies behind.
- **Evidence.** Practice; no study needed. It is a correctness check.
- **Tool.** `cargo modules orphans --deny` returns a failure code when orphans exist [V README]. cargo-shear also reports unlinked files, per `rust-quality.md` (not re-checked).
- **xtask.** Run per crate; non-zero exit fails.
- **Threshold.** Zero.
- **Tier.** Full (fast if cargo-shear covers it; spike S3).
- **Gate.** Gate.
- **Gaming.** None useful.

### 3.29 Fitness function suite and baseline store (practice)

- **Definition.** Not a number. The practice of encoding every architecture rule above as an automated check, plus a committed baseline of known violations that may only shrink. ArchUnit for Java calls this `FreezingArchRule` [U recall]. rustqual has `--save-baseline`, `--compare` and `--fail-on-regression` [V]; cargo-coupling has `--baseline <ref>` [V].
- **Evidence.** Ford, Parsons and Kua (2017, 2022) [V phrase].
- **Tool.** xtask owns one file, `docs/quality/arch-baseline.json`, for all structural ratchets.
- **xtask.** Every report-only measure above writes its value. `cargo xtask arch ratchet` compares with the baseline and fails when any ratcheted value gets worse. `--update` rewrites the baseline only when every value improved or stayed.
- **Threshold.** No regression.
- **Tier.** Full.
- **Gate.** Gate (on regression only).
- **Gaming.** Rewriting the baseline to accept a regression. Counter: xtask refuses `--update` when any value worsens; a manual edit is caught by CODEOWNERS and a check that the baseline diff only moves in the good direction.

## 4. Measures from other communities, and whether to build them

The first three rows were checked against each tool's docs this session. All other rows come from recall and are UNVERIFIED; no version was checked for any of them.

| Measure or tool | Community | What it adds | Rust status | Build it? |
|---|---|---|---|---|
| ArchUnit rule tests, `FreezingArchRule` | Java | `FreezingArchRule.freeze(rule)` stores all violations on the first run; later runs report only new ones. `slices().should().beFreeOfCycles()` [V archunit.org user guide] | archunit 0.0.4 (young) | Yes, as xtask rules plus baseline (3.9, 3.29). Do not depend on archunit yet |
| import-linter contracts | Python | Six contract kinds: forbidden, protected, layers, independence, private modules, acyclic siblings [V import-linter docs]. "Protected" limits who may import a module | none | Yes. Add `independent` and `protected` groups to `architecture.toml`; cheap in xtask |
| dependency-cruiser rules | JavaScript | Boolean rule keys `reachable`, `circular`, `orphan` [V `doc/rules-reference.md`] | cargo-modules orphans and cycles | Partly. Reachability rules ("nothing in `adapters` is reachable from `domain`") are a small extension of 3.9 |
| deptrac, go-arch-lint | PHP, Go | Layer config files | cargo-layers 0.1.0 | Covered by 3.9 and 3.10 |
| NDepend relational cohesion H = (R + 1) / N | .NET | Internal relations per type inside an assembly | none | Maybe later. Low value until crates grow. Formula from recall [U] |
| Sonargraph and Structure101 tangles, ACD, relative cyclicity | Java | Cycle size and spread, not only presence | none | Covered by 3.8 and 3.21 |
| Lattix and DV8 DSM, Decoupling Level | Java, C++ | Design rule hierarchy and a 0 to 100% modularity score; 60% of 129 projects scored 46% to 75% [V Mo et al.] | none | No for now. DL is patented (US 11,422,800 [V search]) and complex. Revisit after a year of history |
| Arcan architectural smells | Java | Unstable dependency, hub-like, cyclic | partly in rustqual | Yes, in xtask (3.6, 3.13) |
| Connascence (Page-Jones 1992) | general | Kinds of coupling by strength | cargo-coupling lists runtime connascence as out of scope [V] | No. Hard to compute statically beyond what types give |
| Bunch Modularization Quality (Mancoridis et al. 1998) | research | Cluster quality score | none | No. Research value only [U citation] |
| CK CBO and RFC | Java | Coupling between object types; response set size | none | No. Crate and module measures cover the decision we make |
| Code Maat, CodeScene hotspots | general | Change frequency times complexity | kimun `km hotspots` [V] | Yes, scheduled report via kimun |

## 5. Anti-gaming rules that apply to every measure

1. **Protected files.** `architecture.toml`, `deny.toml`, `docs/quality/arch-baseline.json`, `**/public-api.txt`, and `[workspace.metadata.cargo-semver-checks]` are listed in CODEOWNERS. The xtask also diffs them against `origin/main` and fails unless the PR has a label that only a human can apply.
2. **Suppression budget.** Every in-code suppression of a structural rule names the rule and carries a reason. rustqual caps suppressed code at `max_suppression_ratio = 5%` by default and reports stale ones as `ORPHAN-001` [V]. Our xtask applies the same idea: count suppressions per crate and ratchet the count.
3. **One-way ratchet.** Report-only measures still feed the baseline. A PR may not make them worse without a human label, so "report-only" never means "ignored".
4. **Tool output is the source of truth.** The agent reads `target/arch/*.json`; it never writes those files. The xtask regenerates them on every run.
5. **Agent-facing messages.** Each failure prints the rule, the edge or item, the file and line where known, and the allowed fix. Agents fix faster when the message names the fix.

## 6. Proposed xtask layout for structure checks

- `cargo xtask arch check` (fast, gate): 3.7, 3.9, rules-file coverage, protected-file diff.
- `cargo xtask arch metrics` (fast, report): 3.1 to 3.3, 3.6, 3.17 and 3.21 on the crate graph. Writes `target/arch/metrics.json`.
- `cargo xtask arch api` (full, gate): 3.4, 3.5, 3.18 to 3.20. Needs the pinned nightly for rustdoc JSON, except semver-checks, which runs on stable.
- `cargo xtask arch modules` (full): 3.8, 3.10, 3.12 to 3.16, 3.28 through cargo-modules and rustqual.
- `cargo xtask arch ratchet` (full, gate): 3.29.
- `cargo xtask arch history` (scheduled, report): 3.22, 3.24 to 3.26, 3.27 volatility, kimun hotspots.

Libraries inside xtask: `guppy` (or `krates`), `rustdoc-types`, `public-api`, `serde_json`, `toml`. External binaries, pinned in one tools file: `cargo-modules`, `cargo-public-api`, `cargo-semver-checks`, `cargo-deny`, `rustqual`, `kimun`, `cargo-coupling`. All are Rust and install with `cargo install --locked` or `cargo binstall`. No Node or Python tool is needed for this area.

## 7. Summary table

| # | Measure | Aspect | Tool | Version | Tier | Gate or report | Threshold | Verified |
|---|---|---|---|---|---|---|---|---|
| 3.1 | Afferent coupling Ca | coupling | xtask + guppy | 0.19.1 | fast | report | none, ratchet | yes (tool); formula yes |
| 3.2 | Efferent coupling Ce | coupling | xtask + guppy | 0.19.1 | fast | report | none, ratchet | yes |
| 3.3 | Instability I | stability | xtask; rustqual (module) | 0.19.1; 1.8.3 | fast | report | none (rustqual default 0.8) | yes |
| 3.4 | Abstractness A | abstraction | xtask + rustdoc-types; archunit | 0.61.0; 0.0.4 | full | report | none | yes (tools); Rust definition is ours |
| 3.5 | Distance D | balance | xtask; archunit | 0.0.4 | full | report | none | yes |
| 3.6 | SDP violations | stability | xtask; rustqual | 1.8.3 | fast | report, then gate on new | margin 0.1 (proposal) | yes (tools); Arcan 30% via summary |
| 3.7 | Crate cycles | cycles | guppy `cycles()` | 0.19.1 | fast | gate | 0 (rule) | yes |
| 3.8 | Module cycles | cycles | cargo-modules `--acyclic` | 0.28.0 | full | gate on new | 0 new | yes; exit code no |
| 3.9 | Crate layer rules | layering | xtask + guppy | 0.19.1 | fast | gate | 0 (rule) | yes |
| 3.10 | Module layer rules | layering | cargo-modules DOT or cargo-layers | 0.28.0; 0.1.0 | full | report, then gate | 0 new | yes |
| 3.11 | Wrapped third-party edges | layering | cargo-deny bans | 0.22.2 | full | gate | 0 | yes |
| 3.12 | Fan-in, fan-out | coupling | rustqual; cargo-modules DOT | 1.8.3; 0.28.0 | full | report | none (defaults 15, 12) | no (Henry-Kafura formula from recall) |
| 3.13 | Hub-like dependency | coupling | xtask | n/a | full | report | 90th percentile both (proposal) | no |
| 3.14 | Module nesting depth | structure | xtask; cargo-modules | 0.28.0 | fast or full | report | 4 (proposal) | yes (tool) |
| 3.15 | Module depth (interface ratio) | structure | xtask | n/a | full | report | none | no |
| 3.16 | Cohesion LCOM4 | cohesion | rustqual; archunit | 1.8.3; 0.0.4 | full | report | LCOM4 >= 2 flags (heuristic) | yes |
| 3.17 | Propagation cost | coupling | xtask | n/a | fast (crates), full (modules) | report | none, trend | yes (formula from paper) |
| 3.18 | Public API surface and growth | API | cargo-public-api; public-api | 0.52.0; 0.52.2 | full | gate on unreviewed change | 0 unreviewed removals or changes | yes |
| 3.19 | Leaked dependency types | API | xtask + rustdoc-types | 0.61.0 | full | gate (published crates) | 0 outside allow list | yes (lint unstable) |
| 3.20 | Semver breaks | API | cargo-semver-checks | 0.51.0 | full | gate | 0 (rule) | yes |
| 3.21 | Crate graph shape, CCD, NCCD | structure | xtask + guppy | 0.19.1 | fast | report | none | no (Lakos formula from recall) |
| 3.22 | Build critical path | structure | cargo `--timings` | toolchain | scheduled | report | none | no (JSON mode) |
| 3.23 | External deps and duplicates | dependencies | cargo-deny; xtask | 0.22.2 | full | gate (duplicates) | 0 duplicates unless skipped with reason | yes |
| 3.24 | Change coupling | history | kimun `km tc` | 0.53.0 | scheduled | report | none (tool STRONG 0.5) | yes |
| 3.25 | Co-change without static edge | history | xtask + kimun | 0.53.0 | scheduled | report | none | no |
| 3.26 | Cross-crate change spread | history | xtask + git | n/a | scheduled | report | none | no |
| 3.27 | Balanced coupling | coupling | cargo-coupling | 0.4.1 | full | report | tool defaults only | yes |
| 3.28 | Orphan files | structure | cargo-modules `orphans --deny` | 0.28.0 | full | gate | 0 | yes |
| 3.29 | Fitness suite and baseline ratchet | practice | xtask | n/a | full | gate on regression | no regression | yes (concept) |

## 8. Open spikes

- **S1.** Does cargo-deny `bans.deny` with `wrappers` apply when the banned crate is a workspace member? Test with two path crates. If yes, part of 3.9 moves into `deny.toml`.
- **S2.** Time `guppy` graph load plus all crate metrics on a 30-crate workspace. Confirm it fits the fast tier (target under 2 s warm).
- **S3.** cargo-modules: exact exit codes for `--acyclic` and `orphans --deny`, run time per crate, and false positives from `use super::*`. Decide cargo-modules DOT versus cargo-layers for 3.10.
- **S4.** rustdoc JSON: pin one nightly that both `cargo-public-api` 0.52.x and our `rustdoc-types` version accept. Record the `FORMAT_VERSION`.
- **S5.** Run rustqual 1.8.3 and cargo-coupling 0.4.1 on one real crate. Compare their instability, fan-out and LCOM4 numbers with our xtask. Keep one, or neither.
- **S6.** Check whether `cargo-semver-checks` has any machine-readable output mode beyond exit codes (look at its `-Z` flags).
- **S7.** Decide the Rust definition of abstractness: do generic functions with trait bounds count as abstract? Measure A both ways on the first crates and pick the one that matches reviewer judgment.
- **S8.** Re-check `-Zpublic-dependency` and `exported_private_dependencies` status each Rust release; when stable, replace the xtask walk in 3.19 with the lint.
- **S9.** After three months of history, run `km tc` and `km hotspots` and decide whether 3.24 to 3.26 earn a place in the weekly report.
- **S11.** Check what `cargo semver-checks --baseline-rev origin/main` reports when a PR breaks the API but leaves the version unchanged at 0.x. If it infers a patch bump and fails, the gate works before the first release. If not, pass `--release-type minor` or `patch` explicitly from xtask.
- **S10.** Read the primary texts marked [U]: Martin 1994 and 2002, Lakos 1996, Henry and Kafura 1981, Basili et al. 1996, Zimmermann and Nagappan 2008, Cataldo et al. 2009. Replace [U] with page numbers.

## 9. Sources

Tools (read this session):

- https://docs.rs/guppy/latest/guppy/ and https://docs.rs/guppy/latest/guppy/graph/struct.Cycles.html
- https://github.com/regexident/cargo-modules
- https://github.com/cargo-public-api/cargo-public-api (README; `cargo-public-api/src/arg_types.rs`, `src/main.rs`)
- https://github.com/obi1kenobi/cargo-semver-checks (README and `src/main.rs` at tag v0.51.0; `src/lints` listing)
- https://embarkstudios.github.io/cargo-deny/checks/bans/cfg.html and https://embarkstudios.github.io/cargo-deny/cli/common.html
- https://github.com/nwiizo/cargo-coupling
- https://github.com/SaschaOnTour/rustqual (README, `book/reference-configuration.md`, `book/coupling-quality.md`, `book/module-quality.md`)
- https://docs.rs/archunit/latest/archunit/ (`DistanceMetric`, `LcomMetric`)
- https://github.com/mtanasiewicz/rust-archaven, https://github.com/AprilNEA/cargo-layers
- https://github.com/lnds/kimun
- crates.io API `https://crates.io/api/v1/crates/<name>` and `gh api repos/<repo>` for versions, dates and activity

Papers, books and articles:

- MacCormack, Rusnak, Baldwin, "Exploring the Structure of Complex Software Designs", Management Science 52(7), 2006, pp. 1015 to 1030; working paper https://www.hbs.edu/ris/Publication%20Files/05-016.pdf (definition and numbers read)
- Mo, Cai, Kazman, Xiao, Feng, "Decoupling Level: A New Metric for Architectural Maintenance Complexity", ICSE 2016, doi 10.1145/2884781.2884825 (abstract)
- D'Ambros, Lanza, Robbes, "On the Relationship Between Change Coupling and Software Defects", WCRE 2009, doi 10.1109/WCRE.2009.19 (abstract)
- Gruevski et al., "Semver violations are common, better tooling is the answer", https://predr.ag/blog/semver-violations-are-common-better-tooling-is-the-answer/ (2023-09-07)
- Hyrynsalmi, Leppänen, Peltonen, "A Validation of Martin's Metric", 2009, https://research.utu.fi/converis/portal/detail/Publication/3094836 (abstract)
- Ford, Parsons, Kua, *Building Evolutionary Architectures*, O'Reilly, ch. 2 excerpt
- Aivosto cohesion metrics reference, https://www.aivosto.com/project/help/pm-oo-cohesion.html (summary of CK, Henderson-Sellers, Hitz and Montazeri, Bieman and Kang)
- https://en.wikipedia.org/wiki/Software_package_metrics (Martin definitions quoted from the 2002 book)
- RFC 3516, https://rust-lang.github.io/rfcs/3516-public-private-dependencies.html, and https://rust-lang.github.io/rust-project-goals/2026/pub-priv.html
- Arcan architectural smell papers, Università di Milano-Bicocca (via search summaries; definitions not read in full)
- From recall only [U], listed so spike S10 can find them: Martin 1994 and 2017; Lakos 1996; Henry and Kafura 1981; Chidamber and Kemerer 1994; Hitz and Montazeri 1995; Basili, Briand, Melo 1996; Zimmermann and Nagappan 2008; Gall, Hajek, Jazayeri 1998; Cataldo et al. 2009; Raemaekers et al. 2014; Ousterhout 2018; Melton and Tempero 2007; Page-Jones 1992; Mancoridis et al. 1998.
