# Rulings

One line per ruling that still holds. The full text with reasons is at https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/rulings.md.

Every line is **Proposed**: an agent decided it inside the approved [design](design.md), and the owner can overrule it. "(owner)" marks an owner decision. To change a ruling, edit its line and the files it names. Never reuse a number.

Put a **new** ruling in its own file, `docs/rulings/<slug>.md`, with one line in the form of this page. Its name is the slug, for example `push-one-branch`. Two changes at once then never edit the same line. Read all rulings with `cat docs/rulings.md docs/rulings/*.md`.

## Authority, permissions and review

- R-384 (owner): In a new project, shell commands of Claude Code run in its sandbox, with `gh` outside. `[sandbox] claude = true` in `harness/policy.toml` makes `harness sync` write the block; a block that the project wrote stays. The deny rules gain `pkill` and `killall`, because an agent closed most programs of a person with one `pkill -f`. It replaces the part of R-93 that turned on no sandbox.
- R-4: Agents may use `gh api` for GET reads only.
- R-5: Commands that change forge settings, rulesets or secrets are T4 and denied to agents.
- R-6: Test and decision paths are T2 (review). Accepting an ADR stays T3.
- R-22: Precedence: owner in the task, recorded owner decisions, ADRs, standards, research.
- R-88 (owner): `main` here requires only the `required` check and blocks force pushes and deletion.
- R-91: Run a command that the sandbox denied again outside it (R-384). If that is refused, report the step as not run, and continue. It is no owner question.
- R-92 (owner): Sync installs no agent hooks and removes those an older version wrote. Project hooks, Git hooks and static permission rules stay.
- R-93 (owner): `unmatched = "allow"`: a command no deny rule names runs without a question. `harness hook` stays as a no-op.
- R-189 (owner): No template Git restrictions, no comment approval. PRs may edit policy and workflows; path findings are reports. ADR acceptance needs a real owner review.
- R-364: A small change (project documents, or one source file and its tests, with no public API, schema, dependency or security code) needs no independent review. Agent instructions, `harness/`, standards and CI files are never small.
- R-367: The reviewer may run tests. Half-written data is a blocker. The author fixes every confirmed finding, unless the fix is larger than the change (E76: 4 of 4 answers fixed the fault, 0 of 4 before).
- R-368: The pull request opens before the review, so that CI and the review run together. Auto-merge only where the default branch requires the CI check.
- R-370: The harness installs no Git hooks, and its own Git calls run none. `doctor` warns when `core.hooksPath` names a tracked folder, because a branch that you check out could then run programs. This replaces R-9. It proposes to narrow R-92, which says that Git hooks stay; the owner decides.
- R-379: Each command stops when Git tracks a link or submodule in `.artifacts/`, `.harness/`, `.worktrees/` or the scratch folder, or on the way there. `sync` and `init` stop when a tracked link leads one of their files out of the project. In those folders, a link that Git does not track is your own and stays allowed; R-82 covers the other files. This protects paths. It does not isolate you from the code of a branch that you check out: `verify` runs its tests, `doctor` runs its `[doctor] probes`, `workon` runs its `workon_setup` when `origin/HEAD` is not set, both find programs in a tracked `.harness/tools/bin`, `tools install` installs what its `harness/tools.toml` names, and Git runs the programs that your Git config names. Read the diff of a stranger before you run `harness` in it.

## Working method

- R-102: First compare one failing case and one valid control. Repeat on a different case.
- R-313: Reuse a test that exposes the failure. Add a case for a missing input, a test for a new behavior or required layer.
- R-314: For a missing case, prefer a row that also catches a different wrong fix.
- R-315: Run affected tests that the project command missed. The guide tells adopters to name each rules file by path in line 1 of the map.
- R-329: Word maximums per document kind and "no history in reference docs" are DOC-16 and DOC-17. A plan keeps one Progress entry.
- R-330: A docs-only or one-file change with no public API, schema, dependency or security change needs no plan and no local `verify full`.
- R-380: Keep the synthesis, not the raw record. An experiment ends as one row in [findings](research/findings.md); its raw record goes into the pull request text, and Git history holds the old ones. A finished plan of this repository is deleted. The owner asked for this on 2026-12-23.
- R-381 (owner): Move from Git to jj (Jujutsu). The [plan](plans/active/2026-12-23-move-to-jj.md) holds the steps. Git stays in use until each step lands.
- R-387: **Proposed.** In a jj repository `workon` makes a jj workspace with a bookmark for the branch, and it makes or removes one folder at a time. It removes with `git worktree remove` and `jj workspace forget`, because `jj workspace remove` runs `git worktree prune`. `jj workspace add` runs the person's own hooks (narrows R-370). Push with the plain tool, `git push` or `jj git push`. The runner has no push command: plain commands gave 40 of 40 right and signed pushes, and a command made nothing faster (E95).
- R-382 (owner): For every measurement and quality check (security, lint, duplicate code and others), use the tool that is fastest and most reliable. If none exists, write it in the runner crate.
- R-351: An evaluation rig runs clients without the operator's shell aliases and with stdin closed. Explain a surprising time gap before reporting it.

## Default text and install content

- R-363: The core install has seven skills. `review-change` includes the work of `address-pr-comments`; `dream` is gone. A test holds the word limits of installed text ([E75, E76](research/findings.md)).
- R-365: Text for agents follows Agent Technical English, ATE-01 to ATE-15, in the [writing guide](../packs/standards/docs/writing.md). It replaces the Simplified Technical English rule (R-101).
- R-366: Sync sets Claude Code's built-in `Concise` output style when the project names none. No check counts the words of a reply.
- R-17: `init` puts the managed block after the title of `AGENTS.md`, never on line 1.
- R-134: A local project with a good check command starts without instructions. The ten-line map is for teams that need a checklist.
- R-338: "How to work" tells agents to check other callers and copies of the faulty code before handover.
- R-339: `template/AGENTS.md` keeps, after the managed block, only "How to work", "Where things live" and "Done means".
- R-341: Correct a test that contradicts the spec if nothing newer supports it, and say so. If the spec looks wrong, run `harness blocked`; stop.
- R-342: The default install holds only `agent-conduct.md` of the standards. The rest is the opt-in `standards` pack; `[[adopt_pack]]` keeps it in older projects.
- R-343: Docs scaffolding is the opt-in `docs` pack. The default keeps `docs/owner-queue.md`. Pack files at `local` paths stay the project's.
- R-344: New projects require no `Harness-change:` trailer. It is opt-in; adopted projects keep theirs.
- R-346: Condensed rule cards do not ship. The path rule `docs.md` is gone too: the skill `write-docs` holds its rules. A cut needs proof that nothing uses the file.
- R-347: "How to work" says: if the project keeps a changelog, add an entry.
- R-354: The [text-only start](guide/text-only-start.md) is an optional path without the runner. The default does not change.
- R-357: The text-only block has one optional line that lets agents commit and push a work branch.
- R-361: "Done means" says to commit on the branch and to review the change, committed or not, unless it is a small change as agent-conduct.md defines it: only project documents, or one internal source file and its tests ([E77 to E83](research/findings.md)). It asks for a pull request and CI only with a remote.

## Skills: delivery, review and recovery

- R-133: Check a review quote against the reviewed head, or the merge base for deleted text. A wrong location does not close the finding.
- R-138: For shared Cargo inputs in a workspace with a root package, run `harness verify fast --all-units`.
- R-140: After a restore or link change, also run the affected Cargo tests with new target and build folders.
- R-143: Cargo recovery also runs doc tests for libraries and Clippy for all targets in the new folders.
- R-150: Match a report to the run folder, head, clean state and scope. Give PASS and REPORT separately.
- R-152: Test affected Cargo packages outside the workspace separately, including intermediate packages.
- R-157: A gate whose input another process changed is unconfirmed. Repeat it with the same scope in isolation.
- R-158: Give each Cargo recovery step its own temporary folder.
- R-161: Look up a disputed quote in the reviewed commit. Correct the location only when one line matches.
- R-165: Compare full test IDs with the expected set. Run missing tests directly.
- R-166: After an interruption, isolate inputs, build files and reports before a retry.
- R-167: After a restore or rapid edits, repeat Python tests with a new bytecode cache.
- R-168: After rebuilding an extension, use fresh interpreters and match each result to the loaded build.
- R-169: Give each retry an empty report folder. Keep the first failure.
- R-170: A direct nextest run uses the test step's folder and its explicit configuration path.
- R-181: Without Git, compare the reviewed inputs with each run.
- R-182: Keep one delivery skill.
- R-288: Collect final evidence after the commit. Keep staged results separate.
- R-322: The delivery skill has one advice line on waiting for CI; no prohibition, hook or size limit.

## Install, sync and upgrade

- R-371: Default CODEOWNERS list no tests, and Cargo paths only with the Rust pack. The guide tells the owner to require the `required` check, not a code owner review, unless agents have their own account. `upgrade-check` runs in the scheduled workflow, outside `required`, and a due upgrade fails that run. The policy allows reading a login state and secret names.
- R-10: `.harness-new` files are not ignored by Git, so they get settled.
- R-13: `harness sync` fills placeholders in the template text and never rebuilds the block.
- R-14: `upgrade --from` takes a folder. A Git ref comes later, cloned to a scratch folder.
- R-16: `init` ends by printing `harness tools install`. `verify` with no merge base is a first run against an empty base.
- R-20: Worktree and ledger locations and session ID sources stay as built.
- R-26: `init` writes `packages = "cargo"` when the root packs include rust and the project has units.
- R-80: Trust-bearing keys of `harness/project.toml` are read from the merge base. `sync` prints `held:` for each key the branch changed.
- R-81: `[harness] runner_rev` is a full commit ID; empty means the tag `v<runner_version>`. `verify --ci` checks the trusted pin.
- R-82: Generated workflows replace only unchanged generated copies; else `.harness-new`, which is drift. `init`, `sync` and `upgrade` check every path before the first write. They refuse a linked lock, and a folder link that leaves the project or enters a Git folder. A linked generated file stays, with a `.harness-new` copy beside it. `root_map` and `claude_file` name an `.md` file, `[forge] codeowners` a file named `CODEOWNERS`.
- R-83: Lock and migration paths are relative, plain and inside the project.
- R-94: CI clones `template_repo`, checks out `runner_rev` and runs `cargo install --path`. The tag is the fallback.
- R-95: `init` keeps the project's `AGENTS.md` text, Codex values, active hooks and own Claude Code deny rules (`own_deny`).
- R-96: A pack changes nothing that a project's own commands read. A step whose tool an older project does not use is SKIP.
- R-109: Adding a pack checks the request before writing, and keeps explicit packages, unit names and pending changes.
- R-110: `tools install --tier fast` is offered for a first check. The complete install stays the default.
- R-111: An upgrade keeps dropped Markdown files that retained documents link to, and hands them to the project.
- R-113: Linked worktrees use the main checkout's tool installation. Different pins need a separate clone.
- R-117: The upgrade preview reminds once of existing `.harness-new` copies.
- R-137: Start Cargo in `runner/`. Stop the setup if the clone or build fails.
- R-144: The installation guide links each core instruction file. Check the Git listing after staging.
- R-145: Before an upgrade, check every absent path and recover a verified project copy.
- R-146: During index recovery, compare the staged object, mode and path before and after the copy.
- R-197: The upgrade preview shows pack default changes at the same version. Pending edits stay on install, sync and upgrade.
- R-205: Upgrade and sync list held keys at the end. `sync --check --fail-held` returns 1 for held keys or differences.
- R-260: `harness sync --pinned` regenerates only with the trusted runner revision and no held settings.
- R-262: `[next_ci]` stages a CI change; activation takes only the exact merge-base values.
- R-263: `init --vcs git` before `git init` uses the project's own settings, never a parent checkout's.
- R-284: A runner that rejects `[next_ci]` stages its first upgrade in `[core.runner_upgrade]` of the policy.
- R-294: The released runner's defaults match the template (`example`, `HARNESS`). Only `HARNESS_ALLOW_UNPINNED_TOOLS=1` relaxes local pins.
- R-321: `doctor` reports a runner other than the pinned version. Only `verify --ci` enforces it.
- R-327: `[workspace] workon_setup` names one command, read from the default branch, that `workon` runs in a new worktree. A failure only warns.
- R-333: Opt-in `[ci] one_pr_changes` lets setup keys land in one PR; install and pin keys stay held. `rerun_on_review = false` drops the review trigger.
- R-352: Default `link_scope` is `docs/*.md` plus the standards, runbooks, product, architecture, decisions and plans folders.

## Trust and history

- R-24: The file walk skips folders with `CACHEDIR.TAG` and nested harness projects.
- R-28: With an installed runner, the pinned binary judges; core checks and quality come from the default-branch tip, project and policy from the merge base.
- R-29: `protected-diff` reads the merge-base policy, never the head's. CODEOWNERS names every core path and must be on the default branch first.
- R-32: `.git` at the root means Git. Below another checkout, no VCS only if that checkout ignores the folder or a workspace lists it.
- R-63: The judging default branch is `origin/HEAD`. A local run without that ref uses the setting of the checked-out branch.
- R-65: `CLAUDECODE`, `HARNESS_AGENT`, `CLAUDE_CODE_*` or `CODEX_*` marks an agent session.
- R-67: The runner accepts 40-digit and 64-digit object IDs.
- R-84: CI judges this repository with the runner built at the merge base.
- R-103: Without Git, each tier keeps its own snapshot. The first run of a tier checks all files.
- R-123: Snapshots keep literal backslashes on Unix and reject names that UTF-8 cannot represent.
- R-129: A snapshot stays pending until its gate completes. Pending or damaged snapshots repeat the checks.
- R-242: The first local edit cannot drop a check input: `uses` checks compare with the default commit.
- R-243: A staged check reads the Git index, not the working files.
- R-250: A merge preview is checked against its verified first parent.
- R-265: A PR preview without a valid `GITHUB_REPOSITORY` exits 4 before the base build.
- R-305: One pass reads gates and quality from one target commit and stops if the target moves.
- R-306: Both PR passes use the same checkout, target and comparison commits.

## Verdicts and steps

- R-19: Over a 480 s fast budget, `init` warns and does not refuse. `verify` enforces the deadline on planned steps.
- R-97: A tool that must see project dependencies is the project's own copy, then the pinned fallback.
- R-98: Code files with no gating program step give an UNKNOWN row `code`.
- R-99: Zero doc examples is SKIP. A test command that ran no test is UNKNOWN.
- R-107: A shared build input outside the units selects their local programs. Each unit needs its own usable check.
- R-108: A recognized summary of failed tests fails the step even at exit code 0.
- R-115: `--all-units` repeats a step for every unit. A retry shows skip and deferral reasons.
- R-119: One run uses one gate and report folder, chosen after locking.
- R-120: A blocked report shows the final FAIL and UNKNOWN rows of the latest completed gate.
- R-122: One lock per checkout covers direct and workspace verification.
- R-191: On Linux and macOS each CI program has its own process group, signalled at timeout. Local programs stay in the terminal group.
- R-194: Test lists share the step or tier deadline.
- R-195: The fast budget sums selected runs after unit expansion.
- R-196: Unit names and paths are literal in program arguments.
- R-209: Timeout cleanup sends up to two TERM requests, then always KILL to the original group.
- R-212: A version probe is bounded by the first selected step's limit and the remaining tier time.
- R-223: `{junit}` gives each run a new report path. Fixed paths stay as they are (OQ-010).
- R-224: A failed attempt inside a test case stays a finding.
- R-247: A nextest pass needs a root total that matches the distinct test names.
- R-276: `HARNESS_SUPERVISE_LOCAL=1` opts a local `verify` into process-group cleanup.
- R-297 (owner): A project may set the fast deadline from 1 s to 3600 s; default 480 s; the merge-base value counts.
- R-303: A suite-level error with clean cases is UNKNOWN.
- R-304: `{nextest-junit}` binds a new report store per invocation.
- R-372: A local run reuses a program step's clean pass for 24 hours while the command, environment, program, runner, pinned tool, merge base and each changed file that can select the step are the same. CI, `--staged` and the scheduled tier never do. When a step ran before it in the same run, the files are read again. A finding or a FAIL removes the pass, in every kind of run. `--rerun` drops the kept passes and runs all steps, `reuse = false` turns it off for one step. Measured here: a repeated `verify fast` takes 0.3 s, not 40 to 134 s.
- R-373: Before the first commit on a branch, a local run applies `when_changed` to the uncommitted files. Until now it ran every step. A clean checkout of the default tip still runs every step.
- R-391 (**Proposed**): `secrets` (QM-214) fails the fast tier for a new private key, provider token, or key or environment file. It matches fixed token forms only: a rule for `password = "..."` gave 42 false alarms in 7,370 public files. A `Not-a-secret: <path> <why>` commit trailer moves a false alarm to a report row, as `Test-change:` does. It keeps values out of every output. It is a core step (R-28), so a branch cannot switch it off.
- R-392 (**Proposed**): `init` reads every settings file that it keeps before its first write (a broken link stays as it is), and the CI setup quotes a unit folder with special characters. These two faults were OQ-006 and OQ-007; the 1,261 lines of Python that looked for them are deleted.
- R-317: `report_only` covers findings only. A timeout, signal or fault still fails.
- R-318: The over-budget note names up to two steps with the largest totals.
- R-320: In cargo mode, a changed build input outside all crates selects all crates, unless a plain `[[unit]]` row without crates owns it.
- R-324: A `{packages}` step runs one Cargo call per unit; no batched key.
- R-334: A step the branch removed stays known to `--step` and `--skip`.
- R-335: `--step`, `--skip` and `--shard` runs are partial. `shard_args` must name `{shard}` and `{shards}`.
- R-336: `verify --pre-commit` runs in-process checks and only program steps with `pre_commit = true`.
- R-345: `verify --pre-commit` leaves out `commits`. `harness commit-msg` judges the new message.

## Packs and tests

- R-1: No `gen` command; packs supply the code generator (API-10).
- R-2: Pack standards install in `docs/standards/<pack>/`.
- R-3: QM-11 allows one bool parameter; the Rust pack sets `max-fn-params-bools = 1`.
- R-7: The pure-crate Clippy file is an option for units with no I/O.
- R-8: `thread::sleep` is banned everywhere; a unit can allow it with a reason.
- R-15: Every pack pins its tools in `tools.toml` with an install kind (see R-97).
- R-18: Rust `diff-coverage` uses `[harness] crate_dir`; the generic default is `src/**`.
- R-27: The TypeScript format step checks JavaScript and TypeScript files only.
- R-127: JSON files and package manager locks select TypeScript checks.
- R-135: Each live fixture gets a new folder; a test removes only its own. Use separate checkouts for concurrent suites (OQ-003).
- R-136: Make a fixture's parent folder unique and keep the project name.
- R-198: Rust test discovery lists the whole workspace at both revisions.
- R-199: Cargo program steps keep explicit target and intermediate folder settings together.
- R-201: The merge base gets its own Cargo target during test discovery.
- R-207: Svelte components use the unit's declared checker for QM-05; both tsc modes stay.
- R-208: A step's `env_passthrough` takes exact parent names, never the parent review token.
- R-228: HAR-09 uses the larger count of source tests and nextest cases in CI.
- R-230: A missing test list for one unit is shown and never clears another unit's findings.
- R-244: Integration tests reserve a fresh parent under Cargo's temporary folder and remove it.
- R-245: An invalid or inconsistent Rust test list stops the comparison.
- R-273: Go race tests run uncached in the full tier for each module.
- R-274: `init` detects Go modules at the root and to depth two.
- R-319: Rust `code_globs` cover all workspace members' `src`; rule paths use `**/*.rs`.
- R-323: No platform key, doctest pre-skip, TypeScript de-duplication or Node pin check. The guide documents existing means.

## CI and runner delivery

- R-30: An explicit `[ci] install_harness` wins. With no install source the CI step fails.
- R-188: CI may restore Rust tools from an image with an independent digest. The normal installer and all checks stay.
- R-200: Linux may use verified publisher releases before the installer; each needs a project executable hash.
- R-202: The merge-base runner builds in a new folder, with the `harness-ci` profile if that inherits `release`.
- R-210: CI may reuse an installed runner that matches the full revision and a reviewed fingerprint; a miss builds from the pin.
- R-214: A direct binary's SHA-256 is checked before and after its version command.
- R-215: Each missing tool gets the fast limit for its whole install; installer clients never get `GH_TOKEN`.
- R-216: The generated CI install has the fast setup limit and a private build.
- R-219: A review comment starts no verification; approvals, dismissals and other reviews do.
- R-220: Each job builds in a private `harness-install` folder. Compiler caches are off by default.
- R-221: A compressed runner needs the R-210 fingerprint and a gzip hash.
- R-225: The merge-base build has its own setup limit, outside both verification budgets.
- R-226: Each base build uses a fresh worktree outside the checkout and removes only that.
- R-227: Each test inventory reserves its own path.
- R-238: `ci_env` applies after `env`, only with `--ci`.
- R-235: A passing CI gate prints its three slowest steps.
- R-239: Here, the fast job installs with the dev profile and shares its target within the job; the full job keeps `harness-ci`.
- R-240: A project can prepare R-200 as an offline local patch.
- R-246: Linux tool archives may be cached in a worker folder; each hit is verified.
- R-249: Jobs that miss the same archive share one download.
- R-251: If the CLI dies in CI, the active process group is stopped.
- R-252: `[forge] required_runner` sets labels for the required job alone.
- R-254: `[ci] require_runner_binary` rejects a miss or a custom install.
- R-255: `HARNESS_RUNNER_DIR` selects the exact digest when a worker keeps two builds.
- R-253: Rehearse a merge offline with full locked Cargo metadata before a long build.
- R-257: `HARNESS_TEMPLATE_TOOLS_ONLY=1` skips the template clone; needs R-254 and a read-only mirror.
- R-258: `HARNESS_CI_UNAVAILABLE=1` marks local deferrals unknown. Local access proves no worker access.
- R-259: Go tools may be restored from a trusted image bound to compiler, platform and pins.
- R-261: An explicit trial can require a verified tool image instead of a source build.
- R-268: A passing CI gate prints one line with the status of each step.
- R-269: A worker can check its runner pins before CI, without running the copy.
- R-270: `rust_on_runner_miss` delays Rust setup until the fallback needs it.
- R-272: Two tool sets may share a worker, staged by digest.
- R-277: With Issues disabled, a scheduled failure is reported in the job summary and stays red.
- R-280: That line shows the finding count of each REPORT step.
- R-282: The CI row of a failed scheduled link run prints the first 20 positions as `path:line:column`, with no URL. The scheduled workflow uploads the log with the whole list (R-394).
- R-285: Go tools and Lychee restore together in one step.
- R-286: Review notices are counted separately.
- R-289: Release bundles build with locked dependencies and an embedded revision. The owner publishes.
- R-291: Branch installs build in a fresh folder at a stable path.
- R-292: Linux releases use the musl target, with no dynamic loader.
- R-293: A release has five native builds and one resource archive. `release:` resolves by pinned version and target.
- R-295: Repeated test inventories reserve one stable path, or a unique one on contention.
- R-296: Setup commands and tool selection can be set per job.
- R-302: The packaged install verifies all four release proofs before installation.
- R-307: The merge-base build reserves its path as in R-295.
- R-316: Each default-branch push has its own `ci` concurrency group.
- R-325: Online link timeouts without errors give a REPORT row in CI.
- R-326: `runner-test` uses 8 test threads in CI.
- R-328: `[ci] cache_paths` is opt-in. Only passing default-branch pushes save the build cache.
- R-331: `[[ci.jobs]]` runs named full steps in parallel jobs or shards.
- R-332: `one_run_per_step` runs a step once for all changed units. `cache_when_changed` limits cache restores.
- R-337: `runner-test` runs four test binaries at a time locally and plain `cargo test` in CI.

## This repository, ledger and improvement

- R-23: This repository's harness is hand-written, has no lock and never upgrades itself.
- R-11: Here, a commit that changes a harness path needs a `Harness-change:` trailer.
- R-369: Nobody used `ratchet`, `bench`, `accept`, `pinned`, `lease`, `trust`, `improve`, `upstream`, `ledger verify`, the `in-flight` check, `THEIRS` rows, paired Go race runs, the notice socket or the ledger hash chain, so they are gone. `runner/src/retired.rs` keeps each retired command as one line of output and exit 0. `accept`, `bench`, `lease`, `ledger verify` and `ratchet` exit 2, because a script that still calls them must not go on without a result.
- R-46: Only the runner writes `verify`, `run`, `hook`, `blocked` and `owner` records. `ledger add` writes notes.
- R-85: The template's benefit is measured by the [measurement method](research/how-to-measure.md): owner attention per merged PR first.
- R-104: Only an explicit clean result with examined input counts as "found nothing".
- R-105: A repeated failure is one repository, class and rule, counted once per clean commit or named session.
- R-378: `workon` does not clone the Cargo build folder: it saved about 3 s of 17 here. Measure again for a workspace of many crates, where a trial saved 15 to 45 s.
- R-383: On macOS the runner starts itself once more with `LANG=C.UTF-8` (`C` where the system lacks it) when `LANG` and `LC_ALL` are not set. Git from Homebrew otherwise asks one system service for the language at each start. With five sessions at once, a small check took 0.24 s in place of 0.36 s (median of 30 runs each).
- R-385 (**Proposed**, replaces R-377): `duplicates` (QM-22) lists each block of a change that the project holds a second time. It compares function bodies outside tests, also with new names, from 60 tokens and 5 lines on. It reports and does not fail: all 10 findings in 259 commits here were useful, but only 56 of 80 in new versions of public crates and 12 of 20 in TypeScript. Before the first commit of a branch it compares with `HEAD`. A `Duplicate-code:` trailer accepts the copies in one file.
- R-386: The Rust pack checks known vulnerabilities in CI (`rust-audit`, a report, QM-64), as the other packs do. Its comments promised this step, and no step did it. cargo-deny was pinned already.
- R-388 (**Proposed**): The Python pack reports 14 security rules of Ruff in the fast tier (`py-security`): 10 of 10 planted faults, and 49 findings in 533,000 lines of installed packages, in under 0.1 s for each. The owner decides whether a finding stops the check.
- R-389 (**Proposed**): A final report has at most 100 words, more only to name a failure, another problem, a skipped check, a corrected test or a choice that the task did not ask for. The commit message holds the details. Measured: 170 against 307 words with the same facts (E88), and 188 against 249 with a nearly final text (E89).
- R-390 (**Proposed**): Four Python helpers that no job ran are deleted: `compare_permissions`, `compare_standards`, `read_standard` and `report_gate`. `git diff` and `rg` do the same work.
- R-394 (**Proposed**): Two parts of the runner are deleted, because they cost more than they help. The code that packed the positions of dead links into one line goes, with the command `link-locations` that read it: plain positions and an uploaded log do the same (R-282). The policy parity check goes: no command ran it, and the tests in `runner/src/policy/agent_rules.rs` keep what both agents must refuse and allow. The policy keys `match`, `not_match` and `no_examples` still load and do nothing.
- R-376: The merge-base run uses the current program when the commit that it was built from holds the same runner folder, Cargo files and toolchain file as the merge base. Else CI builds the merge base. Only a release build names its commit, so a job that installs a debug build still builds twice: here `full` gains and `fast` does not. 50 of the last 100 merges here did not change the runner; the second build took 13 to 20 s.
- R-375: A `!` glob in `when_changed` excludes paths in a local run. The Python, TypeScript and Go packs use it, so a change of Markdown files alone runs no tests and no code linter. A run with `--ci` ignores the `!` globs. 41 of the last 100 merges here changed only Markdown.
- R-374: `harness stats` prints five trend numbers: merged changes, wait for `verify fast`, share fixed within 7 days, owner items, failures by step. It narrows R-85. None is a gate.
- R-106: `harness stats` excludes notes. It counts first-parent commits as merged changes, because 223 of 313 squash commits here had no PR number.
- R-125: The ledger skips a damaged line, and the next record starts on its own line.

## Not listed

Dropped: superseded (R-21, R-25, R-40 to R-44, R-60 to R-62, R-64, R-68, R-86, R-87, R-89, R-90, R-100, R-340), experiment records (R-348 to R-350, R-353, R-355, R-356, R-358 to R-360, R-362; see the [findings](research/findings.md)) and one-off fixes that code and tests now hold, trials or optional probes (R-12, R-112, R-114, R-116, R-118, R-121, R-124, R-126, R-128, R-130 to R-132, R-139, R-142, R-148, R-149, R-151, R-153 to R-156, R-159, R-160, R-162 to R-164, R-171 to R-176, R-186, R-190, R-192, R-193, R-203, R-204, R-206, R-211, R-213, R-217, R-218, R-222, R-229, R-231 to R-234, R-236, R-237, R-241, R-248, R-256, R-264, R-266, R-267, R-271, R-278, R-279, R-281, R-283, R-287, R-290, R-299 to R-301, R-308 to R-312).

Code and docs can still cite a dropped number. The full text at 719c3d4 explains it.

Never used: R-33 to R-39, R-49 to R-59, R-69 to R-79.
