//! Evidence for one of the selected review questions.
use super::{Finding, MeasureId, Prompt, View};
use crate::engine::answer::{Reason, ReviewQuestion};
use crate::engine::facts::SideSet;
use crate::measures::people_records::{checked, report};
use std::path::Path;

/// Include the comparison as well as the prompt. A different
/// starting point can ask a different question about the same lines.
fn key(view: &View<'_>, row: MeasureId, hit: &Finding) -> Result<String, Reason> {
    let place = &hit.place;
    let path = place
        .path
        .as_deref()
        .and_then(Path::to_str)
        .ok_or(Reason::NotText)?;
    let lines = place.lines.ok_or(Reason::PartUnread)?;
    let bases = view.change()?.bases.as_ref().map_err(|why| *why)?;
    let fields = (
        row.0,
        bases,
        path,
        lines.first,
        lines.last,
        place.name.as_deref(),
        &hit.text,
    );
    let mut bytes = serde_json::to_vec(&fields).map_err(|_error| Reason::NotText)?;
    if matches!(row, super::SURFACE | super::DECISIONS) {
        let task = &view.task()?.text;
        view.work().draw(task.len() as u64)?;
        bytes.extend(crate::sha256::hex(task.as_bytes()).as_bytes());
    }
    view.work().draw(bytes.len() as u64)?;
    Ok(crate::sha256::hex(&bytes))
}

fn answer(view: &View<'_>, row: MeasureId, id: &str, prompt: &Prompt) -> Result<String, Reason> {
    let record = report(view)?.review.as_ref().ok_or(Reason::NoReview)?;
    checked(view, &record.tree)?;
    view.work().draw(record.answers.len() as u64)?;
    let mut matching = record.answers.iter().filter(|a| a.0 == id);
    let (_, by, yes, file, line) = matching.next().ok_or(Reason::NoReview)?;
    if matching.next().is_some() || !matches!(by.as_str(), "reviewer" | "owner") || *line == 0 {
        return Err(Reason::NoReview);
    }
    let word = if *yes { "Yes" } else { "No" };
    if row == super::DECISIONS && file == "$task" {
        let task = &view.task()?.text;
        view.work().draw(task.len() as u64)?;
        return task
            .lines()
            .nth((*line - 1) as usize)
            .filter(|s| !s.trim().is_empty())
            .map(|_| format!("{word} (task line {line})"))
            .ok_or(Reason::NoReview);
    }
    view.work().draw(view.sources().files.len() as u64)?;
    let indexed = view.indexed_files(SideSet::HEAD);
    let (source_id, source) = indexed.get(Path::new(file)).ok_or(Reason::NoReview)?;
    if source.hidden
        || source.path.to_str() != Some(file.as_str())
        || file.chars().any(char::is_control)
        || view
            .read_text(source)?
            .lines()
            .nth((*line - 1) as usize)
            .is_none()
    {
        return Err(Reason::NoReview);
    }
    if row == super::STATE {
        super::state::supports(
            view,
            *source_id,
            *line,
            prompt.writer.ok_or(Reason::NoReview)?,
        )?;
        let expected = if *yes { "pass" } else { "assertion" };
        crate::measures::people_records::test_result(view, file, *line, expected)?;
    }
    Ok(format!("{word} ({file}:{line})"))
}

pub(super) fn status(
    view: &View<'_>,
    row: MeasureId,
    prompt: &Prompt,
    remaining: usize,
) -> Result<ReviewQuestion, Reason> {
    let id = key(view, row, &prompt.hit)?;
    let result = answer(view, row, &id, prompt).unwrap_or_else(|_reason| "Open".to_owned());
    Ok(ReviewQuestion {
        key: id,
        status: result,
        remaining,
    })
}
