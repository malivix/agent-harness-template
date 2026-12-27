//! The `Asked` type.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::adapters::{
    Evidence, OldReports, PlacedProbe, Request, Room, failed_rows, place_probes,
};
use crate::checks::ProgramOutput;
use crate::engine::answer::Reason;
use crate::exit::HarnessError;
use crate::measures::{Catalog, MeasureId};

/// A question to an adapter as the runner keeps it: the request, which probe holds the fault, and
/// the room of the adapter. Nothing that the adapter writes can change it.
#[derive(Debug)]
pub struct Asked {
    request: Request,
    hash: String,
    file: PathBuf,
    placed: Vec<PlacedProbe>,
    old: OldReports,
    room: Room,
}

impl Asked {
    /// Makes a room below `parent`, puts the probes into it and writes the request. `question`
    /// says what is asked; its name, its probes, its folder and its label are filled in here. The
    /// reports in `old` are not believed.
    ///
    /// # Errors
    ///
    /// For a row that the catalog does not have, or when something cannot be written.
    pub fn open(parent: &Path, question: Request, old: OldReports) -> Result<Self, HarnessError> {
        let catalog = Catalog::load()?;
        let find = |name: &String| {
            let row = catalog.find(name).map(|row| row.id);
            row.ok_or_else(|| HarnessError::Usage(format!("there is no row `{name}`")))
        };
        let rows: Vec<MeasureId> = question.rows.iter().map(find).collect::<Result<_, _>>()?;
        Room::sweep(parent);
        let room = Room::open(parent)?;
        let mut placed = Vec::new();
        for row in rows {
            // A row without a fixture is asked without a probe, and `answer` makes it unknown.
            placed.extend(place_probes(&[row], &room).unwrap_or_default());
        }
        // The names are random, so the order says nothing about which one holds the fault.
        placed.sort_unstable_by(|left, right| left.probe.id.cmp(&right.probe.id));
        let request = Request {
            format: 1,
            id: room.label().to_owned(),
            probes: placed.iter().map(|own| own.probe.clone()).collect(),
            folder: room.folder().to_string_lossy().into_owned(),
            label: room.label().to_owned(),
            ..question
        };
        let file = room.folder().join("request.json");
        let hash = request.write(&file)?;
        for folder in ["tmp", "out"] {
            std::fs::create_dir(room.folder().join(folder)).map_err(|error| {
                HarnessError::Environment {
                    what: format!("cannot fill the room of an adapter: {error}"),
                    install: "check the free space of the disk".to_owned(),
                }
            })?;
        }
        Ok(Self {
            request,
            hash,
            file,
            placed,
            old,
            room,
        })
    }

    /// The request that was written.
    #[must_use]
    pub fn request(&self) -> &Request {
        &self.request
    }

    /// The variables that the program needs: where the request is, and a folder for its temporary files.
    #[must_use]
    pub fn variables(&self) -> Vec<(&'static str, OsString)> {
        let temporary = self.room.folder().join("tmp").into_os_string();
        vec![
            (Request::VARIABLE, self.file.clone().into_os_string()),
            ("TMPDIR", temporary.clone()),
            ("TEMP", temporary.clone()),
            ("TMP", temporary),
        ]
    }

    /// What can be believed of the answer in `output`, after `spent`. Every doubt is a gap of the
    /// rows that it touches, so the result can be given to the units as it is.
    #[must_use]
    pub fn answer(&self, output: &ProgramOutput, spent: Duration) -> Evidence {
        let is_late = spent > Duration::from_secs(self.request.deadline_s);
        let fault = match output.status {
            _ if is_late => Some(Reason::Deadline),
            Some(0) => None,
            _ => Some(Reason::ToolFailed),
        };
        match fault {
            Some(reason) => Evidence::refused(&self.request, reason),
            None => self.believed(&output.stdout),
        }
    }

    /// As [`Asked::answer`], for the text of a program that ended well.
    #[must_use]
    pub fn believed(&self, text: &[u8]) -> Evidence {
        let mut evidence = match Evidence::parse(text, &self.request, &self.hash) {
            Ok(evidence) => evidence,
            Err(reason) => return Evidence::refused(&self.request, reason),
        };
        let Ok(failed) = failed_rows(&self.placed, &evidence) else {
            return Evidence::refused(&self.request, Reason::ProbeFailed);
        };
        let is_probed = |row: &String| self.placed.iter().any(|own| own.probe.row == *row);
        let refused: Vec<(String, Reason)> = self
            .request
            .rows
            .iter()
            .filter_map(|row| {
                let reason = if !is_probed(row) {
                    Reason::NoProbe
                } else if failed.contains(row) {
                    Reason::ProbeFailed
                } else {
                    return None;
                };
                Some((row.clone(), reason))
            })
            .collect();
        evidence.forget(&self.request, &self.old);
        evidence.checked(&self.request, &refused)
    }
}
