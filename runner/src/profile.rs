//! The profile: every row with its value, for people and for programs.
//!
//! [`finish`] writes both files and gives what the end of a run says. No function here joins the
//! values of two rows: there is no total.

mod file;
mod finished;
mod json;
mod line;
mod page;
mod results;
mod standing;
#[cfg(test)]
mod tests;
mod view;

pub use file::write_profile;
pub use finished::Finished;
pub use line::Line;
pub(crate) use line::clean;
pub use results::Results;
pub use view::finish;
pub(crate) use view::{made_worse, shown_worse};
