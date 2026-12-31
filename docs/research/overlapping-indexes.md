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

## Other SQL checks

Another author supplied three faults and three similar controls for each of four checks. We placed the SQL and declarations beside unrelated public code and read them without running the projects. The answers matched on Linux and Apple silicon. An unresolved control would have counted as a miss.

| Question | Faults found | Controls clear |
| --- | ---: | ---: |
| Does a filter, join or foreign key lack an index starting with a matching column? | 3 | 3 |
| Does a query use one of the three patterns? | 3 | 3 |
| Does a personal column lack a stated purpose or retention period? | 3 | 3 |
| Do the declared writers lack coordination for a rule that needs it? | 3 | 3 |

These four checks remain weak. They cannot establish actual query cost, the contents of a column, or whether the application uses the named protection at runtime.

## Can a migration delay other requests?

Two independent authors supplied separate sets of PostgreSQL 16 migrations. Each set contained ten changes expected to block other work and twenty similar controls. We compared the new statements with the earlier history on Linux and Apple silicon. The outputs agreed. As with the index comparison, each example counts once across the systems.

| Set | Faults found | Controls clear | Unknown |
| --- | ---: | ---: | ---: |
| First attempt | 6 | 12 | 12 |
| Fresh examples after changes | 10 | 20 | 0 |
| Replay of first set | 10 | 20 | 0 |

The first reader left some type changes, checks, defaults, qualified references and simple queries unresolved. The revision tracks column types and distinguishes immediate validation from deferred validation. The fresh set supports medium confidence for the [supported statements](../guide/project-settings.md#check-whether-a-migration-can-delay-other-requests). We used source text alone. We did not measure lock duration on a running PostgreSQL server or estimate the cost on a particular table.

## Work limit

An earlier estimate charged a column rename for every table. Doubling a synthetic history from 100 to 200 independent tables roughly quadrupled the estimate. The runner now charges for the statement and the affected indexes. A regression test checks growth and verifies that a small budget interrupts the comparison.

## Field checks withheld

We tried comparing model constraints with database constraints, and comparing allowed values between a writer and a reader. Across the two checks the first independent exercise agreed on 12 of 24 examples. A fresh exercise agreed on 18 of 24. Results matched across Linux and Apple silicon.

A length limit can count UTF-16 units on one side and characters on the other. An integer can also fit one end of a range and overflow the other. In the second exercise five examples expected a clear answer where the prototype reported an existing difference. One expected a new difference where it reported an existing one. Neither check met the rule for release.

## Rollback estimate withheld

A separate prototype estimated what it would take to return to the previous version. The first exercise matched 21 of 30 expected levels. A second author supplied 30 fresh examples. The revision matched 23. Problems included decimal columns, an expanded spelling of the same JSON field and a delivery split across several calls.

We also tried six independent examples at the lowest confidence level. The prototype recognized all three high-risk changes but assigned the wrong level to a feature flag declaration. Results agreed on both systems. We left the estimate out of the release.
