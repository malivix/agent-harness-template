# Measure engine: experiments

Status: **Proposed** (agent)
Owner: the owner
Date: 2026-12-26

These experiments decide what of the [measure engine](../measure-engine.md) is kept. **Every rule is fixed here before any run.** A rule changes only through a new version of this page, before the run that it concerns. [How to measure](how-to-measure.md) holds the general method and the known faults of the rig.

## Terms

- **Good change**: merged, not reverted, and not repaired in the same lines within 90 days.
- **Judges**: two agents that know neither the author nor the arm. They mark a finding useful, true but useless, or wrong. A third agent decides ties. The owner marks 30 findings as a check. If he agrees with fewer than 24, the marks of that run do not count.
- **Form**: one way to write a fault or a look-alike. One form placed in many files is still one form.
- **Clean run**: a run on a version without a planted fault.
- Costs are estimates. Money is for models only. All data comes from public projects or is synthetic.

## How a row earns its level

Each row has one path, fixed before it is written. A row whose path cannot be walked is weak now, not later.

**One exception**, written down on 2026-12-27: a row that replaces an older check keeps the level of that check without a trial. What the older check did not cover is weak until its trial. So Go has a row of its own for the package `unsafe`, and each row that a new report adapter feeds is weak. The [design](../measure-engine.md#6-the-contract-of-a-measure) lists the checks that keep a level above weak. In the first two X4 trials no other row rose above weak. See the later results for [unfinished changes](unfinished-changes.md), [release checks](release-checks.md), [interfaces and data](parts-fit.md) and [paths and values](paths-and-values.md).

| Path | Rows | Weak | Medium | Strong |
| --- | --- | --- | --- | --- |
| smoke | 223 | 3 fault forms found and 3 look-alikes silent, in each language that the row names | - | - |
| planted: an exact rule, or a formula on a record or report | 64 | as smoke | 10 fault forms and 20 look-alike forms by another author, in foreign code: all found, 0 false | 30 and 60 forms: all found, 0 false; 0 wrong on 320 good changes |
| judged: a rule of thumb on source code | 42 | as smoke | 20 judged findings: at least half useful, at most 2 wrong | 60 judged findings, 0 wrong, and the row speaks on at most 5 % of good changes |
| rig: the row starts something | 60 | as smoke | 5 different faults, each found in 5 of 5 runs, and 20 clean runs without a finding | 10 faults in two systems, and 60 clean runs over at least 12 good variants |

The interval stands beside the level. With 95 % confidence, on one side:

| Seen | Means |
| --- | --- |
| 10 of 10 found | at least 74 % |
| 30 of 30 found | at least 90 % |
| 0 false of 20 | at most 14 % |
| 0 false of 60 | at most 4.9 % |
| 0 false of 320 | at most 0.9 % |

A strong row stops a change only after the owner says so for that row.

## The experiments

| # | Question | Arms and sample | Main number | Rule | Cost |
| --- | --- | --- | --- | --- | --- |
| X1 | Is the engine right and fast? | engine against real parsers (Python `ast`, `go/parser`, the TypeScript compiler, `syn`); 12 public projects, 3 per language, 50 k to 5 M lines; also a hosted Linux and Windows worker with a cold cache | differing functions per 10,000; time and memory against the budget | at most 1 per 10,000 in each language, no gap without a reason, limits held in 11 of 12. Else the tree rows of that language say unknown | 4 machine hours |
| X2 | Do stored records of source files pay? | none; key SHA-256; key BLAKE3; key Git object ID with changed files hashed. 4 projects of 0.1 to 5 M lines; 1, 10 and 100 files edited; 30 pairs | median time of the engine step | build it only if an arm saves 0.3 s at 1 M **and** 1 s at 5 M lines, with 0 wrong answers in 2,000 edits and 500 rounds of three runs at once. Else the idea is closed | 5 machine hours |
| X3 | How true are links without types? | per language 2,000 *certain* and 1,000 other links of the 12 projects, against the compiler's index | share of right *certain* links; true target outside certain and doubtful | at least 99 % right, and at most 1 % outside. Else every row on that link stays weak in that language | 6 machine hours |
| X4 | How often is a row wrong or useless on real changes? | rows with the path `judged`. The engine runs over up to 5,000 merged changes of 40 public projects; per row at most 60 random findings are judged. Apart from that 320 good changes for all rows of `verify` | wrong and useless share per row, with its interval | 20 judged, half useful, at most 2 wrong: medium. 60 judged, 0 wrong, speaks on at most 5 % of the 320: strong. Fewer findings: weak | 10 machine hours, $250 |
| X5 | What do we say that a free tool does not? | **before** a package is written: the tools of the last table on 20 changes per language with planted and real faults | faults of the row that the tool already names; its time | the tool names at least 80 % in time: read it through `tool_reports`, and write only the comparison with the merge base. Else own code | 6 machine hours, $60 |
| X6 | Does a row find its fault in code its author never saw? | another agent writes the fault forms and look-alike forms from the row text, a program places them in public projects. 3 and 3 for weak rows, 10 and 20 for medium, 30 and 60 for strong ones | forms found; false | all found and 0 false for the level. One miss or false finding goes back to the author once, with new forms. A second one: one level lower; a weak row is off | $400 |
| X7 | Own mutation or an existing tool? | 24 merged changes, 6 per language: own switch build against cargo-mutants, mutmut, StrykerJS, Gremlins; same functions, 10 min each | real test gaps per processor minute | own only if it names at least 90 % of the tool's real gaps in at most half the time. Else an adapter for the tool | 12 machine hours, $80 |
| X8a, X8b | Do the rigs find planted faults? | synthetic system with 6 services, PostgreSQL and a queue (a), and with web pages (b). For each row at least 3 faults of different kinds, 5 for medium, 10 for strong; one agent writes them, another runs the rigs, 5 times each; 12 good variants | per row: faults found in 5 of 5 runs; false | each fault of the row in 5 of 5, and 0 false. Below that the row is off. No total over the rig. A rule changed after a miss needs new faults | 24 machine hours, $300 |
| X9 | Does the speed guard flake? | 1,000 runs, half under full load; 6 planted slow spots, one of them nested templates | false stops; found | 0, and 6 of 6. Else the guard only reports | 1 machine hour |
| X10 | Does the store hold elsewhere? | macOS, Linux, Windows, a network folder, a full disk; 2,000 kills each; a virtual machine switched off 50 times; two runner versions in turn; emptying during a merge | wrong answers; tables of another version lost | 0 and 0, else the store is off on that system | 6 machine hours |
| X11 | Does stored history pay? | `git log` against the store, kinds 1 and 2 apart; 6 projects with 1,000 to 100,000 commits, 20 pairs | median time | a kind stays if it saves at least 100 ms at 1,000 commits. Else it is deleted | 2 machine hours |
| X12 | Are proofs and fuzzing not empty? | 12 small functions with a known fault and their repaired form, per tool | fault found; repaired form closed; empty passes noticed | 10 of 12, 12 of 12, all. Else that tool stays weak | 5 machine hours |
| X13 | Do the weak values say more than size? | size alone against size and all weak file values together; 15 projects, whole projects held out. **One** main comparison | gain in AUC for later repairs | at least 0.01 with a 95 % interval above 0. Else the static values leave the default profile and stay in `profile.json`. Single values are looked at only after a yes, with Holm's correction. A no is expected | 4 machine hours |
| X14 | Do unknown and stored answers stay honest? | 150 probes by an agent that knows only the promises: base unread, hidden edits, two merge bases, false rows, lying adapters | false passes; "new" that was old | 0 and 0. Each one is repaired before a release | $60 each time |
| X15 | Does the profile help an agent? | real tasks in pairs, with and without view and profile, order alternates. A pilot of 8 pairs sets the number, between 24 and 80 | faults that a blind reviewer finds in the final change; tokens | at least 25 % fewer faults, the 95 % interval of the difference excludes 0, at most 10 % more tokens. **Else, also when the pilot asks for more than 80 pairs: agents are not told of the profile, and the owner is asked before wave 5 starts** | $300 to $700 |
| X16 | Which trend limit is quiet? | 200 past commits of each of 8 projects, all trend rows that Git can compute; four rules: median and spread with a smallest step, size of the last step against past steps, a slope over 20 values, no mark; plus made steps of 1, 2 and 3 times the usual spread | ordinary commits marked; made steps found | at most 5 % marked in each project, and a step of 3 times found in 90 %. The simplest rule that holds wins, per row. None: the row shows its value for ever | 3 machine hours |
| X17 | Does each remaining adapter see its own fault? | `outside_lists`, `builds`, `bench`, `runtime_checkers`, `coverage`, `overlay`, `counted_copy`, `data_rows`, `operations`: the faults of X8 per row, and an adapter that lies in 10 ways | per row as X8; lies accepted | as X8, and 0 lies accepted | 12 machine hours, $150 |
| X18 | Is an answer of the reviewer to a question useful? | 60 real changes where a question has evidence | useful answers per question, two judges | a question stays if at least 1 in 3 answers is useful and at most 1 in 10 wrong. Else it is dropped | $60 |

## Results

The [0.9.0 results](unfinished-changes.md) cover the tool comparison, planted examples and blind review of findings for unfinished changes. The original experiments below predate that work.

### First three waves

Run on 2026-12-26 and 2026-12-27 on one Apple M2 Max with other work beside it. The rules of these experiments were not changed.

**No result yet:** X2, X6, X7, X8, X12 to X15, X17 and X18. **Skipped: X5.** Its rule says "before a package is written", but the units of waves 2 and 3 were written without it. So nobody knows which of their rows a free tool already covers. The owner decides whether it runs afterwards or the rule goes (OQ-016).

| # | Rule met | What was seen |
| --- | --- | --- |
| X1 | yes, as far as it ran | Functions that differ from the real parser: Rust 2 of 179,664, Go 0 of 279,511, Python 0 of 212,970, TypeScript and JavaScript 1 of 607,460. That last count is from a new run after the repair of the exports, against a reference that also names a function after the member that gets it, as in `a.b = () => 1`. Without that rule 6,011 names and owners differ. Each gap names its reason. But 63 Rust files, test data of a parser, are refused by the real parser and read by the engine without a gap. Time and memory were inside the limits in 12 of 12 projects, in 7 runs each with 20 edited files: at most 2.9 s and 750 MiB. Those runs had no calls, flow or copies. **Again after wave 2**, for all four languages, because shared code changed too: the same counts of differing functions. Time now has imports, names, calls and copies on both sides and flow, but no rows and no history, with 20 edited files. It was measured three times, because other work loaded the machine. At load 16 to 27, 15 runs each: medians inside the limits in 12 of 12, 0.15 to 3.6 s, though single runs of 6 projects were over; memory at most 1,117 MiB, inside in 12 of 12. At load 30 to 104 only 7 of 12 medians were inside. At load 17 to 27 it was 8 of 12, but there the timing program also read all documents, which no import needs. So the time holds on a machine that is not overloaded. The step `measures` alone, with the rows of today: median 1.8 s on kubernetes and 1.8 s on vscode, 7 runs each, limit 4 s. `harness verify` on this repository, five runs without reuse at load 7 to 71: 45.7 to 46.9 s, of which `measures` takes 0.34 to 0.41 s beside the tests. A sixth run, while other work ran, took 79 s, over the target of 60 s. **Not run:** the hosted Linux and Windows workers with a cold cache |
| X3 | Go, Python and TypeScript yes; Rust calls yes, Rust uses **no** | 2,001 certain and 1,002 other links per language and link. Right certain links, then others outside. Go: calls 100 % and 0 %, uses 100 % and 0.3 %. Python: calls 99.95 % and 0 %, uses 99.95 % and 0.7 %. In that first run Rust uses (93.8 % and 4.8 %), TypeScript calls (1.5 % outside) and TypeScript uses (2.4 %) failed. The engine was repaired and judged on **new links**, drawn with another seed and without the old ones, with the project settings that it reads itself. TypeScript: calls 100 % and 0.5 %, uses 99.95 % and 0.6 %. Rust: calls 99.8 % and 0.4 %, uses 99.8 % and **2.2 %**. The 2.2 % counts the type in the head of an `impl` block as found, because the engine names it apart; without that it is 3.6 %. Of these 22 missed uses 12 are the `poll` behind `.await`. The limit of 1 % is met by the counts seen; with 95 % confidence the TypeScript shares are below 1.05 % and 1.2 %. The old links of Go and Python were judged again and none got worse. The shares of 1 % count all 1,002 other links, and most of those lead to no target in the project. Of the calls that do lead to one, 1.36 % (4 of 294) were outside in Rust and 0.96 % (5 of 521) in TypeScript. The owner decides whether rows on Rust calls may rise above weak. Until then every row on links that reads Rust stays weak, and the code holds it there. No row rests on links yet, so no level changed |
| X4 | **no**, for each row | Two trials on 16 public projects, at most 20 findings per row, two blind judges and a third one for ties. **First**, 453 findings: 30 useful (7 %, 95 % interval 5 to 9), 399 useless, 24 wrong (5 %, 3 to 8). Then the rows were repaired. **Second**, 201 findings on 2,992 other changes: 40 useful (20 %, 15 to 26), 145 useless (72 %, 65 to 78), 16 wrong (8 %, 5 to 13). The judges agreed on 184 of 201 (92 %, 87 to 95; kappa 0.79), and the third decided 17 before the key was opened. The two trials have other mixes of rows. On the rows that still speak, the first one had 29 of 218 useful (13 %). Seven rows had 15 or more findings both times, useful and wrong of all judged, first > second: `commented-code-and-stubs` 2 and 2 of 20 > 5 and 1 of 20; `literals-and-clumps` 1 and 0 of 20 > 4 and 0 of 20; `near-copies` 1 and 0 of 20 > 3 and 0 of 20; `new-copies` 4 and 0 of 20 > 3 and 0 of 20; `weakened-tests` 1 and 13 of 20 > 1 and 8 of 20; `copy-left-behind` 5 and 0 of 20 > 3 and 0 of 18. `swallowed-errors` had 2 and 0 of 20 > 1 and 1 of 15. No difference of a single row is larger than chance. The rule asks for 20 judged, at least 10 useful and at most 2 wrong. **`spelling` is the only row that was mostly useful**: 5 of 5, then 10 of 10 (69 to 100). It has fewer than 20, and its path `smoke` ends at weak. **Limits:** the owner has not checked 30 marks, so all marks are provisional. 16 projects, not 40. The 320 good changes were not run again. Findings of one change count as independent. After the second trial `weakened-tests`, `swallowed-errors` and `commented-code-and-stubs` were repaired from its marks. Run again on the same changes, 6 of the 16 wrong findings are gone and all 40 useful ones still speak. That is no new trial: these rows need new changes |
| X9 | **no** | 0 false stops in 1,000 runs. The half without added load was run again to keep its log: 500 runs, 0 stops, load 23 to 44 from other work, so the machine was not quiet. The half under full load is older. But the first guard found only 5 of 6 planted slow spots. It was repaired and got 6 new ones, and again found 5. With one more input it finds all 12, which proves little. Only the logs of these 12 finds were kept, not those of the two misses. So it only reports: `cargo test --locked --offline --test engine_work -- --ignored`. It cannot see work that nobody counts, such as the lookups of names inside one file |
| X10 | macOS and Linux yes | macOS, run again to keep its log: 2,000 killed writers, 1,356,840 rows read, 927 tables damaged, 2,000 rounds of emptying, of which 289 met a run that still joined tables, 80 runs of two versions in turn and a full disk: 0 wrong rows and 0 lost tables of the other version. Under a size limit of 60 kB, far below the real one, the other version's tables are dropped, as designed. Linux ran once in a container with the same counts and result. **Its log was not kept**, and it was not run again. **Not run:** a network folder, 50 power cuts, and Windows, which the harness no longer supports |
| X11 | commits **no**, changed lines only just | Median saving at about 1,000 commits over six projects, 20 pairs each: 91 ms for commits (42 to 155) and 101 ms for changed lines (49 to 174). The rule asks for 100. Scaled to exactly 1,000 commits the second is 98 ms, so it is not settled. With 1,789 to 5,000 commits a year each kind saves 0.4 to 1.2 s. By the rule the kind `commits` goes; nothing was deleted, because the owner decides |
| X16 | **no**, for each value | 220 past commits of ripgrep, tokio, cobra, hugo, httpx, fastapi, hono and vite, 199 of each judged. Nine values: tokens, functions, mean complexity, erosion, copied share, imports per file, files in import cycles, minor authors, experience of the author. No rule found a step of 3 times the usual spread in 90 % of the tries. The best was 87 %, for the experience of the author, and that rule marked 12 to 39 % of ordinary commits. "Larger than each of the last 20 steps" was the quietest: 0 to 6.5 % marked for the values of the code, but it found only 46 to 65 %. The median rule with a smallest step of 5 % found 1 to 15 % for these values. So no trend row gets a mark, and each shows its value. **The rule is hard to pass at all:** on made noise without a trend the best of the rules found 81 %. The usual spread was read as the median deviation of the last 20 values, times 1.48. Where it was 0 no step was made: 12 to 82 % of the places. **Not judged**, because the engine could not compute them then: `assertions-per-changed-test`, which has code since wave 3, and `decoupling-m-score`, which is still planned. Wave 3 dropped `token-entropy`, `compression-distance`, `line-survival`, `needed-repair-soon`, `test-set-diameter`, `requirement-volatility` and `erosion-and-verbosity`. `build-time` has no past in Git. The other trend rows were not judged either |

X11 also found a fault, now repaired: when a commit turns a link into a binary file, Git counts no lines but shows one. The changed lines of the whole year were then unknown. Django has such a commit. The repair is tested with a made repository, both ways, and was not tried on Django.

## Order

| After | Runs |
| --- | --- |
| Before each package with a free tool | X5 for its rows; skipped in waves 2 and 3 |
| Wave 1 | X9, X1, X10, X11 |
| Wave 2 | X3, X16 |
| Wave 3 | X15, X13, then X2 |
| Wave 4 | X7 |
| Wave 5 | X18 |
| Wave 6 | X8a, X12 |
| Wave 7 | X8b |
| Each wave from 2 on | X4, X6 and X17 for its rows, X14 |

## What stops the work

- X1 fails in two languages: wave 3 does not start.
- X10 fails on a system: the store stays off there.
- X15 fails: the owner decides about waves 5 to 7.
- A row without its proof stays weak, or is off. A row that replaces an older check keeps the level of that check.

## Why these numbers

- **X15.** An earlier rule asked for 25 % fewer faults in 24 pairs, without an interval. In made runs without any effect it passed in 4 to 17 % of cases. Now the interval must exclude zero. With one fault per task about 80 pairs show 40 % fewer faults, with three about 26 (computed for counts of rare events, power 80 %).
- **X16.** An earlier limit was the median of 10 past values and three times their median deviation. On 200 ordinary commits of this repository it fired upwards on 15 to 41 % for four simple values. With 20 values and a smallest step of 5 % it still fired upwards on 0 to 10.5 %, and downwards on 0 to 10 %. So no trend row has a mark before X16.
- **X6.** Three faults per row cannot tell a good row from a poor one: a row that finds half of all faults finds at least 2 of 3 in 50 % of cases. So 3 forms are only a smoke test.
- **X8.** A total over a rig hides a blind row. So each row is judged alone.
- **X4.** On 320 random changes most rows speak too rarely to be judged. So the engine searches up to 5,000 changes for places where a row speaks.

## Free tools to try before our own code

From general knowledge. No entry was tried: X5 was to check each one and was skipped for the units that have code (`size`, `shape`, `marks`, `handlers`, `dependencies`, `graph`, `copies`, `words`, `existing`, `coverage`).

| Our unit | Free tools to try first |
| --- | --- |
| `size`, `shape`, `marks`, `handlers` | Clippy, Ruff, golangci-lint, typescript-eslint with sonarjs, lizard |
| `names`, `dependencies` | knip, vulture, deadcode (Go), cargo-machete, deptry |
| `graph` | dependency-cruiser, import-linter, cargo-modules, go-arch-lint |
| `copies` | jscpd, PMD CPD, today's `duplicates` |
| `words` | typos, Vale |
| `security` | Semgrep, Bandit, gosec, CodeQL where its licence allows it, recheck for slow patterns |
| `existing` (secrets) | gitleaks, today's `secrets` |
| `schema` | squawk, sqlfluff |
| `contracts` | oasdiff, buf, cargo-semver-checks, apidiff |
| `setup_files` | checkov, trivy, zizmor, actionlint, hadolint |
| `outside_lists` | OSV-Scanner, cargo-deny, OpenSSF Scorecard, syft |
| `coverage`, `mutation` | the coverage tool of each language; the four tools of X7 |
| `fuzz`, `formal`, `runtime_checkers`, `browser` | always an existing tool; only the reading is ours |

## Where the results go

Each experiment adds one row to the [findings](findings.md): counts, interval, strength and limits. The raw record goes into the text of the pull request.
