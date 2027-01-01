# Which interface and database warnings helped?

**Start with changes that might break clients.** Both warnings about incompatible interfaces in the random sample helped. In changes chosen for their files, readers judged 38 of 58 such warnings useful. They disagreed on 21 of the 58 before another reader settled the differences. Check which clients still use the old interface before treating a warning as a reason to block a release.

**Review HTTP conventions in context.** The readers found all four warnings from the random sample accurate but unhelpful. Only two of 56 helped in the targeted sample. A change to an API’s reported level was even harder to act on. None of the 20 decreases alone gave the readers a reason to intervene.

**Check the statement behind a SQL count.** Only one of seven warnings in the targeted changes helped. No warning in the individual SQL documents did. A repeated pattern may be intentional, and a count does not tell us how often a query runs.

The [project settings guide](../guide/project-settings.md#check-query-patterns) explains how to check queries and [compare interfaces](../guide/project-settings.md#check-whether-existing-clients-can-still-use-an-interface). Many other checks require project declarations or [completed test reports](../guide/named-tests.md). The sampled files supplied too little evidence to assess how useful those checks are. An unknown result leaves the question open.

## What we corrected after review

We kept the original grades for all seven wrong reports.

- Five SQL counts appeared complete even though the reader skipped statements. The runner now labels affected counts as incomplete. A search pattern known only at runtime leaves the leading wildcard count open. It does not affect the other counts.
- One SQL privilege declaration looked like a query that selected every column. The runner now keeps grants and revocations out of query counts.
- One Protocol Buffers report described a change in field presence incorrectly. The runner now distinguishes an explicit optional label or a change of choice group from a change of type or cardinality.

We checked the revised answers on the same seven document pairs. Each addressed the reported mistake. The readers did not grade the revised answers, so this check cannot estimate how often the revised program will be wrong.

## How we read the evidence

Two independent agent reviewers agreed on 176 of 200 findings before adjudication (Cohen’s κ 0.72). They saw different random orders and could request more nearby lines. We hid project identities and the other reader’s grades. A useful finding gave a concrete reason to check, document or repair something. An unhelpful finding was accurate but added little. A wrong finding misstated the evidence. Reviewers using the same model can share blind spots. The project maintainers did not rate these findings.

We used the signed implementation before the corrections, with a separate reader that selected the new checks. Its results matched the command on a control project. We compared the documents with a second reader checked against the command. Neither study supplied earlier runs for trend calculations.

## Which changes could answer the questions?

We selected 125 changes per project from 40 public histories, ten projects per language. We set aside eight other changes per project with at least 90 days of follow-up and no identified repair to the changed lines. That screen can miss repairs. The comparison group cannot tell us the true false alarm rate.

We read the changes locally and compared each one with its first parent. We did not run project code or create reports for missing tests. No project revision in the two samples or the targeted changes supplied the optional settings for stored messages. A later fix for lists of Boolean and null alternatives therefore makes no difference to these observations.

We read 4,982 of the 5,000 main changes. One checkout had an encoding conflict. Seventeen reads failed. Three of the failures touched an incomplete history boundary. We could not isolate the cause of the other fourteen. We kept each failed attempt in the denominator. The runner marked eleven findings on three changes. Six remained after removing repeated keys. We read 319 of the 320 comparison changes. One read failed at an incomplete history boundary. One comparison change had a warning.

We also read 675 changes selected for their interface or database files. The runner marked a result on 130 of them. These changes were selected because the files were present, so they cannot tell us how often the checks apply elsewhere.

A further comparison used individual documents from other changes. The first group contained 3,759 SQL files and 1,915 OpenAPI files. Two more groups contained 935 and 345 API files. We compared the original bytes with the earlier version, where there was one. When a file explicitly described an OpenAPI 3 interface under another name, we used a recognized filename and kept the original extension and folder. A file can be a test case or a generated example. Its contents alone cannot show whether a service is in use.

We considered SQL counts only when the count went up and the first matching statement changed. We also tried 46 pairs of existing database declarations with the same queries and schema text under the runner’s layout. One pair could not be matched. The remaining 45 supplied no new findings for missing indexes, overlapping indexes or undocumented personal fields.

The sampling rule excluded repeated keys within a project and check, with at most 60 ratings per check. We selected the original sample first, then targeted changes and then document comparisons. We fixed the cases before either reader saw them. The final sample includes six warnings from the main draw, 121 from the targeted changes and 53 from individual documents. Those 180 warnings fell short of 200 on their own. The remaining 20 findings were drops in the reported API level, with no warning attached. They came from three changes in three projects. **Eighteen of the 20 came from a single change.** We report them separately and draw no conclusion about how common they are.

The separate owner review of 30 findings remains open. None of the grades changed a confidence level.

## Findings from real changes

Two readers judged each finding independently in different random orders. Each saw the actual result, nearby source and an excerpt of the change. A third reader resolved disagreements without seeing the earlier grades. Agreement and Cohen’s κ describe the first two readers. The ranges are 95% Wilson intervals. A dash means there was no denominator or κ was undefined.

The original sample used a fixed random order. The other samples deliberately favored changes to interface and SQL files. The lower API levels are measurements without a warning. A decrease alone says nothing about whether an edit is a mistake. They cannot establish how often a warning occurs across projects. Findings in one project may be related. Only the original sample contributes to the rates on changes below.

| Sample | Check | Rated | Useful | Unhelpful | Wrong | Disagreed | κ |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Original sample | breaking-contract | 2 | 2 (34.2–100.0%) | 0 (0.0–65.8%) | 0 (0.0–65.8%) | 0 | — |
| Original sample | rest-design-rules | 4 | 0 (0.0–49.0%) | 4 (51.0–100.0%) | 0 (0.0–49.0%) | 0 | — |
| Targeted changes | breaking-contract | 58 | 38 (52.7–76.4%) | 19 (22.1–45.6%) | 1 (0.3–9.1%) | 21 | 0.11 |
| Targeted changes | rest-design-rules | 56 | 2 (1.0–12.1%) | 54 (87.9–99.0%) | 0 (0.0–6.4%) | 2 | 0.00 |
| Targeted changes | sql-smells | 7 | 1 (2.6–51.3%) | 5 (35.9–91.8%) | 1 (2.6–51.3%) | 0 | 1.00 |
| Individual documents | sql-smells | 53 | 0 (0.0–6.8%) | 48 (79.7–95.9%) | 5 (4.1–20.3%) | 0 | 1.00 |
| Lower API levels | richardson-level | 20 | 0 (0.0–16.1%) | 20 (83.9–100.0%) | 0 (0.0–16.1%) | 1 | 0.00 |

Each row counts a change once if the runner marked any finding as worse. The two right columns give the number over answered changes and over all attempts, with 95% Wilson intervals. A change with no recorded repair can still contain a mistake.

## Main sample

| Check | Answered | Unknown | Inapplicable | Unread | Of answers | Of attempts |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| availability-bound | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| blocking-migration | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| bounded-exhaustive | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| breaking-contract | 384 | 3340 | 1258 | 18 | 1/384 (0.0–1.5%) | 1/5000 (0.0–0.1%) |
| code-spec-drift | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| consumer-bad-delivery | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| contract-violations | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| coordination-need | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| entries-with-signals | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| every-failure-point | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| filter-without-index | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| full-small-domain | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| leaks-at-test-end | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| message-schema-compatibility | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| personal-columns-without-purpose | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| redundant-index | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| rest-design-rules | 103 | 3422 | 1457 | 18 | 2/103 (0.5–6.8%) | 2/5000 (0.0–0.1%) |
| retry-amplification | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| richardson-level | 103 | 4879 | 0 | 18 | 0/103 (0.0–3.6%) | 0/5000 (0.0–0.1%) |
| service-coupling-indices | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| service-cycles-foreign-tables | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| single-points-of-failure | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| sql-smells | 321 | 446 | 4215 | 18 | 0/321 (0.0–1.2%) | 0/5000 (0.0–0.1%) |
| stale-fakes | 0 | 3052 | 1930 | 18 | — | 0/5000 (0.0–0.1%) |
| time-budget-inversion | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| unreadable-old-data | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| visible-hidden-gap | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |
| worst-case-bill | 0 | 4982 | 0 | 18 | — | 0/5000 (0.0–0.1%) |

## Comparison sample

| Check | Answered | Unknown | Inapplicable | Unread | Of answers | Of attempts |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| availability-bound | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| blocking-migration | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| bounded-exhaustive | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| breaking-contract | 29 | 190 | 100 | 1 | 1/29 (0.6–17.2%) | 1/320 (0.1–1.7%) |
| code-spec-drift | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| consumer-bad-delivery | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| contract-violations | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| coordination-need | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| entries-with-signals | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| every-failure-point | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| filter-without-index | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| full-small-domain | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| leaks-at-test-end | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| message-schema-compatibility | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| personal-columns-without-purpose | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| redundant-index | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| rest-design-rules | 4 | 194 | 121 | 1 | 0/4 (0.0–49.0%) | 0/320 (0.0–1.2%) |
| retry-amplification | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| richardson-level | 4 | 315 | 0 | 1 | 0/4 (0.0–49.0%) | 0/320 (0.0–1.2%) |
| service-coupling-indices | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| service-cycles-foreign-tables | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| single-points-of-failure | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| sql-smells | 22 | 26 | 271 | 1 | 0/22 (0.0–14.9%) | 0/320 (0.0–1.2%) |
| stale-fakes | 0 | 181 | 138 | 1 | — | 0/320 (0.0–1.2%) |
| time-budget-inversion | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| unreadable-old-data | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| visible-hidden-gap | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |
| worst-case-bill | 0 | 319 | 0 | 1 | — | 0/320 (0.0–1.2%) |

## How long does ordinary verification take?

We compared `harness verify` in 0.10.0 and 0.11.0 using release builds for Apple silicon and Linux ARM64. Each program ran on the same eight signed Git trees. The edits cover a clean checkout, a source change, a document, a move, a broad change, a file inventory, 512 table declarations and 24 service declarations. A cold run starts in a fresh clone. A warm run reuses a prepared checkout. We did not clear the operating system’s caches.

The first candidate preceded the SQL and field presence corrections. In ten alternating pairs, seven of sixteen median times went up on each platform. The largest increases were 6.96 ms on the Mac and 8.45 ms on Linux. Only a cold file move on Linux had a paired interval wholly above equal time (1.0148–1.0492). We kept these observations separate from the corrected version.

We also compared diagnostic copies before the final message and SQL corrections. The same files, bytes and tokens were read. Lexer steps, tree steps, name insertions and searches, selected checks and work counts matched. The number of probes into a randomized name table varied. Those diagnostic runs did not supply elapsed times. The later corrections run inside checks selected explicitly.

For the corrected version we used the hosted Linux build and a local Apple silicon release build of the same source with Rust 1.100.0. GitHub had yet to assign an Apple worker. The hosted Apple comparison will be reported separately in the [release notes](https://github.com/malivix/agent-harness-template/releases/tag/v0.11.0). We ran two sets of ten alternating pairs per edit and state. Each row gives the two medians in milliseconds and the median of the twenty paired ratios. The interval for that ratio uses the sixth and fifteenth ordered values. A ratio above one means the new command took longer. Intervals describe individual comparisons and do not rule out small differences. The same steps ran in both versions.

On Linux seven medians were higher, by at most 3.87 ms. The largest increase was for a repeated document edit. Its paired ratio went from 1.068 in the first round to 0.948 in the second. The move on a fresh checkout was within 0.01 ms of the older median. All intervals except one included equal time. The exception was a faster fresh run on the database example. The Git start counts matched for every input.

On the Mac ten medians were higher. The largest increase was 8.80 ms on the repeated broad edit. In the first ten pairs that edit took 13.03 ms longer at the median and its interval lay above equal time. Over all twenty pairs its interval included equal time, as did each of the others. The median for the measures step on that edit was unchanged. Time outside the runner’s own measurement grew by 6.04 ms at the median. These separate medians need not add up. The two programs started Git equally often on every input. Small slowdowns remain possible.

### Linux ARM64

| Edit | State | 0.10.0 ms | 0.11.0 ms | Median ratio | Interval |
| --- | --- | ---: | ---: | ---: | --- |
| clean | warm | 59.27 | 58.04 | 0.9905 | 0.9608–1.0069 |
| clean | cold | 77.51 | 76.85 | 0.9966 | 0.9505–1.0105 |
| source | warm | 62.85 | 64.39 | 1.0194 | 0.9916–1.0607 |
| source | cold | 88.65 | 87.75 | 0.9939 | 0.9667–1.0204 |
| document | warm | 61.33 | 65.20 | 1.0080 | 0.9480–1.0945 |
| document | cold | 83.61 | 85.05 | 0.9898 | 0.9809–1.0385 |
| move | warm | 61.08 | 62.94 | 1.0258 | 0.9852–1.0398 |
| move | cold | 87.23 | 87.24 | 1.0106 | 0.9669–1.0461 |
| broad | warm | 466.02 | 468.01 | 1.0036 | 0.9986–1.0286 |
| broad | cold | 485.94 | 486.61 | 0.9965 | 0.9737–1.0154 |
| inventory | warm | 74.79 | 72.44 | 0.9745 | 0.9417–1.0078 |
| inventory | cold | 100.64 | 99.85 | 1.0002 | 0.9920–1.0187 |
| schema | warm | 61.51 | 61.32 | 0.9946 | 0.9735–1.0087 |
| schema | cold | 88.17 | 85.64 | 0.9785 | 0.9505–0.9966 |
| services | warm | 61.13 | 60.89 | 1.0117 | 0.9836–1.0325 |
| services | cold | 85.92 | 85.35 | 0.9773 | 0.9273–1.0183 |

### Apple silicon

| Edit | State | 0.10.0 ms | 0.11.0 ms | Median ratio | Interval |
| --- | --- | ---: | ---: | ---: | --- |
| clean | warm | 155.54 | 155.59 | 1.0050 | 0.9955–1.0142 |
| clean | cold | 242.78 | 245.62 | 1.0238 | 0.9625–1.0623 |
| source | warm | 187.32 | 187.62 | 1.0048 | 0.9867–1.0118 |
| source | cold | 284.29 | 284.95 | 0.9980 | 0.9535–1.0285 |
| document | warm | 188.40 | 186.30 | 0.9980 | 0.9834–1.0105 |
| document | cold | 280.27 | 286.88 | 1.0164 | 0.9743–1.0604 |
| move | warm | 187.94 | 187.09 | 0.9957 | 0.9898–1.0143 |
| move | cold | 281.81 | 280.92 | 1.0006 | 0.9602–1.0290 |
| broad | warm | 538.02 | 546.82 | 1.0084 | 0.9994–1.0175 |
| broad | cold | 632.34 | 637.25 | 1.0078 | 0.9932–1.0151 |
| inventory | warm | 191.94 | 192.20 | 0.9983 | 0.9891–1.0202 |
| inventory | cold | 292.01 | 289.39 | 0.9757 | 0.9627–1.0261 |
| schema | warm | 183.85 | 183.46 | 1.0034 | 0.9893–1.0158 |
| schema | cold | 276.77 | 283.46 | 1.0171 | 0.9976–1.0440 |
| services | warm | 181.66 | 181.57 | 0.9999 | 0.9885–1.0060 |
| services | cold | 274.77 | 278.52 | 1.0168 | 0.9871–1.0408 |
