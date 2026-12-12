---
name: write-test
description: Write a failing test before a bug fix or behavior change.
---

# Write a test

1. Find the required result in the task or specification. Write the expected value by hand.
2. Name one behavior, for example `rejects_invalid_config`. Use the lowest layer that shows the result to the caller.
3. Give the test its own data and temporary folder. Use a small fake at an external interface.
4. Do only this test. Make sure that the failure shows the intended defect. A setup error gives no evidence.
5. Write the code. Repeat the test. Compare the actual value with the expected value.
6. Examine the closest valid case. For a new check, also use a second form of the fault (HAR-12).

Keep the clock, network and shared state out of the test. Never mock project code.
For removed tests, changed assertions or skipped tests, give the reason in a `Test-change:` trailer.

## Reporting

Give the test name and source of the expected value. Quote the failure before the change and the result after it.
