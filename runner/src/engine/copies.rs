//! Finds equal text.

mod copy_block;
mod copy_span;

pub use copy_block::CopyBlock;
pub use copy_span::CopySpan;

use super::answer::Reason;
use super::facts::{CopyMark, FileId};
use super::{ByteSource, Project, Work};

/// The places of each window of tokens in the project.
#[derive(Clone, Debug)]
pub struct CopyIndex {
    /// The hash of each window with its file, sorted.
    windows: Vec<(CopyMark, FileId)>,
}

impl CopyIndex {
    /// The blocks of `file` that also stand elsewhere, only the longest of each run. The windows
    /// give candidates, and `bytes` gives the text that is compared.
    ///
    /// # Errors
    ///
    /// [`Reason::WorkLimit`], [`Reason::Deadline`], [`Reason::NotBuilt`], or the error of `bytes`.
    pub fn blocks(
        &self,
        _file: FileId,
        _bytes: &dyn ByteSource,
        work: &Work,
    ) -> Result<Vec<CopyBlock>, Reason> {
        work.draw(self.windows.len() as u64)?;
        Err(Reason::NotBuilt)
    }
}

/// Joins the windows of all files.
///
/// # Errors
///
/// [`Reason::WorkLimit`], [`Reason::Deadline`] or [`Reason::NotBuilt`].
pub fn copy_index(_project: &Project, _work: &Work) -> Result<CopyIndex, Reason> {
    Err(Reason::NotBuilt)
}
