//! The tool pins of the program steps that run (harness.md), in their own file.
//!
//! A program step whose `tool` is set runs only when `.harness/tools/bin/<tool>` of the main
//! checkout reports the version that `harness/tools.toml` of the current checkout pins. A
//! worktree has no tools of its own: `tools install` writes them to the main checkout only. A
//! step whose tool is missing or has another version does not run, and the others do. The run then
//! ends with exit 4, or with 1 when a check failed. A worktree with a different pin needs a separate
//! checkout. A copy on the global `PATH` does not count.
//!
//! A local run may set [`ALLOW_UNPINNED`] to `1` while the pins are not installed. Each such
//! step still runs, and its row says `UNPINNED <tool> <ran> (pin <version>)`, where `<ran>` is
//! the version of the first copy on the `PATH`, so the run is visibly no pinned proof. `--ci`
//! and a CI runner, where `GITHUB_ACTIONS` or `CI` is set, never honour the variable (plan 3
//! decision log, an owner-reversible ruling).

use super::super::tool_probe::{pinned_before, probe_before};
use crate::verify::run_step::Deadline;
use std::collections::{BTreeMap, btree_map::Entry};
use std::ffi::OsStr;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::config::gates::{Action, Step};
use crate::config::tools::{self, Installed, ToolsFile};
use crate::exit::HarnessError;
use crate::message::Unmet;
use crate::verify::plan::{Place, PlannedStep, Verdict};

/// The variable that lets a local run use tools other than the pinned copies.
pub(super) const ALLOW_UNPINNED: &str = crate::config::project::ALLOW_UNPINNED;

/// The install command of a missing or wrong pin.
const INSTALL: &str = "cargo xtask tools install";

/// Whether a run may use a tool other than the pinned copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Policy {
    /// Every tool must be the pinned copy: CI, and a local run without the opt-out.
    Pinned,
    /// A local run with [`ALLOW_UNPINNED`] set to `1`.
    AllowUnpinned,
}

/// The note each step with an unpinned tool prints, by step ID. Empty when every pin holds.
pub type Unpinned = BTreeMap<String, String>;

/// Sets each step whose pin does not hold to [`Verdict::Missing`], or to [`Verdict::Broken`] when it
/// `only_reports`. An error of [`check`] stops the run, but not for a step that only reports.
pub(super) fn check_all(
    (root, tools_root): (&Path, &Path),
    planned: &mut [PlannedStep],
    policy: Policy,
    runtime: &Runtime<'_>,
    only_reports: impl Fn(&Step) -> bool,
) -> Result<Unpinned, HarnessError> {
    let mut notes = Unpinned::new();
    for entry in planned.iter_mut().filter(|entry| only_reports(&entry.step)) {
        match check(
            root,
            tools_root,
            std::slice::from_ref(entry),
            policy,
            runtime,
        ) {
            Ok((found, missing)) => {
                notes.extend(found);
                if let Some(tool) = missing.into_values().next() {
                    let why = format!("{} in {}", tool.fact, tool.place);
                    entry.verdict = Verdict::Broken(why);
                }
            }
            Err(error) => entry.verdict = Verdict::Broken(error.to_string()),
        }
    }
    let gates: Vec<PlannedStep> = planned
        .iter()
        .filter(|entry| !only_reports(&entry.step))
        .cloned()
        .collect();
    let (found, mut missing) = check(root, tools_root, &gates, policy, runtime)?;
    notes.extend(found);
    for entry in planned {
        if let Some(tool) = missing.remove(&entry.step.id) {
            entry.verdict = Verdict::Missing(tool);
        }
    }
    Ok(notes)
}

/// The same tier clock and execution environment as the planned steps.
pub(super) struct Runtime<'a> {
    path: Option<&'a OsStr>,
    started: Instant,
    pub(super) limit: Option<Duration>,
    place: Place,
}

impl<'a> Runtime<'a> {
    pub(super) fn new(
        path: Option<&'a OsStr>,
        limit: Option<Duration>,
        started: Instant,
        place: Place,
    ) -> Self {
        Self {
            path,
            started,
            limit,
            place,
        }
    }
}

/// What stands at the place of a pinned tool.
enum Pin {
    /// The pinned version.
    Holds,
    /// Another one, and this run may use it. The note names it.
    Other(String),
    /// Not the pinned version, and the step cannot run.
    Missing(Unmet),
}

/// Checks the pin of each program step that runs and names a `tool`. Returns the notes, and what is
/// missing under [`Policy::Pinned`], both by step.
///
/// The pins come from `harness/tools.toml` under `root`, and the installed copies from
/// `.harness/tools/bin` under `tools_root`, the main checkout of `root`. `policy` is
/// [`Policy::AllowUnpinned`] only for a local run with [`ALLOW_UNPINNED`] set to `1`. `runtime.path`
/// is the `PATH` of the xtask process, where an unpinned copy is looked up.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] for a `tool` with no row in `harness/tools.toml`, and
/// [`HarnessError::Environment`] when the time of the run is over.
fn check(
    root: &Path,
    tools_root: &Path,
    planned: &[PlannedStep],
    policy: Policy,
    runtime: &Runtime<'_>,
) -> Result<(Unpinned, BTreeMap<String, Unmet>), HarnessError> {
    let mut wanted = planned
        .iter()
        .filter(|entry| entry.verdict == Verdict::Run)
        .filter(|entry| matches!(entry.step.action, Action::Program { .. }))
        .filter_map(|entry| {
            Some((
                entry.step.id.as_str(),
                entry.step.tool.as_deref()?,
                entry.step.timeout_s,
            ))
        })
        .peekable();
    let mut unpinned = Unpinned::new();
    let mut missing = BTreeMap::new();
    if wanted.peek().is_none() {
        return Ok((unpinned, missing));
    }
    let file = ToolsFile::load(root)?;
    let probe = |step: &str, key: &str, seconds| -> Result<Pin, HarnessError> {
        let tool = file.tool(key).ok_or_else(|| HarnessError::Config {
            path: Path::new("harness").join("gates.toml"),
            line: None,
            message: format!(
                "step {step} names tool {key}, which has no row in harness/tools.toml; add \
                 the row or drop the key"
            ),
        })?;
        let deadline = super::builtin::check_deadline(
            (runtime.started, runtime.limit),
            (Instant::now(), seconds),
            runtime.place,
        );
        let binary = tools::binary_path(tools_root, key);
        let recover = || recovery(root, tools_root, tool);
        let version = &tool.version;
        let fact = match pinned_before(&binary, tool, deadline, recover)? {
            Installed::Version(found) if found == *version => return Ok(Pin::Holds),
            Installed::Version(found) => {
                format!("{key} reports {found}, and harness/tools.toml wants {version}")
            }
            Installed::Unreadable => format!("{key} reports no version, not {version}"),
            Installed::Absent => format!("{key} {version} is not installed"),
        };
        if policy == Policy::Pinned {
            return Ok(missing_pin((root, tools_root), tool, fact));
        }
        let ran = running_version(tools_root, tool, runtime.path, deadline)?;
        Ok(Pin::Other(format!("UNPINNED {key} {ran} (pin {version})")))
    };
    let mut probe_results = BTreeMap::new();
    for (step, key, seconds) in wanted {
        let pin = match probe_results.entry(key) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(probe(step, key, seconds)?),
        };
        match pin {
            Pin::Holds => {}
            Pin::Other(note) => {
                unpinned.insert(step.to_owned(), note.clone());
            }
            Pin::Missing(tool) => {
                missing.insert(step.to_owned(), tool.clone());
            }
        }
    }
    Ok((unpinned, missing))
}

/// The tool that a step needs and that is not there, as `fact` says.
fn missing_pin((root, tools_root): (&Path, &Path), tool: &tools::Tool, fact: String) -> Pin {
    let folder = tools::bin_folder(tools_root);
    let place = folder.strip_prefix(root).unwrap_or(&folder);
    Pin::Missing(Unmet {
        fact,
        place: place.display().to_string(),
        help: match recovery(root, tools_root, tool) {
            help if help == INSTALL => format!("install the tools: `{INSTALL}`"),
            help => help,
        },
    })
}

/// Check the shared recipe only after a pin fails. A reinstall cannot resolve
/// different versions in the linked worktree and the main checkout.
fn recovery(root: &Path, tools_root: &Path, tool: &tools::Tool) -> String {
    if root == tools_root {
        return INSTALL.to_owned();
    }
    let Ok(shared) = ToolsFile::load(tools_root) else {
        return "Check harness/tools.toml in the main checkout. The runner cannot load it."
            .to_owned();
    };
    let key = &tool.key;
    let reason = match shared.tool(key) {
        Some(pin) if pin.version == tool.version => {
            if tool.binary_digest().is_none()
                || pin
                    .binary_digest()
                    .is_some_and(|digest| tool.accepts_digest(digest))
            {
                return INSTALL.to_owned();
            }
            format!("The main checkout has a different SHA-256 pin for `{key}`.")
        }
        Some(pin) => format!("The main checkout pins {key} {}.", pin.version),
        None => format!("The main checkout has no pin for {key}."),
    };
    format!(
        "{reason} Use a separate clone with this worktree's harness/tools.toml. Install the pinned tools there and retry."
    )
}

/// The version of the first copy of `tool` on `path` outside `.harness/tools/bin` of
/// `tools_root`, the copy an unpinned step runs, or `missing` or `unknown`.
fn running_version(
    tools_root: &Path,
    tool: &tools::Tool,
    path: Option<&OsStr>,
    deadline: Option<Deadline>,
) -> Result<String, HarnessError> {
    let file = format!("{}{}", tool.key, std::env::consts::EXE_SUFFIX);
    let pinned = tools::bin_folder(tools_root);
    let found = path
        .map(std::env::split_paths)
        .into_iter()
        .flatten()
        .filter(|folder| *folder != pinned)
        .map(|folder| folder.join(&file))
        .find(|candidate| candidate.is_file());
    let Some(found) = found else {
        if let Some(limit) = deadline {
            limit.check()?;
        }
        return Ok("missing".to_owned());
    };
    Ok(match probe_before(&found, tool, deadline)? {
        Installed::Version(version) => version,
        Installed::Unreadable => "unknown".to_owned(),
        Installed::Absent => "missing".to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::gates::{PackageFilter, Scope};
    use crate::exit::ExitCode;
    use crate::fixture::Fixture;

    const TOOLS: &str = "[tool.fake]\nversion = \"1.2.3\"\nsource = \"https://x\"\n";

    fn program(id: &str, tool: Option<&str>, verdict: Verdict) -> PlannedStep {
        PlannedStep {
            step: Step {
                id: id.to_owned(),
                action: Action::Program {
                    program: "fake".to_owned(),
                    args: Vec::new(),
                },
                tool: tool.map(str::to_owned),
                env: BTreeMap::new(),
                ci_env: BTreeMap::new(),
                shard_args: Vec::new(),
                env_passthrough: Vec::new(),
                scope: Scope::Workspace,
                packages: PackageFilter::All,
                when_changed: Vec::new(),
                timeout_s: Some(10),
                defer_to_ci: false,
                report_only: false,
                pre_commit: crate::config::gates::PreCommit::Skip,
                reuse: crate::config::gates::PassReuse::Allowed,
                overlap: crate::config::gates::Overlap::Never,
                parse: crate::config::gates::ParseSpec::NONE,
                dir: None,
                uses: Vec::new(),
            },
            verdict,
            gate_diff: false,
        }
    }

    fn check(
        root: &Path,
        tools_root: &Path,
        planned: &[PlannedStep],
        policy: Policy,
        path: Option<&OsStr>,
    ) -> Result<(Unpinned, BTreeMap<String, Unmet>), HarnessError> {
        super::check(
            root,
            tools_root,
            planned,
            policy,
            &Runtime::new(
                path,
                Some(Duration::from_secs(480)),
                Instant::now(),
                Place::Local,
            ),
        )
    }

    fn fixture(test: &str) -> Fixture {
        let fixture = Fixture::new(test);
        fixture.write("harness/tools.toml", TOOLS);
        fixture
    }

    #[cfg(unix)]
    fn install(fixture: &Fixture, version: &str) {
        use std::os::unix::fs::PermissionsExt;
        let path = tools::binary_path(fixture.root(), "fake");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, format!("#!/bin/sh\necho 'fake {version}'\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn planted_pins_missing_tool_is_named() {
        let fixture = fixture("planted_pins_missing_tool_is_named");
        let planned = [program("step", Some("fake"), Verdict::Run)];
        let (_, missing) = check(
            fixture.root(),
            fixture.root(),
            &planned,
            Policy::Pinned,
            None,
        )
        .unwrap();
        assert_eq!(missing["step"].fact, "fake 1.2.3 is not installed");
        assert!(missing["step"].help.contains(INSTALL), "{missing:?}");
    }

    #[cfg(unix)]
    #[test]
    fn planted_pins_wrong_version_is_named() {
        let fixture = fixture("planted_pins_wrong_version_is_named");
        install(&fixture, "1.2.4");
        let planned = [program("step", Some("fake"), Verdict::Run)];
        let (_, missing) = check(
            fixture.root(),
            fixture.root(),
            &planned,
            Policy::Pinned,
            None,
        )
        .unwrap();
        assert!(
            missing["step"].fact.contains("reports 1.2.4"),
            "{missing:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn pinned_tool_passes() {
        let fixture = fixture("pins_pinned_tool_passes");
        install(&fixture, "1.2.3");
        let planned = [program("step", Some("fake"), Verdict::Run)];
        assert_eq!(
            check(
                fixture.root(),
                fixture.root(),
                &planned,
                Policy::Pinned,
                None
            )
            .unwrap(),
            (Unpinned::new(), BTreeMap::new())
        );
    }

    #[test]
    fn linked_pin_recovery_depends_on_the_shared_recipe() {
        let current = fixture("linked_pin_recovery_current");
        let main = fixture("linked_pin_recovery_main");
        let planned = [program("step", Some("fake"), Verdict::Run)];
        let reason = || {
            let roots = (current.root(), main.root());
            let (_, missing) = check(roots.0, roots.1, &planned, Policy::Pinned, None).unwrap();
            missing["step"].help.clone()
        };
        assert!(reason().contains(INSTALL));
        main.write(
            "harness/tools.toml",
            &TOOLS.replace("tool.fake", "tool.other"),
        );
        let missing = reason();
        assert!(
            missing.contains("main checkout has no pin for fake"),
            "{missing}"
        );
        assert!(!missing.contains(INSTALL), "{missing}");
        assert!(missing.contains("harness/tools.toml"), "{missing}");
        main.write("harness/tools.toml", "invalid toml");
        let invalid = reason();
        assert!(invalid.contains("main checkout"), "{invalid}");
        assert!(!invalid.contains(INSTALL), "{invalid}");
    }

    #[test]
    fn binary_digest_change_in_a_worktree_needs_a_separate_clone() {
        let current = fixture("linked_digest_current");
        let main = fixture("linked_digest_main");
        let recipe = |byte: &str| {
            format!(
                "{TOOLS}url='https://example.test/tool'\nsha256='{}'\n",
                byte.repeat(64)
            )
        };
        current.write("harness/tools.toml", &recipe("a"));
        main.write("harness/tools.toml", &recipe("b"));
        let file = ToolsFile::load(current.root()).unwrap();
        let tool = file.tool("fake").unwrap();
        let reason = recovery(current.root(), main.root(), tool);
        assert!(
            reason.contains("separate clone") && reason.contains("SHA-256"),
            "{reason}"
        );
        assert!(reason.contains("`fake`. Use a separate clone"), "{reason}");
        main.write("harness/tools.toml", &recipe("A"));
        assert_eq!(recovery(current.root(), main.root(), tool), INSTALL);
    }

    #[test]
    fn opt_out_marks_the_step() {
        let fixture = fixture("pins_opt_out_marks_the_step");
        let planned = [program("step", Some("fake"), Verdict::Run)];
        let (unpinned, _) = check(
            fixture.root(),
            fixture.root(),
            &planned,
            Policy::AllowUnpinned,
            None,
        )
        .unwrap();
        assert_eq!(
            unpinned.get("step").map(String::as_str),
            Some("UNPINNED fake missing (pin 1.2.3)")
        );
    }

    fn check_expired_fallback(root: &Path, path: Option<&OsStr>) {
        let pins = ToolsFile::load(root).unwrap();
        let limit = Deadline {
            start: Instant::now(),
            limit: Duration::ZERO,
            place: Place::Local,
        };
        let failure =
            running_version(root, pins.tool("fake").unwrap(), path, Some(limit)).unwrap_err();
        assert_eq!(failure.exit_code(), ExitCode::Environment);
        assert!(failure.to_string().contains("deadline"), "{failure}");
    }

    #[test]
    fn expired_tier_cannot_accept_an_absent_fallback() {
        let fixture = fixture("expired_tier_absent");
        check_expired_fallback(fixture.root(), None);
        let planned = [program("step", Some("fake"), Verdict::Run)];
        let mut runtime = Runtime::new(
            None,
            Some(Duration::from_secs(480)),
            Instant::now(),
            Place::Local,
        );
        runtime.limit = Some(Duration::ZERO);
        let failure = super::check(
            fixture.root(),
            fixture.root(),
            &planned,
            Policy::AllowUnpinned,
            &runtime,
        )
        .unwrap_err();
        assert_eq!(failure.exit_code(), ExitCode::Environment);
        assert!(failure.to_string().contains("deadline"), "{failure}");
    }

    #[cfg(unix)]
    #[test]
    fn expired_tier_prevents_even_the_global_version_probe() {
        let fixture = fixture("expired_tier_global_probe");
        install(&fixture, "1.2.3");
        let global = fixture.root().join("global");
        std::fs::rename(tools::bin_folder(fixture.root()), &global).unwrap();
        check_expired_fallback(fixture.root(), Some(global.as_os_str()));
        let planned = [program("step", Some("fake"), Verdict::Run)];
        let mut runtime = Runtime::new(
            Some(global.as_os_str()),
            Some(Duration::from_secs(480)),
            Instant::now(),
            Place::Local,
        );
        runtime.limit = Some(Duration::ZERO);
        let failure = super::check(
            fixture.root(),
            fixture.root(),
            &planned,
            Policy::AllowUnpinned,
            &runtime,
        )
        .unwrap_err();
        assert_eq!(failure.exit_code(), ExitCode::Environment);
        assert!(failure.to_string().contains("deadline"), "{failure}");
    }

    #[cfg(unix)]
    #[test]
    fn opt_out_shows_the_version_that_runs() {
        use std::os::unix::fs::PermissionsExt;
        let fixture = fixture("pins_opt_out_shows_the_version_that_runs");
        install(&fixture, "1.2.4");
        let global = fixture.root().join("global");
        std::fs::create_dir_all(&global).unwrap();
        let copy = global.join("fake");
        std::fs::write(&copy, "#!/bin/sh\necho 'fake 0.9.0'\n").unwrap();
        std::fs::set_permissions(&copy, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = std::env::join_paths([tools::bin_folder(fixture.root()), global]).unwrap();
        let planned = [
            program("step", Some("fake"), Verdict::Run),
            program("other", Some("fake"), Verdict::Run),
        ];
        let (unpinned, _) = check(
            fixture.root(),
            fixture.root(),
            &planned,
            Policy::AllowUnpinned,
            Some(&path),
        )
        .unwrap();
        assert_eq!(unpinned.get("other"), unpinned.get("step"));
        assert_eq!(
            unpinned.get("step").map(String::as_str),
            Some("UNPINNED fake 0.9.0 (pin 1.2.3)")
        );
    }

    #[test]
    fn steps_that_do_not_run_need_no_pin() {
        let fixture = Fixture::new("pins_steps_that_do_not_run_need_no_pin");
        let planned = [
            program("later", Some("fake"), Verdict::Defer),
            program("bare", None, Verdict::Run),
        ];
        assert_eq!(
            check(
                fixture.root(),
                fixture.root(),
                &planned,
                Policy::Pinned,
                None
            )
            .unwrap(),
            (Unpinned::new(), BTreeMap::new())
        );
    }
}
