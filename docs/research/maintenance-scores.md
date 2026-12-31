# Published maintenance scores

The optional [report reader](../guide/project-settings.md#read-published-maintenance-scores) compares numbers that a trusted issuer has already assigned to anonymous records. Both checks remain weak. They establish what the report says. The issuer alone can establish scope, identity and accuracy.

An independent author supplied six severity comparisons and thirty probability comparisons using invented records. The expected record numbers, values, publication dates and marks matched on Linux ARM64 and Apple silicon. The reader kept different severity scales separate and treated probability and percentile as distinct fields. No live maintenance database or real deployment took part.

Two errors mattered during development. A rounded decimal could pass validation, so the reader now checks precision before conversion. Two examples also used the same current value, so a copied answer could pass one check. The examples now use different values. Replaying a copied answer in either direction left the result unknown on both systems.

Command tests in disposable checkouts covered current and missing reports, stale dates, wrong revisions, incomplete writes, duplicates and local edits. A separate trial retained a genuine zero and rejected interrupted, late, cut and mismatched answers. These tests cover the reader only. They do not measure how often a report is complete or useful in practice.
