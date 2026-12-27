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
# runner_version = "0.4.0"           # `doctor` reports another version, and `verify --ci` refuses it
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
# required_runner = ["ubuntu-latest"]  # labels of the required job alone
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
max_lines = 100                      # QM-96: AGENTS.md and CLAUDE.md
max_safety_lines = 20                # QM-96: the Safety section
max_nested_lines = 40                # QM-96: a nested AGENTS.md
own_deny = []                        # the project's own deny rules for Claude Code, added to the policy's
own_ask = []                         # its own ask rules, added in the same way
sections = [
  { name = "Safety", required = true },
  { name = "Commands", required = true },
  { name = "Where things live", required = true },
  { name = "How to work", required = true },
  { name = "Rules easy to get wrong here", required = false },
  { name = "Done means", required = true },
]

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
# R-11, R-344: a commit that changes one of these needs the trailer. `init` writes an empty list.
harness_change_globs = ["harness/**", "packs/**", "runner/**", ".agents/**", "template/**"]

[git]
hooks_path = ".githooks"             # `doctor` warns when git runs hooks from this tracked folder

[scope]
# Files that mark every unit as changed
build_inputs = ["Cargo.lock", "Cargo.toml", "rust-toolchain.toml", ".cargo/**", "clippy.toml", "rustfmt.toml", "deny.toml", ".config/nextest.toml", ".rustfmt.toml", ".clippy.toml"]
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
# fast_deadline_s = 480              # the time limit of the `[[fast]]` steps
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
setup_fast = []
setup_full = []
tool_install = "shared"              # "shared" | "tier"
schedule = ["17 3 * * *"]            # empty: no scheduled workflow
cache_paths = []
cache_key_files = []
cache_when_changed = []
one_pr_changes = false               # a branch may change the CI setup and the workflow together
rerun_on_review = true
# [[ci.jobs]]
# id = "coverage"
# steps = ["coverage"]
# shards = 1

# [next_ci]                          # proposed `[ci]` values; see "Stage a CI change" in the guide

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

Nearly all new measures are weak today, because none has passed its trial yet. The last lines of a run give only the number of their findings, such as "4 more in the profile". `profile.md` in the run folder names the findings and their places, as far as 200 lines hold them. `profile.json` has every measure with its value, or says why there is none.

Measures of size and shape, such as `function-length`, are only counted: they stand in the last table of `profile.md` and are never called worse. To be told about one, give it your own limit in `harness/measures.toml`. This one names a function that grew, has more than 80 lines and is among the longest 5 % of the project:

```toml
["function-length"]
limit = { kind = "percentile", bad = "above", at = 95, least = 80, over = 50, grown = true }
```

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

- A step of the same run must write the report. A file that lies there from before does not count. It counts again when the pass of its step was reused.
- A SARIF report needs the list `artifacts` with the files that the tool read, or a finding. A linter that read no file would else look clean.
- To tell new findings from old ones, a step of the same run also writes the report of the merge base beside it: `out/lint.base.sarif` for `out/lint.sarif`. Copying it from a cache in that step is fine. Its paths must be relative to the project. Without it each finding is shown as "not known if new".

The adapter `coverage` reads lcov files (`.info`, `.lcov`) and the profile of `go test -coverprofile` (`.out`). It says which changed lines, functions and error paths no test ran. Make the report from the same commit: when its lines are shifted and still fit the file, nobody can see that it is about another one.

The adapter `overlay` reads no report, so its step has no `reports`: it runs the tests itself, in Rust, Go and Python. It does not run tests of TypeScript.

Use the runner version that knows `reports`, because an older one refuses the key.

## Say what only the project knows

- `harness/declared.toml` holds layers, critical functions, services, limits and test systems. A change cannot loosen its own entries.
- `.harness/task.md` holds the task of the change. In a pull request its title and text count when the file is missing.

A row without an entry says that nothing is declared. That is no fault.
