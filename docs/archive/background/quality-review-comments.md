# Research: review comments (lands in git-review.md)

Background research from the nexo project, dated 2026-11-28; kept unchanged. Links to nexo files may not resolve.

Date: 2026-11-28
Recheck: 2027-05-28
Scope: the form of a reviewer agent's findings and the author's replies, and the parts a script can check through git and the GitHub API. It feeds [git-review.md](../../../template/docs/standards/git-review.md).
Status: research notes, **Proposed**. Every recommendation is Proposed. Only the owner accepts a rule.

1. Question: which fixed form for review findings and replies can a deterministic script check?
2. Class: Small choice. Section 1 lists 10 distinct sources.
3. Criteria: a primary source read this session; a check that needs no outside tool beyond git and the GitHub API; the check proves form, never judgment.
4. Decision: the review rules GIT-10 and GIT-11, a new review format rule and its QM rows.
5. Out of scope: whether a finding is right, its tone and its severity (section 5).

Review marks. A second agent reviewed the draft built on this note on 2026-11-28, not this note. Its verification log gives two marks here. **Review: contradicted** means the review found the claim wrong at its source. Read the claim as [U], whatever label it shows. The review's corrected fact follows the mark. **Review: not confirmed** means the review left the claim open.

Rule IDs, QM numbers and spike names inside this note are its own working labels. They are not standards IDs. The standards assign their own IDs.

## How to read this

Labels: [V] read at the primary page in this session. [A] seen in an abstract, search snippet or secondary post. [U] unverified.
Existing rules not repeated: GIT-09 (fresh context), GIT-10 (blocker, major, minor and the author reply), GIT-11 (cite a rule ID, no repeats of gate findings). Gaps: GIT-10 and GIT-11 set no text format, no required parts, and no check. All three are `Checked by: review` only.

## 1. Sources

| Source | URL | Label |
| --- | --- | --- |
| Conventional Comments: format `<label> [decorations]: <subject>`, blank line, optional discussion. Label and subject required. Decorations in parentheses, comma separated. | https://conventionalcomments.org/ | [V] |
| Labels it recommends: praise, nitpick, suggestion, issue, todo, question, thought, chore, note. Extra: typo, polish, quibble. Teams may diverge. | same | [V] |
| Decorations: `blocking`, `non-blocking`, `if-minor`. Others (security, test, ux) are org-specific. It advises a minimal, unambiguous set. | same | [V] |
| The page says the structure is machine-parseable. It ships no regex, grammar or JSON schema. The GitHub repo URL I guessed returned 404, so I found no official schema. | same | [V] for the claim, [U] for "no schema exists anywhere". The review moved "no official grammar" to [V]: the page shows a template and a JSON example only. |
| Google, how to write review comments: be courteous, critique the code and not the person, explain why, give direct suggestions when useful, label severity with Nit, Optional or Consider, FYI. | https://google.github.io/eng-practices/review/reviewer/comments.html | [V]. **Review: contradicted.** on "explain why": the review reports that the page says explaining is not always needed. |
| Google, standard of review: approve when the change improves code health, prefix educational or minor comments with "Nit:" so the author knows they are optional, design settled by principles not taste. | https://google.github.io/eng-practices/review/reviewer/standard.html | [V] |
| GitHub REST, reviews: create a review with `commit_id`, `event` (APPROVE, REQUEST_CHANGES, COMMENT), `body`, `comments[]`. Each inline comment needs `path` and `body`. Placement by `line`/`side`/`start_line`/`start_side`. `position` is being phased out. Review object has `body`, `state`, `commit_id`, `user`, `author_association`. | https://docs.github.com/en/rest/pulls/reviews | [V] |
| GitHub REST, review comments: fields `path`, `line`, `start_line`, `side`, `commit_id`, `original_commit_id`, `subject_type` (line or file), `in_reply_to_id`, `body`, `diff_hunk`. Replies cannot target replies. A comment goes outdated if `commit_id` is not the latest. Creating comments can hit secondary rate limits. | https://docs.github.com/en/rest/pulls/comments | [V] |
| Events `pull_request_review` (submitted, edited, dismissed) and `pull_request_review_comment` (created, edited, deleted). For fork PRs `GITHUB_TOKEN` is read-only and no other secret passes. | https://docs.github.com/en/actions/writing-workflows/choosing-when-your-workflow-runs/events-that-trigger-workflows | [V] |
| Branch protection: "Require conversation resolution" blocks merge until every comment is resolved. "Dismiss stale approvals" dismisses an approval when the diff changes. | https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-protected-branches/about-protected-branches | [V] (paraphrase from the fetch tool) |
| Bosu, Greiler, Bird, "Characteristics of Useful Code Reviews", Microsoft, ~1.5M comments, five projects. One follow-up reports 34.5 percent of comments not useful. | https://www.microsoft.com/en-us/research/?p=168510 | [A] (search snippet; the PDF would not parse). **Review: not confirmed.** The review dropped this row; the figure was never checked. |
| Rahman, Roy, Kula, "Predicting usefulness of code review comments", 1,116 labelled comments, one company, Random Forest about 66 percent accuracy. Reviewer experience predicts usefulness better than text features. Small effects, weak on "not useful". | https://ar5iv.labs.arxiv.org/html/1807.04485 | [A]. **Review: contradicted.** The review labels it [A] only, a correlation from one study. |
| Sadowski et al., "Modern Code Review: a case study at Google", ICSE-SEIP 2018. | https://sback.it/publications/icse2018seip.pdf | [U] (PDF would not parse; no figure used) |

Not verified: GraphQL `PullRequestReviewState` values. The GraphQL docs page I fetched did not list them. The REST docs page did not list `state` values either. Do not write APPROVED, CHANGES_REQUESTED, COMMENTED in a standard until read from the live API or the schema. The suggestion fence syntax is also not shown in the pages I read: [U].

## 2. Candidate rules

### R1. One fixed comment format (adopt Conventional Comments, narrowed)

Rule text idea: every finding the reviewer agent posts starts with `<label> (<severity>, <rule-id>): <subject>`, then a blank line, then `Evidence:` and `Fix:` lines. Praise, thought and question comments carry no severity and no finding duties.

- Why narrow: Conventional Comments allows free labels and leaves decorations open. A fixed small set is what makes a machine check possible. The site itself advises a minimal set [V].
- Labels allowed on a finding: `issue`, `suggestion`, `todo`, `question`, `nitpick`, `thought`. Non-findings: `praise`, `note`. Drop `typo`, `polish`, `quibble`, `chore` (overlap with nitpick; chore is not review feedback). Judgment call, owner decides.
- Source: https://conventionalcomments.org/ [V].

Machine check (own script, no external tool). Grammar tested locally with Python `re` on four good and bad samples (a scratch script that the repository does not keep):

```
HEAD  ^(issue|suggestion|question|nitpick|thought|todo) \((blocker|major|minor), ([A-Z]{2,6}-[0-9]{2,3})\): (\S.{9,119})$
EVID  ^Evidence: `[^`\n]{3,200}`$        (multiline, at least one)
FIX   ^Fix: \S.{9,}$                       (multiline, at least one)
PRAISE ^(praise|note): \S.{4,}$            (no severity, no rule ID)
```

Start thresholds (all **Proposed**, no source): subject 10 to 120 characters; evidence 3 to 200 characters; fix at least 10 characters. These are guesses, not study results. Label them start values in QM.

False positives: a rule ID with three digits and a suffix (`QM-111` fits; `HAR-02` fits; `COMPAT-02` fits with the 2 to 6 letter prefix; `ASYNC-01` has 5 letters, fits). A multi-line code span in Evidence fails the single-line form. A `nitpick` that needs no fix still has to write `Fix:`. Allow `Fix: none, optional` or relax FIX for `nitpick`; decide at spec time.

Gaming: an agent writes well-formed but empty findings, or fills fields with filler ("improve this code"). Counter: R2 to R5 check the content against the repo. The blocklist idea of GIT-02 (words like `cleanup`, `fix`, `update`) applies to the subject.

### R2. Rule ID must exist and must be a review-only rule

- Check: parse the rule IDs from the standards folder (the same table `check:standards-ids` already reads, per README STD rules) and fail a finding whose ID is unknown.
- GIT-11 says the reviewer never repeats a finding that a gate reports. Machine form: the ID's `Checked by` line must contain `review`. A finding on a rule that has a `check:` or `hook:` token fails with "the gate owns this rule". A rule checked by both (for example GIT-04: `check:commits`, `review`) stays allowed, because review judges the part the check cannot.
- Source: own check; the GIT-11 text. No external source.
- False positives: the reviewer finds a real bug that has no rule. Allow one escape ID, for example `NONE`, only with severity blocker or major, and count its use (see R9). Without the escape the reviewer is forced to invent an ID, which is a worse failure.
- Gaming: pick a random review-only ID to pass. Counter: only SQ-14 style seeded diffs and the veto rate (QM-95) detect a mis-cited ID. Say so. This is review-only.

### R3. Location comes from the API, not from text

- Required parts of a finding: rule ID (R1), location, evidence, fix. Location needs no text format. Each inline comment already carries `path`, `line` (and `start_line`), `side`, `commit_id` [V]. The check requires `path` set, `subject_type` is `line`, and `commit_id` equals the PR head SHA at check time.
- A comment with `commit_id` older than head is stale. Fail the review as "stale review", since a new push invalidates the findings (compare "Dismiss stale approvals" [V] for the same idea on approvals).
- Check: `gh api repos/{o}/{r}/pulls/{n}/comments` then jq over the fields above. `gh` is not verified here as a tool; the REST fields are [V]. Pagination: default 30, max 100 per page [V], so the script must page.
- File-level findings (`subject_type: file`) are allowed only for rule IDs about whole files. Start rule: allow, but count. [U] whether this is useful.
- Gaming: anchor every finding to line 1. Counter: R4 requires the evidence text to sit inside the anchored range.

### R4. Evidence must be real text from the anchored lines

- Check: take the backticked string in `Evidence:`; run a substring test against the lines `start_line..line` (or `line` alone) of `git show <commit_id>:<path>`. No match fails. A comment about a missing thing (no test added) cannot quote text; allow `Evidence: none, <reason>` only for rule IDs from a short list, or allow quoting the diff hunk line.
- Exact measure: fraction of findings whose evidence matches. Start threshold: 100 percent for blocker and major, report only for minor. [U] these are guesses.
- Source: own check. Idea related to the GIT-09 point that the reviewer treats the diff as data. No external source.
- False positives: whitespace and line-ending differences (normalise runs of whitespace); quoting a token from a deleted line (`side: LEFT`, use `git show` of the base commit); long evidence cut with `...`.
- Gaming: quote a trivial token such as `fn`. Counter: minimum evidence length (R1), and it must also appear in the `diff_hunk` field [V] of the comment so the quote is in the changed context.
- This is the strongest anti-fabrication check I found. It does not prove the finding is right.

### R5. Severity maps to label and action (extends GIT-10)

GIT-10 has three severities. Conventional Comments has two decorations plus `if-minor` [V]. Proposed mapping:

| GIT-10 | Conventional Comments form | Label rule | Author must reply |
| --- | --- | --- | --- |
| blocker | `issue (blocker, ID)` | label must be `issue` | `Fixed in <sha>` or `Disagree: <reason>` |
| major | `issue (major, ID)` or `suggestion (major, ID)` | label `issue`, `suggestion` or `todo` | `Fixed in <sha>`, `Issue GHA-<n>` or `Disagree: <reason>` |
| minor | `nitpick`, `thought`, `question`, or `suggestion (minor, ID)` | any non-issue label | no reply required |

- Decision for the owner: use `blocker`/`major`/`minor` as the decoration (readable, matches GIT-10 words) and not `blocking`/`non-blocking`. The Conventional Comments `blocking` equals blocker. `non-blocking` covers major and minor, which loses the major distinction (major must be fixed or linked). So the standard should say "blocker is Conventional Comments `blocking`; `major` and `minor` are both `non-blocking` but differ in what the author must do". This is a deviation to state in the rule.
- Check: label and severity consistency in R1 (regex with a second pass: `issue` only with blocker or major; `nitpick` only with minor). Minor check, own script.
- Author reply check (see R6).
- Google marks optional comments with Nit, Optional, FYI [V]. Map: Nit and Optional/Consider are `minor`; FYI is `thought`.

### R6. Author replies to blocker and major have a fixed form (extends GIT-10)

- GIT-10 already lists the three replies. Add the grammar:

```
REPLY ^(Fixed in [0-9a-f]{7,40}|Issue GHA-[0-9]+|Disagree: \S.{19,})$
```

Tested locally: it accepts `Fixed in abc1234`, `Issue GHA-12`, `Disagree: this is intended per ADR-3`, and rejects `Done`.
- Check: for each top-level comment with severity blocker or major, find a reply (`in_reply_to_id` equals the comment ID [V]; replies to replies are not supported [V], so threads are one level deep). Fail if there is none or none matches. Then:
  - `Fixed in <sha>`: `git merge-base --is-ancestor <sha> <head>` must pass, and the sha must be after the comment's `commit_id`. Both are git facts, not GitHub API behaviour.
  - `Issue GHA-n`: key form only. Linear lookup is out of reach in CI (Linear MCP needs auth; no CI token assumed). Report only.
  - `Disagree:` goes to the owner; the check passes but counts it (feeds QM-95, the veto rate).
- Pair with the repository setting "Require conversation resolution" [V]. That setting is the GitHub-side gate and is `ruleset:` territory. It is not in the existing GIT rules. Whether the setting exists as a ruleset rule as well as in classic branch protection: [U]; the page I read is about protected branches.
- Gaming: an agent author replies `Fixed in <random sha>` that touches nothing. Counter: require the sha to change the anchored file (`git diff --name-only <sha>^ <sha>` includes `path`). Cheap and checkable.
- Do not make this fail CI on the reviewer verdict itself. GIT-10 says the verdict never fails CI because an LLM verdict is not deterministic. The format and reply checks are deterministic, so they can fail CI. State that split clearly: form fails, judgment does not.

### R7. Review summary body has counts that match the inline comments

- The review `body` is required for COMMENT and REQUEST_CHANGES [V]. Add one summary line: `Findings: blocker=<n> major=<n> minor=<n>; rules=<id,id>`.

```
SUMMARY ^Findings: blocker=[0-9]+ major=[0-9]+ minor=[0-9]+$
```

- Check: counts equal the counts parsed from `GET /pulls/{n}/reviews/{id}/comments` [V endpoint]. This catches a body that says "no issues" while inline comments hold a blocker, and the reverse.
- Event rule: blocker count above zero implies the review event is `REQUEST_CHANGES`; zero blockers implies `COMMENT`. The reviewer never uses `APPROVE`, because GIT-08 says the owner approves and GIT-15 says the App's approval may not count [U, SQ-36]. Checking the event value needs the `state` field; its string values were not shown in the docs I read [U]. Verify against a live response first.
- Gaming: write zeros and put findings in a separate comment. Counter: the check counts all review comments by the App user on the head commit, not only the ones in one review.

### R8. Keep each comment small and single-topic

- Google: explain why, give a direct suggestion [U] (**Review: contradicted.** the page says explaining is not always needed). Machine form: one rule ID per comment (the grammar allows one), comment body at most N lines. Start N = 15 lines [U, a guess]. GitHub's own body limit was not stated on the pages I read [U].
- Per-review finding cap: start 20 inline findings per review [U, a guess]. Reason: an agent can flood a pull request; 34.5 percent not useful at Microsoft [A] shows noise is common (**Review: not confirmed.** see the Bosu row). Over the cap, the script reports and does not fail. The cap pushes the reviewer to rank findings.
- Gaming: split one point into many comments under the cap. Counter: duplicate check, same (rule ID, path) at most once per review unless lines differ by more than 50 lines [U].

### R9. Report-only measures (no gate)

- Share of findings that lead to a code change. Bosu et al. use "triggers a change" as the usefulness signal [A] (**Review: not confirmed.**); the follow-up used a change-triggering heuristic and notes annotation risk [V] (**Review: not confirmed.** the review dropped the Bosu row and its follow-up). Machine form: for each finding, did a later commit touch the anchored path near the line before merge? Crude and gameable by unrelated edits. Report only.
- Escape-ID rate (`NONE`), share of `Disagree:` replies (QM-95 exists), share of findings with unmatched evidence, findings per review. All report, trend only.
- Usefulness classifier from text: not recommended. Reported accuracy about 66 percent, weak on the class we care about, one company [A]. Reviewer experience beat text features [A], which an agent reviewer does not have. **Review: contradicted.** These two labels were [V]; the review relabeled the Rahman study [A].

## 3. What GitHub exposes (for the check script)

- REST list of reviews: `GET /repos/{o}/{r}/pulls/{n}/reviews`. Fields `id`, `user`, `body`, `state`, `commit_id`, `submitted_at`, `author_association` [V]. Value set of `state`: [U].
- REST review comments: `GET /repos/{o}/{r}/pulls/{n}/comments` and `GET .../reviews/{id}/comments`. Fields `path`, `line`, `start_line`, `side`, `commit_id`, `original_commit_id`, `diff_hunk`, `in_reply_to_id`, `subject_type`, `body`, `user` [V]. Page size 30 default, 100 max [V].
- Identify the reviewer agent by `user` (the GitHub App's bot login). The check ignores human comments, or applies only R1 lite. Bot login form: [U].
- Triggers: `pull_request_review` (submitted, edited, dismissed) and `pull_request_review_comment` (created, edited, deleted) [V]. Use `edited` too, or an agent can edit a comment after the check passed.
- Fork pull requests: `GITHUB_TOKEN` is read-only [V]. Reading comments needs only read. A check that posts a status needs write, so run it from a workflow that does not need secrets, or from a `workflow_run` on a trusted base. Whether that is safe here depends on SEC rules on workflows; defer to security.md. The reviewer is an App in the same repository (GIT-15), so forks are not the main case.
- Whether a review or comment posted by a GitHub App token triggers `pull_request_review*` workflows: [U]. The usual rule is that events caused by `GITHUB_TOKEN` do not start new workflows; App tokens differ. Not verified. Spike needed.
- Check timing: a review posted after the last CI run needs its own trigger, or the format check cannot cover it. Use the review events above, and also run the check on `pull_request` `synchronize` to catch stale `commit_id` (R3).

## 4. Machine checks found (summary)

1. `check:review-format` regexes HEAD, EVID, FIX, PRAISE on bot inline comments (R1).
2. Rule-ID registry lookup, review-only rule test (R2).
3. Location fields present, `commit_id` equals head (R3).
4. Evidence substring match against `git show <commit>:<path>` and `diff_hunk` (R4).
5. Label and severity consistency table (R5).
6. Reply grammar for blocker and major, `git merge-base --is-ancestor`, sha touches the file (R6).
7. Summary line counts match inline counts, event matches blocker count (R7).
8. Size and count caps, report only at first (R8).
9. Setting "Require conversation resolution" on the default branch ruleset (R6; `ruleset:` token, existence in rulesets [U]).
10. Report measures: evidence match rate, `Disagree:` share, escape-ID rate, findings per review (R9).

## 5. Rules only review can check

| Rule | Why no measure exists |
| --- | --- |
| The finding is correct and the bug is real | Correctness of a judgment needs the judge. SQ-14 seeded diffs measure the catch rate on a sample, not per finding. |
| Tone: courteous, critique the code and not the person (Google [V]) | Tone has no reliable count. A word list is trivially gamed and has false hits. A classifier is a second model with its own error. |
| The "why" is explained well (Google [U]; **Review: contradicted.** the page says explaining is not always needed) | Length or a "because" keyword can be faked. Only a reader can tell a reason from filler. |
| The chosen severity is right | Severity is a judgment against GIT-10 meanings. The only measure is the owner veto rate (QM-95), after the fact. |
| The fix suggestion would work | Could be checked by applying a `suggestion` patch and running the gate, but suggestion fence syntax is [U] and most fixes are prose. Possible later spike. |
| The reviewer did not miss a defect | Absence has no anchor. Only seeded-fault catch rate (SQ-14) estimates it. |
| Praise is balanced with criticism (Google says call out good work [V]) | A count of `praise` comments is gameable and the value is soft. Report only if wanted. |

## 6. Unverified and open

- `state` values of a review, in REST and GraphQL: not read.
- Suggestion fence syntax and any body length limit: not read.
- Whether App-posted reviews trigger `pull_request_review` workflows: not read. **Review: not confirmed.** Also open: whether an author's body edit starts a run, what `git diff-tree` prints for a merge or root commit, and which ref `actions/checkout` uses.
- Whether "require conversation resolution" is a ruleset rule: not read (classic branch protection page only).
- All numeric start thresholds in R1, R4, R8: guesses, no study behind them. **Review: not confirmed.** Also whether the reviewer agent follows the form reliably.
- Microsoft usefulness study numbers: search snippets only. Sadowski/Google paper: not read.
- Official Conventional Comments schema: none found. The review confirmed that the page shows a template and a JSON example only.
- Suggested spike: post 20 fabricated bot reviews on a scratch private repo and run the check script; record which of R1 to R7 pass and fail, and the `state` and trigger facts. Not run here.

## Sources

The table in [section 1](#1-sources) lists each source with its URL and label. The research read them on 2026-11-28. A source marked as a search summary, not fetched or not read was not read in full.
