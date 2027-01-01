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
the `measures` step in the same run. Ordinary projects need no prover.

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
