# Checking release evidence

The [optional release comparison](../guide/project-settings.md#check-release-attestations) uses the official GitHub CLI. Offline checks on Linux ARM64 and Apple silicon used archived release files and local bundles from this project. The tool accepted matching inputs and rejected mismatches in the expected workflow, repository, tag, source revision or bundle.

Some errors did not identify the reason. The helper requires a separately authenticated certificate to establish a specific mismatch after a failed verification. This extra check can only establish a negative result. Without enough evidence the report stays pending. The owner supplies the assessment of the builder. Neither the signature nor this trial independently certifies that assessment.

## Comparison trial

The first trial put reports for several earlier revisions into an example with only one earlier tree. That hid the other comparisons and gave eight incorrect marks. The reader now rejects that mismatch. The same thirty comparisons passed on both systems in real Git histories with one to four best merge bases.

A second author independently supplied ten faulty releases and twenty controls. We fixed the scorer before opening the cases. We placed the synthetic release records alongside unrelated public code without executing it. Each test compared the verified share, individual levels, shortfalls, pre-attestation history and level changes in the actual command output. All ten faults appeared and no control was flagged in any of five repetitions per system. The adapter refused ten unsuitable replies and an interrupted answer. This meets the medium evidence rule for the comparison of records. The repeated cases used synthetic verification outcomes. The separate offline trial above exercised real attestations.
