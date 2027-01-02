# Changelog

What is new for you, in plain words. A section named `Next` is on `main` and not yet in a release.

## 0.19.0 (2027-01-02)

- New projects require an owner’s approval to accept a decision under `docs/decisions/`, even without the docs pack. Upgrades keep your existing policy.
- The previous runner checks a change to its replacement. After the change merges, regenerate CI and add any settings the old runner could not read. See the [upgrade steps](docs/guide/README.md#upgrade-the-runner) when coming from 0.18.0.

## 0.18.0 (2027-01-02)

- Scripts now get exit code 1 when a required check you name cannot run, even if another check passes. A missing tool still gives 4 unless a check fails.
- Use `harness help verify` for examples and `harness verify --list` to see which checks apply before running them. Mistyped names now suggest the closest command or check.
- Find a broken link or a linter error by the marked text on the line. A staged check shows the line you are about to commit.
- Read direct check results in the same form as verification. Related protected files share one explanation. A missing tool comes with the command to install it.
- See progress during long checks and read failures before the run ends. Use `harness verify --color never` for a plain terminal display.
- When many checks fail, see each first finding and the final result without repeated log paths taking up the screen.
- Find failing lines in GitHub Actions and read the verification result in the job summary.
- See a failed Vitest test once when both the progress line and summary name it. The reason and source location stay with it.
- New projects block lowercase and mixed-case writes after `gh api -X` and `gh api --method`. Upgrades keep your policy and tell you when to copy the `gh-api-write` rule.

**Before you upgrade**

The new display puts the path on a separate line. If a script reads the old one-line findings, use the exit code for success or failure. For ordinary local verification, read `quality/<check>.json` in the run folder. For `--report-only`, read `<scratch>/quality-report/<check>.json`. The [upgrade guide](docs/guide/README.md#7-upgrade-a-project) explains where to find the scratch folder.

## 0.17.0 (2027-01-02)

Run `harness verify measures` for the [optional checks](docs/guide/work-records.md). They start at low confidence. Ordinary verification starts no extra review or trial.

- See which failures the fast checks missed and which stops the owner found unnecessary.
- Compare claims in a commit with the code and recorded test results.
- Check whether a reused pass held up on a fresh run.
- See how much input and output a completed change took.
- Find new tests worth trying on earlier code and expected results that need independent evidence.
- Check whether reverting a file lost a fix.
- Compare repeated attempts, reviewer accuracy and faults found before release.
- Find callers that may need a closer look and recorded work outside the task.
- Ask about extra layers, shared state and public additions during an existing review.
- Check whether the task calls for a choice when a test passed both ways.
- Ask whether a new database column stores an existing fact.
- See machine learning checks and unanswered items by section.

## 0.16.0 (2027-01-02)

Run the trusted test and its report step with `measures`. These checks start at low confidence. Ordinary verification starts no browser or data collection.

- Find [crowded controls, new accessibility issues and keyboard barriers](docs/guide/pages.md) in recorded page states.
- Compare screenshots, brightness changes, task times, page performance and Lighthouse audits.
- Check [records](docs/guide/data-rows.md) for missing fields, broken rules, conflicting values and stale updates.
- Compare feature values and distributions in recorded samples.
- Check probability estimates, group differences and group sizes in synthetic exports.
- Find matching examples across training and test samples.
- See [queue growth, response delays and downtime](docs/guide/operations.md) from recorded service windows.
- Compare deployments, failed changes, recovery, build waits and alert accuracy.
- Check replica freshness, staged rollouts, failure trends and forecasts.

## 0.15.0 (2027-01-02)

These optional checks read local test results. Run the trusted test, the report step and `measures` together. Ordinary verification starts no experiments.

- Try new [database constraints](docs/guide/database-checks.md) with valid and invalid records.
- Find [queries that break after a migration](docs/guide/prepared-queries.md), including queries from the previous release.
- See when a list makes an extra [call per item](docs/guide/calls-per-item.md).
- Compare query plans, reads and execution time.
- Check concurrent writes, lock order and transaction isolation.
- Verify [restored contents and replica delays](docs/guide/database-recovery.md).
- Measure [response time and throughput](docs/guide/service-load.md), including time spent waiting.
- Check [recovery after a surge](docs/guide/service-overload.md) and see where requests queue.
- Find broken traces, unexpected replies and operations that tests missed.
- Compare totals across stores and look for impossible histories of reads and writes.
- Check [dependency failures](docs/guide/dependency-failures.md), fallbacks and local alerts.
- Find copies left after [deleting a fictitious record](docs/guide/record-deletion.md).

## 0.14.0 (2027-01-01)

Run `harness verify measures` for the optional [structure checks](docs/measure-engine.md#which-parts-of-the-structure-changed). Each result has its own level. Ordinary verification leaves these checks out.

- See which imports form cycles and which links could break them.
- Find modules that connect distant parts of a project or repeatedly change together.
- Compare the fields methods share and the calls they make.
- Spot empty overrides and methods that may have missed a new field.
- Find gaps and overlaps in [decision tables](docs/measure-engine.md#does-every-input-have-one-answer).
- See which [option combinations](docs/measure-engine.md#which-option-combinations-did-the-tests-exercise) completed tests covered.
- Estimate whether a queue can catch up and whether readers and writers must share a replica.
- Compare recorded privacy costs against the limits for each population.
- Find quality areas with no enabled check or recorded explanation.

## 0.13.0 (2027-01-01)

The new checks are optional. Run `harness verify measures` for source counts. For recorded results, select the trusted step that produces them and the report step that reads them in the same run.

- [Count Rust proof code](docs/guide/proofs.md) and see which functions the proofs name.
- Compare proof inventories to find new assumptions and ignored proofs.
- Check which model actions ran and which solver questions went unanswered.
- See whether a proof reached its premise or stopped at a loop bound.
- Compare the inputs a contract allows and see which changes its properties missed.
- [Check recorded test events](docs/guide/test-events.md) for missing steps and slow callbacks.
- See which thread schedules and handoffs the tests covered.
- Compare lock order, wait times and Go counter test results.
- [Compare measured work](docs/guide/benchmarks.md) as the input grows.
- Check allocation counts, peak memory and numerical error.
- Compare paired timings and see how much extra processors helped.
- Fixed a hang on Mac when Git read the change and its history at the same time.

## 0.12.0 (2027-01-01)

Run `harness verify measures` for the optional checks. Ordinary verification leaves them out. Each result has its own level.

- [Count routes through changed functions](docs/guide/paths.md) and see which decisions change the calls they make.
- Trace which assignments can reach a read and which values a function can change.
- Spot parameters passed through several calls and checks repeated by a helper.
- Review loops with no visible limit and Clippy reports of locks held across a wait.
- [Use test recordings](docs/guide/paths.md#which-paths-did-the-tests-miss) to find missed paths, loop cases and reads of changed values.
- See whether tests tried the exact integer boundary and the ranges you chose.
- Check whether changing each Boolean condition can change the decision.
- Compare allowed state changes with those the tests tried.
- See when an error returns the same value as an ordinary answer.
- Compare how much work a test does as inputs double, before and after the change.

[Update the runner](docs/guide/README.md#7-upgrade-a-project) locally and in CI first. Recordings need a trusted test step. The [study of public changes](docs/research/paths-and-values.md) explains which questions helped and where the checks were wrong.

## 0.11.0 (2027-01-01)

Run `harness verify measures` for the optional checks. Ordinary verification leaves them out. Each result has its own level.

- [Check PostgreSQL migrations](docs/guide/project-settings.md#compare-indexes-after-migrations) for overlapping indexes and changes that can make readers or writers wait.
- Review query patterns, filters and joins that may need an index.
- See which columns lack a recorded purpose or retention period and which shared rules lack a declared safeguard.
- [Compare interface changes](docs/guide/project-settings.md#check-whether-existing-clients-can-still-use-an-interface) with earlier client expectations and with replies used in tests.
- Check stored message formats against the versions a reader must still accept.
- Compare a public API description with its build record and see where monitoring information is missing.
- [Review service dependencies](docs/guide/project-settings.md#count-service-neighbors) for cycles, shared tables, single points of failure and conflicting time limits.
- Estimate service availability, the extra load from retries and the maximum cost of a request from your settings.
- [Read completed test reports](docs/guide/named-tests.md) for missing cases, contract failures, unfinished work and recovery after failed calls or repeated messages.
- Compare results on matched visible and hidden tasks and check that released examples still decode.

[Update the runner](docs/guide/README.md#7-upgrade-a-project) locally and in CI before adding new settings. For [named tests](docs/guide/named-tests.md#tell-the-runner-where-to-use-the-reports), declare the expected cases first and run `harness verify named-tests measures` once the test job has supplied its report.

## 0.10.0 (2026-12-31)

Run [the optional source checks](docs/guide/project-settings.md#check-workflows-build-files-and-text-colors) with `harness verify measures`. Plain `harness verify` leaves them out. Each check has its own level and result.

- Check workflow settings and see which new actions and images can change between builds.
- Compare text colors and find combinations that can be hard to read.
- Compare a software inventory with lock files and see which Rust dependencies have recorded reviews.
- Review new package names, sources, publication dates and licences using local records.
- See individual project checks and supplied maintenance scores without combining them into a single grade.
- Check which release files have verified build evidence and which build conditions the issuer recorded.
- Compare package and script sizes, compiler targets, repeat builds, file inputs and repeated setup runs.
- Review proposed data loss and changes made outside the project using saved plans.
- Flag messages that can fail separately from a saved change.
- Find Python transformations fitted before the training and test samples were split. Repeated sample rows remain unknown.

For [package dates](docs/guide/project-settings.md#compare-package-release-dates), [licences](docs/guide/project-settings.md#ask-for-the-comparison) and [build results](docs/guide/project-settings.md#run-the-size-check), configure the report step first. Name it alongside `measures`, for example `harness verify builds measures`. Missing answers stay open. [Upgrade the runner](docs/guide/README.md#7-upgrade-a-project) locally and in CI before adding the new settings.

## 0.9.0 (2026-12-31)

Run [the extra checks](docs/guide/project-settings.md#check-for-unfinished-changes) once with `harness verify measures`. They also run in an existing scheduled measures step. A plain `harness verify` leaves them out.

- Renamed a function? Find old names in guides, broken links and public interfaces that callers may still need.
- Added a value or an event? Find lists and decisions that may have missed it.
- Changed a call? Check for switched arguments, repeated code and errors that now look alike.
- Changed a setting? Compare public examples and look for names with a reader but no writer, or a writer but no reader.
- Published error codes can be checked against a list so a removal stays visible even when the last use disappears.

Each check has its own result and level. The checks can miss indirect uses and mistake shared names for a connection. They never block a change. See [what the checks caught and where they were wrong](docs/research/unfinished-changes.md).

Install the new runner locally and in CI before using the [optional project declarations](docs/guide/project-settings.md#describe-a-project-rule). Older versions can reject the new fields.

## 0.8.0 (2026-12-30)

A plain `harness verify` has no new check. What is new runs only when you ask for it, or in a scheduled run if you have one.

**Before you upgrade**

- Install the 0.8.0 program first. An older one does not know the two new steps.
- If you never edited `harness/gates.toml`, the upgrade adds the steps `mutants` and `measures` for `harness verify scheduled`. If you edited it, the upgrade names both, and you copy them if you want them. No pull request runs them.
- `mutants` in a scheduled run builds and tests your project for up to a minute more. To leave it out, delete its step.
- `harness verify mutants` needs a sandbox of the system: `sandbox-exec` on macOS or `unshare` on Linux. Where there is none, it says so and tries nothing.

**What is new**

- **Agents ask for an independent review only where the risk is high:** security, money, concurrency, and code that deletes, migrates or replaces stored data in bulk. An ordinary save does not count. In a trial of 0.7.0 on small changes, agents took 2.4 times as long as without a harness, and every one of them started a reviewer. The review and its repairs were a large part of that time. The price: a fault in a removal, a public interface, a rule used in two places, or agent, harness and CI files now meets only the checks. Ask for a review when you want one there. How much time this saves is not measured yet.
- `harness verify mutants` shows what your tests do not notice. It changes the lines that you changed one by one, for example `<` to `<=`, and names each change after which all tests still pass. It works for Rust, Python with pytest and Go, and for TypeScript when your project has Stryker.
- It only warns, stops after 60 seconds and leaves your checkout as it is. It warns only when it asked every test that it can see, also those of other packages and projects that use the changed code or start the program. For the rest it says "unknown", why, and which tests it did not ask. It does not see every test: [the guide](docs/guide/README.md#what-no-test-notices) names the kinds that it misses, and there a warning can be wrong.
- **Read a warning as a question.** We tried it on 100 changes of public projects and of this one. Of 60 warnings, 23 were worth a test, 8 were trivial, 16 made no difference that a test could see, and 13 were wrong. We repaired the causes. On the same changes it then gave 15 warnings: 5 useful, 5 trivial, 5 without a difference and none wrong. Two reviews after that built more projects in which a warning was wrong. Those causes are repaired too, and the trial was not run again. The price: most of the useful ones are gone. For those it says "unknown", because some tests are for another system, are skipped or left out by the settings, or do not load. A project with such tests gets few warnings or none. Expect about one useful warning in three. One model judged them, and no person has checked its marks.
- It does not find most bugs. For 36 changes that had brought in a known bug, it pointed at the right place once.
- A run took 22 seconds in the middle and 62 at most, on a busy computer. `--no-limit` took from 82 seconds to more than 15 minutes.
- Its copies of your project take at most 10 GiB after a run. [The guide](docs/guide/README.md#what-no-test-notices) says where they are, and what stays open on macOS: a program can go on after the run, and some tests reach the servers of your own computer.
- `harness verify scheduled` has two new steps that only report. `mutants` [tries a sample](docs/guide/README.md#what-no-test-notices) of the whole project. `measures` looks back: how long you wait, how long a build takes, whether these files had a green run and a review by somebody else, which changed lines no test ran, and how large the change is beside those of the last 12 months.
- None of these measures speaks on the screen, because none has earned it. They stand in `profile.md` in the folder of the run. We counted five of them by hand: four were right each time, and the one for how few people know the code was wrong in 1 of 5 cases, for a reason that we do not know. Many say "unknown" in a project with few recorded runs.
- Three measures about who knows the code are off. `harness/measures.toml` turns them on, and they name nobody.

**What is better**

- The program that CI builds from source is about half as large, because it holds no symbols. Packed, it had grown above the 16 MiB that a prepared worker restores.
- When a change leaves a test check in `harness/gates.toml` but gives it a `uses` or `when_changed` that fits nothing, `harness verify` warns and names it. Before, it said only "not set up".
- `harness upgrade` no longer asks for two pull requests after the first one is merged.
- `generated-drift` names a line below the block of `harness sync` in `CODEOWNERS` that takes a protected path away from the owner. It is a note and fails nothing.
- The record of a run in `.harness/ledger/run.jsonl` now says which files it checked and how long each step took.

## 0.7.0 (2026-12-28)

Read the list [No longer checked by default](#no-longer-checked-by-default) too: this version is faster because it checks less.

**Before you upgrade**

- Install the 0.7.0 program first. An older one cannot read the new template.
- The upgrade removes the longer texts that you never edited: the skills `write-test`, `write-docs`, `improve-harness` and `upgrade-harness`, the agent `fresh-reader`, the files in `.claude/rules/`, `crates/AGENTS.md`, `docs/owner-queue.md`, and in `docs/standards/` the page `agent-conduct.md` and the folders of the languages. A file that you edited stays. To keep the rule files and the owner page, upgrade with `--packs standards`; for `write-docs`, with `--packs docs`.
- Your `harness/policy.toml` is yours, so its longer deny list stays. To take the shorter one, compare it with [the new file](template/harness/policy.toml) and run `harness sync`.
- CI has one job, `required`, in place of `fast`, `full` and `required`. **If a branch rule names `fast` or `full`, remove those two when you merge the upgrade, or every pull request waits without end.**
- An upgrade is now one pull request, also when your CI installs a fixed version. Install the new program first. `harness upgrade` sets the pin or says which value you must set. A first pull request for the pin is no longer needed. The exception: if you wrote your own `install_harness` line under `[ci]`, the upgrade says that it needs two pull requests, because CI takes that line only from your default branch.
- If you never edited `harness/gates.toml`, `quality.toml` and `tools.toml`, the upgrade brings them up to date. If you edited one of them, all three stay and the new versions stand beside them. Then move `diff-coverage` to `[[scheduled]]` yourself, or CI builds and tests a second time for it.
- No nightly workflow is written by default. If you have one, `harness upgrade` says so. Delete `.github/workflows/scheduled.yml`, or set `schedule` under `[ci]` to keep it.
- `timeout_s` no longer stops a check that must pass. A run has one limit of an hour: `run_limit_s` under `[repo]` in `harness/project.toml`. `fast_deadline_s` has no effect any more. Give your test runner a limit for each test if a test of yours can hang.
- A wrong commit message no longer fails CI, whatever your `quality.toml` says. `harness commit-msg` does nothing; remove the call from your Git hook.
- The trailer `Harness-change:` is asked for only where `harness_change_globs` lists paths. Without that key, nothing asks for it any more.
- `rust_toolchain` accepts only a version, `stable`, `beta` or `nightly`, with a date if you want. Other names, and a line break in any value that goes into the workflow, now stop with an error.
- If you take a test check out of `harness/gates.toml`, put another one for the same tests in, or the run fails.
- `[next_ci]` has no effect any more. `harness doctor` names each setting that nothing reads.
- `[agents] max_lines`, `max_safety_lines`, `max_nested_lines` and `sections` now have the default "no limit". If you want the old limits, write them into `harness/project.toml`: 100, 20 and 40 lines.
- A review no longer starts CI again, unless your policy has a `[[deny_content]]` rule or you made a `QM-108` row a gate. To keep the old way, set `rerun_on_review = true` under `[ci]`. A `harness/policy.toml` from an older version has such a rule, for accepted decision records, so there nothing changes until you remove the rule or set `rerun_on_review = false`.
- If `[[ci.jobs]]` names a check that the upgrade took out, such as `test-all`, the workflow leaves it out and `harness upgrade` names it. Remove the name.
- If you edited the skill `verify`, its link to the skill `ship-a-change` can be dead after the upgrade, and `links` fails. Take the new text from the `.harness-new` file beside it.
- The upgrade removes `harness/allowlist.toml` and `harness/clippy.pure-crate.toml` if you never edited them. No check reads them. The pack `standards` keeps the first.

**What is new**

- `harness verify` is faster in a small project: checks that do not need each other run at the same time, and Git is started less often. In a small Rust and Python project a warm run took about half the time. No result changes.
- New projects run pytest with `--no-header`, which saves 0.1 s a run where hypothesis is installed. An existing project can copy this into `harness/gates.toml`.
- A pull request has one CI job, which runs each check once: cheap checks first, your tests once, no second build for coverage.
- A pull request runs the tests of the crates or units that it changed and of the crates that use them. The push to your default branch runs the tests of all, once. **So a test that fails elsewhere is red after the merge, not before it.** This also holds for a project that still has the check `test-all`.
- A generated file that is only older than its source no longer fails `generated-drift`: one line names it and says to run `harness sync`. The same holds for `AGENTS.md` and `CLAUDE.md`. An edit by hand of a workflow, `CODEOWNERS` or the agent settings still fails.
- A changed crate or unit that has no test no longer fails the check while others of the same check have some: one line names it. When none of them has a test left, or the test runner missed a test that is there, the check fails.
- A change that takes out the only check for the tests of a part of the project fails, so a failing test cannot leave together with its check. A renamed or replaced check is fine. A check that stays in the file but is switched off, for example with `uses`, is not seen: the run then says only that it is not set up.
- A pull request cannot choose where CI gets the `harness` program, and no setting can add a step to the workflow.
- When CI cannot download the runner, it says why, such as `the server answered HTTP 503`, and tries a fault of the network three times. A wrong checksum is still refused at once.
- A path or a commit ID near a line that only names the header of a private key stays on the screen. Before, `[hidden: private key]` could stand in its place.
- A test report with thousands of `&` characters is read at once.
- CI no longer stops with exit code 4 when the target branch moved after a pull request was opened.
- A missing tool stops only the checks that need it. The others run, and the run ends with exit code 4, or with 1 when one failed.
- A check that only reports can never fail a run. If it breaks, one line says so.
- Commit messages and the title of the pull request are reported in one line. No check needs a force-push.
- A program of another version than the pinned one gives one warning in place of a failed run.
- When a run reaches its time limit, the result names what was stopped and what did not run.
- `harness workon` gives a new worktree the build output of the main checkout, on disks that copy without cost (APFS on a Mac, Btrfs and XFS on Linux). Cargo then builds no dependency again.
- A change of the test settings alone no longer selects every crate.
- `harness verify diff-coverage` gives the coverage of a change when you want it.
- Agents read much less before they start: one page of rules with at most 350 words, and three short skills. A new project gets no other text to follow, and nobody must write a document because of the harness.
- Only risky changes need an independent review: security, stored data, money, removals, public interfaces, a rule used in two places, concurrency, and agent, harness or CI files. Small repairs, texts and dependency updates with green checks need none.
- After opening a pull request, agents go on with the next task. They do not wait for CI and do not turn on auto-merge without you.
- The list of forbidden commands is shorter: what cannot be undone, what shows a secret, what goes round your merge rules, and what speaks for you, such as `gh pr review --approve`, `gh ruleset`, `gh auth login` and `gh api` calls that write. Agents can read with `gh api`, now also with `-X GET`.
- When your branch takes a check out of `harness/gates.toml`, the run says that it did not run.
- When you change code in a folder that no check reads, the run says so. This works when each of your checks has a folder.
- A failure of GitHub while the reviews are read no longer stops the checks. Only what needs an approval fails, with the reason.
- Checks that your project has not set up take one line in place of one each. `harness verify <check>` says how to turn one on.
- A new Rust project stops a test that hangs after 10 minutes and names it.
- `harness init` leaves your own `AGENTS.md` as it is and adds only its block. The check `agents-md` no longer asks for a title, an order of sections or a `## Safety` section, and no longer reports repeated lines.
- An upgrade brings each new version of the rules, because they are all in the block that `harness sync` writes.

### No longer checked by default

Each line is a protection that is weaker than in 0.6.0.

Tests:

- A pull request tests only the crates or units that it changed and those that use them. A test that breaks elsewhere is red only after the merge.
- When you remove the last test of one crate, the run only warns, as long as another crate of the same check has a test.
- A change of the test, format or licence settings alone runs the tests of one crate or of none.
- The coverage of a change is not measured. Ask for it with `harness verify diff-coverage`.
- The race detector of Go runs only in CI, and there only for the units that a pull request changed.

Limits of time:

- A run has one limit of an hour, not one for each check. A test that hangs can hold a run that long. New Rust projects stop a test after 10 minutes; other languages have no limit for each test.

What is now a line and not a failure:

- Generated files that are older than their source. A new rule in `harness/policy.toml` has no effect until somebody runs `harness sync`.
- Old rules in `AGENTS.md`, a changed or deleted block of rules there, and an edit of `CLAUDE.md` below its first line.
- A `harness` program of another version than the pinned one, also in CI.
- Commit messages and the title of a pull request, whatever your settings say.
- A check that only reports and breaks, for example because its tool is missing.

What runs only when you ask for it:

- Without `schedule` under `[ci]` there is no nightly run. Then nobody checks links to other sites or whether a new version of the harness is out.

Decisions and reviews:

- In a new project nothing checks who accepts a decision record, also not with the pack `docs`. For that, write a `[[deny_content]]` rule in `harness/policy.toml`. An existing project keeps its rule.
- Fewer changes need an independent review: only the risky kinds named above. After the review, a small fix gets no second look.
- `CODEOWNERS` of a new project asks you for fewer files. No longer in it: `docs/standards/`, `docs/decisions/`, `supply-chain/`, `contracts/`, `vendor/`, licence files, `THREATS.md`, `.gitattributes`, `.worktreeinclude`, `docs/quality/history.jsonl`, `typos.toml`, `.rumdl.toml`, and for Rust `Cargo.toml`, `Cargo.lock` and the settings of the tools. Add those you want as `[[protected]]` in `harness/policy.toml`.
- New projects no longer forbid agents `gh repo rename`, `gh repo archive` and `gh auth logout`, `refresh`, `setup-git` and `switch`. The rule for `gh api` names the writing methods in capital letters without quotes; before, it named every `-X`.
- A pull request can choose which commit of the template judges it. Look at a changed `runner_rev` before you merge.
- `AGENTS.md` has no limit of length, no fixed sections, and repeated lines are not reported.

## 0.6.0

**Before you upgrade**

- The text of `harness verify` is new. A script or hook that searches it for `FAIL`, `UNKNOWN`, `INCOMPLETE` or `0 failed` finds nothing any more. Use the exit code, which stays the same, or `gate.json` and `failures.json` in the run folder. For text, search for `^(error: )?verify (passed|failed|incomplete|did not run|did not finish)`.
- A wrong setting and a missing tool are now reported on stdout, like every other result. Only a wrong command line and the progress of a CI run are on stderr.
- The CI lines `Step results` and `Slowest steps` are gone. `gate.json` and `timing.json` have the same facts. All that the checks of the default branch printed is in `target/merge-base.log`, or in `.harness/out/merge-base.log` with an installed runner.
- Install the 0.6.0 program first, then set `runner_version = "0.6.0"` in `harness/project.toml`. If your CI installs a fixed version, the upgrade takes two pull requests, and `harness upgrade --check` says what goes into the first.
- The upgrade does not touch your own `harness/gates.toml`. To see the name of each test after a time limit, take the new test commands from `harness/gates.toml.harness-new`.

**What is new**

- `harness verify` says each problem in one form: `error[<check>]`, what is wrong, where, and what to do. The last line names every failed check and is never cut, and the line before it is the command that runs only the failed checks again.
- Each failed test shows its name, its place and why it failed, with the expected and the actual value. This works for `cargo test`, `cargo nextest`, pytest, `unittest`, `go test`, vitest and `node --test`, with a JUnit report and without one. For another runner, such as jest, the end of its output is shown.
- When a test step hits its time limit, the text names the tests that never ended first, then those that had failed. It says how long compiling took, when that was a tenth of the time or more.
- With many failed checks there is no room for all that their programs printed. Each still shows the one line that says why, and the text names the log of each check.
- A build that fails shows its first error with the place, not only the end of the log.
- A known token or private key that a tool prints is not on the screen: `[hidden: GitHub token]` stands there. The log in the run folder keeps it. Links, titles and marks that turn the reading direction around are taken out too.
- `harness verify | head -1` keeps the exit code of the run and prints no error about the pipe.
- A wrong setting in a staged file names the file of your project, not a copy that is gone.
- A crash names the signal, for example `signal 11 (SIGSEGV)`, and the test when the output names it.
- More than 6 failed tests are one list with up to 20 names.
- New projects run pytest with `-v`, `gotestsum` with `--format standard-verbose` and nextest with `fail-fast = false`. Then a step that is stopped can name the test that still ran, and one run names all failed tests. An existing project can copy this into `harness/gates.toml` and `.config/nextest.toml`.
- A problem in `harness/gates.toml` shows the line, and a mistyped key, check or option gets the name that it resembles.
- All missing tools are named at once, each with its check.
- A pull request in CI has one last line for both passes. A problem that the checks of the default branch found says so.
- What your change made worse is one warning with the first findings and the file that has all of them.
- `profile.md` starts with what you may want to act on. Pure numbers, such as the length of a function or a total of the project, are in its last table and are never called worse. To be told about one, set your own limit for it.
- A test counts as weaker only when a check is surely lost. A stricter check, or a test that you split, renamed or moved with its checks, is not named.
- The form of commit messages is judged only in projects that use it.

## 0.5.0

**Before you upgrade**

- Releases now support Linux (x64 and ARM64) and Macs with an Apple chip. There is no build for Intel Macs or Windows any more. Stay on 0.4.0 there.
- Install the new program first. 0.4.0 does not know the step `measures` and the key `reports`, and stops with an error when your `harness/gates.toml` has one of them.
- If your CI installs a fixed version of `harness`, the upgrade takes two pull requests. `harness upgrade --check` says what goes into the first. Merge the second soon after it.
- After the upgrade, set `runner_version = "0.5.0"` in `harness/project.toml`. If your CI installs a fixed version, the first pull request already does this.
- Merge `harness/gates.toml.harness-new` and `harness/quality.toml.harness-new` into your own files, then delete them. Without the merge, an existing project does not get the step `measures`.

**What is new**

- `harness verify` also computes measures about your change in the new step `measures`. It only reports. An upgrade names the steps that your `harness/gates.toml` lacks and where to copy them from. Nearly all new measures are weak so far: the last lines of a run give only the number of their findings, and `profile.md` in the run folder names them.
- With the step `measures`, what your change made worse takes at most 8 lines, not 10.
- A copied-code check that cannot read a file, for example one above 8 MiB, names the file and does not fail the run. Leave such a file out with `[duplicates] skip` in `harness/project.toml`.
- A line break in a file name cannot start a line of its own in the output of a check.
- After a failed build, a test step no longer shows the failed tests of the run before. A report counts only when the program of this step wrote it. When it did not, the row says that the report is older.
- With open edits on the default branch, `harness verify test-integrity`, `test-lists` and `protected-diff` find what `harness check` finds. Before, they were skipped. A step with the stage `gate` can now fail there.

## 0.4.0

**Before you upgrade**

- Install the 0.4.0 program first. From a version before 0.3.0, read the steps of 0.3.0 below too.
- If your CI installs a fixed version of `harness`, the upgrade takes two pull requests. `harness upgrade --check` says what goes into the first. Merge the second soon after it.
- If a script of yours calls `harness owner-queue` or `harness ledger`, remove the call: it now stops with an error.
- After the upgrade, set `runner_version = "0.4.0"` in `harness/project.toml`. If your CI installs a fixed version, the first pull request already does this.
- Merge `harness/gates.toml.harness-new` and `harness/quality.toml.harness-new` into your own files, then delete them. Without the merge, an existing project does not get the new step settings.

**What is new**

- You can update a branch with a merge of the default branch, also with "Update branch" on GitHub. Before, the `commits` step failed on it, so each update needed a rebase and a force push. A merge of any other branch still fails.
- One command checks your work: `harness verify`. `harness verify <step>` runs one step. You no longer choose between `fast` and `full`; the old forms still work.
- `harness verify <step>` says `INCOMPLETE`, not `PASS`, when the program of a report step with a `pattern` broke and found nothing. With `--report-only` it names each step that was skipped, removed, could not start, did not end by itself or examined nothing, and does not count it as passed. In a workspace, a repo without Git keeps naming the steps that wait for CI.
- When `harness verify` passes, it also says what your change made worse, in at most 10 lines: a fix without a test, a new dependency, a type check turned off, copied code or a very large change. Each important line says where you can give a reason, and the reason removes it. It never fails the check. Change the levels in `harness/measures.toml`.
- The review and the check run at the same time.
- A new skill, `verify`, tells agents which check fits a change, how to read its result and how to find the cause of a failure. It replaces `debug-a-failure`. An upgrade removes the old skill, unless you edited it.
- The writing rules for agent text are 12 short rules.
- `harness stats` shows five numbers beside the period before: repaired changes, your typed messages and the output tokens per merged change, the wait for the local check, and weakened tests that nobody disclosed. It needs about 1 second in this repository, not 17.
- `harness owner-queue` and `harness ledger` are gone. Agents write decisions for you into `docs/owner-queue.md` themselves. `owner-queue add` could replace that page with an empty one. A script that calls `owner-queue` now stops with an error.
- `harness` stops with an error when it cannot read a unit folder, a migration, a new test or a decision record. Before, it went on as if the file did not exist.
- `harness init`, `sync` and `upgrade` stop in your home folder, above it and in each folder that holds your global Claude Code or Codex settings. Before, `init` replaced the permissions of all your projects there.
- `harness init` keeps the rules of your project that make Claude Code ask first, for example before a push. They are in `own_ask` under `[agents]` in `harness/project.toml`.

## 0.3.0

**Before you upgrade**

- Install the 0.3.0 program first. The old one cannot do this upgrade.
- Turn off the Git hooks of an older version. They stop each commit until the upgrade is applied. `harness upgrade --check` prints the command. Later, delete the folder `.githooks`. Turn off a hook of your own that calls `harness` too, until the upgrade is applied.
- If your CI installs a fixed version of `harness`, the upgrade takes two pull requests. `harness upgrade --check` says what goes into the first. Merge the second soon after it: in between, CI fails on the default branch and on your other pull requests.
- The new checks are off until you turn them on. After the upgrade, merge `harness/gates.toml.harness-new`, `harness/quality.toml.harness-new` and `harness/tools.toml.harness-new` into your files.
- If a script of yours calls `harness accept`, `bench`, `lease`, `ledger verify` or `ratchet`, remove the call: it now stops with an error.
- The upgrade sets Claude Code to short answers, unless you chose a style. To change it, edit `outputStyle` in `.claude/settings.json`.

**Faster**

- A local check that you repeat without a change is done at once. In this repository it takes 0.3 seconds, not up to 2 minutes.
- On your computer, a change of documents alone starts no tests in Python, TypeScript and Go projects, once the new checks are on. CI still runs them.
- A pull request installs `harness` two times in CI, not three.
- CI can run your slow checks at the same time, in jobs of their own.

**Agents work alone for longer**

- In a new project, an agent can change tests, see whether it is logged in and set up a new task folder without waiting for you.
- Agents read about 40 % less instruction text.
- An upgrade brings the new instructions to your project and keeps each part that you wrote yourself.
- Agents report in one plain line per feature: what it does for you, and whether it is merged.
- In a new project, Claude Code runs its commands in a sandbox, which keeps them away from your other programs.

**More faults found, once the new checks are on**

- A private key or an access key of a known service in a change fails the check. It does not find ordinary passwords.
- Copied code is listed.
- A removed test, a changed expected value and a new skip are named in Rust, Python, JavaScript, TypeScript and Go.
- Python code is checked for security faults, and Rust projects for known vulnerabilities.

**Your project is safe**

- Setup, upgrade and cleanup keep your files, your rules and work that is not merged.
- Parallel Rust tasks each have their own build folder, so a check does not pass on the code of another task.
- `harness` no longer writes its own files through a link that a branch brings. It still runs the tests of the branch, so read a stranger's changes first.

**Gone**

- Almost 50 files from a new project. The full standards and document templates are now packs that you add when you want them.
- Rarely used commands: `accept`, `bench`, `hook`, `improve`, `lease`, `ledger verify`, `link-locations`, `pinned`, `ratchet`, `trust` and `upstream`. The scheduled `improve` job in CI goes too.
- The skills `dream` and `address-pr-comments`. `review-change` now covers review comments. A skill that you edited stays.
- Git hooks, and settings that had no effect. `harness doctor` names these settings.

## 0.2.3

- CI keeps its build cache, so later runs start faster.
- A new task folder can set itself up with your own command, such as a package install.

## 0.2.2

- You set the time limit of the quick check.
- CI installs only the tools that a check needs.

## 0.2.1

- Ready-made programs for Linux, macOS and Windows, each with proof of its origin.
- An upgrade from an older version runs in two safe steps.
- Go projects are checked for data races.
- Agents no longer ask before each command.

## 0.1.0

- The first version: agent instructions, checks and CI for your project.
