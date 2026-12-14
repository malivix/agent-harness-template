//! Share one deadline across the phases of an in-process check.

use super::{Ending, Place, RunInput, config, run_step, write_log};
use crate::checks;
use crate::exit::HarnessError;
use std::path::Path;
use std::time::{Duration, Instant};

/// Use the earlier absolute deadline. An omitted check timeout still obeys the tier.
pub(super) fn check_deadline(
    (tier_start, tier): (Instant, Option<Duration>),
    (step_start, seconds): (Instant, Option<u32>),
    place: Place,
) -> Option<run_step::Deadline> {
    let own = seconds.map(|value| (step_start, Duration::from_secs(u64::from(value))));
    let (start, limit) = tier
        .map(|limit| (tier_start, limit))
        .into_iter()
        .chain(own)
        .min_by_key(|(start, limit)| *start + *limit)?;
    Some(run_step::Deadline {
        start,
        limit,
        place,
    })
}

/// Runs an in-process check and writes its finding lines to the log.
pub(super) fn run_check(
    input: &RunInput<'_>,
    id: &str,
    log: &Path,
    check: &mut checks::CheckRun,
) -> Result<Ending, HarnessError> {
    let entry = checks::find(input.registry, id).ok_or_else(|| {
        config(format!(
            "step {id} names no xtask check; name an entry of CHECKS"
        ))
    })?;
    check.tools_root = Some(input.tools_root.to_path_buf());
    let result = (entry.run)(input.context, check);
    finish_check(log, id, check, result, Instant::now())
}

/// Other in-process work cannot be interrupted. Reject a late result on return.
pub(super) fn finish_check(
    log: &Path,
    id: &str,
    check: &checks::CheckRun,
    result: Result<checks::CheckOutput, HarnessError>,
    end: Instant,
) -> Result<Ending, HarnessError> {
    let phases = &check.phases;
    let times = if phases.is_empty() {
        String::new()
    } else {
        format!("{}\n", serde_json::json!(phases))
    };
    if let Some(deadline) = check.deadline
        && end.duration_since(deadline.start) >= deadline.limit
    {
        let detail = result
            .err()
            .map_or_else(String::new, |error| error.to_string());
        write_log(
            log,
            &format!("{times}xtask check {id}: timeout\n{detail}\n"),
        )?;
        return Ok(Ending::TimedOut {
            limit: deadline.limit,
        });
    }
    let output = result.inspect_err(|_error| {
        if !times.is_empty() {
            // The tier exits before timing.json. Preserve the check error even if the log fails.
            drop(write_log(log, &times));
        }
    })?;
    let mut text = format!("xtask check {id}: {} examined\n{times}", output.examined);
    for finding in &output.findings {
        text.push_str(&crate::commands::problem_line(id, finding));
        text.push('\n');
    }
    write_log(log, &text)?;
    Ok(Ending::Checked(output))
}
