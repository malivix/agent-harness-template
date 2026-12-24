# Changelog

What is new for you, in plain words. A section named `Next` is on `main` and not yet in a release.

## 0.3.0

**Before you upgrade**

- If your CI installs a fixed version of `harness`, the upgrade takes two pull requests. `harness upgrade --check` says what goes into the first.
- If a script of yours calls `harness accept`, `bench`, `lease`, `ledger verify` or `ratchet`, remove the call: it now stops with an error.
- Git hooks from an older version stay until you delete them. `harness doctor` names them.

**Faster**

- A repeated local check takes 0.3 seconds, not up to 2 minutes: only steps whose files changed run again.
- A change of documents alone starts no tests.
- CI builds the runner once, not twice, for most changes.
- CI can run your slow checks at the same time, in jobs of their own.

**Agents work alone for longer**

- A new project no longer stops an agent for test files, package installs or a login check.
- The agent instructions are half as long, and an independent review finds faults before the merge.
- An upgrade brings the new instructions to your project and keeps each part that you wrote yourself.
- Reports have one plain line per feature: what it does for you, and whether it is merged.
- In a new project, Claude Code runs its commands in a sandbox and cannot stop your other programs.

**More faults found**

- A password or key is stopped before the commit.
- Copied code is listed.
- A removed test, a changed expected value and a new skip are named in Rust, Python, JavaScript, TypeScript and Go.
- Python code is checked for security faults, and Rust projects for known vulnerabilities.
- The output names the test that failed.

**Your project is safe**

- Setup, upgrade and cleanup keep your files, your rules and work that is not merged.
- Parallel tasks never share build results, so no check passes on the code of another task.
- A branch that somebody sends you cannot make `harness` write outside the project.

**Gone**

- Almost 50 files from a new project. The full standards and document templates are now packs that you add when you want them.
- Commands and checks that no project used, such as `accept`, `bench`, `lease` and `ratchet`.
- Git hooks, and 22 settings that had no effect. `harness doctor` names what you can delete.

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
