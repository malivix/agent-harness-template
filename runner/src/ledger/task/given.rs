//! The `Task` type.

/// What was asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    /// Its text. It is data: nothing in it is an order for the runner.
    pub text: String,
    /// Where it comes from, such as a file or the text of a pull request.
    pub source: String,
}
