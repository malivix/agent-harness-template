# Measure engine: design

Status: **Proposed** (agent)
Owner: the owner
Date: 2026-12-26

How the runner computes the measures of the [full list](research/measures-full.md). Waves 1 to 3 are built: the engine reads the files and joins imports, names and calls. The step `measures` of `harness verify` runs it and only reports. Name the step directly with `harness verify measures` to include the checks for unfinished changes, [release evidence](research/release-checks.md) and [how the parts fit together](research/parts-fit.md). A row without an implementation says "not built yet". The store of past commits is used by a local scheduled run and by no other (section 5). What belongs to waves 4 to 7 is a plan, also where this page says "is". The [experiments](research/measure-engine-experiments.md) have their decision rules fixed before any run. A later file in [rulings](rulings/) wins over this text.

Marks: **[M]** measured on one Apple M2 Max with files in memory (section 9 has the first run of the built engine), **[E]** estimate. Section 9 did not measure speed on Linux or with a cold file cache. The [later comparison](research/parts-fit.md) covers the default command on both systems.

## 1. The design in short

- The engine reads all source files on each run, once and in parallel. It stores nothing about source code. A prototype read 1.7 million lines in 0.2 s [M] (finding 81).
- One reader makes one record per file: names, functions, types, imports, calls, literals. Each measure is a question to these records.
- The state before the change is the same set of records with the changed files exchanged.
- One function, `judge`, turns an answer and its coverage into found, clear, unknown or not here.
- The store holds only commits and dated outside lists. It never holds a verdict. Only a local scheduled run uses it (section 5).
- An adapter is a program step that prints one JSON form. The runner judges its facts.
- Each row starts weak and earns its level by a proof. A row that replaces an older check keeps the level of that check (section 6). Every row has its own number and limit. There is no total.

The list has 444 measures. One is split into an exact and a guessed row, and unsafe code into one row for Rust and one for Go, so there are 446 rows. 389 of them are built or planned: 243 weak, 91 at most medium, 55 at most strong. The other 57 are not built, each with its reason in `runner/src/measures/not_built.toml`: 19 cannot be measured honestly, and the third wave dropped 38 after it had tried them. In 0.17.0, 356 rows have code. The [work records and review questions](guide/work-records.md) use the extended report. The optional [page](guide/pages.md), [data](guide/data-rows.md) and [operations](guide/operations.md) checks read recorded results. Eight rows keep an earlier level above weak, including the [new dependency check](research/locked-version-admission.md). Six earned medium on [independent examples](research/unfinished-changes.md) in 0.9.0. Three more earned medium in 0.10.0 for [script sizes](research/script-sizes.md), [target builds](research/target-builds.md) and [release records](research/release-evidence.md). In 0.11.0, [overlapping indexes and migration delays](research/overlapping-indexes.md) earned medium on independent examples. In 0.12.0, [integer boundaries, two checks for independent Boolean conditions and allowed state changes](guide/paths.md) earned medium on independent examples. In 0.13.0, [recorded event order](guide/test-events.md) earned medium for the start, work and close rule. The other new checks remain weak.

The engine does not bring `harness verify` below 60 s. Tests take most of that time. The engine must add less than 1.2 s at a million lines.

```mermaid
flowchart LR
  G["Git: list, change, old versions"] --> R["readers: lexer and tree, one per language"]
  R --> F["one record per file"]
  F --> P["project now, and at each merge base"]
  P --> L["links, graph, copies, flow"]
  H["history"] --> U["units: one group of rows each"]
  L --> U
  D["declared.toml"] --> U
  A["adapter steps: facts as JSON"] --> U
  U --> J["judge"]
  J --> V["last lines, profile.md, profile.json"]
  S[("store")] --- H
  S --- O["dated lists"] --> U
```

A layer uses only what stands before it. The engine knows no measure, and the store knows no fact type.

## 2. What an answer is

Each row makes one kind of claim:

- **Presence**, "here is one", stays true when another file was not read.
- **Absence**, "nobody uses this", needs its whole scope.
- **Value** is a number: exact, at least, at most or estimated.

| Claim | Everything read | Something unread or doubtful |
| --- | --- | --- |
| Presence with a finding | found | found, "at least", with the gaps |
| Absence with a finding | found | unknown; a finding with a doubtful user is dropped |
| Presence or absence without a finding | clear | **unknown** |
| The same in a row that weighs its doubts, when no doubt can hide something new | clear | **nothing new**, with the gaps |
| A finding in such a row | found | found, "at least", with the gaps |
| Value | exact | "at least" for a sum, else unknown |
| Value, and the change touches no place or no file that has one | unchanged, with the number of places; unknown without a merge base | unknown |
| Nothing of this kind in the project | not here | unknown |

A link between two pieces of code is certain, doubtful, outside or missing. A presence row uses only certain links. An absence row counts a doubtful link as a use. So a doubt ends in silence, not in a false alarm.

**New is two claims**: it is here now, and it was not there before. At the merge base the doubt counts the other way round: a doubtful partner means that it was there. If a file that could hold the partner was not read, the row says "here, not known if new". Such a finding never counts as new. A link that leads nowhere can hide the partner too.

**A doubt counts only for what it can change.** One file that nobody can read must not silence a row for the whole project. So a unit can weigh each gap and each unclear link itself (`Answers::weighed`):

- A gap in a text matters to a name only when the name stands in that text. A text that nobody has, such as one that is no UTF-8, can hold every name.
- An unclear import matters to a circle only when it can stand on the way back, and to a package only when it can mean that package. An import that surely stays inside the project is no doubt about packages.
- A doubt that stood at the base with the same words is as old as the base, as long as it kept its meaning. It has another one when a name in a manifest, a folder or a check in a helper went away, when `tsconfig.json` or a file that it extends says something else, or when a file came or moved to a name in the import.
- An unread manifest is old only while the files that it points to name the same packages: a list behind `-r`, `-c` or `file =`, and what `setup.py` opens or imports. Another version of a package is no other name. In a program the order of the names counts too. A link in the project is followed to the file that it leads to. `setup.py` can put a path together while it runs, so each changed `.txt` or `.in` file below it counts as well, but not a changed file of code that it does not name.
- A submodule with the same commit at each merge base and without edits is no gap for a row on the change, unless Git was told to hide its edits (`--assume-unchanged`, `--skip-worktree`). For a row on more than that it is an old doubt, and it may use each package that nothing else uses.
- With several merge bases one and the same base must have the doubt and give it the same meaning. What two bases have only together is no old doubt.
- A file in a language that the row does not read is no gap for it, and neither is a symlink that the change left alone. A new one, or one with another target, is a new doubt. An unread `tsconfig.json` counts only for the files below its folder.

A doubt that can hide something new makes the row unknown and is named. A doubt that can hide the old partner of one finding makes that finding "not known if new", and no other. When only old doubts are left, the row says **nothing new**: the change brought nothing, and what was unclear before is still unclear. The unit names each of them (`Answers::unknown_before`), because the list of unread files does not have an import without a target. "Nothing new" is not clear, and nothing may read it as a pass. An import that the unit ruled out is no doubt: with no other one the row is clear. Without a base nobody can weigh, so the strict table holds.

The rows that weigh their doubts are `invented-packages`, `undeclared-dependencies`, `unused-dependencies`, `new-dependency-cycle`, `tests-without-check`, `visibility-wider-than-use` and `doors-opened-unused`. The two visibility checks count a possible caller as a user. An unrelated call with an unknown target can be ruled out on either side. An unread file can still hide a use.

**Some findings exist only beside the base**, such as a test that is gone. A row says so with `looks_at = "both"`. It is clear only when the head and every base were read.

**Worse** needs a base value that is exact, or bounded on the side that matters. Else both values are printed without a judgment.

## 3. The two sides

- One start of Git gives the file list, the blob IDs, the untracked files and the flags `skip-worktree` and `assume-unchanged`. Git hides edits of flagged files from its own diff, and a filter can hide them too, so the engine always compares those files itself.
- The base is every best merge base (`git merge-base --all`). With several, *new* means absent at each of them. Above four, the base is unknown.
- After the last byte is read, the engine asks Git again. A file that changed meanwhile makes the rows with that file in scope unknown.
- Functions are paired by path, owner and name, then by equal body, then by rename. For a guessed pair no row says "worse".
- With one merge base, a run starts Git 8 times, once more in a shallow clone and once more for each question about changes when files have a filter. The runner's own start for the commit IDs is one of them.
- A repository inside of the project is named as unread: one that Git does not list, unless it is another worktree of the same one, and a submodule. Section 2 says when a submodule is an old doubt.
- A shallow or partial clone, a Git LFS pointer or a missing Git is recognized first and named.
- A file that Git LFS holds is unchanged when its size and hash are those of the pointer. Above 8 MiB nobody hashes it: with the right size it is a gap.

**Generated and vendored files** get no findings, but their names, imports and calls are read, because one of them can hold the only caller. The rules at the merge base decide the class of a file. A file is own code when it is that on either side: a change that marks its own file as generated is shown and gains nothing, and a file that loses its mark is judged from that change on. Both versions have the same class, so what stood in the file before is old and not new.

**Text that is not UTF-8** makes a file unread and is named. Python files with another coding line are unread too, because the same bytes would mean other names.

## 4. Reading fast and safely

- Up to 8 threads take the largest files first. All share a budget of 256 MiB: a worker reserves room before it opens a file, so a few large files wait and small ones go on.
- Text, tokens and tree are dropped after each file. Functions in changed files and a fixed sample of 2,000 functions are kept for data flow, so no file is read twice.
- The result has the same bytes for 1 and for 8 threads.

| Danger | Limit |
| --- | --- |
| Large file | 8 MiB or 2 million tokens, then unread |
| File with far more rows and names than text, such as 300,000 times `fn f(){}` | 5 bytes of record for each byte of text, and 2 MiB on top, then unread |
| Deep nesting | 256 levels |
| Input that makes a reader, a join or a unit slow | **fuel**: each step draws from a budget that grows with the input. When it is used up, the answer is "at least" or unknown |
| Equal text repeated many times | only the start of a run is compared, and each compared token draws fuel |
| Many definitions with many uses | one bit set per block, never a list of pairs |
| Long history | 12 months and 5,000 commits, the same in every run |
| Dense import graph | cycles are joined first, then reach in blocks; unknown above 50,000 modules |
| Everything together, in the report step | 20 s |

**Imports of Rust** need the manifest as `cargo metadata` reads it: all targets, and which dependencies are only for the build script. A name that a package and a module beside the import both have is doubtful, and so is one that two `use a::*` can bring.

**Links are "certain", "doubtful" or "outside".** A row that says "nobody uses this" counts a doubtful link as a use. A row that says "this uses that" counts only certain ones. Links passed experiment X3 in all four languages, except the uses of a name in Rust. Of the calls in Rust that lead into the project, 1.36 % were called outside, and the owner has not decided whether that is good enough. Until then every row on links that reads Rust stays weak, also with a proof: `Row::level` holds it there. A row has one level for all its languages, so this holds it back in the others too. Three things make a use that a reader of one file does not see:

- A file hands a name on, under the same name or a new one. All ways are followed: a module and a function can share a name, and each system can have a type of its own behind `#[cfg]`. An import by name or of all names (`from a import *`, `use a::*`) beside an item with that name makes both doubtful, at the top of a file and inside a function. In a script the name of the file itself wins for sure. In Rust the item wins too, but `#[cfg]` can take it away and no fact says where one stands, so it is a doubt there. That costs 3 of 3,164 certain calls in ripgrep.
- An import whose file nobody found can mean each default of the project.
- An `impl` block is no use of its type, else no unused type could be found. The engine says apart which type a block is for.
- A text can hold a name, as in `getattr(a, "run")`, and a test in Python gets a fixture by the name of its parameter. Both are doubtful uses.

**Copies** are the same in every run. Text that repeats so often that not all of its places were compared gives a doubtful line, never silence.

**Other files** are read only when a due row needs them: manifests and settings for imports, documents for rows on documents, and so on. Each gives rows or a gap:

- Python packages come from `pyproject.toml`, `setup.cfg`, `setup.py` and lists such as `requirements.txt`. `setup.py` is a program and is not run, so its needs are a gap. `Pipfile` and the `environment.yml` of conda have no reader yet, so their needs are a gap too.
- An import that a folder of the project and a package beside it could both mean is unresolved, unless only one of them fits.
- SCSS, AsyncAPI, Avro and word lists have no reader yet. A row that needs one is unknown.
- A YAML value keeps its own tag, such as `!Ref`. An own tag on a key is a gap.
- A SQL body whose end was not found is a gap.

**What a reader cannot see.** These leave no gap, so a row on them has to know it:

- Rust: items that a macro makes, and the bodies of `macro_rules!`. A call inside a macro has no row as a call, only its names count as used. A function whose macro holds a branch says that a part of it was not read.
- Rust: how often a condition can run that mixes `&&` and `||` in brackets of its own. `(a || b) && c` is counted without the brackets.
- Rust: that `.await` calls `poll`, and that the compiler calls a function with `#[proc_macro]`.
- Python: fixtures with another name (`@pytest.fixture(name="a")`), and fixtures that a file outside of the tests uses. One with `autouse` in a test file has a doubtful user.
- Python: the functions that `[project.scripts]`, `[project.gui-scripts]` and `[project.entry-points]` name. They have neither a user nor a doubt, so a row on unused code has to read them from the manifest itself.
- Python: an import of all names from a package outside of the project, beside an item with the same name. Only the item is seen.
- Python: whether a `with` ends an error. Each one counts as able to, so the flow has a way behind it.
- JavaScript: what gets into the exports where the object goes elsewhere, as in `f(exports)`, `Object.assign(exports, a)` or `(0, exports).a = b`. No name of such a file counts as private then. A function in another member, such as `A.prototype.f`, counts as open to the package, without its owner `A`.
- JavaScript: exports through a variable that is used above its declaration.
- Python and JavaScript: an import by a call has no row as an import, but for `require("a")` and `import("a")` with a plain text. When `importlib.import_module`, `__import__`, `require` or `import` run while the file is loaded, `new-dependency-cycle` and `largest-cyclic-group` follow a path in Python that is a plain text, also when a loop runs over a list of these. For `new-dependency-cycle` each other path is a doubt that can lead to every module. All other rows miss such an import. Every row misses the call in a function, under another name, or in a function without a name that runs at once.
- JavaScript: the file that `new Worker(new URL("./a.js", import.meta.url))` starts.

Fuel does not depend on a clock, so a test can check it. A step that may stop a change has fuel and no time limit, so a slow machine gives the same answer.

## 5. The store

**One run uses it:** `harness verify scheduled` on your computer, when a due row needs the commits of 12 months. The default run has no such row and opens no store; neither do CI and `--rerun`. A year of this repository, 392 commits, took 0.3 MB [M]. The run took 4.7 s with it and 4.9 s without it [M], because most of its time goes into other rows. The owner has not decided whether stored commits stay (experiment X11).

**Who made a commit** is a hash of the address after the `.mailmap` at the root of the project. A mailmap that only your machine has is not read. The rows about people (`author-experience`, `ownership-minor-authors`, `truck-factor`) are off until `harness/measures.toml` gives them a level. They print numbers and paths, and they have no answer in a shallow clone or when all commits come from one address.

**Runs are not in the store** but in the ledger, because nobody can compute a run again. A record of a run has the Git tree of the files that it checked, the time of each step, whether the build folder was new, and the compiler. A field that an older record lacks makes the row unknown and never 0.

**What it holds.** Reading and computing are faster than a safe cache for source files, names, graphs and copies. A cache that trusts file times hid real failures (finding 62), and the prototype's cache broke in 8 of 150 rounds. So the store holds two things:

| Kind | Key | Without the store |
| --- | --- | --- |
| Commits: files, line counts and changed lines | commit ID | 1 to 4.5 s for 5,000 commits [M] |
| Outside lists: packages, known holes (from wave 5) | name, inside one dated snapshot | needs the network |

Coverage and mutant results are not stored: no local command reads them. Run results and marks stay in the ledger, because nobody can compute them again.

**Place**: `harness/store/v1/<kind>-<version>/<generation>/<context>/<seal>.tab` in the Git folder that all worktrees share. Nothing there can be committed, so no branch can bring a table with it.

**Format.** A table never changes after it has its name. Little endian:

| Part | Content |
| --- | --- |
| Head, 64 bytes | magic, kind, version, length, number of rows, SHA-256 of the context |
| Keys | 32 bytes each, strictly rising |
| Starts | one `u64` per row and one for the end |
| Rows | fixed fields and lists with their length first |
| Seal | SHA-256 of all bytes before it; also the file name |

A table has at most 64 MiB, and a writer aims at 8 MiB. The context holds everything else that a value depends on, such as the Git version, the options and the rules that turn the log into facts.

**Reading.** Check the size, the seal, the head and every bound. A table that fails does not exist, and the run computes the facts itself. The reader deletes a file only when its seal is wrong. It leaves a sound table of another version alone.

**Writing.** Write a new file under a temporary name and rename it. There is no lock and no index. More than 8 small tables are joined: write the union in pieces, read each piece back, then delete the sources. Two runs at once can lose rows, but no row can become wrong. In a test with 4 processes, 1,340 killed writers and 18 million rows read, no wrong row appeared [M].

**Emptying** starts a new generation, a folder with the next number. A run that still merges writes into the old one, which nobody reads.

**Same commit, same bytes.** Git reads diff attributes from the working tree and options from user settings. The engine therefore reads history with fixed options and attributes from the empty tree. If `$GIT_DIR/info/attributes` has content, or Git is too old for that option, commits are not stored.

**A list is one snapshot.** Its tables are written first and its manifest last. Only the newest complete snapshot is read.

**Why a wrong entry never becomes a pass**

1. The store holds facts, and `judge` runs each time.
2. A row that may stop a change never reads the store. Its commits are computed fresh.
3. CI and `--rerun` never read the store.
4. Each answer says whether it rests on stored facts.
5. Each local run that used stored commits computes four of them again. A difference starts a new generation. This finds wide damage, not a single false row. Point 2 carries the promise.

## 6. The contract of a measure

The rows are in catalog files that are built into the runner:

```toml
[new-dependency-cycle]
claim = "presence"
looks_at = "head"                     # head, or both: seen only beside the merge base
scope = "project"
level = "strong"                      # the highest level it may reach
limit = { kind = "new" }
run = "verify"                        # verify, ci or schedule
languages = ["rust", "python", "typescript", "go"]
facts = ["imports", "base"]
trust = "approximate: exact on the resolved graph; ..."
```

A project can lower `level` and change `run` in `harness/measures.toml`, and `limit` for a row with a value. A row that reports findings takes no limit there, because it would change nothing. The copy at the merge base counts.

**A unit** computes a group of rows from one kind of fact. Each row names the facts that it needs. The engine fills in what was read, so a unit cannot claim more. A row that its unit did not answer is unknown, and so is one whose unit met an error and said nothing. A unit can hold rows that have no code yet: `Unit::builds` says which ones have it. The others are unknown, and no fact is read for them.

**Limits**

| Kind | Meaning | Rows |
| --- | --- | --- |
| new | here now, not there before | 155 |
| worse | beyond the merge base, for some rows by more than a smallest step | 40 |
| fixed | a fixed value | 46 |
| percentile | beyond the project's own percentile, and grown, for some rows by more than a smallest step | 23 |
| trend | value and change over 20 values; no mark, because no rule passed experiment X16 | 48 |
| declared | a value from `harness/declared.toml` | 33 |
| each | each finding is shown | 44 |

Each row with a number as limit has two tests: one for the value and one for the limit, with a case just beyond and a case just inside.

**Levels.** A row gets the lower one of two levels: what the catalog allows and what was proven. The [experiments](research/measure-engine-experiments.md) fix the proof for each path. Section 1 lists the checks that have earned medium.

**A row that replaces an older check keeps the level of that check** without a trial. The catalog says so with `starts`. It holds only for what the older check did: a new language or a new source of facts is weak until its trial. Eight checks inherit a level above weak.

| Level | Rows |
| --- | --- |
| strong | `commit-form`, `generated-equal-source`, `new-secrets`, `unsafe-code` (Rust alone) |
| medium | `agent-instruction-length`, `fix-without-test`, `new-dependency-admission`, `suppressed-warnings` |

So `unsafe-package`, the same question for Go, is weak. So are the four rows that read the reports of tests, linters, formatters and compilers, although such steps could always fail a run: the adapters that read the reports are new.

- **Weak**: only in the profile; the screen gives their number.
- **Medium**: on the screen, asks for a repair or a reason.
- **Strong**: may stop a change after the owner says so for this row.

Nearly all new rows are weak today. These stay weak for a known reason: all static values of size, shape, paths and types (findings 67, 69 and 71), rules of thumb on data that public projects lack, tests that only carry a declared tag, and answers of a reviewer.

**Declarations.** `harness/declared.toml` holds what only the project knows: layers, critical functions, services, limits, tables, test systems, exceptions. A change cannot loosen its own rules, also not with a new entry for one place beside a limit for all places. Without an entry the row says that nothing is declared.

The optional logging check counts calls to known logging libraries per thousand lines of code in each module. In TypeScript it counts the console methods `info`, `warn`, `error`, `debug` and `trace`. It skips ordinary console output such as `console.log`. A module with code and no log calls has a rate of zero. The check marks a rate only if it rose above the project's 95th percentile and at least 30 modules have code. A high rate alone does not mean there is a fault.

To count calls to a project's own logging function, add its definition to `harness/declared.toml`. Calls must resolve to that function in that file. Built-in logging names work without an entry.

```toml
[[log_wrapper]]
path = "src/events.py"
function = "record_event"
```

To ask about a particular call or type, put its qualified name in `harness/declared.toml`. The optional check follows imports and aliases. For example, a project that passes working directories explicitly might flag calls that read the current directory.

```toml
[[ban]]
path = "os.getcwd"
kind = "call"

[[ban]]
path = "std::path::PathBuf"
kind = "type"
```

Use the module path before any local rename. A ban already in the merge base still counts while the change that removes it is being checked. A new entry with no known target gets a separate finding. The check can miss indirect calls and inferred types. Keep language-specific linters for those cases.

The optional metric label check estimates how many combinations of labels a call could send. A fixed route such as `/items/{id}` has one value. A user ID or a raw request path can create an unbounded number. The check reports at least 101 possible combinations for such a source because the limit is 100. This says nothing about the number of users or requests seen so far.

The estimate multiplies the sizes of recognized label domains. It treats the usual HTTP methods as a set of nine. Custom methods, related labels and indirect assignments can make that estimate wrong. A source the check cannot classify stays unknown.

## 7. Adapters

An adapter brings facts from another program: a coverage report, a database, a browser. It is a step in `harness/gates.toml` with `parser = "facts"`, so it has the time limit and the cleaning of every step. A project can write one in any language.

The step names the adapter as its last argument, and in `reports` what an adapter reads. The runner has five adapters of its own. `test_reports`, `tool_reports`, `coverage` and `mutation` read reports, so their step needs `reports`. `harness verify mutants` needs no such step: it hands its `mutants.json` over itself. `overlay` runs the tests of the merge base on the new code and the new tests on the old code, so its step has none. It can run tests of Rust, Go and Python, not of TypeScript. No language pack has such a step yet: a project adds it, and without it these rows are not set up. `coverage` reads lcov (`.info`, `.lcov`) and the profile of Go (`.out`). Two steps of one tier cannot ask the same adapter, and such a step never reuses an old pass.

**A report counts only for the run that wrote it.** A file from before the run says nothing about this change, also when no source file is newer: a deleted or renamed file leaves no time behind. The one exception is a step whose pass was reused for the same input: its report counts again. The same holds for the report of the merge base. A SARIF report must also name a file that the tool read, in `artifacts` or in a result. The settings of the tool and a finding of an earlier run do not count. The word of the tool that it ran is no proof. A log can hold the runs of several tools, and each must show this for itself. A row with rules of its own asks only the runs that had one of them on. In a JUnit report each suite must list as many tests as it says it had. A suite without tests that says 0, or says no number at all, is a package without tests and no gap.

**Changes to public interfaces.** The scheduled profile compares declarations with the merge base. It checks which names disappeared and which signatures can no longer be called in the old way. An optional trailing argument in Python or TypeScript leaves old calls possible. A conventional breaking header such as `feat!:` or a final `BREAKING CHANGE:` trailer with an explanation announces a break for the change. Increasing a package’s major version covers that package alone. The profile lists these locations under `declared_breaks`. This is a weak estimate. The reader can miss inferred types, indirect exports and code generated by macros.

**Removed declarations.** The scheduled profile points to the old declaration when code, settings or a guide still name it, or when a test using it disappears too. A new function with the same body can explain a rename. Common names can hide a deletion. When a current JUnit report lists the same test and file, the test still counts. Without a report the check describes only the source. It cannot say whether the test failed or why the change removed it.

**Unused names and lost callers.** The scheduled profile separates new code that no entry point reaches from code that lost its last caller in the change. It treats mutually recursive functions as one group when a call disappears. The JSON profile lists helpers reached only by tests under `test_only` on `unused-code`. Registrations, dynamic calls and users in other packages can be hard to see. These estimates stay weak.

The source comparison works without installing tools. A project that already writes a report can list it in the `reports` of its `tool_reports` step. The profile puts a matching diagnosis in `also_reported_by`. A saved review still applies when the same finding is seen without that report. Each text report must contain complete lines for one supported diagnostic format. A tool that writes no lines gives no evidence of what it checked. Use SARIF for mixed diagnostics.

| Report ending | Supported output |
| --- | --- |
| `.vulture.txt` | Vulture unused names with a confidence percentage |
| `.tsc.txt` | TypeScript TS6133 from `tsc --pretty false` in English |
| `.deadcode.txt` | Go deadcode unreachable functions |
| `.apidiff.txt` | Go `apidiff -incompatible` listing changed or removed top-level names. Put the report in the directory of the Go package it describes. |
| `.sarif` | A single unused-name diagnosis at an unambiguous declaration, including Rust `dead_code` |

**Code outside of functions counts for coverage too.** Python and TypeScript run it when they load a file. A changed statement there that no report knows is unknown. No report tells what the CRAP score was at the merge base, so only a new function can be marked as worse.

**A killed run leaves its room.** The next run removes it when its lock is open and it is older than a day. A room without a lock file stays.

**One finding is old or new by its rule, its unit and its file**, not by its message: a message holds numbers that change. A renamed file keeps its findings. Without a report of the merge base each finding is shown with "not known if new".

1. The runner writes a request: a random ID, the tree, the merge bases, the changed lines, the rows, and the items that it knows, such as queries or changed functions.
2. The request holds a **probe** for each row: one folder with a planted fault and one with a look-alike, under random names.
3. The adapter answers with the same ID, a hash of the request, the items done and left out for each row, and the facts.
4. The runner judges. It never takes a verdict from an adapter.

| Situation | Result |
| --- | --- |
| No answer, a cut answer, another tree or an old request | all rows unknown |
| An item that is neither done nor left out | its row is unknown |
| An item left out | a gap: a row without a finding is unknown |
| The planted fault is not found, or the look-alike is reported | that row is unknown; other rows are judged by their own probe |
| Tool missing | "not measured", never a pass |
| Times | alternating pairs with the merge base, with an interval; counts of work come first |

An adapter works in its own folder with synthetic data and listens only on the local machine. The step stops its whole program group, also after a timeout, as for every step. It touches another address only when the merge base declares a test system. **No adapter starts a system in the local answer**; those run in CI or on schedule. Outside lists come only through the step `fetch-lists`, which runs when somebody names it.

## 8. What the user sees

- **Screen**: at most 8 lines of findings after a run in which no step failed: strong rows first, at most 3 lines per row, and one line with the number of the others and the file that has them all. Of the weak rows it gives only the number of findings; `profile.md` names them. A weak finding of an older check still has its line. A finding of an older check and of its row is shown once, and a row speaks only for files that it judges: not for one in a language that it does not read, nor for one that a tool wrote. The list holds only what is known to come from the change. A step that only reports keeps its row, with its name, its log and each finding that the list does not name, so also what an adapter found for a weak row. It keeps them also when it did not finish or did not read a file. Without the step `measures` the list has up to 10 lines, as in 0.4.0. After a failed step each failure has its own lines, and the list is left out.
- **`profile.md`**: at most 200 lines. First what got worse, with all findings of one function below its place, then what is not known, then one line for each area that says something, then what is not set up. The last table has the numbers: the rows whose value moved, and the findings that are only counted ([counted-rows](rulings/counted-rows.md)).
- **`profile.json`**: everything, with the trust sentence, the proof and the reasons for unknown.

**Two moments.** The step judges what the files and the history can answer. Rows on evidence of other steps, on the run itself and on sessions are judged after the last step, so the order in `gates.toml` does not matter.

The step `measures` only reports. An unread file never fails it, but the row says "1,204 of 1,207 files read". When no file could be read, its row names each with the reason. It is unknown, and fails the run, only when the engine has no answer or a file is missing without a reason: then the engine is broken. A link that the change left alone is not expected.

A row that the owner lets stop a change will move to a second step, `measure-gates`. It is not built, because the owner has named no row. For that step only gaps will count that can change the answer for this change.

**What nobody knows is named.** A finding of a medium or strong row that can be old stands after those that are new, with the words "not known if new". One more line names the first measure without an answer and the first file that was not read. A finding in a file that the change does not touch is never called worse, unless the row compares it with the merge base. A `harness/measures.toml` with a fault gets a line in each run, because its levels do not count then.

**Nothing new.** The summary of the step reads "rows: 20 found, 5 clear, 3 with nothing new, 2 unknown, 127 not built". `profile.json` has the outcome `none new` with each gap, and `profile.md` counts these rows in a column of their own.

**Mutation.** `harness verify mutants` writes `mutants.json` into the folder of the run, and the rows of the area are judged from it in the same run. The changed lines answer the two rows with a limit. The scheduled sample of 100 places answers the others, of which most give a value and no finding. Without the file they are unknown. Rulings: [mutants-on-request](rulings/mutants-on-request.md), [unnoticed-needs-all-tests](rulings/unnoticed-needs-all-tests.md), [same-value-edges-are-left-out](rulings/same-value-edges-are-left-out.md), [mutants-need-a-sandbox](rulings/mutants-need-a-sandbox.md), [few-kinds-of-mutants](rulings/few-kinds-of-mutants.md), [stryker-for-typescript](rulings/stryker-for-typescript.md).

**CI** prints the place of the profile too. Its status line gives for `measures` the number of findings that got worse.

**Marks.** `harness adapter mark` records for a finding whether it was useful, useless or wrong, and who said so. No skill calls it yet. After 20 marks of the owner or the reviewer a medium row with less than half useful lines falls back to weak. The author's marks never count. It takes a mark only for a finding that a run of this checkout reported, and only with a commit or tree that exists. Who said it is declared and not proven: anybody who can write the file can write `owner`.

### Average reach

Run `harness verify measures` to see how far imports lead. For each module, count
itself and every project module it can reach, directly or indirectly. Count each
target once, even when two paths meet or imports form a cycle. Divide the sum by
the number of modules. A Go package counts once. In the other languages a module
is a file.

For example, if A imports B and B imports C, the counts are 3, 2 and 1. The
average is 2. If C then imports A, every module reaches all three. The report
shows an increase of one module. A direct import from A to C alone would leave
the average unchanged.

This weak measure uses the static import graph. It can miss imports chosen at
run time. An unresolved import, an empty graph or a missing merge base leaves
the comparison open. A larger value can help explain why a small change affects
many files. It does not stop a change.

### Breaking import cycles

Run `harness verify measures` to see which imports you could change to
break all the cycles in the static graph. For example, if A calls B twenty
times, B calls C twenty times and C calls A once, start with the link from C
to A. Moving the shared part into a separate module may break that cycle.

The estimate counts call sites. It counts other uses of an item once per
function, with top-level code as one more user. A use in a function that
also calls the item contributes only the calls. Each link costs at least
the number of imports it represents. A Go package counts as one module.

The report names the links, gives their individual weights and compares
the total with each merge base. The first location is one of the proposed
imports. A greedy order can miss a cheaper solution. It does not show
whether removing an import would preserve behavior. The estimate stays
open if a target is missing or a doubtful reference can affect the cost.
No cycle means no suggestion.

### Which items can other modules use?

Run `harness verify measures` to see how much code is visible across module
boundaries. Consider each pair of distinct items in turn. The first can
refer to the second if they share a module or the second is public. For
example, two functions in A and one in B give six possible directions.
Making one of A's functions private leaves five if all others are public.

This estimate uses declared visibility and counts a Go package as one
module. It omits local items. In Python it uses a literal `__all__` list
or tuple when present and otherwise follows the underscore convention.
Computed exports can leave the estimate open. With fewer than two items
there is no share to report. An increase suggests reviewing the public
interface. Actual use can be much lower.

### Which folders depend more on outside code?

The same command counts both ends of each distinct directed import.
For each folder, divide the ends of internal links by all link ends
in the folder. If two folders each have one internal link, each starts
at 100%. A new import between them lowers both shares to two thirds.
A repeat of the same import changes neither share.

The report highlights drops in this share. It groups files by their
parent folder and Go packages by the parent of the package directory.
Folders without links have no share. Two project values give context.
TurboMQ adds the folder shares. Modularity Q takes the fraction of all
links that stay inside folders and subtracts the sum of squared fractions
of link ends in each folder. These values depend on the layout chosen
by the project and stay informational. Both comparisons need resolved
imports and a merge base.

### Which new imports lead to a less stable package?

Run `harness verify measures` to compare packages. Each source directory
counts as a package. Count imports between two packages once in each
direction and ignore imports within a package.

- Instability is the outgoing share of all incoming and outgoing links.
  A package used by two others that imports one has instability 1/3.
- Abstractness is the share of declared types that are interfaces,
  traits, protocols, direct Python ABC subclasses or abstract TypeScript
  classes. Local types, aliases and Rust implementation blocks are excluded.
- Distance is the absolute difference between abstractness and the
  incoming share. With one abstract type out of two in the example
  above, the distance is 1/6.

The hint points to a new import from a package with lower instability
to one with higher instability. It uses both shares after the change.
An existing link stays unmarked even if other imports change the shares.
Here stability describes dependencies. It cannot tell how often a
package changes or fails. Missing links or types leave their respective
shares and the distance undefined. The other share can still be shown.

### Which modules connect the rest of the project?

Run `harness verify measures` for three views of the same imports. A
module is a file or a Go package. Repeating an import adds no weight.

- PageRank follows the direction of imports. Start with equal shares,
  follow imports with probability 0.85 and redistribute the rest evenly.
  A module without imports redistributes its whole share. Run 50 rounds.
- Betweenness measures the share of shortest paths that go through
  the module. Equally short alternatives split credit. Divide by the
  number of ordered pairs of other modules, including disconnected
  pairs. Fewer than three modules leave this value open.
- Core number is the largest k for which the module remains after
  repeatedly removing modules with fewer than k neighbors. It ignores
  direction. Two modules importing each other count as one pair.

The report compares each quantity with its own 95th percentile across
at least 30 modules. It marks a value above that point only when it has
grown. These marks suggest where to start reading a change.

Through 5,000 modules the runner checks paths from every starting
module. Above that size it estimates betweenness from 128 distinct
starting modules chosen with seed 20270101. The report identifies the
estimate. Exhausting the work allowance leaves the calculation open.

### Which modules change together?

Run `harness verify measures` to see which direct dependencies repeatedly
change in the same commit. The runner looks back one year from the latest
commit. Each module gets one edit per commit, even if several files in a
Go package change. It follows recorded renames. A move without a text
change adds no edit.

An import counts when both modules changed together in at least three
commits. A user imports the module. A dependency is something the module
imports. The report shows two counts for each module.

- Unstable interface counts these users. Review starts at eleven.
- Crossing takes the smaller of the user and dependency counts. Review
  starts at five on both sides.

Each count also has to exceed its own 95th percentile in a project of
at least 30 modules for a default mark. A smaller project still gets
the counts. Fewer than 50 non-merge commits, incomplete history or
unresolved imports leave the answer open. The counts describe the
current project. A joint edit can be incidental, and the counts alone
cannot show that a change made the situation worse.

### How independently can parts change?

`harness verify measures` estimates two values from zero to one. Higher
values suggest less coupling. Each uses the current import graph. A Go
package counts once. The other languages count one module per source file.
A missing import target leaves both estimates open.

Modules that can reach one another form a group. A group with no outside
dependencies sits at depth zero. Other groups sit one level deeper than
their deepest dependency. The two estimates count links differently.

- Decoupling Level counts distinct modules in deeper layers that depend
  directly on a group. At the deepest layer it uses only the size penalty.
- M-score counts individual links between layers. It also accounts for
  links inside groups of five or more and for large groups at every depth.
  See [equations 1 through 7](https://par.nsf.gov/servlets/purl/10590179).

Both weight each group by its share of the project. These layers are an
approximation. Compare results from the same runner. Each value shows
its change from the mean of its last 20 saved readings when available.
Neither sets a warning or stops a change.

### Which parts of the structure changed?

The Structure table in `harness verify measures` points to four results.
Each keeps its own level and its original values in `profile.json`.

- New cycles counts new groups that depend on each other at load time.
- New hubs counts modules whose outgoing dependencies grew beyond the
  project's usual range. A small project may have too few modules to tell.
- Less stable dependencies counts new links from a more stable package
  to a less stable one.
- Files with size changes counts files whose lines of code changed.
  A larger file by itself says nothing about its dependencies.

The table gives no second warning. A missing source is labelled missing.
An unresolved import or a missing merge base leaves the overall answer
open. When a package has no meaningful ratio, known observations stay
visible and the profile identifies the incomplete reading.

### Do the methods use the same fields?

`harness verify measures` reports two estimates for each record or class.
Repeated use of a field in one method counts once. The reader follows
direct uses through `self`, `this` or the Go receiver. Getters and indirect
calls can hide shared state. Methods are matched in the declaring file,
or in the same package directory for Go.

- LCOM1 counts method pairs that share no fields, subtracts the number
  that share a field and stops at zero. A data record with no methods
  has zero pairs. A mark requires both growth and a value above the
  project's 95th percentile, with at least 30 types.
- Henderson-Sellers LCOM compares the average number of methods per
  field with the total number of methods. It needs two methods and at
  least one field. A value above one gets a mark only when a seemingly
  private field has no visible use. Other code may read public fields.

An unrecognized receiver field leaves both answers open for that type.
The Henderson-Sellers measure, TCC, LCC and relational cohesion describe
the current project. A value outside its usual range does not tell you
whether this change made it worse.

### Which public methods are connected?

On request, the runner compares every pair of public methods. A method
also gets credit for fields used by nonpublic helpers it calls on the
same type. TCC shows how many pairs share a field. LCC also includes
pairs connected through other public methods. If A shares one field
with B and B shares a different field with C, TCC counts two pairs and
LCC counts all three. Both show the fraction and percentage. Neither
is defined for a type without fields or with fewer than two public methods.

The response count (RFC) includes the type's own methods and distinct
targets they call directly. Two calls to the same function add one. A
call to another method already counted on the type adds nothing. Calls
inside an outside function stay outside the count. The runner compares
this number with the earlier type and the project's usual range.
If it cannot identify a call target, the affected answers stay open.

### Which types depend on each other?

On request, the runner follows written types, imports and direct calls.
It can miss links that require type inference. It leaves unresolved links
open. A type's references to itself do not count as links to other types.

- Relational cohesion counts distinct links within a source directory,
  adds one and divides by the number of types there. A link from A to B
  and a link back count separately. A directory with one type shows one
  without a warning. With no types the value is undefined.
- Coupling between objects (CBO) counts the different types that a type
  names or that name it. Two types that name each other each gain one
  neighbor, even if they refer to one another many times.
- Message passing coupling (MPC) counts call sites outside the type.
  Data abstraction coupling (DAC) counts fields whose written types
  include another project type. Two calls to the same function count
  twice. A field holding a collection of several types counts once.
  Each count has its own comparison with the earlier code and its own
  range across the project.

### Did a file or type split into separate groups?

The connected parts check (LCOM4) in `harness verify measures` counts
groups of methods in a type and groups of top-level items in a file.
A call or a reference joins two items. Methods can also share a field.
Constructors do not join methods by initializing their fields.

Each group must cover at least 30 lines across its declarations.
The runner marks a split when there are at least two such groups and
every earlier version had fewer. A doubtful link that could join groups
leaves the count open. A callback can hide a connection, so check the
code before deciding whether to split it.

### How does class inheritance change?

For Python and TypeScript, the inheritance checks in
`harness verify measures` answer three questions.

- Depth (DIT) counts steps on the longest path to a root class, starting
  at zero. A missing parent, an external base or a cycle leaves the depth
  unknown for that branch.
- Children (NOC) counts direct subclasses in the project. Grandchildren
  count only for their own parents. Implementing a TypeScript interface
  adds no class parent. Depth and child count each have their own range.
- An override that becomes empty or only throws raises a question when
  the inherited method had an implementation. An abstract declaration
  or a parent that already throws provides no such evidence. A subclass
  may deliberately reject an operation, so the question needs review.

The runner follows names through imports. When several parents supply a
method and the target is uncertain, it leaves the comparison open.

### How does the class design change across a project?

For Python and TypeScript, `harness verify measures` shows six
[MOOD factors](https://zenodo.org/record/1217073/files/1995_5ICSQ_Abreu_et_al.pdf#page=2).

- MHF and AHF measure how often a method or field is hidden from another
  class. Each declaration is compared with every other class.
- MIF and AIF give the share of available methods and fields that came from
  an ancestor. A replacement in the child counts as a declaration.
- PF compares overrides with the opportunities to replace an inherited method.
- CF compares directed links between unrelated classes with all such possible
  links. A parent and its descendants contribute in neither direction.

The [visibility rule](https://citeseerx.ist.psu.edu/document?doi=da237454ab871bb46aa4a38f0bc8649b71874803&repid=rep1&type=pdf#page=3)
counts protected members as visible to descendants. The runner uses Python's leading
underscore convention and treats double leading underscores that trigger
name mangling as private. It excludes constructors and static methods from
the instance method counts. Unknown parents leave inheritance comparisons
open. When there is no opportunity to override, PF is undefined.

The six [QMOOD attributes](https://doi.org/10.1109/32.979986) each use
their own [published weights](https://www.inf.ufpr.br/gres/papersW/IST.pdf#page=25).
The explanation shows each weight and both inputs. Divide each current
property by its value at the same merge base before applying the weight.
An absent or zero divisor leaves the affected attribute unknown.
Each merge base has its own comparison.

The project properties count classes, roots with children and distinct
ancestors. Class averages cover hidden fields, fields typed as other project
classes, neighbors linked by a type declaration, parameter cohesion,
inherited methods, public methods, all declared methods and methods that
are abstract or overridden. For ratios, only classes with a denominator
contribute. Parameter cohesion follows
[SQMetrics, equation 7](https://ruomoplus.lib.uom.gr/bitstream/8000/1843/1/knowledge-03-00036-v2.pdf#page=14).
Inferred types and dynamic calls can hide links.

Each figure can show a change from its own last 20 exact readings.
There is no combined grade or automatic warning.

### Who uses the fields of a type?

The optional field checks follow the receiver, typed parameters and
written field types. A shared spelling alone does not establish a match.
The runner asks two [questions about responsibilities](https://citeseerx.ist.psu.edu/document?doi=5b9f1e1c092a9683a767f86a1169a08e8e3e6a09&repid=rep1&type=pdf#page=5)
when the combination first appears.

- A method uses more than five distinct fields from at most five other
  types. Fewer than one third of the fields it uses belong to its own type.
  An adapter can do this deliberately.
- A type uses more than five distinct fields on other types, its method
  complexities sum to at least 47, and fewer than one third of its
  public method pairs share a field.

When a type gains a field or variant, the runner also asks about functions
using at least four fifths of the old members and missing the new one.
There must be at least three old members at each merge base. A narrow
projection can be deliberate. An existing `[[allow]]` entry in
`harness/declared.toml` can explain one omission.

```toml
[[allow]]
row = "forgotten-sibling-field"
place = "report.py:summary:Invoice.currency"
reason = "The summary counts invoices without displaying amounts."
```

Use the project path, the function or `Type.method`, and the member.
The reason must be nonempty and unexpired at every merge base.

### Which combinations does a new type allow?

The optional `impossible-states` check compares the combinations allowed
by a new record with the distinct ones constructed in project code.
It counts both values of a Boolean, the alternatives of a known enum
and presence or absence for an option. It counts a repeated combination
once, even when the fields appear in another order.

The question appears when the record allows at least four times as
many combinations as the runner saw. For example, two of eight leave
two bits unused. Three of eight fall below the limit.

The reader looks for Rust and Go record literals, Python calls and
TypeScript assignments with an explicit type. A computed field, an
omitted value, an unbounded field or no visible construction leaves
the answer open. Factories, later assignments and users outside the
project can add combinations the reader misses. An unseen combination
may be valid.

### Does every input have one answer?

The optional `decision-table-complete` check reads `[[table]]` entries
in `harness/declared.toml`. As with other declarations, a table at a merge
base takes precedence over changes to the same name.

```toml
[[table]]
name = "delivery"
columns = { local = [true, false], express = [true, false] }
rows = [
  { local = true, express = "*", then = "courier" },
  { local = false, express = true, then = "air" }
]
```

No rule covers `local=false, express=false`. A third rule with both
conditions set to `false` closes the gap. If it used `"*"` for
`express` instead, it would overlap the second rule.

Give each condition a list of distinct Booleans, integers or strings of
one kind. Write every condition and a `then` value in each rule.
`"*"` matches any value in a column. The runner reports one overlapping
pair and one verified missing input when both exist. It leaves unsupported
or oversized tables open. It cannot tell whether an answer is correct.

### Can a queue catch up?

The optional `queue-drain-time` check compares the backlog with the
processing capacity left after serving new arrivals. This example in
`harness/declared.toml` has 60,000 waiting items and spare capacity of
100 items per second. It meets its target exactly.

```toml
[[queue]]
name = "mail"
version = 1
source = "capacity example"
workers = 4
per_worker_per_second = 100
active_fraction = 0.5
arrivals_per_second = 100
outage_seconds = 600
recovery_seconds = 600
```

Give either `backlog` in items or `outage_seconds` with no processing.
Use nonnegative whole numbers for rates, times and counts. Use a
fraction between zero and one for the share of time each worker is
active. A positive backlog never drains if arrivals meet or exceed
capacity. An empty queue needs zero seconds. These are estimates under
constant rates. The runner does not measure live traffic.

### Must a read and a write share a replica?

The optional `quorum-overlap` check counts the fewest replicas shared by
any read and write under a fixed membership. In this example each needs
two of the same three replicas, so they share at least one.

```toml
[[quorum]]
name = "stock"
version = 1
source = "fixed membership example"
replicas = 3
read = 2
write = 2
membership = "current"
read_membership = "current"
write_membership = "current"
fresh_reads = true
```

Use the identifiers of the current, read and write configurations.
A mismatch or an impossible size leaves the answer open. The runner
flags zero overlap only if the design promises fresh reads. Overlap
alone cannot prove freshness.

For both models, give each entry a distinct name and describe the source
of its assumptions. The runner uses the new inputs and keeps an earlier
promise for the same name if the change relaxes it. Removing an entry
leaves the earlier model in effect for the change.

### How much of the declared privacy budget has been used?

The optional `privacy-loss` check adds the recorded epsilon and delta
costs of every release separately. In this example the two releases
use exactly the epsilon budget and half the delta budget.

```toml
[[privacy]]
version = 1
name = "survey"
source = "synthetic example"
accounting = "additive"
release_count = 2
epsilon_budget = "0.3"
delta_budget = "0.000004"

[[privacy.release]]
number = 1
id = "one"
epsilon = "0.1"
delta = "0.000001"

[[privacy.release]]
number = 2
id = "two"
epsilon = "0.2"
delta = "0.000001"
```

Keep all releases for the same population together. Use separate
entries only for populations known to be disjoint. Give each release a
unique label and number releases in order from one. Use public labels
and aggregate amounts only. Never include personal records.

Write nonnegative decimal amounts in quotes, with up to 18 fractional
places. Each delta cost and budget must be less than one. The runner
checks the exact totals before rounding for display. It keeps stricter
limits from earlier versions and checks that every earlier history
is still present and unchanged at the start of the current one.
Missing releases, unsupported accounting rules, overflow and missing
comparison history leave the answer open.

The runner cannot tell whether a release was omitted from both the
count and the list, whether the populations overlap or whether a
mechanism delivers its stated privacy guarantee.

### Which option combinations did the tests exercise?

In `harness/declared.toml`, list the available values for each option
and the full configurations that completed a test. Give each suite
a distinct name. Use public option labels only.

```toml
[[combinations]]
name = "export"
source = "completed suite report"
version = 1
strength = 2
options = { format = ["csv", "text"], layout = ["wide", "narrow"] }
exclude = [{ format = "text", layout = "wide" }]
completed = [
  { format = "csv", layout = "wide" },
  { format = "text", layout = "narrow" }
]
```

The optional `t-way-coverage` check reports two of three pairs here.
It names the missing narrow CSV test. A tuple counts as possible only
if it occurs in a full configuration that survives every exclusion.
Repeating a test earns no extra credit. The default strength is two and
the target is every pair. For strength one or three the runner compares
coverage with earlier results of the same strength where available.

The optional `option-pair-coverage` check counts just pairs involving
an option added or changed since a merge base. A different set of
values counts as a change. Reordering the same values does not.
Removed options have no remaining pairs.

If the suite comes from a workflow, give its project-relative
`workflow` path and `job` name in the same declaration. The runner
checks each completed configuration against the named job's literal
matrix axes, exclusions and complete inclusions. Listing a configuration
in the workflow alone earns no credit. Unsupported expressions,
contradictory inputs and searches exceeding the work limit leave the
answer open. The runner relies on the project to report completed tests.

### Which quality areas have no enabled check?

The optional `iso-25010-cover` check lists gaps in the nine areas of the
[ISO/IEC 25010:2023 product quality model](https://www.iso.org/standard/78176.html).
The classification is ours. It describes which checks the project has enabled.
It cannot show whether a check ran successfully, whether the product is safe,
or whether it meets the standard.

Each implemented check counts once, including checks that need an external
report. Plans, disabled checks and the model check itself never count.
For example, color contrast counts toward interaction capability and the size
of shipped scripts counts toward performance efficiency. A planned check for
flashing content cannot fill a gap in safety.

A project can explain why an area does not apply in `harness/declared.toml`.
Use the name shown in the report. The same exception with a nonempty reason
must already exist at every merge base. An optional `until` date includes its
last day in UTC.

```toml
[[allow]]
row = "iso-25010-cover"
place = "Safety"
reason = "Offline text conversion with no control over physical equipment"
```

## 9. Speed budget

8 threads, 35 MB of source per million lines, 20 changed files, files in memory. Milliseconds, all [E].

| Stage | 10,000 lines | 100,000 | 1 million | 5 million |
| --- | --- | --- | --- | --- |
| Git: base, list, change, old versions | 50 | 55 | 100 | 260 |
| Read, tokens, tree, record | 5 | 15 | 140 | 650 |
| Names, imports, calls, copies | 3 | 13 | 95 | 470 |
| Flow of changed and sampled functions | 3 | 10 | 40 | 40 |
| Commits from the store | 10 | 20 | 60 | 65 |
| Units, `judge`, files | 5 | 10 | 40 | 150 |
| Second question to Git | 25 | 30 | 50 | 120 |
| **Sum** | **101** | **153** | **525** | **1,755** |
| **Limit** | **200** | **300** | **1,200** | **4,000** |

- The first scheduled run of a project also reads up to 5,000 commits, 1 to 4.5 s. A scheduled run in CI does that each time. The default run does not.
- **What the records of runs and the row `fix-without-test` add to the default run** [M]: 6 to 12 ms in the median of 40 pairs, old and new program in turn, on this repository with 380 to 430 ms per run. The Git tree of the files is asked for beside the steps, and the row takes the answer that the end of the run needs anyway.
- **Joins and flow of the built engine** [M], 8 threads, median of 3 runs on a machine with other work, in milliseconds. A step costs the same work with any number of threads.

  | Project | Manifests and settings | Imports | Uses | Calls | Copies | 2,000 functions |
  | --- | --- | --- | --- | --- | --- | --- |
  | 62 MB of Rust | 12 | 11 | 72 | 27 | 17 | 7 |
  | 200 MB of Go | 12 | 20 | 68 | 44 | 61 | 8 |
  | 159 MB of Python | 10 | 48 | 99 | 38 | 43 | 6 |
  | 260 MB of TypeScript | 41 | 25 | 102 | 79 | 78 | 5 |

  Manifests and settings had no row in the budget. They stay cheap because only the kinds that imports need are read; documents of the Go project take 87 ms more when a row needs them. The names of Rust take twice the time of a search that does not follow `use a::*` to its end.
- Memory limit: 128 MiB, the reading budget of 256 MiB, and 5 times the size of the source.
- **First run of the built engine** [M], one run per project, 8 threads, from the list to the import graph, without a change, history, copies or flow: 200 MB of Go in 1.5 s with 519 MiB, 159 MB of Python in 1.6 s with 545 MiB, 260 MB of TypeScript in 1.7 s with 673 MiB.
- **The step `measures`** [M], median of 3 runs with 12 processors, one changed file: 2.6 s for 32,132 files of Go, 2.5 s for 32,003 of Python and 2.8 s for 21,768 of TypeScript. Opening files takes the largest part. A branch that changes much takes longer to judge than a larger project with one changed file, because the search for copies reads each changed file and its partners again.
- Eight dense files of up to 8 MiB stay inside the memory limit [M]: 97 to 565 MiB for seven kinds of text, with limits from 460 to 703 MiB. Five of the seven kinds are refused as too large. No file of 16 public projects is, but for one above 8 MiB. No automatic test measures the memory yet; one holds the limit of the record.
- **The speed test counts work, not time**: bytes visited, tree steps, comparisons and starts of Git. Twice the input may cost at most 2.2 times the work. The inputs include the nested templates that took the prototype 22 s. It only reports and stops nobody, because it missed planted slow spots twice (X9). Start it by hand in `runner/`: `cargo test --locked --offline --test engine_work -- --ignored`. No run compares times yet. A scheduled one is planned: old and new program in turn, only reported.

## 10. How it is proven right

- **A second opinion without shared code**: the real parsers of the four languages, the compilers' own indexes, `git log`, and slow versions of each measure that another author writes from the definition.
- **Brute force** on small random graphs, texts and functions.
- **Damaged input**: removing, cutting or changing any input never turns found or unknown into clear. Making the base harder to read never makes a finding new. In a row that weighs, damage may turn found into unknown or "nothing new", and never into clear.
- **Damaged store**: each byte of a table flipped, writers killed at each step, two versions of the runner in turn, a kind emptied during a merge.
- **Lying adapters**: ten ways to give a wrong answer, all of them unknown.
- **Planted fault and look-alike** for each row and each language that it names. A test runner refuses a row whose fault or limit was never reached.

## 11. Waves

Each package owns its files alone and waits for no other package of its wave. A last package joins the wave, runs its experiments and gets one review. The owner can stop after each wave without loss.

| Wave | Content | Packages | Rows |
| --- | --- | --- | --- |
| 0 | the types that all others use; the real parsers as second readers | 2 | 0 |
| 1 | **the engine and the store alone**: source and Git, one reader per language, records, store, history, imports | 9 | 0 |
| 2 | links, flow, copies, file formats, unknown in a run, profile, declarations, marks, fixture runner, adapter core | 11 | 20 |
| 3 | size and shape, marks in code, graph, dependencies, copies, history, words, tests, coverage, old against new tests | 7 | 115 planned, 38 of all waves dropped |
| 4 | names, cases, calls, paths, data flow, types, declared tables, settings, mutation, records of people | 8 | 99 |
| 5 | schema, contracts, services, security, setup files, outside lists, builds, tagged tests, reviewer questions | 10 | 79 |
| 6 | counted copy, fuzzing, proofs, runtime checkers, benchmarks, service rig, database rig | 5 | 78 |
| 7 | browser, data, operations | 3 | 36 |

- Wave 1 changed nothing in `harness verify`.
- Before each package, one page compares its rows with free tools (experiment X5). **This was skipped for the units of waves 2 and 3**, so nobody knows which of their rows only repeat a free tool. The owner decides whether it runs afterwards (OQ-016). Own code is written only for a row without a tool, for the comparison with the merge base, or where the tool is too slow.
- After wave 3 a trial asks whether the profile helps an agent. If it does not, the owner is asked before wave 5 starts.
- The runner is released before packs and projects use the new names, because an older runner refuses them.

The estimate was 57,000 lines without tests for all waves, 30,000 of them for waves 0 to 3. Waves 0 to 3 took about 66,000 lines, without comments and tests [M]. So the estimate for the rest is too low as well.

## 12. What cannot be measured honestly

| Reason | Measures |
| --- | --- |
| No tool gives the input for our languages | state coverage of assertions, checked coverage, object-code branch coverage, boundary distance, explored share of the input space, worst-case time |
| Needs people or data that no project has | functional size, learned readability, fit of team and code, system usability scale, toil, carbon intensity, task time horizon |
| Not a property of a project, or a total made of guesses | CWE Top 25 score, Ansible metrics, COCOMO, CMMI, the ISO/IEC 25023 set, technical debt ratio |

The profile lists them with the reason.

## 13. Risks

- **The rows can be right and still useless.** Findings 67, 71 and 77 point that way. The value lies in the few exact comparisons with the merge base.
- The runner has nearly three times the code of version 0.4.0: about 101,000 lines after 36,000 [M]. Each wave can be the last one.
- Our readers must follow new syntax. `tools/engine-oracle` compares them with the real parsers, by hand and not in a scheduled run yet, and an unknown form is a gap, not a wrong number.
- Names without compiler types stay doubtful in Python and TypeScript.
- Authors, judges and second versions are models with related errors. Real parsers and compilers decide wherever they exist.
