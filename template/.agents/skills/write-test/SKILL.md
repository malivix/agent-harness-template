---
name: write-test
description: Cover a missing behavior or regression before changing code.
---

# Test one behavior

1. Identify a wrong result that current tests miss.
2. Reuse a failing test. For another input, extend an existing case table when possible.
   Add a separate test only for a distinct behavior or a required test layer.
3. Name the behavior. Test the lowest layer that exposes the fault.
   Assert the caller’s result against a literal from the task or spec.
4. Run that case. Confirm the intended failure. Fix setup errors first.
5. Change the code. Repeat the case and check the nearest valid input.
   For a new check, plant a second form of the fault (HAR-12).

Use private fixtures and temporary folders. Fake only external interfaces.
Avoid the network and real clocks. Never mock project code or weaken an assertion.

## Reporting

Cite the test and expected result source. Quote the failure and repair result. Explain changed assertions, removals and skips in `Test-change:`.
