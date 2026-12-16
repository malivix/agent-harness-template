# Does one Cargo call for all changed packages save time?

Status: **Proposed**
Owner: agent
Date: 2026-12-16

Compare with one call per package. Do both find the same faults?

**Rule, set before the runs.** Add an opt-in batched key only if the median warm saving
is 20 % or more and fault detection is identical. If not, write a docs note only.

[V: paired runs, Low] Medians of six runs in seconds, with the range, for 24 synthetic packages.
Saving is the median of (serial − batched) / serial per run. The last column uses four packages.

| Step | Scenario | Serial | Batched | Saving | Fault found, serial | Fault found, batched | Saving, 4 packages |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| check | Cold | 1.96 (1.92–2.12) | 0.34 (0.32–0.38) | 83 % | – | – | 53 % |
| check | Warm, no change | 0.60 (0.58–0.65) | 0.03 (0.03–0.03) | 95 % | – | – | 73 % |
| check | Warm, one package edited | 0.63 (0.60–0.65) | 0.06 (0.05–0.06) | 91 % | – | – | 61 % |
| check | One fault (E0425) | 0.63 (0.62–0.64) | 0.06 (0.06–0.07) | 90 % | 6/6 | 6/6 | 55 % |
| check | Call to a gated function | 0.67 (0.66–0.69) | 0.06 (0.06–0.06) | 91 % | 6/6 | 0/6 | 67 % |
| test | Cold | 7.74 (7.70–11.53) | 4.52 (4.42–7.32) | 43 % | – | – | 36 % |
| test | Warm, no change | 0.69 (0.67–0.71) | 0.11 (0.10–0.11) | 84 % | – | – | 58 % |
| test | Warm, one package edited | 0.93 (0.90–1.04) | 0.34 (0.20–0.36) | 63 % | – | – | 23 % |
| test | One failed test | 0.90 (0.89–0.90) | 0.34 (0.21–0.34) | 62 % | 6/6 | 6/6 | 15 % |

## Conclusion

Saving: met. Each warm cell saved 63 % or more.

Detection: met for a fault that does not depend on features. Not met for the gated call.
A batched call builds the shared library with all features of the selected packages.
Thus a package without the `active` feature compiled a call that needs it. The serial call reported E0425.

**Result.** The rule is not met. Add no batched key.
One call per unit stays the default, because it keeps the features of each unit.
A project that accepts this risk can write a step without `{packages}`. That step runs once.
A pilot showed the miss before the timed runs. The rule itself did not change.

## Limits

- The packages are very small.
- With four packages, the saving for a failed test was 15 %.
- One macOS host, load average 6 on 12 CPUs. One cold test run was 50 % slower.

## How to repeat

```sh
export RUSTUP_HOME="$(rustup show home)"
python3 -I -B tools/probe_cargo_workers.py --batched 6 --packages 24
```

Raw records: `.artifacts/batched-cargo/`.
