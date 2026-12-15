//! The full object ID of a Git object.

use crate::git::is_object_id;

/// Only a checked ID can enter the line protocol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ObjectId(String);

impl ObjectId {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        is_object_id(text).then(|| Self(text.to_owned()))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}
