//! What a reporting hook prints and how it exits.

/// The lines a reporting hook prints, in order, and its exit code.
#[derive(Debug, Default)]
pub struct Reply {
    /// Lines for stdout.
    pub out: Vec<String>,
    /// Lines for stderr.
    pub err: Vec<String>,
    /// The exit code: 0, or 2 when the policy hook blocks the call.
    pub exit: u8,
    /// The rule or check whose denial blocked the call, for the ledger's `hook` record.
    pub denied: Option<String>,
}

impl Reply {
    /// Exit 0 with `lines` on stdout.
    #[must_use]
    pub fn out(lines: Vec<String>) -> Self {
        Self {
            out: lines,
            ..Self::default()
        }
    }

    /// Exit 0 with `lines` on stderr.
    #[must_use]
    pub fn err(lines: Vec<String>) -> Self {
        Self {
            err: lines,
            ..Self::default()
        }
    }
}
