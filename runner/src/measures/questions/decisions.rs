//! A recorded alternative must have run and passed at a changed decision.
use super::{Answers, DECISIONS, Finding, Place, Prompts, Reason, View};
use crate::engine::answer::{BaseMatch, LineRange};
use crate::engine::facts::{ChangedFile, PathClass, SideSet, SourceFile, SourceLanguage, Tokens};
use crate::engine::{Fuel, tokens};
use crate::ledger::work::{DecisionTrial, Decisions};
use crate::measures::changed::change_of;
use crate::measures::people_records::checked;
use crate::mutants::{self, Mutant, MutantKind, MutantReport, MutantState, ReportScope};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

#[derive(Default)]
struct Trials<'a> {
    recorded: Vec<&'a DecisionTrial>,
    native: Vec<&'a Mutant>,
}

fn recorded<'a>(
    view: &View<'_>,
    data: &'a Decisions,
    groups: &mut BTreeMap<&'a str, Trials<'a>>,
) -> Result<(), Reason> {
    checked(view, &data.tree)?;
    if !data.complete || data.trials.is_empty() {
        return Err(Reason::ReportCut);
    }
    let mut seen = HashSet::new();
    for trial in &data.trials {
        let DecisionTrial(path, line, column, kind, was, now, test, baseline, other) = trial;
        view.work()
            .draw(1 + (path.len() + test.len() + was.len() + now.len()) as u64)?;
        if *column == 0
            || *line == 0
            || test.trim().is_empty()
            || was.trim().is_empty()
            || now.trim().is_empty()
            || was.trim() == now.trim()
            || was.contains(['\n', '\r'])
            || baseline != "pass"
            || !matches!(other.as_str(), "pass" | "assertion")
            || !matches!(
                kind.as_str(),
                "branch" | "limit" | "order" | "rounding" | "default"
            )
            || !seen.insert((path, line, column, now, test))
        {
            return Err(Reason::NotRecorded);
        }
        groups.entry(path).or_default().recorded.push(trial);
    }
    Ok(())
}

fn native<'a>(
    view: &View<'_>,
    data: &'a MutantReport,
    groups: &mut BTreeMap<&'a str, Trials<'a>>,
) -> Result<(), Reason> {
    checked(view, &data.tree)?;
    if data.scope != ReportScope::Change
        || data.tests_asked == 0
        || data.tests_asked != data.tests_all
        || data.tests_left_out
        || !data.tests_unasked.is_empty()
        || !data.tests_failing.is_empty()
        || !data.tests_unloaded.is_empty()
        || !data.tests_skipped.is_empty()
        || data.above_limit != 0
        || !data.left_out.is_empty()
    {
        return Err(Reason::ReportCut);
    }
    let mut seen = HashSet::new();
    for m in &data.mutants {
        view.work()
            .draw(1 + (m.path.len() + m.was.len() + m.now.len() + m.reached_by.len()) as u64)?;
        if !matches!(
            m.kind,
            MutantKind::Edge | MutantKind::AndOr | MutantKind::TurnedCondition
        ) {
            continue;
        }
        if !seen.insert((&m.path, m.line)) {
            return Err(Reason::PartUnread);
        }
        groups.entry(&m.path).or_default().native.push(m);
    }
    Ok(())
}

struct Source<'a> {
    file: &'a SourceFile,
    language: SourceLanguage,
    text: String,
    original: String,
    change: Option<&'a ChangedFile>,
}

impl Source<'_> {
    fn place(&self, line: u32) -> Place {
        Place::lines(&self.file.path, LineRange::one(line))
    }

    fn conditions(
        &self,
        view: &View<'_>,
        trials: &Trials<'_>,
        out: &mut Answers<'_>,
        prompts: &mut Prompts,
    ) -> Result<(), Reason> {
        if trials.native.is_empty() {
            return Ok(());
        }
        view.work()
            .draw((self.text.len() + self.original.len()) as u64)?;
        let now = mutants::decisions(self.language, &self.text)?;
        let prior = mutants::decisions(self.language, &self.original)?;
        let index: HashMap<_, _> = now.iter().map(|d| (d.line, d)).collect();
        let old: HashSet<_> = prior
            .iter()
            .map(|d| (&d.function, d.kind, &d.was, &d.now))
            .collect();
        let lines: BTreeSet<_> = trials.recorded.iter().map(|r| r.1 as usize).collect();
        let breaks: Vec<_> = self.text.match_indices('\n').map(|(i, _)| i).collect();
        let line = |byte: usize| 1 + breaks.partition_point(|&i| i < byte);
        for &m in &trials.native {
            let at = self.place(m.line);
            let d = index.get(&m.line).ok_or(Reason::UnclearLink)?;
            // The reported line may be the keyword above a condition or
            // an operator in the middle of a multi-line expression.
            let first = line(d.span.start).min(m.line as usize);
            let last = line(d.span.end.saturating_sub(1)).max(m.line as usize);
            if lines.range(first..=last).next().is_some() {
                return Err(Reason::UnclearLink);
            }
            if (m.kind, &m.function, &m.was, &m.now) != (d.kind, &d.function, &d.was, &d.now) {
                return Err(Reason::UnclearLink);
            }
            if !self.changed(m.line) || old.contains(&(&d.function, d.kind, &d.was, &d.now)) {
                continue;
            }
            if matches!(m.state, MutantState::Noticed | MutantState::Equal) {
                continue;
            }
            if m.state != MutantState::Survived
                || m.reached_by.is_empty()
                || m.reached_by.iter().any(|id| id.trim().is_empty())
                || !m.noticed_by.is_empty()
                || m.why.is_some()
            {
                out.unknown(DECISIONS, at.gap(Reason::NotRecorded));
                continue;
            }
            ask(prompts, at, "condition", &m.was, &m.now);
        }
        Ok(())
    }

    fn changed(&self, line: u32) -> bool {
        self.change
            .is_some_and(|change| change.touches(LineRange::one(line)))
    }

    fn scan(&self, text: &str) -> Result<Tokens, Reason> {
        let mut code = Tokens::default();
        tokens(
            self.language,
            text.as_bytes(),
            &mut Fuel::for_text(text.len()),
            &mut code,
        )?;
        if !code.gaps.is_empty() {
            return Err(Reason::PartUnread);
        }
        Ok(code)
    }

    fn supplied(
        &self,
        view: &View<'_>,
        trials: &[&DecisionTrial],
        prompts: &mut Prompts,
    ) -> Result<(), Reason> {
        if trials.is_empty() {
            return Ok(());
        }
        let code = self.scan(&self.text)?;
        let before = self.scan(&self.original)?;
        let mut results = BTreeMap::new();
        for DecisionTrial(_, line, column, kind, was, now, _, _, result) in trials.iter().copied() {
            let start = code
                .line_starts
                .get((*line - 1) as usize)
                .ok_or(Reason::PartUnread)?;
            let pos = start.checked_add(*column - 1).ok_or(Reason::PartUnread)?;
            let end = pos
                .checked_add(u32::try_from(was.len()).map_err(|_size| Reason::TooLarge)?)
                .ok_or(Reason::TooLarge)?;
            if code.line_of(pos) != *line
                || self.text.get(pos as usize..end as usize) != Some(was)
                || code.start.binary_search(&pos).is_err()
                || code.end.binary_search(&end).is_err()
            {
                return Err(Reason::UnclearLink);
            }
            let key = (line, pos, end, was, now);
            let (label, passed) = results.entry(key).or_insert((kind, true));
            if *label != kind {
                return Err(Reason::UnclearLink);
            }
            *passed &= result == "pass";
        }
        // Results are ordered by source position. A wider expression may
        // describe the very same edit as a narrower span inside it.
        let mut previous_end = 0;
        for ((line, pos, end, was, now), (kind, passed)) in results {
            if pos < previous_end {
                return Err(Reason::UnclearLink);
            }
            previous_end = end;
            if !passed || !self.changed(*line) {
                continue;
            }
            view.work().draw(self.original.len() as u64)?;
            // Compare whole tokens in changed lines. A comment or formatting edit
            // beside an existing limit does not introduce a new choice.
            let left = code.start.partition_point(|&i| i < pos);
            let right = code.end.partition_point(|&i| i <= end);
            let start = left.saturating_sub(2);
            let width = right
                .checked_sub(start)
                .filter(|&n| n > 0)
                .ok_or(Reason::PartUnread)?;
            let previous = self.change.ok_or(Reason::OtherTree)?;
            let existed = (0..before.len()).any(|i| {
                if i + width > before.len() {
                    return false;
                }
                let at = before.line_of(before.start[i + left - start]);
                let slot = previous.removed.partition_point(|r| r.last < at);
                previous.removed.get(slot).is_some_and(|r| r.first <= at)
                    && (0..width).all(|j| {
                        self.text.as_bytes()
                            [code.start[start + j] as usize..code.end[start + j] as usize]
                            == self.original.as_bytes()
                                [before.start[i + j] as usize..before.end[i + j] as usize]
                    })
            });
            if !existed {
                let column = pos - code.line_starts[(*line - 1) as usize] + 1;
                let choice = format!("{kind} at column {column}");
                ask(prompts, self.place(*line), &choice, was, now);
            }
        }
        Ok(())
    }
}

fn ask(prompts: &mut Prompts, place: Place, kind: &str, was: &str, now: &str) {
    let key = crate::sha256::hex(format!("{was}\0{now}").as_bytes());
    let place = place.named(&format!("{kind} {}", &key[..12]));
    let text =
        format!("A recorded test passed both ways. Does the task or a rule call for this {kind}?");
    let mut hit = Finding::new(place, text);
    hit.at_base.push(BaseMatch::NotThere);
    prompts.add(DECISIONS, hit, None);
}

pub(super) fn answer(
    view: &View<'_>,
    out: &mut Answers<'_>,
    prompts: &mut Prompts,
) -> Result<(), Reason> {
    if view.task()?.text.trim().is_empty() {
        return Err(Reason::NoTaskText);
    }
    if view.bases()?.len() != 1 {
        return Err(Reason::NoMergeBase);
    }
    view.change()?;
    let past = view.runs()?.past.as_ref().map_err(|why| *why)?;
    let records = past
        .work_report
        .as_ref()
        .ok()
        .and_then(|r| r.decisions.as_ref());
    let mut groups = BTreeMap::new();
    if let Some(data) = records {
        recorded(view, data, &mut groups)?;
    }
    match &past.mutants {
        Ok(data) if past.mutants_clean => native(view, data, &mut groups)?,
        Ok(_) => return Err(Reason::OtherTree),
        Err(why) if records.is_none() => return Err(*why),
        Err(_) => {}
    }
    let head = view.indexed_files(SideSet::HEAD);
    let base = view.indexed_files(SideSet::base(0));
    view.work().draw(2 * view.sources().files.len() as u64)?;
    out.looked(DECISIONS, 0);
    let mut pending = Prompts::default();
    for (name, trials) in groups {
        let path = Path::new(name);
        let (_, file) = head.get(path).ok_or(Reason::PartUnread)?;
        if file.class != PathClass::Product || file.hidden || file.path.to_str() != Some(name) {
            return Err(Reason::PartUnread);
        }
        let change = change_of(view.sources(), path);
        let old = change
            .and_then(|diff| diff.old_path.as_deref())
            .unwrap_or(path);
        let original = base
            .get(old)
            .map(|(_, f)| view.read_text(f))
            .transpose()?
            .unwrap_or_default();
        let source = Source {
            file,
            language: file.language.ok_or(Reason::UnknownForm)?,
            text: view.read_text(file)?,
            original,
            change,
        };
        let lines = trials
            .native
            .iter()
            .map(|m| m.line)
            .chain(trials.recorded.iter().map(|r| r.1));
        out.looked(
            DECISIONS,
            lines.filter(|&line| source.changed(line)).count() as u64,
        );
        source.conditions(view, &trials, out, &mut pending)?;
        source.supplied(view, &trials.recorded, &mut pending)?;
    }
    prompts.0.append(&mut pending.0);
    Ok(())
}
