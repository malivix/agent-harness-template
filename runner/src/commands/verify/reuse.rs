//! Reuse of a passed program step in a local run.
//!
//! A step that passed does not run again while its inputs are the same: the command, its
//! environment, the program, the runner, the merge base and every changed file. `when_changed`
//! only says which files start a step: a test of one package can read another one. The pinned
//! tool of a step is an input too, and a run with another copy of it keeps no pass. When a step
//! of the same run ran first, the files are read again before a pass counts.
//!
//! The files that git ignores, such as installed packages, count for every step ([`ignored`]). A
//! pass holds the stamp that they had when its step ended. A file that a step of the harness wrote
//! counts by the inputs of that step ([`outputs`]).
//!
//! These are not inputs: files outside the checkout, the target of a link, an ignored file of a
//! submodule, an edit that Git is told to hide, the Git history and index, and other tools that
//! the program starts.
//! `reuse = false` turns this off for a step that needs them. CI never reuses a pass. A failure
//! in any run removes the pass. `--rerun` drops the kept passes and runs every step.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

mod ignored;
mod outputs;

use super::{Inputs, Options, Passes, Row, RowKind, Rows};
use crate::config::gates::{Action, PassReuse, Step};
use crate::config::tools::binary_path;
use crate::exit::HarnessError;
use crate::git;
use crate::record::Finding;
use crate::sha256;
use crate::verify::plan::Tier;
use crate::verify::run_step::Env;

/// The passes of this checkout, by step ID.
const FILE: &str = ".harness/state/passes.json";

/// A pass older than this runs again: the clock and services outside the checkout change too.
const MAX_AGE: Duration = Duration::from_hours(24);

/// One passed step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Pass {
    /// The digest of the step's inputs.
    key: String,
    /// The [`outputs::Outputs::stamp`] of the ignored files at the end of the step.
    #[serde(default)]
    ignored: String,
    /// Seconds since the Unix epoch.
    at: u64,
    /// How long the step ran.
    pub(super) wall_ms: u64,
    /// What the step examined.
    pub(super) examined: u64,
    /// The log of the run that passed.
    pub(super) log: PathBuf,
}

impl Pass {
    pub(super) fn new(key: String, wall: Duration, examined: u64, log: &Path) -> Self {
        Self {
            key,
            ignored: String::new(),
            at: 0,
            wall_ms: u64::try_from(wall.as_millis()).unwrap_or(u64::MAX),
            examined,
            log: log.to_path_buf(),
        }
    }
}

/// A step that this run ran. `pass` is `None` when the step did not pass clean.
#[derive(Debug)]
struct Fresh {
    step: String,
    pass: Option<Pass>,
}

/// What a changed path holds, and when it was last written. Only the content is an input: the
/// time shows an edit that was undone while a step ran.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Content {
    digest: String,
    written: Option<(SystemTime, i64, i64)>,
}

/// The changed files of the run with a digest of each, and the passes on record.
#[derive(Debug)]
pub struct Reuse<'a> {
    root: &'a Path,
    /// The checkout that holds the pinned tools.
    tools_root: &'a Path,
    /// The commit or tree that `files` is a change of.
    base: String,
    files: BTreeMap<PathBuf, Content>,
    /// True while no step of this run changed one of `files`, as far as `ran` was looked at.
    same: Cell<bool>,
    /// True when a step ran since `same` was set.
    ran: Cell<bool>,
    now: u64,
    scratch: PathBuf,
    /// The ignored files after the last step that ran, `None` when they cannot be read.
    ignored: RefCell<OnceCell<Option<ignored::Files>>>,
    outputs: RefCell<outputs::Outputs>,
    /// The place of each step of the gates file.
    order: BTreeMap<String, usize>,
    saved: BTreeMap<String, Pass>,
    fresh: RefCell<Vec<Fresh>>,
}

impl<'a> Reuse<'a> {
    /// `None` when the run may not reuse or record a pass. A file that cannot be read turns
    /// reuse off for the run. `inputs.changed` is the change of the working tree against
    /// `compared`.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Environment`] when a rerun cannot remove the kept passes.
    pub(super) fn new(
        (root, tools_root): (&'a Path, &'a Path),
        compared: Option<&'a str>,
        inputs: &Inputs,
        (options, vars): (&Options, &[(OsString, OsString)]),
    ) -> Result<Option<Self>, HarnessError> {
        let ci = options.ci || super::on_ci_runner(vars);
        let whole_tree = !ci && !options.staged && options.rows == Rows::Gate;
        if !whole_tree || options.tier == Tier::Scheduled {
            return Ok(None);
        }
        // First, so that a rerun which is stopped halfway leaves no pass that the user doubts.
        if options.passes == Passes::Ignore {
            drop_all(root)?;
        }
        Ok(Self::read(root, tools_root, compared, inputs))
    }

    fn read(
        root: &'a Path,
        tools_root: &'a Path,
        compared: Option<&'a str>,
        inputs: &Inputs,
    ) -> Option<Self> {
        let files = digests(root, &inputs.changed)?;
        let scratch = inputs.project.scratch(root);
        let gates = &inputs.branch;
        let steps = gates.fast.iter().chain(&gates.full);
        let steps = steps.map(|step| step.id.clone());
        Some(Self {
            root,
            tools_root,
            base: match compared {
                Some(base) => base.to_owned(),
                None => git::commit_of(root, "HEAD").ok()??,
            },
            same: Cell::new(true),
            files,
            ran: Cell::new(false),
            now: SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs(),
            scratch,
            ignored: RefCell::default(),
            outputs: RefCell::new(outputs::Outputs::load(root)),
            order: steps.enumerate().map(|(at, id)| (id, at)).collect(),
            saved: saved(root),
            fresh: RefCell::default(),
        })
    }

    /// The digest of everything `step` reads, `None` when a part of it is not known.
    pub(super) fn key(
        &self,
        step: &Step,
        argv: &[String],
        program: &Path,
        env: &Env,
    ) -> Option<String> {
        if step.reuse == PassReuse::Never {
            return None;
        }
        let stamp = |file: &Path| {
            let real = file.canonicalize().ok()?;
            let size = std::fs::metadata(&real).ok()?.len();
            Some((file.to_path_buf(), size, written(&real)?, real))
        };
        let programs = [stamp(program)?, stamp(&std::env::current_exe().ok()?)?];
        // `cargo` starts `cargo-nextest`, so the program can be another one than the tool.
        let tool = match &step.tool {
            Some(tool) => Some(stamp(&binary_path(self.tools_root, tool))?),
            None => None,
        };
        let files = self.files.iter();
        let files: Vec<_> = files.map(|(path, now)| (path, &now.digest)).collect();
        let text = format!("{:?}", (step, argv, env, &self.base, programs, tool, files));
        Some(sha256::hex(text.as_bytes()))
    }

    /// The recorded pass of `step` with this `key`, when its files are still the same. With
    /// none, the caller starts the program, which can change what a later step reads.
    pub(super) fn find_or_start(&self, step: &Step, key: Option<&str>) -> Option<&Pass> {
        let pass = self.saved.get(&step.id).filter(|pass| {
            let age = self.now.checked_sub(pass.at);
            Some(pass.key.as_str()) == key
                && age.is_some_and(|age| age < MAX_AGE.as_secs())
                && Some(&pass.ignored) == self.ignored_for(step).as_ref()
        });
        let pass = pass.filter(|_| self.still_the_same());
        if pass.is_none() {
            self.ran.set(true);
            self.look_at_ignored();
        }
        pass
    }

    /// False from the moment on when a step of this run changed one of `files`.
    fn still_the_same(&self) -> bool {
        if self.ran.take() && self.same.get() {
            let files = self.read_again().unwrap_or_default();
            self.same.set(files.as_ref() == Some(&self.files));
        }
        self.same.get()
    }

    fn look_at_ignored(&self) {
        let read = || ignored::read(self.root, &self.scratch);
        self.ignored.borrow().get_or_init(read);
    }

    fn ignored_for(&self, step: &Step) -> Option<String> {
        self.look_at_ignored();
        let ignored = self.ignored.borrow();
        let files = ignored.get()?.as_ref()?;
        Some(self.outputs.borrow().stamp(&step.id, &self.order, files))
    }

    /// Looks at the ignored files after `step` ran with this `key`. False when it changed one that
    /// it never wrote before. After one failure to read them, the run does not try again.
    fn step_ended(&self, step: &Step, key: Option<&str>) -> bool {
        let before = match self.ignored.take().into_inner() {
            Some(Some(before)) => before,
            Some(None) => {
                self.ignored.replace(OnceCell::from(None));
                return false;
            }
            // The step did not start.
            None => return false,
        };
        let now = ignored::read(self.root, &self.scratch);
        let runs = self.fresh.borrow().len();
        let key = key.map_or_else(|| format!("{} {runs}", self.now), str::to_owned);
        let only_own = now.as_ref().is_some_and(|now| {
            let mut outputs = self.outputs.borrow_mut();
            outputs.record(&step.id, key, &before, now)
        });
        self.ignored.replace(OnceCell::from(now));
        only_own
    }

    /// The changed files as they are now, `None` when one cannot be read.
    fn read_again(&self) -> Result<Option<BTreeMap<PathBuf, Content>>, HarnessError> {
        let changes = git::Changes::WorkingTree;
        let changed = git::checkout_changes(self.root, Some(&self.base), changes)?;
        Ok(digests(self.root, &changed))
    }

    /// Keeps `pass` until [`Self::save`] when `row` passed with no finding. Any other end
    /// removes the step's earlier pass. A built-in check has no pass.
    pub(super) fn keep(&self, step: &Step, row: &Row, findings: &[Finding], pass: Option<Pass>) {
        let clean = row.kind == RowKind::Pass && findings.is_empty();
        if !matches!(step.action, Action::Program { .. }) {
            return;
        }
        let pass = pass.filter(|_| clean);
        let key = pass.as_ref().map(|pass| pass.key.as_str());
        let only_own = self.step_ended(step, key);
        let pass = pass.filter(|_| only_own);
        let pass = pass.and_then(|pass| Some((pass, self.ignored_for(step)?)));
        self.fresh.borrow_mut().push(Fresh {
            step: step.id.clone(),
            pass: pass.map(|(pass, ignored)| Pass {
                at: self.now,
                ignored,
                ..pass
            }),
        });
    }

    /// Writes the passes whose input files did not change while the run read them. Returns a note
    /// for the user when there are too many ignored files.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Environment`] when git fails or the file cannot be written.
    pub(super) fn save(self) -> Result<Option<String>, HarnessError> {
        let fresh = self.fresh.take();
        if fresh.is_empty() {
            return Ok(None);
        }
        let note = match self.ignored.take().into_inner() {
            Some(Some(files)) => {
                let mut outputs = self.outputs.take();
                outputs.keep_only(&files);
                if outputs != outputs::Outputs::load(self.root) {
                    let text = serde_json::to_string(&outputs).unwrap_or_default();
                    crate::sync::write_file(&self.root.join(outputs::FILE), &text)?;
                }
                None
            }
            Some(None) => Some(format!(
                "each run repeats every step: Git cannot list the ignored files, or there are \
                 more than {}",
                ignored::MAX_FILES
            )),
            None => None,
        };
        let same = self.read_again()?.as_ref() == Some(&self.files);
        // Another run can have removed a pass since this one started.
        let before = saved(self.root);
        let mut passes = before.clone();
        for Fresh { step, pass } in fresh {
            match pass.filter(|_| same) {
                Some(pass) => passes.insert(step, pass),
                None => passes.remove(&step),
            };
        }
        write(self.root, &before, &passes)?;
        Ok(note)
    }
}

/// The passes on record. A damaged file holds none.
fn saved(root: &Path) -> BTreeMap<String, Pass> {
    std::fs::read(root.join(FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write(
    root: &Path,
    before: &BTreeMap<String, Pass>,
    passes: &BTreeMap<String, Pass>,
) -> Result<(), HarnessError> {
    if passes == before {
        return Ok(());
    }
    let text = serde_json::to_string_pretty(passes).unwrap_or_default();
    crate::sync::write_file(&root.join(FILE), &text)
}

fn drop_all(root: &Path) -> Result<(), HarnessError> {
    let file = root.join(FILE);
    match std::fs::remove_file(&file) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(HarnessError::Environment {
                what: format!("cannot remove {}: {error}", file.display()),
                install: "check the folder permissions".to_owned(),
            })
        }
        _ => Ok(()),
    }
}

/// Removes the passes of the steps that failed or found something in a run which keeps none, such
/// as `--ci`: a step can read a file that is no input here.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the file cannot be written.
pub(super) fn forget_failed(root: &Path, rows: &[Row]) -> Result<(), HarnessError> {
    let before = saved(root);
    let mut passes = before.clone();
    let unclean = |row: &&Row| row.kind.fails() || row.report_findings.unwrap_or(0) > 0;
    for row in rows.iter().filter(unclean) {
        passes.remove(&row.id);
    }
    write(root, &before, &passes)
}

/// The digest of each changed path: its bytes and its executable bit, a link's target, or that
/// it is gone. `None` when a path is a folder (a submodule) or cannot be read.
fn digests(root: &Path, changed: &[PathBuf]) -> Option<BTreeMap<PathBuf, Content>> {
    changed
        .iter()
        .map(|path| {
            let full = root.join(path);
            let content = Content {
                digest: digest_of(&full)?,
                written: written(&full),
            };
            Some((path.clone(), content))
        })
        .collect()
}

/// The time of the last write, and on Unix of the last change of any kind.
fn written(path: &Path) -> Option<(SystemTime, i64, i64)> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    #[cfg(unix)]
    let (seconds, nanos) = {
        use std::os::unix::fs::MetadataExt;
        (meta.ctime(), meta.ctime_nsec())
    };
    #[cfg(not(unix))]
    let (seconds, nanos) = (0, 0);
    Some((meta.modified().ok()?, seconds, nanos))
}

fn digest_of(path: &Path) -> Option<String> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Some("gone".to_owned());
        }
        Err(_) => return None,
    };
    if meta.is_symlink() {
        return Some(format!("link {}", std::fs::read_link(path).ok()?.display()));
    }
    if !meta.is_file() {
        return None;
    }
    #[cfg(unix)]
    let executable = std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o100 != 0;
    #[cfg(not(unix))]
    let executable = false;
    Some(format!(
        "{} {executable}",
        sha256::hex(&std::fs::read(path).ok()?)
    ))
}
