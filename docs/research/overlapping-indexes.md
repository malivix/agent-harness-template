# When two indexes start with the same columns

31 December 2026 · [Project settings](../guide/project-settings.md#compare-indexes-after-migrations)

The runner compares named indexes in the final state of a numbered PostgreSQL migration history. It reports an overlap for review. A shorter key can take less space or serve a particular query better. This check gives no estimate of savings.

## What we compared

On Apple silicon, Squawk 2.77.0 and SQLFluff 4.6.1 read 20 pairs of SQL changes in each of four project contexts. Four pairs used a reduced projection change from a public history. The rest were planted. Squawk flagged all 80 nonconcurrent index builds and none of their concurrent controls for that reason. SQLFluff flagged all 40 wildcard projections and none of the 40 random sorts. Neither reported the final index overlaps. The runner reads the SQL itself.

We compared the state after each of 13 synthetic migration steps with the catalogue of an in-memory SQLite database on Linux and Apple silicon. The runner agreed on the shared subset, including key order, uniqueness, predicates and renames. This exercise used no project migrations or live PostgreSQL server. It cannot establish how a PostgreSQL planner will use the indexes.

## Independent examples

Each set contained ten overlaps and twenty similar changes that should stay clear. An unknown result counted as a miss. Each example counted once across the two systems.

| Set | Overlaps found | Controls clear | Unknown |
| --- | ---: | ---: | ---: |
| First attempt | 9 | 18 | 3 |
| Fresh examples after changes | 10 | 20 | 0 |
| Replay of first set | 10 | 20 | 0 |

Schema creation and a hash index accounted for the unanswered cases. The revised reader also distinguishes null placement and included columns. The fresh set supports medium confidence in this narrow comparison. It does not measure usefulness on real changes.

## Work limit

An earlier estimate charged a column rename for every table. Doubling a synthetic history from 100 to 200 independent tables roughly quadrupled the estimate. The runner now charges for the statement and the affected indexes. A regression test checks growth and verifies that a small budget interrupts the comparison.
