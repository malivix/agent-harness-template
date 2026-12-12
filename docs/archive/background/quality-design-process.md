# Research note: design process standard (prefix DES, file design.md)

Background research from the nexo project, dated 2026-11-28; kept unchanged. Links to nexo files may not resolve.

Date: 2026-11-28
Recheck: 2027-05-28
Scope: when a change needs a design record, what an ADR or design section holds, fitness functions, and checks that the docs match the code. It feeds the Design records section of [design.md](../../../template/docs/standards/design.md).
Status: research notes, **Proposed**. Every recommendation is Proposed. Only the owner accepts a rule.

1. Question: when does a change need a design record, and which parts of that record can a machine check?
2. Class: New layer. It feeds a new standards file. The source table in section 2 has 25 rows; three of them were not fetched.
3. Criteria: a primary source read this session; a rule that names its measure, start threshold, false positives and gaming; no repeat of a rule that exists.
4. Decision: the rules and QM rows of the Design records section of design.md.
5. Out of scope: the ADR and plan rules that docs.md already holds (section 1 lists them).

Review marks. A second agent reviewed the draft built on this note on 2026-11-28, not this note. Its verification log gives two marks here. **Review: contradicted** means the review found the claim wrong at its source. Read the claim as [U], whatever label it shows. The review's corrected fact follows the mark. **Review: not confirmed** means the review left the claim open.

Rule IDs, QM numbers and spike names inside this note are its own working labels. They are not standards IDs. The standards assign their own IDs.

## How to read this

Evidence labels follow README.md. [V] means read at the primary source in this session. [A] means seen only in a search abstract or a secondary summary. [U] means unverified: recall, or not fetched. Checked on 2026-11-28.

## 1. What exists already (do not repeat)

- DOC section 3 and DOC-04 (docs.md): ADR template from MADR, one status line, at least two options with one con each, a `Confirmation` line naming `check:<step-id>` or `manual: <who>`. `check:adr` is planned.
- ADR required only for three triggers: raising a threshold, promoting a measure to a gate, each decision that architecture section 21 lists (ADR 0001 to 0023).
- DOC section 4: a plan is required for work longer than one session or for a public API, schema, security or irreversible change. A plan has a Decision log but no options section.
- QM-31 layers and cycles, QM-34 module cycles (report), QM-36 public API delta, QM-37 semver, QM-133 API shape, QM-134 contract snapshots, QM-61 cargo-deny.
- CODE-11, CODE-40, `harness/architecture.toml`: a new crate or a new direct dependency is already a protected edit, so the owner sees it.
- GIT-02 trailers (`Api-change:`, `Test-change:`, `No-test:`, `Large-change:`).

Gaps this standard can fill: no rule says when a design note is needed before code; ADR triggers are not tied to the diff; ADR `Confirmation` is not resolved against real checks; no fitness-function register; no check that docs match the code structure; no scenario-based review for big changes.

## 2. Sources and what they say

| Source | URL | Label | Fact used |
| --- | --- | --- | --- |
| MADR template | https://adr.github.io/madr/ | [V] for the development template, 4.0.0 minimal and bare templates not read | Considered Options and Decision Outcome are required. Confirmation, Consequences, Pros and Cons, More Information are optional. Front matter has status, date, decision-makers, consulted, informed. More Information may hold revisit criteria. |
| Nygard, Documenting Architecture Decisions | https://www.cognitect.com/blog/2011/11/15/documenting-architecture-decisions | [V] | "Architecturally significant" means a decision that affects structure, non-functional characteristics, dependencies, interfaces or construction techniques. One or two pages. Numbers never reused. Reversed decisions stay, marked superseded. |
| AWS ADR process | https://docs.aws.amazon.com/prescriptive-guidance/latest/architectural-decision-records/adr-process.html | [V] | Same five significance classes, cited to Richards and Ford 2020. ADR immutable once accepted. Reviewer links the ADR when code violates it. Review meeting reads for 10 to 15 minutes. |
| Rust RFC process | https://github.com/rust-lang/rfcs/blob/master/README.md | [V] | A "substantial" change needs an RFC. A refactor with no meaning change, or a measurable improvement of speed or warnings, needs a normal PR. A PR that implements a substantial feature without an RFC may be closed. FCP lasts ten days. |
| Google design docs | https://www.industrialempathy.com/posts/design-docs-at-google/ | [V] | Write one when the design is ambiguous. Three yes answers to five questions suggest a doc. Sections: context and scope, goals and non-goals, design, alternatives considered, cross-cutting concerns. **Review: contradicted.** The review reports the heading as "The actual design", and the test as "3 or more" yes answers. Skip it when the solution is obvious or the doc is only a manual. Mini doc is 1 to 3 pages. |
| ATAM, SEI | https://sei.cmu.edu/library/architecture-tradeoff-analysis-method-collection/ | [V], **Review: not confirmed.** | Nine steps. Outputs: utility tree, scenarios, risks and non-risks, sensitivity and trade-off points, risk themes. Takes three to four days with a trained team. No "lite" form on that page. |
| Building Evolutionary Architectures, ch 2 | https://oreilly.com/library/view/building-evolutionary-architectures/9781492097532/ch02.html | [A] (page blocked, quote from search snippet) | A fitness function gives an objective integrity assessment of an architectural characteristic. Categories: atomic or holistic, triggered or continual, automated or manual. |
| ADR study, Buchgeher et al., IEEE Access 2023 | https://research.jku.at/en/publications/using-architecture-decision-records-in-open-source-projects-an-ms/ | [V] abstract only | About half of repositories with ADRs hold one to five ADRs. Most use Nygard's template. Sustained use is a team activity. Does not say whether ADRs are updated. |
| LLM check of ADR violations | https://arxiv.org/html/2602.07609v1 | [V] | 980 ADRs from 109 repositories. Best model accuracy 0.911 on 305 human-checked cases. Errors concentrate in infrastructure decisions and principle-driven decisions. Takeaway: a decision that names code is checkable. An intent decision is not. |
| SlopCodeBench | https://arxiv.org/html/2603.24755 | [V] preprint | 36 problems, 196 checkpoints, 15 agents. Erosion is the share of mass `CC x sqrt(SLOC)` held by functions with CC above 10. Erosion rose in 77% of agent runs. A plan-first prompt and an anti-slop prompt cut initial erosion but did not stop the trend, and cost about 12% more per checkpoint. **Review: contradicted.** The review reports 77% of trajectories, not runs. The prompts cut initial erosion, not the rate. The 12.1% is an average. The study is Python only. **Review: not confirmed.** Which tool computed CC and SLOC. |
| Agent architecture violations, Slater | https://arxiv.org/abs/2512.04273v1 | [A], pilot, one application | Hexagonal architecture rules checked by AST. One model had 0% violations, an open model 80%. Do not rely on the numbers. Direction only: lint the boundaries. |
| markdownlint MD043 | https://github.com/DavidAnson/markdownlint/blob/main/doc/md043.md | [V] | `headings` array with `*`, `+`, `?`, `%regex` wildcards. Reports the first bad heading. Needs a per-folder config, not verified. |
| cargo-modules | https://docs.rs/crate/cargo-modules/latest | [V] | Version 0.28.0 (2026-10-18), MPL-2.0. `dependencies --acyclic` fails on cycles. `orphans --deny` fails on orphan files. |
| cargo-deny bans | https://embarkstudios.github.io/cargo-deny/checks/bans/cfg.html | [V] | `deny` with `wrappers` limits direct users of a banned crate. `features` allow and deny lists per crate. |
| cargo-public-api | https://github.com/cargo-public-api/cargo-public-api | [V] | `diff ref1..ref2` between git refs. Needs a recent nightly. MIT. No `--deny` flag documented. Snapshot via test and `UPDATE_SNAPSHOTS=yes`. |
| cargo-pup | https://github.com/DataDog/cargo-pup | [V], **Review: not confirmed.** | ArchUnit-style rules for Rust: module path regex, function length, trait implementor naming. Needs a pinned nightly with rustc-dev. Apache-2.0. Version 0.1.x, early. Not an official Datadog project per its author [A]. |
| ArchUnit | https://www.archunit.org/userguide/html/000_Index.html | [V] | Java only. Layer, onion and cycle rules as tests. `FreezingArchRule` stores old violations and fails only on new ones. Pattern worth copying. |
| arc42 | https://docs.arc42.org/home/ | [V], **Review: not confirmed.** | 12 sections: goals, constraints, context, solution strategy, building blocks, runtime, deployment, crosscutting, decisions, quality requirements, risks, glossary. CC BY-SA 4.0. No section marked required. |
| C4 model | https://c4model.com/ | [V] | Four levels: system context, container, component, code. Notation and tooling independent. |
| Structurizr docs | https://docs.structurizr.com/dsl/cookbook/ | [V] partial | CLI lists `validate` and `export` to Mermaid and PlantUML. What validate checks and the CLI licence are unverified. |
| Parnas and Weiss, active design reviews | https://apps.dtic.mil/sti/pdfs/ADA163188.pdf | [A] | Citation only (ICSE 1985, pp 132 to 136). Reviewers get specific questions tied to their expertise. Method text not read. |
| A Philosophy of Software Design | https://web.stanford.edu/~ouster/cgi-bin/book.php | [V] edition facts only | Second edition 2021. Deep modules and design it twice come from secondary notes (https://lethain.com/notes-philosophy-software-design/), so [A]. The book has no metric for depth. |
| Fundamentals of Software Architecture (Richards, Ford) | none fetched | [U] | Cited by AWS for the five ADR significance classes [V on AWS]. Its chapters on coupling, architecture characteristics and fitness functions were not read. |
| Martin stability metrics (Ca, Ce, instability, distance from main sequence) | none fetched | [U] | Recall only. Must be checked at a primary source before a rule names a formula. |
| cargo-semver-checks | not fetched | [U] | Already in QM-37. No new claim made here. |

No study found that shows design docs or ADRs reduce defects. The ADR and RFC practice rests on practitioner reports. Say so in the standard. **Review: not confirmed.** The absence of such a study.

## 3. Candidate rules with machine checks

Each rule lists the measure, a start threshold, false positives, gaming and what is unverified. Stage follows HAR-07: planned, then report, then gate by owner ADR. Thresholds below are proposals.

### DES-01 A diff that matches an ADR trigger names its ADR

- Rule: A change that matches a trigger below carries a trailer `Adr: NNNN` or `Design: <path>`. `No-adr: <reason>` is allowed only for the "new pub trait" and "new feature flag" triggers.
- Source: Nygard and AWS significance classes [V]; Rust RFC "substantial" test [V].
- Triggers, each machine detectable from the diff against the merge base:
  1. New `[package]` under `crates/` (structure). Reads `cargo metadata` before and after.
  2. New or removed edge between workspace crates, or a changed `layer` value in `harness/architecture.toml` (structure, dependencies).
  3. New direct dependency row in the allowlist (construction technique, dependencies). Reads CODE-40's list.
  4. New `pub trait` or new `pub` item in a crate marked as a boundary (interfaces). Needs a syn walk of changed files, or `cargo public-api diff` [V] (nightly needed).
  5. Any change under `contracts/` or the contract snapshots of QM-134 (interfaces).
  6. New Cargo feature or new `unsafe = true` crate (construction, non-functional).
  7. A diff that touches more than N crates, where N starts at 3 (start value is a guess, no source).
- Check: new xtask step `design-trigger`. Output lists each matched trigger and the trailer found. Resolves the trailer: the file exists, the number matches `NNNN-*.md`, the status is in the allowed set, and the ADR is in this diff or already on the default branch.
- Start: report. Gate once two weeks of reports show few false positives (rule of thumb, no source). **Review: not confirmed.** The false-hit rate of each trigger on real commits.
- False positives: pub trait in `#[cfg(test)]`, sealed traits, `pub(crate)` items, traits in test support crates, moves between modules that look like new items. Counter: exclude test paths, count only items new by path and name, use `No-adr`.
- Gaming: an empty ADR, a copy of an old ADR, or abuse of `No-adr`. Counters: DES-03 checks ADR shape; the number of `No-adr` trailers per month is a report line; the owner approves every ADR acceptance already (HAR-05).
- Unverified: syn walk accuracy for "new pub trait"; whether `cargo public-api` is stable enough in CI (QM-36 already has this open).

### DES-02 A design note exists before code for a non-trivial change

- Rule: A plan (DOC section 4) for a change that matches a DES-01 trigger, or that touches more than one layer, holds a "Design" section with the parts below. Skip it when the Google test says the solution is obvious: the plan says "obvious" with one line of reason, and no trigger matched.
- Source: Google design docs [V]. Mini doc 1 to 3 pages [V].
- Required parts: context and scope, goals and non-goals, design, alternatives considered with at least two rows, cross-cutting concerns (security, observability, test, compatibility), and the fitness function (DES-04).
- Check: extend `check:plans`. Required heading list is checked by xtask. MD043 is an option but per-folder use is unverified, so prefer xtask.
- Measures: all headings present and in order; "Alternatives considered" has two or more options; each option has a "Rejected because" or "Chosen because" line of at least 10 words; no placeholder text (existing `placeholders` step).
- Start: report on plans that carry a DES-01 trigger.
- False positives: trivial plans. Counter: the "obvious" line, capped as a report count.
- Gaming: filler words, a strawman option. A machine cannot tell a strawman from a real option. See section 4.
- Unverified: the 10 word floor is a guess.

### DES-03 An ADR compares options against named drivers

- Rule: An ADR lists drivers with IDs (D1, D2 and so on). Each option has a verdict cell for each driver. The outcome names the drivers that decided it. Each option has a Bad argument (already DOC-04).
- Source: MADR drivers and Pros and Cons sections [V]; Nygard consequences, positive, negative and neutral [V]; Ousterhout design it twice [A].
- Check: extend `check:adr`. Counts: drivers at least 2; options at least 2; every option row covers every driver; the Decision Outcome text cites at least one driver ID; the Confirmation line resolves (DES-05).
- Start: gate from M1 together with `check:adr`.
- False positives: ADR of one driver, such as "owner mandate". Counter: allow one driver when the ADR header says `Mandated: owner`.
- Gaming: write "ok" in each cell. Counter: cell length floor of 3 words, and the rule "each option has a Bad line naming a driver ID".
- Unverified: none beyond thresholds.

### DES-04 A decision that code can break has a fitness function

- Rule: When an ADR states a structural or measurable property, such as a layer edge, a size limit, a latency bound or a banned crate, the ADR names the check that enforces it. Each fitness function ships with a negative fixture that the check must reject.
- Source: fitness function definition [A]; ArchUnit rule style [V]; LLM study shows code-named decisions are checkable and intent decisions are not [V].
- Check: new xtask step `fitness`. It reads `harness/fitness.toml`, one row per fitness function: `adr`, `check` (a gates.toml step or a test name), `kind` (atomic or holistic), `trigger` (per commit, per release, continual), `fixture` (a path). It fails when the `check` does not exist, or when running the check on the fixture does not fail.
- The fixture test is the strongest part. It catches a check that always passes. It also fits the harness self-test idea of QM-102.
- Start: report. Gate for rows created after M1.
- False positives: ADRs with intent only (for example "prefer clarity"). Counter: such ADRs say `Confirmation: manual: <who>` and are counted, never failed.
- Gaming: a fixture that fails for the wrong reason. Counter: the fixture row names the expected error ID or message substring, and the check compares it.
- Unverified: exact set of ADRs that map to a fitness function; the book's category list was read only through a snippet [A].

### DES-05 Every `Confirmation` line resolves, and the register has no dangling rows

- Rule: `check:<step-id>` in an ADR names a step in `harness/gates.toml`. `manual: <who>` is allowed and counted. A removed step that an Accepted ADR names is a failure.
- Source: MADR Confirmation [V]; STD-02 (README) already applies the same idea to rules.
- Check: extend `check:adr`. Compare ADR text to `gates.toml` and QM rows. Report: share of Accepted ADRs with `manual:`.
- Start: gate with `check:adr` from M1. The `manual:` share starts as a report.
- False positives: a step renamed. Counter: the rename commit must change both.
- Gaming: point every ADR at one generic step such as `fmt`. Counter: reject a small deny list of generic steps, and DES-04 fixtures for new rows.

### DES-06 Supersede and reject records stay consistent

- Rule: `Superseded by NNNN` points to an ADR whose header says `Supersedes` the old one, and the reverse. ADR numbers have no gaps and no reuse. A Rejected ADR keeps its file and its options.
- Source: Nygard [V]; AWS [V].
- Check: extend `check:adr`. Build the graph. Fail on one-way links, gaps, duplicate numbers, or a deleted ADR file (compare with the merge base).
- Start: gate with `check:adr`. Cheap and exact.
- False positives: none expected.
- Gaming: delete and recreate. Counter: the deleted-file test uses the merge base list.

### DES-07 Architecture docs match the code structure

- Rule: The crate list and layer edges in architecture.md equal `harness/architecture.toml` and `cargo metadata`. Prefer a generated Mermaid block over a hand drawn one.
- Source: C4 levels [V] (container and component views); arc42 building block view [V]; Structurizr export to Mermaid exists [V], its licence is unverified so do not depend on it.
- Check: xtask `arch-docs`. Generates a table and a Mermaid graph from `architecture.toml` and compares with the marked block in architecture.md (same pattern as the synced-copy check of QM-98). Fails on any difference.
- Start: gate once ADR 0001 is accepted. The marked block makes false positives rare.
- False positives: hand notes inside the block. Counter: markers, only the inside is compared.
- Gaming: none useful, since the source is protected.
- Unverified: Mermaid rendering in the docs host. **Review: not confirmed.**

### DES-08 Coupling measures from cargo metadata (report first)

- Rule: Report per crate: fan-in, fan-out (workspace crates), longest dependency chain, and the stable dependencies check: no crate depends on a less stable crate. Instability I = Ce / (Ca + Ce) [U].
- Source: Martin metrics [U]. QM-31 already enforces layers and cycles. This adds trend lines only.
- Check: xtask `coupling`, input `cargo metadata`. Start: report only. A ceiling needs a baseline from M1. No number is proposed here because none has a source.
- False positives: the types crate has high fan-in by design. The bin has high fan-out by design. Counter: compare within a layer.
- Gaming: merge crates or add a pass-through crate to dodge fan-out. Counter: the crate list is protected and a new crate triggers DES-01.
- Unverified: the formulas, until read at a primary source.

### DES-09 Public surface growth is explained

- Rule: A change that adds more than K public items to a crate carries a `Design:` or `Adr:` trailer. A pass-through function that only forwards its arguments is reported.
- Source: Ousterhout shallow module and pass-through red flags [A, secondary]. No metric for depth exists in the book [V for the book page, which lists none].
- Check: syn xtask or `cargo public-api diff` [V] for the count; syn for pass-through (body is one call with the same arguments). Start: report. K starts at 10, a guess with no source.
- False positives: generated code, re-exports, builder setters, trait impl forwards. Counter: skip `pub use`, derive output and trait impl blocks.
- Gaming: bundle items into one big enum or macro. Counter: QM-19 on macros, QM-17 on type size.
- Unverified: whether any public-items-per-line ratio predicts design quality. No study found.

### DES-10 Complexity mass trend for agent code

- Rule: Report the erosion share (mass of functions with CC above 10, over total mass) per crate and per pull request, with mass defined as `CC x sqrt(SLOC)`.
- Source: SlopCodeBench definition [V]. Finding: planning prompts alone did not stop erosion [V]. So design notes need gates beside them, not instead of them.
- Check: reuse QM-15 (bca cyclomatic, report until SQ-01). New derived line in the `complexity` step. Start: report, never gate until a baseline exists.
- False positives: generated code and parsers. Counter: QM-19 style path exclusion.
- Gaming: split functions to cut CC. This lowers erosion but may raise coupling. Pair with DES-08 and QM-23 duplication.
- Unverified: whether the Rust tool bca reports CC the same way as the paper's Python tool; the paper's metric was built for Python. **Review: not confirmed.** The paper's CC tool and the bca match. The review confirmed the Python scope.

### DES-11 Quality scenarios in a design note for a new layer or cross-cutting change (ATAM-lite)

- Rule: A design note for a new layer, protocol or cross-cutting change lists quality scenarios in a table: stimulus, response, response measure, priority (H, M, L). Each H row names a QM ID, a `harness/perf.toml` benchmark ID or a test name that measures it. Risks and trade-off points get their own list.
- Source: **Review: not confirmed.** ATAM outputs [V]: utility tree, scenarios, risks, sensitivity and trade-off points. The full method takes three to four days with a trained team [V], so a one-page version for an agent is the proposal. No source tests such a lite form [U].
- Check: xtask table parse. Each H row has a non-empty response measure with a number and a unit, or a resolved ID. Start: report.
- False positives: scenarios that are not measurable yet. Counter: allow `measure: spike SQ-NN`.
- Gaming: invent a measure that is easy. Counter: DES-04 fixture rule.

### DES-12 Required sections of the architecture doc (arc42-lite)

- Rule: architecture.md keeps a fixed heading set that maps to arc42: goals, constraints, context, building blocks, runtime, crosscutting, decisions, quality requirements, risks, glossary. Deployment may be marked "not applicable".
- Source: arc42 section list [V]. **Review: not confirmed.** The site marks none as required, so the subset is a choice.
- Check: xtask heading check, or MD043 with a heading list [V for MD043 syntax; use on one file is likely fine, but unverified].
- Start: gate, since it is cheap.
- Gaming: empty sections. Counter: a word count floor per section, 30 words (guess).

## 4. Review-only rules, and why no measure exists

| Rule | Why no measure exists |
| --- | --- |
| The options in an ADR are real, not strawmen | A real option is judged by domain sense. No tool tells a weak alternative from a fair one. Partial proxy: option text similarity, which catches copy and paste only. |
| The drivers are the right drivers | Needs the owner's goals. The LLM study shows intent and principle decisions had the weakest automated results [V]. |
| Is a design "deep" or well factored | Ousterhout gives red flags, not a metric [A]. Proxies (DES-09) are unvalidated. |
| A change is architecturally significant when no trigger matched | Triggers catch structure, dependency and interface changes. A behaviour or data-flow change can be significant and leave no such trace. The Rust RFC word "substantial" is also a judgement [V]. |
| Quality scenarios are the right ones (ATAM) | Needs stakeholders. Machine check covers shape only. |
| Trade-offs are recorded honestly | A Bad line can be written, but whether it is the true cost is a judgement. |
| Right level of detail in a design note | Google says avoid pasting interface definitions, which age [V]. A line count proxy is possible but arbitrary. |
| Whether to write a design note at all for an obvious change | The "obvious" call is the test itself [V]. Only a count of "obvious" claims is measurable, as a report. |
| Reviewer reads the ADR when code breaks it | AWS describes it as a review step [V]. A fitness function (DES-04) replaces it where code can name the break. |

## 5. Ideas beyond the obvious

1. Negative fixtures for every fitness function (DES-04). A check that cannot fail proves nothing.
2. Frozen violations, from ArchUnit `FreezingArchRule` [V]. Store known violations in a ratchet file. Only new ones fail. QM already uses ratchets, so DES-08 reports can adopt it.
3. Trailer resolution (DES-01). The harness already parses trailers (GIT-02). Resolving `Adr:` against real files adds little code.
4. Dangling confirmation check (DES-05). Shows ADRs whose enforcement was removed.
5. Generated architecture diagrams (DES-07). Removes drift by construction.
6. Counting `manual:` confirmations as a debt line. Rising count means the owner is carrying checks by hand. STD-03 already says a review rule broken twice becomes a check.
7. Option similarity score for ADRs (catches copy paste). Cheap, low value, report only.
8. A `cargo-pup` rule file as an optional fitness engine. It needs a pinned nightly with rustc-dev, and it is at 0.1.x [V]. **Review: not confirmed.** The tools.toml rule "a gate on an unverified tool fails for reasons the agent cannot fix" (harness.md) argues for a spike first. Suggest a spike, not a gate.

## 6. Spikes the standard should name

- SP-A: syn walk for "new pub trait", false positive rate on the first real diffs (DES-01).
- SP-B: `cargo public-api diff ref1..ref2` run time and noise on a 28 crate workspace (DES-01, DES-09). QM-36 may cover it.
- SP-C: cargo-pup on the pinned toolchain: does it build with the nexo nightly, can it express the layer rules of QM-31 (DES-04 option).
- SP-D: MD043 on one file versus an xtask heading check (DES-02, DES-12).
- SP-E: read Martin's stability metrics at a primary source before DES-08 names a formula.
- SP-F: read Fundamentals of Software Architecture chapters on fitness functions and ADRs. Not read here.

## 7. Open points for the author

- **Review: not confirmed.** No study links design docs or ADRs to fewer defects. The standard should justify them by cost of rework for agents (SlopCodeBench shows erosion grows even with plan-first prompts [V]) and by the owner's wish for decisions on record. Do not claim a measured benefit.
- Thresholds N=3 crates, K=10 public items, 10 word floors and 30 word floors are guesses. Mark them proposals that a baseline replaces.
- Owner approval of ADRs is already enforced by HAR-05. DES-01 needs only that the ADR exists in Proposed state, so an agent is never blocked waiting for acceptance. Decide whether code may merge while the ADR is Proposed. Suggested: no, the owner accepts first, since AGT rules already stop at an owner question.

## Sources

The table in [section 2](#2-sources-and-what-they-say) lists each source with its URL and label. The research read them on 2026-11-28. A source marked as a search summary, not fetched or not read was not read in full.
