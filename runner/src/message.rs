//! What `verify` says. Every text of a run goes through this module, so that each has one form.
//!
//! - A [`Problem`] is one thing that is wrong: a fact, its place, what a tool printed, notes and
//!   helps. A [`Block`] holds the problems of one check.
//! - A [`Verdict`] is the last line. It names each failed check and is never cut.
//! - A [`RunText`] is the whole text of a run. [`RunText::lines`] picks the form that fits.
//! - [`stopped`] is the text of a run that an error ended, and [`wrong_command`] that of a wrong
//!   command line.
//!
//! `note` is a fact and `help` is an action. What a tool printed stands behind `  | `, so none of
//! its lines can start a command of a CI worker. `gate.json` and the other files of a run are for
//! programs and keep their own words.

mod block;
mod clean;
mod command;
mod github;
mod level;
mod near;
mod place;
mod prefix;
mod problem;
mod run_text;
mod settings;
pub(crate) use settings::columns;
mod shape;
mod stopped;
#[cfg(test)]
pub(crate) mod tests;
mod unmet;
mod verdict;

pub use block::Block;
pub use command::Message;
pub use level::Level;
pub use near::near;
pub use place::Place;
pub(crate) use prefix::Prefix;
pub use problem::Problem;
pub use run_text::RunText;
pub use shape::{RUN_BYTES, RUN_LINES};
pub use stopped::stopped;
pub use unmet::Unmet;
pub use verdict::{Ending, Verdict, named_list};

pub(crate) use clean::{fits_source, plain};
pub(crate) use settings::place_of_key;

/// The name in the last line of findings about the whole change that no check has.
pub const CHANGE: &str = "this change";

/// The text of a wrong command line: what is wrong, then what to do.
#[must_use]
pub fn wrong_command(fact: &str, helps: &[String]) -> String {
    let mut text = format!("error: {}; nothing ran", plain(fact));
    for help in helps {
        text.push_str("\nhelp: ");
        text.push_str(&plain(help));
    }
    text
}

/// `1 finding`, `2 findings`.
#[must_use]
pub fn count(number: usize, one: &str) -> String {
    let end = if number == 1 { "" } else { "s" };
    format!("{} {one}{end}", grouped(number))
}

/// A count with a comma after each three digits, such as `1,204`.
fn grouped(number: usize) -> String {
    crate::verify::render::grouped(u64::try_from(number).unwrap_or(u64::MAX))
}
