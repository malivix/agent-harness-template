//! The `Beside` type.

use std::path::Path;

use crate::adapters::Evidence;
use crate::config::declared::Declared;
use crate::engine::answer::Reason;
use crate::fixture::FixtureReport;

/// Facts that no file of a case can hold. Without them the unit gets an error for them.
#[derive(Clone, Copy, Debug)]
pub struct Beside<'a> {
    /// The answer of an adapter.
    pub evidence: Option<&'a Evidence>,
    /// What the project declares. A case can declare something in its own
    /// `harness/declared.toml`.
    pub declared: Result<&'a Declared, Reason>,
    /// How each row did on its planted fault.
    pub fixtures: Result<&'a FixtureReport, Reason>,
    /// Where the files of the case also stand on the disk, and the commit of its base there. Only
    /// a row that reads settings needs it.
    pub disk: Option<(&'a Path, Option<&'a str>)>,
}

impl Beside<'_> {
    /// Nothing.
    pub const NOTHING: Self = Self {
        evidence: None,
        declared: Err(Reason::NothingDeclared),
        fixtures: Err(Reason::NoProbe),
        disk: None,
    };
}
