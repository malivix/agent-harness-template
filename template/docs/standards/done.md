# Definition of done

Status: **Decided**
Owner: the owner
Date: 2026-12-05

Each of the four states of a change needs evidence. Only the owner changes a rule. See [HAR-01](harness.md#har-01-run-the-gate-before-reporting-done) for the gate and [GIT-07](git-review.md#git-07-the-pull-request-body-carries-the-evidence) for the pull request body.

## 1. States

| State | True when | Who claims it |
| --- | --- | --- |
| built | The new tests failed first and now pass. `verify fast` passes. | the author |
| verified | CI `required` is green at the head commit. | the author |
| done | The change is verified. It meets the checklist in section 3. The independent review found no blocker. | the author |
| accepted | The owner accepted the change. | the owner only |

### DONE-01 Built, verified, done and accepted are different

- Rule: Name the highest state the evidence proves. If `harness blocked` ends the turn, claim no state.

## 2. Evidence

### DONE-02 Give the command and the value you saw

- Rule: For each claim, copy the exact command and the value it printed. Never retype them. For verified and done, give the CI `required` result at the head commit.

### DONE-03 Say what you did not run and why

- Rule: List the step ID and reason for each check you did not run. Count `UNKNOWN` as a failure.

## 3. Checklist per change type

### DONE-05 Each change type meets its checklist

- Rule: Before you claim done, meet every row that applies to your change. Every change must also meet DONE-02, DONE-03, [GIT-01](git-review.md#git-01-commit-headers-follow-conventional-commits), [GIT-02](git-review.md#git-02-the-body-says-why-and-carries-the-required-trailers), [GIT-04](git-review.md#git-04-one-logical-change-per-commit-and-the-type-matches-the-diff), [GIT-06](git-review.md#git-06-pull-requests-stay-small), [AGT-02](agent-conduct.md#agt-02-stay-inside-the-plans-paths-or-the-tasks-files), the pack's suppression rule (HAR-04 in the rust pack) and [GIT-08](git-review.md#git-08-an-independent-review-approves-every-change). Each language pack supplement adds its own requirements.

| Type | Also meets |
| --- | --- |
| Feature | [DONE-06](#done-06-write-the-acceptance-check-before-the-code), [CODE-28](code.md#code-28-a-new-test-fails-first), [CODE-33](code.md#code-33-no-surviving-mutants-in-core-crates), [TEST-13](testing.md#test-13-coverage-points-at-gaps-and-is-never-the-goal) |
| User-facing | the pack's API doc format rule (DOC-08 in the rust pack), [TEST-14](testing.md#test-14-each-subcommand-has-cli-cases), [CODE-43](code.md#code-43-error-text-follows-one-style), [CODE-44](code.md#code-44-log-events-use-a-literal-message-and-listed-fields), [DOC-09](docs.md#doc-09-a-doc-changes-with-the-code-it-describes) |
| Trust boundary | [SEC-01](security.md#sec-01-each-trust-boundary-has-a-threat-entry), [SEC-03](security.md#sec-03-secrets-never-reach-logs-errors-argv-or-the-repo) |
| Hot path | [PERF-04](performance.md#perf-04-each-hot-path-has-a-benchmark-that-keeps-its-work) |
| Bug fix | A regression test that failed first, with `Fails-first:` ([GIT-02](git-review.md#git-02-the-body-says-why-and-carries-the-required-trailers)). Also meet [AGT-04](agent-conduct.md#agt-04-fix-the-cause) and [TEST-03](testing.md#test-03-never-weaken-a-test-to-get-green). |
| Refactor | [CODE-32](code.md#code-32-changing-a-test-needs-a-reason), [CODE-02](code.md#code-02-size-limits), [CODE-46](code.md#code-46-keep-branching-low), [CODE-10](code.md#code-10-no-copies-that-drift), [GIT-12](git-review.md#git-12-versions-follow-semver-checked-by-tools) |
| Docs | [DOC-01](docs.md#doc-01-each-kind-of-doc-has-one-folder), [DOC-02](docs.md#doc-02-each-doc-opens-with-status-and-date-and-each-folder-readme-links-every-file), [DOC-04](docs.md#doc-04-adrs-follow-one-template-and-name-their-confirmation), [WR-14](writing.md#wr-14-read-it-fresh-before-you-finish) for agent files |
| Dependency | The owner agreed first ([AGT-07](agent-conduct.md#agt-07-ask-before-acts-the-owner-decides)). Also meet [CODE-40](code.md#code-40-a-dependency-needs-a-row), [SEC-05](security.md#sec-05-every-dependency-passes-the-deny-policy), [SEC-06](security.md#sec-06-a-new-version-waits-out-the-cooldown), [SEC-07](security.md#sec-07-build-time-code-needs-an-allowlist-flag) and [PERF-07](performance.md#perf-07-size-and-startup-have-budgets). |
| Gate change | The owner accepted the ADR. Also meet [HAR-03](harness.md#har-03-never-weaken-a-gate), [HAR-07](harness.md#har-07-a-new-measure-starts-at-report), [HAR-10](harness.md#har-10-every-step-has-one-qm-row) and [HAR-12](harness.md#har-12-each-check-proves-it-can-fail). |
| Release | The owner starts the release ([AGT-07](agent-conduct.md#agt-07-ask-before-acts-the-owner-decides)). Meet [GIT-12](git-review.md#git-12-versions-follow-semver-checked-by-tools), [GIT-13](git-review.md#git-13-the-changelog-is-generated-from-commits) and [SEC-11](security.md#sec-11-releases-are-auditable-and-reproducible). The last scheduled run must be green ([roadmap shared exit checks](../product/roadmap.md#shared-exit-checks)). |
| Spike | [RES-11](research.md#res-11-spikes-never-merge-code), [RES-02](research.md#res-02-each-note-has-date-recheck-date-scope-status-and-sources) |

### DONE-06 Write the acceptance check before the code

- Rule: Write the acceptance check first and see it fail. After two failed attempts to make it pass, stop. Record both attempts in the plan and return the work to the plan.

## 4. Milestones

### DONE-07 A milestone is done when its acceptance tests pass and the owner accepts

- Rule: A milestone is verified when `harness accept <milestone>` and the [roadmap shared exit checks](../product/roadmap.md#shared-exit-checks) pass. It is done when the owner accepts it. Then move its plan to `docs/plans/done/`.
- Checked by: `test-all`.

`harness/project.toml` lists milestone and feature ID patterns under `[accept]`. `harness/milestones.toml` lists acceptance IDs per milestone.

## Retired IDs

IDs are never reused ([STD-01](README.md#std-01-one-prefix-per-file-ids-never-reused)).

| ID | Title | Why |
| --- | --- | --- |
| DONE-04 | The evidence bundle matches the head commit | The evidence command no longer exists. The CI `required` result replaces the bundle. |
