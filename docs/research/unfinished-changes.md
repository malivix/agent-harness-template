# Do these checks find unfinished changes?

31 December 2026 · [Experiment rules](measure-engine-experiments.md) · [Using the checks](../guide/project-settings.md#check-for-unfinished-changes)

**Use the findings as leads for review.** Of 200 selected warnings, the reviewers rated 45 useful, 93 true but unhelpful and 62 wrong. A changed signature can still accept an old call. A name with no visible caller can be reached through an interface. A documentation site can supply a page that has no file at the written path. Check those possibilities before acting.

The two original reviewers agreed on 175 of 200 findings, with Cohen’s κ of 0.81. A third reviewer settled the other 25. The ratings are provisional because the owner has not independently checked 30 cases. No row gained a level from these ratings.

## What went into the comparison

We tried 5,000 first-parent changes from 40 public projects in Go, Python, Rust and TypeScript. We read 4,999. One comparison lacked history in the local copy. Ten others had at least one check run out of time under load. They retain their missing answers. No project code ran. The checks saw the projects as they were, without invented declarations or external tool reports. This matters for checks of flags, environment examples and published error codes, which had no project declarations to examine.

A second set contained 320 changes with no observed reversion or repair to the same lines in the following 90 days. All were readable. A warning known to be worse appeared on 795 changes in the first set and 37 in the second. The study incurred no new model charges.

We kept only findings reported as worse than the first parent. Within a project and check, a repeated finding key counted once. We used seed 20261231 to order findings and took one from each project per round where possible. We first drew up to 60 findings for each of the ten checks that need human judgment. Other checks supplied the rest in rounds up to 200 findings, covering 38 projects. Only interface changes and unused code reached 20 findings among the ten. Neither met the rule of at least half useful and at most two wrong.

The evidence came from local excerpts, with revision details and author names removed. Reviewers could request more source context or the relevant words from a change description. They read separate orders and did not see each other’s decisions. An unhelpful mark means a true observation gave little reason to act. A wrong mark means the observation relied on a false premise or contradicted the evidence.

We repeated the comparison for the selected 200 warnings on 112 changes after code review. Each matched the original wording, location, value and comparison. The tables describe the original study.

## Checks on examples

Before implementing the checks, we compared existing tools on 20 paired changes per language on Apple silicon. These included planted faults and reduced examples of actual documentation fixes. We kept the runner’s local link resolution and used tool reports where available. Tools such as Vulture, the TypeScript compiler and Go’s apidiff found the tested forms. A missing tool report cannot establish that a name is unused.

An independent author wrote faults and similar harmless changes from the check descriptions. We placed them alongside unchanged public source files in small trees and compared answers on Linux arm64 and Apple silicon. We kept initial failures, added regression tests and used new examples after repairs. These tests establish behavior on the listed forms. They cannot establish how often a finding helps on a real project.

Six checks earned medium under the planted rule. Each found at least 10 distinct faults and made no false report in at least 20 distinct controls. Repeating the same form in another language adds no credit. For 10 of 10 the one-sided 95% lower bound is 74%. For 0 of 20 the upper bound is 14%. No check earned strong. The comparison set did not give any of these checks 320 definite answers.

- **Lost telemetry** follows literal names in alerts, dashboards and runbooks.
- **Document targets** compare local paths. Four of five rated warnings were wrong. Generated routes, included examples and external links need particular care.
- **Environment differences** compare keys and types across declared examples.
- **Published error codes** compare declared lists with the code that uses them.
- **Temporary flags** check whether a live branch still uses an expired or incomplete declaration.
- **Undeclared settings** compare reads with declarations. Two of four rated warnings were wrong. Check how a framework supplies configuration before adding an entry.

An independent review found a mismatch in the flag experiment. The example runner used edited declarations where a real project kept the merge base’s declaration. After the repair, the base declarations showed that 48 supposed controls had expired flags and 12 lacked an owner or deadline. Another 32 supposed faults still had valid flags. We retained the original results and excluded these cases from proof. A fresh set with consistent declarations passed in each of the four languages.

## Work in a plain verification

We compared 0.8.0 with the 0.9.0 candidate on Apple silicon and Linux arm64. For a clean tree, a source edit, a guide edit, a move and a broad edit, the two releases started Git 29, 40, 38, 40 and 41 times respectively on each system. They read the same files, bytes and tokens and requested the same checks. Counts of work per check matched. Internal probes in the randomly seeded name table varied even in repeated runs of 0.8.0. These counts describe the work done. Elapsed time needs a separate comparison.

## Findings from real changes

Two judges read the same findings in different random orders. Each saw the warning, nearby source and a change excerpt. A third judge settled disagreements without seeing the earlier ratings. Disagreements and Cohen’s κ describe the original pair. A dash means the quantity was undefined or there were no examples.

Parentheses give 95% Wilson intervals for the share in each category. These describe a selected sample. Findings from one project can be related, and the sample gives less common checks extra space. The mix does not predict what a typical project will see.

| Check | Rated | Useful | Unhelpful | Wrong | Disagreed | κ |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| banned-types-and-calls | 0 | — | — | — | — | — |
| breaking-interface-change | 60 | 27 (33.1–57.5%) | 13 (13.1–33.6%) | 20 (22.7–45.9%) | 5 | 0.87 |
| broken-watch | 0 | — | — | — | — | — |
| card-glass | 0 | — | — | — | — | — |
| catch-all-over-closed-type | 3 | 0 (0.0–56.1%) | 3 (43.9–100.0%) | 0 (0.0–56.1%) | 1 | 0.00 |
| claims-without-change | 5 | 0 (0.0–43.4%) | 1 (3.6–62.4%) | 4 (37.6–96.4%) | 1 | 0.00 |
| config-checked-early | 3 | 1 (6.1–79.2%) | 2 (20.8–93.9%) | 0 (0.0–56.1%) | 1 | 0.40 |
| connascence | 5 | 1 (3.6–62.4%) | 4 (37.6–96.4%) | 0 (0.0–43.4%) | 1 | 0.00 |
| dead-document-references | 5 | 1 (3.6–62.4%) | 0 (0.0–43.4%) | 4 (37.6–96.4%) | 0 | 1.00 |
| definitions-to-open | 0 | — | — | — | — | — |
| doors-opened-unused | 4 | 2 (15.0–85.0%) | 2 (15.0–85.0%) | 0 (0.0–49.0%) | 3 | -0.20 |
| environment-differences | 0 | — | — | — | — | — |
| error-collapse | 5 | 0 (0.0–43.4%) | 4 (37.6–96.4%) | 1 (3.6–62.4%) | 0 | 1.00 |
| function-written-again | 4 | 4 (51.0–100.0%) | 0 (0.0–49.0%) | 0 (0.0–49.0%) | 0 | — |
| half-finished-move | 5 | 0 (0.0–43.4%) | 0 (0.0–43.4%) | 5 (56.6–100.0%) | 0 | — |
| half-wired-names | 19 | 2 (2.9–31.4%) | 14 (51.2–88.2%) | 3 (5.5–37.6%) | 5 | 0.55 |
| henry-kafura | 0 | — | — | — | — | — |
| kind-of-coupling | 0 | — | — | — | — | — |
| log-density | 5 | 0 (0.0–43.4%) | 5 (56.6–100.0%) | 0 (0.0–43.4%) | 1 | 0.00 |
| metric-label-series | 0 | — | — | — | — | — |
| never-varying-parameter | 3 | 0 (0.0–56.1%) | 3 (43.9–100.0%) | 0 (0.0–56.1%) | 0 | — |
| new-variant-probe | 0 | — | — | — | — | — |
| orphans-of-change | 1 | 0 (0.0–79.3%) | 1 (20.7–100.0%) | 0 (0.0–79.3%) | 0 | — |
| pass-through-and-lone-interface | 5 | 0 (0.0–43.4%) | 2 (11.8–76.9%) | 3 (23.1–88.2%) | 2 | 0.17 |
| reach-of-new-value | 5 | 0 (0.0–43.4%) | 3 (23.1–88.2%) | 2 (11.8–76.9%) | 0 | 1.00 |
| repair-by-removal | 5 | 1 (3.6–62.4%) | 2 (11.8–76.9%) | 2 (11.8–76.9%) | 1 | 0.71 |
| silent-paths | 2 | 0 (0.0–65.8%) | 1 (9.5–90.5%) | 1 (9.5–90.5%) | 1 | 0.33 |
| stable-error-codes | 0 | — | — | — | — | — |
| stale-flags | 0 | — | — | — | — | — |
| stale-names-in-documents | 8 | 0 (0.0–32.4%) | 1 (2.2–47.1%) | 7 (52.9–97.8%) | 1 | 0.60 |
| state-event-table | 0 | — | — | — | — | — |
| swapped-arguments | 0 | — | — | — | — | — |
| undeclared-config-keys | 4 | 2 (15.0–85.0%) | 0 (0.0–49.0%) | 2 (15.0–85.0%) | 1 | 0.60 |
| unused-code | 39 | 3 (2.7–20.3%) | 31 (64.5–89.2%) | 5 (5.6–26.7%) | 1 | 0.93 |
| used-share-of-options | 0 | — | — | — | — | — |
| visibility-wider-than-use | 5 | 1 (3.6–62.4%) | 1 (3.6–62.4%) | 3 (23.1–88.2%) | 0 | 1.00 |
| All findings | 200 | 45 (17.3–28.8%) | 93 (39.7–53.4%) | 62 (25.0–37.7%) | 25 | 0.81 |

## Sampled changes

Count a change once per check if it had any finding known to be worse. Show that count over answered changes and over all attempts, with 95% Wilson intervals. Unknown, inapplicable and unread changes stay separate. A later lack of repairs alone cannot prove that a finding was a false alarm.

| Check | Answered | Unknown | Inapplicable | Unread | Of answers | Of attempts |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| banned-types-and-calls | 0 | 4999 | 0 | 1 | — | 0/5000 (0.0–0.1%) |
| breaking-interface-change | 2958 | 2041 | 0 | 1 | 476/2958 (14.8–17.5%) | 476/5000 (8.7–10.4%) |
| broken-watch | 748 | 2610 | 1641 | 1 | 0/748 (0.0–0.5%) | 0/5000 (0.0–0.1%) |
| card-glass | 1213 | 3786 | 0 | 1 | 0/1213 (0.0–0.3%) | 0/5000 (0.0–0.1%) |
| catch-all-over-closed-type | 1489 | 3510 | 0 | 1 | 3/1489 (0.1–0.6%) | 3/5000 (0.0–0.2%) |
| claims-without-change | 2372 | 2627 | 0 | 1 | 87/2372 (3.0–4.5%) | 87/5000 (1.4–2.1%) |
| config-checked-early | 635 | 4029 | 335 | 1 | 2/635 (0.1–1.1%) | 2/5000 (0.0–0.1%) |
| connascence | 4963 | 36 | 0 | 1 | 262/4963 (4.7–5.9%) | 262/5000 (4.7–5.9%) |
| dead-document-references | 1822 | 3176 | 1 | 1 | 22/1822 (0.8–1.8%) | 22/5000 (0.3–0.7%) |
| definitions-to-open | 2822 | 2177 | 0 | 1 | 0/2822 (0.0–0.1%) | 0/5000 (0.0–0.1%) |
| doors-opened-unused | 1493 | 3506 | 0 | 1 | 4/1493 (0.1–0.7%) | 4/5000 (0.0–0.2%) |
| environment-differences | 0 | 4999 | 0 | 1 | — | 0/5000 (0.0–0.1%) |
| error-collapse | 11 | 2398 | 2590 | 1 | 2/11 (5.1–47.7%) | 2/5000 (0.0–0.1%) |
| function-written-again | 1307 | 3692 | 0 | 1 | 2/1307 (0.0–0.6%) | 2/5000 (0.0–0.1%) |
| half-finished-move | 779 | 3496 | 724 | 1 | 10/779 (0.7–2.3%) | 10/5000 (0.1–0.4%) |
| half-wired-names | 1523 | 3394 | 82 | 1 | 7/1523 (0.2–0.9%) | 7/5000 (0.1–0.3%) |
| henry-kafura | 978 | 4021 | 0 | 1 | 0/978 (0.0–0.4%) | 0/5000 (0.0–0.1%) |
| kind-of-coupling | 2569 | 2430 | 0 | 1 | 0/2569 (0.0–0.1%) | 0/5000 (0.0–0.1%) |
| log-density | 3784 | 1215 | 0 | 1 | 37/3784 (0.7–1.3%) | 37/5000 (0.5–1.0%) |
| metric-label-series | 16 | 2405 | 2578 | 1 | 0/16 (0.0–19.4%) | 0/5000 (0.0–0.1%) |
| never-varying-parameter | 2059 | 2940 | 0 | 1 | 2/2059 (0.0–0.4%) | 2/5000 (0.0–0.1%) |
| new-variant-probe | 1000 | 2910 | 1089 | 1 | 0/1000 (0.0–0.4%) | 0/5000 (0.0–0.1%) |
| orphans-of-change | 1003 | 3996 | 0 | 1 | 1/1003 (0.0–0.6%) | 1/5000 (0.0–0.1%) |
| pass-through-and-lone-interface | 4905 | 94 | 0 | 1 | 56/4905 (0.9–1.5%) | 56/5000 (0.9–1.5%) |
| reach-of-new-value | 1639 | 3231 | 129 | 1 | 3/1639 (0.1–0.5%) | 3/5000 (0.0–0.2%) |
| repair-by-removal | 1001 | 3184 | 814 | 1 | 30/1001 (2.1–4.2%) | 30/5000 (0.4–0.9%) |
| silent-paths | 1333 | 3666 | 0 | 1 | 2/1333 (0.0–0.5%) | 2/5000 (0.0–0.1%) |
| stable-error-codes | 0 | 4999 | 0 | 1 | — | 0/5000 (0.0–0.1%) |
| stale-flags | 0 | 4999 | 0 | 1 | — | 0/5000 (0.0–0.1%) |
| stale-names-in-documents | 1820 | 3178 | 1 | 1 | 4/1820 (0.1–0.6%) | 4/5000 (0.0–0.2%) |
| state-event-table | 126 | 2701 | 2172 | 1 | 0/126 (0.0–3.0%) | 0/5000 (0.0–0.1%) |
| swapped-arguments | 557 | 4442 | 0 | 1 | 0/557 (0.0–0.7%) | 0/5000 (0.0–0.1%) |
| undeclared-config-keys | 1571 | 3150 | 278 | 1 | 2/1571 (0.0–0.5%) | 2/5000 (0.0–0.1%) |
| unused-code | 1003 | 3996 | 0 | 1 | 8/1003 (0.4–1.6%) | 8/5000 (0.1–0.3%) |
| used-share-of-options | 2062 | 2937 | 0 | 1 | 0/2062 (0.0–0.2%) | 0/5000 (0.0–0.1%) |
| visibility-wider-than-use | 1500 | 3499 | 0 | 1 | 71/1500 (3.8–5.9%) | 71/5000 (1.1–1.8%) |

## Separate comparison changes

Count a change once per check if it had any finding known to be worse. Show that count over answered changes and over all attempts, with 95% Wilson intervals. Unknown, inapplicable and unread changes stay separate. A later lack of repairs alone cannot prove that a finding was a false alarm.

| Check | Answered | Unknown | Inapplicable | Unread | Of answers | Of attempts |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| banned-types-and-calls | 0 | 320 | 0 | 0 | — | 0/320 (0.0–1.2%) |
| breaking-interface-change | 151 | 169 | 0 | 0 | 18/151 (7.7–18.1%) | 18/320 (3.6–8.7%) |
| broken-watch | 45 | 166 | 109 | 0 | 0/45 (0.0–7.9%) | 0/320 (0.0–1.2%) |
| card-glass | 34 | 286 | 0 | 0 | 0/34 (0.0–10.2%) | 0/320 (0.0–1.2%) |
| catch-all-over-closed-type | 84 | 236 | 0 | 0 | 0/84 (0.0–4.4%) | 0/320 (0.0–1.2%) |
| claims-without-change | 152 | 168 | 0 | 0 | 4/152 (1.0–6.6%) | 4/320 (0.5–3.2%) |
| config-checked-early | 40 | 259 | 21 | 0 | 0/40 (0.0–8.8%) | 0/320 (0.0–1.2%) |
| connascence | 319 | 1 | 0 | 0 | 14/319 (2.6–7.2%) | 14/320 (2.6–7.2%) |
| dead-document-references | 120 | 200 | 0 | 0 | 0/120 (0.0–3.1%) | 0/320 (0.0–1.2%) |
| definitions-to-open | 127 | 193 | 0 | 0 | 0/127 (0.0–2.9%) | 0/320 (0.0–1.2%) |
| doors-opened-unused | 92 | 228 | 0 | 0 | 1/92 (0.2–5.9%) | 1/320 (0.1–1.7%) |
| environment-differences | 0 | 320 | 0 | 0 | — | 0/320 (0.0–1.2%) |
| error-collapse | 0 | 123 | 197 | 0 | — | 0/320 (0.0–1.2%) |
| function-written-again | 77 | 243 | 0 | 0 | 0/77 (0.0–4.8%) | 0/320 (0.0–1.2%) |
| half-finished-move | 45 | 218 | 57 | 0 | 0/45 (0.0–7.9%) | 0/320 (0.0–1.2%) |
| half-wired-names | 97 | 218 | 5 | 0 | 0/97 (0.0–3.8%) | 0/320 (0.0–1.2%) |
| henry-kafura | 26 | 294 | 0 | 0 | 0/26 (0.0–12.9%) | 0/320 (0.0–1.2%) |
| kind-of-coupling | 151 | 169 | 0 | 0 | 0/151 (0.0–2.5%) | 0/320 (0.0–1.2%) |
| log-density | 202 | 118 | 0 | 0 | 1/202 (0.1–2.8%) | 1/320 (0.1–1.7%) |
| metric-label-series | 1 | 123 | 196 | 0 | 0/1 (0.0–79.3%) | 0/320 (0.0–1.2%) |
| never-varying-parameter | 133 | 187 | 0 | 0 | 0/133 (0.0–2.8%) | 0/320 (0.0–1.2%) |
| new-variant-probe | 63 | 190 | 67 | 0 | 0/63 (0.0–5.7%) | 0/320 (0.0–1.2%) |
| orphans-of-change | 63 | 257 | 0 | 0 | 0/63 (0.0–5.7%) | 0/320 (0.0–1.2%) |
| pass-through-and-lone-interface | 314 | 6 | 0 | 0 | 0/314 (0.0–1.2%) | 0/320 (0.0–1.2%) |
| reach-of-new-value | 112 | 204 | 4 | 0 | 0/112 (0.0–3.3%) | 0/320 (0.0–1.2%) |
| repair-by-removal | 54 | 200 | 66 | 0 | 0/54 (0.0–6.6%) | 0/320 (0.0–1.2%) |
| silent-paths | 72 | 248 | 0 | 0 | 0/72 (0.0–5.1%) | 0/320 (0.0–1.2%) |
| stable-error-codes | 0 | 320 | 0 | 0 | — | 0/320 (0.0–1.2%) |
| stale-flags | 0 | 320 | 0 | 0 | — | 0/320 (0.0–1.2%) |
| stale-names-in-documents | 120 | 200 | 0 | 0 | 0/120 (0.0–3.1%) | 0/320 (0.0–1.2%) |
| state-event-table | 8 | 165 | 147 | 0 | 0/8 (0.0–32.4%) | 0/320 (0.0–1.2%) |
| swapped-arguments | 35 | 285 | 0 | 0 | 0/35 (0.0–9.9%) | 0/320 (0.0–1.2%) |
| undeclared-config-keys | 108 | 196 | 16 | 0 | 0/108 (0.0–3.4%) | 0/320 (0.0–1.2%) |
| unused-code | 63 | 257 | 0 | 0 | 1/63 (0.3–8.5%) | 1/320 (0.1–1.7%) |
| used-share-of-options | 131 | 189 | 0 | 0 | 0/131 (0.0–2.8%) | 0/320 (0.0–1.2%) |
| visibility-wider-than-use | 91 | 229 | 0 | 0 | 2/91 (0.6–7.7%) | 2/320 (0.2–2.2%) |
