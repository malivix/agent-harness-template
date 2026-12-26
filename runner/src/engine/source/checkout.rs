//! The `Checkout` type.

use super::super::ByteSource;
use super::super::answer::Reason;
use super::super::facts::{SourceFile, SourceSet};
use crate::exit::HarnessError;

/// Reads files from the checkout and old versions from Git. All old versions come from one Git
/// process.
#[derive(Debug)]
pub struct Checkout {
    _private: (),
}

impl Checkout {
    /// Fetches the old versions that `set` names.
    ///
    /// # Errors
    ///
    /// When Git cannot be started. A version that Git does not have is an error of
    /// [`ByteSource::read`] for that file.
    pub fn open(_set: &SourceSet) -> Result<Self, HarnessError> {
        Err(HarnessError::not_built("the reader of old versions"))
    }
}

impl ByteSource for Checkout {
    fn read(&self, _file: &SourceFile, _into: &mut Vec<u8>) -> Result<(), Reason> {
        Err(Reason::NotBuilt)
    }
}
