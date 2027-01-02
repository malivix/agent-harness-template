# What changed in recorded operations?

Use a trusted local test to write a complete observation for the
current revision and each best merge base. Run the test and a
report-only step alongside `measures`. Set the report step's program
to `harness`, its arguments to `["adapter", "operations"]` and its
parser to `facts`. List the generated paths in `reports`. Select the
steps explicitly, for example `harness verify record read-operations measures`.
Keep these steps out of ordinary verification. The reader works offline.

Use the actual Git revisions in the [example format](../../fixtures/measures/operations/consumer-lag-slope/cases.toml).
Supply one matching report for the question. Include the producer and
its version. Mark each window and the entire report complete only after
checking every sample. Missing observations or an unmatched revision
leave the comparison open.

## Is a queue falling behind?

Write `out/tasks.lag.json` and list it in the report step. Supply a
public queue label and pairs of elapsed time and lag, both in whole
milliseconds. Start at zero and end at the declared window duration.
For example, the series `[[0,0],[10000,1000],[20000,2000]]` shows
one additional second of delay for every ten seconds of elapsed time.

- Use the same queue and duration on both sides. Take 2 to 512 samples
  in strictly increasing time order. Different gaps between samples are
  allowed. The duration must fit in 2,147,483,647 milliseconds. Lag can
  range from zero to 4,294,967,295 milliseconds.
- If the observation restarted, set `reset` to true. A reset or a missing
  time makes the result unknown. The reader cannot infer a reset from a
  falling value alone.
- The slope is the median change in lag per second across all pairs of
  times. For an even number of pairs it averages the middle two slopes.
  A positive slope means growing lag. A temporary spike can drain away.
- End lag is the last reading in milliseconds. It has no separate limit.
  Check whether work was arriving. If the event clock stands still,
  a quiet queue may look late.
