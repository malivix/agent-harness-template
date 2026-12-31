# Which release warnings helped reviewers?

[Use the optional checks](../guide/project-settings.md#check-workflows-build-files-and-text-colors)

**Review mutable build references first.** Reviewers found 59 of 60 warnings about actions and images useful in the main sample. The other warning concerned a step whose trigger did not supply the input it needed. A moving tag is a reason to check whether the project intends to follow later versions.

**Check whether the colors actually apply to text.** The main sample had three rated color pairs. Two were useful. The third applied a text rule to a horizontal line. We kept that wrong rating. After the trial, we changed the runner to keep the ratio for plain HTML breaks and separators without applying the default text warning. Mixed selectors and explicit project limits still get checked. The static check can still report pairs that do not appear on screen, even for an unchanged rule in an edited sheet. The targeted samples together had 52 useful and five unhelpful color warnings, including styles used as test data.

**Use package dates with care.** In targeted maintenance work, 31 of 40 warnings about a growing publication gap helped reviewers. Only eight of 40 warnings about an older package added as a direct requirement helped. A recent release may have been unavailable at the time, outside the permitted version range or unsuitable for the project.

## How much the readers agreed

Two independent agent reviewers rated all 63 selected findings from the main sample. They agreed on every one, with 61 useful, one true but unhelpful and one wrong. A different pair reviewed all 137 targeted findings. They agreed on 111, with Cohen’s κ of 0.51. A third reviewer settled the 26 disagreements. That left 91 useful, 46 true but unhelpful and none wrong in the targeted sample.

Agreement was weaker for package dates. The first two readers agreed on 28 of 40 growing gaps (κ −0.05) and 26 of 40 older direct requirements (κ 0.32). Treat the usefulness estimates for those checks as provisional. Both readers agreed on all 57 targeted color judgments. Independent reviewers using the same model can share blind spots.

## How we chose the changes

The main sample shows what the optional checks could observe in ordinary changes. We fixed a random order of changes from 40 public Go, Python, Rust and TypeScript projects and tried 125 first-parent changes per project. We excluded earlier study revisions. A separate set of 320 changes had no recorded reversion or repair to those lines in the following 90 days. Some of those changes could still contain mistakes.

The checks read the committed files and settings. We ran no code from the sampled projects. A separate reader captured just the selected checks. Its results matched the command on a control. Many checks need declarations, tool reports or publication dates that source history alone cannot supply. A missing result says nothing about the quality of that change.

The main sample yielded too few distinct findings to examine 200. We therefore looked separately at changes to color declarations, new package choices and changes to locked versions. Those results describe selected maintenance work. They do not estimate how often a project will get a warning. A narrower follow-up looked for literal color pairs in changed rules and for package records in additional ecosystems. We also selected a separate group of public Rust projects.

For colors we required the changed lines to touch the reported rule and excluded repeated observations of the same declaration. For packages we compared the actual old and new revisions using the same public release histories collected on 31 December 2026. A version can be old on the observation day even if it was current when the change was written. A longer gap does not by itself establish that an upgrade is compatible.

We kept only findings the runner classified as worse than the earlier version. We discarded repeated keys within each project and check, limited every check to 60 findings across all groups and kept the comparison changes separate. The people who maintain the sampled projects did not grade the findings. The ratings remain provisional until the owner checks an independent selection of 30. No confidence level changed because of this sample.

## What we could read

We read 4,998 of 5,000 main changes. The other two lacked earlier Git history. All 320 comparison changes were readable. At least one warning appeared on 59 main changes and seven comparison changes. A single change could yield several warnings, and the same warning could recur in several changes.

The first targeted sample covered 200 stylesheet changes and 244 distinct Rust package changes. One stylesheet read failed. We excluded 62 package changes because the disposable settings would have overlapped project files. Follow-up samples covered another 100 stylesheet changes and 115 changes to JavaScript or Python packages. We replaced the first package replay after noticing that generated verification files could enter later checks. We excluded five reports larger than 512 MiB. A separate set covered 364 distinct Rust package changes. All 102 Rust changes that had produced package warnings gave the same package results in fresh copies with generated paths excluded.

The first Rust sample had public histories for all 368 requested packages and the additional group for all 312. The follow-up had histories for 77 of 112 JavaScript packages and four of five Python packages. A missing publication history leaves a gap.

The checks for new dependency decisions and inventory coverage did not produce enough real findings to judge their usefulness. The other checks without ratings also lack that evidence. Separate controlled tests can establish that a comparison works on particular inputs. They cannot establish its usefulness in a real project.

## Findings from real changes

Two readers judged each finding independently in different random orders. Each saw the warning, nearby source and part of the change. A third reader resolved disagreements without seeing the earlier grades. Agreement and Cohen’s κ describe the first two readers. The ranges are 95% Wilson intervals. A dash means there was no denominator or κ was undefined.

The original sample used a fixed random order. The other samples deliberately favored changes with relevant files or public release dates. They cannot establish how often a warning occurs across projects. Findings in one project may be related. Only the original sample contributes to the rates on changes below.

| Sample | Check | Rated | Useful | Unhelpful | Wrong | Disagreed | κ |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Original sample | contrast-ratio | 3 | 2 (20.8–93.9%) | 0 (0.0–56.1%) | 1 (6.1–79.2%) | 0 | 1.00 |
| Original sample | pinned-actions-images | 60 | 59 (91.1–99.7%) | 1 (0.3–8.9%) | 0 (0.0–6.0%) | 0 | 1.00 |
| Targeted changes | contrast-ratio | 43 | 41 (84.5–98.7%) | 2 (1.3–15.5%) | 0 (0.0–8.2%) | 0 | 1.00 |
| Targeted changes | technical-lag | 4 | 3 (30.1–95.4%) | 1 (4.6–69.9%) | 0 (0.0–49.0%) | 1 | 0.00 |
| Targeted changes | version-from-memory | 8 | 1 (2.2–47.1%) | 7 (52.9–97.8%) | 0 (0.0–32.4%) | 2 | 0.33 |
| Reserve changes | contrast-ratio | 14 | 11 (52.4–92.4%) | 3 (7.6–47.6%) | 0 (0.0–21.5%) | 0 | 1.00 |
| Reserve changes | technical-lag | 3 | 1 (6.1–79.2%) | 2 (20.8–93.9%) | 0 (0.0–56.1%) | 2 | -0.50 |
| Additional projects | technical-lag | 33 | 27 (65.6–91.4%) | 6 (8.6–34.4%) | 0 (0.0–10.4%) | 9 | 0.00 |
| Additional projects | version-from-memory | 32 | 7 (11.0–38.8%) | 25 (61.2–89.0%) | 0 (0.0–10.7%) | 12 | 0.32 |

Each row counts a change once if any finding was known to be worse. The two right columns give the number over answered changes and over all attempts, with 95% Wilson intervals. A change with no recorded repair can still contain a mistake.

## Main sample

| Check | Answered | Unknown | Inapplicable | Unread | Of answers | Of attempts |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| audited-dependencies | 0 | 1156 | 3842 | 2 | — | 0/5000 (0.0–0.1%) |
| builds-per-target | 0 | 4998 | 0 | 2 | — | 0/5000 (0.0–0.1%) |
| ci-smells | 3880 | 466 | 652 | 2 | 0/3880 (0.0–0.1%) | 0/5000 (0.0–0.1%) |
| contrast-ratio | 16 | 251 | 4731 | 2 | 4/16 (10.2–49.5%) | 4/5000 (0.0–0.2%) |
| cvss | 0 | 4998 | 0 | 2 | — | 0/5000 (0.0–0.1%) |
| destroyed-stateful-parts | 0 | 4998 | 0 | 2 | — | 0/5000 (0.0–0.1%) |
| epss | 0 | 4998 | 0 | 2 | — | 0/5000 (0.0–0.1%) |
| infrastructure-drift | 0 | 4998 | 0 | 2 | — | 0/5000 (0.0–0.1%) |
| licence-conflicts | 0 | 3671 | 1327 | 2 | — | 0/5000 (0.0–0.1%) |
| look-alike-package | 0 | 2946 | 2052 | 2 | — | 0/5000 (0.0–0.1%) |
| new-dependency-admission | 0 | 4998 | 0 | 2 | — | 0/5000 (0.0–0.1%) |
| ossf-criticality | 0 | 4998 | 0 | 2 | — | 0/5000 (0.0–0.1%) |
| pinned-actions-images | 223 | 234 | 4541 | 2 | 55/223 (19.5–30.7%) | 55/5000 (0.8–1.4%) |
| reproducible-build | 0 | 4998 | 0 | 2 | — | 0/5000 (0.0–0.1%) |
| sbom-completeness | 0 | 2381 | 2617 | 2 | — | 0/5000 (0.0–0.1%) |
| scorecard | 0 | 4998 | 0 | 2 | — | 0/5000 (0.0–0.1%) |
| script-size | 0 | 4998 | 0 | 2 | — | 0/5000 (0.0–0.1%) |
| setup-idempotence | 0 | 4998 | 0 | 2 | — | 0/5000 (0.0–0.1%) |
| shipped-size | 0 | 4998 | 0 | 2 | — | 0/5000 (0.0–0.1%) |
| slsa-level | 0 | 4998 | 0 | 2 | — | 0/5000 (0.0–0.1%) |
| split-effect | 53 | 3133 | 1812 | 2 | 0/53 (0.0–6.8%) | 0/5000 (0.0–0.1%) |
| technical-lag | 0 | 4998 | 0 | 2 | — | 0/5000 (0.0–0.1%) |
| test-data-leakage | 0 | 174 | 4824 | 2 | — | 0/5000 (0.0–0.1%) |
| undeclared-build-inputs | 0 | 4998 | 0 | 2 | — | 0/5000 (0.0–0.1%) |
| version-from-memory | 0 | 2946 | 2052 | 2 | — | 0/5000 (0.0–0.1%) |

## Comparison sample

| Check | Answered | Unknown | Inapplicable | Unread | Of answers | Of attempts |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| audited-dependencies | 0 | 69 | 251 | 0 | — | 0/320 (0.0–1.2%) |
| builds-per-target | 0 | 320 | 0 | 0 | — | 0/320 (0.0–1.2%) |
| ci-smells | 256 | 31 | 33 | 0 | 0/256 (0.0–1.5%) | 0/320 (0.0–1.2%) |
| contrast-ratio | 1 | 6 | 313 | 0 | 1/1 (20.7–100.0%) | 1/320 (0.1–1.7%) |
| cvss | 0 | 320 | 0 | 0 | — | 0/320 (0.0–1.2%) |
| destroyed-stateful-parts | 0 | 320 | 0 | 0 | — | 0/320 (0.0–1.2%) |
| epss | 0 | 320 | 0 | 0 | — | 0/320 (0.0–1.2%) |
| infrastructure-drift | 0 | 320 | 0 | 0 | — | 0/320 (0.0–1.2%) |
| licence-conflicts | 0 | 232 | 88 | 0 | — | 0/320 (0.0–1.2%) |
| look-alike-package | 0 | 167 | 153 | 0 | — | 0/320 (0.0–1.2%) |
| new-dependency-admission | 0 | 320 | 0 | 0 | — | 0/320 (0.0–1.2%) |
| ossf-criticality | 0 | 320 | 0 | 0 | — | 0/320 (0.0–1.2%) |
| pinned-actions-images | 10 | 6 | 304 | 0 | 6/10 (31.3–83.2%) | 6/320 (0.9–4.0%) |
| reproducible-build | 0 | 320 | 0 | 0 | — | 0/320 (0.0–1.2%) |
| sbom-completeness | 0 | 151 | 169 | 0 | — | 0/320 (0.0–1.2%) |
| scorecard | 0 | 320 | 0 | 0 | — | 0/320 (0.0–1.2%) |
| script-size | 0 | 320 | 0 | 0 | — | 0/320 (0.0–1.2%) |
| setup-idempotence | 0 | 320 | 0 | 0 | — | 0/320 (0.0–1.2%) |
| shipped-size | 0 | 320 | 0 | 0 | — | 0/320 (0.0–1.2%) |
| slsa-level | 0 | 320 | 0 | 0 | — | 0/320 (0.0–1.2%) |
| split-effect | 5 | 158 | 157 | 0 | 0/5 (0.0–43.4%) | 0/320 (0.0–1.2%) |
| technical-lag | 0 | 320 | 0 | 0 | — | 0/320 (0.0–1.2%) |
| test-data-leakage | 0 | 8 | 312 | 0 | — | 0/320 (0.0–1.2%) |
| undeclared-build-inputs | 0 | 320 | 0 | 0 | — | 0/320 (0.0–1.2%) |
| version-from-memory | 0 | 167 | 153 | 0 | — | 0/320 (0.0–1.2%) |

## Does plain verification take longer?

We found no consistent slowdown in plain verification. Twelve of the 24 separate medians rose. The largest increases were 8.5 ms on a fresh documentation edit on Mac and 3.3 ms on a repeated file move on Linux. Every paired interval for a higher median included equal speed. The results cannot exclude a small slowdown.

We timed plain `harness verify` on six signed revisions of a disposable project. We compared the published 0.9.0 runner with the 0.10.0 candidate built from the same source as the release, before the final documentation update. The cases covered a clean tree, a source edit, a documentation edit, a move, a broad change and a dependency inventory with 1,024 entries.

Each runner used its own checkout. Cold means a fresh project state. Warm means the runner had already verified that revision. We did not clear the operating system file cache. We alternated which version ran first, with one warm-up per runner and case. The first ten pairs gave some higher medians, so we repeated all cases and kept both rounds. Each row covers twenty pairs. We ran macOS on Apple silicon and Linux ARM64 in an offline container on the same machine, one system at a time.

The time columns show separate medians in milliseconds. The ratio is the median of the twenty individual ratios of new to old elapsed time, so it can differ from the ratio of the two columns. Below one means faster. The interval uses the sixth and fifteenth ordered ratios, a two-sided sign interval with at least 95% coverage for independent pairs. Shared system load can affect successive pairs. The intervals describe individual rows.

Each version ran the same checks against the same trees. Separate traces showed the same number of Git commands on both systems. An earlier diagnostic build also matched the file and token counts, name lookups and work per check. Hash table probes varied with the random seed. After that test we changed a test fixture and handling of separators in the optional color check. We repeated the Git traces on the corrected candidate and kept instrumentation out of the timings.

### macOS on Apple silicon

| Edit | State | 0.9.0 ms | 0.10.0 ms | Median ratio | Interval |
| --- | --- | ---: | ---: | ---: | --- |
| clean | warm | 162.54 | 159.85 | 0.9858 | 0.9766–1.0078 |
| clean | cold | 248.77 | 250.85 | 1.0048 | 0.9796–1.0323 |
| source | warm | 190.95 | 191.00 | 1.0060 | 0.9902–1.0176 |
| source | cold | 289.48 | 296.14 | 1.0180 | 0.9802–1.0620 |
| document | warm | 192.08 | 190.65 | 0.9909 | 0.9764–1.0142 |
| document | cold | 286.75 | 295.23 | 1.0219 | 0.9889–1.0526 |
| move | warm | 193.02 | 190.72 | 0.9994 | 0.9770–1.0118 |
| move | cold | 289.45 | 292.22 | 1.0068 | 0.9660–1.0318 |
| broad | warm | 556.60 | 556.33 | 1.0000 | 0.9974–1.0056 |
| broad | cold | 655.65 | 652.64 | 0.9967 | 0.9787–1.0119 |
| inventory | warm | 196.54 | 196.76 | 0.9984 | 0.9840–1.0033 |
| inventory | cold | 297.21 | 297.94 | 0.9936 | 0.9563–1.0269 |

### Linux ARM64

| Edit | State | 0.9.0 ms | 0.10.0 ms | Median ratio | Interval |
| --- | --- | ---: | ---: | ---: | --- |
| clean | warm | 61.65 | 59.02 | 0.9825 | 0.9568–0.9948 |
| clean | cold | 79.46 | 79.01 | 0.9895 | 0.9458–1.0132 |
| source | warm | 65.85 | 66.02 | 1.0103 | 0.9844–1.1127 |
| source | cold | 90.27 | 91.68 | 1.0187 | 0.9914–1.0511 |
| document | warm | 62.11 | 62.08 | 0.9870 | 0.9389–1.0272 |
| document | cold | 84.87 | 84.88 | 1.0002 | 0.9736–1.0270 |
| move | warm | 64.96 | 68.24 | 1.0219 | 0.9843–1.1029 |
| move | cold | 90.58 | 89.55 | 0.9978 | 0.9387–1.0323 |
| broad | warm | 483.30 | 472.80 | 0.9872 | 0.9656–1.0098 |
| broad | cold | 505.30 | 500.69 | 0.9882 | 0.9688–1.0030 |
| inventory | warm | 77.31 | 77.13 | 0.9997 | 0.9647–1.0221 |
| inventory | cold | 103.94 | 104.08 | 0.9887 | 0.9669–1.0414 |
