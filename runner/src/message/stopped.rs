//! The text of a run that an error ended.

use std::path::Path;

use super::settings::{problem, split_help};
use super::{Block, Ending, RunText, Verdict};
use crate::exit::HarnessError;
use crate::verify::cancellation;

/// How Git says that a folder is in no repository.
const NO_REPOSITORY: &str = "not a git repository";

/// The text of a run in the repository `root` that ended with `error`.
#[must_use]
pub fn stopped(error: &HarnessError, root: Option<&Path>) -> RunText {
    match error {
        HarnessError::Config {
            path,
            line,
            message,
        } => {
            let shown = root.and_then(|root| path.strip_prefix(root).ok());
            let shown = shown.unwrap_or(path);
            let at = root.map_or_else(|| path.clone(), |root| root.join(path));
            let text = std::fs::read_to_string(at).ok();
            let (problem, why) = problem((shown, text.as_deref()), *line, message);
            RunText {
                blocks: vec![Block::error(vec![problem])],
                verdict: Verdict::did_not_run(why),
                ..RunText::default()
            }
        }
        HarnessError::Usage(text) => {
            // It has the form of a wrong command line.
            let text = text.strip_prefix("error: ").unwrap_or(text);
            of_fact(&text.replacen("; nothing ran", "", 1))
        }
        HarnessError::PendingCopy(_) => of_fact(&error.to_string()),
        HarnessError::Environment { what, install } => {
            if what.contains(NO_REPOSITORY) {
                return outside();
            }
            let mut text = of_fact(what);
            text.after.push(install.clone());
            text
        }
    }
}

fn of_fact(text: &str) -> RunText {
    let (fact, after) = split_help(text);
    let mut verdict = Verdict::did_not_run(fact.clone());
    if cancellation::is_cancelled() {
        verdict.ending = Ending::DidNotFinish(fact);
    }
    RunText {
        verdict,
        after,
        ..RunText::default()
    }
}

fn outside() -> RunText {
    let here = std::env::current_dir();
    let here = here.map_or_else(
        |_| "this folder".to_owned(),
        |own| own.display().to_string(),
    );
    RunText {
        verdict: Verdict::did_not_run(format!("{here} is not in a Git repository")),
        after: vec![
            "go to your project, or make this folder one: `git init`, then `harness init`"
                .to_owned(),
        ],
        ..RunText::default()
    }
}
