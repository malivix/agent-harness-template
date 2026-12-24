---
name: write-test
description: Write the test that proves a behavior or a bug fix. Use before you change code for a bug or a new behavior that no test covers.
---

# Test one behavior

1. Look for a test that already exposes the defect and reuse it. Otherwise add one case, in an existing table when there is one.
2. Test at the lowest layer that shows the fault. Name the test for the behavior (`rejects_empty_name`).
3. Take the expected value from the task or the specification and write it as a literal. Never compute it with the code under test.
4. Run the case and see it fail for the intended reason. Then change the code and see it pass.
5. Add the nearest valid input, so that a fix that is too broad also fails.

Give each test its own temporary folder and data. Set the clock and the random seed. Use no network, no sleep and no mock of the project's own code.

## Report

Use the report lines of `AGENTS.md`. **Checked** also gives the failure line before the fix and the result after it.
