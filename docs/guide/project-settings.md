# Every key of harness/project.toml

`harness init` writes only the values a project sets. The runner uses the defaults below for each key left out.
To change one, add its table and key to `harness/project.toml`. An unknown key is an error.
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
# runner_version = "0.2.3"           # `doctor` reports another version, and `verify --ci` refuses it
packs = []                           # merged by `harness init` and `harness upgrade`
license = ""                         # LIC-01, such as "MIT OR Apache-2.0"
env_prefix = "HARNESS"               # the prefix of project variables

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
rulesets = ["linear-history", "signed-commits"]  # a note for the owner; nothing reads it

[paths]
harness_dir = "harness"
# scratch = ".harness/out"           # a folder in the project; left out: `target` beside a root Cargo.toml, else `.harness/out`
state = ".harness/state"
tools = ".harness/tools"
ledger = ".harness/ledger"
artifacts = ".artifacts"             # verify, bench and blocked run folders
worktrees = ".worktrees"
agent_worktrees = [".claude/worktrees"]
keep_runs = 10                       # run folders kept per kind

[docs]
standards = "docs/standards"
plans = "docs/plans"
decisions = "docs/decisions"
research = "docs/research"
runbooks = "docs/runbooks"
architecture = "docs/architecture/architecture.md"
owner_queue = "docs/owner-queue.md"
agent_files = ["**/AGENTS.md", "CLAUDE.md", ".agents/skills/**/*.md", ".claude/rules/**/*.md"]
link_scope = ["docs/*.md", "docs/standards/**/*.md", "docs/runbooks/**/*.md", "docs/product/**/*.md", "docs/architecture/**/*.md", "docs/decisions/**/*.md", "docs/plans/**/*.md"]
path_extensions = [".md", ".toml", ".rs", ".json", ".yml", ".yaml", ".sh"]
research_recheck_months = 6          # RES-02, QM-98
dependency_cooldown_days = 7         # SEC-06, RES-06, QM-63
plan_stale_days = 14                 # QM-86

[agents]
tools = ["claude", "codex"]
root_map = "AGENTS.md"
claude_file = "CLAUDE.md"
claude_import = "@AGENTS.md"         # first line of CLAUDE.md
# agent_files = ["**/AGENTS.md"]     # replaces `[docs] agent_files`
max_lines = 100                      # QM-96: AGENTS.md and CLAUDE.md
max_safety_lines = 20                # QM-96: the Safety section
max_nested_lines = 40                # QM-96: a nested AGENTS.md
max_rules_lines = 40                 # a .claude/rules file; no check reads it yet
max_how_to_work_steps = 7
own_deny = []                        # the project's own deny rules for Claude Code, added to the policy's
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
branch_types = ["feat", "fix", "chore", "docs", "refactor", "test", "perf", "ci", "build"]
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
# fast_deadline_s = 480              # the time limit of `verify fast`
env_passthrough = []                 # variables a step keeps from the parent environment
one_run_per_step = false             # one run for all changed units instead of one per unit

[doctor]
probes = [["rustc", "--version"]]    # `doctor` prints the first line of each

[quality]
id_prefix = "QM-"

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
