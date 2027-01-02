# What did the fast check miss?

Run `harness verify measures` in a project that keeps local run records. Look for **Faults that the fast check misses** in the profile.

Suppose two changes pass the fast check. On one change the full check fails twice in the same test. On the other it fails once and passes when repeated. The miss share is 0.5. Each distinct set of files counts once, even if you run the checks many times. A retry inside one invocation counts once.

The report shows how many sets of files you could compare and a 95% Wilson upper limit for the share. With twenty earlier readings it also shows the change from their mean. The result is a trend. A flaky test can fail twice, and changes with no full check are missing from the sample.

The comparison uses the latest 1 MiB of local run history. The runner needs a Git tree and complete checks. A full check that fails must identify the failed tests. Older records without those identities, interrupted checks and runs of selected steps cannot establish a miss. With no comparable runs the result stays unknown.

The local run record stores the step, a digest of the parsed test name and a run identifier. The digest lets the runner compare tests without copying failure messages into this record. Keep the local ledger private. Other records and logs can contain diagnostics.
