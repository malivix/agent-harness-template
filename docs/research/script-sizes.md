# Initial script size checks

On 31 December 2026 the optional script size comparison met the medium evidence rule for repeated builds. It checks changes in the first JavaScript downloads for each declared page. See [project settings](../guide/project-settings.md#check-how-much-javascript-a-page-loads) for the inputs.

## What ran

An independent author supplied five different faults and twelve clean variants in TypeScript. Each had a previous version and separate allowances for raw and compressed growth. The scoring program was fixed before opening the examples. Each pair was built from fresh source copies five times on Apple silicon and five times on Linux ARM64. Each build used esbuild 0.27.4 with bundling and minification enabled. Each system used its own gzip with the same options on both sides.

For each pair we compared the actual file length and the length of the compressed output with the values in the profile. We checked the list of overruns from `harness verify builds measures` against those sizes and the earlier allowances. No application code ran.

| Change | Result on each system |
| --- | --- |
| The whole color catalog shipped | Both sizes exceeded their limits in every run |
| A long repeating banner shipped | Only raw size exceeded its limit in every run |
| Distinct labels replaced repeated placeholders | Only compressed size exceeded its limit in every run |
| Extra formulas ran on every input | Both sizes exceeded their limits in every run |
| A table replaced a calculation | Both sizes exceeded their limits in every run |
| Twelve clean variants including a renamed import, unused code and a smaller package | No warnings in sixty runs |

A separate experiment used two pages with a common chunk. It checked the exact files and sizes against two, three and four best merge bases. Conflicting allowances for one page left the other page measurable.

A separate test of the report reader rejected all ten faulty replies on each system. They covered empty, late, truncated and incomplete reports, wrong commits and requests, an unrequested entry, an always-positive answer, a reused answer for two different examples and an omitted result. An interrupted run stayed open. A partial reply preserved the known value and named the missing one.

## Limits

Repeated builds check consistency. They do not add new kinds of examples. Counting each form once gives five of five faults found and zero of twelve clean variants flagged. The one-sided 95% binomial limits are about 55% for the lower bound on detection and 22% for the upper bound on false alarms, assuming independent forms. The examples were chosen deliberately, so these numbers cannot predict rates on ordinary projects.

The comparison relies on a trusted build to name the initial modules and supply matching settings. The trials did not measure browser behavior, deferred downloads, other bundlers or the usefulness of warnings in real changes.
