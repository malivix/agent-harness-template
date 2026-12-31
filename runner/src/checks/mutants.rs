//! The check `mutants`: changes the changed lines one by one and names those that no test notices.
//!
//! It only runs when somebody names it or in the tier `scheduled`, and it only reports: some of the
//! changes that survive do no harm, and nobody but a reader can tell.

use std::time::{Duration, Instant};

use super::{CheckContext, CheckOutput, CheckRun};
use crate::adapters;
use crate::exit::HarnessError;
use crate::mutants::{self, Ask, Clock, MutantReport, ReportScope, Tries};

/// The name of the check.
pub const ID: &str = "mutants";

/// The time of a run that somebody waits for.
const TIME: Duration = Duration::from_secs(60);

/// The time of a scheduled run.
const SAMPLE_TIME: Duration = Duration::from_mins(20);

/// What is left for the end of the run when the mutants stop.
const REST: Duration = Duration::from_secs(20);

/// Tries the mutants of the change, or of a sample in a scheduled run.
///
/// # Errors
///
/// When the run made no engine or the report cannot be written.
pub fn run(ctx: &CheckContext<'_>, check: &mut CheckRun) -> Result<CheckOutput, HarnessError> {
    let start = Instant::now();
    let Some(cell) = ctx.reading else {
        return Err(HarnessError::Usage("this run has no engine".to_owned()));
    };
    if ctx.staged {
        return Ok(skipped("it reads open files; run it without `--staged`"));
    }
    let sources = match cell.sources() {
        Ok(sources) => sources,
        Err(fault) => return Ok(skipped(&fault)),
    };
    let (scope, limit) = match check.tries {
        Tries::Change => (ReportScope::Change, Some(TIME)),
        Tries::WholeChange => (ReportScope::Change, None),
        Tries::Sample => (ReportScope::Sample, Some(SAMPLE_TIME)),
    };
    let end = check.deadline.map(|own| {
        (own.start + own.limit)
            .checked_sub(REST)
            .unwrap_or(own.start)
    });
    let report = mutants::run(&Ask {
        sources,
        scope,
        clock: Clock::new(start, limit).until(end),
        rooms: None,
    });
    match report {
        Ok(report) => {
            if let Some(folder) = &check.run_dir {
                report.write(&folder.join(MutantReport::FILE))?;
            }
            cell.keep_evidence(adapters::of_mutants(&report));
            check.told = Some(mutants::words(ID, &report));
            // It has looked at the change itself and at each place in it.
            let places = u64::try_from(report.mutants.len()).unwrap_or(u64::MAX);
            Ok(CheckOutput {
                examined: places.saturating_add(1),
                ..CheckOutput::default()
            })
        }
        Err(refusal) if refusal.help.is_empty() => Ok(skipped(&refusal.why)),
        Err(refusal) => Ok(skipped(&format!("{}; {}", refusal.why, refusal.help))),
    }
}

fn skipped(why: &str) -> CheckOutput {
    CheckOutput {
        skipped: Some(why.replace(char::is_control, " ")),
        ..CheckOutput::default()
    }
}
