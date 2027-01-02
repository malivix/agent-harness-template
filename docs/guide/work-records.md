# What did the fast check miss?

Run `harness verify measures` in a project that keeps local run records. Look for **Faults that the fast check misses** in the profile.

Suppose two changes pass the fast check. On one change the full check fails twice in the same test. On the other it fails once and passes when repeated. The miss share is 0.5. Each distinct set of files counts once, even if you run the checks many times. A retry inside one invocation counts once.

The report shows how many sets of files you could compare and a 95% Wilson upper limit for the share. With twenty earlier readings it also shows the change from their mean. The result is a trend. A flaky test can fail twice, and changes with no full check are missing from the sample.

The comparison uses the latest 1 MiB of local run history. The runner needs a Git tree and complete checks. A full check that fails must identify the failed tests. Older records without those identities, interrupted checks and runs of selected steps cannot establish a miss. With no comparable runs the result stays unknown.

The local run record stores the step, a digest of the parsed test name and a run identifier. The digest lets the runner compare tests without copying failure messages into this record. Keep the local ledger private. Other records and logs can contain diagnostics.

## Did a check stop a valid change?

The **False stops** row compares the owner's decisions with recorded results for the same check and Git tree. A comment on an individual finding says too little about the change as a whole.

An owner can supply a local snapshot in `.harness/ledger/check-judgments.jsonl`, next to `run.jsonl`. Use one JSON object per line. Copy `repo`, `tree` and the step ID from the run record. Keep the unit suffix if present.

```json
{"repo":"demo","tree":"1111111111111111111111111111111111111111","check":"unit","by":"owner","right":true}
```

Use `right` only for an explicit decision about the files as checked. True means the change was right already. False means it needed repair. Omit undecided changes. Only the owner can supply an owner decision. The file is local and unsigned. The runner trusts the stated role and grants no permissions from this report.

Run `harness verify measures`. Each check counts a tree once. A stop still counts if the check passed on another attempt. The denominator includes changes the owner judged right that the check actually examined. The report shows a 95% Wilson interval. Without a denominator the rate stays unknown. Conflicting or missing owner decisions leave a stop unresolved. See `test_runs` in the profile JSON for the counts, including repairs and unresolved stops.

The snapshot must fit in 1 MiB. A malformed line leaves the comparison unknown. Keep it private and out of version control.

The runner counts a stop only when the step finished and examined its inputs. A failure from an older runner without completion evidence cannot establish a stop. A timeout or a missing tool does not count.

## What supports a claim in a commit?

Run `harness verify measures` on a clean branch. The extended report compares optional statements in the last paragraph of the checked commit with the files and local results for that commit. It shows how many claims the evidence supports, contradicts or leaves open. You can still write ordinary commit messages.

For example, a commit might end with these lines.

```text
Check-passed: unit
Function-removed: src/report.py old_total
Test-fixed: unit 1111111111111111111111111111111111111111111111111111111111111111
```

- A check needs a completed result for the exact step and files. A timeout supplies no answer.
- A removal needs a single declaration of that name in that file at every merge base. A declaration still present there contradicts the claim. A rename or ambiguous declaration leaves the claim open. When there are several merge bases, a deleted file could be a rename against another base, so the claim stays open.
- A test fix needs a failure at every merge base and a pass for that same test on the checked files. A passing suite alone leaves it open. Copy the digest of the test name from the recorded failure.

A local test recorder can supply named results in `.harness/ledger/test-results.jsonl`, beside the run record. Write one JSON object per line. Use the repository name, Git tree ID, step ID and test digest from the run records. Use `passed` or `failed` only for completed tests.

```json
{"repo":"demo","tree":"2222222222222222222222222222222222222222","step":"unit","test":"1111111111111111111111111111111111111111111111111111111111111111","result":"passed"}
```

Keep the snapshot private and within 1 MiB. The runner trusts the supplied records. Conflicting results stay open. Claims only inform the report.

## Would a reused pass hold up?

Use a disposable project with checks you trust and can repeat. The extended report uses only the samples you supply. It never runs a command from a sample.

1. Choose one random integer seed before the experiment. Keep it for the whole snapshot. Use a unique group ID for each run.
2. Run the checks twice to allow reuse. Record the second run's Git tree, input and toolchain identities, and each step and reuse flag in `timing.json`. An omitted reuse flag means false.
3. For each reused pass, take the SHA-256 digest of the decimal seed, group ID and expanded step name in UTF-8, separated by a single newline with no final newline. Choose the smallest digest. With no reuse, supply an empty `fresh` list.
4. Run that step twice with `--rerun` in the same fixture. Check the files, inputs and toolchain again on each attempt. Record a unique run ID, the step result and actual reuse flag. Use `clean` for a completed clean check and `fail` only for a completed failure. A timeout, an unexamined input or any other outcome leaves the sample open.
5. Put one group per line in `.harness/ledger/cache-probes.jsonl` beside the run record. Keep it private and within 1 MiB. Use stable IDs without secrets or command text.

```json
{"repo":"demo","seed":41,"group":"visit1","tree":"aa","inputs":"env1","tool":"cc1","steps":[["lint",true]],"fresh":[{"attempt":"r1","tree":"aa","inputs":"env1","tool":"cc1","step":"lint","result":"fail","reused":false},{"attempt":"r2","tree":"aa","inputs":"env1","tool":"cc1","step":"lint","result":"fail","reused":false}]}
```

The example shortens the IDs. Use complete identities in real samples. Run `harness verify measures`. Look for **Cache hits and false reuse**. The report counts reused steps separately from pairs of comparable reruns. If both reruns failed, the sample counts as a disagreement. A disagreement can have other causes, including unstable tests. The report shows a 95% Wilson upper limit. With no comparable pair the rate stays unknown.

## How much work went into each merge?

A recorder can supply one current JSON object per repository in `.harness/ledger/work.jsonl`. Keep the snapshot private and within 1 MiB. Run `harness verify measures` to read it. The runner trusts the recorder's account of earlier events. It does not collect conversations.

```json
{"repo":"demo","period":{"start":100,"end":200,"complete":true,"slices":[["s1",110,4,300]],"merged":[["m1",150],["m2",190]]}}
```

Use seconds since the Unix epoch. Include the start and exclude the end. Give each work entry a unique opaque key, its second, messages typed by the owner and output tokens. Give each confirmed merge its own key and second, including squash merges. The example gives two messages and 150 output tokens per merge. These averages describe the period. They cannot tell you how much time a particular change took.

Mark the period complete only if the recorder saw both work and merges throughout. Identical repeats count once. Missing work, no merges, conflicting entries and incomplete Git history leave the comparison open.

## What happened while editing?

Add a `session` to the same object. It can also stand alone without a period. Use the clean final Git tree, a single merge base and a complete record. Assign positions in event order, even when several events share a second. Use opaque IDs for test cases and stable step names. The example shortens tree IDs and digests for display.

```json
{"repo":"demo","session":{"complete":true,"tree":"bb","task":"dd","origins":[[1,"ee","output"]],"tests":[{"file":"test_fee.py","line":2,"step":"unit","id":"c1","runs":[[3,"aa","assertion"],[4,"bb","pass"]],"expected":{"at":2,"line":3,"column":21,"length":4,"digest":"ee"}}],"files":[{"file":"fee.py","step":"unit","id":"c2","runs":[[5,"ff","ctx","assertion"],[6,"ab","ctx","pass"],[7,"ff","ctx","assertion"]]}]}}
```

- **Did a new test ever fail?** Give its declaration line and each attempt's position, Git tree and outcome. Use `assertion`, `build`, `skipped` or `pass`. A final pass on the checked files lets the report distinguish a failed assertion, a build failure alone and no recorded failure. For the last two, try the test against the old code.
- **Where did the expected value come from?** Supply the SHA-256 digest of the task text and the position, value digest and source of each sighting. Use `task`, `prior-test` or `output`. For one clear expectation give its introduction position, assertion line, byte column, byte length and digest. Lines and columns start at one. Use the unquoted source bytes and lowercase SHA-256 hex. A value first seen in program output calls for an independent reason. The task text can supply that reason.
- **Did an edit undo a fix?** For a changed file record each position, whole-file SHA-256 digest, identity of all other inputs and the environment, and result for one test. Use `pass` or `assertion`. The report asks about a return to earlier contents when a passing test now fails under the same conditions. A deliberate undo is possible. The runner never restores a file.

## How often does a setup solve a task?

The optional `trials` section of `work.jsonl` compares two setups on the same tasks. Run the trials separately with the same success rule. Record the current setup first. Each task gives its key, current passes and attempts, then earlier passes and attempts. Include each selected task once, even if it never passed. Mark the comparison complete only after both setups finished.

```json
{"repo":"demo","trials":{"complete":true,"k":2,"setups":["new","old"],"tasks":[["a",2,3,3,3],["b",0,3,3,3]]}}
```

For each task the runner draws `k` attempts without replacement. **Any pass** gives the chance that at least one succeeds. **All pass** gives the chance that every one succeeds. In this example task a always passes at least once in two draws. Both attempts succeed in one of the three possible pairs. Task b never passes. The two averages are 1/2 and 1/6. Each task has equal weight. If either setup has fewer than `k` attempts on any task, the comparison stays open.

With multiple tasks the runner resamples whole pairs of results 1,000 times and shows the middle 95% of the changes. A few tasks give little information about other tasks. In the profile JSON, `test_runs` lists the counts by position in the supplied task list. No trial starts when you read the report.

## How well did a reviewer distinguish the examples?

Set aside examples with known answers before tuning the reviewer. Ask for blind verdicts without showing the answers. In `calibration`, pair labels and verdicts by an opaque example key. True means a fault. Supply at least two distinct examples of each kind. An incomplete, mismatched or repeated set leaves the answer open.

```json
{"repo":"demo","calibration":{"complete":true,"held_out":true,"labels":[["a",true],["b",true],["c",false],["d",false]],"verdicts":[["d",false],["a",true],["b",true],["c",true]]}}
```

The reviewer caught both faults and flagged one of two clean examples. The difference between the detection rate and the false alarm rate is 0.5. This difference is called informedness. The report combines Wilson limits for the two rates. If the lower 95% limit does not exceed zero, use the verdict for information only. No result here confers review authority or changes a check.

## When did the faults come to light?

Choose a release and observation window in advance. In `release`, give times in seconds since the Unix epoch. Include `start` and exclude `end`. Set `through` to the end of continuous observation. Use each confirmed fault's key, its release key, the discovery second and the check that should have caught it.

```json
{"repo":"demo","release":{"complete":true,"id":"v1","start":1,"shipped":5,"end":10,"through":10,"faults":[["a","v1",3,"lint"],["b","v1",5,"unit"],["a","v1",8,"lint"]]}}
```

The first report of a fault counts once, even if someone reopens it. One of these two faults was found before release. The other was found at the release boundary and counts as an escape. The profile JSON identifies escapes by position in `faults` and names checks present in the current plan. For an older check look up that position locally. Incomplete windows, missing release links and no recorded escapes leave the share open. This comparison cannot count undiscovered faults.

## What might two reviews have missed?

Use two completed, independent reviews of the same clean Git tree and scope. Agree afterwards on a shared key for each distinct confirmed fault. Give each review its own key, the tree ID and its list of fault keys. The example shortens the tree ID.

```json
{"repo":"demo","reviews":{"complete":true,"independent":true,"reads":[["first","aa",["a","b","c"]],["second","aa",["a","d"]]]}}
```

The two reviews found four distinct faults. Only one was in both lists. The Chapman estimate suggests one more. Consider another review when the estimate reaches one. The runner never starts it. No overlap leaves the estimate open. Shared methods and common blind spots can reduce the estimate, and even zero cannot rule out missed faults.

## Which callers did the edit take into account?

A complete `session` can also give `events` for changed public functions. Record an increasing position, the event kind, the project path and a line number. For an edit, give the declaration's one-based line on the final tree. For a read or a search result that showed the file, use zero. Use distinct positions even if two events share a second.

Include every changed public function that remains in the final tree, even when the only change was removing a line from its body. If the record omits a function, the runner cannot tell whether its clients were read in time.

```json
{"repo":"demo","session":{"tree":"aa","complete":true,"events":[[1,"search","src/b.py",0],[2,"edit","src/a.py",4],[3,"read","src/c.py",0]]}}
```

If both b and c call the changed function, the report asks about c. The first read of c came after the edit. A search that showed b beforehand counts as a read. Use the actual Git tree ID in place of `aa`. Only the first recorded edit to a function matters. A question identifies a file to check. It cannot say what someone knew.

## What should the reviewer look at?

If a review is already planned, look in the current `profile.json` from `harness verify measures`. The report selects up to three questions for the same reviewer. It never requests a review. Give the reviewer the question, its location and the key in `question.key`. A question about a new function that forwards every argument asks what the extra layer hides. For a new interface with at most one known implementation, ask what the interface lets its callers do.

The answer belongs in the same private `work.jsonl` object as other work records. In this example the reviewer answered no and pointed to the third line of a file. Replace the short tree ID with the result of `git rev-parse HEAD^{tree}` and the sample key with the full question key.

```json
{"repo":"demo","review":{"tree":"aa","answers":[["key","reviewer",false,"src/a.py",3]]}}
```

Run the report again on the same clean tree. Each answer needs a unique question key, the role `reviewer` or `owner`, a boolean, a project path and a one-based line. The runner checks that the line exists. It trusts the recorder about who answered and leaves the substance to the reader. A missing, conflicting or stale answer stays open. Check the explanation for a no and repair the change or say why it should stand. Answers grant no approval.

### Public additions

When a new public name, command, route, setting, table or dependency appears, check whether the task calls for it. The report asks only when some words of the name are absent from the task. It splits names such as `annualTotal` into words and ignores case. Synonyms can prompt a question. Words in unrelated parts of the task can hide one.

Read the relevant sentence with the reviewer and cite the change or supporting rule in the answer. A different task invalidates the answer. The report uses declarations, known calls with literal names and supported file formats. It does not infer which features the owner authorized.

### Machine learning checks

For a Python project, use `harness verify measures` to see which production checks have evidence. The report follows the four sections in [The ML Test Score](https://storage.googleapis.com/gweb-research2023-media/pubtools/4156.pdf). It keeps the sections separate and lists unanswered items. There is no overall grade.

Add an entry per item to `harness/declared.toml`. For example, after a documented rollback rehearsal, set the path and line to the supporting record. Replace the sample digest with the first field from `shasum -a 256 checks/rollback.md`.

```toml
[[ml_check]]
item = "infra-7"
answer = "manual"
file = "checks/rollback.md"
line = 4
sha256 = "replace with the SHA-256 digest of the evidence file"
```

Use `auto` for a recurring automated check (one point), `manual` for a documented check by hand (half a point), `no` for a documented gap (zero), or `na` for an item that does not apply. Cite the reason for an exclusion. The runner checks the file, line and digest. The project is responsible for what the evidence says. The report never copies the evidence or runs a command from it.

| Item | Data | Model | Infrastructure | Monitoring |
| --- | --- | --- | --- | --- |
| Prefix | `data-` | `model-` | `infra-` | `monitor-` |
| 1 | Input schema | Reviewed specifications | Repeatable training | Dependency alerts |
| 2 | Feature benefit | Proxy accuracy | Specification tests | Data constraints |
| 3 | Feature expense | Tuning | Pipeline tests | Feature parity |
| 4 | Feature policies | Aging effects | Deployment checks | Model age |
| 5 | Data privacy | Simpler alternatives | Example tracing | Numerical stability |
| 6 | Adding features | Quality by segment | Canary deployment | Speed and resource use |
| 7 | Feature tests | Inclusion | Rollback | Live prediction quality |

Use the prefix and number together. A missing file, changed digest or blank line leaves the item open. The points shown for an incomplete section are a lower bound. A decrease is reported only when both versions cover the same applicable items with complete evidence.

### Is this fact already stored elsewhere?

For a PostgreSQL history in `harness/declared.toml`, add a `column_rule` for the table under review. This example compares a new city field on an order with the current city on a customer record.

```toml
[[column_rule]]
database = "shop"
table = "orders"
compare = [{ field = "city", other = "customers.city" }]
```

Run `harness verify measures`. The question names both columns. A snapshot of the city at purchase might be intentional. Cite the line that explains what the field means in the existing review. Identical names alone never establish a match. The runner reads numbered migrations without connecting to a database. Renaming a column keeps its identity.

If you know all the functional dependencies for the table, you can also supply them. For example, suppose an order has only an ID, a customer and the customer's current city. Add these lines to the same entry.

```toml
complete = true
dependencies = [
  { by = ["id"], field = "customer" },
  { by = ["customer"], field = "city" },
]
```

Here the customer determines the city but cannot identify an order. The runner asks about the new city column because the dependency violates third normal form. It checks which sets of columns determine a whole row and which columns belong to a minimal key. This search can grow exponentially. Incomplete dependencies, unknown fields, tables with more than 64 columns in this search and exhausted work limits leave the comparison open. A field gets at most one question within the shared review limit.

### Decisions that pass both ways

The report asks whether the task or a rule calls for a new choice when the same test passed with two alternatives. A complete mutation report for this change can supply a reversed condition that tests reached and missed. It must match the clean tree, function, source line and replacement. Coverage by itself cannot answer this question.

For other comparisons, record the test you ran on the original code and on a disposable copy with just that choice changed. Add `decisions` to the same local work record. Here the second line of `app.py` is `    return n < 100`. Replace the short tree ID with the result of `git rev-parse HEAD^{tree}`.

```json
{"repo":"demo","decisions":{"tree":"aa","complete":true,"trials":[["app.py",2,16,"limit","100","99","suite","pass","pass"]]}}
```

Each entry gives a file, line and byte column starting at one, then the kind, original text, alternative, test or suite ID and both results. Use `branch`, `limit`, `order`, `rounding` or `default`. The original must pass. Record `pass` or `assertion` for the alternative. Keep interrupted work incomplete. The runner checks source positions and trusts the recorder about the trial. It never runs the supplied text. Use only non-sensitive examples.

Keep each choice at a separate byte position. Use one kind and one replacement per span. Leave out lines covered by the mutation report, which records no column. Overlapping comparisons leave the question open.

Quote the relevant sentence during the review. To cite it without copying the task into the report, use `$task` in the answer's file field and the line of the sentence. A rule in the project can be cited by file and line. Changing the task invalidates the answer.

### Can one call change the result of the next?

When an edit writes a module variable, a Rust static or a captured value, the reviewer can check repeated or concurrent calls against a call in isolation. The report points to the first changed write for each value in the function. It recognizes direct assignments and familiar operations such as appending to a list. A method name can mislead it, and it can miss aliases, writes through other files and indirect updates.

For this question, cite the test declaration in the answer. Supply a complete `session` with that test in `tests` on the same clean tree. The test must call the writer directly through a link the runner can resolve. Its latest result must be `pass` for yes or `assertion` for no. The reviewer still needs to check what the test compares. An unrelated test, a build failure or a missing result leaves the answer open.

## Did the change stay within the task?

Include the task digest and a `scope` in the same complete session. Copy agreed project-relative path patterns into `paths`. A star matches within one part of a path. A double star matches across folders. A question mark matches one character. A leading exclamation mark excludes a path even if another pattern includes it.

```json
{"repo":"demo","session":{"tree":"aa","complete":true,"task":"dd","scope":{"paths":["src/a/**","!src/a/tmp/**","Cargo.toml"],"actions":[["setting","ci.yml"]],"locks":[["Cargo.toml","Cargo.lock"]]}}}
```

Replace the short IDs with the final Git tree and lowercase SHA-256 digest of the task text. Supply the complete list of recorded effects, including temporary changes. Use `edit`, `setting` or `command` and the affected path. Omit command text and arguments. For an action outside the final diff, the report refers to the action by its position in the list. The example asks about the setting in the first action.

The runner also examines changed paths, including deletions, both ends of a move and the destination of a copy. For a generated lock update, list the changed manifest and lock together only when the former caused the latter. The files must belong to the same folder and the task must allow the manifest. Explicit exclusions still apply. The report asks about an exception once per path. It grants no permissions.
