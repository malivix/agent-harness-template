---
name: write-test
description: Cover a missing behavior or regression before changing code.
---

# Test one behavior

1. Reuse a test that exposes the defect. Correct a test that contradicts the spec when nothing newer in the project supports it, and say so in your report.
2. If coverage is missing, prefer one case that also catches a wrong fix.
   In an existing table, vary a constant column if one affects the result.
   Use separate tests only for distinct behaviors or required layers.
3. Name the behavior. Test the lowest layer that exposes the fault.
   Assert the caller’s result against a literal from the task or spec.
4. Run that case. Confirm the intended failure. Fix setup errors first.
5. Change the code. Repeat the case and check the nearest valid input.
   For a new harness check, plant an exact match and a variant (HAR-12).

Use private fixtures and temporary folders. Supply the clock and random seed.
Never call an external network, mock project code or weaken an assertion.

## Reporting

Cite the test and expected result source. Quote the failure and repair result. Explain changed assertions, removals and skips in `Test-change:`.
