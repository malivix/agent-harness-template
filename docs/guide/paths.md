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
counters whose step moves toward a number on each pass.

The runner also recognizes common signs of a finite collection, such
as a Go slice, Python dictionary items, a Rust slice iterator or a
list of object keys in TypeScript. It uses the spelling of operations.
A custom method can have the same name and behave differently. A
collection supplied through a variable can still prompt a question.
Neither outcome proves whether the loop finishes.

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

## Which paths did the tests miss?

Suppose a function returns the same integer whether a comparison succeeds
or fails. Two passing tests could both take the same branch. The path
report shows which branch ran and lists the numbers of the missing paths.
Numbers start at zero and belong to this version of the function.

The example recorder accepts a standalone function with one signed integer
parameter. It handles a comparison against an integer with two explicit
literal returns, or the series of assignments shown below. It supports Python, Rust with `i32`, Go with
`package main` and TypeScript with `number`. Other shapes need their own
recorder. For example, put this in `src/choice.py`.

```python
def choice(x):
    if x > 0:
        return 2
    return 2
```

With `[[1, 2], [4, 2]]` in `tests/choices.json`, both inputs return the
expected value. Both take path 0. Adding `[0, 2]` covers path 1.

The example recorders come from the [source tree](../../tools/).
The installation archive leaves them out. For the later examples that
use a script in `tools/`, put that script and `record_paths.py` together
in your own `tools/` folder. Take both from the same trusted version.

Copy [the recorder](../../tools/record_paths.py) to `tests/record_paths.py`
from a trusted revision. It compares the original function, a fresh copy
and a copy that records the return taken in three temporary programs.
Supply up to 256 pairs of signed 32-bit integers. Use one report per function.

Follow the [report setup](project-settings.md#bring-a-report-into-the-measures).
Put these steps before the scheduled `measures` step in `harness/gates.toml`.

```toml
[[scheduled]]
id = "record"
program = "sh"
args = ["-c", "uv run --no-project tests/record_paths.py src/choice.py tests/choices.json > choice.counted.json"]
parser = "exit-code"
measure = "QM-01"

[[scheduled]]
id = "read-paths"
program = "harness"
args = ["adapter", "counted_copy"]
parser = "facts"
measure = "QM-01"
reports = ["choice.counted.json"]
report_only = true
```

Add both entries to `harness/quality.toml`. Use a free ID in both files.

```toml
[[row]]
qm = "QM-01"
step = "record"
tier = "scheduled"
mode = "gate"
stage = "gate"
threshold = "0"
direction = "down"
tool = "record"

[[row]]
qm = "QM-01"
step = "read-paths"
tier = "scheduled"
mode = "report"
stage = "report"
threshold = "0"
direction = "down"
tool = "record"
```

Run `harness verify record read-paths measures`. Ordinary verification
leaves both steps out.

The reader checks source and test file hashes, the Git revision, completed
tests, results and the order of the edges. It trusts the producer to report
actual executions. Never take a saved report from an untrusted change.
With missing evidence, the result stays open. Deletions can also leave it
open for other functions in that file. Missing numbers appear in up to 64
ranges. A path through incompatible conditions may never run.

## Did the tests take independent routes?

The same recording also gives basis path coverage. Consider this function.

```python
def rate(x):
    result = 0
    if x < 3:
        result = 1
    if x > 6:
        result = 2
    return result
```

With inputs 1 and 7, each comparison has been true and false. Neither
test sees the original 0 returned. The report shows 2 of 3 independent
routes. Adding input 4 takes the third route. Repeating test inputs
cannot raise the fraction.

The recorder accepts a series of up to 16 comparisons of the same integer
parameter. Each can assign a literal to the same local variable, which
starts with a literal and is returned at the end. Use one decision per
line with the assignment on its own line.

For each completed call, count how often each edge ran. The numerator
is the rank of those vectors. The denominator is the number of edges
minus the number of blocks plus two. The runner needs a graph in which
every block is reachable from entry and can reach the exit. It leaves
the result open on overflow or if the retained matrix needs more than
a million entries. An impossible route can keep the share below 100%.
The fraction carries no warning threshold.

## Did the tests run these steps together?

Use the same recording for two more fractions. The first counts prime
paths. These are routes with no repeated block except a possible return
to the start. A route counts only if it cannot be extended at either end
under that rule. A cycle starting at a different block counts separately.

The second fraction counts consecutive pairs of edges. Running the last
step of one call and the first step of another never earns a pair.
Going round a loop once can miss the pair that takes a second trip.

Each fraction shows how many of the possible routes or pairs the tests
ran. A path through incompatible decisions still counts in the total.
The runner leaves both fractions open above 64 prime paths, when there
is no pair to count or when it reaches the work limit.

## Which stretches ran together?

The [LCSAJ measure](https://www.qa-systems.com/wp-content/uploads/resources/2020/04/which-coverage-metrics-to-use.pdf#page=9)
tracks a straight stretch of code and the jump that ends it. The runner
uses blocks in source order. Each stretch starts at entry or where a
jump landed. It ends at a jump or exit. The result counts distinct
combinations of start, last block and destination.

For example, consider an optional assignment followed by a return.
Taking the assignment and reaching the return in sequence covers one
stretch. Skipping it covers two others. The first ends when the program
skips to the return. The second runs from the return to exit.

The same recording gives the share of those combinations that ran.
A change in how the source is laid out can affect the count. If the
runner cannot put the blocks in order, the share is unknown.

## Which values reached a read?

A test can run an assignment without using the value it wrote. For
example, if two decisions both set the result, the second assignment
can replace the first before the function returns. Try an input that
takes just the first decision.

The recording gives three fractions for local variables and parameters.

- **Definitions** counts writes that supplied a read out of all writes
  that can reach a read. A write that always gets replaced has no use.
- **Definition-use pairs** counts each write together with each read
  it can reach without another assignment to the same variable.
- **Routes to reads** counts the different ways to reach those reads
  from the write without a reassignment. A route can revisit its first
  block at the end. No other block can repeat.

A run round a loop can cover a pair even if it repeats too many steps
to count as a simple route. Each call starts fresh. The totals can
include routes that no input takes. The check does not follow aliases
or shared storage. Captured or skippable reads, uncertain writes,
a missing source for a value or no pairs to count leave the answer open.

## Did the tests skip and repeat each changed loop?

The loop check uses the same recording. It reports a missing case if
no test skipped the body or no test entered it at least twice. Running
the body once in each of two calls does not cover repetition. Entering
the body and immediately leaving with a break or return counts as one
pass. Skipping the whole statement does not exercise the loop test.

The example recorder accepts a single counter that goes down by one
while it is greater than an integer literal, then returns the counter.
For example, try inputs 0, 1 and 2 in this function.

```python
def drain(n):
    while n > 0:
        n = n - 1
    return n
```

The example accepts at most 65,536 passes across the suite. A custom
recorder can report nested loops. Each visit from outside starts a
new count. The check needs a single decision before each pass. More
complex conditions, fixed collection literals and loops that test
after the body can leave the result open. A missing case can be
impossible for the inputs this function accepts.

## Did a test use the exact boundary?

Suppose a function returns one number below 18 and another at 18 or
above. Tests at 17 and 19 visit both branches. They would miss a
change from `<` to `<=`. A test at 18 can catch that mistake.

With one comparison and two literal returns, the example recorder
identifies the suite as pairs of signed 32-bit integers. The runner
checks each input against the branch that ran and the result recorded
for that test. It checks which inputs were exactly at the boundary or
one unit to either side. The literal can be on either side of the
comparison. The recording contains no copy of the input values.

The check asks about a changed comparison when no test used its exact
boundary. Loop conditions do not count. A floating-point comparison,
more than one decision or a recording without the matching suite
leaves this question open.

In an independent trial on Linux and Apple silicon, the check caught
all five missing boundaries in each of five repetitions. All twelve
controls stayed silent every time. The examples covered all four
languages, both operand orders and the signed integer endpoints.
Twelve damaged reports earned no credit. The trial used small
standalone functions. We had no recordings from the public changes
in the [study](../research/paths-and-values.md).

## Untested ranges and outcomes

The same integer examples answer two more questions.

* `cell-table` checks a changed function, even when only a return value changed.
  It lists the ranges below, at or above the limit that no test
  reached. A value far below counts here even when the immediate neighbor
  did not run. An empty range beyond either signed 32-bit endpoint does
  not need a test.
* `branch-distance` lists missing outcomes of changed comparisons, nearest
  first, and gives each distance as a fraction.
  With `x > 4` and only `x = 3` recorded, the true outcome is two integer
  steps away. Its distance is 2/3. In general the distance is the nearest
  number of steps divided by one more than that number. The comparison
  ran directly, so no enclosing decision adds a step. Both outcomes
  observed means no question. An outcome outside the integer domain
  leaves the distance unknown.

These are weak signals for a single comparison with two literal returns.
They do not cover nested decisions, multiple limits or combinations of
parameters. A close result cannot show that the program can actually
receive such an input.

## Ranges chosen by the test author

For a single integer comparison with two literal returns, the test file
may supply inclusive ranges alongside its input and result pairs.

```json
{"cases": [[1, 2], [0, 3]], "blocks": [[-10, -1], [0, 0], [1, 10]]}
```

With a function that returns 2 for positive inputs and 3 otherwise,
`input-partition-coverage` reports two ranges tested out of three. The
first range has no example. The report names unused ranges by position
starting at one. With one input there are no other parameters to hold
fixed while testing each choice.

Use up to 256 disjoint, nonempty intervals of signed 32-bit integers.
Omit impossible ranges. An example in a gap, overlapping ranges or a
missing declaration leaves this result unknown. The reader runs no
predicates. The range declarations are part of the test file checked
against the recording. This is a weak signal for the declared choices
alone. It issues no trend warning.

## Untested routes

`open-path-ledger` shows which combinations of decisions a test missed.
Read the letters from the first decision to the last. For example, with
`x < 3` followed by `7 < x`, an input of zero follows `TF`. The two
untested routes are `FF` and `FT`. No signed integer can take `TT`, so
the report excludes it. The check considers the lowest input, every
literal and its next representable integer. Each comparison stays
constant between these points.

Use one comparison with two literal returns, or up to six successive
comparisons that set a single local result. They must all compare the
same unchanged signed integer input with literal integers. The check
leaves loops, compound expressions and more than 64 routes open.
Recording a route does not establish that the test made a useful check.

For a new file the check asks about every missing route. For an edit to
an existing function, save a recording of the same function and test
file from the merge base. During the same verification run, have the
trusted step write or restore it beside `run.counted.json` as
`run.counted.base.json`. A previously untouched file does not count.
List only the current report in the step.
Use the same recorder and target. The reader checks the older source
and test file against that revision. It marks an increase in the number
of untested routes. Missing history, different paths, multiple merge
bases or an incompatible recording leave the comparison unknown.

## Boolean decisions

Use `tools/record_decisions.py` in the same trusted step for small Boolean
examples. It accepts a single function with two to four Boolean parameters
named in order from `a` to `d`. Use a flat expression of two to four
operands with AND and OR in the usual precedence order. Only the exact
source form accepted by the example tool runs. For example, save this
function in `src/choice.py`.

```python
def choose(a, b):
    if a and b:
        return 1
    return 0
```

With `[["11", 1], ["10", 0], ["01", 0]]` in `tests/examples.json`, run
`uv run --no-project python tools/record_decisions.py src/choice.py tests/examples.json`
and save its output as a counted report. Each string gives the arguments
in order, one for true and zero for false. The last test supplies true
for `b`, but the program returns without reading it.

* `condition-coverage` reports three fractions. Here the tests saw four
  of four operand values. Adding both decision results gives six of six.
  Two of the four possible input combinations ran every operand. This
  last fraction is a lower bound. Skipped values earn no coverage.
* `mcdc-unique-cause` asks for two tests where changing just one input
  changes the decision. Here `11` and `01` show the effect of `a`.
* `mcdc-masking` allows other inputs to change too. Both tests must
  evaluate the input in question and give different decisions. Flipping
  just that input must change the decision for each test separately.

The last two checks use the Boolean values supplied by the test for the
comparison, including arguments that the expression skipped. They never
run skipped code. Repeated operands leave independence unknown. Declare
a critical function with `[[critical]]`, its `path` and its `function`
in `harness/declared.toml`. Other decisions with at least three operands
get information only. Smaller undeclared decisions stay open.
Each result covers its recorded suite for one function. A gap in another
function leaves the list incomplete, with confirmed findings still shown.

For each independence check, a separate operator ran five repetitions on
Linux and Apple silicon. Each repetition identified all five planted
faults and stayed silent on twelve controls across the four languages.
This earns medium confidence for these small pure functions. The three
coverage fractions are descriptive and carry weak weight.

## Which state changes did tests try?

`state-transition-coverage` checks an explicit table of allowed moves.
It lists allowed moves never taken, forbidden moves that succeeded and
forbidden moves nobody tried. A failed request leaves the state unchanged.
Even a request to stay in the same state needs a test.

Here is a two-state example. In `harness/declared.toml`, give the table
the unique name of a product function. The optional `type` field does
not select a function. Repeated names leave the check open.

```toml
[[states]]
name = "toggle"
allowed = [["off", "on"], ["on", "off"]]
```

Save this as `src/toggle.py`. Each row gives the responses to requests
in the order of the state names. One means accepted and zero means refused.

```python
def toggle(state, event):
    return [0, 1, 1, 0][state * 2 + event]
```

In `tests/toggle.json`, the first digit of a walk sets the initial state.
Later digits request destinations. The second string gives the expected
responses in order. This test tries all four pairs.

```json
{"states":["off","on"],"walks":[["00110","0101"]]}
```

Run `uv run --no-project tools/record_states.py src/toggle.py tests/toggle.json`
in the trusted recording step. Save the output in a fresh file ending in
`.states.json` for the same adapter as the path checks. Use one recording
per declaration. Keep the step and the check explicitly scheduled.

The helper accepts only the exact table forms in its `source` function
for Python, Go, Rust and TypeScript, two to four distinct states and at
most 256 requests. State names use up to 48 ASCII letters, digits or
underscores. Each must occur in the declared pairs. The reader checks
the order, source, test file and results of all three runs. An incomplete
recording leaves the result open.

Findings also show how many pairs of consecutive allowed transitions ran
in the same walk, without an intervening refusal. This extra count has no
threshold. A change to the tests alone can show a finding without marking
the unchanged function as worse. There is no claim about longer walks or
machines with hidden state.

A separate operator ran five repetitions on Linux and Apple silicon.
Each found all five faults across the four languages and kept all twelve
controls silent. The check earns medium weight for the table form above.

## Can a fallback be mistaken for an ordinary answer?

`fallback-looks-like-answer` asks about a changed integer fallback that
also occurred as a normal result. For example, a missing quantity might
give zero, and an actual count might be zero. A match asks for review.
It cannot tell whether the result was intended.

Save this example as `src/quantity.py`.

```python
def quantity(value):
    if value is None:
        return 0
    return value
```

With `[[null,0],[0,0],[4,4]]` in `tests/quantity.json`, the second
test shows that a normal result can match the fallback. Without that
test, the missing input alone cannot establish a match. Without any
normal results the site stays open.

Use `uv run --no-project tools/record_fallback.py src/quantity.py tests/quantity.json`
in the trusted step. Save the output in a fresh file ending in
`.fallback.json`. Use the same explicit schedule as the other recordings.

The helper accepts a single optional integer function in the exact Python,
Go, Rust or TypeScript form in its `source` function. It uses an explicit
missing value, a presence flag, `unwrap_or` or `??` respectively. Compare
only signed 32-bit integers. A new mark requires a known base. When the
previous function does not match the same form, the age stays open.
This weak check cannot infer which values were approved in the task.

## Does work grow faster as the inputs grow?

`property-test-growth` compares a measured block of work at the merge
base and in the current version. A slope near one means the count roughly
doubled when the input size doubled. Near two means it roughly quadrupled.
An increase above 0.5 raises a question. This is a weak signal about
the chosen work block. Elapsed time and overall program cost can differ.

For an example, use the same test file in both versions.

```json
{"sizes":[2,4,8,16,32,64],"seeds":[1,3]}
```

The example recorder checks that a function returns the larger of the seed
and the largest index. It accepts the constant, single-pass and repeated-pass
forms in `tools/record_growth.py` for Python, Rust, Go and TypeScript.
It counts how often the marked calculation runs in a disposable copy.
The following Python form takes one pass.

```python
def largest(size, seed):
    value = seed
    for i in range(size):
        value = max(value, i);
    return value;
```

Use the same recorder and toolchain on each checkout. For example, run
`uv run --no-project tools/record_growth.py src/largest.py tests/sizes.json`
on each version. Save both outputs afresh during the trusted recording
step. For a report called `largest.growth.json`, put the previous output
beside it as `largest.growth.base.json`. List just the current report
for the adapter. Keep this check explicitly scheduled.

Each size doubles and every seed runs at every size. Use at least three
sizes, up to 128 for the example recorder. Each measurement must be
positive. For each size the check keeps the largest measured count.
It takes the larger half of the sizes, rounded up, and fits a line to the
vertices of the upper boundary of the log counts against log size.

Only changed product functions are shown. Missing or stale evidence,
different seeds or results, an ambiguous function name within the file,
a moved file and multiple merge bases leave the comparison open. A trusted test hook
can supply counts for other properties using the same recording format.
The hook must count comparable work on both versions. The runner checks
the records and reads the two revisions. It never runs a reported command.
