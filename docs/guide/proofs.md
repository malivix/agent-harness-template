# What changed in a Rust proof?

Run `harness verify measures` for the written counts. The runner counts lines
with tokens in top-level Rust functions, from the start of the declaration
through its closing brace. It skips blank lines and lines containing only
comments. A line with two functions of the same kind counts once.

A function with an explicit `#[kani::proof]` counts as proof code. Test
functions, methods and functions inside a module block do not enter the
product count. Two proofs that call the same product function in the same
file name one target. The runner looks for unqualified calls, including
calls inside assertions. It skips calls in nested functions and ignored
proofs. A local binding can hide the intended target. A name match cannot
tell you that the proof passed.

## New assumptions

A project with a trusted proof step can also check whether a proof now
ignores an obligation or assumes more than it used to. The step writes
one fresh file ending in `.proofs.json`. Run `harness adapter proof_files`
as a report step with parser `facts` and that file in `reports`. Include
the `measures` step in the same scheduled group. Select that group
explicitly. Ordinary verification skips the proof inventory.

The report is a project summary of a completed Kani run. Use the checked
commit ID for `tree`, a project-relative path, the first declaration line
after the attributes and the SHA-256 of the entire source file. Replace
the two placeholder strings below.

```json
{
  "format": 1,
  "tree": "<commit ID>",
  "tool": "kani",
  "version": "0.69.0",
  "complete": true,
  "proofs": [
    {
      "path": "src/lib.rs",
      "name": "check_size",
      "line": 7,
      "state": "passed",
      "source": "<64 lowercase hexadecimal digits>"
    }
  ]
}
```

Include each proof once. Use `passed`, `failed` or `ignored`. A failed
proof still ran. The prover reports the failure separately. A missing
declaration, a changed source digest or a mismatch with `#[ignore]` leaves
the comparison open.

The runner checks calls, macros and attributes named `assume`, `axiom`,
`sorry`, `admit` or `trusted`. It compares the proof name, path and argument
tokens at every merge base. Moving a call within the same proof or changing
its spacing keeps the match. A new copy or different argument can raise a
finding. Moving a proof to another file can also raise one. Review the
change before drawing a conclusion. Aliases, macros that generate proofs
and assumptions inside libraries need separate review.

## How far did the model checker get?

For a TLC model, a trusted step can write a fresh `.model.json` report.
Use `harness adapter formal` with the `facts` parser and list the report
in `reports`. Run the step together with `measures`. Use the complete
standard output from TLC 2 with coverage enabled. The adapter starts no
programs.

```json
{
  "format": 1,
  "model": "Count",
  "actions": ["Advance", "Stay"],
  "head": {
    "revision": "<checked commit ID>",
    "output": "<TLC output for the change>"
  },
  "bases": [
    {
      "revision": "<merge base commit ID>",
      "output": "<TLC output before the change>"
    }
  ]
}
```

The runner reports generated states, distinct states and the number
still in the queue. With *g* generated and *d* distinct states the
estimate for a missed state is *d* × (*g* − *d*) / 2^64. The estimate
is approximate. Look for an outstanding queue or an estimate above
one in a million. A state count needs only the current run. Supply
empty arrays for `bases` and `actions` if you have no action comparison.

For the comparison, name every transition action once. The initial
predicate must be called `Init`. Leave it out of the list. Both runs
must finish with an empty queue, one coverage table for the model and
counts that agree with the state totals. A transition that revisits
an old state counts as used. An action with zero uses appears in the
report. A missing entry leaves the comparison open. A complete run
cannot tell you how often the action occurs in production.

## How many questions got an answer?

Use the same `formal` step for two more kinds of report. The runner
checks a list of expected identifiers against the actual results.
Leave an interrupted run incomplete. A missing result or duplicate
identifier leaves the whole comparison open.

A `.queries.json` report compares Z3 queries for Python or Rust at
the checked revision and one merge base. A satisfiable or unsatisfiable
answer counts as answered. A timeout or unknown answer counts as
unanswered. A change from one unanswered question to two out of the
same ten raises the reported share from 10% to 20%.

```json
{
  "format": 1,
  "name": "pieces",
  "language": "python",
  "tool": "z3",
  "version": "5.5.0.0",
  "settings": "<SHA-256 of the common settings>",
  "ids": ["low", "high"],
  "head": {
    "revision": "<checked commit ID>",
    "complete": true,
    "results": [
      {"id": "low", "status": "unsat"},
      {"id": "high", "status": "timeout"}
    ]
  },
  "bases": [{
    "revision": "<merge base commit ID>",
    "complete": true,
    "results": [
      {"id": "low", "status": "sat"},
      {"id": "high", "status": "unknown"}
    ]
  }]
}
```

A `.repeats.json` report uses the same structure with `rust` as the
language, `kani` as the tool, the matching version and an empty `bases`
array. Use at least two distinct seed or renaming identifiers. Record
`passed` or `failed` once for each. The displayed fraction gives the
passes among these repetitions. It carries no trend mark.

The trusted step must keep the workload, tool version and settings
consistent across runs. A summary of passed proofs alone cannot supply
the list of solver questions.

## Did the proof check the intended result?

A trusted project step can record one functional check per report. Feed
the reports to the `formal` adapter. Use a unique target name for each
loop check. The step must select the same function and property, with the
same settings, at the checked revision and its one merge base.

| Report ending | Question | What the step runs |
| --- | --- | --- |
| `.symbolic.json` | Did a concrete input repeat the failure? | A single Python PEP 316 condition with CrossHair 0.0.119 or a Rust assertion with Kani 0.69.0 |
| `.bounds.json` | Did the loop finish within the chosen bound? | Kani with unwinding checks enabled |
| `.premise.json` | Could any input reach the assertion? | Kani with one `kani::cover!(true, "input reached")` just before the assertion, after all assumptions |

Write a JSON object with these fields.

- Set `format` to 1. Give the target `name`, project-relative `path`,
  `language` (`rust` or `python`), `tool` (`kani` or `crosshair`), exact
  `version` and a 64-digit hexadecimal digest of the common `settings`.
- For a loop give a positive integer `bound` and set
  `unwinding_assertions` to true. For the other reports leave out
  `bound` and set the flag to false.
- Give one run in `head` and one in the `bases` array. Each run has the
  full commit ID in `revision`, the assertion or cover `line` starting
  at 1, the exit `code` and unedited standard output in `output`.
  Use Kani standalone with concrete playback printed, or CrossHair with
  `--report_all`. If CrossHair prints an absolute path, also record the
  absolute checkout directory in that run's `root`, without a trailing
  slash. The remaining path must exactly match `path`. Omit `root` for
  relative paths and for Kani. Keep machine paths local.
  Set `finished` only for a complete run. Set `replayed`
  only if the step separately ran the concrete input and reproduced the
  failed assertion.

The runner checks the output and trusts the step for the selected inputs,
settings and replay. It never runs code from a report. A missing replay,
an unresolved condition or an incomplete loop on either revision leaves
the answer open.
The profile keeps the requested loop bound beside the result. A completed
check applies within that bound and the tool's model. An unreachable
premise counts only when the assertion was unreachable too.

## Can an old caller still use the function?

A `.contract.json` report asks two questions. Does the function now reject
an input it used to accept? For inputs both versions accept, can it now
return a result the old contract ruled out? The runner checks each witness
against the conditions. It trusts the producer for the translation from
source and the solver for answers that say no witness exists. An explicit
breaking commit puts the change in `declared_breaks` in the profile.

Use `format` 1, `tool` set to `z3`, `version` set to `5.5.0`, a target
`name`, `language` (`rust` or `python`), relative source `path` and
one-based `line`. Give the current contract in `head` and its previous
version in the single-element `bases` array. Each has a `revision` commit
ID and three conditions.

- `pre` lists conditions on input `n`.
- `post` lists conditions on `n` and result `r`.
- `flag` either requires a Boolean input `b` to be true or false, or is
  null when either value works.

Each list contains 1 to 64 predicates, all required. A predicate
`[a,c,k,op]` compares `a*n + c*r` to `k` with `lt`, `le`, `eq`, `ge` or
`gt`. Use signed 32-bit coefficients and set `c` to zero in `pre`.
The solver uses mathematical integers. Use this representation only where
it describes the source semantics, including the absence of overflow.

In order, write two entries in `questions`. Each has the solver `input`,
`status` and `witness`. For `sat` the witness is `[n,r,b]`, using signed
64-bit integers and a Boolean. For `unsat` it is null. Other answers leave
the comparison open.

Build the input with LF line endings, including after the last line.

```text
(set-logic QF_LIA)
(declare-const n Int)
(declare-const r Int)
(declare-const b Bool)
(assert QUESTION)
```

Replace `QUESTION` with `(and OLD_PRE (not NEW_PRE))` for the first check
and `(and OLD_PRE NEW_PRE NEW_POST (not OLD_POST))` for the second.
Expand each list to `(and P1 P2 ...)` in order. Include `b` or `(not b)`
first in the precondition if required. For each predicate use
`(OP (+ (* A n) (* C r)) K)` with the corresponding SMT operator
`<`, `<=`, `=`, `>=` or `>`. Write negative numbers as `(- 1)` and
separate terms by one space.

## Did the properties notice a change?

A project step can try small edits to a changed Rust function in disposable
copies. Run the same Kani assertions before editing and after each separate
edit. Write one `.spec.json` report per function and ask for the `formal`
adapter in the scheduled tier. A statement appears when every tested edit
passed every declared property. One replayed failure shows that a property
noticed the edit.

Set `format` to 1, `tool` to `kani` and `version` to `0.69.0`. Supply the
function `name`, relative Rust source `path`, full commit `revision` and
the common `settings` digest. The step owns the choice of statements,
edits and properties. Set `complete` only after accounting for all of
them. Keep each assertion in the same source file at the same line across
edits.

- Give the successful original checks in `baseline`. Each has a unique
  proof `name` and a `run` in the same format as a functional check above.
- Give one entry in `statements` per source `line`. List the planned edit
  IDs in `planned` and include one record for each in `edits`.
- Give each edit its `id`, `state` and `results`. A `tested` edit needs a
  result for every original assertion in the same format as `baseline`.
  An `invalid` edit failed to build. An `equivalent` edit has the same
  effect as the original. Give these two states an empty results array.
  An `unfinished` run leaves the answer open.

Unrecognized equivalent edits can make the properties look weaker than
they are. Review the edit before adding an assertion.
