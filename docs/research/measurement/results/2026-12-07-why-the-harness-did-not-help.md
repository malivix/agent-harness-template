# Why the harness did not help Codex in pilot 1, and what to change

Status: **Proposed**. This is an analysis of the 90 Codex runs in
[2026-12-07-pilot-codex.md](2026-12-07-pilot-codex.md), done to decide what to change in the
template before the next round.

Caveat (2026-12-09): Codex never loaded the bay's `.codex` configuration (hooks, rules, sandbox
settings) because the project was not trusted. This analysis explains the effect of the
instruction files and the commands they led to, not of the enforced harness.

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

### Claims withdrawn

- **"Instruction reads returned 109 KB per template run against 65 KB in bare."** The count
  took the whole output of any reader command that named an instruction file, so
  `cat crates/AGENTS.md crates/x/src/*.rs` counted its source as instructions. Counting only the
  instruction files gives 37 KB bare, 47 own and 54 template (the table above is corrected).
- **"`workon` failed in every harness run", as evidence against the template.** Of those
  failures, 41 were own's `cargo xtask workon`, which a runner change does not touch. Template
  ran `harness workon` 5 times, and each agent went on in place after one failure. In the rerun
  `.git` is writable, and no template run has called `workon`.
- **"Nearly all `verify` failures came from the environment", for the template.** The 219
  `deps-policy` findings come from stray build output under `heck-0.5.0/y/` in the pilot
  machine's cargo registry. They fail on the base too and are a confound on the harness arms
  (bare runs no `deps-policy`), not a template fault. In the rerun, the template's other `verify`
  failures are real: clippy, tests and commit messages. The `doctest` UNKNOWN already carries a
  fix line ("add a doc example").

### What the rerun shows so far

First 15 runs, 5 per arm, tasks 117, 124, 125, 128 and 138:

- 51.6 commands per template run against 38.2 in bare.
- Most of the difference:
  - git, 17.2 against 10.0: commits redone after the commit check rejected a missing
    `Harness-change:` trailer or one placed after a blank line, in 2 of 5 template runs;
  - failed commands, 10.2 against 5.8;
  - instruction reads, 14.8 against 8.8.

### A cross-run leak in the method

Agents write logs to fixed `/tmp/nexo<task>-*.log` paths, and those files outlive the run, so a
later run of the same task, in any arm, could read an earlier run's log. No run has been seen
reading a file it did not write. gantry should give each run its own `TMPDIR`.

## Proposals, re-ranked on the corrected evidence

Each proposal is **Proposed**. The ranking keeps only what the corrected evidence supports. The
rerun will add 111 more runs before any of it is confirmed.

1. **Name the commit rules where agents read them, and give exact fix commands.**
   [PR #15](https://github.com/malivix/agent-harness-template/pull/15).
   - **Change:**
     - `AGENTS.md` and the GIT-02 table name the `Harness-change:` trailer;
     - the fix lines give `git commit --amend --trailer '<key>: <file>'` and say that no blank
       line may sit between trailers.
   - **Evidence:**
     - commits redone in 2 of 5 template rerun runs;
     - git commands 17.2 against 10.0 in bare.
   - **Metric:** re-commits after a `commits` finding per run fall to 0; git commands per run
     move toward bare.
2. **Keep independent review, and make it the centre of done.**
   - **Change:**
     - `review-change` runs once before handover;
     - its findings and fixes go in the handover;
     - the measurement counts review findings, confirmed by a second reader, beside K3.
   - **Evidence:** pilot 1's paired reading found review fixing real defects in 7 of 10 tasks,
     none of which the hidden tests cover. Nothing in the corrections touches this.
   - **Metric:** confirmed defects found per run; review time below the commands it saves.
3. **Load less up front.** The effect is smaller than first claimed.
   - **Change:**
     - `AGENTS.md` names the two or three skills a change needs, and the agent reads each skill
       when it reaches that step;
     - standards are read by ID.
   - **Evidence:**
     - 54 KB of instruction files per template run against 37 KB in bare (pilot 1);
     - 14.8 instruction reads against 8.8 (rerun so far).
   - **Metric:** instruction reads per run within 3 of bare, with no rise in review findings.
4. **Put the failing finding in `verify`'s own output.**
   - **Change:** the summary prints the first finding of each failed step: file:line, rule and
     fix.
   - **Evidence:**
     - pilot 1 had 4–8 reads of `.artifacts/` or `gate.json` per failed `verify`, some of them
       after the machine's `deps-policy` failures;
     - in the rerun, template agents send `verify` output to `/tmp` logs and grep them.
   - **Status:** to be re-measured on the rerun before building.
   - **Metric:** reads under `.artifacts/` and of redirected `verify` logs per run, near 0.
5. **Quiet `fails-first` on green runs.**
   - **Change:** print a count, not the rows, unless the step gates.
   - **Evidence:** 16–19 ignored rows on every green template run in pilot 1. This is the
     template's own behaviour, not the environment's.
   - **Metric:** `verify` output bytes on green runs.
6. **Show house style by example, not by rule.** This one is experimental.
   - **Change:** a skill step, "read two neighbouring functions in the same module and match
     them".
   - **Evidence:** odd-one-out detection is 56–61% in every arm, so the standards did not change
     style.
   - **Metric:** template odd-one-out detection at least 15 points below bare.

### Withdrawn or on hold

- **`workon` working in place (was 1): withdrawn.** It has no template evidence (see above).
- **`verify` reporting ENV instead of FAIL (was 2): on hold.**
  - Its main case, `deps-policy`, was this machine.
  - The loopback test depends on the sandbox network question, which is the owner's.
  - It returns only if the rerun shows template-caused environment false FAILs.
- **`blocked` and `accept` wording (was part of 6): on hold.**
  - Both cases came from pilot 1's read-only sandbox (`blocked` used for sandbox failures,
    `accept` exit 3 on 129).
  - They return only if the rerun repeats them.

## What this does not settle

- The rerun (14 tasks, writable `.git`) is still running; the re-ranking above rests on its first
  15 runs and on pilot 1.
- Every count above comes from one model (Codex) on one repo (nexo). The paired reading used
  sonnet readers and counts accurate to about ±3 commands.
- Two items are the owner's: the two open questions in this PR (network in the sandbox, and the
  dependency rule in benchmarks), and any change to a threshold or a protected path these
  proposals touch.
