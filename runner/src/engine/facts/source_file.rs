//! The `SourceFile` type.

use std::path::Path;
use std::sync::Arc;

use super::{ByteOrigin, FileLook, PathClass, SideSet, SourceLanguage};

/// One version of one file. See [`FileId`](super::FileId).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFile {
    /// The path below the root. The old and the new version of a file that was not renamed have
    /// the same one.
    pub path: Arc<Path>,
    /// Its language, or `None` when no reader is there for it. Such a file has no record.
    pub language: Option<SourceLanguage>,
    /// Its class by the rules at the merge base, or by today's when there is no base. When it is
    /// own code on one of the two sides, both versions of it are.
    pub class: PathClass,
    /// The class that the change would give it, when that is another one.
    pub new_class: Option<PathClass>,
    /// Git says nothing sure about edits of it: it was told to hide them, or it converts the text
    /// before it compares.
    pub hidden: bool,
    /// Where it stands.
    pub side: SideSet,
    /// Where its bytes are.
    pub origin: ByteOrigin,
    /// Its size in bytes. It orders the work and decides how much memory a reader reserves.
    pub size: u64,
    /// What the list saw of it on the disk.
    pub look: FileLook,
}

impl SourceFile {
    /// True for a file that Go builds only for a test. The other code of its package does not see
    /// it.
    #[must_use]
    pub fn is_go_test(&self) -> bool {
        let path = self.path.as_os_str().as_encoded_bytes();
        path.ends_with(b"_test.go")
    }
}
