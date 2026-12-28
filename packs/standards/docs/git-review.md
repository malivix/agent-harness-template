# Git and review

Status: **Decided**
Owner: the owner
Date: 2026-12-05

The `commits` step applies the commit rules, with the values of `[commits]` in `harness/project.toml`. It only reports, also for the title of the pull request, so never force-push to repair a message.

## 1. Commits

### GIT-01 Commit headers follow Conventional Commits

- Rule: Use `type(scope): summary` or `type: summary` within the [QM-91](quality-measures.md#310-git-pull-requests-and-review) length. For a breaking change, add `!` and an `Api-change:` trailer.
- Checked by: `commits` (report).

- `type`: a [branch type](harness.md#32-workon), `style` or `revert`.
- `scope`: a unit name, a package name or a value of `[commits] scopes`.
- `summary`: an imperative verb in lower case, no final period.

### GIT-02 The body says why and carries the required trailers

- Rule: Say why you made the change and which option you rejected. Include each trailer that the diff requires. A trailer never grants approval.
- Checked by: `commits` (report), `review`.

| Trailer | Required when the commit | Value |
| --- | --- | --- |
| `Test-change:` | removes, skips or ignores a test, or changes an assertion or snapshot | why the old test was wrong |
| `Harness-change:` | changes a path in `[commits] harness_change_globs` (empty by default) | the rule ID or file |
| `Fails-first:` | adds a test for a bug fix | the command and failing line before the fix |
| `Large-change:` | belongs to a pull request over the GIT-06 limit | why it cannot be split |
| `Api-change:` | breaks semver (GIT-12) | what callers must change |
| `No-test:` | changes code under `[commits] code_globs` and no test in the unit | why no test can show it |
| `Not-a-secret:` | adds a false alarm of the `secrets` step (QM-214) | the file path, then why the value opens nothing |
| `Duplicate-code:` | keeps a copy that `duplicates` lists (optional) | the file of the copy, then why it stays. It keeps every copy in that file |
| `Urgent:` | is a `fix` that cannot wait (optional) | why |

Each value has at least the QM-91 number of words. `cleanup`, `fix`, `update` and `tidy` alone are reported.

### GIT-04 One logical change per commit, and the type matches the diff

- Rule: A `docs` or `chore` commit never touches files that match `[commits] code_globs`. Stage files by explicit path, never with `git add -A`.
- Checked by: `commits` (report), `review`.

## 2. Branches and history

### GIT-03 Branch names follow the pattern

- Rule: Use the [`harness workon`](harness.md#32-workon) pattern. A spike branch is `chore/sq-NN-<name>` and never merges.

### GIT-05 The forge controls branch history

- Rule: Follow the forge rules for pushes and merges. The pull request title is the squash header.
- To update a branch, rebase it or merge the branch that its pull request goes into, which is most often the default branch. A merge needs no force push. A merge of any other branch fails the `commits` step.

### GIT-14 Commits on the default branch are signed once the owner turns it on

- Rule: From then on, each commit on the default branch has a valid signature. Agents never hold a signing key.
- Checked by: `ruleset:signed-commits`.

## 3. Pull requests

### GIT-06 Pull requests stay small

- Rule: Keep a pull request under the QM-92 size, without lock files, snapshots and generated files. A larger one needs a `Large-change:` trailer with the reason. If the change gets a review, the reviewer must accept it, not the owner.

### GIT-07 The pull request body carries the evidence

- Rule: Link the issue and say what changed and why. Give the evidence of DONE-02 and DONE-03, each test-integrity finding, each `No-test:` trailer and each changed CLI case. Answer these questions.

1. Does each new name identify the item with the term that the project already uses?
2. Does each changed unit still do one job?
3. Does each new error path keep its cause and tell the user the fix?
4. Did each new test fail before the fix, and does it check a value from the spec?
5. Which docs describe the changed behavior, and did they change with it?

## 4. Review

### GIT-08 An independent review checks every risky change

- Rule: An agent merges a pull request only after CI `required` passes. For a [risky change](agent-conduct.md#autonomy-tiers), an independent agent review must also leave no open blocker.

### GIT-15 Agents push as a machine user

- Rule: Agents push as `[owner] bot_login` in `harness/project.toml`, or as the owner while it is empty. That user has write access, no admin role and no ruleset bypass.

### GIT-09 The reviewer works in a fresh context

- Rule: Start the reviewer with the `review-change` skill. Give it the diff, plan and spec, never the author's reasoning or chat. It never counts "this was checked" as approval.

### GIT-10 Severity decides the action

- Rule: A blocker stops the merge. Fix every confirmed finding in the same pull request, or link an issue when the fix is larger than the change. The owner settles a disagreement about a blocker.

- **blocker**: a wrong result, lost or half-written data, a security fault, or an unmet requirement.
- **major**: a broken design rule, a missing or weak test, or scope creep.
- **minor**: names, writing, small structure.

### GIT-11 Review covers judgment, not what checks cover

- Rule: The reviewer never repeats a finding of a gate step. Each finding names the input, the wrong result and the requirement it breaks.

## 5. Versions and changelog

### GIT-12 Versions follow semver, checked by tools

- Rule: Use semantic versioning. A [breaking change](compatibility.md#compat-01-each-public-contract-is-listed-with-its-snapshot) raises the major version. Keep one project version until a package has a separate release.
- Checked by: `commits`.

### GIT-13 The changelog says what is new for the user

- Rule: If a release tool generates `CHANGELOG.md`, do not edit it by hand. Otherwise add one line for each feature or fix that a user notices: what it does for them, in plain words, with no commit IDs or internal names.
