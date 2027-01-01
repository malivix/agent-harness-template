# Do database writers take locks in the same order?

Two transactions can wait on each other if one takes row A before B and
another takes B before A. The check finds these cycles in test logs,
including cycles involving more than two writers. A potential cycle does
not prove a deadlock occurred.

## Report completed transactions

Use a trusted driver on a disposable test database. Record the exclusive
locks acquired by each statement in order. Use only locks held until the
transaction ends. Keep the first acquisition when a transaction takes the
same lock again. Use a single lock granularity per store. A table name
alone can overstate contention between writes to different rows. If the
driver cannot establish the acquisition order or an operation releases
locks early, leave the report incomplete.

Use the [sample report](../../fixtures/measures/database_rig/db-lock-order-cycles/cases.toml)
with the exact revision and driver version. In a report-only CI step use
program `harness`, arguments `["adapter", "database_rig"]`, parser `facts`
and `reports = ["out/stock.lock-order.json"]`. Include the measures step.
Keep this experiment out of ordinary verification.

- Set `store` and `granularity` (`row` or `table`). Give each resource a
  consistent opaque label across all statements. Use letters, digits
  and underscores. Omit SQL, row values and database identifiers.
- Give each attempt a unique numeric `id`, a stable `operation`, source
  `path` and `line`, ordered `locks` and an `outcome` of `committed`,
  `deadlock` or `serialization`. Include attempts that failed.
- Put retries after their failed attempts and set `retry_of` to the
  previous attempt's ID. A second failure needs its own retry. Missing
  links mean that the log did not show a retry for the affected attempt.
- Set `count` to the number of attempts. Set `complete` only after
  checking the whole log and cleaning up.

## Read the result

Each group of locks that can reach each other appears once. Under
`test_runs`, the store has separate counts for cycles, transactions,
deadlocks, serialization errors and failures without a recorded retry.

If you already have aggregate production counts, an optional
`production` object accepts `transactions` and `deadlocks` from the same
interval. The profile keeps both counts and shows deadlocks per million
transactions rounded down. Use a positive denominator. Omitting these
counts leaves that rate unreported. The runner never connects to a
database.
