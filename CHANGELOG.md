# Changelog

What is new for you, in plain words. A section named `Next` is on `main` and not yet in a release.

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
