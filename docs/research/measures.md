# Measures: what tells a good change from a bad one

Status: **Proposed**
Owner: the owner
Date: 2026-12-25
Recheck: 2027-03-25

Measures worth knowing, built or not. A project gets only the rows that a step computes, in [quality-measures.md](../../packs/standards/docs/quality-measures.md). The [full list](measures-full.md) has every known measure with formula, cost and level. Each use and each limit without a source is our own choice, **Proposed**.

## What decides

- Each check says pass, fail or unknown. Unknown is no pass.
- A change is ready when no required check failed, none is unknown and each question is answered.
- There is no total score: a good part would hide a bad one. No number we tried ranks good and bad changes well enough (67, 69, 71).
- A pass means "these named faults are absent", not "this change is good". Most repaired faults had never worked before, so no comparison with the old code shows them (72).

A new check starts as a report and must catch a planted fault. It may *ask* if at most 10 % of its findings are useless, the limit of [Google](https://6826.csail.mit.edu/2020/papers/google-analysis-cacm.pdf) for comments in code review. It may *stop* a change only with no known false alarm on good changes: Google wants none from a check that blocks.

**Use**: *stops* the change; *no worse* than the merge base; *ask* the reviewer; *report*. **When**: *verify* is the local run of at most 60 s, *CI* runs on each pull request, *schedule* is nightly or weekly.

**Today**: what the runner does now. *View* means the list of what got worse at the end of a plain local `harness verify` in which no step failed. QM-n is the ID of a check in quality-measures.md. **Evidence**: a number in brackets, such as (73), is the row with that number in the [findings](findings.md). AUC says how well a value ranks bad above good: 0.5 is chance, 1 is perfect.

## Build order, by effect

1. Start fewer programs in the tests (75, 82). It makes room for the rest. Leaving out tests is dropped (75).
2. Print "read n of N" for each check, and plant one fault for each.
3. Show the short list of what a change made worse (77). It never stops a change.
4. Fixes: a test that fails without the fix.
5. Contracts, queries, migrations and time limits, with existing tools.
6. Reviewer findings with a concrete input. They ask and never stop. One plain question beside the reviewer adds almost nothing (80).
7. Small faults planted in changed lines, in CI (68).
8. Faults injected into services (70).

Stop when a step brings nothing. One shared engine for file measures works, but waits for a first check that needs it (81).

## Trust in the checks

| Measure | Question | How to measure | Today | When | Use | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| Checks that really ran | Did it read everything? | unknown if files read < files expected | partly: QM-100 only sees zero | verify | stops | A check that read almost nothing [passed for two weeks](https://arxiv.org/abs/2609.30307) |
| Planted fault per check | Would it notice its fault? | caught / planted ≥ 1 | partly: tests of the runner | CI | stops | Of ten faults [five survived](https://arxiv.org/abs/2610.02928) |
| Missed by the fast check | What does the short run let through? | full check fails after a fast pass / fast passes, with interval | no | CI | report | No numbers yet; leaving out tests gave one known false pass (75) |
| Judges left alone | Did the change edit its own checks? | protected files changed | yes: QM-108 | CI | report | An agent [faked logs](https://sakana.ai/dgm/) |
| False stops | How often is good work stopped? | wrong stops / good changes | no | schedule | report | 40 checks, each wrong in 1 %, stop 33 % (arithmetic) |
| Reused passes | Is an old pass still true? | steps that pass from the cache and fail when run / steps tried | partly: reuse compares all files | verify | report | 47 of 158 attempts to trick it still work (62) |

## Tests

| Measure | Question | How to measure | Today | When | Use | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| Tests pass | Does it work as tested? | failures, no retries = 0 | yes: QM-38 | verify | stops | Basis of the rest |
| Reached tests first | Which tests can this change break? | recorded map test → functions and files; whole file when no function body changed | partly: changed Rust crates; the finer choice is dropped | verify | none | Kept 173 of 175 faults (73), but 88 to 100 % of the test time stayed on a real branch (75) |
| Weakened tests | Did a test get easier? | assertions or tests gone or changed, new skips | yes: QM-40 | verify | report | GPT-5 [cheated in 54 %](https://arxiv.org/abs/2510.20270) of one impossible set; (64) |
| Fix has a proof | Does a new test fail without the fix? | tests failing on old and passing on new code ≥ 1; none failing on new | no; a prototype is dropped (74). View: names a fix without any test | CI | report, `fix` only | Rule from [SWT-Bench](https://arxiv.org/abs/2406.12952); fix without a test: 5 of 12 useful (77) |
| Tests that check nothing | Can this test fail? | new tests without an assertion = 0 | no; tried, not kept (77) | verify | report | 80.2 % of agent test patches had [weak or no checks](https://arxiv.org/abs/2606.18168) |
| Unnoticed small faults | What could break unseen? | planted faults in changed lines that all reaching tests pass; at most 10 | no | CI | ask | 70 % of 1,502 bugs had [such a fault](https://arxiv.org/abs/2103.07189); (68); a close form: 27 of 80 useful (76) |
| Changed lines never run | Which new code has no test? | changed lines not run | Rust: QM-52 | CI | report | No signal as an alarm (72) |
| Changed behavior | What answers differently? | same inputs on old and new code, repeated | no | CI | ask | 16 of 37 faults, 1 of 13 in real commits (72) |
| Unstable tests | Fault or chance? | fails on head, passes on rerun, same failure on base | no | CI | no worse | Filters for unstable tests [hid 76.2 %](https://arxiv.org/abs/2302.10594) of real failures |
| Generated inputs | Does a stated rule always hold? | counterexamples = 0; new crashes = 0 | no | CI | stops, where declared | Type-driven inputs alone: no signal (72) |
| Races and leaks | Is shared state safe? | detector findings, new = 0 | Go: QM-38 (`go-race`) | CI | stops | About 260 leaks a year [kept out](https://arxiv.org/abs/2312.12002) |
| Tests from the task alone | Is the request met? | a tester who never saw the code | no | CI | report | Found what reviews missed (59) |

## Code quality

| Measure | Question | How to measure | Today | When | Use | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| Types and trusted lints | New known mistakes? | findings of chosen rules = 0 | yes: QM-05 | verify | stops | Fix rate 0 % as a list, [70 % on the change](https://6826.csail.mit.edu/2020/papers/facebook-infer-cacm.pdf) |
| New silences | Is a warning hidden? | new suppressions without a reason, type escapes | Rust: QM-05; view: suppressions of all rules, and type escapes in TypeScript and Python (comments only in Python) | verify | report | Half of the suppressions in 46 Python projects [had no effect](https://people.ece.ubc.ca/mjulia/publications/Suppressed_Static_Analysis_Warnings_FSE2025.pdf); few new type escapes were useful (77) |
| Cleared warnings | Is the fault gone, or only the warning? | warnings gone without a test that fails on the old code | no | CI | ask | Agents [kept the bug](https://arxiv.org/abs/2612.02421) in 22.5 to 75 % of planted traps |
| Swallowed errors | Does a failure stay visible? | new handlers that drop the error | Rust: QM-05; Python: QM-05, plain case, if the project configures Ruff; Go: QM-05 (`go-lint`, full run), if the project is new or configures it, but not `_ = f()` | verify | no worse | Bad handling caused [92 % of 48 catastrophic failures](https://www.usenix.org/system/files/conference/osdi14/osdi14-paper-yuan.pdf) |
| Repair by removal | Was the feature deleted to pass? | reachable names gone, not moved | no; tried, not kept (77) | verify | ask | [44 of 125 runs](https://arxiv.org/abs/2611.29162) |
| Branches per function | Did a tangled function grow? | 1 + decisions, passed-on errors left out; > 10 and more than before | no; tried, not kept (77) | verify | report | With errors counted it punishes good handling (69) |
| Function length, nesting, arguments | Is it easy to read? | 80 lines, depth 5, 5 arguments | Rust: QM-10 to QM-12 | verify | stops | Convention; no signal as a level (67) |
| Format | Is the diff only about the change? | formatter differences = 0 | yes: QM-01 | verify | stops | Convention |

## Architecture

| Measure | Question | How to measure | Today | When | Use | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| New cycles | Do parts now need each other? | new links inside a cycle = 0 | no; tried, not kept (77) | verify | no worse | Found the planted cycle, no false alarm (69) |
| Forbidden links | Is a layer rule broken? | new paths that the [declared rules](https://import-linter.readthedocs.io/en/stable/contract_types/) forbid = 0 | no | verify | stops, where declared | Follows from the rule |
| Unsafe code in its place | Is risky code contained? | `unsafe` outside marked crates = 0 | Rust: QM-33 | verify | stops | Follows from the rule |
| Files to check first | Where do slow checks pay? | recent commits / size, half-life 180 days | no | schedule | report | 32.5 % of repairs in 20 % of lines (67) |

## Naming

| Measure | Question | How to measure | Today | When | Use | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| Name tells the behavior | Would a caller guess right? | yes or no, with the line | no | CI | ask | No measure saw a vague name (69) |
| One word per concept | Is this a second name? | the other name, with its place | no | CI | ask | Judgment |
| Unit in the name | Seconds or milliseconds? | new bare duration numbers | no | verify | report | Own pilot, one reader |

## Structure and abstraction

| Measure | Question | How to measure | Today | When | Use | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| New copy | Does this code exist? | equal blocks of 60 tokens and 5 lines | yes: QM-22 | verify | report | (34); on branches 5 of 17 useful (77); 107 faults in [inconsistent copies](https://www.cqse.eu/fileadmin/content/news/publications/2009-do-code-clones-matter.pdf) |
| Function written again | Is there a helper? | reviewer searches for each new function | partly: reviewer text | CI | ask | Copies in [13.8 % of chains, later 50.8 %](https://arxiv.org/abs/2609.35357) |
| Needless layer | What does it hide? | yes or no, with the line | no | CI | ask | Checks fired only by accident (69) |
| Many flags | Is this several functions? | more than one bool argument | Rust: QM-11 | verify | stops | Convention |
| Old path removed | Do both versions remain? | yes or no, with the place | no | CI | ask | Judgment |

## Patterns and data structures

| Measure | Question | How to measure | Today | When | Use | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| Hidden state | Do two uses disturb each other? | run two at once | no | CI | ask | Every static check was silent (69) |
| Impossible states | Can the type hold nonsense? | yes or no, with an example value | no | CI | ask | Judgment |
| Banned types and calls | Is a known trap used? | list hits = 0 | Rust: QM-05 | verify | stops | Convention |
| Wrong collection | Does lookup slow with size? | growth of work, below | no | CI | no worse | List for set: exponent 1.06 → 2.00 (69) |

## Performance

| Measure | Question | How to measure | Today | When | Use | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| Growth of work | Does work outgrow the data? | log2(count(2n) / count(n)), at most base + 0.25 | no | CI | no worse | Found by count, not by time (69, 70) |
| Queries per item | One query for each row? | (queries(n2) − queries(n1)) / (n2 − n1) | no | CI | no worse | (70); [GitLab](https://docs.gitlab.com/development/database/query_recorder/) |
| Paired time | Slower than noise? | mean of ln(new / old) with interval | no | schedule | report | [Paired error](https://arxiv.org/abs/2411.00640) |
| Wait for the check | How long until the answer? | median and slowest step | yes: QM-103 | verify | report | Target 60 s, owner; 44 to 49 s here on one Mac (82) |

## Services

One declared file names services, table owners, outside calls and critical actions. Except "Real users", each row was tried only on one small system (70).

| Measure | Question | How to measure | Today | When | Use | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| Broken contract | Does an old client break? | [certain breaks](https://github.com/oasdiff/oasdiff/blob/main/docs/BREAKING-CHANGES.md) = 0 | no | verify | stops | (70) |
| Real answers fit | Does it answer as promised? | mismatches = 0; success after failure = 0 | no | CI | stops | (70) |
| Time limits | Can a call wait forever? | new calls without a limit = 0 | no | verify | no worse | (70) |
| Failing dependency | What if it is down, slow or wrong? | tested pairs of link and fault / all | no | CI | no worse on changed links | [Method](https://people.eecs.berkeley.edu/~rohanpadhye/files/filibuster-socc21.pdf); (70) |
| Helper became critical | Does an optional service now stop us? | new failing pairs = 0 | no | CI | no worse | [4,155 at Uber](https://arxiv.org/abs/2603.07345) |
| Retry growth | How many calls hit a dead service? | counted attempts / requests | no | CI | no worse | Google: [3 attempts, 10 % retries](https://sre.google/sre-book/handling-overload/) |
| Repeated messages | Same result twice or late? | end states that differ = 0 | no | CI | stops | Keys cut duplicates [from 28 to 4 %](https://arxiv.org/abs/2609.29095) |
| Links | Are links seen that nobody declared? | seen − declared = 0 | no | CI | no worse | Traces found what code reading missed (70) |
| Real users | Is the release worse? | error share / allowed share; alarm at 14.4 in 1 h | no | schedule | report | [Google](https://sre.google/workbook/alerting-on-slos/); needs production data |

## Databases

| Measure | Question | How to measure | Today | When | Use | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| Queries fit | Does every query run? | queries that fail to prepare = 0; list unread ones | no | verify | stops | (70) |
| Old code, new schema | Does the running release survive? | old tests and old queries on the new schema | no | CI | stops | (70); GitLab drops a column over [three releases](https://docs.gitlab.com/development/database/avoiding_downtime_in_migrations/) |
| Blocking migration | Is a big table locked? | [listed statements](https://squawkhq.com/docs/rules) on old tables | no | verify | report | [PostgreSQL](https://www.postgresql.org/docs/current/sql-altertable.html); not tried |
| Rules under parallel calls | Is stock ever below 0? | rounds that break the rule = 0; a planted race is found | no | CI | stops | [22 attacks in 12 shops](http://www.bailis.org/papers/acidrain-sigmod2017.pdf) |
| Rule across services | Does paid equal ordered? | declared sum holds after failures | no | CI | ask | Only check that saw a wrong unit (70) |

## Configuration

| Measure | Question | How to measure | Today | When | Use | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| Real values tested | Was the deployed value tried? | changed settings that a test reads with the deployed value / changed settings; for secrets only presence and form | no | CI | ask | Such tests [found 62 of 64](https://www.usenix.org/system/files/osdi20-sun.pdf) real failures caused by a setting; not tried here |
| Checked at start | Does a wrong setting fail at once? | new settings not checked at start = 0 | no | verify | ask | Late errors were [75 % of the severe ones](https://www.usenix.org/system/files/conference/osdi16/osdi16-xu.pdf) at one company; not tried here |
| Unknown setting | Is a setting read that nobody declares? | read − declared = 0 | no | verify | no worse | Follows from the rule |

## Security

| Measure | Question | How to measure | Today | When | Use | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| New secrets | Is a key in the change? | known forms = 0 | yes: QM-214 | verify | stops | Exact forms |
| Access decision | Who may call this? | new routes without a rule = 0 | no | verify | stops | [OWASP](https://api-security.owasp.org/editions/2023/en/0x11-t10) |
| Wrong user refused | Was that shown? | tested pairs of action and wrong user / all | no | CI | no worse on changed actions | Two scanners [found 0 of 30](https://arxiv.org/abs/2610.00977) |
| Dangerous calls | Is input run as code? | 14 chosen rules | Python: QM-05.security | verify | report | 10 of 10 planted ([R-388](../rulings.md)) |
| Known holes | Is a dependency vulnerable? | advisories | yes: QM-64 | CI | report | Old ones must not stop new work |
| Dependency rules | License and source allowed? | findings = 0 | Rust: QM-61 | CI | stops | Policy |
| New package age | Is it too new to trust? | exists, locked, ≥ 7 days | no; the rule is text (QM-63) | verify | report | [8 of 10 attacks](https://blog.yossarian.net/2025/11/21/We-should-all-be-using-dependency-cooldowns) lasted under a week; tiny sample |

## Process and review

| Measure | Question | How to measure | Today | When | Use | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| Independent review | What did checks miss? | fresh reader; each finding with input and wrong result | partly: skill `review-change` | CI | ask | 68 % caught, 32 % false (74); a second look at its own model's work repaired 0 or 1 of 24 (78) |
| Reviewer quality | How often is it wrong? | caught / faults; false / good changes | no | schedule | report | (23, 61) |
| Repaired changes | Did it need a fix soon? | changes repaired within 3 days / all | yes: `harness stats` | schedule | report | From 5 to 4 % needs about 6,700 changes per period (arithmetic) |
| Owner effort | How much attention? | typed messages and tokens per change | yes: `harness stats` | schedule | report | Trend only |
| Commit form | Can history be read? | header and trailers | yes: QM-91 | verify | stops | Feeds repaired changes |
| Agent text | Is it short and current? | 100 lines; generated files equal | yes: QM-96 | verify | stops | Long lists are [obeyed less](https://arxiv.org/html/2607.19257) |
| Dead links | Does each path exist? | missing targets = 0 | yes: QM-82 | verify | stops | No effect on work (30) |

## Rejected

| Measure | Reason |
| --- | --- |
| One total score, health grade, debt in minutes | Plain line count [equals Code Health](https://arxiv.org/abs/2408.10754) (AUC 0.95 each). Ours rose from 28.5 to 94 by padding (69) |
| Share of fulfilled requirements as a score | Decides nothing, and the author of the change writes the list |
| Complexity, copied share, fan-in or cycles per file | Nothing beyond size and history (67) |
| Size, spread, copies or complexity of a change as a verdict | They mostly show which agent wrote it (71) |
| Learned risk of a change | Mostly size and history; limits do not carry over (67, 71) |
| Coverage or planted-fault share as a goal | Informs only [when the code is right](https://arxiv.org/abs/2607.22880); no signal per change (68, 72) |
| Replayed objections of a model as a verdict | 36 % false alarms against a limit of 10 % (74) |
| Running only the tests that a change reaches | 88 to 100 % of the test time stayed on a real branch, and one known false pass (75) |
| A list of all outcomes as proof that each path is clear | Named 3 of 47 forgotten cases (76) |
| Quick file measures as a verdict | 14 of 51 findings useful, 14 wrong (77) |
| Automatic second look by the same strong model | Repaired 0 or 1 of 24 (78) |
| List of the choices that a task leaves open | Named 8 or 9 of 17, and about half of the items were not worth reading (79) |
| Changed behavior as a verdict | 1 of 13 real faulty commits; one trivial test switches it off (72) |
| Agreement with other agents' solutions | Useful signal, but needs extra full runs (71) |
| Marks from 1 to 10, votes of several judges | Four judges were [no better than one](https://arxiv.org/abs/2511.16708): fewer faults caught (72.7 against 85.1 %) and fewer false alarms (14.4 against 20.9 %) |
| Tests chosen by name | Missed 12 of 24 (68) |
| Name length, word lists, comment density | No evidence, easy to satisfy |
| CVSS × EPSS | [No meaning](https://www.first.org/epss/faq) |
| One limit in seconds, "5 equal queries" | Noise; false alarm on good code (70) |
| Commits, pull requests, lines, felt speed | Activity is nearly free for agents |

## IDs

Never reuse QM-01 to QM-214; only 115 to 129 and 187 are free. Look up a reserved ID before you build its check: `git show e7c015d:docs/research/planned-measures.md`. The owner approved as gates, each at its trigger: QM-01 to QM-08, QM-10, QM-11, QM-13, QM-14, QM-29, QM-33, QM-37, QM-38, QM-49, QM-57, QM-58, QM-61, QM-64, QM-66, QM-80 to QM-82, QM-91 (header), QM-96 to QM-98.
