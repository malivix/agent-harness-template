---
name: write-test
description: Add a test that fails first, with an expected value taken from the spec. Use when you add or change behavior or fix a bug.
---

# Write a test

1. Name the test for one behavior, such as `rejects_invalid_config`.
2. Write the expected value by hand from the spec or issue, never from the code's output.
3. Test what a caller sees. Use small fakes for ports, never mocks. No real clock, network or shared state; build git repositories in a temp folder with the project's fixture helper.
4. Run it with the pack's one-test command and see it fail for the right reason. Then write the code and see it pass.
5. A commit that removes a test or changes an assertion carries `Test-change: <why>`.

## Reporting

The test name, the failing output before the code, the passing output after it, and the source of the expected value.
