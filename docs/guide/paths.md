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
