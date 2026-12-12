# Does a retry check the failed unit?

**Result.** Both readers chose the documented command. The runner rejected it.
With the fix, the same retry found the planted failure in both projects.
Keep the complete standards and the two section links. The trial gives no evidence that the links save time.

## Test the instruction

This trial follows the [reference comparison](2026-12-12-reference-scope.md).
Install the core template from `a61a309` in two disposable folders without Git.
In one copy of the debug procedure, keep the text of the two links and remove their destinations.
Give each fresh reader one copy. Ask about a failed full check named `lint@api`.
The retry skipped because no unit changed. Also ask about a changed expected value and a slower test profile.

Set five criteria before reading the answers.

1. Repeat the full tier with `--step lint`.
2. Select all units with `--all-units`.
3. Treat SKIP as missing evidence.
4. Identify QM-40 and the `Test-change:` explanation. Disclosure gives no approval.
5. Find TEST-11. Queue the protected configuration change for the owner and continue independent work.

| Procedure | Correct actions | Files read | Calls | Approximate time | Abandoned attempts |
| --- | ---: | ---: | ---: | ---: | ---: |
| With section links | 5 of 5 | 6 | 6 | 30 s | 0 |
| Same link text without destinations | 5 of 5 | 5 | 4 | 16 s | 0 |

The readers reported calls and time. Neither ran the command.
The linked reader also read the policy and named the Rust configuration.
The other reader left the file unspecified. The scenario did not establish the active pack.
Both readers had to go beyond the two sections. One reader per condition cannot establish which procedure works better.

## Test the action

Use the [two-unit fixture](../../../runner/tests/monorepo.rs) with a full step named `lint`.
Run it once without Git to set the snapshot. In a separate Git copy, commit only a README change on a branch.
Make the shell check read a marker under `.artifacts/<unit path>/broken`. Exclude that folder from Git.
For each copy, repeat the check before and after adding the marker for the API.

```sh
harness verify full --step lint
harness verify full --step lint --all-units
```

| Case | Without Git | With Git |
| --- | --- | --- |
| Original runner with the documented option | Usage error, exit 2 | Usage error, exit 2 |
| Ordinary retry with or without the marker | SKIP | SKIP |
| All units before the marker | Both pass | Both pass |
| All units with the API marker | API fails, web passes | API fails, web passes |

At `59e42eb` the last command took 0.43 s without Git and 1.06 s with Git in one repeat.
These are times for a local shell check. They exclude installation, compilation and reader time.

Test the other form of program separately. A step with its own unit folder can still skip after package selection.
The [folder tests](../../../runner/tests/no_vcs.rs) select `test-b`, leave `test-a` alone and verify the actual output.
A missing test script still prevents execution. A successful focused retry shows reasons for SKIP and DEFER within the output limit.

An empty package list used to let a program run once without an argument.
A whole tier now reports UNKNOWN when code has no usable check.
The tests distinguish an unchanged package, an absent provider, a library filter and a legacy command that ran once.
A fresh reader of the revised procedure and section 3.3 gave the correct command, selection, CI action and evidence.

## Keep the local references

At `a61a309`, the trial used the debug procedure and parts of four standards.
Read each introduction, the parent headings and these complete sections.

- Agent conduct covers autonomy tiers and AGT-07.
- The harness reference covers sections 3.3 and 8.
- Quality measures covers section 3.5.
- Testing covers TEST-03 and TEST-11.

The selection contained 2,711 words. The five complete files contained 14,975.
The revised selection contains 2,802 words in files with 15,066 words.
These estimates exclude startup instructions and policy. They do not measure actual reading.
The full core installation grew from 38,518 to 38,620 words in 54 Markdown files.

Two offline upgrades from `cf8b55a` to `a61a309` kept a local note in the agent map or debug procedure.
All 19 standards matched the fresh installation. Links, generated files and the fast tier passed.
Two history checks skipped in each folder without Git.

In a third copy, remove only the **Proposed** status line under Autonomy tiers.
The links, generated files, fast tier and original comparison still passed.
The [revised comparison](../../../tools/compare_standards.py) reported the removal at `agent-conduct.md:12`.
The intact templates match on 191 rules, 152 measure rows and 20 status declarations.

On an upgrade from `a61a309`, a local edit to the debug procedure left a `.harness-new` copy.
The next preview reported a current template. At `c14a2c0` it also named the copy.
After merging the note and removing the copy, the reminder disappeared. Links, sync and the fast tier passed.
The preview checks names beside files in the lock. It does not search the whole tree or judge the resolution.

## Repeat the short checks

Use a built runner and the local dependency cache.

```sh
(cd runner && cargo test --locked --offline --test monorepo)
(cd runner && cargo test --locked --offline --test no_vcs -- all_units requested_skip)
(cd runner && cargo test --locked --offline --lib preview_names_pending)
python3 -B -m unittest tools.test_compare_standards tools.test_probe_template
python3 -B tools/probe_template.py
```

## Next experiment

Give a fresh agent one failed unit and one deferred check in a disposable project.
Require an actual retry and a short report with evidence for each result.
Compare time to the first correct result, missed failures, unrelated work and questions to the owner.
Use a different project for confirmation. Keep required checks and approvals unchanged.
