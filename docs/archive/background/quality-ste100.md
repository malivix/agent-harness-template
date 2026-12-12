# ASD-STE100 for nexo: research notes

Background research from the nexo project, dated 2026-11-28; kept unchanged. Links to nexo files may not resolve.

Date: 2026-11-28
Recheck: 2027-05-28
Scope: what the ASD-STE100 specification is, its licence, how its writing rules map onto the WR rules, and which of them an own prose check can count. It feeds [writing.md](../../../template/docs/standards/writing.md).
Status: research notes, **Proposed**. Every recommendation is Proposed. Only the owner accepts a rule.

1. Question: which controlled English writing rules can nexo adopt and check by machine, and may it use the STE dictionary or name?
2. Class: Small choice. Sections 2, 7 and 8 hold 35 source rows.
3. Criteria: a primary source read this session; a check that runs inside the own `prose` step with no new dependency; no copy of ASD text.
4. Decision: new and changed WR rules and their QM rows.
5. Out of scope: the STE dictionary itself, legal advice on the trademark, and safety instructions.

Review marks. A second agent reviewed the draft built on this note on 2026-11-28, not this note. Its verification log gives two marks here. **Review: contradicted** means the review found the claim wrong at its source. Read the claim as [U], whatever label it shows. The review's corrected fact follows the mark. **Review: not confirmed** means the review left the claim open.

Rule IDs, QM numbers and spike names inside this note are its own working labels. They are not standards IDs. The standards assign their own IDs.

Label change from the review. The review counts TechScribe as a secondary summary, so each STE rule number or rule text labeled [A] from TechScribe below reads as [U].

## How to read this

Target file: `writing.md` (prefix `WR`). Date of research: 2026-11-28.
Evidence labels follow README.md: [V] read at the primary source, [A] seen in an abstract, a vendor page or a secondary summary, [U] unverified.
Nothing in this note changes the repository. The probe was a scratch script that the repository does not keep. It only read docs.

## 1. Answer first

Recommendation: adopt a subset of the STE writing rules plus a project word list. Do not adopt the STE dictionary. Do not claim "STE" or "STE compliant" anywhere.

Reasons, short:

1. The dictionary is copyright and trademark of ASD with all rights reserved. The copy is free, but the notice grants no right to copy it into a repository or a tool. [V]
2. The dictionary has about 900 approved words for aircraft maintenance. A Rust workspace needs thousands of technical nouns and verbs. Under STE those pass as "technical nouns", so a dictionary check would flag little that matters. [V for the 900 and the technical noun rule]
3. No open checker enforces the dictionary. The only vocabulary checkers found are commercial or closed. [V]
4. Most of the value for readers sits in the writing rules: short steps, active voice, no contractions, one term per thing. Many are machine checkable with a small own check.
5. nexo already has a project word list in embryo: the glossary and the banned synonyms table in `writing.md`. Rule WR-16 enforces it by review only. That is the weakest kind of rule, and it is the cheapest one to turn into a gate.

## 2. What the specification is

**Review: not confirmed.** Every asd-ste100.org quote in this section. The site refused the fetch tool, so the review read it with `curl`. A second reader can confirm the quotes in a browser.

| Fact | Value | Label | Source |
| --- | --- | --- | --- |
| Name | ASD-STE100 Simplified Technical English | [V] | https://www.asd-ste100.org/index.html |
| Owner | ASD, Brussels. Maintained by the STEMG working group. | [V] | https://www.asd-ste100.org/index.html |
| Current issue | Issue 9, January 15, 2025 | [V] | https://www.asd-ste100.org/index.html |
| Next issue | Issue 10, scheduled January 2028. Issues come about every three years. | [V] | https://www.asd-ste100.org/STE_faq.html |
| Status | Called an international standard from Issue 9. Earlier a specification. | [V] | https://www.asd-ste100.org/STE_faq.html |
| Size | 53 writing rules in 9 sections. About 900 approved words. About 1200 not approved words with alternatives. | [V] | https://asd-ste100.org/about_STE.html |
| Issue 9 change | No new rules. Wording changed in 31 of 53 rules. 555 dictionary entries updated. Technical nouns and verbs reclassified. | [V] | https://asd-europe.org/news-media/news-events/news/simplified-technical-english-asd-ste100-issue-9 |
| Spelling | American English, based on Merriam-Webster | [V] | https://www.asd-ste100.org/STE_faq.html |
| Intended use | **Review: not confirmed.** The site refused the fetch tool with HTTP 403, so the review read it with `curl`; a second reader can confirm the quotes in a browser. Procedural and descriptive maintenance texts. "Not intended for general-purpose writing." Principles such as short sentences, one topic per sentence and active voice can be applied elsewhere. | [V] | https://www.asd-ste100.org/STE_faq.html |
| Reader skill | STEMG suggests C1 English for writers. It says STE is hard to write. | [V] | https://www.asd-ste100.org/STE_faq.html |

The two parts are the writing rules (grammar and style) and the controlled dictionary. Writers may use approved words, plus "technical nouns" and "technical verbs" that belong to a company, industry or subject field. A word not in the dictionary is acceptable when it is, or is part of, a technical noun or verb. The STEMG recommends limiting that use. [V, FAQ]

Nine sections, from the TechScribe Issue 9 rule table [A] (https://simplified-english.co.uk/rules-ste9.html). I could not read the specification PDF, because a request form gates it. Rule text below is therefore [A]. **Review: contradicted.** The review relabels TechScribe [U]. The rule numbers 4.2, 5.1, 8.1 and 9.3 rest on it.

| Section | Topic | Rules |
| --- | --- | --- |
| 1 | Words | 1.1 to 1.14 |
| 2 | Noun clusters | 2.1, 2.2 |
| 3 | Verbs | 3.1 to 3.7 |
| 4 | Sentences | 4.1 to 4.5 |
| 5 | Procedures | 5.1 to 5.5 |
| 6 | Descriptive writing | six rules, text not shown on that page [U]. 14+2+7+5+5+3+7+4 = 47, so section 6 holds 6 to reach 53. This is my inference. |
| 7 | Safety instructions | 7.1 to 7.3 |
| 8 | Punctuation and word counts | 8.1 to 8.7 |
| 9 | Writing practices | 9.1 to 9.4 |

The checker table also lists appendix style guidance GR-1 to GR-8: "that", "with", pronouns, "this", false friends, Latin abbreviations, inclusive language, possessive form. [A]

Numbers for sentence length (20 words in a procedure step, 25 in a description) and paragraph length (6 sentences) come from Wikipedia [A] (https://en.wikipedia.org/wiki/Simplified_Technical_English). The TechScribe page confirms the 20 word limit as rule 5.1 [U]. **Review: contradicted.** The review reports that the text of rule 5.1 is "Write short sentences"; the 20 words come from TechScribe's link title. The 25 and the 6 are [A] only. **Review: not confirmed.** The 25 and the 6 as STE facts. Check them against the PDF in the spike.

## 3. Licence, cost and how to obtain it

**Review: not confirmed.** Every asd-ste100.org quote in this section, for the same reason as section 2. The "do not name STE" advice rests on these quotes.

- Cost: free. Request a copy through the form on https://www.asd-ste100.org/STE_downloads.html. PDF only. [V]
- Copyright: "Copyright and a Trademark of ASD ... All rights reserved." EU Trade Mark No. 017966390. [V] https://www.asd-ste100.org/index.html
- Reuse of content, including for tools: the downloads page carries a notice. ASD issues no individual permissions. Silence is not a licence. Using the content is "at your own risk". No right to use the trademark, logo or names. Tool vendors may not claim approval. [V] https://www.asd-ste100.org/STE_downloads.html
- Effect for nexo: do not copy the dictionary, the approved list, the not-approved list or the rule text into the repository. Write our own rules in our own words. Do not write "STE", "STE compliant" or the ASD logo in any doc or tool output. Use "inspired by controlled English" if a pointer is needed. This is not legal advice. The licence owner (`licensing.md`, LIC rules) should confirm.
- A third party also warns of this. The danyuchn skill says the standard "is free to obtain but not free to redistribute", and it ships no dictionary. [A] https://github.com/danyuchn/asd-ste100-skill

## 4. Mapping STE rules to existing WR rules

`Machine` means a check exists today. WR-01 and WR-04 and WR-05 have `check:prose`. All others are review only.

| STE rule [A] | Content | Existing WR rule | Status |
| --- | --- | --- | --- |
| 1.1 to 1.3 | Approved words, part of speech, meaning | WR-03 plain words (review) | Missing. No dictionary by decision. |
| 1.5 to 1.9 | Technical nouns: pick short, known ones | WR-03, WR-16 glossary (review) | Partial. Glossary exists. |
| 1.10 | No slang or jargon as technical nouns | WR-03 (review) | Partial. WR-04 bans a few vague words. |
| 1.11, 9.4 | One term per thing | WR-06, WR-16 (review) | Covered by rule, not by machine. Banned synonyms table is machine readable. |
| 1.12, 1.13 | Technical verbs, no noun as verb | none | Missing. |
| 1.14 | American spelling | none | Missing. `typos` has a locale key. |
| 2.1, 2.2 | Noun clusters of at most three nouns | none | Missing. |
| 3.1, 3.2, 3.4 | Allowed tenses, no complex auxiliary forms | WR-02 "present tense" (review) | Partial. |
| 3.5 | No -ing forms except in technical nouns | none | Missing. |
| 3.6 | Active voice | WR-02 (review) | Covered, review only. |
| 3.7 | Use a verb, not a noun, for an action | WR-03 partly | Missing. |
| 4.1 | Short sentences | WR-01 | Covered. Gate at 30, aim 25. |
| 4.2 | No omitted words, no contractions | none | Missing. |
| 4.3 | Vertical list for complex text | WR-07 (tables) | Partial. |
| 4.4 | Connecting words between related sentences | none | Missing. |
| 4.5 | Articles before nouns | none | Missing. |
| 5.1 | At most 20 words in a step (**Review: contradicted.** the rule text is "Write short sentences"; the 20 comes from a link title) | WR-01 aim 20 (review) | Covered by rule. Gate is 30. |
| 5.2 | One instruction per sentence | WR-11 "one action" (review) | Covered, review only. |
| 5.3 | Imperative form | WR-11 "start with a verb" (review) | Covered, review only. |
| 5.4 | Comma after a leading descriptive clause | none | Missing. |
| 5.5 | Notes give information, not instructions | none | Missing. |
| 6.x | At most 25 words per sentence. One topic per paragraph. At most 6 sentences per paragraph. [A, from Wikipedia; **Review: not confirmed.**] | WR-01 (25 aim) | Paragraph rules missing. |
| 7.1 to 7.3 | Safety instruction format | none | Not needed now. nexo has no safety text. Revisit for destructive commands. |
| 8.1 | No semicolon | WR-01 treats `;` as a sentence end | Conflict. See section 6, check C3. |
| 8.2, 8.3 | Hyphens, parentheses | none | Skip. |
| 8.4 to 8.7 | Word count conventions | WR-01 "code or a link counts as one word" | Covered in spirit. |
| 9.1 | Rewrite, do not swap words | none | Skip. Review only. |
| 9.3 | No phrasal verbs | none | Missing. |
| GR-4 | "This" must have a noun | none | Missing. |
| GR-6 | No Latin abbreviations | none | Missing. |
| GR-1, 2, 3, 5, 7, 8 | "that", "with", pronouns, false friends, inclusive, possessive | none | Skip or review. |

Rules in WR that STE does not have: WR-04 vague words, WR-05 no dashes, WR-09 sources, WR-12 must/never/can. These stay.

## 5. Which rules fit software documentation

Fit, keep: 3.6, 4.1, 4.2, 4.5, 5.1 to 5.3, 6.x paragraph limit, 9.3, GR-4, GR-6, 1.11, 1.14.
Fit with care: 3.5 (-ing). Software uses "logging", "testing", "caching" as technical nouns. STE allows that, so a check needs an exception list.
Do not fit: 1.1 to 1.3 (dictionary), 3.2 tense limits for design rationale, 7.x (no safety text), 2.2 hyphen rules.
Evidence that STE helps software readers: none found. The only controlled experiments I read are aircraft maintenance procedures (section 8). STE says it is not for general writing. [V]

## 6. Candidate machine checks

All run as own checks in the existing `xtask` `prose` step or a new step. They parse Markdown with the same parser as `check:prose`, skip code spans and code blocks, and skip tables unless noted. They need no new dependency. The own-check route matches the standard's choice: Vale and Harper are not gates (quality-measures.md, "Harper, Vale as gates"). [V, read in repo]

Baseline numbers are from a rough Python probe over `docs/standards/*.md`. They are not the xtask and carry no weight until the xtask measures them. Stage for every check: report, then baseline, then ratchet, then gate, as the QM stage ladder says.

### C1 Step length

- STE source: 5.1. [A]
- Measure: words per numbered list item, with WR-01's counting (code or link is one word). **Review: contradicted.** The review reports that GlobalEnglish `StepLength.yml` counts words per sentence in a step. A per-step limit flags 5 of 9 steps in `install-harness.md`.
- Start threshold: gate at 20 for numbered steps. Rough baseline: 22 of 101 numbered items in `docs/standards` exceed 20. Start as ratchet on the count.
- False positives: a numbered item that is a description, not a step. Counter: apply only to lists under a heading that holds "Procedure", "Steps" or the first-day style, or mark step lists in the doc standard. Spike needed.
- Gaming: split one step into two fragments, or drop verbs. Counter: C9 first-word check, and review.

### C2 Paragraph length

- STE source: section 6, 6 sentences. [A] **Review: contradicted.** The review reports that Digital.gov says three to eight sentences, and six is a GlobalEnglish default.
- Measure: sentences per paragraph, sentence end as in QM-83. Skip tables, lists and headings.
- Start threshold: report, then ratchet. Rough baseline: 24 of 527 paragraphs in `docs/standards` exceed 6.
- False positives: a paragraph of short sentences that is still easy to read. Accept: a ratchet, not a hard 6.
- Gaming: join sentences with commas, or insert a blank line mid-thought. Counter: QM-83 sentence limit still applies.

### C3 Semicolons

- STE source: 8.1. [A]
- Conflict: WR-01 and QM-83 treat `;` as a sentence end. They allow it. STE bans it.
- Measure: count of `;` outside code spans and tables. Rough baseline: 95 in 75 lines of `docs/standards` prose.
- Decision for the owner: ban it, or keep the current rule. A ban is simple, because the semicolon hides a long sentence. If the owner bans it, WR-01 text changes ("a `;` ends a sentence" goes away).
- Gaming: replace with a comma splice or "and". Counter: sentence limit.

### C4 Contractions

- STE source: 4.2. [U] **Review: contradicted.** The review found no source for a full contraction ban. Google bans only uncommon contractions. GlobalEnglish says its `Contractions` rule has no source.
- Measure: regex for `n't`, `'re`, `'ve`, `'ll`, `'d`, `'m`, and `it's|that's|there's|let's`. Exclude possessives like `nexo's`.
- Start threshold: 0, gate. Rough probe found 0 in `docs/standards` and 4 in all docs. The risk of a false gate is low.
- False positives: quoted text, user error messages in blockquotes. Exclude blockquotes and code.
- Gaming: write "do not" in code spans to hide it. The existing prose check skips code spans, so any prose rule has this hole. Counter: review of code span use, count code spans per KB as a report measure.

### C5 Latin abbreviations

- STE source: GR-6. [A] **Review: contradicted.** The review found no source that bans `etc.`; Google allows it sometimes.
- Measure: regex for `e.g.`, `i.e.`, `etc.`, `cf.`, `vs.`, `via`. Drop `via` if it causes noise.
- Start threshold: 0, gate. Rough probe: 3 in `docs/standards`, 132 in `docs/` (includes `via` and `vs.`). So gate on `docs/standards` first and ratchet the rest.
- False positives: `etc` in file names, `via` as a normal word. Counter: keep a short allow list in the check.
- Gaming: write "for example" fine, that is the goal. Low risk.

### C6 Glossary banned synonyms

- STE source: 1.11 and 9.4 (one name per thing). [A]
- Measure: parse the "Banned synonyms" table in `writing.md`. Fail when a banned word appears in prose outside code spans, for the stated meaning.
- Start threshold: report, then gate with a per-row allow note taken from the table text (for example "a CI job in a workflow file stays a job"). Rows such as `step` vs `job` will cause false positives, since "job" is correct in many places. Apply an exception only where the row text allows it.
- False positives: high for common words (`level`, `stage`, `mode`, `task`, `ignore`). Start with the rows whose banned words are rare: `whitelist`, `blacklist`, `master`, `merge request`, `repo`, `PoC`, `KPI`, `denominator`, `waiver`, `critic`.
- Gaming: use an unlisted synonym. Counter: the table grows when review finds one. This is what WR-16 already asks for. The check makes it cheaper.
- This is the best fit for "standards with machine validation". The data already exists. It turns WR-06 and WR-16 from review into a check for the listed words.

### C7 Phrasal verbs

- STE source: 9.3. [A]
- Measure: closed list of phrasal verbs that software docs overuse: `set up` (as a verb; **Review: contradicted.** GlobalEnglish `SetUp.yml` treats `set up` as the correct verb), `carry out`, `find out`, `look at`, `make sure`, `turn on`, `turn off`, `bring up`, `kick off`, `spin up`, `drill down`, `roll out`, `fall back`. Own list, own words. The review found no source that lists `look at`, `bring up`, `spin up`, `kick off`, `roll out` or `fall back`; they are house choices.
- Start threshold: report. Gate after one spike on false positives. `set up` as a noun is correct (`setup`). `turn on` appears in code.
- Prior art: GlobalEnglish (Vale) has `PhrasalVerbs` and `SetUp` rules. [V] https://github.com/jdkato/global-english
- Gaming: replace with an unlisted one. Counter: list grows by review.

### C8 "This" without a noun

- STE source: GR-4. [A]
- Measure: sentence starts with `This` or `That` followed by a verb from a short list (`is`, `means`, `makes`, `ensures`, `causes`, `will`, `can`, `breaks`).
- Start threshold: report. False positives: "This is the rule" where "this" points to something on the same line. Unknown rate. [U]
- Prior art: GlobalEnglish `BarePronoun` rule. [V]

### C9 Step starts with a verb

- STE source: 5.3, WR-11. [A]
- Measure: first word of each numbered step. Fail when it is an article, a pronoun, `There`, or ends in `-ing`. Do not try to prove it is a verb. That needs a tagger.
- Start threshold: report, then gate.
- False positives: steps that begin with a condition ("If ..."), which STE allows in 5.4. Allow `If`, `When`, `After`, `Before`.
- Gaming: start with any non-listed word such as "Note". Counter: review.
- Prior art: GlobalEnglish `Imperative` rule. [V]

### C10 Perfect tense and auxiliary chains

- STE source: 3.2 and 3.4. [A]
- Measure: regex for `has|have|had` followed by `been` or a word ending `ed`, and `been`, `being`. Report only.
- False positives: "has" as a main verb ("the file has a header" is fine). Restrict to `has/have/had + been` and `has/have/had + <word>ed`.
- Gaming: rewrite as simple past. That is the intent.

### C11 Passive voice

- STE source: 3.6. [A]
- Measure: `be` form plus a word ending `ed` or an irregular participle from a short list. Report only.
- False positives: high. "The file is closed" can describe a state. STE allows the past participle as an adjective. Rough probe: 221 hits in `docs/standards`, many not passive. The count proves the check is noisy.
- Prior art: GlobalEnglish `StepPassive`, steps only. [V] The narrow scope is smarter. Use steps only: passive in a numbered step is almost always wrong.
- Gaming: use an active verb with a vague subject ("the system"). Counter: review, WR-03.

### C12 -ing forms

- STE source: 3.5. [A]
- Measure: words ending `ing` in numbered steps, minus an allow list of technical nouns (`logging`, `testing`, `caching`, `tracing`, `string`, `during`, `nothing`, `something`, `thing`).
- Start threshold: report only. The rough probe shows 72 `finding`, 47 `missing`, 46 `meaning` in `docs/standards`. Whole-text checking is useless. Steps only, with the allow list, may work. Rate unknown. [U]
- Prior art: GlobalEnglish `IngForms`, steps only. [V]

### C13 American spelling

- STE source: 1.14. [A]
- Tool: `typos` has `default.locale` with values `en`, `en-us`, `en-gb`, `en-ca`, `en-au`. [V] https://github.com/crate-ci/typos/blob/master/docs/reference.md
- Whether `en-us` flags British spellings is an inference. [U] **Review: not confirmed.** Spike: run on a file with `behaviour`, `colour`, `licence`.
- Warning (**Review: not confirmed.** whether `licence` is the only British spelling in the docs): nexo docs use "licence" (the file is `licensing.md`, the glossary mentions "licence words"). The owner must pick British or American first. STE needs American. If the owner keeps "licence", skip C13.
- QM-81 owns the typos config. Adding a key there is a protected-file change. Owner approval needed.

### C14 Noun clusters

- STE source: 2.1, at most three nouns. [A]
- Measure: needs part of speech tags. Options: `harper-core` (Apache-2.0, version 3.2.0, updated 2026-11-13) [V] https://crates.io/api/v1/crates/harper-core. Whether it exposes tags in a stable API is [U]. **Review: not confirmed.** `nlprule` (MIT or Apache-2.0) was last updated in April 2021 [V] https://crates.io/api/v1/crates/nlprule, so do not choose it.
- Own heuristic: four or more consecutive words with no stopword, verb or punctuation. Very noisy. [U]
- Verdict: review only until a spike shows a tagger works on Markdown with code names. The standards already have many four-word terms such as "trait object safety check". See `NounStack` in GlobalEnglish. [V]

### C15 Missing articles

- STE source: 4.5. [A]
- Verdict: review only. Telegraphic agent prose ("Run check. Fix error.") is a real risk, but no checker found can prove a missing article without a tagger. TechScribe lists rule 4.5 as supported, with a tagger inside LanguageTool. [A] GlobalEnglish has an `Article` rule for steps. [V] Treat it as a possible spike with step-only scope.

## 7. Checkers that exist

| Tool | Kind | Licence | Open | Verified how |
| --- | --- | --- | --- | --- |
| TechScribe STE term checker | Rule set on LanguageTool, runs on your machine, uses Issue 9 data files | Commercial, concurrent licence, project files "not open source", may not be used to train AI. Price not listed. | No | [V] https://simplified-english.co.uk/legal.html and https://simplified-english.co.uk/design.html |
| Boeing Simplified English Checker (BSEC) | Windows, Word and COM interfaces | Sold through resellers. Terms and price not published. Issue not named. | No | [V] https://www.boeing.com/company/simplified-english-checker |
| HyperSTE (Etteplan) | On-premise and SaaS | Commercial. Price unpublished. | No | [A] https://www.etteplan.com/services/technical-communication/digital-technical-communication-solutions/hyperste/ (via search) |
| Congree STE checker | Part of a commercial platform | Commercial. | No | [A] https://www.congree.com/en/ste-simplified-technical-english (via search) |
| Acrolinx (Markup AI) | Commercial. Support page lists Issues 6, 7 and 8, not 9. | Commercial. | No | [A] https://support.markup.ai/hc/en-us/articles/10210995127698 (via search snippet) |
| Oxygen add-on, ASD-STE100 rules | Plugin for Oxygen Terminology Checker, v1.0.0, experimental | EULA. "Neither maintained nor endorsed by ASD". | No | [V] https://www.oxygenxml.com/addons/oxygen-terminology-checker-asd-ste100-styleguide.html |
| LanguageTool | General grammar engine | LGPL 2.1 or later. Self hostable. | Yes | [V] https://github.com/languagetool-org/languagetool |
| Vale | Prose linter, Go | MIT | Yes | [V] https://github.com/errata-ai/vale |
| Vale hub packages | 37 packages. None is STE. | varies | Yes | [V] https://vale.sh/hub |
| GlobalEnglish for Vale (`jdkato/global-english`) | Idioms, phrasal verbs, Latin abbreviations, plus opt-in `Strict`, `Controlled` and `ControlledVocabulary` styles | MIT. Says it is not affiliated with ASD and contains no part of any controlled language spec. The review found the repository five days old with no stars. | Yes | [V] https://github.com/jdkato/global-english |
| `danyuchn/asd-ste100-skill` | Claude skill with a Python linter `ste-lint.py` | MIT. Ships no dictionary. I did not run it. | Yes | [V] https://github.com/danyuchn/asd-ste100-skill |
| Harper | Rust grammar checker library and Vale package | Apache-2.0 (`harper-core`) | Yes | [V] https://crates.io/api/v1/crates/harper-core |

STEMG position on tools (**Review: not confirmed.** an asd-ste100.org quote): it does not endorse or certify any. Tools "cannot think for you". Word checkers need your glossary or they produce "unknown word" noise. [V] https://www.asd-ste100.org/STEsoftware.html

Findings:

- No open checker enforces the STE dictionary. [V for the Vale hub; the absence elsewhere is [U] since I cannot prove a negative]
- GlobalEnglish `Controlled` is the nearest open implementation. Its rules: `StepLength` over 20, `OneAction`, `Imperative`, `StepPassive`, `Article`, `IngForms`, `ParagraphLength` over six. `Strict`: `Contractions`, `SentenceLength` over 25. `ControlledVocabulary` has an `Approved` rule that needs a dictionary you supply. [V] It confirms the 20 and the 6, since they match the Wikipedia figures. **Review: contradicted.** `StepLength` counts words per sentence in a step, and six is the package default, not an STE fact. It is not an independent source for the spec.
- The README of that package says its sources are Google, Microsoft and Digital.gov guides, not ASD. So its limits are a design choice, not proof of the spec.
- Vale is Go, not Rust, and the standards already reject it as a gate. Use it only as a local aid, if at all. If used, pin the version and the package commit, and copy no rule text without the MIT notice (LIC rules).

## 8. Evidence that STE or controlled English works

| Study | Result | Label | URL |
| --- | --- | --- | --- |
| Holmback, Shubert, Spyridakis, CLAW 1996, summary of two Boeing and University of Washington experiments | The review reports that the study tested AECMA Simplified English and summarizes Shubert et al. **Review: not confirmed.** Chervak et al. 1996, which it cites. 130 engineering students read one of four maintenance procedures, with STE and non-STE versions. Readers of the harder procedure A understood more and found content faster. Non-native speakers gained most. No significant effect on the easier procedure B. Translation by 38 translators: gains for Spanish, none for Chinese, Japanese too small to test. | [V] read the PDF | https://aclanthology.org/www.mt-archive.info/90/CLAW-1996-Holmback.pdf |
| de Preux, Translating and the Computer 27, 2005 | Small test: five units each of controlled and free text, Boeing and Caterpillar, one MT system. About 25 percent fewer weighted errors with controlled input. Human rating gain about 8 percent. Authors call the subjective part suspect. SE gain 4 percent in the human rating. | [V] read the PDF | https://aclanthology.org/www.mt-archive.info/Aslib-2005-Preux.pdf |
| Zambrini and Chiarello, MDTT 2026 | Dictionary entries A to C across thirteen editions: 75 percent show no substantial change. Written by STEMG members. | [V] abstract and text | https://ceur-ws.org/Vol-4219/paper4.pdf |

Meaning for nexo:

- Benefit shows on complex procedures and for non-native readers. nexo docs are read by agents and by people with a second language. That supports short steps and one term per thing.
- The effect is weak or absent on simple text. Do not expect a gain from a gate on every file.
- No study measured software docs or LLM agent readers. Any claim that STE helps agents is [U]. The STEMG has a white paper on STE and AI [V exists] https://www.asd-ste100.org/STE_downloads.html. I did not read it, so its claims are [U].
- The standards already say readability formulas mislead on technical text (quality-measures.md, citing Redish). This is consistent. Checks above count rule violations, not scores.
- The dictionary changes slowly (75 percent of A to C entries unchanged). A project word list would also be stable, so maintenance cost is low.

## 9. Ideas beyond the obvious

1. Make the glossary the vocabulary. STE's key idea is "one word, one meaning, one part of speech". nexo has the same idea as WR-06 and the glossary. C6 turns it into a check.
2. Add a "term first use" report. WR-03 asks to explain a term of art at first use. A check could list capitalised or backticked terms that are in the glossary but whose first use in a file has no link to it. Rule WR-16 covers glossary terms, so this is a possible report measure. Unmeasured. [U]
3. Step-only scope. GlobalEnglish applies its strict rules to numbered steps only. That cuts false positives for passive, -ing and article checks. Use the same scope for C9, C11, C12 and C15.
4. Per-file ratchet, not a global limit. The docs have 210 of 1355 paragraphs over six sentences in the rough probe. A global gate would block work. A per-file "no increase" ratchet fits the existing baseline stage.
5. The linter in danyuchn's skill also looks for nominalisations and dangling conjunctions. [A, from page text, not run] These are possible later reports. Nominalisation by suffix (`-tion`, `-ment`) will have high false positives. [U]

## 10. Rules that only review can check, and why

| Rule | Why no measure exists |
| --- | --- |
| 1.3 approved meaning of a word | Needs word sense. No open tool does it. |
| 1.9 pick a short technical noun | A choice among options. |
| 3.7 verb, not noun, for an action | Needs semantics. Suffix counts are noise. |
| 4.3 vertical list for complex text | "Complex" has no measure that I verified. |
| 4.4 connect related sentences | Discourse level. |
| 5.2 one instruction per sentence | `and` splits are a heuristic with many false positives. Verb detection needs a tagger. |
| 5.4, 5.5 | Needs sentence type recognition. |
| 6.x one topic per paragraph | Topic is semantic. |
| 7.x safety instructions | Not relevant now. |
| 9.1 rewrite, not word swap | Judgment. |
| GR-3, GR-5, GR-7, GR-8 | Pronoun reference, false friends and inclusion need meaning. |
| 2.1 noun clusters | Possible with a tagger. Spike first. Review until then. |
| 4.5 articles | Same. |

The fresh reader (WR-14) is the review for these. Give it a specific question per rule, so it checks one thing.

## 11. Spikes and unverified items

| ID | Question | Output |
| --- | --- | --- |
| S1 | Request the Issue 9 PDF (owner action, free form). Confirm rules 5.1, 6.x, 8.1 and the counts of rules per section. | Replace [A] with [V] in section 2 and 4. |
| S2 | Run C1 to C12 as a Python prototype over `docs/`, then port to the xtask. Report hits, false positives per 1000 sentences. | Starting thresholds. |
| S3 | Does `typos` with `en-us` flag British spellings? | C13 go or no go. |
| S4 | Can `harper-core` give part of speech tags on Markdown text stripped of code? | C14, C15 go or no go. |
| S5 | Count step lists in docs and decide how to mark them. | C1, C9 to C12 scope. |

Unverified in this note:

- The full text of every STE rule (specification PDF not read).
- The 25 word and six sentence limits (Wikipedia and a Vale package only).
- Acrolinx and HyperSTE and Congree details (search snippets).
- Whether Harper has any STE rules, or exposes part of speech tags.
- The date of Vale v3.29.0. The release page shows "26 November" without a year.
- Any effect of STE on LLM agents or on software docs.
- **Review: not confirmed.** Every probe count. They are rough regex counts, and an own check replaces them.
- **Review: not confirmed.** The false-hit rates of the step checks.

## 12. Draft rule text for the owner (Proposed, not for the repo yet)

Rule shapes follow the README format. IDs are placeholders.

- WR-17 No contractions or Latin abbreviations. Rule: Write the full form. Write "for example", not `e.g.`. Checked by: `check:prose`. (C4, C5)
- WR-18 Short steps. Rule: A numbered step has at most 20 words and starts with a verb. Checked by: `check:prose`, `review`. (C1, C9)
- WR-19 Short paragraphs. Rule: A paragraph has at most six sentences. Checked by: `check:prose` (ratchet), `review`. (C2)
- WR-16 change: add `check:prose` for the banned synonyms table. (C6)
- Owner decisions needed: semicolons (C3), spelling dialect (C13), whether to mention STE at all in the docs (trademark).

Style check done by hand: sentences stay under 30 words, no em or en dash.

## Sources

The tables in [section 2](#2-what-the-specification-is), [section 7](#7-checkers-that-exist) and [section 8](#8-evidence-that-ste-or-controlled-english-works) list each source with its URL and label. The research read them on 2026-11-28. A source marked as a search summary, not fetched or not read was not read in full.
