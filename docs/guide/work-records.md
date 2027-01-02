# What did the fast check miss?

Run `harness verify measures` in a project that keeps local run records. Look for **Faults that the fast check misses** in the profile.

Suppose two changes pass the fast check. On one change the full check fails twice in the same test. On the other it fails once and passes when repeated. The miss share is 0.5. Each distinct set of files counts once, even if you run the checks many times. A retry inside one invocation counts once.

The report shows how many sets of files you could compare and a 95% Wilson upper limit for the share. With twenty earlier readings it also shows the change from their mean. The result is a trend. A flaky test can fail twice, and changes with no full check are missing from the sample.

The comparison uses the latest 1 MiB of local run history. The runner needs a Git tree and complete checks. A full check that fails must identify the failed tests. Older records without those identities, interrupted checks and runs of selected steps cannot establish a miss. With no comparable runs the result stays unknown.

The local run record stores the step, a digest of the parsed test name and a run identifier. The digest lets the runner compare tests without copying failure messages into this record. Keep the local ledger private. Other records and logs can contain diagnostics.

## Did a check stop a valid change?

The **False stops** row compares the owner's decisions with recorded results for the same check and Git tree. A comment on an individual finding says too little about the change as a whole.

An owner can supply a local snapshot in `.harness/ledger/check-judgments.jsonl`, next to `run.jsonl`. Use one JSON object per line. Copy `repo`, `tree` and the step ID from the run record. Keep the unit suffix if present.

```json
{"repo":"demo","tree":"1111111111111111111111111111111111111111","check":"unit","by":"owner","right":true}
```

Use `right` only for an explicit decision about the files as checked. True means the change was right already. False means it needed repair. Omit undecided changes. Only the owner can supply an owner decision. The file is local and unsigned. The runner trusts the stated role and grants no permissions from this report.

Run `harness verify measures`. Each check counts a tree once. A stop still counts if the check passed on another attempt. The denominator includes changes the owner judged right that the check actually examined. The report shows a 95% Wilson interval. Without a denominator the rate stays unknown. Conflicting or missing owner decisions leave a stop unresolved. See `test_runs` in the profile JSON for the counts, including repairs and unresolved stops.

The snapshot must fit in 1 MiB. A malformed line leaves the comparison unknown. Keep it private and out of version control.

The runner counts a stop only when the step finished and examined its inputs. A failure from an older runner without completion evidence cannot establish a stop. A timeout or a missing tool does not count.

## What supports a claim in a commit?

Run `harness verify measures` on a clean branch. The extended report compares optional statements in the last paragraph of the checked commit with the files and local results for that commit. It shows how many claims the evidence supports, contradicts or leaves open. You can still write ordinary commit messages.

For example, a commit might end with these lines.

```text
Check-passed: unit
Function-removed: src/report.py old_total
Test-fixed: unit 1111111111111111111111111111111111111111111111111111111111111111
```

- A check needs a completed result for the exact step and files. A timeout supplies no answer.
- A removal needs a single declaration of that name in that file at every merge base. A declaration still present there contradicts the claim. A rename or ambiguous declaration leaves the claim open. When there are several merge bases, a deleted file could be a rename against another base, so the claim stays open.
- A test fix needs a failure at every merge base and a pass for that same test on the checked files. A passing suite alone leaves it open. Copy the digest of the test name from the recorded failure.

A local test recorder can supply named results in `.harness/ledger/test-results.jsonl`, beside the run record. Write one JSON object per line. Use the repository name, Git tree ID, step ID and test digest from the run records. Use `passed` or `failed` only for completed tests.

```json
{"repo":"demo","tree":"2222222222222222222222222222222222222222","step":"unit","test":"1111111111111111111111111111111111111111111111111111111111111111","result":"passed"}
```

Keep the snapshot private and within 1 MiB. The runner trusts the supplied records. Conflicting results stay open. Claims only inform the report.

## Would a reused pass hold up?

Use a disposable project with checks you trust and can repeat. The extended report uses only the samples you supply. It never runs a command from a sample.

1. Choose one random integer seed before the experiment. Keep it for the whole snapshot. Use a unique group ID for each run.
2. Run the checks twice to allow reuse. Record the second run's Git tree, input and toolchain identities, and each step and reuse flag in `timing.json`. An omitted reuse flag means false.
3. For each reused pass, take the SHA-256 digest of the decimal seed, group ID and expanded step name in UTF-8, separated by a single newline with no final newline. Choose the smallest digest. With no reuse, supply an empty `fresh` list.
4. Run that step twice with `--rerun` in the same fixture. Check the files, inputs and toolchain again on each attempt. Record a unique run ID, the step result and actual reuse flag. Use `clean` for a completed clean check and `fail` only for a completed failure. A timeout, an unexamined input or any other outcome leaves the sample open.
5. Put one group per line in `.harness/ledger/cache-probes.jsonl` beside the run record. Keep it private and within 1 MiB. Use stable IDs without secrets or command text.

```json
{"repo":"demo","seed":41,"group":"visit1","tree":"aa","inputs":"env1","tool":"cc1","steps":[["lint",true]],"fresh":[{"attempt":"r1","tree":"aa","inputs":"env1","tool":"cc1","step":"lint","result":"fail","reused":false},{"attempt":"r2","tree":"aa","inputs":"env1","tool":"cc1","step":"lint","result":"fail","reused":false}]}
```

The example shortens the IDs. Use complete identities in real samples. Run `harness verify measures`. Look for **Cache hits and false reuse**. The report counts reused steps separately from pairs of comparable reruns. If both reruns failed, the sample counts as a disagreement. A disagreement can have other causes, including unstable tests. The report shows a 95% Wilson upper limit. With no comparable pair the rate stays unknown.
