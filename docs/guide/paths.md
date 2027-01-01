# How many paths does a change add?

Run `harness verify measures` to see the Ball-Larus path count for a changed
Go, Python, Rust or TypeScript function. Ordinary verification leaves it out.

Six consecutive yes-or-no decisions can give 64 paths. A seventh can raise
that to 128. The runner marks a new or increased count above 64. If a
function already had 128 paths, a drop to 96 stays unmarked.

The count includes short-circuit choices. A loop ends a path each time it
goes back to a decision still active in the walk. Counting starts again at
that point. This keeps the count finite without guessing how often the loop
runs. At 2^63 paths the runner gives a lower bound. If both counts reach that
limit, the comparison is unknown.

Repeated conditions may rule out some combinations. The graph can also miss
implicit exits. Use the number to find decisions worth reviewing. It cannot
tell you which paths your tests ran.

## Which assignments can affect a read?

The same command gives two counts for local variables. Suppose either arm
of a branch assigns `x` and the next line returns `x + x`.

- **Dep-degree** counts four pairs. Each read of `x` can see either assignment.
- **Oviedo data-flow complexity** counts two incoming definitions. Both reads
  are in the same straight line of code, so each assignment counts once there.
  The report gives the number of control flow edges separately.

A parameter starts in a separate entry block. A loop can carry a value back
to its own block. That pair counts for dep-degree, but the definition comes
from inside the block. The analysis follows named locals. It can miss writes
through aliases and pointers. A captured read leaves the count unknown.

A mark needs an increase above the 95th percentile. The runner compares a
stable sample of up to 2,000 functions and needs at least 200. It also checks
changed functions outside the sample. If an unknown count could change the
decision, the comparison stays open.

## How many variables overlap?

For each statement the runner counts how many local variables are between
their first and last mentions, including both ends. It reports the mean
over the function. Reading a name twice on the same statement counts once.
A parameter starts at its first mention in the body.

The mean gap tells you how many statements lie between successive mentions
of a variable. Two mentions on adjacent statements have a gap of zero.
If no variable appears on two statements, there is no mean gap.

The mark compares the mean number of overlapping variables with the 95th
percentile of the same sample. This comparison needs no increase. A branch
can skip a use, so this estimate can overstate how many variables a program
needs at once.

## What does the function do with its parameters?

The Chapin Q estimate gives more weight to a parameter that controls a
decision than one that the function simply passes to another call.

| Strongest use | Weight |
| --- | ---: |
| Controls a branch or loop | 3 |
| Gets assigned a new value | 2 |
| Contributes to an expression or return value | 1 |
| Goes directly into another call as an argument | 0.5 |
| Unused | 0 |

Expanding a list into separate arguments counts as an expression.
Each parameter counts once. The result is the square root of the sum of
these weights. The report shows the number of parameters in each used
category. A mark needs an increase above the 95th percentile of the sample.
The estimate follows local uses. It cannot see what another function does
with an argument.

## Where do jumps cross?

The knots check counts pairs of jumps whose line ranges cross. A jump
from line 3 to line 8 crosses one from line 5 to line 11. Moving either
jump in the opposite direction gives the same count. Nested jumps and
jumps sharing an endpoint add nothing.

The check follows explicit `goto`, `break` and `continue` statements in
blocks reachable from the start of the function. It uses their written
targets, even when cleanup runs on the way. A loop with no such statement
adds nothing. Putting statements on one line can change the count.

A mark needs an increase above the 95th percentile of the sample. Use
it to find code that may take extra care to follow.

## How much branching remains after simplifying the flow?

Essential complexity starts at one. The check simplifies straight runs,
choices whose arms all rejoin, and loops with a single test. It repeats
this from the inside out. Each remaining two-way decision adds one.

A loop with a condition at its start and an extra exit in its body can
leave two decisions, for a value of three. An early exit may make the
code clearer. Inspect the change before deciding whether to rewrite it.

The report marks an increase over the previous value. A reachable block
with no way to the exit leaves the value unknown. The graph may omit
an exception that leaves a call.

The reduction follows section 10.2 of
[NIST Special Publication 500-235](https://nvlpubs.nist.gov/nistpubs/Legacy/SP/nistspecialpublication500-235.pdf).

## Which decisions affect calls between functions?

Module design complexity, or iv, starts at one for a function. A branch
choosing between two project calls adds one. A branch that only sets
the price passed to a shared call leaves the value at one. A loop can
make a call run again, including a call in the loop test.

The report marks an increase above the 95th percentile of the sample.
Alongside each value, S1 shows one plus the sum of the extra choices
across the project. S1 stays unknown if the sample leaves functions out
or a function lacks a reliable value. It has no separate threshold.

The check uses the project's names and imports. It treats an undeclared
name with no matching project declaration as external. A callback with
no known target leaves the value open. Calls to methods on unknown
types can also leave too few reliable values to settle the percentile.

Creating a closure does not count as running its body. Python evaluates
default arguments at creation, so a call in a simple default counts then.
A complicated branch may use up the work budget before the check can
settle it.

The calculation follows the design reductions in section 7.4 of
[NIST Special Publication 500-235](https://nvlpubs.nist.gov/nistpubs/Legacy/SP/nistspecialpublication500-235.pdf).

## What limits this loop?

The optional check asks about a new loop when it cannot see a limit.
For example, it asks about a countdown that skips the decrement on
one branch. It recognizes simple literal ranges, list literals and
counters whose step moves toward a number on each pass. It cannot
prove that the loop finishes. A custom iterator, a break inside the
body or a limit read from a setting may still prompt a question.

A standalone `# harness: server loop` in Python or
`// harness: server loop` in Go, Rust or TypeScript marks an intentional
service loop. Put it immediately above that loop or above the function
to mark its first loop. One comment covers one loop.

The check compares loop headers within matched functions. It also
checks loops outside functions in the same file. Removing the step
from a recognized countdown can raise a new question. A body edit
that leaves the same unrecognized header in place will usually keep
the earlier question.

## Where does a parameter pass straight through?

A function may take a value just to pass it to the next function.
If three or more calls in a row do this, the optional check shows
the first function and the number of calls. It marks a new chain in
a changed file. A move alone need not make a chain new.

For example, if `open` passes a setting to `start`, which passes it
to `load`, which passes it to `read`, the chain has three calls.
Using the setting in `start`, changing it or passing it twice breaks
the chain. Calls within a cycle add no length.

The check needs an unambiguous project function and a known argument
position or keyword at each step. A callback, an expanded argument
list or an unchanged function outside the sample can leave the result
open. Forwarding a value can be intentional.

## How much work do the results share?

For each value a function returns, the check follows the assignments
and conditions that can affect it. Those statements form a slice.
If a function calculates two totals independently and then returns
them together, the slices may share only the return statement.

- Tightness is the fraction of body statements in every slice.
- Coverage is the average fraction in one slice. The report also gives
  the smallest and largest fractions.
- Overlap is the average fraction of each slice shared with all the others.

The optional check marks a fall in tightness below the fifth percentile
when it has at least 200 functions for comparison. The check gives a
single result a value of one by convention.

It counts the positions in a returned tuple, a Go return list or a
TypeScript array literal. Each return statement contributes to every
position. Assignments used by just one position count only for that
one. The check follows local variables. It does not look inside calls
or trace values through pointers. Unclear result counts or control
flow can leave the answer open.

For the formulas, see the discussion of Ott and Thuss in
[Green and colleagues, section 3](https://uhra.herts.ac.uk/id/eprint/12083/1/slice-based-cohesion-and-coupling-metrics-intro.pdf).

## Does a helper repeat a caller’s rule?

Suppose a private discount calculation returns zero when an order
contains fewer than five items. Every caller already returns early
for orders of that size. The optional check asks whether the repeated
condition is intentional. It compares the tests, even when the value
has a different name in each function. It does not compare the amounts
returned or recommend deleting either check.

The check recognizes simple comparisons with nonnegative integers
and common empty collection tests at the start of a private helper.
It looks for a matching early return on every way to every known
direct call. A reassignment, a callback or an unresolved caller can
prevent the question. It skips public entry points. It cannot see
every indirect change to a value or every call made from outside
the project.

## Which shared values can a function change?

Suppose a module defines a table and a scale factor. A function
adds an entry to the table and reads the scale factor. The optional
check names the table and shows that functions appear to change
one of the two bindings. A binding is a name for a value. Repeated
writes to the same table count once.

The check marks a new binding. Adding a writer to an existing table
leaves the table old. It looks at variables and constants at the top
level of each changed file. A local variable with the same name can
hide a module variable. A Rust constant supplies a value at each use,
so only a static can count as shared storage in Rust.

The check recognizes direct assignments and familiar operations such
as appending to a list. A method can have another meaning, and a table
can be filled only once. Writes through another name, in a nested
function or in another file can be missed.

## Did Clippy report a lock guard across a wait?

A Rust function can keep a lock while it waits for another operation.
The optional check compares the number of active
`clippy::await_holding_lock` warnings per file. If the count rises,
the report points to one warning, preferring a changed line. A new
warning can replace an old one without changing the count.

Use the [report steps](project-settings.md#bring-a-report-into-the-measures)
in the `scheduled` group. If `lint` writes the reports and `lint-report`
reads them, run `harness verify lint lint-report measures`. Supply
the Clippy SARIF report and its merge base report in the same run.
The reader needs a successful Clippy invocation, project-relative
Rust paths such as `src/lib.rs`, and a line for each warning. A clean
report must list the enabled rule and an examined Rust file. A missing
base leaves the comparison open.

The runner does not launch Clippy for this check. Clippy can still warn
after an explicit drop. The count cannot tell whether a task blocked.
It covers Rust awaits only.
