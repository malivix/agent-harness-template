**runs-in-the-ledger**

Proposed, 2026-12-28. Measures about past runs read the ledger and not the store: the store holds only what can be computed again, and a run cannot. A `run` record has optional fields for that: the Git tree of the files, the time of each step, whether a build folder is new, and the compiler. A field that is missing makes a measure unknown for that run and never 0. Git computes the tree beside the run, with a copy of the index, and there is none when a file changed meanwhile. A reader takes the last 1 MiB. Nothing is deleted.
