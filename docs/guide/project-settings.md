# Every key of harness/project.toml

`harness init` writes only the values a project sets. The runner uses the defaults below for each key left out.
To change one, add its table and key to `harness/project.toml`. An unknown key is an error.
A key of an older version that nothing reads any more still loads, and `harness doctor` names it.
CI and `harness sync` read some keys from the default branch: see [How agents work](README.md#4-how-agents-work-in-the-project).

The block shows each default. A key in a comment has none, and the comment gives an example.
`harness init` also writes keys that a pack sets: `[commits] code_globs`, `[docs] path_extensions`,
`[scope]`, `[harness]`, `[doctor]`, `[ci] setup`, `[ci] rust_components` and `[[test_list]]`.

```toml
# version = 1

[project]
name = "example"                     # shown in AGENTS.md, README.md and reports
description = ""
runner = "harness"                   # the command agents type
# runner_version = "0.15.0"           # another version gives one warning
packs = []                           # merged by `harness init` and `harness upgrade`
license = ""                         # LIC-01, such as "MIT OR Apache-2.0"

[owner]
name = "the owner"
login = "owner-login"                # CODEOWNERS names it for every protected path
contact = "private vulnerability reporting on the forge"  # SECURITY.md (SEC-13)
bot_login = ""                       # GIT-15: the account agents push as; empty = the owner's

[workspace]
layout = "repo"                      # "folder" | "repo" | "monorepo" | "multi-repo"
# vcs = "git"                        # "git" | "none"; left out: git inside a Git checkout
# default_branch = "main"            # left out: main
workon_setup = []                    # a program and its arguments, run by `harness workon` in each new worktree

# One row per unit of a monorepo. `path` is a folder, a file glob with `**` (one unit) or a folder
# glob such as "services/*" (one unit per folder).
# [[unit]]
# name = "api"
# path = "services/api"
# packs = ["rust"]

[forge]
kind = "github"                      # "github" | "none"
codeowners = [".github/CODEOWNERS", "CODEOWNERS", "docs/CODEOWNERS"]  # `sync` writes the first; `init` puts an existing file there
ci_runner = ["ubuntu-latest"]        # runs-on labels
# required_runner = ["ubuntu-latest"]  # labels of the job that collects `[[ci.jobs]]`
required_job = "required"            # the one CI job the branch ruleset requires

[paths]
# scratch = ".harness/out"           # a folder in the project; left out: `target` beside a root Cargo.toml, else `.harness/out`

[docs]
agent_files = ["**/AGENTS.md", "CLAUDE.md", ".agents/skills/**/*.md", ".claude/rules/**/*.md"]
link_scope = ["docs/*.md", "docs/standards/**/*.md", "docs/runbooks/**/*.md", "docs/product/**/*.md", "docs/architecture/**/*.md", "docs/decisions/**/*.md", "docs/plans/**/*.md"]
path_extensions = [".md", ".toml", ".rs", ".json", ".yml", ".yaml", ".sh"]
research_recheck_months = 6          # RES-02, QM-98
dependency_cooldown_days = 7         # SEC-06, RES-06, QM-63

[agents]
tools = ["claude", "codex"]
root_map = "AGENTS.md"
claude_file = "CLAUDE.md"
claude_import = "@AGENTS.md"         # first line of CLAUDE.md
# agent_files = ["**/AGENTS.md"]     # replaces `[docs] agent_files`
max_lines = 0                        # limit of AGENTS.md and CLAUDE.md in lines; 0: none
max_safety_lines = 0                 # limit of the Safety section
max_nested_lines = 0                 # limit of a nested AGENTS.md
own_deny = []                        # the project's own deny rules for Claude Code, added to the policy's
own_ask = []                         # its own ask rules, added in the same way
sections = []                        # such as { name = "Safety", required = true }: the map must have it

[commits]
max_header = 72                      # GIT-01, QM-91
types = ["feat", "fix", "chore", "docs", "refactor", "test", "perf", "ci", "build", "style", "revert"]
scopes = []                          # a note for agents; nothing reads it
checked_trailers = ["Test-change", "Fails-first", "Large-change", "Api-change", "No-test", "Urgent", "Design"]
test_change_trailer = "Test-change"
trailer_min_words = 8
trailer_blocklist = ["cleanup", "fix", "update", "tidy"]
non_code_types = ["docs", "chore"]   # GIT-04: these never touch code_globs
code_globs = ["crates/*/src/**"]
design_folders = ["docs/plans/", "docs/decisions/"]
# COMPAT-01 surface IDs that an Api-change trailer may name
api_surfaces = ["cli", "envelope", "exit-codes", "error-codes", "config", "state", "api", "mcp", "sdk", "crates", "targets", "telemetry"]
harness_change_trailer = "Harness-change"
harness_change_globs = []            # a commit that changes one of these paths needs that trailer

[git]
hooks_path = ".githooks"             # `doctor` warns when git runs hooks from this tracked folder

[scope]
# Files that mark every unit as changed
build_inputs = ["Cargo.lock", "Cargo.toml", "rust-toolchain.toml", ".cargo/**", "clippy.toml", ".clippy.toml"]
# Files that mark only `harness_packages`
harness_inputs = ["harness/**", "docs/standards/harness.md", ".claude/settings.json", ".claude/skills", ".claude/agents", ".codex/**", ".github/**", ".githooks/**"]
harness_packages = ["xtask"]

# R-385: copied code in a change. The merge base's copy of this table decides. To keep one copy,
# add the trailer `Duplicate-code: <file> <why>` to a commit. It keeps every copy in that file.
[duplicates]
min_tokens = 60                      # a copy is a finding from both limits on
min_lines = 5
skip = []                            # globs of files that are not compared

[harness]
crate = "xtask"                      # the harness crate of the project; `init` writes "" for none
crate_dir = "xtask"
binary = ""                          # empty: the crate name
template_repo = ""                   # the Git URL CI installs the runner from
runner_rev = ""                      # the full commit ID CI installs; empty: the tag of runner_version

[repo]
# packages = "cargo"                 # "cargo" | "globs" | "none"; left out: found from the files
# package_arg = ["-p", "{name}"]     # how `{packages}` names one package
# run_limit_s = 3600                 # the time limit of a run; after it, the result names what did not run
env_passthrough = []                 # variables a step keeps from the parent environment
one_run_per_step = false             # one run for all changed units instead of one per unit

[doctor]
probes = [["rustc", "--version"]]    # `doctor` prints the first line of each

# See docs/guide/ci-tools.md for the runner binary, the caches and the extra jobs.
[ci]
rust_toolchain = "1.100.0"
rust_components = ["rustfmt", "clippy"]
install_harness = ""                 # a shell line that installs the runner another way
runner_fingerprint = ""
runner_archive = ""
require_runner_binary = false
rust_on_runner_miss = false
gh_version = "2.105.0"
setup = []                           # one `run:` step each, before the tools
setup_fast = []                      # more lines after `setup`, not in the scheduled job
setup_full = []
schedule = []                        # such as ["17 3 * * *"]: a scheduled workflow, off by default
cache_paths = []
cache_key_files = []
cache_when_changed = []
one_pr_changes = false               # a branch may change the CI setup and the workflow together
# rerun_on_review = true             # by default a review starts CI only where an approval can pass a check
# [[ci.jobs]]
# id = "slow-tests"
# steps = ["test-slow"]
# shards = 1

# [[test_list]]                      # `test-lists` compares the names at the head and the merge base
# unit = "app"
# path = "."
# argv = ["pytest", "--collect-only", "-q"]
# pattern = '^(?P<name>\S+::\S+)$'
```

## What a change made worse

After a pass, a plain `harness verify` lists what the change made worse. It never changes the result. To change a row, write it in `harness/measures.toml`:

```toml
"fix without a test"  = { level = "medium", over = 0 }   # medium: repair it or give the reason
"new dependency"      = { level = "medium", over = 0 }
"blanket suppression" = { level = "medium", over = 0 }
"new type escape"     = { level = "weak", over = 0 }     # weak: shown only
"new copy"            = { level = "weak", over = 0 }
"changed lines"       = { level = "weak", over = 400 }   # named only above this number
"escape in a test"    = { level = "off", over = 0 }      # off: not shown
```

These are the defaults. Only the copy at the merge base counts, so a change cannot loosen its own rows.

The name of a measure of the step `measures` works too: `row` in `profile.json`, such as `function-length`. It takes `level`, `run` and, for a measure with a number, `limit`. A level can only go down. The lengths of the files for agents are set below `[agents]` in `harness/project.toml`. The step `measures` never fails a run because of what it finds or cannot read.

Nearly all new measures are weak today, because none has passed its trial yet. The end of a run does not count them. `profile.md` in the run folder names their findings and their places, as far as 200 lines hold them. `profile.json` has every measure with its value, or says why there is none.

Measures of size and shape, such as `function-length`, are only counted: they stand in the last table of `profile.md` and are never called worse. To be told about one, give it your own limit in `harness/measures.toml`. This one names a function that grew, has more than 80 lines and is among the longest 5 % of the project:

```toml
["function-length"]
limit = { kind = "percentile", bad = "above", at = 95, least = 80, over = 50, grown = true }
```

## Compare libraries that do the same job

Run `harness verify measures` to group external imports by language and
purpose. If one library accounted for at least 80% of a job's imports in each merge
base, a new library for that job raises a review question. A first
choice, a local module or a new name for an existing import does not.
The runner counts import sites, so calling the same client many times
does not give it more weight. Type-only imports do not count.

The built-in list covers HTTP, JSON, time, logging, errors, tests and
settings. Libraries in one group may be useful together. The question
is a reason to check the choice, never a reason to stop the change.

After installing a runner that understands this setting, you can add
an external package in `harness/declared.toml`.

```toml
[[library]]
language = "python"
package = "another_client"
job = "http"
```

Use `rust`, `python`, `typescript` or `go`. Give the imported crate or
top-level Python module, the npm package including its scope, or the
full Go import path. Each additional package needs a unique entry in
its language. It counts from the next change once every merge base
shares that entry. It cannot replace a built-in mapping.

In `profile.json`, `library_choices` shows counts and the effective
number of choices for each job now and at each merge base. A single
library gives 1. Two equally common libraries give 2. A rare second
library gives a number closer to 1. No imports means no value. An
unresolved import or an uncertain link leaves the comparison open.

## Check for unfinished changes

Run `harness verify measures` to check a change for missed updates. This runs the measures once. It creates no job. It leaves out the online link check and mutation tests. The default `harness verify` does not run these extra checks.

Open the latest run in `.artifacts/verify/`. Start with `profile.md` for locations. Use `profile.json` for the full list and the reasons some answers are missing. A pass means the step ran. Findings here are advice and cannot fail the run. Six checks earned a place in the summary on [planted examples](../research/unfinished-changes.md). Check a reported path against generated pages and a missing setting against framework defaults. Both checks gave false alarms on real changes.

- When you rename a function, check for old names in guides and calls that still use the old interface.
- When you extend a type, check whether a default branch hides a missing case.
- When you change a call, check for switched arguments and errors that now give the same answer.
- When you change a setting, check for missing readers, differences between examples and changes to published errors.

The checks compare the change with its merge base. A tool report, project declaration or readable history may be needed. For example, after you undo every edit the runner may have no changed code to inspect. An unknown answer gives no assurance that the code is clear.

### Describe a project rule

Add only the entries you need to `harness/declared.toml`. Install the new runner on every machine that reads this file before adding new fields. Older runners can reject the declarations.

```toml
[[ban]]
kind = "call"
path = "os.getcwd"

[[environment]]
name = "stage"
file = "stage.example.toml"

[[environment]]
name = "live"
file = "live.example.toml"

[[partner]]
kind = "topic"
name = "order.paid"
side = "read"

[[log_wrapper]]
path = "project/log.py"
function = "note"

[error_codes]
pattern = "E[0-9]{3}"
file = "codes.toml"
```

- `ban` names a qualified call or type. Use `kind = "type"` for a type. The check follows simple imports. Keep your language linter for inferred types and dynamic calls.
- `environment` points to a public example for each environment. Use separate files with names such as `stage.example.toml` and `live.example.toml`. The check compares keys and types. It ignores differences in values. Keep live settings and secrets out of the examples.
- `partner` records an external reader or writer. Here another system reads the topic. Use `side = "write"` if it supplies the name. The declaration must already be present at every merge base to count.
- `log_wrapper` identifies a project function that writes log messages.
- `error_codes` matches whole identifiers and points to a flat TOML table of published messages. The check can find a removed code or a changed message. It cannot tell whether a message still means the same thing.

For this example, put the public messages in `codes.toml`.

```toml
E009 = "Missing argument"
E042 = "Unknown item"
```

With these declarations in place, a change that calls `os.getcwd()`, replaces a number with a string in one example and removes `E042` from the program and the table produces three separate findings. Fix each cause and rerun the same command.

## Compare indexes after migrations

Add a database to `harness/declared.toml` and run `harness verify measures`.

```toml
[[database]]
name = "app"
dialect = "postgresql"
version = 16
migrations = "db/changes"
```

Give each database a distinct name and directory. The major version is optional for index comparisons. Put the SQL files directly in the directory. Use names such as `1.sql`, `2-add.sql` and `10_index.sql`. The runner reads them in numeric order without connecting to a database. Keep the same name and directory across a change so it can compare the two histories.

The profile points out overlapping nonunique indexes. For example, an index on `(team)` shares its leading column with one on `(team, day)`. It compares the table, method, predicate text, included columns, direction and null placement. Check the actual query plans and index sizes before deciding what to keep.

The reader supports simple PostgreSQL table definitions, column and table renames, adding and removing columns, named B-tree and hash indexes, and dropping tables and indexes. A repeated file number, conflicting settings, an unreadable file or unsupported SQL such as an expression index leaves the result unknown.

## Check whether a migration can delay other requests

Declare the PostgreSQL major version with the database and append numbered migrations to the existing history. Run `harness verify measures`. The check compares the new statements with all merge bases and leaves edited history open. It supports a subset of PostgreSQL 12 through 18. It reads no database statistics.

An ordinary index build on an existing table can make writers wait. The check distinguishes a concurrent build and a table first created in the change. It also reports selected `ALTER TABLE` statements that can make readers and writers wait, with an estimate of whether they require a scan or rewrite. It cannot say how long an operation will take. See [PostgreSQL table locks](https://www.postgresql.org/docs/16/explicit-locking.html) and [changes to tables](https://www.postgresql.org/docs/16/sql-altertable.html).

The check starts each file without assuming a timeout. It recognizes simple positive `lock_timeout` values and clears a transaction-local value at commit. A limit can bound the wait for a lock. A scan or rewrite can still take time after the lock is acquired. See [PostgreSQL timeouts](https://www.postgresql.org/docs/16/runtime-config-client.html) and [transaction settings](https://www.postgresql.org/docs/16/sql-set.html).

Use the standard `public` schema for unqualified names. The check tracks integer width changes, [serial column types](https://www.postgresql.org/docs/16/datatype-numeric.html), common defaults and simple constraints. It treats an immediate check differently from one added with `NOT VALID`. It can overestimate a scan when an existing check already proves the column has no nulls. Unsupported operations and unrecognized column types in additions leave the comparison open.

If a completed lint report includes `require-concurrent-index-creation` for the same file and line, the profile credits it beside the finding. The runner does not start a linter for this check.

## Check filters, joins and foreign keys

With one declared PostgreSQL database, `harness verify measures` compares simple `SELECT` queries in other SQL files with the final state of the migrations. It checks each side of an inner join, direct equality and range filters, and the child column of an inline `REFERENCES` clause.

An index on `(team, day)` can answer a filter on `team`. A filter on `day` alone has no matching leading column. The check recognizes a primary or unique key and considers a hash index only for equality. It leaves unsupported expressions and uncertain partial indexes open. Only a query plan can show which index the database will use.

For a small lookup table where scans are acceptable, add an entry to `harness/declared.toml` in advance. It must already be present at every merge base.

```toml
[[small_table]]
database = "app"
table = "public.regions"
```

Use the same schema qualification as the migration. A change adding this entry cannot exempt its own query.

## Describe why a column holds personal data

The same migration history lets `harness verify measures` check for fields that need a purpose and a retention period. It reads names from the schema without opening a database or reading stored rows.

Add an entry to `harness/declared.toml` for each personal field. This example records why a project keeps an email address and how long it keeps it.

```toml
[[data]]
field = "accounts.email"
purpose = "Send requested updates"
keep_days = 30
```

Include the schema if the table has one. With more than one database, prefix the field with the database name and a colon, as in `app:public.accounts.email`. A declaration for a different table cannot cover this column.

The check looks for explicitly listed fields and these exact column names, ignoring letter case. It recognizes `email`, `email_address`, `phone`, `phone_number`, `birth_date`, `date_of_birth`, `full_name`, `home_address` and `ip_address`. A name alone can be misleading. The check cannot tell whether a project deletes old rows on time.

## Describe how writers protect a data rule

Use `harness verify measures` to review an explicit promise about writers. Give each rule a distinct name within its store. The runner reads the query as text and never executes it.

```toml
[[rule]]
store = "ledger"
name = "nonnegative"
query = "SELECT id FROM balance WHERE total < 0"
kind = "nonnegative-sum"
guard = "transaction-lock"
evidence = "post_balance"
```

For `unique`, `nonnegative-sum` and `foreign-key-with-delete`, record a `constraint`, `transaction-lock` or `single-writer` and name it in `evidence`. If writers can update independently, state `guard = "none"` and omit the evidence. That combination draws attention to a rule that concurrent writes could break.

The `growing-set` kind covers adding elements to a set that never removes any. It can omit a guard. A missing kind, a guard without its name, or an unreadable query leaves the result unknown. The runner cannot confirm that a declared lock is held at runtime.

An existing rule keeps the settings from the merge base for this comparison. If you change the guard on a rule, later changes will see it once the update has merged.

## Check query patterns

Run `harness verify measures` to see separate counts for wildcard projections such as `SELECT t.*`, a leading `%` or `_` in a literal `LIKE` or `ILIKE` pattern, and `ORDER BY random()`. The profile points to the first matching statement for each pattern in SQL files. No database settings are needed.

The check skips multiplication, `count(*)`, projections directly inside `EXISTS`, and escaped leading wildcards. The check ignores `GRANT` and `REVOKE` statements. A pattern supplied at runtime leaves only the leading wildcard count incomplete. If the reader skips a statement, the profile marks all reported counts incomplete. These are clues for reviewing queries. They say nothing about table size or elapsed time.

## Check workflows, build files and text colors

Run `harness verify measures` and open the latest `profile.md`. These checks are optional.

- Workflow advice counts jobs without a time limit, jobs that always continue after errors and common build commands without a recognized cache. A job that calls a reusable workflow has no local steps to inspect. A cache review can miss custom commands.
- The reference check compares GitHub Actions, Compose files and container build files with the merge bases. Use a full commit for an external action or reusable workflow and a SHA-256 digest for an image. Local actions and previous build stages need no pin. A computed image name can leave its comparison open.
- Text contrast compares opaque foreground and background colors in the same CSS rule. It checks ordinary and large text separately against [WCAG](https://www.w3.org/TR/WCAG22/#contrast-minimum) before rounding. A rule for just `hr`, `br` or `wbr` elements shows the ratio without a text warning. An explicit project limit still applies. Check the rendered page separately for inherited colors, images and transparency.

For example, `p { color: #777; background: #fff }` falls just short of 4.5 to 1. Changing the foreground to `#767676` clears that threshold. For named colors in a changed file, install the new runner before adding a pair to `harness/declared.toml`.

```toml
[[contrast]]
name = "body"
file = "tokens.css"
foreground = "--ink"
background = "--paper"
```

Define the variables in `:root` in the same sheet. A dark or light color scheme can give a second result. For a JSON token file, use dotted names such as `day.ink` and `day.paper` for the two color strings. Add `large = true` for large text or `aaa = true` for enhanced contrast. A project limit in `harness/measures.toml` takes precedence.

## Compare a software bill of materials with the lock files

Put the JSON inventory beside the lock files for the build. Name it `bom.json`, `sbom.json`, `cyclonedx.json`, `spdx.json` or use a name ending in `.cdx.json`, `.spdx.json` or `.sbom.json`. Run `harness verify measures` and open the latest `profile.md`. The comparison reads the files locally. It does not install packages or generate the inventory.

- **Lock covered** gives the share of distinct locked dependencies present in this inventory.
- **Inventory matched** gives the share of distinct inventory packages present in those locks.

For example, if the lock contains two versions of a library and the inventory contains only the newer one, the first share is 50% and the second is 100%. A share with no packages to count is unknown. A complete match says the lists agree for this scope. It cannot establish which files went into a binary.

Each inventory covers the combined locks in its folder. Use CycloneDX 1.2–1.7 components with package URLs or SPDX 2.2–2.3 packages with a `purl` external reference. Put each version in its own entry. The check reads Cargo, uv, pnpm 9 and npm lock formats 2 and 3. For Go it uses direct and indirect requirements from `go.mod`. Old hashes in `go.sum` do not identify selected versions. Go replacements and exclusions, unrecognized origins, unsupported package URLs and unreadable inputs can leave the result unknown.

The comparison leaves out project packages and dependencies it can identify as development-only. Include the Cargo manifests so the check can tell which dependencies are test tools. A library also reached by the program stays in scope. An excluded CycloneDX component cannot satisfy a lock entry.

If a package belongs only to another build target, install the new runner before adding its exact package URL to `harness/declared.toml`.

```toml
[[inventory_exclude]]
file = "linux.cdx.json"
package = "pkg:cargo/mac-window@1.2.0"
```

The check leaves that version out of both sets for the named inventory only. The entry must already exist at every merge base. A change cannot grant itself an exclusion.

## Check which Rust dependencies have reviews

Run `harness verify measures` and look for the locked versions in the profile. For each `Cargo.lock`, the runner reads the neighboring `supply-chain/config.toml` and `supply-chain/audits.toml`. It reads local records without running Cargo or downloading reviews.

- **Audited** gives the share of distinct crates.io package versions with a full review. A review of version 1 plus a review of the changes from 1 to 2 covers version 2. A chain starting from an exemption leaves the version outside that share.
- **Exemptions** counts distinct package versions with a current exemption that applies directly or through reviewed changes. One exemption can cover multiple locked versions. Only a rise in this count against every comparable base is marked worse.

This check covers local Cargo Vet 0.10 records with the `safe-to-deploy` criterion. It includes development tools and leaves out local packages. The optional `until` string in this format gives the last valid UTC day as `YYYY-MM-DD`. The same day applies to both revisions. Missing files, imports, custom policies, other registries and unsupported records can leave the result unknown. The numbers describe recorded reviews. They cannot establish review quality.

## Bring a report into the measures

A linter or a test run that writes a report can feed the rows about it. No language pack has such a step, so without your own step these rows are not set up. Write the report in one step and read it in the next:

```toml
[[fast]]
id = "lint-report"
program = "harness"
args = ["adapter", "tool_reports"]   # or "test_reports", "coverage"
parser = "facts"
measure = "QM-01"                    # a row of harness/quality.toml with the mode "report"
reports = ["out/lint.sarif"]         # written by a step before this one
report_only = true
```

A report that is missing, broken or of another kind never counts as a pass: the row stays unknown and the run says which step has no report. Three more rules:

- A step of the same run must write the report. A file that lies there from before does not count, whatever its time says. It counts again when the pass of its step was reused.
- A SARIF report needs the list `artifacts` with the files that the tool read, or a finding. A linter that read no file would else look clean.
- To tell new findings from old ones, a step of the same run also writes the report of the merge base beside it: `out/lint.base.sarif` for `out/lint.sarif`. Copying it from a cache in that step is fine. Its paths must be relative to the project. Without it each finding is shown as "not known if new".

The adapter `coverage` reads lcov files (`.info`, `.lcov`) and the profile of `go test -coverprofile` (`.out`). It says which changed lines, functions and error paths no test ran. Make the report from the same commit: when its lines are shifted and still fit the file, nobody can see that it is about another one.

The adapter `overlay` reads no report, so its step has no `reports`: it runs the tests itself, in Rust, Go and Python. It does not run tests of TypeScript.

Use the runner version that knows `reports`, because an older one refuses the key.

## Say what only the project knows

- `harness/declared.toml` holds layers, critical functions, services, limits and test systems. A change cannot loosen its own entries.
- `.harness/task.md` holds the task of the change. In a pull request its title and text count when the file is missing.

A row without an entry says that nothing is declared. That is no fault.

### Import package release dates

Use this optional step in a Git repository when you have a complete local export of release dates. It reads a file and makes no network requests. Each checkout on a separate machine needs its own import. Linked worktrees share the same data.

1. Find the shared Git directory with `git rev-parse --path-format=absolute --git-common-dir`.
2. In that directory, put the export in `harness/releases.json`. Use a regular file of at most 8 MiB. Keep this input outside the checkout.
3. Run `harness verify fetch-lists` on its own, including in CI. Omit `--ci` from this command. Ordinary verification leaves the list alone. If a project already uses this step name, rename the step first.

Here is an example for a single package. Use today's UTC date for the export and the real UTC publication dates for its releases.

```json
{
  "format": 1,
  "date": "2026-12-31",
  "complete": true,
  "packages": [
    {
      "registry": "cargo",
      "name": "example",
      "releases": [
        {"version": "1.0.0", "date": "2025-03-29", "stable": true, "withdrawn": false},
        {"version": "1.1.0", "date": "2026-12-30", "stable": true, "withdrawn": false}
      ]
    }
  ]
}
```

Include one entry per package with its full release history. The supported public registry names are `cargo`, `golang`, `npm` and `pypi`. Keep the full Go module path and version prefix. Use the exact version spelling from the lock file. The runner relies on the exporter for completeness, release dates, stability and withdrawals.

The import keeps the publication date of each version and two comparison dates. One is the latest stable publication still available. The other is the latest such publication more than seven calendar days old. In the example, these are December 30 and March 29 respectively. The latest publication can be a maintenance update on an older release line.

Use a single export covering the packages you need in all linked worktrees. Repeating an identical import is safe. Changes to dates, stability or withdrawal status for the same day are refused. A malformed export leaves the preceding list intact. An older list cannot establish today's release dates.

### Compare package release dates

After importing the list, add this step to `harness/gates.toml` in a project with a `measures` step.

```toml
[[scheduled]]
id = "release-dates"
program = "harness"
args = ["adapter", "outside_lists"]
parser = "facts"
measure = "QM-63.lag"
report_only = true
timeout_s = 60
```

Add the matching entry to `harness/quality.toml`.

```toml
[[row]]
qm = "QM-63.lag"
step = "release-dates"
tier = "scheduled"
mode = "report"
stage = "report"
threshold = "no increase in days behind the latest stable publication"
direction = "down"
tool = "harness"
```

Run `harness verify release-dates measures`. Open the profile for each version and the maximum. The ordinary local command leaves this step out. A scheduled run that includes it needs a list imported on that UTC day.

The number is the latest available stable publication date minus the selected version's date, in calendar days. Zero means the two dates match. A newer prerelease can give a negative value. The comparison uses today's list for both versions, so a new upstream release alone cannot make a change look worse. An increase for the same package in the same file is marked. New packages get a value only. A missing base, a renamed file or several possible previous versions can prevent a comparison.

The check reads `Cargo.lock`, `uv.lock`, `package-lock.json`, `pnpm-lock.yaml` and direct and indirect requirements in `go.mod`. It includes development packages. It ignores historical entries in `go.sum`. Go replacements and exclusions prevent a reliable comparison. For npm and pnpm, the lock must give an explicit public registry URL. A local registry choice alone cannot identify a public package. Missing dates leave gaps. If a date for a current version is missing, there is no maximum.

### Check a newly declared package

The same command checks the version chosen for a new direct dependency. A package that was previously only indirect counts as new. Moving a declaration or updating an existing direct dependency does not. The comparison needs the declarations at every best merge base. If the bases disagree, the runner leaves the item open.

The target is the latest available stable publication more than seven UTC calendar days old. For example, on January 10 the release from January 2 qualifies. The release from January 3 is still too young. The runner reports how many days separate the selected publication and the target. It marks a gap above 180 days. A negative value means the selected version was published later than the target. If nothing qualifies the age is unknown.

The check uses exact Go requirements. For the other languages it needs a lock file beside the manifest and a direct link from the project's entry to the selected public version. It recognizes Rust version requirements, Python names with no version or an exact `==` pin, and npm exact versions or `^` and `~` followed by a full version. Local paths are outside the comparison. A workspace lock in another folder, competing locks, an unsupported range, an npm alias or an uncertain source can leave the result open.

A recorded reason for the exact version keeps the number visible without marking it. Use the existing `[[allow]]` entry in `harness/declared.toml`. For example, a project that must support an older file format might use this entry.

```toml
[[allow]]
row = "version-from-memory"
place = "cargo/example@1.0.0"
reason = "Read the older file format until migration finishes."
until = "2027-03-31"
```

The same entry must already exist at every best merge base. A branch cannot excuse its own choice. The optional last day counts through that date.

### Review the spelling of a new dependency

The optional `release-dates` step can flag a new direct requirement whose spelling is close to an entry in a trusted list of common package names. A warning asks you to check the name. The runner never installs a package or suggests a replacement.

Have a trusted source write `popular.json` in the `harness` folder below `git rev-parse --absolute-git-dir` for this checkout. Use the current UTC date, a short source identifier and a complete list for each included registry. This example uses a fictional list. The source chooses when a name is long.

```json
{
  "format": 1,
  "date": "2026-12-31",
  "source": "example",
  "complete": true,
  "long_from": 16,
  "names": ["cargo/demo-linen", "golang/example.org/demo-linen", "npm/demo-linen", "pypi/demo-linen"]
}
```

Run `harness verify release-dates measures`. Spelling and release dates use separate data. A missing list leaves the corresponding question open. The runner reads the spelling list directly. The `fetch-lists` command still imports only release dates.

An exact registry match stays quiet. Otherwise the check looks for an insertion, deletion, substitution or adjacent transposition. It allows two edits if both names reach `long_from` characters, including the module path or scope but excluding the registry prefix. It also checks changes confined to dots, underscores and hyphens. Python names use their normalized spelling. Only names from the same registry are compared.

The same manifest and lock restrictions apply as for the version comparison. Unrecognized names, names longer than 256 ASCII characters and a registry absent from the list leave a gap. Very large comparisons can run out of work. The runner keeps completed date comparisons.

To record an intentional spelling use a prior `[[allow]]` entry for `look-alike-package` with the full package and version as `place`, a reason and an optional expiry date. An answer added in the same change cannot clear its own warning. The profile keeps the observation. See [the spelling tests](../research/package-spelling.md).

### Check a version as it enters a lock file

The optional `release-dates` step also checks new versions of direct and indirect dependencies. A version needs an approved source, an archive digest and a record that it was available at least seven UTC days ago. The runner reports a withdrawn version or one the index explicitly says is absent. Reordering the same entries does not make them new.

Have a trusted process write `admission.json` in the `harness` folder below `git rev-parse --absolute-git-dir`. Use today's UTC date and one record per exact version. This example uses a fictional package.

```json
{
  "format": 1,
  "date": "2026-12-31",
  "complete": true,
  "records": [
    {
      "package": "cargo/paint@1.2.3",
      "source": "registry",
      "published": "2026-12-24",
      "state": "available"
    }
  ]
}
```

Use `registry` for the standard public sources that the lock file names. Use `implicit` only if you verified the effective registry separately, for example for Go modules or a pnpm lock that omits the download address. Other source arrangements can need a manual check. Use `withdrawn` with the original publication date or `absent` without a date. An omitted version, incomplete export or stale date leaves the publication question open. A missing digest or a foreign source remains visible.

For an urgent repair the trusted process can add an `exception` object to the exact version's record. Include a nonempty `id`, `owner` and `reason`, and an inclusive `until` date in the same format. The age remains visible. This exception covers age alone. A file in the proposed change cannot grant it.

The runner checks the form of recorded digests. It never downloads packages or compares the digest with archive bytes. For Go, only a content sum for a required module counts. A sum for its `go.mod` alone is insufficient. For uv, each listed wheel and source archive needs a digest. The runner leaves unsupported lock formats open.


### Compare published project indicators

The optional `release-dates` step can show the published OpenSSF criticality value for each exact package version. It marks a new dependency only if its value is strictly below the lowest earlier value at each merge base. A small project may be stable and useful. Treat this number as context.

Have a trusted process place `criticality.json` in the same local folder as `admission.json`. Set `date` to today's UTC date, `observed` to the publication day and `version` to the scorer version. Use one publication and the same default scoring rules across all packages on both sides. Match each exact package independently to the project that publishes it. The example uses fictional data.

```json
{
  "format": 1,
  "date": "2026-12-31",
  "observed": "2026-12-22",
  "version": "v2.1.0",
  "complete": true,
  "records": [
    {
      "package": "cargo/paint@1.2.3",
      "project": "https://github.com/synthetic-context/paint",
      "report": {
        "repo": {"url": "https://github.com/synthetic-context/paint"},
        "default_score": "0.49612"
      }
    }
  ]
}
```

The runner reads the [published JSON fields](https://github.com/ossf/criticality_score/blob/main/internal/signalio/json.go) locally. Supply the published `report` for each mapped version, including earlier ones that the change removed. Leave missing results out. Multiple mappings, a different repository in the report or an incomplete earlier minimum leave the comparison open. No mark is possible for a first dependency. A version bump keeps the name in use.


### Read individual Scorecard checks

The optional `release-dates` step can read earlier [OpenSSF Scorecard reports](https://github.com/ossf/scorecard/blob/main/pkg/scorecard/json.go) even for a project with no packages. The results describe the recorded revision. They say nothing about later edits.

Have a trusted process put `scorecard.json` beside `criticality.json`. Set `date` to today's UTC date. Verify the project and revision independently before recording their expected values. Supply the complete set of checks for each observation. The example uses fictional data.

```json
{
  "format": 1,
  "date": "2026-12-31",
  "complete": true,
  "project": "github.com/synthetic-context/paint",
  "revision": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
  "reports": [
    {
      "date": "2026-12-30T09:30:00Z",
      "repo": {
        "name": "github.com/synthetic-context/paint",
        "commit": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
      },
      "scorecard": {
        "version": "v5.0.0",
        "commit": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
      },
      "checks": [
        {"name": "Maintenance", "score": 8},
        {"name": "Documentation", "score": -1}
      ]
    }
  ]
}
```

Use distinct UTC times to the second. Match the newest report to the declared revision. Include up to twenty earlier reports to show the change from the previous result and the difference from the mean of twenty earlier values. A missing or skipped check interrupts its series. A change to the tool version or build starts a new series.

A zero is a result. A [score of −1](https://github.com/ossf/scorecard/blob/main/checker/check_result.go) leaves the check open. The runner ignores the total, reasons and links. It never runs Scorecard or requests data from a service. See [the comparison and its limits](../research/individual-checks.md).

### Check release attestations

Use the optional `outside_lists` step above. Put the stable names of all expected artifacts at the top of `harness/declared.toml` before the release change. Every best merge base must agree on the names. The current change cannot drop an artifact from the comparison.

```toml
release_artifacts = ["desktop", "resources"]
```

Use a trusted release job with Python 3.11 or newer, [the verifier helper](../../tools/provenance.py), [the atomic report writer](../../tools/build_reports.py) and [the output reader](../../tools/bounded_output.py). Keep these tools, the expectations, the build checklist and the downloaded files outside the checkout. Use a pinned GitHub CLI and a current trusted root for [offline verification](https://cli.github.com/manual/gh_attestation_verify). Use the actual asset filename. Never use a build's own claims to set its expected policy.

```python
from provenance import Artifact, Legacy, Verifier, export

tool = Verifier(
    trusted_gh, trusted_roots, "synthetic-context/sample",
    "synthetic-context/sample/.github/workflows/release.yml",
)

def releases():
    for revision in dict.fromkeys([head, *bases]):
        for label in labels:
            if revision != head and before_attestations(revision, label):
                yield Legacy(label, revision)
                continue
            path, bundle = release_files(revision, label)
            yield Artifact(
                label, revision, expected_ref(revision), path, bundle,
                assessed_checklist(revision, label),
            )

export(builds, tool, head, bases, labels, releases)
```

The job supplies the named functions, full commit IDs, stable labels and trusted paths in this example. Use the existing directory `$(git rev-parse --absolute-git-dir)/harness/builds`. Run the check in the clean checkout on the same UTC day. An incomplete job leaves a pending marker. Missing, stale or mismatched evidence cannot establish coverage.

The verified share must reach one even if the previous release also fell short. A confirmed mismatch lowers the share. The result names older releases that predate attestations. Each verified artifact also has a separate build level based on the producer's [SLSA build checklist](https://slsa.dev/spec/v1.2/build-requirements). A drop counts only when the earlier levels are known and the new level falls below all of them.

Supply an independently assessed `Checklist`. Level 1 needs an appropriate platform, a consistent process, distributed provenance, platform security practices and the required provenance fields. Level 2 also needs authentic provenance and hosted builds. Level 3 additionally requires unforgeable generation and isolation. Pass a boolean for each field using the names in the helper. If evidence for a field is unavailable, stop the export. A signature alone cannot establish the platform guarantees. See [the verification trial](../research/release-evidence.md).

### Check message delivery after a database change

Run `harness verify measures` with the scheduled measures step. The optional `split-effect` check asks whether a changed function can commit a transaction and send a message. If one operation succeeds and the other fails, a retry could deliver a duplicate or miss a delivery.

For example, the following function combines both operations.

```python
def confirm():
    db.commit()
    queue.publish(event)
```

Consider writing an outbox record in the transaction and sending it from a separate worker. If the receiver prevents duplicate deliveries, pass the idempotency key with the message. A key on one message does not cover a second message.

The runner follows calls it can resolve in Python, Go, Rust and TypeScript. It uses operation names and cannot establish transaction boundaries, execution order, whether a key is unique or whether a receiver honors it. Implicit framework commits can go unseen. Use this weak signal as a question for the maintainer. See [the comparison](../research/message-delivery.md).

### Keep test rows out of training

Run `harness verify measures` with the scheduled measures step. The optional `test-data-leakage` check looks for a Python fit or selection that uses data before the train and test split. Using test rows to choose a transformation can make the evaluation look better than it is.

Split first, fit on training rows and apply the same transformation to both sets.

```python
train, test = train_test_split(features)
scaler.fit(train)
train = scaler.transform(train)
test = scaler.transform(test)
```

The check follows simple assignments, aliases and transformed values in a changed script or Python notebook. A notebook finding names the cell by its position, counting from one. The runner reads code in recorded execution order and never executes it. Missing, repeated or skipped execution counts leave the order open. A complete sequence cannot prove that the cell contents have stayed the same since execution.

Treat the result as a prompt to inspect the split. Custom methods, branches and pipelines across files can hide how data moves. Add a [sample comparison](data-rows.md#do-the-training-and-test-exports-overlap) to check exact duplicates separately. Without it the sample question stays open. See [the examples and limits](../research/training-split.md).

## Read published maintenance scores

Use the optional [release comparison](#compare-package-release-dates) to read existing, anonymized reports in a clean checkout. Select either report or both at the top of `harness/declared.toml`, before any table. The choice must already appear at every best merge base. Leaving out the setting keeps both off.

```toml
maintenance_reports = ["cvss", "epss"]
```

Have a trusted service write `cvss.json` and `epss.json` for the selected reports in the `harness` folder below `git rev-parse --absolute-git-dir`. Write a matching `.pending` file such as `epss.pending` before updating a report. Replace the report atomically and remove the marker after success. Keep the mapping from positive record numbers to original records private and stable across revisions.

Here is an invented example for `epss.json`. Use today's UTC date. Replace the revision labels with full commit IDs. Give the current commit first, then a complete set for each best merge base in the order the runner requests. An empty set means the issuer checked and found no records for that revision.

```json
{
  "format": 1,
  "producer": "maintenance/1",
  "complete": true,
  "date": "2026-01-03",
  "row": "epss",
  "sides": [
    {"revision": "HEAD_ID", "records": [
      {"record": 1, "model": "v4.0", "probability": 0.1, "percentile": 0.95}
    ]},
    {"revision": "BASE_ID", "records": []}
  ]
}
```

Use one model per revision. Both fractions must be between zero and one with at most twelve decimal places. The [EPSS probability and percentile](https://www.first.org/epss/faq) answer different questions. This example reports a 10% probability and a rank at the 95th percentile. The runner marks a probability of at least 0.10 only for a record absent at every base.

For `cvss.json`, use the same outer fields with `"row": "cvss"`. Supply records like this one.

```json
{"record": 2, "version": "3.1", "kind": "base", "vector": "CVSS:3.1/AV:L/AC:H/PR:L/UI:R/S:U/C:N/I:N/A:N", "score": 0.0}
```

Use a [published CVSS vector](https://www.first.org/cvss/data-representations) and a score from zero to ten in tenths. Versions 2.0, 3.0 and 3.1 accept `base`, `temporal` and `environmental`. Version 4.0 accepts `base`, `threat`, `environmental` and `threat-environmental`. The reader checks the vector's fields and relies on the issuer for the score. It compares the highest value separately for each version and kind. It marks all records tied for that high when it exceeds the high at every base. A scale missing at a base gets no mark.

Run `harness verify release-dates measures`. Look in the profile for the supplied numbers and any missing answers. A stale report, a partial update or an empty current set leaves the result unknown. The runner makes no database requests, identifies no software and computes no scores. The issuer is responsible for matching records, completeness and accuracy. See [what the tests cover](../research/maintenance-scores.md).

## Check new package licences

This optional report compares the licence expression a package declares with the project's list of allowed SPDX identifiers. It checks the declaration alone. Check the actual licence terms separately. A choice such as `MIT OR ISC` needs one allowed option. A combination such as `MIT AND ISC` needs both.

If the project already uses one list for all its languages, record that list at the top level of `harness/declared.toml`, before any tables. For example, a project that allows MIT could use this line.

```toml
licence_allow = ["MIT"]
```

Every best merge base must already have the same set. A change cannot add its own permission. The report leaves the comparison open if the list is missing or differs between bases. It does not import language-specific policies or exceptions from `deny.toml`.

### Prepare the report locally

Use a trusted local store outside the checkout. The index is a JSON array with one record per public package version. Each record names the source the store used and the lowercase SHA-256 of the metadata file. Paths are relative to the index folder. For example, this record describes `ink/Cargo.toml` with the exact contents shown below, including the final newline.

```json
[
  {
    "registry": "cargo",
    "name": "ink",
    "version": "1.2.3",
    "source": "https://index.crates.io/",
    "file": "ink/Cargo.toml",
    "sha256": "76d615a527f8e43fc6af722e92da1338aacddf63603f97464e1bf08062100e6f"
  }
]
```

```toml
[package]
name = "ink"
version = "1.2.3"
license = "MIT OR ISC"
```

| Registry | Source in the index | Package record |
| --- | --- | --- |
| `cargo` | `https://index.crates.io/` | The package's `Cargo.toml` with `package.license` |
| `npm` | `https://registry.npmjs.org/` | The installed `node_modules/.../package.json` with a string `license` |
| `pypi` | `https://pypi.org/simple/` | A `.dist-info/METADATA` file with metadata version 2.4 and `License-Expression` |
| `golang` | `https://proxy.golang.org/` | An SPDX 2.3 `.spdx.json` file with one matching module, its package URL and `licenseDeclared` |

Check that the store got the records from those sources. The digest checks the record against the index. It cannot verify the origin of the index. Use a trusted copy of `tools/licence_report.py` from the runner source, Python 3.11 or later, Rust with Cargo and `cargo-deny` 0.21.0 or 0.22.3. From the root of the checkout run the following commands, replacing the example paths and base branch as needed.

```sh
base=$(git merge-base HEAD origin/main)
uv run --offline --no-project --python 3.13 python -I /trusted/tools/licence_report.py --base "$base" /store/index.json
```

The script runs the licence check offline on empty packages in a temporary directory. It saves the report in the checkout's Git directory for the current commit and UTC day. Prepare it again when the metadata, version choices, base policy, commit or day changes. The script reports how many records it could use. Verification checks the locked versions against those records.

### Ask for the comparison

Add this step to `harness/gates.toml` and the matching row to `harness/quality.toml`. Use a free measure ID in both places.

```toml
[[scheduled]]
id = "licences"
program = "harness"
args = ["adapter", "licences"]
parser = "facts"
report_only = true
timeout_s = 60
measure = "QM-61.licences"
```

```toml
[[row]]
qm = "QM-61.licences"
step = "licences"
tier = "scheduled"
mode = "report"
stage = "report"
threshold = "no new conflicts"
direction = "down"
tool = "harness"
```

Run `harness verify licences measures`. The report flags a rejected package version when it is new in that lock file against every best merge base. The profile also shows existing conflicts. The ordinary local command leaves this step out.

The check reads `Cargo.lock`, `uv.lock`, `package-lock.json`, `pnpm-lock.yaml` and requirements in `go.mod`, including development and indirect dependencies. A public source must be identifiable. Go replacements and exclusions, uncertain moves, missing metadata, custom references and expressions with `WITH` can leave a comparison open. Other confirmed conflicts still appear.

## Check the size of a shipped package

Use this optional check to compare a stripped release binary or final package with a byte budget. Declare each target and file in `harness/declared.toml`. A package exactly at the budget is allowed.

```toml
[[limit]]
row = "shipped-size"
place = "linux/app.zip"
value = 5000000
unit = "bytes"
```

All best merge bases must already declare the same budgets. A branch cannot raise its own limit. Each package gets a separate size and a signed change from each base. The step lists every overrun. The profile marks an overrun as worse only if the file grew against every base.

### Stage the build results

Start from a clean checkout. Use a trusted build to stage its final files under `$(git rev-parse --absolute-git-dir)/harness/builds`. In that folder, put each file at `<commit>/<place>`. Use full commit IDs. The first path component of `place` is the target. Use letters, digits, periods, underscores, plus signs and hyphens in the path components. The checker skips links and empty files.

Write `sizes.json` in the same folder after staging the files. Publish that manifest in one rename and leave the files in place during verification. Replace `HEAD_ID` and `BASE_ID` below with the actual IDs. List every best merge base in ascending ID order. Use the same target, compiler, version, options, format and kind for each revision. Use `stripped` for a stripped executable and `package` for a final package.

```json
{
  "format": 1,
  "complete": true,
  "head": "HEAD_ID",
  "bases": ["BASE_ID"],
  "artifacts": [
    {
      "revision": "HEAD_ID", "item": "linux/app.zip", "bytes": 5000001,
      "settings": {
        "target": "linux", "compiler": "rustc", "version": "1.100.0",
        "options": ["-O"], "format": "zip", "kind": "package"
      }
    },
    {
      "revision": "BASE_ID", "item": "linux/app.zip", "bytes": 4999000,
      "settings": {
        "target": "linux", "compiler": "rustc", "version": "1.100.0",
        "options": ["-O"], "format": "zip", "kind": "package"
      }
    }
  ]
}
```

The runner checks each file's size against the manifest and compares the recorded settings. It trusts the build to report the settings accurately, identify the files and strip the executable. It cannot detect a replacement of the same size or prove how a package was built. A missing file, mismatched build or changed checkout leaves a comparison open.

### Compare completed tests

The [named test guide](named-tests.md) shows how to compare every input of a small function and check the largest structure size a test finished. Both require a separate test report.

### Run the size check

Add the following scheduled step to `harness/gates.toml`. Choose an unused measure ID and use it in both entries.

```toml
[[scheduled]]
id = "builds"
program = "harness"
args = ["adapter", "builds"]
parser = "facts"
report_only = true
timeout_s = 60
measure = "QM-61.builds"
```

Add the matching row to `harness/quality.toml`.

```toml
[[row]]
qm = "QM-61.builds"
step = "builds"
tier = "scheduled"
mode = "report"
stage = "report"
threshold = "at or below the declared byte budget"
direction = "down"
tool = "harness"
```

Run `harness verify builds` to see overruns. Run `harness verify builds measures` for a profile with all sizes. The ordinary local command leaves this step out.

## Check how much JavaScript a page loads

Use the [size check](#run-the-size-check) above for pages, packages or both. Add a separate allowance for each size you want to compare in `harness/declared.toml`.

```toml
[[limit]]
row = "script-size"
place = "src/app.ts#raw"
unit = "bytes"
value = 2048

[[limit]]
row = "script-size"
place = "src/app.ts#gzip"
unit = "bytes"
value = 512
```

These limits allow growth from the previous sizes. The step reports a page only when it exceeds its allowance against every best merge base. Equality is within the allowance. Each allowance must already agree at those bases. If they disagree for one page, the others still get a comparison.

### Prepare a page report

Use a trusted build of each revision with the same esbuild version, target and options. In a separate store, put the esbuild metafile at `<commit>/meta.json` and the final files at their output paths relative to that commit folder. Keep the files unchanged until export finishes. Use regular files and the same path characters as for packages.

Write `index.json` at the root of the store. Replace the example IDs with full commit IDs. List the current build first, then all best merge bases in ascending ID order.

```json
{
  "format": 1, "complete": true,
  "head": "HEAD_ID", "bases": ["BASE_ID"],
  "builds": [
    {
      "revision": "HEAD_ID", "version": "0.27.4", "target": "es2020",
      "options": ["--bundle", "--minify", "--format=esm"],
      "entries": {"src/app.ts": ["src/app.ts"]}
    },
    {
      "revision": "BASE_ID", "version": "0.27.4", "target": "es2020",
      "options": ["--bundle", "--minify", "--format=esm"],
      "entries": {"src/app.ts": ["src/app.ts"]}
    }
  ]
}
```

Use the original source entry as the page name. For each revision, list that entry and any other entry modules the page loads initially. The exporter follows their static imports automatically. Omit a page if it didn't exist at that revision. A lazy chunk can also have an esbuild entry point, so take the list from the page's actual startup configuration. The exporter trusts the build to identify the roots, settings, revisions and outputs accurately.

Keep trusted copies of [the exporter](../../tools/script_sizes.py) and [the report writer](../../tools/build_reports.py) together in a directory outside the checkout. Run the exporter from the clean checkout with Python 3.11 or newer and the system gzip.

```sh
builds="$(git rev-parse --absolute-git-dir)/harness/builds"
mkdir -p "$builds"
uv run --offline --no-project --python 3.13 python -I /trusted/tools/script_sizes.py /store/index.json "$builds" &&
  harness verify builds measures
```

The exporter follows static JavaScript imports. Shared files count once per page. Each file is compressed separately with `gzip -9 -n -c`. Dynamic imports, CSS and images are outside this comparison. An unsupported static reference, missing output or ambiguous entry leaves the page open. An interrupted export leaves a marker that blocks reuse of the previous report. Rerun the exporter after fixing the build.

The local `scripts.json` records file names, digests, lengths and page membership. The runner compares those receipts for matching settings. It does not rebuild or run the scripts. The check cannot establish what a browser loaded at runtime.

## Check the builds for each target

Add one entry per project and target to `harness/declared.toml`. List only the options that belong on that target.

```toml
[[build_target]]
manifest = "Cargo.toml"
target = "aarch64-apple-darwin"
options = ["fast", "trace"]
```

This checks four builds. The helper tries no features, each feature alone and both together. With more features the last build includes all of them. It skips duplicates. Use `go.mod` for Go build tags or `package.json` for TypeScript compiler options. Each project must have a readable manifest on both sides. A target first counts when it appears in the common history of the two branches. If the best merge bases disagree, only their shared combinations run. The others stay open.

In a separate build job, keep trusted copies of [the Python helper](../../tools/target_builds.py) and [the report writer](../../tools/build_reports.py) together outside the checkout. Use Python 3.11 or newer. Supply a function that knows the project and builds exactly the requested revision. Keep projects isolated from credentials and the report directory. For example, this function checks a single Rust library with no dependencies. The build job supplies a fresh working directory containing the requested revision's `lib.rs` and a pinned compiler on its path.

```python
import re
import subprocess
from target_builds import Result, export

def check(job):
    if (job.manifest != "Cargo.toml" or job.target != "aarch64-apple-darwin"
            or not set(job.options) <= {"fast", "trace"}):
        return Result("rustc", "", [], "unavailable")
    settings = ["--edition=2024", "--crate-type=lib", "--emit=metadata"]
    flags = [part for name in job.options for part in ("--cfg", f'feature="{name}"')]
    with fresh_source(job.revision) as folder:
        version = subprocess.check_output(["rustc", "--version"], text=True).split()[1]
        run = subprocess.run(
            ["rustc", *settings, "--target", job.target, *flags, "lib.rs"],
            cwd=folder, capture_output=True, timeout=60,
        )
    outcome = "passed" if run.returncode == 0 else "error"
    if run.returncode == 1 and re.search(rb"error\[E\d+\]", run.stderr):
        outcome = "failed"
    return Result("rustc", version, settings, outcome)

export(builds, head, bases, check)
```

The example assumes the named target is installed. Implement `fresh_source` in the build service. Pass the clean checkout's full commit ID as `head`. Map every best merge base's full ID to the original bytes of its `harness/declared.toml` in `bases`. Use the existing directory `$(git rev-parse --absolute-git-dir)/harness/builds` as `builds`. For other projects use the appropriate compiler name (`rustc`, `go` or `tsc`), its numeric version and the same ordered list of settings on each side. Leave the target and options out of that list. Check the toolchain first and distinguish compiler rejections from missing tools and incomplete runs. The runner relies on this job to report the commands and outcomes truthfully.

Run `harness verify builds measures` in the clean checkout. It reads `targets.json` without executing project commands. The runner calls a failure new only if every base passed. The profile keeps older failures. Missing results, conflicting declarations and different compiler versions or settings leave the comparison open. A conflicting target does not prevent other valid targets from running. An interrupted export leaves `targets.pending` until the next successful export.

## Check whether two builds produce identical files

List the final files you want to compare at the top of `harness/declared.toml`, before the first table. Use a stable target and output name.

```toml
reproducible = ["linux/app.zip", "mac/app.tar"]
```

For each commit, build the same package twice from clean sources. Use a different directory, user and start time for the second build. Keep the compiler, version, settings and target fixed. A trusted build job supplies the files for the current commit and each best merge base. Keep a separate regular file for every output until the comparison ends. A missing pair leaves that package open.

Use trusted copies of [the helper](../../tools/repeat_builds.py) and [the writer](../../tools/build_reports.py) together outside the checkout with Python 3.11 or newer. This example assumes the build service supplies a function called `clean_builds`. Each result describes one completed build. The service must verify the revision, input tree, output path and build conditions. Give each run, directory and user a consistent identifier within the pair. Keep credentials and personal information out of those values.

```python
from repeat_builds import Build, export

def packages():
    for job in clean_builds([head, *bases]):
        yield Build(
            revision=job.commit,
            item="linux/app.zip",
            path=job.package_path,
            run=job.run_id,
            root=job.directory_id,
            user=job.builder_id,
            started_ns=job.started_ns,
            elapsed_ns=job.elapsed_ns,
            compiler="rustc",
            version=job.compiler_version,
            settings=["--release", "--target", "aarch64-unknown-linux-gnu"],
        )

export(builds, head, bases, packages)
```

Use strings for identifiers and an ordered list of settings covering the whole recipe. Include packaging tools and options if they affect the output. Use a numeric version string and positive integer nanoseconds for the start and duration. Pass the current full commit ID as `head`, a list of full best merge base IDs as `bases`, and the checkout's existing `$(git rev-parse --absolute-git-dir)/harness/builds` directory as `builds`. Supply both copies of each completed package. The example supplies only the Linux file, so the Mac file stays open.

The helper hashes each file with SHA-256. It accepts nonempty files up to 4 GiB each. It replaces the run, directory and user identifiers with numbers local to the pair. An interrupted export leaves `repeat.pending` until the next successful export.

Run `harness verify builds measures` in the clean checkout. It compares the two digests for each revision in `repeat.json`. A 1 means the two outputs matched and a 0 means they differed. The check reports a drop from 1 at every base to 0 now. The profile keeps the other values. A change to the recorded settings leaves the comparison open. A new output starts counting once all the best merge bases list it. The check relies on the builder for the actual conditions and covers only the pairs it tested.

## Check which files a build uses

List the project files a step may read in `harness/declared.toml`. Keep the paths sorted and distinct. An empty list means the step should read no project inputs. Use letters, digits, dot, underscore, plus and dash for the step and each path component. Use slashes between components. Avoid a leading dash, absolute paths and dot segments.

```toml
[[build_input]]
step = "package"
inputs = ["src/app.py", "version.txt"]
```

The check uses the list that all best merge bases agree on. A changed list starts counting after it reaches the base. Another step can still give a result when one list is missing or disputed.

Use trusted copies of [the input helper](../../tools/build_inputs.py) and [the writer](../../tools/build_reports.py) with Python 3.11 or newer outside the checkout. The build service supplies `complete_project_reads` in this example. It must observe all file reads of a successful build, including subprocesses, and resolve them to the original project files. Exclude toolchain files outside the project and files created by the step. Stop on ambiguous paths or incomplete records. A compiler dependency list alone may miss reads.

```python
from build_inputs import Step, export, reads

def records():
    for revision in dict.fromkeys([head, *bases]):
        files = complete_project_reads(revision, "package")
        yield Step(revision, "package", settings, reads(files))

export(builds, head, bases, records)
```

Pass full commit IDs for the clean checkout and its best merge bases as `head` and `bases`. Use the existing directory `$(git rev-parse --absolute-git-dir)/harness/builds` for `builds`. Set `settings` to an ordered list of strings describing the target, toolchain versions, options and recipe. Leave out paths specific to a run and all secrets. An interruption leaves `inputs.pending` until the next successful export.

When complete reads are unavailable, use `omissions(candidates, build)` from the same helper in place of `reads(files)`. Give it project paths and a function that builds a fresh disposable copy of that revision on every call. A call with `None` builds the complete tree. A call with a path omits only that file. Return the complete normalized output as nonempty bytes, including member names for archives. If a failed build unambiguously identifies the removed file, raise `Missing(path)` from the helper. Let other errors stop the export. The helper repeats every build including the baseline and rejects inconsistent results.

Run `harness verify builds measures` in the clean checkout. It reads `inputs.json` without executing the build. Complete records can reveal an undeclared read or a declared file that went unused in this run. Omission trials can show a changed build, but cannot establish that a file was never read. The report keeps that gap visible. It compares each step and file with earlier results gathered the same way. A problem already present at any base stays in the profile.

## Check whether setup changes anything the second time

Name each setup in `harness/declared.toml`. List only the restarts you expect on every run. Use distinct names in sorted order. The runner uses the declaration that every best merge base agrees on. A new exemption in the change cannot silence its own warning.

```toml
[[setup]]
step = "prepare"
allow_restarts = ["worker"]
```

Use trusted copies of [the setup helper](../../tools/setup_runs.py) and [the writer](../../tools/build_reports.py) outside the checkout with Python 3.11 or newer and Git. The build service must supply a fresh, isolated instance for each job and reuse that instance for both passes. Run the same setup with the same settings on each pass. Raise an error on failure, incomplete output or a change outside the supported scope.

```python
from setup_runs import Job, Snapshot, export, file

def jobs():
    for revision in dict.fromkeys([head, *bases]):
        with fresh_instance(image_sha256, revision) as instance:
            def run(instance=instance):
                restarts = instance.apply_setup()
                files = {
                    path: file(contents, mode)
                    for path, contents, mode in instance.regular_files()
                }
                return Snapshot(files, restarts)

            yield Job(revision, "prepare", settings, image_sha256, run)

export(builds, head, bases, jobs)
```

In this example the service implements `fresh_instance`, `apply_setup` and `regular_files`. Return a complete snapshot of the managed regular files after each successful pass. Each file has a relative path, contents as bytes and an integer mode. Return distinct restart names for that pass. Keep the scope fixed across revisions. Use the same naming rules as for build inputs. The comparison covers file additions, removals, content, executable bits and reported restarts. It cannot verify service state, ownership or other permission bits. An allowed restart never hides a file change.

Pass the starting image's lowercase SHA-256 digest and an ordered list of settings covering the environment, scope and setup options. Supply the full commit ID of the clean checkout and the list of full best merge base IDs. Use its existing `$(git rev-parse --absolute-git-dir)/harness/builds` directory as `builds`. The helper compares numbered temporary files containing digests and executable bits. It publishes only the changes and comparison metadata. If the job stops early, `setup.pending` blocks the previous report.

Run `harness verify builds measures` in the clean checkout. It reads `setup.json` without executing setup. Each warning names the job, action and item and shows the number of unapproved changes on the second pass. Earlier changes stay in the profile. A missing result or a different starting image or settings leaves that comparison open.

## Check a saved plan for proposed data loss

Name a plan and classify each resource type the plan may delete. Include the provider host, namespace, provider and type. Keep the entries sorted and distinct. Use the same step name across revisions.

```toml
[[plan]]
step = "preview"
kinds = [
  "stateful/registry.example.org/core/data/demo_db",
  "stateless/registry.example.org/core/data/demo_node",
]
```

Only classifications already present at every best merge base count. A change to the list cannot exempt the proposal that introduces it. An unknown type leaves a gap for that type. Other agreed classifications still count.

Use a trusted planning service and trusted copies of [the plan reader](../../tools/plan_changes.py) and [the writer](../../tools/build_reports.py) with Python 3.11 or newer. Keep the saved plans, state and [Terraform JSON](https://developer.hashicorp.com/terraform/internals/json-format) private. Supply the JSON as bytes. Never put it in a build log or commit it to the repository.

```python
from plan_changes import Plan, export

def proposals():
    for revision in dict.fromkeys([head, *bases]):
        job = full_plan_for(revision)
        yield Plan(
            revision, "preview", settings, job.json_bytes,
            job.starting_state_sha256, job.scope, job.owner_decisions,
        )

export(builds, head, bases, proposals)
```

The service implements `full_plan_for`. Verify the revision and the complete scope outside the change. Send `"full"` only for an unrestricted plan. Use the lowercase SHA-256 digest of the starting state, or `"empty"` for a verified empty state with no prior state in the report. Include workspace, environment and planning options in the ordered list of settings. Use the full commit IDs for the clean checkout and its best merge bases. Pass the existing directory `$(git rev-parse --absolute-git-dir)/harness/builds` as `builds`.

The reader supports complete, successful Terraform 1.x plans in JSON format 1.2. It matches the tool version, previous state and settings across revisions. It reads the proposed resource actions and treats either replacement order as a replacement. For a move within the root module and the same resource type, it compares prior values at the original address. The proposed action still names the destination. A move without a deletion stays quiet. Moves across modules or resource types leave the comparison open. The report identifies a resource by a digest of its provider, type, address and any deposed object key. Use `identity(change)` from the helper on a resource change in the trusted service to locate it.

By default supply an empty tuple of decisions. Only the owner can authorize a destructive action. If an owner decision service is available, authenticate its records separately. Supply an `Approval` only for the exact revision, step, SHA-256 of the JSON bytes, item digest and action (`delete` or `replace`). The helper checks these fields. The service must verify who made the decision. An approval field in the proposed plan itself has no effect.

Run `harness verify builds measures` in the clean checkout to read `plans.json`. New unapproved deletions and replacements of stateful resources appear separately. Existing problems remain in the profile. No command in this check applies a plan. An interrupted export leaves `plans.pending` until the next successful export.

## Changes outside the project

Run `harness verify builds measures` with the scheduled builds step to read an existing [read-only refresh report](../../tools/refresh.py) and a separate inventory. This check is optional. It never contacts a provider. The project needs a trusted service that can supply this evidence.

Declare the scope in `harness/declared.toml` before the change.

```toml
[[drift]]
step = "archive"
ignore = ["registry.example.org/core/data/demo_row/counter"]
```

Each entry in the sorted `ignore` list names a provider, type and top-level field that changes routinely. Only exceptions present at every best merge base count. An exception cannot hide a missing resource or an extra item.

The service must match the checkout, workspace, complete read-only refresh and inventory before supplying results. Use the same ordered settings, including workspace, provider versions and scope, across revisions. Use Python 3.11 or newer. Keep all raw reports private. Never pass provider credentials to the runner.

```python
from refresh import Sample, export

def samples():
    for revision in dict.fromkeys([head, *bases]):
        job = full_refresh_for(revision)
        yield Sample(
            revision, "archive", settings, job.json_bytes,
            "full-refresh", job.valid_until, job.inventory, job.tickets,
        )

export(builds, head, bases, samples)
```

As for saved plans, `builds` is the existing directory `$(git rev-parse --absolute-git-dir)/harness/builds`. The service implements `full_refresh_for`. Supply full commit IDs. Use only a complete Terraform 1.x refresh-only report in JSON format 1.2. The helper uses the report timestamp and an exclusive expiry in Unix seconds set by the source. It reads reported changes and removals, never proposed configuration changes. An update without a comparable field leaves the report pending.

An `Inventory` is an authenticated comparison from the same observation. It must carry the revision, step, settings tuple, SHA-256 of the refresh bytes, observation and expiry seconds, completeness flag and tuple of extra resources. Each extra uses the same identity fields as a managed Terraform resource, without a change block. If the provider cannot list everything in scope, pass `None`. A missing or mismatched inventory leaves that part open. Confirmed changes to managed resources still appear.

Supply an empty tuple of tickets unless a separate service authenticates a current ticket. Each `Ticket` names the revision, step, `source_digest(sample)` and the exact change string from `observe(sample)`. Never treat an annotation in the proposed configuration as a ticket. The runner reports one finding per unticketed resource. Use `identity` from the saved plan helper in the trusted service to locate it.

See [the local trial and its limits](../research/refresh.md).

## Review an OpenAPI document

Run `harness verify measures` to check an OpenAPI 3 document such as `openapi.yaml`. The runner reads the file locally. It makes no requests to the described service.

For a new operation, the report points out a GET with a request body, a missing 4xx response, or a path segment that starts with a familiar action such as `createOrder`. A status such as `404` or the range `4XX` documents a client error. The word list can miss a verb or mistake a noun for a verb. The check compares methods and paths with the earlier document. Renaming a parameter from `{code}` to `{id}` leaves the operation unchanged.

A separate level describes each document. One path starts at 0. More than one path gives level 1. More than one of GET, POST, PUT, PATCH and DELETE gives level 2 when the preceding condition holds. A GET with a body does not count towards this step. Adding a declared response link gives level 3. This checklist cannot establish whether the methods or links do what a client expects.

The level carries no pass or fail mark. With twenty earlier recorded levels for the same file, the report shows the difference from their mean. Only full scheduled runs save readings to this history. A missing earlier document or an unread reference can leave a comparison open.

The reader treats ambiguous link targets as unknown. Even quoted IDs such as `"7"` or `"true"` may be indistinguishable from numbers or Boolean values after parsing.

## Check whether existing clients can still use an interface

Run `harness verify measures` and look for breaking contract changes in the profile. The runner compares OpenAPI 3, GraphQL and Protocol Buffers files against the common history of the change. It reads local files only.

- For OpenAPI, the check compares methods and paths as written. Earlier requests should still fit. For example, adding a required request field can break a caller. On the way back, a new response should still fit the earlier client. A removed field, even an optional one, can matter to code that reads it. Simple limits, lists, allowed values and local schema references are supported.
- For GraphQL, the check compares named types, fields, arguments and their list and null rules. A new required argument with a default can still be omitted.
- For Protocol Buffers, it checks for removed names, changed field numbers and types, reused reserved message numbers and changed methods. A generated client can lose a name even if the data can still be decoded.

These are estimates. The check cannot establish what clients actually send or use. External references, alternative schemas such as `oneOf`, changed GraphQL roots, incomplete documents and missing history can leave the result open. Each finding points to a line in the current file. A short identifier keeps decisions about different fields separate without copying their contents.

A current [tool report](#bring-a-report-into-the-measures) can confirm a finding. For Buf, supply a file such as `changes.buf.txt` with the JSON lines from `buf breaking --error-format json`. The reader recognizes field deletions and simple type changes. For Rust, place `changes.semver.txt` beside the crate manifest. The separate public interface check reads the plain standard output of cargo-semver-checks 0.52 for removed public functions in `src/lib.rs`. A Go listing such as `changes.apidiff.txt` belongs beside the Go files for its package. The runner does not launch these tools.

## Keep stored messages readable

Use `harness verify measures` to check a declared message family. For example, a consumer that reads saved events needs to handle every older format.

```toml
[[message]]
name = "events"
path = "events.avsc"
level = "backward-transitive"
retained = ["releases/v1.avsc"]
stored = true
```

The previous version is the copy of `path` at the merge base. List additional earlier files in `retained`, oldest first. The runner reads those files from the merge base too. Here version 1 is the retained file, version 2 is the previous version and version 3 is the proposed change. Missing history can leave the result open. An earlier declaration of the same name takes priority over a change to it.

- `backward` checks that new readers accept older messages.
- `forward` checks that older readers accept new messages.
- `full` checks both directions.
- Add `-transitive` to any level to compare every pair of retained versions. Setting `stored = true` also applies that rule. Otherwise the check compares only the previous and proposed versions.

For self-contained `.proto` messages, the check compares field numbers, declared types and cardinality. It follows local message types, maps and open enums. Unresolved imports and `oneof` groups leave the check open. A field that disappears can still be skipped when reading the data. A number change under the same name is a failure. The separate client check also covers callers that still use a removed name.

For `.schema.json`, the runner compares simple object properties, required fields, arrays, scalar types, bounds and choices. It cannot determine compatibility for all JSON Schemas. Use a valid synthetic example to demonstrate a break the structural check cannot decide.

For Avro records (`.avsc`), use [the report helper](../../tools/message_checks.py) with Apache Avro 1.12.1 in a trusted step. It takes exact file bytes for the writer and reader, in that order. Write one line for each distinct ordered pair. For example, a backward check between two versions uses `avro(previous, current)`. A full comparison also needs `avro(current, previous)`.

```python
from message_checks import avro

with open("changes.messages.txt", "w", encoding="utf-8") as report:
    report.write(avro(previous, current))
```

The same helper offers `rejected(writer, reader, example)` with jsonschema 4.25.1 for a JSON Schema 2020-12 counterexample. It produces a line only if the writer permits the example and the reader rejects it. Only use synthetic data. Reports contain version identifiers, input hashes and outcomes. Supply the completed `.messages.txt` file through [tool reports](#bring-a-report-into-the-measures) in the same verification run. Missing, duplicate or unmatched Avro evidence cannot confirm a passing comparison.

### Check test responses against a local API description

Run `harness verify measures` with an OpenAPI 3 document and test files in the project. A change to a required field can leave a test returning the old field even when the test file stays the same. The report points to the test call. It leaves out the response body and address.

The check reads selected JSON replies in Python (responses, requests_mock and respx), TypeScript (nock and MSW) and Go (gock and httpmock). It matches the method and path, then chooses the exact response status before a status class or default. A documented error response uses its own schema. Hosts, server prefixes and query strings do not decide which operation to use.

Use this as a prompt to review the test. The reader recognizes specific call spellings and simple types, required fields, string choices, closed objects, integer bounds and array lengths. It cannot verify runtime bindings. Aliases and wrappers can go unnoticed. An ambiguous operation or an expression in a recognized reply leaves a gap. The check runs no test code and makes no service requests.

### Compare two public API descriptions

A trusted build can write a tracked `*.operations.json` file for each public interface. Regenerate it with each relevant change. Use a project-relative path to an OpenAPI 3 document from the same revision. The language can be `rust`, `python`, `typescript` or `go`.

```json
{
  "language": "python",
  "contract": "openapi.json",
  "prefix": "/v1",
  "common": {"metrics": true, "logs": true},
  "operations": [
    {"method": "GET", "path": "/books/:id", "signals": {"traces": true}}
  ]
}
```

With `harness verify measures` the first check compares the list with the document in both directions. The example matches a declared GET on `/v1/books/{number}`. The prefix applies once to each listed path. Literal segments, method and trailing slash matter. Duplicate normalized paths for the same method leave a gap.

The second check uses the same public operations. A true value under `common` covers the whole application. Otherwise record each signal on the operation. Use false for a known omission. Leave out an uncertain value so it stays unknown. The example covers all three signals.

Use one list per language and contract. Keep its file name stable across revisions. Removing a list, changing the paired document or changing the language leaves a gap in the comparison. Use whole path segments for parameters. A segment such as `:id.json` needs a manual comparison.

These comparisons describe only the supplied files. The runner cannot tell if a build regenerated the list, which operations the running program serves or whether monitoring events arrive. It does not start the build or contact a service.

### Count service neighbors

Describe logical services and their calls in `harness/declared.toml`. Use a unique short name for each service. Name every destination in its own service entry.

```toml
[[service]]
name = "orders"
calls = [{ to = "stock" }, { to = "catalog", optional = true }]

[[service]]
name = "stock"
calls = [{ to = "orders" }]

[[service]]
name = "catalog"
```

With `harness verify measures` the profile shows three counts per service. Here orders receives calls from one neighbor, calls two and exchanges calls with one. Optional calls count. Repeated calls and calls within one service add nothing. The comparison uses the service name at each revision. A renamed service has no earlier count under its new name.

The model covers only declared calls. A missing destination or a duplicate service name leaves the counts unknown.

### Waiting calls and SQL ownership

A call waits for a response unless it sets `asynchronous = true`. In the example above, orders and stock can wait on each other. If stock sends a message and continues, write `calls = [{ to = "orders", asynchronous = true }]` instead. Both services still count as neighbors. An optional call that waits can still take part in a cycle.

To check table ownership, add `sql_root` to each service that creates or uses tables. Give each a separate directory relative to the project root, such as `sql_root = "db/stock"`. Include both the table definitions and queries in the indexed files. A simple `CREATE TABLE stock.items` in that directory identifies the owner. A query in another service's directory that reads or writes `stock.items` appears at its first use. The check compares unquoted names including the schema. It does not resolve a database search path.

The check reads static `.sql` files. Overlapping directories, missing files, unsupported definitions, uncertain owners and changes to existing directory assignments leave a gap in the report. With no SQL directories on either side, only waiting calls are checked. Neither check connects to a service.

### Time left after retries

The optional report shows the time left in milliseconds for each declared call that waits. Set `deadline_ms` on the calling service. A call such as `{ to = "stock", timeout_ms = 3000, tries = 3, wait_ms = 200 }` allows three attempts including the first and 200 milliseconds of total delay. A caller with 5,000 milliseconds has 4,200 milliseconds too little. The report marks a new call with a shortfall or an existing call whose time left went from zero or positive to negative. If all calls send messages without waiting, this check does not apply.

Use `shared_deadline = true` only if the caller's deadline stops all attempts and delays. The time left then bottoms out at zero. For one attempt the wait defaults to zero. Missing waits for repeated attempts, duplicate synchronous calls to the same destination and unknown destinations leave the comparison open. These values describe settings. They do not measure actual response times.

### How retries multiply calls

Add `entry = true` to each service that can start a request. The optional report compares each starting service and destination separately. For example, on a chain of three calls, `retries = 3` on each link allows four attempts per call. The last service can receive 64 calls for each one it would receive without retries.

Use `tries` for the total attempts or `retries` for additional attempts. If both appear they must agree. Set `multiplicity` for repeated invocations before retries. It defaults to one. The deadline check also accepts `retries`. It leaves repeated invocations open because their order is unknown.

A destination may set `retry_budget` to cap additional attempts across all its callers for one starting request. This cap leaves the first attempt for every invocation intact, including invocations caused by earlier retries. When several paths reach one service, the report adds their calls before dividing by the total without retries. It compares the ratio with the same pair at each earlier revision.

The calculation assumes every listed call happens, including optional calls and messages. A reachable cycle, unknown attempt count or excessive product leaves that part of the result open. The numbers describe a possible load under the declared settings. They do not measure traffic.

### Availability of a request

Set `entry = true` on a starting service. Its `availability` is the promised share of requests it answers on its own. Set `availability` on each required dependency too, using a fraction strictly between zero and one. For a service with more than one replica, declare `replicas` and set `independent_replicas` to true for independent failures or false for shared failures. The entry share already covers the entry's replicas.

To give the starting service a target, add a limit to `harness/declared.toml`.

```toml
[[limit]]
row = "availability-bound"
place = "orders"
unit = "share"
value = 0.999
```

The optional report multiplies the entry share by the share for every distinct required dependency, assuming services fail independently. Two services at 99.9% each give about 99.8% together. Multiple paths to the same database count once. An optional path adds nothing. With independent replicas, the dependency works if at least one replica works.

A named target takes precedence over `*` in the same revision. The comparison keeps earlier requirements. A removed entry with a target leaves a gap. Rounding near the target can leave a comparison undecided. Without a target, a newly required dependency prompts a question. The estimate describes the model and does not measure uptime.

### Critical paths

Use `role = "critical"` to start a critical path. The optional report follows required calls from these starting services. It leaves out optional links, services marked `role = "development"` and callers outside those paths.

The report names a service if removing it would split the remaining graph, ignoring the direction of calls. Replicas of the same logical service do not add another path. A service marked `stateful = true` also appears if it has one replica or if its replicas occupy one declared zone. A missing replica count means one. Set `zones` to the number of zones its replicas occupy. With multiple replicas and no zone count, only the replica count is checked. Removing a known zone count leaves the comparison open.

These are properties of a declared model. They do not prove that the deployed system would fail.

### Costs per request

Use `entry = true` for the starting service. Set a price on each service that charges per call, including the entry if appropriate. This example uses a fictional currency.

```toml
[[service]]
name = "orders"
entry = true
calls = [{ to = "quote", multiplicity = 3, tries = 2 }]

[[service]]
name = "quote"
price = { currency = "XYZ", unit = "call", micros = 7 }
```

The optional report gives a maximum of 42 millionths of XYZ per request. Each of three invocations can make two attempts at seven millionths each. The same retry budgets apply as above. The calculation counts every listed path, including optional calls. It includes a priced entry once.

Use three uppercase letters for a currency. Each entry and currency gets its own total. A new finite total has no earlier amount to compare. Set `multiplicity = "unbounded"` only for an explicitly unlimited loop. The report shows `unbounded` as one where such a loop reaches a positive price and zero for a finite total. A new unbounded charge is flagged even on a newly declared path.

Specify a positive `multiplicity` and an attempt count on every paid path. A missing bound, a cycle with uncertain cost, an unknown unit or overflow can leave a total open. A removed price on a reachable service also leaves a gap unless another path already proves the total unbounded. The report uses only the supplied model. It neither looks up prices nor makes calls.
