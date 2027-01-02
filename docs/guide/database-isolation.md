# Can the database explain the reads?

Start with two empty lists. The first transaction reads the second list
and appends its ID to the first. The second transaction reads the first
list and appends its ID to the second. Both commit. If both saw empty
lists, neither could have run first in a serial execution. Read committed
is allowed to produce that result.

## Record a test

Use an isolated test store with synthetic lists, a fresh copy for each
revision and no other users. Run the same set of transactions on the
current revision and each best merge base. Choose a stable workload
name, seed, source position and isolation level. Use `serializable` or
`read_committed`. Use the same transaction IDs and the same sets of keys
to read and append on every revision. Different execution orders are
expected.

- Each transaction reads each selected list once before writing. Record
  the key and the full sequence of IDs it observed, including an empty
  sequence when applicable.
- Each append adds that transaction's unique numeric ID. Append at most
  once per transaction per key. Record every append key.
- Once all transactions have committed, read all final lists from a new
  connection. Each writer must appear exactly once on every list it
  updated. Each earlier read must be a prefix of that final list.
- Do not silently drop aborted or incomplete transactions. Mark the run
  incomplete if the test did not finish, the final read failed, another
  writer interfered or cleanup failed.

Use the [example report](../../fixtures/measures/database_rig/isolation-anomalies/cases.toml)
with your producer version, revision IDs and actual observations. In the
optional extended run use a report-only step with program `harness`,
arguments `["adapter", "database_rig"]`, parser `facts` and
`reports = ["out/orders.isolation.json"]`. Include the measures step.
Keep this experiment out of ordinary verification.

## Read the result

The check looks for three kinds of contradiction, in order.

- **G0** means that different lists put writers in conflicting orders.
- **G1c** means a cycle also needs a read of another writer's result.
- **G2** means a cycle needs a read that missed a later append. This
  test raises it only for serializable transactions.

Each class is compared separately across revisions. The profile keeps
the transaction count. A clean history cannot establish that the database
always meets the requested isolation level.
