//! A project file that this runner cannot read while it pins another runner version.
//!
//! A newer runner adds keys to `harness/project.toml`, and an older binary refuses each key it
//! does not know. `doctor` then reads only `[project] runner_version` and the `[harness]` source
//! keys from the raw TOML, so it can still name the runner to install.

use std::path::Path;

use crate::config::project::{FILE, Project};
use crate::exit::ExitCode;

/// What `doctor` prints when the project file does not load and pins another runner.
#[derive(Debug)]
pub(super) struct Gap {
    /// The lines of the full report.
    pub(super) lines: Vec<String>,
    /// The one line of `doctor --quiet`.
    pub(super) quiet: String,
}

impl Gap {
    /// The exit code of either report.
    pub(super) const CODE: ExitCode = ExitCode::Environment;
}

/// The report when the project file does not load and pins a runner version other than
/// `running`. `None` when the file loads, has no readable pin, or pins `running`: the normal
/// report or error then stands.
pub(super) fn report(root: &Path, running: &str) -> Option<Gap> {
    let error = Project::load(root).err()?;
    let text = std::fs::read_to_string(root.join(FILE)).ok()?;
    let raw: toml::Table = toml::from_str(&text).ok()?;
    let key = |table: &str, name: &str| {
        raw.get(table)
            .and_then(|value| value.get(name))
            .and_then(toml::Value::as_str)
            .map_or_else(String::new, |value| value.trim().to_owned())
    };
    let pinned = key("project", "runner_version");
    let pinned = pinned.trim_start_matches('v');
    if pinned.is_empty() || pinned == running {
        return None;
    }
    // The file does not load, so the pin may hold anything: print only a plain version.
    let pinned = if plain_version(pinned) {
        pinned
    } else {
        "(not a plain version)"
    };
    let order = match (numbers(running), numbers(pinned)) {
        (Some(have), Some(want)) if have < want => "<",
        (Some(have), Some(want)) if have > want => ">",
        _ => "differs from",
    };
    let install = install_command(
        &key("harness", "template_repo"),
        &key("harness", "runner_rev"),
        pinned,
    );
    let reason = error.to_string();
    let reason = reason.lines().next().unwrap_or_default();
    Some(Gap {
        lines: vec![
            format!(
                "BLOCKER runner: installed {running} {order} pinned {pinned}; this runner cannot \
                 read {FILE} ({reason})"
            ),
            format!("fix: {install}"),
            "Then run `harness doctor` again.".to_owned(),
        ],
        quiet: format!(
            "doctor: BLOCKER runner installed {running} {order} pinned {pinned}; fix: {install}"
        ),
    })
}

/// Letters, digits and `.-+` only, such as `0.2.4` or `1.0.0-rc.1`: no shell or terminal
/// control character can reach the printed report or command.
fn plain_version(version: &str) -> bool {
    !version.is_empty()
        && !version.starts_with('-')
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c))
}

/// `1.2.3` as numbers; `None` for any other form, such as a pre-release suffix.
fn numbers(version: &str) -> Option<Vec<u64>> {
    version.split('.').map(|part| part.parse().ok()).collect()
}

/// The local install command of the pinned runner: a clone of the template repository at the
/// pinned commit or tag, built with `cargo install --path`, else a pointer to the install
/// guide. `cargo install --git` cannot clone a SHA-256 repository, so the command clones with
/// git, as the CI install does.
fn install_command(repo: &str, rev: &str, version: &str) -> String {
    let plain = |value: &str| {
        !value.is_empty()
            && !value.starts_with('-')
            && value
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-/:@+~".contains(c))
    };
    if !plain_version(version) {
        return "install the pinned harness as the template README says, under \"Install\""
            .to_owned();
    }
    if !plain(repo) {
        return format!("install harness {version} as the template README says, under \"Install\"");
    }
    let at = if plain(rev) {
        rev.to_owned()
    } else {
        format!("v{version}")
    };
    format!(
        "git clone --quiet {repo} harness-src && git -C harness-src checkout --quiet --detach {at} \
         && (cd harness-src/runner && cargo install --locked --path . --bin harness)"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    fn project(fixture: &Fixture, extra: &str) {
        fixture.write(
            FILE,
            &format!(
                "version = 1\n[project]\nrunner_version = \"9.1.0\"\n[workspace]\nvcs = \"none\"\n\
                 [harness]\ntemplate_repo = \"https://example.com/template.git\"\n{extra}\
                 [ci]\nnew_key_from_a_newer_runner = 1\n"
            ),
        );
    }

    #[test]
    fn an_unreadable_file_names_the_pinned_runner_and_its_install() {
        let fixture = Fixture::new("doctor_version_gap");
        project(&fixture, "");
        let gap = report(fixture.root(), "0.2.2").unwrap();
        let lines = &gap.lines;
        assert!(
            lines[0].starts_with("BLOCKER runner: installed 0.2.2 < pinned 9.1.0;"),
            "{lines:?}"
        );
        assert!(
            lines[0].contains("new_key_from_a_newer_runner"),
            "{lines:?}"
        );
        assert_eq!(
            lines[1],
            "fix: git clone --quiet https://example.com/template.git harness-src && git -C \
             harness-src checkout --quiet --detach v9.1.0 && (cd harness-src/runner && cargo \
             install --locked --path . --bin harness)"
        );
        assert!(
            gap.quiet.contains("installed 0.2.2 < pinned 9.1.0"),
            "{gap:?}"
        );
    }

    #[test]
    fn a_pinned_commit_installs_that_commit() {
        let fixture = Fixture::new("doctor_version_gap_rev");
        let rev = "a".repeat(40);
        project(&fixture, &format!("runner_rev = \"{rev}\"\n"));
        let lines = report(fixture.root(), "9.2.0").unwrap().lines;
        assert!(
            lines[0].contains("installed 9.2.0 > pinned 9.1.0"),
            "{lines:?}"
        );
        assert!(lines[1].contains(&format!("--detach {rev} ")), "{lines:?}");
    }

    #[test]
    fn the_same_version_or_a_readable_file_keeps_the_normal_report() {
        let fixture = Fixture::new("doctor_version_gap_same");
        project(&fixture, "");
        assert!(report(fixture.root(), "9.1.0").is_none());
        fixture.write(
            FILE,
            "version = 1\n[project]\nrunner_version = \"9.1.0\"\n[workspace]\nvcs = \"none\"\n",
        );
        assert!(report(fixture.root(), "0.2.2").is_none());
    }

    #[test]
    fn an_unsafe_source_is_not_printed_as_a_command() {
        assert_eq!(
            install_command("https://x/y.git; rm -rf ~", "", "1.0.0"),
            "install harness 1.0.0 as the template README says, under \"Install\""
        );
        assert!(install_command("https://x/y.git", "--bad", "1.0.0").contains("--detach v1.0.0 "));
    }

    /// The pinned version comes from a file this runner cannot read, so it may hold anything.
    /// Only a plain version reaches the printed shell line; anything else, such as a shell
    /// command after a `;`, prints the README pointer, and the report shows no raw pin.
    #[test]
    fn an_unsafe_pinned_version_is_not_printed_as_a_command() {
        for bad in [
            "9.9.9; touch pwned; #",
            "9.9.9 && id",
            "$(id)",
            "1.0\n\u{1b}[2J",
        ] {
            let command = install_command("https://x/y.git", "", bad);
            assert_eq!(
                command,
                "install the pinned harness as the template README says, under \"Install\"",
                "{bad:?}"
            );
        }
        let fixture = Fixture::new("doctor_version_gap_unsafe_pin");
        fixture.write(
            FILE,
            "version = 1\n[project]\nrunner_version = \"9.9.9; touch pwned; #\"\n\
             [workspace]\nvcs = \"none\"\n[harness]\ntemplate_repo = \"https://example.com/t.git\"\n\
             [ci]\nnew_key_from_a_newer_runner = 1\n",
        );
        let gap = report(fixture.root(), "0.2.2").unwrap();
        for line in gap.lines.iter().chain([&gap.quiet]) {
            assert!(!line.contains("touch"), "{line}");
            assert!(!line.contains("git clone"), "{line}");
        }
    }
}
