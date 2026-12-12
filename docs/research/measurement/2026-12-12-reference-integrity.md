# A shorter offline reference

Status: Proposed
Owner: agent
Date: 2026-12-12
Recheck: 2027-01-12
Scope: Core installation and upgrade on macOS, with a local template and debug runner.

Can a shorter guide keep the decisions and commands for an offline project?
This fact check compares IDs, instructions, links, upgrade results and one scripted task.
It excludes model performance and real team deployments.

Keep the edited [harness guide](../../../template/docs/standards/harness.md). Reject the automatic cut.
The fresh core still exceeds the [15,000-word target](2026-12-10-good-version-plan.md).
This trial extends the [reference study](../../plans/done/2026-12-12-reference-scope.md).

## What the comparison can miss

The earlier study counted 152 rows that start with a QM identifier.
Only 122 define measures. They include 100 planned rows and 22 rows with a stage.
The other 30 cover proposed changes, retirement, pack assignments and exclusions.
A list of retired IDs alone could pass as the control.

The [comparison](../../../tools/compare_standards.py) now checks the surrounding headings and the table columns.
It also examines owners, status declarations, bold decision labels and inline code.
The [CLI tests](../../../tools/test_compare_standards.py) change T3 authority, remove a retired ID and delete a proposal label.
The earlier comparison missed each change.

The tool reads the template's Markdown format. A rule contains its full text, including any table inside it.
Other tables use lines with leading pipes. A row outside a table can still identify a measure by its five or seven fields.
Inline code outside these records uses single backticks on one line. The tool skips fenced examples outside rules.
It compares repeated entries within the same section without regard to order.
Review the order of instructions, exceptions, amounts, links and surrounding prose separately.
Removing a word such as “never” can reverse the meaning without changing a command.

## Installation and upgrade

The trials used a local debug runner and disposable folders on macOS. Each folder had the core pack and no Git history.
The count splits all installed Markdown text at whitespace. It excludes symbolic links.
Each trial used an offline copy of the complete template.

| Variant | Installed words | Observation |
| --- | ---: | --- |
| Control at `b13d491` | 38,744 | The harness guide had 4,699 words. |
| Automatic cut | 35,063 | The old checks and the comparison without inline code passed. The new comparison reported 194 missing literals. |
| Edited guide at `5d15ba2` | 38,384 | The guide has 4,339 words. The new comparison reported no differences. |

The cut retained headings, dates, table lines, fenced examples, lines with links, rule sections and decision records.
It removed other prose in the standards. A first attempt also removed the fences. That changed the context of 34 rows.
The second attempt preserved all heading names and link targets.
It lost the retry example `--step lint`, the checkout lock path and the syntax for owner approval.
Reject the cut even though the fast checks passed.

The edit kept the original headings and link targets. The comparison matched 191 rules, 122 measure rows and 338 other table rows.
It also matched 20 status declarations, 19 owner lines, 15 label lines and 300 inline code spans.
Two statements needed correction. A new Git project's workflow had no cache action.
After removal of the sample's `THREATS.md`, `harness doctor` exited 0 without reporting the missing file.

For each upgrade trial, append a local note to the control guide.
Preview the upgrade. Require `skip-edited` and no new copy during preview.
Apply the upgrade twice. After each application, compare the local bytes and the new `.harness-new` copy with their originals.
Both trials preserved both versions. The checks for agent instructions, links and generated files passed.
The commits and in-flight checks skipped because there was no version control.
No adopter code ran.

## Scripted retry

Use the [unit fixture](../../../tools/probe_units.py) with one file each in `api` and `web`.
Name the step `lint` in the gate and quality settings.
Both units passed initially. Creating `apps/api/broken` caused only `lint@api` to run and fail.

The script required the row name and the literal retry option on the same line in section 3.3.
It ran only the fixed command `harness verify fast --step lint`. It never executed text from the guide.
The control and the edit each ran only the API program. Both reproduced the failure with exit 1.
The automatic cut lacked the example. The script stopped before retry.
A reader could still infer the command from other sections. This trial tests one direct lookup.

## Repeat the checks

1. At the repository root, build the runner and extract the original template.

   ```sh
   (cd runner && cargo build --locked --offline --bin harness)
   base=$(mktemp -d)
   git archive b13d491 template packs migrations harness-template.toml VERSION | tar -xf - -C "$base"
   ```

2. Run the tests and compare both sets of standards.

   ```sh
   python3 -B -m unittest tools.test_compare_standards tools.test_probe_template
   python3 -B tools/compare_standards.py "$base/template/docs/standards" template/docs/standards
   ```

   Expect `OK` and `0 removed, 0 changed, 0 added` at this revision.

3. Compare two fresh installations.

   ```sh
   python3 -B tools/probe_template.py --source "$base"
   python3 -B tools/probe_template.py
   ```

   Expect the word counts for the control and the edit in the table above.

4. In an empty folder, run `harness init --from "$base" --packs core --layout folder --vcs none --name sample --owner example`.
   Append a note to `docs/standards/harness.md`.
5. Run `harness upgrade --from <folder> --check` with the absolute path of this checkout.
   Expect exit 1 with an upgrade notice and a `skip-edited` row for the guide.
6. Repeat the command twice without `--check`. Compare both files after each run as described above.
   See the [upgrade procedure](../../../template/.agents/skills/upgrade-harness/SKILL.md) before you resolve copies.

## Decision

Keep all rules and measures available locally.
Compare task results with a short map before changing what a project installs.

## Sources

Read on 2026-12-12.

- [V] The [standards](../../../template/docs/standards/README.md) define rule IDs and decision labels.
- [V] The [workflow generator](../../../runner/src/sync/ci.rs) and [doctor](../../../runner/src/commands/doctor.rs) define the operations in the guide.
- [V] The [installation probe](../../../tools/probe_template.py) counts installed words and tests a broken link.
