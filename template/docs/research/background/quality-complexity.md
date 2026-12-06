# Complexity and size measures for the agent harness

Background research from the nexo project, dated 2026-11-28; kept unchanged. Links to nexo files may not resolve.

Status: research note, 2026-11-28.
Scope: which complexity and size measures the `cargo xtask` harness computes, with which tool, at which threshold, and how agents could game each one.
Companion note: `rust-quality.md` (lint policy, tiers, other tools). This note verifies and corrects its complexity parts.

## How to read this

- **[V]** means confirmed today in a primary source: the tool's own repository, crates.io or PyPI, its docs, or source code read locally. The source is named.
- **[U]** means UNVERIFIED. It comes from a secondary source or from recall.
- "Verified" for a tool means the version, release date and claimed features were confirmed against its own pages. No tool was installed or run for this note. Behaviour on our code is unknown until the spikes at the end run.
- "Citation status" is separate from tool status. A paper marked [V] was opened at the primary source. A paper marked [U] was only seen through an abstract page, search result or another tool's docs.
- Clippy facts come from the local clone of `rust-lang/rust-clippy` at commit `6a58c259` (2026-11-27). Latest stable Rust is 1.100.1 (2026-11-27) per `rust-quality.md`.
- Terms used below:
  - **tree-sitter**: a parser library with one grammar per language. It reads source text only. It does not compile or expand macros.
  - **HIR**: the compiler's high-level representation after macro expansion. Clippy's late lints run on it.
  - **SARIF**: a standard JSON format for static-analysis findings. GitHub code scanning reads it.
  - **LCOV**: a plain-text coverage file format. `cargo llvm-cov --lcov` writes it.
  - **baseline**: a committed file that lists known offenders, so the gate fails only on new ones.
  - **ratchet**: a rule that a number may only move in the good direction relative to `main`.
  - **monomorphization**: the compiler copies a generic function once per concrete type it is used with.

## 1. Findings that change decisions

1. **Clippy's `cognitive_complexity` is not SonarSource's Cognitive Complexity.** The source adds 1 per `if`, 1 per multi-arm `match` and 1 per match guard. It then subtracts an adjustment for `return` expressions [V: `clippy_lints/src/cognitive_complexity.rs` lines 71 to 103]. It has no nesting weight. Its docs say it stays in `restriction` so users do not treat it as a measurement tool [V: same file]. The docs point to `excessive_nesting` and `too_many_lines` instead. `rust-quality.md` section 4 sets this lint to 15 citing SonarSource's default. That number does not transfer. Correction: turn the clippy lint off and take cognitive complexity from big-code-analysis.
2. **`big-code-analysis` (`bca`) is the best Rust-native metrics tool found.** It is a hard fork of Mozilla's rust-code-analysis. It computes cyclomatic, cognitive, Halstead, MI, ABC, LOC kinds, NArgs, NExits, NOM, WMC and tokens for Rust. It has a real gate (`bca check`), baselines, suppression markers, SARIF output and documented exit codes [V: repo README and docs book]. Risk: the crate is six months old (created 2026-05-25), has about 600 CLI downloads, and one author made about 2,750 of the commits [V: crates.io API, GitHub contributors API]. Wrap it behind `xtask` so it can be swapped.
3. **Mozilla's `rust-code-analysis` is active but unreleased.** The last crates.io release is 0.0.25 (2023-01-13), yet commits continue to 2026-11-26 [V: crates.io API, GitHub commits API]. Use it only as a git-pinned fallback.
4. **The only Rust-specific threshold data found is one corpus.** bca measured 43 repositories (2026-07-31). The 97.5th percentile for Rust functions is cognitive 8, cyclomatic 8, ABC 20, Halstead effort 34,000, and file PLOC 900 [V: bca docs, "Choosing thresholds"]. This is one project's measurement, not peer-reviewed research. It still shows Rust functions are simple by default, so limits of 10 to 15 flag only real outliers.
5. **`excessive_nesting` counts more than control flow.** Each `impl`, `trait`, inline `mod` and `{}` block adds one level. The lint fires when the level exceeds the threshold [V: `excessive_nesting.rs` `visit_item`, `visit_block`]. A method body inside an `impl` already sits at level 2. A test inside `#[cfg(test)] mod tests` sits at level 2 before any `if`. The value 4 proposed in `rust-quality.md` allows only two nested control blocks in a method. Start at 5.
6. **Macro bodies are a blind spot for the main gate.** bca and other tree-sitter tools likely see a macro call as opaque tokens [U: inferred from tree-sitter design; spike S1 checks]. Clippy `excessive_nesting` skips blocks that come from macro expansion [V: `excessive_nesting.rs` lines 141 and 162]. Clippy `cognitive_complexity` skips a body that comes wholly from a macro [V: line 66]. `too_many_lines` counts source text lines, so macro call lines do count there [V]. Agents can hide branches inside `macro_rules!` or `tokio::select!`. Section 4.14 adds a macro-use measure for this reason.
7. **No clippy setting limits file length.** The only file-size key is `max-include-file-size`, which applies to `include_bytes!` and `include_str!` [V: `book/src/lint_configuration.md`]. File length comes from bca `loc.ploc` or a small xtask.

## 2. What the research says about complexity measures in general

These results apply to every measure below. They set the policy: use few gates, base them on outliers, and report the rest.

- **Size explains most of the signal.** Gil and Lalouche (EMSE 2017, DOI 10.1007/s10664-017-9513-5) studied metric validity. They argue that its correlation with code size largely predicts it [U: abstract-level sources only]. Herraiz and Hassan make a similar argument in "Beyond lines of code" (Making Software, 2010) [U: recall].
- **Cyclomatic complexity is not just size at function level.** Landman, Vinju and Serebrenik (ICSME 2014) studied 17.8M Java methods. They found only a moderate linear correlation between CC and SLOC per method. Aggregating to files or classes raises the correlation [U: CWI repository record and summary]. So CC per function adds information. CC per file mostly repeats size.
- **Metrics predict understandability only weakly.** Scalabrino et al. (IEEE TSE 2019) tested 121 metrics and found none captured understandability well [U: abstract and thesis summary]. Peitek et al. (ICSE 2021, fMRI study, 19 participants, 41 metrics) found metrics explain comprehension "to a limited degree". Text size drove attention and vocabulary size loaded working memory [U: ICSE page and repository summary].
- **Thresholds from benchmarks work better than thresholds from authority.** Alves, Ypma and Visser (ICSM 2010) used a benchmark of 100 systems. They derive risk bands from the share of code volume. For McCabe they got 6, 8 and 14 or 15 at 70%, 80% and 90% of code [V: paper PDF, sections III and IV].
- **Implication for agents.** Agents write long, flat, verbose code with ease. A gate on size and nesting catches the main failure. A gate on composite scores (MI, Halstead) adds noise and invites gaming.

## 3. Tool inventory (checked 2026-11-28)

| Tool | Kind | Latest version and date | Maintained | Install | Notes |
|---|---|---|---|---|---|
| clippy | rustc lint driver | ships with Rust 1.100.1 (2026-11-27) | yes | `rustup component add clippy` | [V] source read at `6a58c259` |
| big-code-analysis-cli (`bca`) | tree-sitter metrics, gate | 2.6.0 (2026-11-17) | yes, single main author | `cargo install big-code-analysis-cli --locked` | MPL-2.0. [V] crates.io, README, docs book |
| rust-code-analysis-cli | tree-sitter metrics | 0.0.25 (2023-01-13) | repo active, no release | git pin | MPL-2.0. [V] crates.io, GitHub commits |
| cargo-crap | CRAP score from syn + LCOV | 0.10.0 (2026-11-25) | yes | `cargo install cargo-crap --locked` | MIT. GitHub "latest release" shows the `crapts` npm tag; use the crates.io version [V] |
| tokei | line counts per language | 15.0.0 (2026-09-06) | yes | `cargo install tokei --locked` | [V] crates.io, README |
| cargo-llvm-lines | LLVM IR lines per generic function | 0.4.48 (2026-08-19) | yes | `cargo install cargo-llvm-lines --locked` | [V] crates.io, README |
| syn | Rust parser for an xtask | 3.0.10 (2026-11-09) | yes | library | [V] crates.io |
| lizard | multi-language CC, length, args | 1.26.1 on PyPI (2026-11-16); GitHub tag 1.26.0 | yes | `uv tool install lizard==1.26.1` (CI only) | Python. Pin the PyPI version [V] |
| scc (boyter) | Go line counter with keyword complexity | 4.1.0 (2026-09-07) | yes | pinned release binary (CI only) | The crates.io crate named `scc` is an unrelated concurrency library [V] |
| rustdoc `--show-coverage` | documented-item ratio | nightly only | yes | `cargo +nightly rustdoc` | [V] rustdoc unstable features page |

These tools were seen on crates.io and not evaluated. All are young with low downloads. `kimun` 0.53.0 (2026-11-25, 1,339 downloads), `arborist-cli` 0.2.1 (2026-05-20, 612), `debtmap` 0.24.1 (2026-09-24, 7,945), `rustqual` 1.8.3 (2026-09-24, 8,730), `omen-cli` 5.1.0 (2026-11-17, 69), `tokmd` 1.15.0 (2026-08-04, 30,358) [V: crates.io API]. `rustqual` is notable for agents: it caps suppressed code with `max_suppression_ratio` (default 5%) and flags stale suppressions [V: README]. `debtmap` combines complexity, LCOV coverage and git history into one risk score [V: README].

## 4. Measures

Each entry answers eight questions in order. They are: (1) definition, (2) evidence, (3) tool, (4) xtask call and output, (5) threshold, (6) tier, (7) gate or report, (8) gaming and counter.

### 4.1 Cyclomatic complexity (McCabe)

1. **Definition.** For a control-flow graph, M = E - N + 2P, with E edges, N nodes and P connected parts. For structured code this equals 1 plus the number of decision points (McCabe, IEEE TSE SE-2(4), 1976) [U: citation from bca docs; paper not opened]. In Rust the decision points are `if`, `else if`, `while`, `for`, `loop` exits, each `match` arm beyond the first, `&&`, `||`, and in bca also `?`.
2. **Evidence.** NIST SP 500-235 (Watson and McCabe, 1996) says the number of tests needed for structured testing equals CC. Section 2.5 says McCabe's limit of 10 "has significant supporting evidence". It adds that limits up to 15 "have been used successfully" [V: NIST PDF]. Weaknesses: a 30-arm `match` scores 30 though it reads as one decision. CC per file mostly measures size (Landman et al., above). Shepperd (Software Engineering Journal, 1988) criticised its theory and validation [U: recall].
3. **Tool.** bca `cyclomatic` and `cyclomatic.modified` per function. `modified` counts a whole `match` as one decision. bca counts `?` by default. Set `cyclomatic_count_try = false` in `bca.toml` to treat `?` as linear error flow [V: bca metrics docs]. lizard and scc are CI-only cross-checks. scc counts keywords in text (`if `, `match `, `&& `, `== ` and others), so its number is a file-level estimate only [V: scc `languages.json`].
4. **xtask call.** `bca check --paths crates --report-format sarif` for the gate. Exit 0 pass, 2 threshold exceeded, 1 tool error [V: bca check docs]. `bca metrics --paths crates -O json -o target/metrics.json` for the per-function tree.
5. **Threshold.** Gate at 10 per function, with `?` not counted. Sources: NIST 500-235 (10) [V], bca Rust p97.5 of 8 [V, one corpus], Alves 90% band of 14 to 15 [V]. bca ships 15 [V].
6. **Tier.** fast on edited files (tree-sitter parse, no build). full on the workspace.
7. **Gate.** CC predicts test effort, and this is a test-heavy project. A limit of 10 flags only the top few percent of Rust functions.
8. **Gaming.** Split one function into helpers that each pass but still form one tangled flow. Move branches into closures, into a lookup table, or into a macro. bca scores closures as their own spaces for `cyclomatic` and `cognitive`, so closure splitting likely passes [U: bca scope table lists closures as function spaces; spike S1 confirms]. Replace `match` with dynamic dispatch through trait objects. Counter: report closures per function (bca `nom.closures`), and pair CC with WMC for `impl` blocks. Count helper functions with one caller (spike S5). Gate macro use (4.14).

### 4.2 Cognitive complexity (SonarSource)

1. **Definition.** Per the white paper v1.7 (29 August 2023), Appendix B [V: SonarSource PDF]. Increment +1 for `if`, `else if`, `else`, ternary, `switch`, loops, `catch`, labelled jumps, each sequence of like boolean operators, and each method in a recursion cycle. Nesting level rises inside `if`, `else if`, `else`, ternary, `switch`, loops, `catch` and nested lambdas. `if`, ternary, `switch`, loops and `catch` also pay a nesting increment equal to their depth. In Rust, `match` plays `switch`, and closures play lambdas.
2. **Evidence.** Muñoz Barón, Wyrich and Wagner (ESEM 2020) meta-analysed existing datasets. Cognitive complexity correlated positively with comprehension time and subjective ratings. Results for correctness and physiological measures were mixed [V: arXiv 2007.12520 abstract]. Lavazza et al. (JSS 197, 2023) concluded it is not a significant improvement over older measures [U: preprint summary]. The white paper itself gives no threshold [V: PDF text]. SonarSource rule S3776 defaults to 15, or 25 for C, C++ and Objective-C [U: Sonar community and eslint-plugin-sonarjs docs].
3. **Tool.** bca `cognitive` per function [V]. bca does not score the recursion increment because it does not resolve calls [V: bca metrics docs]. Do not use clippy `cognitive_complexity` (section 1, finding 1).
4. **xtask call.** Same `bca check` and `bca metrics` calls as 4.1. JSON key `cognitive` per function space.
5. **Threshold.** Gate at 15 per function. Sources: SonarSource default [U], bca default 15 [V]. Rust p97.5 is 8 [V, one corpus], so a gate at 15 fires rarely. It catches only extreme pyramids. Agent feedback in the fast tier is at 10, and bca's agent recipe also suggests a tighter limit there [V]. Ratchet the gate toward 10 after spike S8.
6. **Tier.** fast (edited files) and full.
7. **Gate.** It is the only measure here with a validation study for understandability, and its nesting weight matches the main agent failure: deep `if let` and `match` pyramids.
8. **Gaming.** Flatten nesting with early `return` or `continue` (this is the intended fix, so allow it). Hide branches in `Option` and `Result` combinator chains (`and_then`, `map_or_else`), which score zero. Hide logic in macros. Do not enable clippy `option_if_let_else`: it recommends `map_or` and `map_or_else` over `if let` [V: lint docs], which pushes code toward this blind spot. Counter: report closures per function with bca `nom.closures`, and Halstead volume (4.8), which still sees the chain. Gate macro use (4.14).

### 4.3 Nesting depth

1. **Definition.** Clippy `excessive_nesting`: the count of enclosing `{}` blocks plus `impl`, `trait` and inline `mod` items. Non-inline modules reset to 0. The lint fires when the level exceeds the threshold [V: `excessive_nesting.rs`].
2. **Evidence.** Nesting is the main driver of cognitive complexity's extra cost (white paper rule 3) [V]. No study gives a Rust nesting threshold.
3. **Tool.** clippy `excessive_nesting` (group `complexity`, off until `excessive-nesting-threshold` is above 0) [V]. bca has no nesting metric [V: accepted metric names]. lizard has `-ENS` nesting extensions [V: README], but its Rust support for them is [U].
4. **xtask call.** `cargo clippy --workspace --all-targets --message-format=json -- -D warnings`. Parse `compiler-message` records with `code.code == "clippy::excessive_nesting"`.
5. **Threshold.** `excessive-nesting-threshold = 5`. This allows three control blocks inside a method of an `impl`. No evidence-based threshold. Start at 5, ratchet to 4 if the code stays under it.
6. **Tier.** fast with `cargo clippy -p <crate>` on the edited crate; full on the workspace.
7. **Gate.** Cheap, exact, and runs in the compiler pass the agent already runs.
8. **Gaming.** Move inner blocks into `#[cfg(test)]`-free helper modules in another file, which resets the count. Use `?` and early return (intended). Counter: the CC and cognitive gates catch the moved logic.

### 4.4 NPath

1. **Definition.** The number of acyclic execution paths (Nejmeh, CACM 31(2), 1988) [U: citation via Checkstyle and PMD]. Checkstyle's rules follow [V: checkstyle.org NPathComplexity page].
   - `if`: NP(body) + 1 + NP(cond).
   - `if-else`: NP(then) + NP(else) + NP(cond).
   - Loops: NP(body) + NP(cond) + 1.
   - `switch`: sum of case values + NP(cond).
   - A condition scores its count of `&&` and `||`.
   - A block is the product of its statements.
2. **Evidence.** Checkstyle's default is 200, traced to an informal AT&T Bell Labs limit [V: Checkstyle page; origin U]. GrammaTech argues the expression rules miscount and the metric grows exponentially, so it is hard to act on [U: blog summary].
3. **Tool.** No Rust tool computes NPath. Not in bca, rust-code-analysis or clippy [V: metric lists].
4. **xtask call.** None today. An xtask over `syn` could walk each function body, apply the product and sum rules above with `match` arms as `switch` cases, and saturate at a cap.
5. **Threshold.** No evidence-based threshold.
6. **Tier.** Not adopted.
7. **Neither.** Do not build it. Cognitive complexity already weights nesting, and NPath's exponential growth makes the number hard to explain to an agent.
8. **Gaming.** Not applicable.

### 4.5 Function length

1. **Definition.** Clippy `too_many_lines`: lines of the function span that contain code, skipping blank and comment-only lines. Closures are not checked on their own [V: `too_many_lines.rs`].
2. **Evidence.** Length correlates with defects mainly because it is size (section 2). No study sets a Rust function length limit.
3. **Tool.** clippy `too_many_lines` (pedantic, default 100) [V]. bca reports function LLOC in `bca metrics`, but `bca check` applies `loc.*` at file scope only [V: bca check scope table].
4. **xtask call.** Clippy JSON as in 4.3, code `clippy::too_many_lines`.
5. **Threshold.** `too-many-lines-threshold = 80`, from `rust-quality.md`. No evidence-based threshold. Start at 80, ratchet to 60 once real code exists. rustqual's agent template uses 60 [V: README].
6. **Tier.** fast (single crate) and full.
7. **Gate.** Long functions are the most common agent output defect, and the lint is exact.
8. **Gaming.** Long lines (rustfmt `max_width = 100` caps this), chained calls on one line, or comments turned into code-less lines (comments do not count anyway). Splitting into one-caller helpers. Counter: rustfmt check, Halstead volume in the report (4.8), and spike S5 for one-caller helpers.

### 4.6 File length and lines of code kinds

1. **Definition.** bca has six kinds [V: bca metrics docs]. SLOC counts all lines. PLOC counts non-blank, non-comment-only lines. LLOC counts statement lines. CLOC counts lines with a comment. BLANK counts empty lines. DLOC counts doc comment lines, a subset of CLOC. tokei gives code, comments and blanks per file and language [V: README].
2. **Evidence.** Conte, Dunsmore and Shen (1986) codified physical versus logical lines [U: via bca docs]. Size is the strongest single predictor in the literature (section 2).
3. **Tool.** bca `loc.ploc` and `loc.sloc` at file scope for the gate. tokei for trend reports.
4. **xtask call.** bca as in 4.1. `tokei crates --output json` (JSON is built in; YAML and CBOR need features) [V: README].
5. **Threshold.** Gate `loc.ploc = 600` per file, plus `loc.sloc = 1200` as a backstop. These are bca's shipped defaults, derived from corpus percentiles [V]. bca's Rust p97.5 is 900 PLOC [V]. Gating on PLOC instead of SLOC means writing a doc comment never costs budget [V: bca reasoning].
6. **Tier.** fast and full.
7. **Gate.** Files that grow without limit are an agent habit. The PLOC form does not punish documentation.
8. **Gaming.** Split a file into `part1.rs` and `part2.rs` with no design reason. Counter: the architecture check in `rust-quality.md` section 10 and review. File count growth goes into the trend report.

### 4.7 Argument count

1. **Definition.** Number of parameters of a function, counting `self` in bca [U for `self`]. Clippy counts declared inputs.
2. **Evidence.** A folk metric with no primary study [V: bca lists it as "folk metric"]. bca's default of 5 cites RuboCop ParameterLists (5) and Code Climate (4) [V].
3. **Tool.** clippy `too_many_arguments` (group `complexity`, default 7) [V]. bca `nargs` [V]. Related: `fn_params_excessive_bools` (`max-fn-params-bools`, default 3) and `struct_excessive_bools` (`max-struct-bools`, default 3) [V].
4. **xtask call.** Clippy JSON, codes `clippy::too_many_arguments` and `clippy::fn_params_excessive_bools`.
5. **Threshold.** `too-many-arguments-threshold = 5`, `max-fn-params-bools = 1`, `max-struct-bools = 2`. Source: bca default and RuboCop for 5 [V]. Bool limits have no evidence-based threshold.
6. **Tier.** fast and full.
7. **Gate.** Exact and cheap.
8. **Gaming.** Bundle unrelated arguments into a struct or tuple, or pass a context object that carries everything. Counter: review the type: clippy `type_complexity` catches large tuples, and a struct with more than about 8 public fields shows in bca `npa` (report).

### 4.8 Halstead measures

1. **Definition.** Inputs are unique operators n1, unique operands n2, and totals N1 and N2 [V: bca metrics docs, which name this bugs variant].
   - Vocabulary n = n1 + n2. Length N = N1 + N2.
   - Volume V = N log2 n. Difficulty D = (n1 / 2)(N2 / n2).
   - Effort E = D V. Time T = E / 18 seconds. Bugs B = E^(2/3) / 3000. Source: Halstead, Elements of Software Science, 1977 [U: via bca docs].
2. **Evidence.** Hamer and Frewin (ICSE 1982) judged the original validation experiments poorly designed [U: bibliographic record and NIST note summary]. The time and bugs formulas use constants fitted to 1970s programs [V: bca docs say the same]. Peitek et al. found vocabulary size loads working memory, which supports volume as a signal [U].
3. **Tool.** bca `halstead.*` per function [V]. How bca classifies Rust tokens as operators or operands is documented per language, but was not checked for Rust specifically [U].
4. **xtask call.** `bca metrics -O json`; keys `halstead.volume`, `halstead.effort` and others.
5. **Threshold.** No evidence-based threshold. bca's `halstead.effort = 50000` is percentile-derived, and Rust p97.5 is 34,000 [V]. Start report-only and ratchet.
6. **Tier.** scheduled (weekly trend).
7. **Report-only.** The derived formulas lack validation, and volume repeats size.
8. **Gaming.** Rename variables to reuse fewer operands, or move literals into constants. Counter: none needed for a report.

### 4.9 Maintainability index

1. **Definition.** MI = 171 - 5.2 ln(HV) - 0.23 CC - 16.2 ln(LOC), with HV the Halstead volume. The SEI variant adds 50 sin(sqrt(2.4 CM)), with CM the comment ratio. Visual Studio rescales to max(0, MI x 100 / 171) [V: bca metrics docs]. Sources: Oman and Hagemeister (1992), Coleman et al. (IEEE Computer, 1994) [U: via bca docs].
2. **Evidence.** van Deursen (2014) found no clear basis for the coefficients. He notes vendors never recalibrated them. He cites a study where LOC, not MI, related to maintenance efficiency [U: blog post summary]. MI is a function of three measures we already collect.
3. **Tool.** bca `mi.original`, `mi.sei`, `mi.visual_studio` [V].
4. **xtask call.** `bca metrics -O json`, key `mi`.
5. **Threshold.** None. Do not gate.
6. **Tier.** scheduled.
7. **Report-only.** Kept only so a trend dashboard can show it. Do not show it to agents as a target.
8. **Gaming.** The SEI variant rewards comment lines, so an agent could pad comments. Counter: do not use the SEI variant; use `mi.visual_studio` if any.

### 4.10 ABC score

1. **Definition.** A vector of Assignments, Branches (calls) and Conditions (Fitzpatrick, C++ Report, 1997). Its size is sqrt(A^2 + B^2 + C^2) [V: bca docs give the formula and rules; paper U]. In Rust bca omits `try` and `catch`, and the `_` arm is not a condition [V].
2. **Evidence.** No validation study found. It captures call density, which CC misses.
3. **Tool.** bca `abc` per function [V].
4. **xtask call.** `bca metrics -O json`, key `abc`; `bca check --threshold abc=40` if gated later.
5. **Threshold.** No evidence-based threshold. bca default 40 sits between RuboCop AbcSize 17 and Flog's 60 [V]. Rust p97.5 is 20 [V]. Start report-only and ratchet.
6. **Tier.** full (report).
7. **Report-only.** Overlaps CC and length.
8. **Gaming.** Not applicable while report-only.

### 4.11 Exit points

1. **Definition.** bca `nexits`: possible exit points of a function [V]. Whether bca counts `?` as an exit in Rust is [U].
2. **Evidence.** From structured programming literature, no modern validation [V: bca label].
3. **Tool.** bca.
4. **xtask call.** JSON key `nexits`.
5. **Threshold.** None for Rust. Early returns are idiomatic Rust.
6. **Tier.** scheduled.
7. **Report-only.** A gate would fight the early-return style that lowers cognitive complexity.
8. **Gaming.** Not applicable.

### 4.12 Type complexity

1. **Definition.** Clippy `type_complexity` scores each type written in a signature or field. An inferred `_` type adds 1. A path, slice, tuple or array adds 10 x depth and deepens nesting. A Rust `fn` pointer adds 50 x depth. A trait object adds 50 x depth if it has lifetime parameters, else 20 x depth. References and raw pointers add 1 [V: `types/type_complexity.rs`].
2. **Evidence.** None published. It targets unreadable signatures such as `Arc<Mutex<HashMap<String, Vec<Box<dyn Fn(&str) -> Result<(), E>>>>>>`.
3. **Tool.** clippy (group `complexity`, default 250) [V].
4. **xtask call.** Clippy JSON, code `clippy::type_complexity`.
5. **Threshold.** Keep the default 250 at first. `rust-quality.md` proposes 200. No evidence-based threshold. Ratchet after real code exists.
6. **Tier.** fast and full.
7. **Gate.** The fix is cheap (a `type` alias or a named struct), and the lint is exact.
8. **Gaming.** Type aliases hide the score without simplifying the type. Counter: an xtask report of alias depth (spike S4), and review of new `type` items.

### 4.13 Generic and lifetime load

1. **Definition.** Per item: number of type parameters, lifetime parameters and const parameters; number of `where` predicates; total trait bounds; `impl Trait` in argument position. Per crate: LLVM IR lines and copy count per generic function after monomorphization.
2. **Evidence.** None published for readability. cargo-llvm-lines documents that generic instantiation drives compile time, compiler memory and binary size [V: README].
3. **Tool.** No Rust tool counts generic and lifetime parameters per item. Related clippy lints: `needless_lifetimes`, `elidable_lifetime_names`, `extra_unused_type_parameters`, `type_repetition_in_bounds` (`max-trait-bounds`, default 3), `trait_duplication_in_bounds`, `multiple_bound_locations` [V: lint sources and config book]. For monomorphization: cargo-llvm-lines 0.4.48 [V].
4. **xtask call.** Small xtask over `syn`: parse each file, visit every `Generics` node, and count `GenericParam::Type`, `GenericParam::Lifetime`, `GenericParam::Const`, `WherePredicate` entries and bounds. Emit one JSON row per item with path and line. For monomorphization, run `cargo llvm-lines -p <crate> --release` and parse its three text columns (lines, copies, name). It has no JSON output [V: README does not list one].
5. **Threshold.** No evidence-based threshold. Start report-only. Proposed first alarm: more than 4 type parameters, more than 2 named lifetimes, or more than 8 bounds on one item.
6. **Tier.** syn count: full. llvm-lines: scheduled (it builds the crate).
7. **Report-only** for the counts; gate the clippy lints above as part of `clippy::all` and `pedantic`.
8. **Gaming.** Move bounds into a helper trait with a blanket impl, which hides the count. Counter: the syn xtask also counts blanket impls (`impl<T: X> Y for T`) per crate.

### 4.14 Macro use

1. **Definition.** Per crate: count of `macro_rules!` definitions, count of macro invocations by name, and the share of function-body tokens that sit inside macro invocations.
2. **Evidence.** None published. The reason to measure it is tool blindness: every measure above skips macro bodies (section 1, finding 6).
3. **Tool.** No Rust tool reports it. `cargo-expand` 1.0.127 shows expanded code but gives no counts [V: crates.io version only].
4. **xtask call.** Small xtask over `syn`: count `ItemMacro` with `macro_rules` path, and every `Macro` node in expressions, statements and items. Sum the token count of each macro's token stream and divide by the function's total tokens. Emit JSON per function and per crate. Allow a fixed list of standard macros (`vec!`, `format!`, `write!`, `assert!` family, `matches!`, `tracing` macros).
5. **Threshold.** Gate: zero new `macro_rules!` definitions outside an allow-listed crate without a reviewer label. Report: invocation token share. No evidence-based number for the share.
6. **Tier.** full.
7. **Gate** on new macro definitions, because they defeat every other complexity gate. **Report** on share.
8. **Gaming.** Use a proc-macro crate instead. Counter: the architecture check bans new `proc-macro = true` crates without an entry in `architecture.toml`.

### 4.15 Trait and impl size (container measures)

1. **Definition.** bca has four container measures [V: bca metrics docs]. `nom` counts functions and closures. `wmc` sums the CC of methods in an `impl` or trait (Chidamber and Kemerer, 1994). `npm` counts public methods. `npa` counts public fields.
2. **Evidence.** WMC is part of the CK suite, which predicts class fault-proneness, but El Emam et al. (IEEE TSE, 2001) showed size confounds much of that effect [U: recall].
3. **Tool.** bca [V]. bca suggests `[thresholds.lang.rust] nom = 20, wmc = 40`, because Rust `impl` blocks are small and the global default never fires [V: thresholds page].
4. **xtask call.** `bca check`, container scope.
5. **Threshold.** Use bca's Rust suggestion: `nom = 20`, `wmc = 40` [V, one project's corpus].
6. **Tier.** full.
7. **Report-only first**, promote to gate after spike S1. Rust lets one type have many `impl` blocks, so an agent can split an `impl` to pass. The gate only means something once paired with a per-type total.
8. **Gaming.** Split one `impl` into many. Counter: the syn xtask sums methods per type across `impl` blocks in the crate.

### 4.16 Comment and documentation density

1. **Definition.** Comment density = CLOC / PLOC per file (bca) or comments / code (tokei). Documentation coverage = public items with docs / public items (rustdoc).
2. **Evidence.** None ties a density number to quality. The SEI MI variant gives a capped bonus for comments [V: bca docs], with no validation.
3. **Tool.** bca `loc.cloc`, `loc.dloc` [V]. rustdoc `--show-coverage` with `--output-format json` gives `total`, `with_docs`, `total_examples`, `with_examples` per file. Both flags need nightly and `-Z unstable-options` [V: rustdoc unstable features page]. The `missing_docs` lint already gates public items on stable.
4. **xtask call.** `cargo +nightly rustdoc -p <crate> -- -Z unstable-options --show-coverage --output-format json`. Parse the JSON map.
5. **Threshold.** No evidence-based threshold for density. For docs, `missing_docs = "warn"` with `-D warnings` already means 100% of public items.
6. **Tier.** scheduled (nightly toolchain).
7. **Report-only** for density. A density gate rewards filler comments.
8. **Gaming.** Filler doc comments that restate the item name. Counter: none automatic; a spike could flag doc comments whose words all appear in the item name (spike S6).

### 4.17 Token count per function

1. **Definition.** Number of lexical tokens in a function. lizard reports it; bca reports `tokens` [V: lizard README, bca metric list].
2. **Evidence.** None beyond size. It is harder to game with line breaks than line counts.
3. **Tool.** bca `tokens` [V].
4. **xtask call.** `bca metrics -O json`, key `tokens`.
5. **Threshold.** No evidence-based threshold. Start report-only.
6. **Tier.** full.
7. **Report-only.** Backs up `too_many_lines` against long-line gaming.
8. **Gaming.** Not applicable while report-only.

### 4.18 CRAP (complexity times missing coverage)

1. **Definition.** CRAP(m) = comp(m)^2 x (1 - cov(m)/100)^3 + comp(m) (Savoia and Evans, 2007). Here comp is cyclomatic complexity and cov is line coverage percent [V: cargo-crap README; crap4j origin U]. A function at full coverage scores its CC. A CC 6 function at 0% coverage scores 42.
2. **Evidence.** No validation study found. It encodes one rule: complex code needs tests.
3. **Tool.** cargo-crap 0.10.0. Rust-native, parses with `syn`, reads LCOV from `cargo llvm-cov` [V: README].
4. **xtask call.** `cargo llvm-cov nextest --workspace --lcov --output-path target/lcov.info`, then `cargo crap --workspace --lcov target/lcov.info --fail-above --threshold 30 --format json` [V: flag form from `docs/guides/ci.md`; combining it with `--workspace` and `--format json` is U]. Exit 0 pass, 1 when `--fail-above` or `--fail-regression` trips, 2 when the run fails [V: README]. SARIF upload is supported [V].
5. **Threshold.** 30, the crap4j and cargo-crap default [V: cargo-crap; U: crap4j origin].
6. **Tier.** full (needs a coverage run).
7. **Gate.** It is cheap once coverage exists and it targets the riskiest agent output: complex code with no tests.
8. **Gaming.** Tests that execute lines without asserting anything raise coverage. Counter: mutation testing (cargo-mutants, see `rust-quality.md` section 8) on the same changed lines.

### 4.19 Hotspots: churn times complexity

1. **Definition.** For each file, complexity multiplied by change frequency over recent git history. Change coupling counts files that change together.
2. **Evidence.** Nagappan and Ball (ICSE 2005) found relative code churn predicts defect density [U: recall]. Tornhill popularised the hotspot method in "Your Code as a Crime Scene" [U: recall].
3. **Tool.** No Rust-native tool found that is mature. scc 4.1.0 has `--hotspots` and `--coupling` flags [V: README help text]. debtmap uses git history too [V: README].
4. **xtask call.** CI-only: `scc --hotspots --format json` [U: whether hotspots output appears in JSON]. Alternative xtask: run `git log --numstat --since=90.days`, sum changes per file, join with bca cognitive totals per file, and sort.
5. **Threshold.** None. Use as a ranked list.
6. **Tier.** scheduled (weekly).
7. **Report-only.** It ranks where to refactor. It is not a pass or fail property.
8. **Gaming.** Not applicable.

### 4.20 Suppression and ratchet integrity

1. **Definition.** (a) Count of `#[expect(clippy::...)]`, `#[allow(...)]` and bca suppression markers per crate. (b) Whether any threshold in `clippy.toml` or `bca.toml`, or any baseline entry, got looser than on `main`.
2. **Evidence.** Not a research measure. rustqual caps suppressed code at 5% by default and flags stale suppressions, which shows the need [V: README].
3. **Tool.** None does (b). bca baselines detect regressions of baselined functions with tiered exit code 3 [V: bca check docs].
4. **xtask call.** xtask reads `clippy.toml`, `bca.toml` and `.bca-baseline.toml` from `git show origin/main:<path>` and from the working tree. It fails if any limit rises, any baseline entry is added, or any baselined value grows. It also greps the diff for new suppression attributes and fails if the count rises without a `reason = "..."` string.
5. **Threshold.** Zero loosening. Zero new suppressions without a reason.
6. **Tier.** fast (pure file reads).
7. **Gate.** An agent that cannot pass a gate will try to edit the gate. This check closes that path.
8. **Gaming.** Move code to an excluded path (`.bcaignore`, `tests/`). Counter: the same xtask treats exclude lists as config and forbids additions without review.

### 4.21 Size and stack measures (for completeness)

Clippy also measures byte sizes, which matter for async code: `large_futures` (`future-size-threshold`, default 16384), `large_types_passed_by_value` (`pass-by-value-size-limit`, default 256), `large_stack_arrays` (`array-size-threshold`, default 16384), `large_enum_variant` (`enum-variant-size-threshold`, default 200) [V: config book]. These are performance checks, not complexity. Keep them at defaults in the clippy gate.

## 5. Measures from other communities that Rust lacks

| Measure | Where it exists | Rust status | Worth building? |
|---|---|---|---|
| NPath | Checkstyle, PMD | none | No (4.4) |
| LCOM cohesion | Java tools, CK suite | none | No. It assumes classes with fields and methods; Rust splits data and behaviour across `impl` blocks and traits. |
| Readability models (Buse and Weimer 2010, Scalabrino) | research prototypes | none | No. Scalabrino et al. found weak prediction (section 2). |
| CRAP | crap4j, crap4ts | cargo-crap exists | Yes, adopted (4.18) |
| Hotspots and change coupling | CodeScene, code-maat | scc (Go), debtmap | Report only; xtask over `git log` is small (4.19) |
| Integration Operation Segregation (IOSP) | Flow Design | rustqual | Unclear. Spike S3 measures it on real code. |
| One-caller helper ratio | none known | none | Yes as a counter to helper-splitting (spike S5) |
| Macro token share | none | none | Yes (4.14) |
| Generic and lifetime load | none | clippy lints only | Yes, small syn xtask (4.13) |
| Doc comment echo check | none | none | Maybe (spike S6) |

## 6. How the harness calls these tools

All calls run from `cargo xtask quality <tier>`. Each step runs the tool with `std::process::Command` and parses its JSON with `serde_json`. It writes one normalized record per finding to `target/quality/<tool>.json`. A record holds tool, measure, path, line, value, limit and verdict. The xtask then prints one table and exits non-zero if any gate failed. Agents read the normalized file, not each tool's format.

- clippy: `--message-format=json`, filter `reason == "compiler-message"` and lint codes.
- bca: `bca check` exit code plus `--report-format sarif`; `bca metrics -O json` for reports. Pin the version and the `bca.toml`. Set `cyclomatic_count_try = false`.
- cargo-crap: `--format json`, exit code 1 means gate failure.
- tokei: `--output json`.
- cargo-llvm-lines: text columns, parsed by whitespace.
- syn xtask: native, no subprocess.
- lizard and scc: CI-only, pinned versions, scheduled tier only. They are cross-checks and never gate.

## 7. Sources

Primary, read today:

- `rust-lang/rust-clippy` clone at `6a58c259`: `clippy_lints/src/cognitive_complexity.rs`, `excessive_nesting.rs`, `functions/too_many_lines.rs`, `types/type_complexity.rs`, `book/src/lint_configuration.md`.
- big-code-analysis: https://github.com/dekobon/big-code-analysis and the docs book at https://dekobon.github.io/big-code-analysis/ (pages: languages, metrics, commands/check, commands/metrics, recipes/thresholds, recipes/baselines, recipes/agent-feedback).
- rust-code-analysis: https://github.com/mozilla/rust-code-analysis and https://mozilla.github.io/rust-code-analysis/.
- cargo-crap: https://github.com/minikin/cargo-crap (README).
- tokei: https://github.com/XAMPPRocky/tokei (README).
- scc: https://github.com/boyter/scc (README, `languages.json`).
- lizard: https://github.com/terryyin/lizard (README) and PyPI JSON API.
- cargo-llvm-lines: https://github.com/dtolnay/cargo-llvm-lines.
- rustqual: https://github.com/SaschaOnTour/rustqual; debtmap: https://github.com/iepathos/debtmap.
- rustdoc unstable features: https://doc.rust-lang.org/rustdoc/unstable-features.html.
- Cargo timings: https://doc.rust-lang.org/cargo/reference/timings.html (HTML report only).
- crates.io API and GitHub API for versions, dates, downloads and commit activity.
- G. Ann Campbell, "Cognitive Complexity", SonarSource white paper v1.7, 29 August 2023: https://www.sonarsource.com/docs/CognitiveComplexity.pdf.
- Watson and McCabe, NIST SP 500-235, 1996: https://nvlpubs.nist.gov/nistpubs/Legacy/SP/nistspecialpublication500-235.pdf.
- Alves, Ypma and Visser, "Deriving metric thresholds from benchmark data", ICSM 2010 (PDF copy).
- Muñoz Barón, Wyrich and Wagner, ESEM 2020: https://arxiv.org/abs/2007.12520.
- Checkstyle NPathComplexity: https://checkstyle.org/checks/metrics/npathcomplexity.html.

Secondary (abstract, record or summary only):

- Lavazza et al., JSS 197:111561, 2023: https://dblp.org/rec/journals/jss/LavazzaALM23.
- Peitek et al., ICSE 2021: https://2021.icse-conferences.org/details/icse-2021-papers/10/Program-Comprehension-and-Code-Complexity-Metrics-An-fMRI-Study.
- Landman, Vinju and Serebrenik, ICSME 2014: https://ir.cwi.nl/pub/22662/.
- Scalabrino et al., IEEE TSE 2019: https://www.cs.wm.edu/~denys/pubs/TSE'19-Understandability.pdf.
- Gil and Lalouche, EMSE 2017, DOI 10.1007/s10664-017-9513-5.
- Hamer and Frewin, ICSE 1982: https://www.doi.org/10.1145/1010675.807795.
- van Deursen, "Think twice before using the maintainability index", 2014: https://avandeursen.com/2014/08/29/think-twice-before-using-the-maintainability-index/.
- GrammaTech on NPath: https://www.grammatech.com/learn/why-npath-is-a-terrible-code-metric/.
- SonarSource S3776 default: https://community.sonarsource.com/t/cognitive-complexity-metric-vs-rule/76444.
- From recall only: McCabe 1976, Halstead 1977, Shepperd 1988, Nejmeh 1988, Oman and Hagemeister 1992, Coleman et al. 1994, Chidamber and Kemerer 1994, Fitzpatrick 1997, El Emam et al. 2001, Nagappan and Ball 2005, Savoia and Evans 2007, Herraiz and Hassan 2010, Tornhill.

## 8. Summary table

"Verified" means the tool, version and date were confirmed today against the tool's own repository, crates.io, PyPI or docs. It does not mean the tool was run on our code. For clippy rows, lint behaviour was read on clippy master (2026-11-27), and the Rust 1.100.1 version comes from `rust-quality.md`. Confirm each lint on the pinned toolchain. The threshold column names the source of each number.

| Measure | Aspect | Tool | Version | Tier | Gate or report | Threshold (source) | Verified |
|---|---|---|---|---|---|---|---|
| Cyclomatic complexity | control flow, test effort | bca | 2.6.0 | fast, full | gate | 10 per function, `?` not counted (NIST 500-235) | yes |
| Cognitive complexity | understandability, nesting | bca | 2.6.0 | fast, full | gate | 15 per function (Sonar default, U); 10 as agent feedback | yes |
| Clippy `cognitive_complexity` | branch count | clippy | Rust 1.100.1 | none | off | not used (lint docs say do not measure with it) | yes |
| Nesting depth | structure | clippy `excessive_nesting` | Rust 1.100.1 | fast, full | gate | 5 (no evidence, ratchet) | yes |
| NPath | path count | none | n/a | none | not adopted | none | yes (no tool exists) |
| Function length | size | clippy `too_many_lines` | Rust 1.100.1 | fast, full | gate | 80 code lines (no evidence, ratchet) | yes |
| File length (PLOC, SLOC) | size | bca `loc.*` | 2.6.0 | fast, full | gate | PLOC 600, SLOC 1200 (bca percentile defaults) | yes |
| LOC kinds trend | size | tokei | 15.0.0 | scheduled | report | none | yes |
| Argument count | interface | clippy `too_many_arguments` | Rust 1.100.1 | fast, full | gate | 5 (bca default, RuboCop) | yes |
| Bool params and fields | interface | clippy | Rust 1.100.1 | fast, full | gate | 1 and 2 (no evidence) | yes |
| Halstead volume, effort | vocabulary size | bca | 2.6.0 | scheduled | report | none (bca effort 50000 percentile) | yes |
| Maintainability index | composite | bca | 2.6.0 | scheduled | report | none, never gate | yes |
| ABC | assignments, calls, conditions | bca | 2.6.0 | full | report | none (bca 40; Rust p97.5 20) | yes |
| Exit points | control flow | bca | 2.6.0 | scheduled | report | none | yes |
| Type complexity | signature readability | clippy `type_complexity` | Rust 1.100.1 | fast, full | gate | 250 default, ratchet | yes |
| Generic and lifetime load | type-level load | syn xtask | syn 3.0.10 | full | report | none (alarm 4 types, 2 lifetimes, 8 bounds) | no (to build) |
| Monomorphization load | compile cost | cargo-llvm-lines | 0.4.48 | scheduled | report | none | yes |
| Macro definitions | tool blindness | syn xtask | syn 3.0.10 | full | gate | 0 new outside allow list | no (to build) |
| Macro token share | tool blindness | syn xtask | syn 3.0.10 | full | report | none | no (to build) |
| Container size (NOM, WMC) | type size | bca | 2.6.0 | full | report, then gate | NOM 20, WMC 40 (bca Rust suggestion) | yes |
| Comment density | documentation | bca, tokei | 2.6.0, 15.0.0 | scheduled | report | none | yes |
| Doc coverage | documentation | rustdoc `--show-coverage` | nightly | scheduled | report | `missing_docs` gate already covers public items | yes |
| Tokens per function | size | bca | 2.6.0 | full | report | none | yes |
| CRAP | complexity without tests | cargo-crap | 0.10.0 | full | gate | 30 (crap4j and cargo-crap default) | yes |
| Hotspots | churn times complexity | scc (CI) or git xtask | 4.1.0 | scheduled | report | none | yes (scc JSON for hotspots U) |
| Suppression and ratchet integrity | gate integrity | xtask | n/a | fast | gate | zero loosening, zero unexplained suppressions | no (to build) |
| Byte size lints | performance | clippy | Rust 1.100.1 | fast, full | gate | clippy defaults | yes |
| Cross-check CC, length, args | second opinion | lizard (CI only) | 1.26.1 | scheduled | report | none | yes |

## 9. Open spikes

- **S1. Run bca 2.6.0 on two Rust codebases** (for example ripgrep and uv from the existing clones). Record runtime, Rust parse errors, and how many functions cross each threshold. Confirm `cyclomatic_count_try = false` works and whether `nexits` counts `?`. Check whether branches moved into closures or macro calls escape the parent function's score.
- **S2. Compare bca cyclomatic with lizard and clippy** on the same 50 functions. Measure disagreement. Decide whether one tool can be dropped.
- **S3. Run rustqual 1.8.3 and debtmap 0.24.1 once** on the same clones. Decide whether IOSP or the debt score adds a signal that bca and cargo-crap miss.
- **S4. Write the syn xtask** for generic load, macro use, blanket impls, alias depth and methods per type across `impl` blocks. Target under 5 seconds on 50k lines.
- **S5. One-caller helper ratio.** Measure how often agent-written helpers have exactly one caller, using rust-analyzer's `ra_ap_*` crates (0.0.364) or a syn call-name match. Decide whether a gate is worth it.
- **S6. Doc comment echo check.** Flag doc comments whose content words all appear in the item name. Measure false positives on the clones.
- **S7. Ratchet xtask.** Build the config and baseline comparison against `origin/main` and test it against a seeded loosening.
- **S8. Calibrate after the first milestone.** Re-derive our own p97.5 per measure with bca and move each "ratchet" threshold to it.
- **S9. Fix `rust-quality.md`.** Remove `cognitive_complexity = "warn"` and the threshold of 15 from its sections 3 and 4. Change `excessive-nesting-threshold` from 4 to 5. The owner of that file makes the edit.
