//! The full object ID in a Git tree entry.

use crate::git::is_object_id;

/// Only a checked ID can enter the line protocol.
#[derive(Clone, Debug)]
pub(crate) struct ObjectId(String);

impl ObjectId {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        is_object_id(text).then(|| Self(text.to_owned()))
    }

    pub(super) fn as_str(&self) -> &str {
        &self.0
    }
}
