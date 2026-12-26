//! The `RequestProbe` type.

use serde::{Deserialize, Serialize};

/// A folder that the adapter must treat like the project. It is not told what is in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequestProbe {
    /// The row that it is for.
    pub row: String,
    /// Its random name, the key in `Evidence::probe_facts`.
    pub id: String,
    /// The folder, below `Request::folder`.
    pub folder: String,
}
