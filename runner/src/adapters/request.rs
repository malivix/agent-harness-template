//! The `Request` type.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{Adapter, ChangedLines, RequestProbe, Room};
use crate::exit::HarnessError;

/// What the runner asks an adapter. The path of the JSON file is in `HARNESS_REQUEST`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    /// The version of this form: 1.
    pub format: u32,
    /// A random name. The answer repeats it.
    #[serde(rename = "request")]
    pub id: String,
    /// The adapter.
    pub adapter: String,
    /// The Git tree of the files that are asked about.
    pub tree: String,
    /// The merge bases.
    pub bases: Vec<String>,
    /// The changed files.
    pub changed: Vec<ChangedLines>,
    /// The rows that need an answer.
    pub rows: Vec<String>,
    /// For each row the items that the engine knows. The adapter answers for each one.
    pub items: BTreeMap<String, Vec<String>>,
    /// Two folders for each row: one with a fault and one with a look-alike.
    pub probes: Vec<RequestProbe>,
    /// Where random numbers start.
    pub seed: u64,
    /// The seconds after which the adapter is stopped.
    pub deadline_s: u64,
    /// The folder where it may write.
    pub folder: String,
    /// The label for everything that it starts.
    pub label: String,
}

impl Request {
    /// The variable that names the file of the request.
    pub const VARIABLE: &'static str = "HARNESS_REQUEST";

    /// Writes the request to `path` and gives the SHA-256 of the file.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn write(&self, path: &Path) -> Result<String, HarnessError> {
        let text = serde_json::to_vec(self).map_err(|error| fault(path, &error))?;
        std::fs::write(path, &text).map_err(|error| fault(path, &error))?;
        Ok(crate::sha256::hex(&text))
    }

    /// Reads the request at `path`, with the SHA-256 of the file.
    ///
    /// # Errors
    ///
    /// When it cannot be read or has another form.
    pub fn read(path: &Path) -> Result<(Self, String), HarnessError> {
        let text = std::fs::read(path).map_err(|error| fault(path, &error))?;
        let request: Self = serde_json::from_slice(&text).map_err(|error| fault(path, &error))?;
        if request.format != 1 {
            return Err(fault(path, &"it has an unknown format"));
        }
        Ok((request, crate::sha256::hex(&text)))
    }

    /// The side of a built-in adapter: runs `adapter` on the request at `path`, in a room of its
    /// own inside of the folder of the request, and gives the answer as one line of JSON.
    ///
    /// # Errors
    ///
    /// The error of the adapter, or one of reading the request.
    pub fn serve(adapter: &dyn Adapter, path: &Path) -> Result<String, HarnessError> {
        let (request, hash) = Self::read(path)?;
        if request.adapter != adapter.name() {
            return Err(fault(path, &"it asks another adapter"));
        }
        let room = Room::open(Path::new(&request.folder))?;
        let mut evidence = adapter.run(&request, &room)?;
        evidence.request_hash = hash;
        serde_json::to_string(&evidence).map_err(|error| fault(path, &error))
    }
}

fn fault(path: &Path, error: &dyn std::fmt::Display) -> HarnessError {
    HarnessError::Environment {
        what: format!("the request {}: {error}", path.display()),
        install: "run the adapter as a step of `harness verify`".to_owned(),
    }
}
