//! An opt-in pair of independent Go module checks. Keep each module in plan order.
//! End the first side after its advisory check. Start the second at its lint step.
//! This keeps two linter processes from competing for the same lock.

use super::per_unit::Invocation;
use super::{
    Action, BaseLocks, HarnessError, RecordPaths, RunInput, RunResult, Step, Verdict, run_segment,
};
use std::path::Path;

const RACE: &[&str] = &[
    "--format",
    "dots",
    "--junitfile",
    "{junit}",
    "--",
    "-race",
    "-count=1",
    "./...",
];
const LINT: &[&str] = &[
    "run",
    "--output.text.path",
    "stdout",
    "--output.text.print-issued-lines=false",
    "--output.text.colors=false",
    "./...",
];

fn command(step: &Step, tool: &str, expected: &[&str]) -> bool {
    step.tool.as_deref() == Some(tool)
        && matches!(&step.action, Action::Program { program, args } if program == tool && args == expected)
        && step.env.is_empty()
        && step.ci_env.is_empty()
        && step.env_passthrough.is_empty()
        && step.parse.report.is_none()
}

fn race<'a>(invocation: &'a Invocation<'_>) -> Option<(&'a str, &'a str)> {
    let step = &invocation.planned.step;
    let unit = step.id.strip_prefix("go-race-")?;
    let folder = step.dir.as_deref()?;
    (invocation.planned.verdict == Verdict::Run
        && step.parse.parser.as_deref() == Some("junit")
        && command(step, "gotestsum", RACE))
    .then_some((unit, folder))
}

fn siblings(root: &Path, first: &str, second: &str) -> Option<()> {
    let root = root.canonicalize().ok()?;
    let first = root.join(first);
    let second = root.join(second);
    if first.parent() != second.parent()
        || !first.starts_with(&root)
        || first.canonicalize().ok()? != first
        || second.canonicalize().ok()? != second
        || !first.join("go.mod").is_file()
        || !second.join("go.mod").is_file()
    {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let left = first.metadata().ok()?;
        let right = second.metadata().ok()?;
        ((left.dev(), left.ino()) != (right.dev(), right.ino())).then_some(())
    }
    #[cfg(not(unix))]
    None
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Pair {
    pub(super) split: usize,
    pub(super) end: usize,
}

/// Match only two race commands and their optional intervening Go pack steps.
/// Any other step is a barrier. Return the split and end offsets.
pub(super) fn pair(root: &Path, steps: &[Invocation<'_>]) -> Option<Pair> {
    let (first, left) = race(steps.first()?)?;
    let after_race = &steps.get(1)?.planned.step;
    let advisory = after_race.id.strip_prefix("go-vuln-") == Some(first)
        && after_race.dir.as_deref() == Some(left)
        && command(after_race, "govulncheck", &["./..."]);
    let split = 1 + usize::from(advisory);
    let next = &steps.get(split)?.planned.step;
    let lint = command(next, "golangci-lint", LINT);
    let last = split + usize::from(lint);
    let (second, right) = race(steps.get(last)?)?;
    if first == second
        || lint
            && (next.id.strip_prefix("go-lint-") != Some(second)
                || next.dir.as_deref() != Some(right))
    {
        return None;
    }
    siblings(root, left, right)?;
    Some(Pair {
        split,
        end: last + 1,
    })
}

fn append(result: &mut RunResult, part: RunResult) {
    result.rows.extend(part.rows);
    result.walls.extend(part.walls);
}

pub(super) fn run(
    input: &RunInput<'_>,
    records: &RecordPaths<'_>,
    mut steps: &[Invocation<'_>],
) -> Result<RunResult, HarnessError> {
    let folders = input.expansion.folders();
    let mut locks = BaseLocks::new(input.root, input.context.merge_base);
    let mut result = RunResult {
        rows: Vec::new(),
        walls: Vec::new(),
        wall: input.started.elapsed(),
    };
    while !steps.is_empty() {
        let Some(Pair { split, end }) = pair(input.root, steps) else {
            // Complete any earlier commands before checking the next module folders.
            let count = 1 + steps[1..]
                .iter()
                .take_while(|item| race(item).is_none())
                .count();
            append(
                &mut result,
                run_segment(
                    input,
                    records,
                    &steps[..count],
                    (&folders, &mut locks),
                    None,
                )?,
            );
            steps = &steps[count..];
            continue;
        };
        let (left, right) = steps[..end].split_at(split);
        let failed = |what: &str| HarnessError::Environment {
            what: format!("go-pairs: {what}"),
            install: "check worker resources and retry without HARNESS_GO_RACE_PAIRS".to_owned(),
        };
        std::thread::scope(|scope| {
            let first = std::thread::Builder::new()
                .spawn_scoped(scope, || {
                    // Only Go commands run here. All Cargo lookups stay on the caller.
                    let mut unused = BaseLocks::new(input.root, input.context.merge_base);
                    run_segment(input, records, left, (&folders, &mut unused), None)
                })
                .map_err(|error| failed(&format!("cannot start the worker: {error}")))?;
            let second = run_segment(input, records, right, (&folders, &mut locks), None);
            append(
                &mut result,
                first.join().map_err(|_panic| failed("worker panicked"))??,
            );
            append(&mut result, second?);
            Ok::<_, HarnessError>(())
        })?;
        steps = &steps[end..];
    }
    result.wall = input.started.elapsed();
    Ok(result)
}
