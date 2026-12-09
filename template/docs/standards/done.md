# Definition of done

Status: **Decided**
Owner: the owner
Date: 2026-12-05

The four states of a change and their evidence. Only the owner changes a rule. The gate is [HAR-01](harness.md#har-01-run-the-gate-before-reporting-done); the pull request body is [GIT-07](git-review.md#git-07-the-pull-request-body-carries-the-evidence).

## 1. States

| State | True when | Who claims it |
| --- | --- | --- |
| built | The new tests failed first and now pass; `verify fast` passes. | the author |
| verified | CI `required` is green at the head commit. | the author |
| done | Verified, the section 3 checklist is met, and the independent review found no blocker. | the author |
| accepted | The owner said so. | the owner only |

### DONE-01 Built, verified, done and accepted are different

- Rule: A claim names the highest state its evidence proves. A turn ended by `harness blocked` claims no state.

## 2. Evidence

### DONE-02 Give the command and the value you saw

- Rule: Every claim gives the exact command and the value it printed, copied, never retyped. For verified and done, give the CI `required` result at the head commit.

### DONE-03 Say what you did not run and why

- Rule: List each check you did not run, with its step ID and reason. A step that printed `UNKNOWN` failed.

## 3. Checklist per change type

### DONE-05 Each change type meets its checklist

- Rule: Before you claim done, meet the line for every type your change has. Every change also meets DONE-02, DONE-03, [GIT-01](git-review.md#git-01-commit-headers-follow-conventional-commits), [GIT-02](git-review.md#git-02-the-body-says-why-and-carries-the-required-trailers), [GIT-04](git-review.md#git-04-one-logical-change-per-commit-and-the-type-matches-the-diff), [GIT-06](git-review.md#git-06-pull-requests-stay-small), [AGT-02](agent-conduct.md#agt-02-stay-inside-the-plans-paths), the language pack's suppression rule (HAR-04 in the rust pack) and [GIT-08](git-review.md#git-08-an-independent-review-approves-every-change). Each language pack adds its own rules to these lines in its standards supplement.

| Type | Also meets |
| --- | --- |
| Feature | [DONE-06](#done-06-write-the-acceptance-check-before-the-code), [CODE-28](code.md#code-28-a-new-test-fails-first), [CODE-33](code.md#code-33-no-surviving-mutants-in-core-crates), [TEST-13](testing.md#test-13-coverage-points-at-gaps-and-is-never-the-goal) |
| User-facing | the pack's API doc format rule (DOC-08 in the rust pack), [TEST-14](testing.md#test-14-each-subcommand-has-cli-cases), [CODE-43](code.md#code-43-error-text-follows-one-style), [CODE-44](code.md#code-44-log-events-use-a-literal-message-and-listed-fields), [DOC-09](docs.md#doc-09-a-doc-changes-with-the-code-it-describes) |
| Trust boundary | [SEC-01](security.md#sec-01-each-trust-boundary-has-a-threat-entry), [SEC-03](security.md#sec-03-secrets-never-reach-logs-errors-argv-or-the-repo) |
| Hot path | [PERF-04](performance.md#perf-04-each-hot-path-has-a-benchmark-that-keeps-its-work) |
| Bug fix | A regression test that failed first, with `Fails-first:` ([GIT-02](git-review.md#git-02-the-body-says-why-and-carries-the-required-trailers)); [AGT-04](agent-conduct.md#agt-04-fix-the-cause), [TEST-03](testing.md#test-03-never-weaken-a-test-to-get-green) |
| Refactor | [CODE-32](code.md#code-32-changing-a-test-needs-a-reason), [CODE-02](code.md#code-02-size-limits), [CODE-46](code.md#code-46-keep-branching-low), [CODE-10](code.md#code-10-no-copies-that-drift), [GIT-12](git-review.md#git-12-versions-follow-semver-checked-by-tools) |
| Docs | [DOC-01](docs.md#doc-01-each-kind-of-doc-has-one-folder), [DOC-02](docs.md#doc-02-each-doc-opens-with-status-and-date-and-each-folder-readme-links-every-file), [DOC-04](docs.md#doc-04-adrs-follow-one-template-and-name-their-confirmation), [WR-14](writing.md#wr-14-read-it-fresh-before-you-finish) for agent files |
| Dependency | The owner agreed first ([AGT-07](agent-conduct.md#agt-07-ask-before-acts-the-owner-decides)); [CODE-40](code.md#code-40-a-dependency-needs-a-row), [SEC-05](security.md#sec-05-every-dependency-passes-the-deny-policy), [SEC-06](security.md#sec-06-a-new-version-waits-out-the-cooldown), [SEC-07](security.md#sec-07-build-time-code-needs-an-allowlist-flag), [PERF-07](performance.md#perf-07-size-and-startup-have-budgets) |
| Gate change | An owner-accepted ADR exists; [HAR-03](harness.md#har-03-never-weaken-a-gate), [HAR-07](harness.md#har-07-a-new-measure-starts-at-report), [HAR-10](harness.md#har-10-every-step-has-one-qm-row), [HAR-12](harness.md#har-12-each-check-proves-it-can-fail) |
| Release | The owner starts it ([AGT-07](agent-conduct.md#agt-07-ask-before-acts-the-owner-decides)); [GIT-12](git-review.md#git-12-versions-follow-semver-checked-by-tools), [GIT-13](git-review.md#git-13-the-changelog-is-generated-from-commits), [SEC-11](security.md#sec-11-releases-are-auditable-and-reproducible); the last scheduled run is green ([roadmap shared exit checks](../product/roadmap.md#shared-exit-checks)) |
| Spike | [RES-11](research.md#res-11-spikes-never-merge-code), [RES-02](research.md#res-02-each-note-has-date-recheck-date-scope-status-and-sources) |

### DONE-06 Write the acceptance check before the code

- Rule: Write the acceptance check first and see it fail. After two failed attempts to make it pass, stop, log both in the plan and return the work to the plan. An attempt is a fix you tried; a timeout or a tool that failed to start is not one.

## 4. Milestones

### DONE-07 A milestone is done when its acceptance tests pass and the owner accepts

- Rule: `harness accept <milestone>` and the [roadmap shared exit checks](../product/roadmap.md#shared-exit-checks) pass, so the milestone is verified. It is done when the owner accepts it; its plan then moves to `docs/plans/done/`. Milestone and feature ID patterns are in `harness/project.toml` `[accept]`; the acceptance IDs per milestone are in `harness/milestones.toml`.
- Checked by: `test-all`.

## Retired IDs

IDs are never reused ([STD-01](README.md#std-01-one-prefix-per-file-ids-never-reused)).

| ID | Title | Why |
| --- | --- | --- |
| DONE-04 | The evidence bundle matches the head commit | The evidence command was removed; the CI `required` result replaces the bundle. |
