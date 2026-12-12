# Which references does an agent need?

**Result.** Keep the complete standards available. Give the agent a direct link to the applicable section.
Reject both reductions in this trial. Neither met the [size and quality goal](../../research/measurement/2026-12-10-good-version-plan.md).
This trial follows the [setup experiments](2026-12-12-short-setup.md).

## Reading estimates

A fresh installation at `d332c62` had 38,526 words in 54 Markdown files.
The count splits text at whitespace. It includes headings, tables, code and metadata.

| Task | Starting instructions | With the two map references | Selected sections | Same files in full |
| --- | ---: | ---: | ---: | ---: |
| Install without Git | 1,953 | 3,649 | 6,756 | 14,570 |
| Diagnose a failed test | 1,443 | 3,139 | 6,375 | 20,903 |
| Upgrade | 1,401 | 3,097 | 5,643 | 11,370 |

The start includes the agent map, the delivery and testing skills, and the task procedure.
The map refers to writing and autonomy. The selections also cover file scope, status, commands, authority, evidence and task references.
For example, the failed test selection includes the test measures in section 3.5 and verification in section 3.3.
It omits 6,661 other words in the measure catalogue and 3,988 other words in the harness reference.

The three selections share content. Together they use 9,105 words across 21 files with 24,294 words in total.
These estimates depend on manual choices. They do not measure actual reading, token use, a minimum or agent performance.

## Try to disprove the reductions

Two disposable copies used the same installed core project without Git or a language pack.
For each copy, compare the standards with the original. Check generated files, links, agent instructions and the fast tier.

| Copy | Words left | What the local checks found | What the comparison found |
| --- | ---: | --- | --- |
| Remove the data rows from all 15 tables headed `Gate trigger` in the catalogue | 35,302 | All passed | 100 missing measure rows |
| Keep only the selected sections under `docs/`. Keep everything outside `docs/`. | 11,060 | 36 missing paths and 16 missing anchors | 154 missing rules and 132 missing measure rows |

The first copy lost 38 **Proposed** labels. Seven other files still referred to 21 of the removed IDs.
For example, TEST-04 and TEST-11 link to a group heading. That heading survived the loss of QM-41 and QM-46.
The link check correctly found the heading. It could not establish that the group still defined the measures.
Only three fast checks ran. Two history checks skipped because there was no Git history.
No test of an adopter's code ran in these two copies.

## Repeat the comparison

Use two folders that contain the standards for the same project.
For a comparison with the template before the [editorial changes](2026-12-12-short-setup.md#upgrades-and-text), run these commands from the repository root.

```sh
base=$(mktemp -d)
git archive cf8b55a template/docs/standards | tar -xf - -C "$base"
python3 -B tools/compare_standards.py "$base/template/docs/standards" template/docs/standards
python3 -B -m unittest tools.test_compare_standards tools.test_probe_template
```

The editorial comparison found 191 rule sections and 152 measure rows in each copy. All matched.
The [optional comparison](../../../tools/compare_standards.py) reads Markdown files without following file links.
It compares numbered rule sections with level three headings and rows whose first cell starts with a QM ID.
It keeps repeated IDs separate. It ignores definitions in fenced examples.
For a removal, the line number refers to the first folder. For a change or addition, it refers to the second.
Use `--all` for all differences. Exit 0 means no difference in these records. Exit 1 means review the differences.
Exit 2 means the input is invalid. No hook or CI job calls the comparison.

The comparison now includes each `Status:` line that starts in column one, with its parent headings.
Review other prose, links, owner names and inline status labels separately.
The comparison cannot verify meaning or certify simplified English.

## Apply one change

The [debug procedure](../../../template/.agents/skills/debug-a-failure/SKILL.md) now points to the two sections for verification and test measures.
It went from 304 to 296 words. A fresh core installation has 38,518 words.

A fresh reader used the procedure and its two references.
For a failed `lint@api` row, the reader selected `harness verify full --step lint` and recognized that SKIP gave no result.
The reader also identified the stop rule after two failed fixes and the disclosure required for changed expected values.
This tested comprehension on one example. It did not measure execution time.

## Next comparison

1. Give fresh readers the same task with and without section links. Include a case where the linked section cannot answer the question.
2. Record correct actions, missing evidence, files opened and time. Include abandoned attempts.
3. Test an offline reference set that preserves each local ID and link before changing the installation.
   Require a clean comparison, intact decisions and a successful upgrade with a local edit.
   Report the installed word count separately from reading estimates.
