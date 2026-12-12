# Process, git, review and documentation measures

Background research from the nexo project, dated 2026-11-28; kept unchanged. Links to nexo files may not resolve.

- Date: 2026-11-28
- Recheck: 2027-02-28
- Scope: machine measures for commits, history, pull requests, review, releases, decisions, docs, CLI output and logs. Code metrics such as clippy lints, coverage, mutation and duplication live in rust-quality.md (rust pack). This note verifies and extends that note. It does not repeat it.
- Labels: **[V]** means confirmed today against the tool's repository, crates.io, npm or the primary source. **[U]** means UNVERIFIED: memory or a secondary source only.

## 0. Answer first

1. Most process measures have no Rust tool that a gate can call. Seven small `cargo xtask` checks fill the gap: `commits`, `history`, `pr-size`, `pr-evidence`, `error-style`, `log-schema` and `diff-coverage`. Each reads `git` output or source with `syn`. None needs Node or Python.
2. Use outside Rust binaries only where they are mature and verified: rumdl, lychee, typos, Kingfisher, trycmd, cargo-semver-checks, release-plz with git-cliff, cargo-dist, tokei, hyperfine. Use kimun for history analytics in the scheduled tier only, because it is young.
3. History analytics (churn, hotspots, change coupling, truck factor, change entropy, DORA) predict defects or delivery health in the literature. None has an evidence-based gate threshold. All run scheduled and report only. They steer where reviewers and agents look.
4. Review evidence says review finds mostly evolvability defects, not bugs, and that review coverage matters. So gate on "every change is reviewed" and on small diffs. Do not gate on checklist ticks.
5. Readability formulas fail on technical prose. Keep the existing sentence-length and word-list rules as the gate. Report the Flesch-Kincaid grade only.
6. Corrections to rust-quality.md (rust pack): markdownlint-cli2 really is 0.24.2 (npm, 2026-11-20) [V], so that open question is closed. Nosey Parker is archived [V]; use Kingfisher for secret scanning. `syn` is now at 3.0.10 [V], so the harness `syn` choice needs a version pin check.

## 1. How each measure is recorded

Every measure has eight fields, in this order:

1. **Measures:** what it measures, with the exact formula or definition.
2. **Evidence:** what it predicts and its known weaknesses, with a citation.
3. **Tool:** the best Rust tool today, with repository, version, release date and maintenance state.
4. **xtask call:** how `cargo xtask` calls it and what machine output it gives.
5. **Threshold:** a number with its source, or "no evidence-based threshold, start report-only and ratchet".
6. **Tier:** fast (every edit, under about 30 seconds), full (before a commit or PR), or scheduled (nightly or weekly).
7. **Gate:** gate (fails the build) or report-only, and why.
8. **Gaming:** how an AI coding agent could game it, and the counter-measure.

"Ratchet" means the harness stores the current value in `harness/ratchets/` and fails when it gets worse. It never fails for staying the same.

## 2. Commits and history

### M01 Conventional Commit header

- **Measures:** each commit header matches `type(scope)!: summary` from Conventional Commits 1.0.0. `!` or a `BREAKING CHANGE:` footer marks a break. Pass or fail per commit [V: conventionalcommits.org/en/v1.0.0].
- **Evidence:** no study links the format to defects. Its value is mechanical: release-plz and git-cliff derive the version bump and changelog from it. A wrong type gives a wrong semver bump. Weakness: the type is self-reported and can lie.
- **Tool:** `committed` 1.1.12, 2026-11-04, crate-ci, active [V: crates.io, GitHub release]. Config `committed.toml`. Keys: `style = "conventional"`, `subject_length` (default 50), `line_length` (72), `imperative_subject`, `subject_capitalized`, `subject_not_punctuated`, `no_fixup`, `no_wip`, `allowed_types`, `allowed_scopes`, `merge_commit`, `allowed_author_re` [V: `docs/reference.md`]. Range mode finds the merge base itself [V]. Alternatives: cocogitto 7.0.0 (2026-03-04, last push 2026-04-22) [V], convco 0.7.2 (2026-09-03) with `convco check <range>` and `--from-stdin` [V], commitlint-rs 0.2.4 [V]. The output format and exit codes of `committed` are not documented [U].
- **xtask call:** the harness already owns `cargo xtask commit-msg <file>` and the `commits` check ([harness.md section 8.4](../../../template/docs/standards/harness.md)), because it adds trailer rules no tool has. Keep that. Read commits with `git log --format=%H%x00%B%x00 <base>..HEAD`. Emit one JSON line per failing commit: `{"sha","rule","detail"}`. Optionally run `committed <base>..HEAD --no-merge-commit` as a second opinion in the full tier.
- **Threshold:** zero bad commits. Header at most 72 characters, which the harness already chose over the 50 default.
- **Tier:** fast (commit-msg hook and pre-push).
- **Gate:** gate. The release pipeline depends on it.
- **Gaming:** an agent labels a breaking change as `fix` to avoid a major bump. Counter: cargo-semver-checks (M21) compares the API, not the label. An agent picks `chore` to skip the changelog. Counter: xtask fails `chore` or `docs` when the diff touches `crates/*/src`.

### M02 Commit trailers

- **Measures:** presence and form of required trailers. The harness requires `Test-change:` when a test or assertion is removed or weakened, and `Fails-first:` for a bug-fix test ([harness.md section 8.4](../../../template/docs/standards/harness.md)). Read with `git log --format='%(trailers:key=Test-change,valueonly)'` [V: git-scm.com pretty-formats].
- **Evidence:** none direct. It turns a judgment rule into a mechanical prompt for the reviewer.
- **Tool:** no Rust tool checks custom trailers. xtask only.
- **xtask call:** in the `commits` check. Detect test removal from `git diff --numstat` and from removed lines that contain `assert`, `#[test]` or added `#[ignore]`.
- **Threshold:** zero missing trailers.
- **Tier:** fast.
- **Gate:** gate.
- **Gaming:** an agent writes `Test-change: cleanup`. Counter: a minimum of 8 words and a word blocklist (`cleanup`, `fix`, `update`) in the trailer value. The reviewer still reads it.

### M03 Commit atomicity (tangled changes)

- **Measures:** whether one commit mixes unrelated work. Proxy: number of distinct crates touched, and whether the scope in the header names one of them. Formula: `tangle = crates_touched(commit)`; flag when `tangle > 1` and the scope is not a listed cross-cutting scope.
- **Evidence:** Herzig and Zeller found up to 15 percent of bug fixes in five Java projects were tangled (MSR 2013). Tangling mislabels about 16.5 percent of files in bug datasets [V: abstract, author PDF]. Weakness: some real changes span crates, such as a port and its adapter.
- **Tool:** none in Rust. xtask with `git diff --name-only` and the crate map from `cargo_metadata`.
- **xtask call:** in the `commits` check, full tier. JSON: `{"sha","crates":[...],"scope"}`.
- **Threshold:** no evidence-based threshold, start report-only and ratchet.
- **Tier:** full.
- **Gate:** report-only at first. Promote to a gate if it stays quiet for a month.
- **Gaming:** an agent uses a broad scope such as `core`. Counter: `allowed_scopes` equals the crate list plus a short fixed list.

### M04 Linear history

- **Measures:** count of merge commits in `<base>..HEAD`: `git rev-list --merges <base>..HEAD | wc -l` [V: git docs pattern]. Linear means zero.
- **Evidence:** no defect study. It makes `git bisect` and the per-commit gate meaningful, since every commit on `main` passed the gate alone. GitHub rulesets offer "Require linear history", which allows only squash or rebase merges [V: GitHub rulesets docs].
- **Tool:** the GitHub ruleset is the real gate. `committed --no-merge-commit` also catches it [V]. xtask counts merges locally.
- **xtask call:** `commits` check. Output is the count.
- **Threshold:** zero.
- **Tier:** fast.
- **Gate:** gate.
- **Gaming:** none useful for an agent. A force push could rewrite history. Counter: the ruleset "Block force pushes" rule [V] and the guard denies `git push --force`.

### M05 Signed commits

- **Measures:** share of commits on `main` with a valid signature. Read `git log --format='%H %G?'`. Codes: `G` good, `B` bad, `U` unknown validity, `X` expired signature, `Y` expired key, `R` revoked key, `E` cannot check, `N` none [V: git-scm.com pretty-formats]. Formula: `signed_ratio = count(G) / commits`.
- **Evidence:** a signature proves which key made the commit. It says nothing about quality. Its value is supply chain: it stops a forged author on `main`. GitHub rulesets can require signed commits [V].
- **Tool:** git itself. SSH signing needs `gpg.format=ssh` and an allowed signers file [U: details not re-checked today]. No Rust wrapper is needed.
- **xtask call:** scheduled `history` check over `main`. JSON: `{"sha","status"}` for each non-`G` commit.
- **Threshold:** 100 percent `G` on `main` once the owner turns signing on.
- **Tier:** scheduled locally; the ruleset enforces it on push.
- **Gate:** the ruleset is the gate. xtask reports.
- **Gaming:** an agent with the signing key signs anything. Counter: keep signing keys outside the agent sandbox. The owner's squash merge on GitHub creates the signed commit on `main` [U: that GitHub signs web merges was not re-checked today]. The guard denies `git config` writes to `user.signingkey` and `gpg.*`.

### M06 Secrets in the diff and in history

- **Measures:** count of credential-like strings in staged changes and in history. Detection is rule-based (regex plus entropy).
- **Evidence:** a leaked secret is an incident regardless of code quality. Weakness: false positives on test fixtures.
- **Tool:** Kingfisher 2.20.0, 2026-11-22, `mongodb/kingfisher`, Rust, Apache-2.0, active [V: GitHub]. Outputs JSON and SARIF; scans git history and staged changes without a git binary [V: README]. **It validates found secrets live against providers by default.** Always pass `--no-validate` so no candidate leaves the machine [V: README]. Nosey Parker is archived (last release v0.24.0, 2025-05-08) [V]. gitleaks 8.30.1 (Go) is the CI-only alternative [V]. ripsecrets 0.1.11 (Rust, 2025-05-27) is small and quiet [V].
- **xtask call:** `kingfisher scan . --staged --no-validate --format json` in fast; full history scan in scheduled. Exit code semantics not confirmed [U]; parse the JSON and count findings instead.
- **Threshold:** zero findings, with an allowlist file for test fixtures.
- **Tier:** fast (staged), scheduled (history).
- **Gate:** gate.
- **Gaming:** an agent splits a key across two literals or base64-encodes it. Counter: the guard already denies edits to `.env*`, `*.pem` and `*.key`. The allowlist file is protected, so only the owner adds exceptions.

## 3. Pull requests and review

### M07 Pull request size

- **Measures:** `size = lines_added + lines_deleted` over `git diff --numstat <merge-base>..HEAD`, excluding paths in `harness/pr-size-exclude.toml` (lock files, snapshots, generated code). Also `files_changed`.
- **Evidence:**
  - Google's guide says about 100 lines is usually reasonable and 1000 lines is usually too large. It notes that 200 lines across 50 files is also too large [V: google.github.io/eng-practices small CLs].
  - SmartBear's Cisco study (2,500 reviews, 3.2 million lines) reports defect discovery falls sharply above 200 lines per review. It reports almost no defects found past 400 lines [V: SmartBear write-ups]. Weakness: a vendor white paper, not peer reviewed.
  - Google reports a median change of 24 lines [U: secondary sources only].
  - Kudrjavets and others found PR size does not predict time to merge (MSR 2022) [V: arXiv 2203.05045 abstract]. So small PRs buy review depth, not speed.
  - Failed agent PRs touch more lines and files than merged ones (Ehsani and others, arXiv 2601.15195) [V: search abstract].
- **Tool:** none in Rust. xtask `pr-size` with `git diff --numstat`.
- **xtask call:** JSON `{"added","deleted","files","excluded":[...]}`.
- **Threshold:** warn at 400 changed lines (SmartBear ceiling). Fail at 1000 (Google "usually too large"). Fail at more than 30 files. The 30-file number has no source; it is a start value.
- **Tier:** fast (local preview) and full (CI).
- **Gate:** gate at 1000, report at 400. A `Large-change: <reason>` trailer, accepted by the owner label, bypasses it.
- **Gaming:** an agent splits one change into many PRs that do not build alone. Counter: every PR runs the full gate on its own. An agent moves code into an excluded path. Counter: the exclude file is protected, and xtask checks excluded paths are really generated (header marker).

### M08 Review coverage

- **Measures:** `review_coverage = merged PRs with at least one approving review by someone other than the author / merged PRs`.
- **Evidence:** McIntosh and others studied Qt, VTK and ITK (MSR 2014; EMSE 2016). Low review coverage linked to up to two extra post-release defects per component; low participation, up to five [V: abstract]. Weakness: coverage alone did not guarantee few defects [V].
- **Tool:** the GitHub ruleset "Require a pull request before merging" with required approvals and "approval from someone other than the last pusher" [V: GitHub rulesets docs]. xtask reads merged PRs with `gh api` in the scheduled tier.
- **xtask call:** scheduled `review-report`. JSON per PR: `{"number","approvals","reviewers"}`.
- **Threshold:** 100 percent (every change reviewed). The source is the McIntosh result plus the harness rule that only the owner accepts.
- **Tier:** scheduled (report); the ruleset enforces it at merge.
- **Gate:** the ruleset is the gate.
- **Gaming:** an agent "reviews" its own PR through a second agent that rubber-stamps it. Counter: the owner's approval is the required one. The agent reviewer's output is advice. Measure participation too: count review comments that changed the code (next item).

### M09 Review usefulness

- **Measures:** `useful_ratio = review comments followed by a change to the commented lines / review comments`.
- **Evidence:** Bosu and others defined usefulness this way at Microsoft and found usefulness drops as the number of files in a change rises (MSR 2015) [U: not re-checked today]. Bacchelli and Bird found reviews find fewer defects than expected; understanding the change is the main work (ICSE 2013) [V: abstract]. Mäntylä and Lassenius found about 75 percent of review findings are evolvability defects (TSE 2009) [V]. Beller and others replicated the 75 to 25 split in open source (MSR 2014) [V].
- **Tool:** none. xtask over `gh api` review comments and later commits.
- **xtask call:** scheduled. JSON per PR.
- **Threshold:** no evidence-based threshold, start report-only and ratchet.
- **Tier:** scheduled.
- **Gate:** report-only. It describes the reviewer, not the change.
- **Gaming:** a reviewer agent posts trivial comments the author agent then "fixes". Counter: count only comments that the owner did not resolve as noise; read the trend, never reward the number.

### M10 Review checklist

- **Measures:** whether the PR template checklist is complete. Pass or fail per box.
- **Evidence:** a controlled experiment with 70 mostly novice developers found checklists helped in some tasks. It found no strong link between guidance and review performance (Gonçalves and others, EMSE 2022) [V: abstract]. Given Mäntylä's result, a checklist for this repo targets evolvability: names, single purpose, error handling, tests that fail first, docs touched.
- **Tool:** none needed. The template lives in `.github/pull_request_template.md`.
- **xtask call:** `pr-evidence` (M11) checks that every box is ticked or struck with a reason.
- **Threshold:** all boxes answered.
- **Tier:** full.
- **Gate:** gate on "answered", never on "ticked". A ticked box proves nothing.
- **Gaming:** an agent ticks every box. Counter: each box that a machine can check is replaced by its check id. The template keeps only judgment questions, which the owner reads.

### M11 PR evidence block (Danger-style rules)

- **Measures:** rules over the PR diff and body. Examples:
  - `src` changed without a test change;
  - a public API snapshot changed under a commit type that skips the changelog;
  - a new dependency without an allowlist row;
  - a new ADR without an index entry;
  - a CLI output change without a snapshot update.
- **Evidence:** none in the literature as a measure. It is the Ruby and JS "Danger" practice (npm `danger` 14.1.0, 2026-10-26) [V]. Ehsani and others found failed agent PRs often fail CI [V: abstract], so cheap pre-CI rules pay off for agents.
- **Tool:** no Rust Danger. Worth building as xtask `pr-evidence`: about one module. Rules are data in `harness/pr-rules.toml`.
- **xtask call:** reads `git diff --name-status <merge-base>..HEAD` and the PR body file. JSON: `{"rule","paths","message"}`.
- **Threshold:** zero failed rules.
- **Tier:** full.
- **Gate:** gate for mechanical rules; report for heuristics such as "src without tests".
- **Gaming:** an agent adds an empty test file to satisfy "tests changed". Counter: the rule needs a new or changed `#[test]` function, and mutation testing on changed lines ([harness.md section 8.3](../../../template/docs/standards/harness.md) `mutants`) proves the test checks something.

### M12 CODEOWNERS coverage

- **Measures:** share of protected paths that a CODEOWNERS rule covers; count of rules that match no file.
- **Evidence:** Bird and others found that more minor contributors link to more failures in Windows (FSE 2011) [V: secondary summaries]. Ownership rules route changes to the person who knows the code. With one owner, the value is narrower: it forces owner review on `harness/`, `docs/standards/` and `.github/`.
- **Tool:** GitHub reads `CODEOWNERS`. Rust parsers are stale: `codeowners` 0.1.3 (2017) and `codeowners-rs` 0.1.1 (2023) [V: crates.io]. GitHub has a CODEOWNERS errors API [U].
- **xtask call:** a small parser in xtask: glob each pattern against `git ls-files`, and compare with the protected list in `harness/guard.toml`. JSON: `{"unmatched_patterns","uncovered_protected"}`.
- **Threshold:** zero unmatched patterns; zero uncovered protected paths.
- **Tier:** fast.
- **Gate:** gate.
- **Gaming:** an agent edits CODEOWNERS to remove itself from review. Counter: CODEOWNERS is a protected file under the guard and owned by the owner.

## 4. History analytics (scheduled, report-only)

These read git history. All are report-only because no study gives a portable cut-off. Rahman and Devanbu found process metrics predict defects better than code metrics across 85 releases of 12 projects (ICSE 2013). Code metrics change little between releases [V: abstract and summaries]. A 700-project reanalysis held the result (Majumder and others, arXiv 2008.09569) [V]. That is why the scheduled tier computes them even though nothing gates on them.

Tool choice for this section:

| Tool | Version, date | Language, license | Fit |
| --- | --- | --- | --- |
| kimun (`km`) | 0.53.0, 2026-11-25 | Rust, MIT | hotspots, churn, ownership, bus factor, temporal coupling, Halstead, MI, cognitive complexity; JSON output; `cargo install kimun` [V: crates.io, README]. Young: repo created 2026-02-07, 28 stars [V]. |
| hotspots-cli | 5.0.2, 2026-11-27 | Rust, MIT | function-level risk with churn and recency; JSON and SARIF; `hotspots diff --policy` gate [V: README]. 6 stars [V]. |
| codelore | 0.30.0, 2026-09-09 | Rust, GPL-3.0 | code-maat port on gix [V: crates.io; README via search]. GPL. |
| code-maat | v1.0.4, 2023-02-20 | Clojure, GPL-3.0 | the reference implementation; needs a JVM [V]. |
| gix (library) | 0.91.0, 2026-11-22 | Rust, MIT or Apache-2.0 | pure-Rust git for an xtask fallback [V]. |

Decision: run kimun pinned in the scheduled tier. Keep a fallback plan: each formula below is small enough to compute in xtask from `git log --numstat`. If kimun stalls, xtask takes over. Do not adopt GPL tools as dependencies.

### M13 Code churn (relative)

- **Measures:** per file over a window: `churned = added + deleted`; relative churn `= churned / LOC`; also `commits per month`. kimun reports churn rate as commits per month with HIGH above 4 [V: README].
- **Evidence:** Nagappan and Ball found absolute churn predicts defect density poorly but relative churn predicts it well (ICSE 2005). Accuracy was 89 percent on Windows Server 2003 SP1 [V: abstract]. code-maat notes pre-release churn predicts post-release defects [V: README]. Weakness: one proprietary system; churn in an agent-written repo is high everywhere early on.
- **Tool:** `km churn --format json` [V: README].
- **xtask call:** scheduled `quality-report` stores the JSON under `.artifacts/history/`.
- **Threshold:** no evidence-based threshold, start report-only and ratchet. Track the top 10 files only.
- **Tier:** scheduled (weekly).
- **Gate:** report-only. Churn is a pointer for review, not a fault.
- **Gaming:** an agent avoids touching a file that needs work. Counter: never reward low churn; use the list to pick refactoring targets.

### M14 Hotspots (complexity times change frequency)

- **Measures:** Tornhill's hotspot: `score = commits(file, window) × complexity(file)`. kimun uses exactly this [V: README]. hotspots-cli uses a per-function local risk score `LRS = 1.0 R_cc + 0.8 R_nd + 0.6 R_fo + 0.7 R_ns` (cyclomatic, nesting, fan-out, non-structured exits, each log-scaled and capped), plus churn, touch and recency terms [V: README].
- **Evidence:** "Your Code as a Crime Scene" (Tornhill, 2015; 2nd edition 2024) [U: edition date from memory]. The idea rests on the churn and process-metric results above. Weakness: complexity uses a proxy (indentation or cyclomatic), and Rust macros hide control flow.
- **Tool:** `km hotspots --format json`. hotspots-cli is an option for function level.
- **xtask call:** scheduled, stored per week so the trend is visible.
- **Threshold:** no evidence-based threshold, start report-only and ratchet. Report the top 10 and flag any file that enters the top 10.
- **Tier:** scheduled.
- **Gate:** report-only.
- **Gaming:** an agent splits a hot file into many files so each scores low. Counter: aggregate by module and crate too; the file-size and complexity gates already exist.

### M15 Change coupling (temporal coupling)

- **Measures:** how often two files change in the same commit.
  - code-maat degree: `degree = shared_revs / mean(revs_a, revs_b) × 100` [V: `logical_coupling.clj` source]. Defaults: min revs 5, min shared revs 5, min coupling 30, max coupling 100, max changeset size 30 [V: README].
  - kimun strength: `shared / min(commits_a, commits_b)`; STRONG at 0.5 or more, MODERATE from 0.3 [V: README]. The two formulas differ. Pick one and state it.
- **Evidence:** Gall, Hajek and Jazayeri introduced logical coupling from release history (ICSM 1998) [U]. Zimmermann and others mined co-changes to predict related edits (TSE 2005) [U]. D'Ambros, Lanza and Robbes linked change coupling to defects (WCRE 2009) [U]. Weakness: large commits create false pairs; that is why code-maat caps change set size at 30.
- **Tool:** `km tc --format json` [V: command name]. JSON field names not checked [U].
- **xtask call:** scheduled. xtask keeps only pairs in different crates, which signal a hidden dependency the layer check cannot see.
- **Threshold:** code-maat defaults as filters (5 revs, 30 percent). No evidence-based alarm threshold; report cross-crate pairs above 50 percent.
- **Tier:** scheduled.
- **Gate:** report-only.
- **Gaming:** an agent splits coupled edits into separate commits. Counter: compute coupling per PR (squash commit), not per raw commit.

### M16 Truck factor and ownership

- **Measures:** Avelino and others' truck factor. Degree of authorship per developer and file: `DOA = 3.293 + 1.098 FA + 0.164 DL − 0.321 ln(1 + AC)`. FA is 1 if the developer created the file, DL counts their changes, AC counts others' changes. A developer is an author when normalized DOA is above 0.75 and absolute DOA is at least 3.293. Remove top authors greedily until authors cover under 50 percent of files; the count removed is the truck factor [V: ICPC 2016 paper, arXiv 1604.06766]. They found 65 percent of 133 popular systems had a truck factor of 2 or less [V].
- **Evidence:** Bird and others: more minor contributors link to more failures (FSE 2011) [V: secondary]. Thongtanunam and others: 13 to 58 percent of "minor" contributors are major once review is counted (ICSE 2016) [V: secondary]. Weakness here: one human owner and agents that commit under the owner's name make author identity meaningless.
- **Tool:** `km knowledge` (ownership, bus factor) [V: README]. It uses its own rule, not DOA: authors hold at least 75 percent of the main author's lines [V].
- **xtask call:** scheduled. To make it meaningful, count the agent named in a `Co-Authored-By:` or `Agent:` trailer as the author.
- **Threshold:** no evidence-based threshold. Truck factor is 1 by design for a solo owner.
- **Tier:** scheduled.
- **Gate:** report-only.
- **Gaming:** not applicable to agents. Use the inverse: files no human has read since an agent wrote them. Report files whose last human-reviewed commit is older than the last agent commit. This is a new measure; worth building in xtask as a spike.

### M17 Change entropy

- **Measures:** Hassan's entropy of changes. For a period with changes spread over n files, `p_i = changes_in_file_i / total_changes`, `H = −Σ p_i log2 p_i`, normalized by `log2 n` [U: exact normalization not re-checked]. kimun reports diffusion entropy as Shannon entropy of modified lines over files divided by its maximum [V: README].
- **Evidence:** Hassan found change entropy predicted faults better than prior modifications or prior faults on six open-source systems (ICSE 2009) [V: abstract]. Kamei and others built just-in-time defect models from change metrics (lines added, files, entropy, experience) with 68 percent accuracy and 64 percent recall over 11 projects (TSE 2013) [V: abstract].
- **Tool:** `km impact --format json` includes `diffusion` [V: README].
- **xtask call:** full tier on the PR diff, scheduled on `main`.
- **Threshold:** no evidence-based threshold, start report-only and ratchet.
- **Tier:** full (per PR, as a risk label) and scheduled.
- **Gate:** report-only. Use it to label a PR "high risk: read slowly".
- **Gaming:** an agent hides scatter by squashing. Counter: compute on the squashed PR diff, which is what merges.

### M18 Self-admitted technical debt

- **Measures:** count of comments with debt markers: `TODO`, `FIXME`, `HACK`, `XXX`, `workaround`, `temporary`. Ratio per 1000 code lines.
- **Evidence:** Potdar and Shihab found such comments in 2.4 to 31 percent of files in four projects (ICSME 2014). Only 26.3 to 63.5 percent were later removed [V: abstract].
- **Tool:** xtask regex over comments from `proc-macro2` or `syn` tokens. The harness `todo-comments` check already requires an issue id ([harness.md section 8.5](../../../template/docs/standards/harness.md)).
- **xtask call:** fast. JSON `{"path","line","marker","issue"}`.
- **Threshold:** zero markers without an issue id (existing gate). Total count ratchets.
- **Tier:** fast.
- **Gate:** gate on missing issue id; ratchet on count.
- **Gaming:** an agent writes "for now" or "later" instead of TODO. Counter: add those phrases to the marker list; the fresh reader flags new ones.

## 5. Delivery measures (DORA, adapted)

### M19 DORA five, for a small team

- **Measures:** DORA now lists five measures [V: dora.dev guide]:
  - change lead time: commit to production;
  - deployment frequency;
  - failed deployment recovery time;
  - change fail rate: share of deployments that need immediate intervention;
  - deployment rework rate: share of deployments that are unplanned and caused by an incident.
- Adapted to a CLI and daemon that ships releases, not deployments:
  - lead time = tag time minus first commit time, per commit in the release;
  - frequency = release tags per week;
  - change fail rate = releases followed within 7 days by a patch release whose commits are `fix` or `revert`, over all releases;
  - recovery time = time from a failing release to its fix release;
  - rework rate = patch releases not planned in the milestone, over all releases.
- **Evidence:** Forsgren, Humble and Kim, "Accelerate" (2018) [U: not re-read today]. The DORA guide warns against using the measures as targets (Goodhart's law) and against blending across teams [V].
- **Tool:** none in Rust. xtask over `git tag --format`, the commit types and `gh release list`.
- **xtask call:** scheduled `quality-report`. JSON with the five values per month.
- **Threshold:** none. DORA's own guide says not to set targets [V].
- **Tier:** scheduled (monthly).
- **Gate:** report-only, by DORA's own guidance.
- **Gaming:** an agent cuts tiny releases to raise frequency. Counter: the owner approves release PRs; the report shows all five together so one cannot improve alone.

## 6. Releases

### M20 Changelog

- **Measures:** the changelog follows Keep a Changelog 1.1.0 sections and every release has an entry [V: keepachangelog.com/en/1.1.0].
- **Evidence:** none as a quality predictor. It is the user-facing record of change.
- **Tool:** release-plz (latest tag `release-plz-v0.4.3`, 2026-11-02, active) [V: GitHub] generates it through git-cliff 2.14.2 (2026-09-18, active) [V]. git-cliff config has `require_conventional = true`, which fails changelog generation on any unconventional commit [V: git-cliff docs `git.md`]. `--context` prints the changelog context as JSON; `--bumped-version` prints the next version [V: git-cliff args].
- **xtask call:** full tier: `git cliff --unreleased --context` and fail on a parse error. Release tier: release-plz owns the file.
- **Threshold:** zero unconventional commits since the last tag.
- **Tier:** full.
- **Gate:** gate. It is the backstop for M01.
- **Gaming:** an agent hand-edits `CHANGELOG.md` to hide a change. Counter: the file is generated; xtask fails a diff to it outside a release PR.

### M21 Semantic version correctness

- **Measures:** whether the version bump matches the API change, per SemVer 2.0.0 [V: semver.org] and the Cargo SemVer guide [U: not re-read today].
- **Evidence and tool:** covered in rust-quality.md section 7 (rust pack): cargo-semver-checks 0.51.0 (2026-10-03) [V today], exit 0 pass, 100 break [V there]. cargo-public-api 0.52.0 (2026-05-25) for a reviewed API snapshot [V today].
- **Threshold, tier, gate:** as in [harness.md](../../../template/docs/standards/harness.md) `semver`: off until a crate is published, then a full-tier gate.
- **Gaming:** an agent marks items `#[doc(hidden)]` to dodge the check. Counter: xtask counts `doc(hidden)` on `pub` items and ratchets it.

### M22 Release artifacts

- **Measures:** each tag produces binaries, checksums and installers from one generated workflow.
- **Tool:** cargo-dist 0.34.0 (2026-11-02, active) [V]. cargo-release 1.1.7 (2026-10-21) is the manual alternative [V]; do not run both release tools. knope 0.24.0 (Rust, 2026-11-13) uses change files instead of commits [V: version; feature U]. cargo-auditable 0.7.8 (2026-11-25) embeds the dependency list in binaries [V: version].
- **Threshold:** the release workflow passes on a dry run.
- **Tier:** scheduled (dry run weekly) and on tags.
- **Gate:** gate on tags.
- **Gaming:** low risk; the workflow file is protected and zizmor lints it ([harness.md](../../../template/docs/standards/harness.md) `workflows`).

## 7. Decisions

### M23 ADR completeness

- **Measures:** each ADR file has the required sections and metadata. MADR 4.0.0 (2024-09-17) defines these parts [V: `adr/madr` template]:
  - front matter: `status`, `date`, `decision-makers`, `consulted`, `informed`;
  - sections: Context and Problem Statement, Decision Drivers, Considered Options, Decision Outcome (with Consequences and **Confirmation**), Pros and Cons of the Options, More Information. Nygard's original form is Title, Status, Context, Decision, Consequences (2011 blog) [U].
- **Evidence:** no defect study. The MADR Confirmation section maps to the harness "Checked by" idea: an ADR names how compliance is checked.
- **Tool:** no maintained Rust ADR linter found. The harness `adr` check already enforces names, status, date and sections ([harness.md section 8.5](../../../template/docs/standards/harness.md)).
- **xtask call:** extend `adr`: an Accepted ADR needs a Confirmation line that names a `check:<id>` or says `manual: <who>`. Also: a PR that adds a dependency, a crate or a gate change needs an ADR reference in the body (M11 rule).
- **Threshold:** zero failures.
- **Tier:** fast.
- **Gate:** gate.
- **Gaming:** an agent writes boilerplate ADRs with one fake option. Counter: require at least two Considered Options with a con each; the owner accepts ADRs, never an agent (HAR-05).

## 8. Documentation

### M24 Markdown lint

- **Measures:** violations of markdownlint-style rules (MD001 heading levels, MD013 line length, and so on).
- **Tool:** rumdl 0.3.8, 2026-11-27, Rust, active [V]. 90 rules, reads markdownlint configs, `rumdl import` converts them, `--output-format json`, exit 0 clean, 1 violations, 2 tool error, `cargo install rumdl` [V: README]. markdownlint-cli2 0.24.2 (npm, 2026-11-20) is the Node alternative [V].
- **xtask call:** `rumdl check --output-format json docs/ *.md` [U: exact subcommand spelling].
- **Threshold:** zero. Set MD013 off for tables and code; the prose check owns sentence length.
- **Tier:** fast.
- **Gate:** gate.
- **Gaming:** an agent adds inline disable comments. Counter: xtask counts `rumdl-disable` and `markdownlint-disable` comments and ratchets the count.

### M25 Links

- **Measures:** broken relative links and fragments (offline), and dead outside links (online).
- **Tool:** lychee 0.24.2, 2026-05-01 [V]. `--offline`, `--include-fragments`, `--format json` (one JSON object per link), documented exit codes [V: README]. The harness `links` check also covers backticked repository paths.
- **xtask call:** fast: `lychee --offline --include-fragments --format json '**/*.md'`. Scheduled: online with cache.
- **Threshold:** zero.
- **Tier:** fast (offline), scheduled (online).
- **Gate:** gate offline; online opens an issue, as in the harness.
- **Gaming:** an agent deletes a link instead of fixing it. Counter: the fresh reader; and a ratchet on link count per doc is not worth it.

### M26 Spelling

- **Measures:** misspelled identifiers and words.
- **Tool:** typos-cli 1.52.2, 2026-11-11 [V]. `--format json` gives JSON lines; exit 0 clean, 2 typos [V: README]. cargo-spellcheck 0.15.7 stable (2026-11-20; 0.16.0-beta.0 tagged the same day) checks doc comments with a dictionary [V: crates.io, GitHub]; it has more false positives [U].
- **xtask call:** `typos --format json`.
- **Threshold:** zero.
- **Tier:** fast.
- **Gate:** gate.
- **Gaming:** an agent adds the misspelling to `extend-words`. Counter: `_typos.toml` is protected.

### M27 Prose rules

- **Measures:** sentences over 30 words, em or en dashes, words from the vague list, in scoped docs. Already the harness `prose` check ([harness.md section 8.5](../../../template/docs/standards/harness.md)).
- **Evidence:** plain-language guides support short sentences [U: no single primary source checked today]. The 30-word limit is the workspace's own rule.
- **Tool:** xtask (owned). Optional grammar layer: Harper 3.3.0 (2026-11-18, Rust, active) [V]. Its CLI crate `harper-cli` is `publish = false`, so install with `cargo install --git https://github.com/automattic/harper --tag v3.3.0 harper-cli` [V: Cargo.toml; install command U]. `harper-cli lint --format json` exists [V: source]. Vale 3.29.0 (Go, 2026-11-26) is the CI-only rule engine alternative [V].
- **xtask call:** existing `prose`; Harper as a report in the full tier.
- **Threshold:** zero for the xtask rules; Harper report-only until its false-positive rate on this repo is known.
- **Tier:** fast (xtask), full (Harper).
- **Gate:** gate (xtask); report (Harper).
- **Gaming:** an agent splits sentences with semicolons. Counter: treat `;` as a sentence end for the count, and the fresh reader checks flow.

### M28 Readability formula

- **Measures:** Flesch-Kincaid grade `= 0.39 (words / sentences) + 11.8 (syllables / words) − 15.59` [V: Vale metric docs]. Flesch reading ease `= 206.835 − 1.015 (words / sentences) − 84.6 (syllables / words)` [U: formula from memory].
- **Evidence:** the formulas were built for school texts. Redish argues they ignore the reader, content, layout and retrieval aids, so they mislead on adult technical documents (ACM JCD 2000) [V: abstract]. Code words and identifiers distort syllable counts.
- **Tool:** no mature Rust tool. `textstat` crate 0.1.1 (2026-06-22, 0 stars) [V]. Vale 3.23 and later exposes `flesch_kincaid`, `gunning_fog`, `smog` and others as metric variables [V]. Worth a small xtask: count words, sentences and syllables after stripping code spans and code blocks.
- **xtask call:** scheduled `quality-report`. JSON per doc `{"fk_grade","words_per_sentence"}`.
- **Threshold:** no evidence-based threshold, start report-only and ratchet. Do not gate.
- **Tier:** scheduled.
- **Gate:** report-only, because the evidence says the formula misleads on this kind of text.
- **Gaming:** an agent chops sentences into fragments to lower the grade. Counter: never gate on it.

### M29 rustdoc lints

- **Measures:** rustdoc warnings. Lints and defaults [V: rustdoc book, lints page]:
  - warn by default: `broken_intra_doc_links`, `private_intra_doc_links`, `invalid_codeblock_attributes`, `invalid_html_tags`, `invalid_rust_codeblocks`, `bare_urls`, `redundant_explicit_links`, `invalid_markdown_table`;
  - allow by default: `missing_docs` (also a rustc lint), `missing_crate_level_docs` (planned to become warn), `private_doc_tests`, `unescaped_backticks`;
  - nightly only: `missing_doc_code_examples`.
- **Evidence:** none as a defect predictor. Broken intra-doc links rot silently without the check.
- **Tool:** `cargo doc` with `RUSTDOCFLAGS="-D warnings"`; the harness `rustdoc` check. Set `missing_crate_level_docs` and `unescaped_backticks` to warn in `[workspace.lints.rustdoc]`.
- **xtask call:** `cargo doc --workspace --no-deps --message-format=json` gives rustc JSON diagnostics.
- **Threshold:** zero.
- **Tier:** full.
- **Gate:** gate.
- **Gaming:** an agent adds `#![allow(rustdoc::...)]`. Counter: the harness lint-table check and HAR-04 (suppress only with `expect` and a reason).

### M30 Doc coverage

- **Measures:** `doc_coverage = documented items / items`, and `example_coverage = items with a code example / items`. rustdoc counts local public items. It skips inherent impl blocks and trait impl items. Example coverage skips fields, variants, constants, statics and type aliases unless they have an example [V: rustdoc unstable features].
- **Evidence:** no defect link. For an agent-maintained codebase, docs are the agent's context, so coverage is an input quality measure.
- **Tool:** stable route: `missing_docs` at deny gives 100 percent for public items. Private items: clippy `missing_docs_in_private_items` (restriction) [V: rust-quality.md]. Percentages need nightly: `rustdoc -Z unstable-options --show-coverage --output-format json` prints `{"file":{"total","with_docs","total_examples","with_examples"}}` [V: rustdoc book]. `cargo-doc-coverage` is from 2016 [V]; do not use.
- **xtask call:** scheduled on the pinned nightly, per crate: `cargo +nightly rustdoc -p <crate> -- -Z unstable-options --show-coverage --output-format json`. Stable alternative: count `missing_docs_in_private_items` warnings from clippy JSON.
- **Threshold:** public items 100 percent (deny lint). Examples: ratchet from the first measurement.
- **Tier:** fast (deny lint via clippy), scheduled (percentages).
- **Gate:** gate on public docs; report on examples and private docs.
- **Gaming:** an agent writes `/// The foo.` on `foo`. Counter: xtask `doc-echo` heuristic: flag a doc whose first sentence only repeats the item name's words. Worth building; report-only.

### M31 Doc tests

- **Measures:** pass or fail of doc examples; count of examples marked `ignore`.
- **Tool:** `cargo test --doc` (fast and full tiers in the harness).
- **xtask call:** nextest does not run doc tests [U]; call `cargo test --doc` and parse its summary line.
- **Threshold:** zero failures; `ignore` count ratchets. `no_run` is allowed only for examples that need the network.
- **Tier:** fast (changed crates), full (all).
- **Gate:** gate.
- **Gaming:** an agent marks a failing example ` ```ignore `. Counter: the ratchet and the `invalid_codeblock_attributes` lint.

### M32 Comment standards

- **Measures:** comments say why, not what (CODE-34); public items have docs (CODE-35); TODO names an issue (CODE-36). Machine part: comment-to-code ratio from tokei; restating comments by heuristic.
- **Evidence:** no threshold for comment density exists in the literature reviewed here. Comment density is easy to inflate.
- **Tool:** tokei 15.0.0 (2026-09-06) [V]; `tokei --output json` [U: flag spelling]. xtask heuristic: flag a line comment whose words overlap the next code line's identifiers by over 80 percent. The 80 percent is a start value with no source.
- **xtask call:** scheduled. JSON per file.
- **Threshold:** no evidence-based threshold, start report-only and ratchet.
- **Tier:** scheduled.
- **Gate:** report-only.
- **Gaming:** an agent pads comments to look documented. Counter: never reward density; the restating heuristic flags padding.

### M33 Docs freshness

- **Measures:** a change to a mapped code path without a change to its doc. Map in `harness/doc-map.toml` (path glob to doc file). Also: public API snapshot changed and the crate README did not.
- **Evidence:** none. kimun ships the same idea as `km impact --fail-on-stale-docs` [V: README].
- **Tool:** xtask (owns the map). kimun as a report.
- **xtask call:** full tier on the PR diff. JSON `{"code_path","doc","touched":false}`.
- **Threshold:** no evidence-based threshold, start report-only and ratchet.
- **Tier:** full.
- **Gate:** report-only first; promote mapped public API docs to a gate after a month.
- **Gaming:** an agent touches the doc with a whitespace edit. Counter: require a changed non-blank line inside the mapped section.

## 9. CLI user experience

Source of rules: clig.dev [V today]. Main checkable points:

- Primary output goes to stdout; messages and errors go to stderr.
- `--json` gives machine output.
- No color when not a TTY, when `NO_COLOR` is set, when `TERM=dumb`, or with `--no-color`.
- `-h` and `--help` show full help.
- Exit zero on success; use distinct non-zero codes for the main failures.
- No secrets in flags or environment variables.
- `--no-input` disables prompts.
- Print something within 100 ms.
- Config precedence: flags, environment, project config, user config, system config.

### M34 CLI output snapshots

- **Measures:** byte-exact match of `--help`, error output, `--json` output and exit codes against stored cases.
- **Tool:** trycmd 1.2.1 (2026-07-21) and snapbox 1.2.2 (2026-05-26), `assert-rs/snapbox`, active [V]. Cases record args, env, stdout, stderr and status [U: case schema not re-read].
- **xtask call:** they run as normal tests under nextest. Add cases with `NO_COLOR=1`, with no TTY, and with `--no-input`.
- **Threshold:** zero diffs. Every subcommand has a help case and one error case.
- **Tier:** fast.
- **Gate:** gate.
- **Gaming:** an agent runs the snapshot update to bless a regression. Counter: snapshot files under `tests/cmd/` need a `Test-change:` trailer when changed (M02).

### M35 Error message style

- **Measures:** each user-facing error string follows the rustc diagnostic style [V: rustc-dev-guide diagnostics]. It starts lowercase and has no trailing period. Identifiers sit in backticks. Suggestions are never questions such as "did you mean". A separate help line carries the fix. clig.dev adds: say what happened, what to do, and put the key line last [V].
- **Evidence:** no defect link. Errors are the agent's and user's main feedback channel (CODE-18).
- **Tool:** none in Rust. Worth building: xtask `error-style` reads `#[error("...")]` attributes (thiserror) and `miette` `help` and `code` attributes with `syn`. miette 7.6.0 (2025-04-27) [V] gives codes and help fields if chosen.
- **xtask call:** fast. JSON `{"path","line","rule","text"}`.
- **Threshold:** zero violations. Every error variant in a binary-facing enum has a help text.
- **Tier:** fast.
- **Gate:** gate.
- **Gaming:** an agent builds messages with `format!` at runtime to escape the static check. Counter: M34 snapshots cover the rendered output.

### M36 Exit codes

- **Measures:** every exit code the binary uses appears in one table in the docs, and each has a test.
- **Tool:** xtask compares the `ExitCode` enum (via `syn`) with the docs table; trycmd asserts statuses.
- **Threshold:** zero undocumented or untested codes.
- **Tier:** fast.
- **Gate:** gate.
- **Gaming:** an agent returns a generic `1` everywhere. Counter: the table lists the required distinct failure modes from the product spec.

### M37 Startup latency

- **Measures:** wall time of `nexo --help` and `nexo --version`, mean and p95.
- **Evidence:** clig.dev says print something within 100 ms [V]. No study.
- **Tool:** hyperfine v2.0.0 (2026-10-07, Rust) [V]; `--export-json` [U: flag not re-checked].
- **xtask call:** scheduled on a fixed runner.
- **Threshold:** 100 ms p95 from clig.dev, report-only because CI runners are noisy.
- **Tier:** scheduled.
- **Gate:** report-only.
- **Gaming:** an agent special-cases `--help`. Counter: also time one real no-op command.

## 10. Logging and observability

Base: `tracing` 0.1.44 (2025-12-18), `tracing-subscriber` 0.3.23 (2026-03-13), `tracing-opentelemetry` 0.34.0, `opentelemetry` 0.33.1 [V: crates.io]. The OpenTelemetry log data model is Stable. Its severity numbers are TRACE 1 to 4, DEBUG 5 to 8, INFO 9 to 12, WARN 13 to 16, ERROR 17 to 20, FATAL 21 to 24. A record has Timestamp, ObservedTimestamp, TraceId, SpanId, TraceFlags, SeverityText, SeverityNumber, Body, Resource, InstrumentationScope, Attributes and EventName [V: opentelemetry.io spec].

Evidence: Yuan, Park and Zhou found developers often change log messages as an afterthought (ICSE 2012). A simple checker built from one finding found 138 problems; developers had fixed 24 [V: abstract]. That supports static checks on log call sites.

### M38 No stray output in libraries

- **Measures:** count of `println!`, `eprintln!`, `dbg!` and `print!` outside the binary's output module.
- **Tool:** clippy `print_stdout`, `print_stderr`, `dbg_macro` (restriction) [V: rust-quality.md]; `disallowed_macros` in `clippy.toml` for `log::*` so one facade is used [U: not re-checked].
- **Threshold:** zero.
- **Tier:** fast.
- **Gate:** gate. Stray stdout breaks `--json` consumers and MCP stdio framing.
- **Gaming:** an agent writes to `std::io::stdout()` directly. Counter: `disallowed_methods` for `std::io::stdout` outside the output module.

### M39 Log event schema

- **Measures:** each `tracing` event follows four rules:
  - a static message and named fields;
  - field names in snake_case, listed in `harness/log-fields.toml`;
  - no field name from a deny list (`token`, `password`, `secret`, `authorization`, `cookie`);
  - each error logged once (CODE-19).
- **Tool:** none in Rust. Worth building: xtask `log-schema` parses `info!`, `warn!`, `error!`, `event!` and `span!` macro calls with `syn` and checks the rules.
- **xtask call:** fast. JSON per violation.
- **Threshold:** zero violations.
- **Tier:** fast.
- **Gate:** gate.
- **Gaming:** an agent interpolates a secret into the message string. Counter: the rule "message is a literal with no format arguments", plus M40.

### M40 Secret redaction test

- **Measures:** a canary secret passed through config, environment and a tool call never appears in captured logs, traces or error output.
- **Tool:** `tracing-test` 0.2.6 (2026-02-07) or `test-log` 0.2.21 (2026-05-30) capture logs in tests [V: crates.io].
- **xtask call:** a normal integration test under nextest that greps captured output for the canary.
- **Threshold:** zero hits.
- **Tier:** fast.
- **Gate:** gate.
- **Gaming:** an agent deletes the test. Counter: M02 trailer rule, plus the test file is listed in protected paths.

### M41 Daemon service signals

- **Measures:** the daemon exports request rate, error rate and duration per tool call (the RED method), and a health endpoint [U: RED attribution to Tom Wilkie not re-checked].
- **Tool:** OpenTelemetry metrics through `opentelemetry` 0.33.1 [V: version].
- **xtask call:** an integration test starts the daemon, calls one tool, and asserts the three metric names exist.
- **Threshold:** names present; no value thresholds before real traffic exists.
- **Tier:** full.
- **Gate:** gate on presence only.
- **Gaming:** an agent registers metrics but never updates them. Counter: the test asserts counts move after one call.

## 11. Definition of done

A change is done when every gate in its tier passes and these are true. Each line names its check:

1. Commits pass `commits` (M01 to M04).
2. The PR is under the size gate or carries an owner-accepted `Large-change:` trailer (M07).
3. `pr-evidence` passes (M11). The checklist is answered (M10).
4. New behavior has a test that failed first (`Fails-first:` trailer) and no surviving mutants on changed lines (`mutants`).
5. Public items have docs; doc tests pass; rustdoc is clean (M29 to M31).
6. CLI output snapshots and error style pass (M34, M35).
7. Log schema and redaction pass (M39, M40).
8. The owner approved the PR (M08).

The Scrum Guide calls the Definition of Done the formal description of the state of a finished increment [U: not re-read today].

## 12. Beyond the obvious: what other ecosystems measure

| Practice | Where it lives | Rust today | Worth building? |
| --- | --- | --- | --- |
| Danger PR rules | JS, Ruby (`danger` 14.1.0) [V] | none | Yes. `pr-evidence` (M11), one module. |
| Diff coverage (coverage of changed lines only) | Python `diff-cover` [U] | none; `diff-cover` crate 0.1.0 is a stub [V] | Yes. xtask joins cargo-llvm-cov 0.9.2 lcov output [V version] with `git diff -U0` hunks. Gate at 80 percent of changed lines in core crates as a start value. |
| Doc coverage with a fail-under | Python `interrogate` [U] | nightly `--show-coverage` only | Small. Stable count via clippy JSON (M30). |
| News fragments | Python `towncrier`, JS changesets | knope 0.24.0 [V] | No. Commits already feed release-plz. |
| Prose rule engine | Vale (Go) [V] | Harper (grammar), xtask `prose` | No. Extend xtask word lists instead. |
| Inclusive language | JS `alex` [U] | none | No. Add a short word list to `prose`. |
| Code health and hotspots | CodeScene (commercial), code-maat [V] | kimun, hotspots-cli, codelore [V] | Use kimun; xtask fallback (section 4). |
| Truck factor | aserg Truck-Factor tool [U] | kimun `knowledge` [V] | Low value for one owner. Build "unreviewed agent code" instead (M16). |
| Just-in-time defect risk | research (Kamei 2013) [V] | none | Yes, report-only: a PR risk label from lines added, files, entropy and touched hotspots. |
| Code survival curves | Python git-of-theseus [U] | none | No. |
| Commit linting | JS commitlint 21.2.4 [V] | committed, convco, cocogitto [V] | No. Covered. |
| Hook manager | Python pre-commit | prek 0.5.12 (Rust, 2026-11-26) [V] | No. xtask owns hooks. |

## 13. Gaming summary

Patterns that repeat across measures, with one counter each:

1. **Blessing the oracle.** Updating snapshots, ignore lists, allowlists or ratchet files to make a check pass. Counter: all such files are protected; changes need an owner-accepted trailer.
2. **Self-reported labels.** Commit types, PR checkboxes, trailers. Counter: cross-check each label with a computed fact (semver-checks, diff rules, minimum trailer length).
3. **Splitting to dodge per-unit limits.** Files, PRs, sentences. Counter: aggregate up one level (module, crate, PR) and gate each unit on the full suite.
4. **Moving work out of scope.** Into excluded paths, runtime strings, or `ignore` blocks. Counter: count the escape hatches and ratchet them.
5. **Optimizing a report-only number.** Counter: report-only numbers never feed an agent's success signal. The scheduled report goes to the owner, not to the agent loop.

## 14. All measures

"Tier" uses fast, full and scheduled from section 1. "Verified" means the tool version and the core claim were confirmed today.

| ID | Measure | Aspect | Tool | Version | Tier | Gate or report | Threshold | Verified |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| M01 | Conventional Commit header | git | xtask; committed | 1.1.12 | fast | gate | zero bad; header 72 | yes |
| M02 | Commit trailers | git | xtask | n/a | fast | gate | zero missing | yes |
| M03 | Commit atomicity | git | xtask | n/a | full | report, then ratchet | none known | yes (evidence) |
| M04 | Linear history | git | ruleset; xtask | n/a | fast | gate | zero merges | yes |
| M05 | Signed commits | git | git `%G?`; ruleset | n/a | scheduled | ruleset gate, xtask report | 100 percent `G` | partly (web-merge signing U) |
| M06 | Secrets | git, security | Kingfisher `--no-validate` | 2.20.0 | fast, scheduled | gate | zero | yes (exit codes U) |
| M07 | PR size | review | xtask | n/a | fast, full | gate at 1000, warn at 400 | Google, SmartBear | yes |
| M08 | Review coverage | review | ruleset; xtask via `gh` | n/a | scheduled | ruleset gate | 100 percent | yes |
| M09 | Review usefulness | review | xtask via `gh` | n/a | scheduled | report | none known | partly (Bosu U) |
| M10 | Review checklist answered | review | xtask | n/a | full | gate on answered | all answered | yes |
| M11 | PR evidence rules | review | xtask `pr-evidence` | n/a | full | gate, some report | zero | yes (as practice) |
| M12 | CODEOWNERS coverage | review | xtask | n/a | fast | gate | zero gaps | partly (errors API U) |
| M13 | Relative churn | history | kimun `km churn` | 0.53.0 | scheduled | report | none known | yes |
| M14 | Hotspots | history | kimun `km hotspots` | 0.53.0 | scheduled | report | top 10 trend | yes (book date U) |
| M15 | Change coupling | history | kimun `km tc`; xtask | 0.53.0 | scheduled | report | 5 revs, 30 percent filter | yes (code-maat source) |
| M16 | Truck factor and ownership | history | kimun `km knowledge` | 0.53.0 | scheduled | report | none for solo owner | yes |
| M17 | Change entropy | history | kimun `km impact` | 0.53.0 | full, scheduled | report | none known | partly (normalization U) |
| M18 | Self-admitted debt | comments | xtask | n/a | fast | gate on issue id, ratchet count | zero untracked | yes |
| M19 | DORA five, adapted | delivery | xtask | n/a | scheduled | report | none by DORA guidance | yes |
| M20 | Changelog | release | release-plz, git-cliff | 0.4.3, 2.14.2 | full | gate | zero unconventional | yes |
| M21 | SemVer correctness | release | cargo-semver-checks; cargo-public-api | 0.51.0, 0.52.0 | full | gate after publish | zero breaks | yes |
| M22 | Release artifacts | release | cargo-dist | 0.34.0 | scheduled, tags | gate on tags | dry run passes | yes |
| M23 | ADR completeness | decisions | xtask `adr` | n/a | fast | gate | zero | yes (MADR 4.0.0) |
| M24 | Markdown lint | docs | rumdl | 0.3.8 | fast | gate | zero | yes |
| M25 | Links | docs | lychee | 0.24.2 | fast, scheduled | gate offline | zero | yes |
| M26 | Spelling | docs | typos-cli | 1.52.2 | fast | gate | zero | yes |
| M27 | Prose rules | docs | xtask `prose`; Harper | 3.3.0 | fast, full | gate xtask, report Harper | 30 words, no dashes | yes (Harper install U) |
| M28 | Readability formula | docs | xtask | n/a | scheduled | report | none; evidence against | yes |
| M29 | rustdoc lints | docs | rustdoc | toolchain | full | gate | zero | yes |
| M30 | Doc coverage | docs | `missing_docs`; nightly `--show-coverage` | toolchain | fast, scheduled | gate public, report rest | 100 percent public | yes |
| M31 | Doc tests | docs | `cargo test --doc` | toolchain | fast, full | gate | zero fail, ratchet `ignore` | yes |
| M32 | Comment standards | comments | tokei; xtask | 15.0.0 | scheduled | report | none known | partly (tokei flag U) |
| M33 | Docs freshness | docs | xtask; kimun | 0.53.0 | full | report, then gate | none known | yes |
| M34 | CLI output snapshots | CLI | trycmd, snapbox | 1.2.1, 1.2.2 | fast | gate | zero diffs | yes |
| M35 | Error message style | CLI | xtask `error-style` | n/a | fast | gate | zero | yes (rustc guide) |
| M36 | Exit codes | CLI | xtask; trycmd | 1.2.1 | fast | gate | zero undocumented | yes |
| M37 | Startup latency | CLI | hyperfine | 2.0.0 | scheduled | report | 100 ms p95 (clig.dev) | partly (flag U) |
| M38 | No stray output | logging | clippy | toolchain | fast | gate | zero | yes |
| M39 | Log event schema | logging | xtask `log-schema` | n/a | fast | gate | zero | yes (as design) |
| M40 | Secret redaction test | logging | tracing-test or test-log | 0.2.6, 0.2.21 | fast | gate | zero hits | yes |
| M41 | Daemon service signals | observability | opentelemetry | 0.33.1 | full | gate on presence | names present | partly (RED source U) |

## 15. Open spikes

1. **SP-A kimun trial.** Run `km hotspots`, `km tc`, `km knowledge` and `km impact` with `--format json` on a Rust repository of similar size. Record JSON field names, run time and whether its complexity number tracks clippy `cognitive_complexity`. Decide kimun or the xtask fallback.
2. **SP-B Coupling formula.** Pick code-maat's mean-based degree or kimun's min-based strength, and write the choice into the standard.
3. **SP-C Solo-owner review.** Confirm whether GitHub lets the owner approve PRs that agents push under the owner's account. If not, decide between a machine user for agents and a ruleset bypass.
4. **SP-D Signed merges.** Confirm that GitHub signs squash merges made in the web UI, and that "Require signed commits" then holds with agents that never hold a key.
5. **SP-E Kingfisher in the fast tier.** Measure `--staged --no-validate` run time and exit codes; confirm no network call with validation off.
6. **SP-F Diff coverage.** Build the lcov and diff join in xtask and compare with a pinned `diff-cover` run once.
7. **SP-G Error-style and log-schema checks.** Prototype both `syn` passes and count false positives on a sample crate. Confirm `syn` 3.x parses the macro bodies.
8. **SP-H Doc coverage on stable.** Confirm the clippy JSON counting method matches nightly `--show-coverage` numbers on one crate.
9. **SP-I Unreviewed agent code.** Define "last human-reviewed commit" from trailers and PR approvals, and test the M16 inverse measure.
10. **SP-J Harper noise.** Run `harper-cli lint --format json` over `docs/` and count false positives before any gate.
11. **Recheck [U] items.** Tool flags: rumdl subcommand spelling, tokei and hyperfine JSON flags, `git-conventional` crate version (crates.io rate-limited today). Sources: Bosu 2015, Gall 1998, Zimmermann 2005, D'Ambros 2009, Accelerate, Scrum Guide wording, RED method, Cargo SemVer guide.

## 16. Sources

Primary sources checked today:

- Conventional Commits 1.0.0: https://www.conventionalcommits.org/en/v1.0.0/
- Keep a Changelog 1.1.0: https://keepachangelog.com/en/1.1.0/
- Semantic Versioning 2.0.0: https://semver.org/
- MADR 4.0.0 template: https://github.com/adr/madr (release 2024-09-17)
- committed reference: https://github.com/crate-ci/committed/blob/master/docs/reference.md
- convco: https://github.com/convco/convco
- git-cliff arguments and git config: https://git-cliff.org/docs/usage/args, https://github.com/orhun/git-cliff
- cocogitto: https://github.com/cocogitto/cocogitto
- release-plz: https://github.com/release-plz/release-plz
- cargo-dist: https://github.com/axodotdev/cargo-dist
- rumdl: https://github.com/rvben/rumdl
- lychee: https://github.com/lycheeverse/lychee
- typos: https://github.com/crate-ci/typos
- Harper: https://github.com/Automattic/harper
- Vale metric checks: https://docs.vale.sh/checks/metric
- markdownlint-cli2 on npm: https://www.npmjs.com/package/markdownlint-cli2
- kimun: https://github.com/lnds/kimun
- hotspots-cli: https://github.com/Stephen-Collins-tech/hotspots
- codelore: https://github.com/emrecdr/codelore
- code-maat and its coupling source: https://github.com/adamtornhill/code-maat
- Kingfisher: https://github.com/mongodb/kingfisher
- Nosey Parker (archived): https://github.com/praetorian-inc/noseyparker
- gitleaks: https://github.com/gitleaks/gitleaks
- trycmd and snapbox: https://github.com/assert-rs/snapbox
- hyperfine: https://github.com/sharkdp/hyperfine
- rustdoc lints: https://doc.rust-lang.org/rustdoc/lints.html
- rustdoc `--show-coverage`: https://doc.rust-lang.org/rustdoc/unstable-features.html
- rustc diagnostics guide: https://rustc-dev-guide.rust-lang.org/diagnostics.html
- clig.dev: https://clig.dev/
- OpenTelemetry log data model: https://opentelemetry.io/docs/specs/otel/logs/data-model/
- GitHub ruleset rules: https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/available-rules-for-rulesets
- git pretty formats: https://git-scm.com/docs/pretty-formats
- DORA metrics guide: https://dora.dev/guides/dora-metrics/
- Google small CLs: https://google.github.io/eng-practices/review/developer/small-cls.html
- crates.io API for every crate version and date in this note.

Papers (abstract or full text checked today unless marked):

- Nagappan, Ball. Use of relative code churn measures to predict system defect density. ICSE 2005.
- Hassan. Predicting faults using the complexity of code changes. ICSE 2009.
- Kamei and others. A large-scale empirical study of just-in-time quality assurance. TSE 39(6), 2013.
- Rahman, Devanbu. How, and why, process metrics are better. ICSE 2013. Majumder and others, arXiv 2008.09569.
- Herzig, Zeller. The impact of tangled code changes. MSR 2013.
- Avelino, Passos, Hora, Valente. A novel approach for estimating truck factors. ICPC 2016, arXiv 1604.06766 (full text).
- Bird and others. Don't touch my code! ESEC/FSE 2011 (secondary summaries).
- Thongtanunam and others. ICSE 2016 (secondary summary).
- Mäntylä, Lassenius. What types of defects are really discovered in code reviews? TSE 35(3), 2009.
- Beller and others. Modern code reviews in open-source projects: which problems do they fix? MSR 2014 (secondary).
- Bacchelli, Bird. Expectations, outcomes, and challenges of modern code review. ICSE 2013.
- McIntosh, Kamei, Adams, Hassan. Code review coverage and participation. MSR 2014; EMSE 21, 2016.
- Sadowski and others. Modern code review: a case study at Google. ICSE-SEIP 2018 (secondary figures only).
- Kudrjavets, Nagappan, Rastogi. Do small code changes merge faster? MSR 2022, arXiv 2203.05045.
- Gonçalves and others. Do explicit review strategies improve code review performance? EMSE 2022.
- Potdar, Shihab. An exploratory study on self-admitted technical debt. ICSME 2014.
- Yuan, Park, Zhou. Characterizing logging practices in open-source software. ICSE 2012.
- Redish. Readability formulas have even more limitations than Klare discusses. ACM JCD 24(3), 2000.
- Watanabe and others, arXiv 2509.14745; Ehsani and others, arXiv 2601.15195 (agent PR studies).
- SmartBear, Best practices for peer code review (Cisco study). Vendor white paper.
- [U] Not checked today:
  - Gall, Hajek, Jazayeri, ICSM 1998.
  - Zimmermann and others, TSE 2005.
  - D'Ambros, Lanza, Robbes, WCRE 2009.
  - Bosu and others, MSR 2015.
  - Forsgren, Humble, Kim, Accelerate, 2018.
  - Tornhill, Your Code as a Crime Scene.
