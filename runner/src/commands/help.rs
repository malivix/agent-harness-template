//! Command help works outside a project and never starts a check.

use super::{ExitCode, HarnessError, Report};
use crate::message;

const OVERVIEW: &str = r"Check a change with the same rules on your machine and in CI.

Usage: cargo xtask <command> [options]
Start with cargo xtask verify

Work on a change
  verify         Run the checks your change needs
  workon         Start a branch in its own folder
  blocked        Record why a specification stops the work
  stats          Compare repairs and waiting time with the previous period

Set up a project
  init           Add the harness to a project
  tools install  Install the versions of tools the project requires
  doctor         Find missing tools and wrong versions
  sync           Update CI files and agent settings
  upgrade        Bring project files up to this program's version

Look closer
  check          Run a single built-in check
  check-harness  Check the harness files
  workspace      List repositories and check where an edit belongs
  version        Show the version and build revision
  help           Show options and examples for a command

Exit codes
  0  Passed                 2  Wrong command line     4  Missing tool or setup
  1  Check failed           3  Invalid settings

Example: cargo xtask help verify
Options: -h, --help for help or --version for the version";

const PAGES: &[(&str, &str)] = &[
    (
        "verify",
        r"Run the checks your change needs.

Usage: cargo xtask verify [<check>...] [options]
       cargo xtask verify --list

Examples
  cargo xtask verify               Check a change before handing it over
  cargo xtask verify links         Run only the links check
  cargo xtask verify --staged      Check what the next commit will contain

Options for checks
  --list             Show project checks and why any would be left out
  --step <check>     Name a check, including one named fast, full or scheduled
  --skip <check>     Omit a check. Repeat for more. Cannot combine with --step
  --pre-commit       Use the checks selected for the commit hook
  --rerun            Ignore earlier passes on the same files
  --no-limit         Try the whole change with verify mutants

Files and repositories
  --staged           Use the Git index
  --all-units        Select every package
  --all-crates       Select every Rust crate
  --repo <name>      Select a workspace repository. Repeat for more
  --all-repos        Include unchanged repositories

Results
  --report-only      Report findings without failing the run
  --color <when>     Terminal color: auto, always or never
  -h, --help         Show this help
  error[<check>]     Blocks the change
  warning[<check>]   Does not block the change
  Logs and results   .artifacts/verify/ or target/quality-report/

Exit codes
  0  Passed or only reported             3  Invalid settings
  1  Failed or missing a required result 4  Missing tool or setup
  2  Wrong command line

CI and older projects
  cargo xtask verify [fast|full|scheduled] --ci [--shard <part>/<parts>]
  --ci               Run the checks for CI
  --shard <k>/<n>    Run part k of n for checks that support splitting
  --from-base        Use the base revision for the CI comparison",
    ),
    (
        "check",
        r"Run one built-in check and show its findings.

Usage: cargo xtask check <check>
Example: cargo xtask check links

Options
  Use the built-in name, even if the project calls it something else.
  -h, --help  Show this help",
    ),
    (
        "check-harness",
        r"Check the files that define how the harness works.

Usage: cargo xtask check-harness
Example: cargo xtask check-harness

Options
  -h, --help  Show this help",
    ),
    (
        "doctor",
        r"Find missing tools and wrong versions.

Usage: cargo xtask doctor [--quiet]
Example: cargo xtask doctor --quiet

Options
  --quiet  Print only problems
  -h, --help  Show this help",
    ),
    (
        "tools",
        r"Install the tool versions the project requires.

Usage: cargo xtask tools install [options]
Example: cargo xtask tools install --tier fast

Options
  --tier <name>       Install for fast, full or scheduled
  --skip-scheduled    Leave out tools used only by scheduled checks
  --timeout-s <secs>  Set the time limit in seconds. Use this option last
  -h, --help  Show this help",
    ),
    (
        "workon",
        r"Start a branch in its own folder, list folders or remove one.

Usage: cargo xtask workon [<repo>] <type>/<name> [--from <ref>]
Example: cargo xtask workon feat/retry

Options
  --from <ref>     Start from this revision
  --list           List existing work folders
  --remove <type>/<name>         Remove a branch's work folder
  --remove <repo> <type>/<name>  Remove it from a workspace
  -h, --help  Show this help",
    ),
    (
        "blocked",
        r#"Write a report when a specification prevents a correction.

Usage: cargo xtask blocked "<reason>"
Example: cargo xtask blocked "The rule conflicts with the documented limit"

Options
  -h, --help  Show this help"#,
    ),
    (
        "init",
        r"Set up the harness in this project.

Usage: cargo xtask init [options]
Example: cargo xtask init --layout folder

Options
  --layout <kind>  Choose folder, repo, monorepo or multi-repo
  --packs <a,b>    Choose language packs
  --vcs <name>     Choose git or none
  --name <name>    Set the project name
  --owner <login>  Set the GitHub owner
  --from <dir>     Read template files from a folder
  --yes            Continue without a prompt
  -h, --help  Show this help",
    ),
    (
        "sync",
        r"Update generated CI files and agent settings.

Usage: cargo xtask sync [--pinned | --check [--fail-held]]
Example: cargo xtask sync --check

Options
  --pinned     Write the workflows for a pinned runner
  --check      Compare generated files without writing them
  --fail-held  With --check, also fail for settings held back
  -h, --help  Show this help",
    ),
    (
        "upgrade",
        r"Bring the project files up to this program's version.

Usage: cargo xtask upgrade [--from <dir> | <dir>] [--packs <a,b> | --check]
Example: cargo xtask upgrade --check

Options
  --from <dir>  Read the template from a folder
  --packs <a,b> Choose language packs
  --check       Check for changes without writing them
  -h, --help  Show this help",
    ),
    (
        "workspace",
        r"List repositories or check where an edit belongs.

Usage: cargo xtask workspace list | check-edit <path>
Example: cargo xtask workspace list

Options
  list               Show repositories and inherited files
  check-edit <path>  Check the file against workspace rules
  -h, --help  Show this help",
    ),
    (
        "stats",
        r"Compare repairs and waiting time with the previous period.

Usage: cargo xtask stats [--since <date>]
Example: cargo xtask stats --since 2026-01-01

Options
  --since <date>  Start at this date in YYYY-MM-DD form
  -h, --help  Show this help",
    ),
    (
        "version",
        r"Show the installed version and build revision.

Usage: cargo xtask version
Example: cargo xtask version

Options
  Use --version in place of version for the same result.
  -h, --help  Show this help",
    ),
    (
        "help",
        r"Show a command's options and examples.

Usage: cargo xtask help [<command>]
Example: cargo xtask help verify

Options
  Leave out the command for a list of commands.
  -h, --help  Show this help",
    ),
    (
        "adapter",
        r"Answer a check request from the runner.

Usage: cargo xtask adapter <name> | mark <file>
Example: cargo xtask adapter coverage

Options
  The runner supplies HARNESS_REQUEST for a named adapter.
  mark <file>  Read the marks for a check
  -h, --help  Show this help",
    ),
];

/// A command with no close match still points to the list.
pub(super) fn unknown(word: &str) -> HarnessError {
    let names = PAGES
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| *name != "adapter");
    let mut hints = Vec::new();
    if let Some(near) = message::near(word, names) {
        hints.push(format!(
            "a command with a similar name exists: `cargo xtask {near}`"
        ));
    }
    hints.push("see all commands: `cargo xtask --help`".to_owned());
    let fact = format!("no such command: `{word}`");
    HarnessError::Usage(message::wrong_command(&fact, &hints))
}

/// Both spellings of help use the same text.
pub(super) fn page(command: Option<&str>) -> Result<Report, HarnessError> {
    let text = match command {
        None => OVERVIEW,
        Some(word) => PAGES
            .iter()
            .find(|(name, _)| *name == word)
            .map(|(_, text)| *text)
            .ok_or_else(|| unknown(word))?,
    };
    let mut lines: Vec<_> = text.lines().map(str::to_owned).collect();
    if command == Some("check") {
        lines.extend([String::new(), "Built-in checks".to_owned()]);
        lines.extend(
            crate::checks::CHECKS
                .iter()
                .map(|entry| format!("  {}", entry.id)),
        );
    }
    Ok(Report::text(lines, ExitCode::Success))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{doctor, init, stats, sync, tools_install, upgrade, verify, workon};

    #[test]
    fn help_covers_the_options_of_the_commands() {
        let usage = [
            ("doctor", doctor::USAGE),
            ("workon", workon::USAGE),
            ("tools", tools_install::USAGE),
            ("init", init::USAGE),
            ("stats", stats::USAGE),
            ("sync", sync::USAGE),
            ("upgrade", upgrade::USAGE),
        ];
        let has = |name: &str, flag: &str| {
            let help = page(Some(name)).unwrap().lines().join("\n");
            assert!(
                help.split_whitespace().any(|word| word == flag),
                "{name} lacks {flag}"
            );
        };
        for (name, line) in usage {
            for flag in line
                .split([' ', '[', ']'])
                .filter(|word| word.starts_with("--"))
            {
                has(name, flag);
            }
        }
        for flag in verify::OPTIONS.into_iter().chain(["--repo", "--all-repos"]) {
            has("verify", flag);
        }
        for (name, text) in PAGES {
            assert!(
                text.lines().all(|line| line.chars().count() <= 80),
                "{name}"
            );
            assert!(text.lines().count() <= 45, "{name}");
            if *name != "adapter" {
                assert!(
                    OVERVIEW
                        .lines()
                        .any(|line| line.split_whitespace().next() == Some(name)),
                    "{name}"
                );
            }
        }
    }
}
