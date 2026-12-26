//! What imports need to know from the manifests of a side.

use super::Formats;
use crate::engine::ProjectSettings;
use crate::engine::answer::Reason;
use crate::engine::facts::SourceSet;

/// Puts the manifests and aliases of one side in the form that imports need. `set` says which of
/// the files that a manifest names exist. A manifest among `Formats::gaps` is a gap here too.
#[must_use]
pub fn project_settings(_formats: &Formats, _set: &SourceSet) -> ProjectSettings {
    ProjectSettings::unknown(Reason::NotBuilt)
}
