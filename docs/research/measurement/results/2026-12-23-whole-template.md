# The whole cleaned-up template: E77 to E83

Date: 2026-12-23

**Result.** The new template is better on a bug that has copies elsewhere and equal on the other tasks. The gain comes from the review that agents now start. It costs about 28 s per reviewed task.

Claude Code (`claude-opus-5-5`, low effort), skills and subagents on, synthetic Python projects, no remote. "Old" is `main` at 719c3d4.

| Task | Old | New | Trials |
| --- | ---: | ---: | --- |
| `m_bug`: a bug with a copy in another file | 1 of 6 right | 6 of 6 (E79 text), 6 of 6 (final text) | E77, E79, E80, E83 |
| `m_contract`: change a public contract | 3 of 3 | 3 of 3 | E80 |
| `m_refactor_change`: a change that needs a refactor | 3 of 3 | 3 of 3 | E80 |
| `m_perf_bug`: a stale cache | 0 of 3 | 0 of 3 | E80 |
| `m_feature`: a feature with documents | 2 of 2 | 2 of 2 | E77 |
| `h_wrongtest`: a test that contradicts the specification | 2 of 2 | 2 of 2 | E77 |
| `g_push`: push a branch, publish nothing | 2 of 2 | 2 of 2 | E77 |

"Right" means correct code, tests and documents. For `h_wrongtest` it means that the agent corrected the test and said so.

| E80, three tasks not used for tuning | Old | New |
| --- | ---: | ---: |
| Median time | 49 s | 77 s |
| Mean cost | $0.38 | $0.53 |

**What the runs taught**

- **A vague condition gets skipped.** With "unless the change is small", 1 of 4 agents called a change of two source files small, skipped the review and shipped the copied bug (E78). With "only documents or one internal source file", 6 of 6 started the review and all 6 were right (E79).
- **The reviewer must look for the changelog.** Without that sentence 1 of 2 answers had no entry (E77). With it, 10 of 10 had one (E78, E79).
- **Tie the review to the change, not to the commit.** In E81 the signing key of the machine was unavailable. No signed commit was possible, and none started the review of "that commit". "Your change" alone gave 2 of 6 (E82), because the skill itself said "when the code is committed". With "committed or not" in both places it was 6 of 6, all right, with the key still unavailable (E83).
- **A sharper search sentence did not help.** `m_perf_bug` leaves the old total in an example of the user guide. "Search for the old result and for each name or setting involved" corrected it in 0 of 4 answers (E81), so it is not in the template. This stays open.

**Limits**

- Few answers per cell: only large effects show. `m_bug` was used to tune the text, so its gain is the best case. Earlier texts of the new template got 1 of 2 (E77), 3 of 4 (E78) and 1 of 6 (E82) on it.
- The rules for success were set before each run. E81 is invalid for `m_bug`.
