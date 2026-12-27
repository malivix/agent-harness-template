//! Helpers for the tests of the structure checks: a workspace fixture and a check run.

use crate::checks::{CheckContext, CheckOutput};
use crate::fixture::Fixture;

type FixtureCheck = fn(&CheckContext<'_>) -> Result<CheckOutput, crate::exit::HarnessError>;

/// One crate of a fixture workspace.
pub(crate) struct Krate<'a> {
    /// The folder, such as `crates/a`.
    pub(crate) dir: &'a str,
    /// The package name.
    pub(crate) name: &'a str,
    /// Manifest text after the `[package]` table, such as a `[dependencies]` table.
    pub(crate) extra: &'a str,
    /// The text of `src/lib.rs`.
    pub(crate) source: &'a str,
}

/// Builds a workspace under the fixture `test`, with `architecture` as its
/// `harness/architecture.toml`.
pub(crate) fn workspace(test: &str, architecture: &str, crates: &[Krate<'_>]) -> Fixture {
    let fixture = Fixture::new(test);
    let members: Vec<String> = crates
        .iter()
        .map(|krate| format!("\"{}\"", krate.dir))
        .collect();
    fixture.write(
        "Cargo.toml",
        &format!(
            "[workspace]\nmembers = [{}]\nresolver = \"3\"\n",
            members.join(", ")
        ),
    );
    fixture.write("harness/architecture.toml", architecture);
    for krate in crates {
        fixture.write(
            &format!("{}/Cargo.toml", krate.dir),
            &format!(
                "[package]\nname = \"{}\"\nedition = \"2024\"\n{}",
                krate.name, krate.extra
            ),
        );
        fixture.write(&format!("{}/src/lib.rs", krate.dir), krate.source);
    }
    fixture
}

/// Runs `check` on the fixture as a full run with no merge base.
pub(crate) fn run(check: FixtureCheck, fixture: &Fixture) -> CheckOutput {
    run_with(check, fixture, &crate::config::project::DEFAULTS)
}

/// As [`run`], with the project file of the fixture.
pub(crate) fn run_project(check: FixtureCheck, fixture: &Fixture) -> CheckOutput {
    let project = crate::config::project::Project::load(fixture.root()).unwrap();
    run_with(check, fixture, &project)
}

fn run_with(
    check: FixtureCheck,
    fixture: &Fixture,
    project: &crate::config::project::Project,
) -> CheckOutput {
    let context = CheckContext {
        reading: None,
        project,
        policy: project,
        root: fixture.root(),
        merge_base: None,
        staged: false,
        ci: false,
        changed_files: &[],
        packages: &[],
        approval: None,
        place: crate::verify::plan::Place::Local,
    };
    check(&context).unwrap()
}
