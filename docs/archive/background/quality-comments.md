# Research notes: code comments that are not slop

Background research from the nexo project, dated 2026-11-28; kept unchanged. Links to nexo files may not resolve.

Date: 2026-11-28
Recheck: 2027-05-28
Scope: which code comments carry information, which are slop, and which parts a comment scanner or a lint can check. It feeds the comment rules of [code.md](../../../template/docs/standards/code.md) and [docs.md](../../../template/docs/standards/docs.md).
Status: research notes, **Proposed**. Every recommendation is Proposed. Only the owner accepts a rule.

1. Question: which machine checks can tell a useful code comment from slop in agent-written Rust?
2. Class: Small choice. Section 2 lists 12 sources plus the lint pages of section 3.
3. Criteria: a primary source read this session; a check that runs on our own scanner or a verified lint; a rule that fills a gap in CODE-34 to CODE-36 or DOC-08.
4. Decision: the comment rules of code.md and docs.md and their QM rows.
5. Out of scope: whether a comment is true or gives the right reason (section 4).

Review marks. A second agent reviewed the draft built on this note on 2026-11-28, not this note. Its verification log gives two marks here. **Review: contradicted** means the review found the claim wrong at its source. Read the claim as [U], whatever label it shows. The review's corrected fact follows the mark. **Review: not confirmed** means the review left the claim open.

Rule IDs, QM numbers and spike names inside this note are its own working labels. They are not standards IDs. The standards assign their own IDs.

## How to read this

Lands in code.md (extend CODE-34 to CODE-36) and docs.md (section 8 and section 10).
Evidence labels follow README.md: [V] confirmed at a primary source in this session, [A] seen only in an abstract or search result, [U] unverified.

## 1. What exists already (do not repeat)

| Existing item | What it covers |
| --- | --- |
| CODE-34 | Comments say why. Checked by `review` only. This is the weak spot. |
| CODE-35, DOC-08 | Public docs, `# Errors`, `# Panics`, `# Safety`. `check:rustdoc` planned. |
| CODE-36, QM-27 | `TODO(GHA-123)` form. |
| DOC-11, QM-28 | Commented-out code, report until SQ-13. |
| QM-84 | `cargo doc -D warnings` and `missing_docs`. |
| QM-85 | Doc coverage and "doc comments that echo the item name", report only, no measure given. |
| CODE-38 | `undocumented_unsafe_blocks`. |
| QM-18 | Warns that padding comments games the maintainability index. |

Gap: CODE-34 has no machine check at all. Every item in section 3 below fills that gap. DOC-08 has a summary-length number that its own text calls review-only.

## 2. Sources and what they say

### 2.1 Style guides and books

| Source | URL | Finding | Label |
| --- | --- | --- | --- |
| Google C++ style guide, Comments | https://google.github.io/styleguide/cppguide.html | "Tricky or complicated code blocks should have comments before them." "Do not state the obvious." Explain why, or make the code self-describing. For unclear call arguments, prefer named constants, enums or named variables before a comment. TODO form is `TODO(identifier): description`; "vague future promises" are not acceptable; give a date or an event. | [V] |
| Google Python style guide, comments | https://google.github.io/styleguide/pyguide.html | Do not describe what the code does; the reader knows the language. Explain tricky or non-obvious reasoning. TODO starts with all-caps `TODO`, a parenthesised link to a bug, a colon, an explanation. Naming a person or team is discouraged. | [V] (paraphrased by the fetch tool) |
| Linux kernel coding style, section 8 | https://www.kernel.org/doc/html/latest/process/coding-style.html | Comment what the code does, never how. Over-commenting hides bad code. Keep comments out of function bodies; if the parts need comments, split the function. Do not write kernel-doc that restates the signature. | [V] |
| Rust API Guidelines, Documentation | https://rust-lang.github.io/api-guidelines/documentation.html | C-CRATE-DOC, C-EXAMPLE, C-QUESTION-MARK (examples use `?`, not `unwrap`), C-FAILURE (errors, panics, safety), C-LINK, C-METADATA, C-RELNOTES, C-HIDDEN. | [V] |
| RFC 1574, API documentation conventions | https://rust-lang.github.io/rfcs/1574-more-api-documentation-conventions.html | Summary is one short sentence in third person singular present ("Returns", not "Return"). Section headings are `# Examples` (plural even for one), `# Panics`, `# Errors`, `# Safety`, `# Aborts`, `# Undefined Behavior`. Use `//` over `/* */`; `//!` only for crate and module docs. | [V] |
| Rust style guide, Comments | https://doc.rust-lang.org/nightly/style-guide/index.html | Prefer `//` to block comments (the review adds that the guide allows an inline block note). Comments are usually full sentences. Comment-only lines wrap at 80 characters or the 100 line width, whichever is smaller. Prefer `///`. Doc comments go before attributes. These are recommendations. | [V] |
| rustdoc book, how to write docs | https://doc.rust-lang.org/rustdoc/how-to-write-documentation.html | First line is a short summary reused in search and module pages. rustdoc enforces none of the conventions. | [V] |
| Ousterhout, A Philosophy of Software Design, chapters 12 to 16 | book; Stanford page https://web.stanford.edu/~ouster/cgi-bin/book.php. **Review: not confirmed.** | Chapter titles seen only in secondary summaries: 12 "Why Write Comments? The Four Excuses", 13 "Comments Should Describe Things that Aren't Obvious from the Code", 15 "Write The Comments First". The exact text of the rules ("don't repeat the code", interface versus implementation comments, higher-level comments add intuition) was NOT read at the primary source. The Stanford page confirms only that the second edition contrasts its view with Clean Code on "the role of comments". | [A] titles, [U] rule wording |

Tension to record: the kernel guide says keep comments out of function bodies. Ousterhout argues for more comments, mainly at interfaces. Google says explain tricky blocks. The common ground for a rule is the one this note uses: a comment must carry information the code cannot, and an interface comment is not subject to an inline density cap.

### 2.2 Research

| Source | URL | Finding | Label |
| --- | --- | --- | --- |
| Steidl, Hummel, Juergens, "Quality analysis of source code comments", ICPC 2013 | https://teamscale.com/hubfs/26978363/Publications/2013-quality-analysis-of-source-code-comments.pdf | Read in full from the PDF text. Coherence coefficient: words of a member comment versus camel-case words of the method name; two words match when Levenshtein distance is under 2; c_coeff = matched words / comment words. Comments with c_coeff above 0.5 are trivial: 9 of 10 sampled comments confirmed by developers, agreement above 80 percent; the authors say it detects trivial comments "fully automatically, tolerating a correctness of 90%". c_coeff = 0 flags a comment unrelated to its name (8 of 10 confirmed; either add information or rename). Inline comments of at most two words carry only information in the next lines (agreement at least 75 percent); delete them or extract a method. Inline comments of at least 30 words held global information in 10 of 10. They warn a 2-word comment can be worth keeping (their Fig. 11, "for debugging"). Commented-out code feature: lines of code over all lines of the comment above 0.1; comment type classifier precision and recall about 96 percent, below 90 percent precision for commented-out code. Survey sample was small (10 comments per category). | [V]. **Review: contradicted.** on two points. The review reports that the paper uses no stop list and has a separator feature. The PDF text names no venue; the review cites a bibliography record for it. |
| Guelman et al., "On the Quality of AI-Generated Source Code Comments" | https://arxiv.org/abs/2408.14007 | **Review: not confirmed.** Javadoc from GPT-3.5 Turbo, GPT-4o, DeepSeek-V3 on 142 classes and 273 methods. Experts rated 58.8 percent equal and 27.7 percent better than the originals. BLEU, ROUGE-L and METEOR do not track human judgment. Concerns docs, not inline comments. | [A] abstract |
| Katzy et al., error taxonomy of generated comments, PROMISE 2025 | https://arxiv.org/abs/2505.15469 | **Review: not confirmed.** 26 error categories across five code models and five natural languages; 12,500 labelled generations; neural metrics overlap heavily between good and bad comments. | [A] abstract |
| Panthaplackel et al., "Learning to Update Natural Language Comments Based on Code Changes", ACL 2020 | https://aclanthology.org/2020.acl-main.168 | Frames comment staleness as an update task on Javadoc `@return` comments. Supports the claim that code changes leave comments stale, but gives no deployable detector. | [A] abstract |

Gaps found. No study I could find measures redundant, narrating or change-history comments in agent-written code. One search snippet gave comment densities for Java from LLMs, with Claude 3.7 Sonnet near 16.4 percent and GPT-4o near 4.4 percent, but I did not open the paper. Treat as [U]. **Review: not confirmed.** Density depends on model, prompt and temperature, so a density number must be calibrated on nexo's own agent output. Spike SQ-A below does that.

## 3. Candidate machine checks

Parsing note. A plain `//` comment is not a token that `syn` keeps. [U] **Review: not confirmed.** I did not find a primary statement; the Rust reference says doc comments become `#[doc]` attributes, but I did not verify what `syn` does with `//`. The checks below need a comment scanner. Two options: `tree-sitter-rust`, whose grammar puts `line_comment` and `block_comment` in `extras` and aliases `doc_comment`, `outer_doc_comment_marker` and `inner_doc_comment_marker` [V, https://raw.githubusercontent.com/tree-sitter/tree-sitter-rust/master/grammar.js], or an own scanner on `rustc_lexer` (unverified as a dependency choice). The harness already needs a comment scanner for QM-14 and QM-28, so it should be shared. `rust-code-analysis` lists a CLOC metric ("counts the comments in a source file") but its page does not say it is per function or separates doc comments [V, https://mozilla.github.io/rust-code-analysis/metrics.html]. Do not rely on it for per-function density without a spike.

Each check gets a proposed ID `CM-n` for this note only. Stage and QM numbers are for the owner and the author to assign.

### CM-1 Change-narration phrases on added comment lines (gate, diff only)

- Rule it serves: CODE-34, "Never write change history in a comment."
- Measure: in `git diff -U0` against the merge base, take each added `//`, `///`, `//!` or block comment line. Count matches of the strict list, case-insensitive, word-bounded. Fail at 1.
- Strict list start (design, not from a source): `now we`, `now it`, `as requested`, `as per`, `per the request`, `per your`, `per the review`, `updated to`, `changed to`, `changed from`, `this change`, `this fix`, `this pr`, `added to`, `refactored`, `no longer`, `used to`, `instead of the old`, `the old `, `new:`, `fixed:`, `step 1`, `step 2`, `the user asked`, `the task`, `as discussed`, `as mentioned above`. **Review: not confirmed.** The list and its false-hit rate.
- Why diff only: narration is wrong only in a comment written for a change. The same words in old text are an ordinary comment problem and go to CM-6.
- False positives: "no longer than N bytes", "used to build the key", "added to the queue", "now" as a time word. Mitigation: match whole phrases, drop bare `now`, `added`, `used to`; keep a per-line escape `// comment-ok: <reason>` that QM-30 counts.
- Gaming: synonyms ("switched to", "made it so"). Counter: the soft list in CM-6 reports; the check on the commit trailer text is out of scope; review. A banned-list is a floor, not a ceiling.

### CM-2 Echo ratio of an inline comment against the next statement (report, then gate)

- Rule: CODE-34, "Never restate the next line."
- Measure: for each plain comment, tokens of the comment: lowercase, split on spaces, split code words by `_` and camel case, drop a stop list (the, a, to, of, is, and, we, this, for, in, if). Tokens of the target: all identifiers, field names, method names and string literals of the next statement or item (up to its first `;` or the end of its first line plus up to 3 lines). Echo ratio E = |matched comment tokens| / |comment tokens|, a token matches when equal or Levenshtein distance is under 2, as in Steidl [V]. Flag E above 0.5 when the comment has fewer than 4 words after stop words, else above 0.6.
- Start: Steidl's 0.5 is for a member comment against a method name, 10 samples, tolerating 90 percent correctness [V]. Applying it to Rust inline comments is a transfer. [U] The 0.6 and the 4-word split are my design. **Review: not confirmed.** The 0.5 on Rust code and against the next statement, and the stop list, which is not Steidl's.
- Exempt: the comment holds a reason marker (`because`, `so that`, `otherwise`, `must`, `never`, `to avoid`, `since`, `invariant`, `limit`, `see `, `RFC`, `issue`, a URL, a `GHA-` key, a digit with a unit) or starts with `SAFETY:`, `INVARIANT:`, `TODO(`.
- False positives: a good why comment reuses the same nouns ("Retry only on `Timeout`: `Refused` means the peer is up"). The exemption covers many, not all.
- Gaming: rename words to synonyms; append "because". Counter: the reason-marker exemption needs at least 3 words after the marker; QM sample review of 20 exempt comments per release; CM-3 short-comment rule still applies.

### CM-3 Short and label-only inline comments (report, then gate)

- Measure: an inline `//` comment of at most 2 words after stop-word removal, not matching the allowed prefixes (`SAFETY:`, `INVARIANT:`, `LIMIT:`, `TODO(GHA-n)`, `FIXME(GHA-n)`, `code-comment:`), is flagged. Steidl found at most 2 words strongly indicates redundant local information (agreement at least 75 percent, 10 samples) and also found a keeper ("for debugging") [V]. **Review: not confirmed.** The two-word finding on Rust code.
- Why useful: it catches `// loop`, `// return`, `// handle error`, `// helper`.
- False positives: short labels such as `// FIXME-free` or a lone unit. Rare in Rust; the escape covers them.
- Gaming: pad to three words. Counter: CM-2 then runs on the padded text.

### CM-4 Banners and section dividers (gate)

- Measure: regex on a plain comment: `^//\s*([-=#*~_/]){4,}`, or text between runs of such characters, or a comment of only upper-case words under 5 words (`// HELPERS`, `// PUBLIC API`), or `// region` and `// endregion`. Block comments `/* ... */` of any kind are counted too; the style guide prefers `//` [V], so a separate rule can ban `/*` in code outside doc and licence headers.
- False positives: a legitimate ASCII diagram or table in a comment. Escape `// diagram:` as the first line of the comment run.
- Gaming: use short dashes. Counter: pattern of 3 or more runs of one punctuation character, plus review.
- Reason: banners are a symptom that the file is too long. CODE-02 and QM-14 own size; the banner check names the symptom.

### CM-5 Comment density per function (report with an upper limit)

Two measures, both upper limits only. Never set a lower limit: a minimum density is the metric QM-18 warns about, and a minimum forces filler comments. Missing public docs are CODE-35, which is a different check.

- CM-5a Inline density D = inline plain comment lines inside a function body / code lines of the function body. Code lines count as in QM-10 (blank and comment lines skipped). Apply only to functions with at least 8 code lines. Start limit 0.25 as a report, then ratchet. Source for the number: none. [U] Calibrate with SQ-A. The kernel advice to keep body comments minimal [V] supports an upper limit but gives no number.
- CM-5b Adjacent ratio A = statements directly preceded by their own comment line / statements in the body. Flag when A is above 0.5 and the body has at least 4 statements. This catches "comment on every line" and resists the trick of merging all comments into one block, which CM-5a would miss only if the block is counted as one line; count comment words per 100 code tokens too: W = comment words / code tokens, limit start 0.5. [U]
- Excluded: doc comments, `SAFETY:` comments, `TODO(...)`, and test modules (tests may narrate steps; TEST-xx can differ).
- Gaming: move comments into a doc comment on a private helper, or split the function. Counter: CM-2 runs on doc summaries too (CM-8); function-size gates exist (CODE-02, QM-10).

### CM-6 Banned and soft phrase lists for tone (soft list report, strict list gate)

- Soft list (report): hedging and apology: `should work`, `hopefully`, `probably`, `I think`, `not sure`, `maybe`, `sorry`, `unfortunately`, `for now`, `temporary`, `quick fix`, `hack`, `workaround` without an issue key, `just`, `simply`, `obviously`, `basically`, `of course`, `as you can see`. First person and chat voice: `I `, `we `, `let's`, `our `, `my `. Agent and process words: `the user`, `the agent`, `Claude`, `AI`, `LLM`, `generated`, `prompt`, `PR #`, `per review`.
- Strict subset for gate: chat voice and process references (`the user`, `the agent`, `Claude`, `LLM`, `prompt`, `PR #`, `per review`, `as requested`). A comment must make sense with no knowledge of the task that produced it.
- False positives: `we` in a justified doc about a protocol ("we send ACK"); `AI` in a domain term; `generated` in "generated code" (licensing, LIC rules). Mitigation: allowlist per crate in `harness/comment-terms.toml`, protected like the other thresholds files.
- Gaming: synonyms. Counter: it is a floor. Review reads the same comments.

### CM-7 Dangling identifier references (report, then gate)

- Rule: a comment must not name something that does not exist. Stale comments are the main long-term defect and the only machine route I found is reference rot. **Review: not confirmed.** The harm claim has no source.
- Measure: take each backticked token in a comment or doc comment that looks like a Rust path or identifier (contains `_`, `::`, or is CamelCase). Resolve it against the set of identifiers in the workspace (from the same scanner) plus the names of dependencies and the standard library prelude. Report each token with no match. For doc comments, rustdoc already resolves intra-doc links in link form [V: `broken_intra_doc_links`, warn by default]; this check covers the plain backtick form that rustdoc ignores.
- False positives: names of external API fields, commands, env vars, config keys. Mitigation: allow tokens listed in `harness/comment-terms.toml`, or any token that appears in a string literal of the workspace.
- Gaming: drop the backticks. Counter: also scan bare snake_case words of length 8 or more that appear in no identifier. [U] noisy; keep at report.
- Related idea, not recommended as a gate: a number in a comment that matches no literal in the next item ("retries 3 times" over `5`). High noise. Spike only.

### CM-8 Doc comment shape (gate for the exact parts)

Each part below is exact and cheap. Sources are RFC 1574 and the style guide [V].

- Summary line: the first paragraph of a doc comment is one sentence, ends with `.`, at most 80 characters (the 80 is DOC-08's own review-only number from survey-kompas; a machine can now count it). **Review: not confirmed.** The source of the 80. Sentence count by splitting on `. `.
- Summary echo: apply the c_coeff of CM-2 between the summary and the item name; flag above 0.5. This is the measure QM-85 lacks. A doc summary `Returns the name.` on `fn name()` has E near 1.
- Voice: first word of the summary not in an imperative stoplist (`Return`, `Get`, `Set`, `Create`, `Make`, `Check`, `Build`, `Handle`) (RFC says third person singular present [V]). The list is a heuristic. [U] Spike for false positives; types can start with a noun phrase.
- Headings: `# Examples` not `# Example`; `# Errors` not `# Error`; `# Panics` not `# Panic` (RFC 1574 [V]). Plain regex.
- Block doc comments `/** */` banned; use `///` ([V] style guide). Regex.
- `# Errors` text is not just the type name: at least 3 words after the heading (heuristic, report).
- Doc comment before attributes is a style guide recommendation [V]. Whether rustfmt enforces it, I did not verify. [U]

### CM-9 Lint set (verified names, with defaults)

rustc and rustdoc lints [V, https://doc.rust-lang.org/rustdoc/lints.html and https://doc.rust-lang.org/rustc/lints/listing/allowed-by-default.html]:

| Lint | Default | Proposal |
| --- | --- | --- |
| `missing_docs` | allow | deny for library crates (already in code.md lint table, CODE-14). Do not extend to private items (see CM-10). |
| `rustdoc::broken_intra_doc_links` | warn | deny via `-D warnings` |
| `rustdoc::private_intra_doc_links` | warn | deny via `-D warnings` |
| `rustdoc::invalid_html_tags` | warn | deny via `-D warnings` |
| `rustdoc::bare_urls` | warn | deny via `-D warnings` |
| `rustdoc::redundant_explicit_links` | warn | deny via `-D warnings` |
| `rustdoc::invalid_rust_codeblocks` | warn | deny via `-D warnings` |
| `rustdoc::invalid_codeblock_attributes` | warn | deny via `-D warnings` |
| `rustdoc::invalid_markdown_table` | warn (**Review: not confirmed.**) | deny via `-D warnings` |
| `rustdoc::missing_crate_level_docs` | allow | turn on; serves C-CRATE-DOC |
| `rustdoc::unescaped_backticks` | allow | turn on |
| `rustdoc::private_doc_tests` | allow | turn on |
| `rustdoc::missing_doc_code_examples` | allow, nightly-only | do not use; the checked example rule is a `syn` check (CODE-35) |
| `unused_doc_comments` | warn (per the warn-by-default index; the description text was past the fetched part) | keep; it catches `///` on statements. Description [U]. The review read the rustc warn-by-default page and moved this lint out of its unverified list. |

Clippy lints, names, groups and one-line meaning verified in the lint source files [V, https://raw.githubusercontent.com/rust-lang/rust-clippy/master/clippy_lints/src/doc/mod.rs, .../missing_doc.rs, .../attrs/mod.rs]. Availability on the pinned toolchain is unverified; SP-14 (named in docs.md) is the place to confirm. **Review: not confirmed.** Every group on the pin.

| Lint | Group | Meaning | Proposal |
| --- | --- | --- | --- |
| `missing_errors_doc`, `missing_panics_doc` | pedantic | `# Errors`, `# Panics` | already in code.md |
| `missing_safety_doc` | style | `# Safety` on unsafe pub items | on by default group |
| `unnecessary_safety_doc` | restriction | `# Safety` on safe items | enable; stops decorative sections |
| `empty_docs` | suspicious | empty doc comment | on |
| `doc_markdown` | pedantic | unticked identifiers | enable |
| `doc_lazy_continuation`, `doc_overindented_list_items`, `doc_nested_refdefs`, `doc_suspicious_footnotes` | style or suspicious | Markdown shape | on |
| `doc_broken_link`, `doc_link_with_quotes`, `doc_comment_double_space_linebreaks` | pedantic | link and break typos | enable |
| `suspicious_doc_comments` | suspicious | `///!` typo | on |
| `needless_doctest_main`, `test_attr_in_doctest` | style, suspicious | doctest hygiene | on |
| `doc_paragraphs_missing_punctuation` | restriction | paragraphs must end in punctuation | enable (cheap). **Review: not confirmed.** The review reports it first shipped in 1.93.0, so it may be absent on the pin. |
| `too_long_first_doc_paragraph` | nursery | long first paragraph | optional; nursery lints can change. Prefer CM-8's own 80-character check |
| `undocumented_unsafe_blocks`, `unnecessary_safety_comment` | restriction | `// SAFETY:` presence and misuse | the first is in CODE-38; add the second [V from search results and the lint source test files] |
| `allow_attributes_without_reason` | restriction | `#[allow]` needs a reason | relates to HAR-04 |
| `missing_docs_in_private_items` | restriction | docs on private items | do NOT enable (CM-10) |
| `todo`, `unimplemented` | restriction | macros | already in code.md |

Config options that matter [V, https://raw.githubusercontent.com/rust-lang/rust-clippy/master/book/src/lint_configuration.md] (**Review: not confirmed.** these config keys): `check-private-items` (default false) also runs `missing_errors_doc`, `missing_panics_doc`, `missing_safety_doc`, `too_long_first_doc_paragraph` and `unnecessary_safety_doc` on private items; `doc-valid-idents` lists words `doc_markdown` leaves alone; `accept-comment-above-attributes` and `accept-comment-above-statement` (both default true) tune `undocumented_unsafe_blocks`. A lint whose group is nursery or restriction can change between releases; the pin and SP-14 cover that.

A search for a clippy lint named `undocumented_may_panic_call` found nothing beyond a config option name, `may-panic-functions`, in the config doc. Treat that lint as [U].

### CM-10 Do not turn on `missing_docs_in_private_items`, and tie `missing_docs` to the echo check

Reason: a presence gate on documentation makes an agent write a doc for every item, and the cheapest doc restates the name. The kernel guide warns the same way: no kernel-doc that restates the signature [V]. So `missing_docs` (CODE-35) must run together with CM-8's summary echo check, or the gate trains the exact slop this standard bans. This is a design argument, not a measured result. [U] **Review: not confirmed.** That agents copy low-value comments. SQ-A can test it: count echo summaries before and after `missing_docs` goes to deny.

### CM-11 Positive checks: comments that must exist

Presence checks are the strongest kind, because a machine can say "missing". Already present: `// SAFETY:` (CODE-38), `#[expect(..., reason)]` (HAR-04), `TODO(GHA-n)` (CODE-36). New:

- A `const` or `static` that holds a numeric literal in a core or adapter crate has a doc or line comment on or above it. Measure: `syn` finds the item; the scanner finds the comment. It serves the "limit" and "source" types in the task. Gaming: a one-word comment. Counter: CM-2, CM-3 run on it, and the text needs 3 or more words.
- A `#[allow]`-like escape with no reason: already HAR-04.
- A `loop {}` with no explicit exit comment: too soft; skip.

### CM-12 Delete-side checks (report)

Agents also remove good comments while rewriting code. Measure: in a diff, count removed plain and doc comment lines inside hunks where the neighbouring code lines are unchanged, or where the function body shrank by less than the comment loss. Report per pull request; no gate. False positives: moving code. This is [U]; it is design only.

### CM-13 Diff-level comment share (report)

Measure: added comment lines / added code lines per pull request, with doc comments and `SAFETY:` lines split out. Report only. A large single-pull-request spike is a review prompt, not a failure. No threshold source; calibrate in SQ-A.

### CM-14 TODO hygiene (extends CODE-36 and QM-27)

- Format `TODO(GHA-123): text` is already in CODE-36, as in the Google form `TODO(identifier): description` [V].
- Add: the text after the colon has at least 3 words, and no vague time word (`later`, `for now`, `eventually`, `someday`, `temporary`). Google says vague promises are not acceptable [V]; QM-27's counter mentions "later" and "for now" in report mode, so this makes it a gate.
- Add: key exists and is open. Needs the issue tracker; run in the scheduled tier, as QM-27 already says.
- Add: a `TODO` with a key older than N days is a ratchet item. N unsourced. [U]
- Also match `HACK`, `XXX`, `FIXME` as QM-27 does.

## 4. Rules that only review can check, and why

| Rule | Why no measure exists |
| --- | --- |
| The comment is true. | Truth needs semantics. CM-7 catches only dead names. Neural metrics cannot separate good from bad comments in the two LLM comment studies [A: Guelman, Katzy]. |
| The comment gives the right why. | A reason is a claim about intent. A machine cannot know the author's intent or the product's. |
| The comment should become code: a rename, a type, a function. | Needs judgment about the design. Google gives the order of preference [V]. CM-2 and CM-3 only point at candidates. |
| An interface comment is complete enough for a caller without reading the body. | Completeness depends on the caller's need. `# Errors` presence is checked by lint; its quality is not. |
| The comment is at the right level, not too low (what) and not repeating higher level. | Ousterhout's level argument [U, not read at the primary source]. **Review: not confirmed.** No syntactic signal. |
| Comments do not leak a decision that belongs in an ADR. | Needs doc-map reading. The doc-map rule DOC-09 only checks that docs change with code. |
| A comment is not hiding a design flaw (the kernel view) [V]. | Judgment. CM-5 density limits are a proxy at best. |

## 5. Spikes and unverified items

| ID (proposed) | Question | Pass |
| --- | --- | --- |
| SQ-A | Run CM-1 to CM-8 on nexo's agent-written code at M1, plus a corpus of well-known Rust crates the owner names. Report density distributions (CM-5), echo ratio histograms (CM-2), and phrase hits (CM-1, CM-6). Do `missing_docs` and CM-8 echo interact as CM-10 predicts? | Per check: under 10 percent false positives on a 30-sample human read; Steidl tolerates 90 percent correctness [V]. Thresholds then set at the corpus 95th percentile. |
| SQ-B | Does `syn` keep plain `//` comments, or must the scanner be `tree-sitter-rust` or `rustc_lexer`? Cost per workspace run. | Decision recorded; scan of the workspace under the fast-tier budget. |
| SQ-C | Which of the clippy lines in CM-9 exist at the pinned toolchain, and in which group. | Matches the SP-14 table. |
| SQ-D | Does rustfmt reorder doc comments before attributes, or only warn? | Verified in the rustfmt docs. |

Unverified in this note:

- Ousterhout's exact text for chapters 12 to 16. I could not reach the book text. Only chapter titles from secondary summaries.
- Any threshold: 0.6 echo ratio, 8-line minimum, 0.25 density, 0.5 adjacent ratio, 0.5 words per code token. All are design starting points for SQ-A. **Review: not confirmed.** The false-hit rate of every check until the calibration spike runs.
- The phrase lists. They are mine, not from a source.
- The LLM comment density figures (Claude 3.7 Sonnet 16.4 percent, GPT-4o 4.4 percent, from a search snippet); no paper opened.
- No empirical study of agent-written comment slop was found. Searches covered arXiv and the AIDev-based studies and found none on comments.
- `unused_doc_comments` description text; `undocumented_may_panic_call`.
- Whether `rust-code-analysis` CLOC is per function.

## 6. Proposed rule changes for the author

code.md:

- CODE-34 stays the rule text, with its "Checked by" changed to `check:comments` (CM-1 to CM-7), `check:comment-density` (CM-5), `review`. Add the four kinds named in the task: why, invariant, limit, source. Add the ban list as a link to a measures row, not in the rule text.
- CODE-35 adds: a doc summary that echoes the item name does not count as a doc (CM-8, CM-10).
- CODE-36 adds CM-14.
- New rule candidates: CODE-47 "A comment is for a reader who never saw the task" (CM-1, CM-6 strict, CM-12); CODE-48 "No banners" (CM-4); CODE-49 "Comment density has an upper limit" (CM-5).

docs.md:

- DOC-08 adds CM-8 as machine parts, turning the 80-character summary from review-only into a count.
- Section 8 adds the lint table of CM-9.
- Section 10 adds the ban on `/* */` blocks and `/** */` docs (CM-4, CM-8).

quality-measures.md: new rows for `comments` (CM-1 to CM-4, CM-6, CM-7), `comment-density` (CM-5), `comment-docs` (CM-8, CM-11), with the "Gamed by / Counter" columns taken from section 3 above. Escape `// comment-ok: <reason>` is counted by QM-30.

## 7. Machine checks found (summary list)

1. CM-1 change-narration phrases on added comment lines, diff only, gate.
2. CM-2 echo ratio of a comment against the next statement (Steidl c_coeff), report then gate.
3. CM-3 inline comments of at most 2 words, report then gate.
4. CM-4 banners and section dividers, block comments outside docs, gate.
5. CM-5a/b per-function inline density, adjacent ratio and words per code token, upper limits, report then ratchet.
6. CM-6 hedge, apology, first-person and process-word lists, soft report, strict gate.
7. CM-7 dangling identifier references in comments, report.
8. CM-8 doc shape: one-sentence summary, 80 characters, echo of item name, voice list, plural headings, no `/** */`.
9. CM-9 lint set: `missing_docs`, rustdoc lints, clippy doc lints, `unnecessary_safety_doc`, `unnecessary_safety_comment`.
10. CM-11 presence check for numeric `const` and `static` comments.
11. CM-12 removed-comment report; CM-13 comment share per pull request.
12. CM-14 TODO text, vague time words, open issue key.

## Sources

The tables in [section 2](#2-sources-and-what-they-say) list each source with its URL and label. The lint pages are in [CM-9](#cm-9-lint-set-verified-names-with-defaults). The research read them on 2026-11-28. A source marked as a search summary, not fetched or not read was not read in full.
