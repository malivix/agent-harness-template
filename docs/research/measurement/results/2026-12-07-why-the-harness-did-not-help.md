# Why the harness did not help Codex in pilot 1, and what to change

Status: **Proposed**. This is an analysis of the 90 Codex runs in
[2026-12-07-pilot-codex.md](2026-12-07-pilot-codex.md), done to decide what to change in the
template before the next round.

## Method

- **Behaviour features:** for every run, `gantry/scripts/stream_features.py` counts these from the
  Codex event stream:
  - commands and failed commands;
  - instruction reads, and the bytes of the instruction files they named;
  - harness verbs (`verify`, `workon`, `accept`, `blocked`), with their failures;
  - own checks (test, clippy, fmt).
- **Paired reading:** five readers each took two tasks and read the condensed transcripts of
  bare, own and template on the same task and trial. That is 30 runs on all 10 tasks, including
  every case where scores differ between arms. Each reader sorted every command into one of these
  categories and reported the evidence:
  - instructions;
  - code reading;
  - edits;
  - own checks;
  - harness protocol;
  - friction.
- **K12 consistency:** the spec's odd-one-out test, run on 138 items.
  - Each item shows a function a run or the gold wrote, beside four untouched functions from the
    same crate.
  - The same function appears across the gold and every run, with the same distractors in the
    same slots.
  - A Claude judge picks the one written by a different author. Codex is the author, so the judge
    is a different model family.
- **K12 mechanical:** `gan pilot-quality`, queued to run after the rerun.

## What the runs show

1. **Correctness is set by the task, not the arm.** All 10 tasks score the same on every arm except
   two, and both differences look like noise:
   - 113 varies by trial within every arm;
   - on 126, template scored 0/10 on one trial and 5/10 on another.

   The hidden tests never measured what the harness changed (see 3).
2. **The extra cost is protocol and friction, not better work.** Means per run:

   | Metric | bare | own | template |
   | --- | ---: | ---: | ---: |
   | Wall time (s) | 412 | 499 | 485 |
   | Commands | 34.7 | 44.0 | 42.9 |
   | Failed commands | 6.1 | 9.1 | 7.9 |
   | Instruction reads | 7.1 | 10.5 | 12.3 |
   | Instruction KB | 37 | 47 | 54 |

   - **`workon`:** failed in every harness run that tried it. Own ran nexo's `cargo xtask
     workon` 64 times with 41 failures; template ran `harness workon` 5 times, and each agent
     went on in place after one failure. The cause is a read-only `.git`, or "neither origin/main nor main names a commit"
     on a `master` checkout with no remote.
   - **`verify`:** own ran it 143 times with 74 failures; template ran it 67 times with 31.
     Nearly all of the failures came from the environment, not from the change:
     - `deps-policy` reported 219 "detected executable" findings in every harness run on 125,
       126, 136 and 138, costing 5–7 commands per run. They come from stray build output under
       `heck-0.5.0/y/` in the pilot machine's cargo registry, not from nexo or the template, so
       they also fail on the base. This is an environment confound on the harness arms (bare
       runs no `deps-policy`);
     - a pre-existing test needs loopback, and the sandbox denies it, costing 5–7 commands per run
       on 133 and 135 against 2 in bare;
     - `doctest` was UNKNOWN on a crate with no doc examples;
     - `verify full` tried to download a crate offline;
     - waits on the run lock.
   - **Reading `.artifacts/verify` and `gate.json`** after a failed verify took 4–8 commands per
     run.
   - **`fails-first`:** printed 16–19 non-gating rows on every green run, and every agent ignored
     them.
   - **`harness blocked`:** was called for sandbox failures, which are not owner decisions, and
     refused headless ("ask = deny").
   - **`harness accept`:** exit 3 when the project has no `harness/milestones.toml`.
3. **One part changed code for the better: independent review (`review-change`).** It caught and
   fixed real defects in 7 of 10 tasks:
   - 117: a spawn-then-pipe-registration window, closed with a process-group guard;
   - 126: a leading `--` in the call tail;
   - 128: Ctrl-C delayed by a log scan;
   - 129: malformed env entries and non-UTF-8 paths;
   - 135: a valid env/env_pass swap that was rejected, and project config validated as user config;
   - 136: keychain, file-mode and hint gaps;
   - 138: `secret list` shadowing and terminal-byte normalisation.

   The hidden tests don't cover these defects, so K3 cannot see the gain. `verify fast` added one
   real catch beyond the agent's own checks, a timing-flaky test on 129. A second, the
   `too_many_lines` limit on 135, comes from the harness's own config.
4. **Instructions did not change how the code is written.** No reader found a naming, error or
   test-style choice that bare lacked. One instruction changed behaviour: standard ASYNC-09
   produced a deadline on blocking work on 128.

   The odd-one-out test agrees:

   | Variant | Detected as the odd one out | 90% interval |
   | --- | ---: | ---: |
   | bare | 61% | ±12 |
   | own | 56% | ±13 |
   | template | 60% | ±12 |
   | gold | 0/14 | |

   Gold is a floor only, since nexo is Claude-written and the judge is Claude.
5. **A confound outside the template.** nexo's own README tells agents to run `cargo xtask`. That
   cost bare 12 failed calls and template 8, and on 138 the template run built an xtask crate.

## Corrections after the first rerun runs

- **Instruction KB was overstated.** The first count took the whole output of any reader
  command that named an instruction file, so `cat crates/AGENTS.md crates/x/src/*.rs` counted
  its source as instructions. Counting only the instruction files gives 37, 47 and 54 KB (the
  table above), not 65, 88 and 109. The template arm still reads about 16 KB and five commands
  more than bare, so proposal 5 stands, with a smaller expected effect.
- **`workon` matters less for the template than ranked.** Most of the `workon` failures were
  own's `cargo xtask workon`, which a runner change does not touch. In the rerun the profile
  gives Codex a writable `.git`, and no template run has called `workon` so far. Proposal 1 is
  now third, after the two `verify` proposals.
- **Where the template's extra commands go in the rerun** (first 15 runs, 5 per arm): 51.6
  commands per template run against 38.2 in bare. Most of the difference is git (17.2 against
  10.0: commits redone after the commit-msg hook rejected a header or trailer), failed commands
  (10.2 against 5.8) and instruction reads (14.8 against 8.8). The template's `verify` failures
  in the rerun are mostly real (clippy, test, commit message), apart from `deps-policy` above.
- **A cross-run leak in the method.** Agents write logs to fixed `/tmp/nexo<task>-*.log` paths,
  and those files outlive the run, so a later run of the same task, in any arm, could read an
  earlier run's log. No run has been seen reading a file it did not write. gantry should give
  each run its own `TMPDIR`.

## Proposals, ranked by expected effect

The order below is the first ranking; see the corrections above for the current one (2, 3, 1,
then 4 to 7).

Each proposal is **Proposed** and lists its evidence, what it should do and the metric that
confirms it next round.

1. **Make the protocol environment-aware: work in place when `.git` cannot be written.**
   - **Change:**
     - `harness workon` detects one of three conditions:
       - a read-only `.git`;
       - no default branch;
       - no remote.
     - In any of those, it prints one line, "work in place; commit if you can; no PR", and exits 0.
     - `ship-a-change` says the same once, up front.
   - **Evidence:** every harness run that called `workon` hit this condition. Own failed 41 times in
     64 calls; each failure cost 1–2 commands and a re-plan, and up to 8 on 128 own.
   - **Metric:** `workon` failures fall to 0, and commands per run drop by about 2.
2. **Separate environment failures from code failures in `verify`.**
   - **Change:** a step that fails for the environment reports `ENV` with the cause and does not
     gate:
     - a denied socket or process;
     - a missing download;
     - a finding already present on the base.
   - **Specifics:**
     - `deps-policy` compares with the base;
     - `doctest` with nothing to examine reports SKIP;
     - a sandbox-denied test is named once with "pre-existing, environment".
   - **Evidence:**
     - `deps-policy` cost 5–7 commands in each of 8 harness runs;
     - the loopback test cost 5–7 commands per run on 133 and 135;
     - own's `verify` failed 74 times in 143 calls.
   - **Metric:**
     - K7 (gate false-positive rate) on these runs, near 0;
     - failed `verify` calls per run;
     - cache reads.
3. **Put the failing finding in `verify`'s own output.**
   - **Change:** the summary prints the first finding of each failed step: file:line, rule and
     fix. Agents then no longer open `gate.json` or the step logs.
   - **Evidence:** 4–8 artifact reads per failed verify, in every study.
   - **Metric:** reads under `.artifacts/` per run drop to about 0.
4. **Keep independent review, and make it the centre of done.**
   - **Change:**
     - `review-change` runs once before handover, in every arm that has it;
     - its findings and fixes go in the handover;
     - the measurement adds a review-findings count, and the K12 mergeability rubric, beside K3.
   - **Evidence:** real defects fixed in 7 of 10 tasks, none of which hidden tests cover.
   - **Metric:** defects found per run, confirmed by a second reader. Review time stays at or
     below what proposals 1–3 save.
5. **Load less up front.**
   - **Change:**
     - AGENTS.md names the two or three skills a change needs, and the agent reads a skill when it
       reaches that step;
     - `docs/standards` (225 KB, 20 files) is consulted by ID, never read whole.
   - **Evidence:** in the harness arms, 3–7 commands went to reading skills and rules before any
     code. Instruction files read came to 54 KB per template run against 37 KB in bare. Cache reads
     were ×1.50 bare. No reader saw those reads change the code.
   - **Metric:**
     - instruction KB per run, at most bare + 20 KB;
     - cache-read ratio against bare, at most ×1.2;
     - no rise in K12 or review findings.
6. **Quiet `fails-first` on green runs, and make `blocked` say what it is for.**
   - **Change:**
     - `fails-first` prints a count, not 16–19 rows, unless it gates;
     - the `blocked` text says "owner decisions only; an environment failure is not a block";
     - `harness accept` without milestones prints "no milestones; skipped" and exits 0.
   - **Evidence:**
     - 16–19 ignored rows per green run;
     - `blocked` was used for sandbox failures in 133 and 135;
     - `accept` exited 3 on 129.
   - **Metric:** verify output bytes; `blocked` calls that are not owner decisions fall to 0.
7. **Show house style by example, not by rule.**
   - **Change:** a skill step, "before writing a function, read two neighbours in the same module
     and match them". The pack could also generate a short house-style page of real examples from
     the repo.
   - **Evidence:**
     - odd-one-out detection is 56–61% in every arm;
     - no reader found a style choice that came from the standards.
   - **Metric:** odd-one-out detection for the template arm, at least 15 points below bare.

## What this does not settle

- The rerun (14 tasks, writable `.git`) is still running. Proposal 1 is partly addressed for the
  next round, because bays now allow commits. `workon` still meets a checkout with no remote and a
  `master` branch.
- Every count above comes from one model (Codex) on one repo (nexo). The paired reading used
  sonnet readers and counts accurate to about ±3 commands.
- Two items are the owner's: the two open questions in this PR (network in the sandbox, and the
  dependency rule in benchmarks), and any change to a threshold or a protected path these
  proposals touch.
