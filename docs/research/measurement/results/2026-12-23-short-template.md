# The short template: E75 and E76

Date: 2026-12-23

**Result.** The short instructions keep the quality of the long ones, and agents now start the independent review themselves. With the final review text, Claude Code found and fixed a fault that every earlier answer shipped. A task takes about half as long again.

Task `m_relay`: two sessions work on one issue in a synthetic Python project with no remote. Claude Code (`claude-opus-5-5`, low effort) and Codex, 4 answers per cell. Skills and subagents were enabled. In every earlier Claude Code trial (E1 to E74) they were switched off.

| Arm | Client | Fully right | Reviewed in session 1 | Half-finished `migrate` | Median time |
| --- | --- | ---: | ---: | ---: | ---: |
| Old template (E75) | Claude Code | 4 of 4 | 0 of 4 | 4 of 4 | 125 s |
| Short template (E75) | Claude Code | 4 of 4 | 3 of 4 | 4 of 4 | 167 s |
| Short template, final review text (E76) | Claude Code | 4 of 4 | 4 of 4 | 0 of 4 | 183 s |
| Old template (E75) | Codex | 4 of 4 | 0 of 4 | 4 of 4 | 173 s |
| Short template (E75) | Codex | 4 of 4 | 0 of 4, skill read in 4 | 4 of 4 | 186 s |
| Short template, final review text (E76) | Codex | 4 of 4 | 4 of 4 started | 1 of 4 | 194 s |

The specification says that an error changes no file. "Half-finished `migrate`" counts the answers that rewrite one year file and then fail on the next.

**What changed between the runs.** In E75 each of the 3 reviews by Claude Code found the fault, rated it minor and left it. E76 changes three sentences: the author fixes every confirmed finding, half-written data is a blocker, and the reviewer applies the general rules of the specification.

**The rules set before the runs**

- E75: quality holds if the new arm is at most 1 of 8 lower on fully right and on the write probe. Held: 8 of 8 against 8 of 8, and 0 of 8 against 0 of 8. A time difference under 20 % is no effect: Claude Code took 34 % longer, Codex 8 %.
- E76: success needed a passed write probe in 3 of 4 reviewed Claude Code answers. **The probe could not judge them.** It makes the second file read-only, and all 4 answers now write temporary files and then replace the originals, which a read-only file does not stop. The table counts them from the probe's file states and the code of the answers.

**Limits**

- One task, 4 answers per cell: only large effects show. The three sentences were written after this task's result was seen.
- Codex reads the operator's global instruction file, which asks for signed commits. It could not sign in the rig, so it made no commit in E75 and committed in one E76 answer. Its review and time figures are weak.
- Median cost of a Claude Code answer: 0.74, 1.00 and 1.11 US dollars for the three arms.
