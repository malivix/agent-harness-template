//! The `Expected` type.

/// What a row must do on a case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expected {
    /// Report something beyond its limit: the planted fault.
    Alarm,
    /// Look at it and report nothing beyond its limit: the look-alike.
    Silence,
}

impl Expected {
    /// For a probe that is the fault or not.
    #[must_use]
    pub fn of_probe(probe: &crate::adapters::PlacedProbe) -> Self {
        if probe.is_fault {
            Self::Alarm
        } else {
            Self::Silence
        }
    }
}
