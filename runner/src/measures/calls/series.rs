//! How many series a single label site can make, without observing traffic.
mod bindings;
mod guard;
mod labels;
use super::{
    Answers, Choices, FileText, HashMap, HashSet, LineRange, MeasureId, NAME, Notes, Place, Reason,
    View, changed,
};
use crate::engine::answer::{Amount, Bound, Rests, Sides, Value};
use crate::engine::facts::{Note, SourceLanguage, TokenKind};
use crate::measures::marks::code::Code;
use bindings::Bindings;

pub(super) const ROW: MeasureId = MeasureId("metric-label-series");
const SITE: u16 = 58;
const DOMAIN: u16 = 59;
const OPEN: i64 = 0;
const UNBOUNDED: i64 = -1;
const METHOD: i64 = -2;

pub(super) fn note(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let code = Code::new(file);
    let mut names = Bindings::new(&code);
    let keywords = file
        .tree
        .arguments
        .iter()
        .filter_map(|arg| arg.name)
        .collect::<HashSet<_>>();
    let mut scope = Vec::new();
    let mut depth = 0u32;
    let mut left = code.len().saturating_mul(2);
    let mut functions = file.tree.functions.iter().enumerate().peekable();
    for at in 0..code.len() {
        while scope.last().is_some_and(|&(_, last)| last < at) {
            scope.pop();
        }
        while let Some((id, f)) = functions.next_if(|(_, f)| f.span.first <= at) {
            let id = u32::try_from(id).map_err(|_size| Reason::TooLarge)?;
            scope.push((id, f.span.last));
            names.parameters(&code, id, f);
        }
        let owner = scope.last().map(|&(id, _)| id);
        if code.kind(at) == TokenKind::Indent || code.text(at) == "{" {
            depth += 1;
        }
        if code.kind(at) == TokenKind::Dedent || code.text(at) == "}" {
            depth = depth.saturating_sub(1);
        }
        if code.text(at) == "if" {
            names.guard = if depth == 1 && owner.is_some() {
                guard::Guard::read(&code, at)
            } else {
                None
            };
        }
        if matches!(code.text(at), "=" | ":=")
            && at > 0
            && code.is_name(at - 1)
            && !keywords.contains(&(at - 1))
        {
            names.assign(&code, owner, at);
        }
        if !code.is_name(at) {
            continue;
        }
        names.invalidate(&code, owner, at);
        if let Some(site) = names.call(&code, owner, at) {
            labels::record(&code, &names, (owner, site), notes, &mut left)?;
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Size {
    Finite(u64, Bound),
    Unlimited,
    Unclear,
    Overflow,
}
impl Size {
    fn factor(note: &Note, lang: SourceLanguage, choices: &Choices) -> Result<Self, Reason> {
        if let Some(ty) = note.name {
            return Ok(choices
                .domain(lang, ty)?
                .filter(|values| !values.is_empty())
                .map_or(Self::Unclear, |values| {
                    Self::Finite(values.len() as u64, Bound::Exact)
                }));
        }
        Ok(match note.value {
            UNBOUNDED => Self::Unlimited,
            METHOD => Self::Finite(9, Bound::AtMost),
            OPEN => Self::Unclear,
            n if n < METHOD => Self::Finite(n.unsigned_abs() - 2, Bound::AtMost),
            count => Self::Finite(
                u64::try_from(count).map_err(|_value| Reason::UnknownForm)?,
                Bound::Exact,
            ),
        })
    }

    fn times(self, other: Self) -> Self {
        match (self, other) {
            (Self::Unlimited, _) | (_, Self::Unlimited) => Self::Unlimited,
            (Self::Unclear, _) | (_, Self::Unclear) => Self::Unclear,
            (Self::Overflow, _) | (_, Self::Overflow) => Self::Overflow,
            (Self::Finite(a, x), Self::Finite(b, y)) => a.checked_mul(b).map_or_else(
                || {
                    if x == Bound::Exact && y == Bound::Exact {
                        Self::Overflow
                    } else {
                        Self::Unclear
                    }
                },
                |n| Self::Finite(n, x.join(y)),
            ),
        }
    }

    fn of(labels: &[Note], lang: SourceLanguage, choices: &Choices) -> Result<Self, Reason> {
        let mut size = Self::Finite(1, Bound::Exact);
        for label in labels {
            let factor = Self::factor(label, lang, choices);
            size = size.times(match factor {
                Err(Reason::UnclearLink) => Self::Unclear,
                other => other?,
            });
        }
        Ok(size)
    }

    fn amount(self) -> Option<f64> {
        let n = match self {
            Self::Finite(n, _) => n,
            Self::Unlimited => 101,
            Self::Overflow => u64::MAX,
            Self::Unclear => return None,
        };
        Amount::Count(n).as_number()
    }

    fn report(self, place: Place, out: &mut Answers<'_>) {
        let (number, bound, message) = match self {
            Self::Finite(n, Bound::AtMost) => (
                n,
                Bound::AtMost,
                format!("At most {n} series from the recognized label values"),
            ),
            Self::Finite(n, bound) => (
                n,
                bound,
                format!(
                    "{n} possible label combination{}",
                    if n == 1 { "" } else { "s" }
                ),
            ),
            Self::Unlimited => (
                101,
                Bound::AtLeast,
                "An unbounded label can create more than 100 series".to_owned(),
            ),
            Self::Overflow => (
                u64::MAX,
                Bound::AtLeast,
                "The label combinations exceed the counting range".to_owned(),
            ),
            Self::Unclear => {
                out.unknown(ROW, place.gap(Reason::UnknownForm));
                return;
            }
        };
        out.explain(ROW, &place, message);
        out.value(
            ROW,
            place,
            Sides::head(Value {
                amount: Amount::Count(number),
                bound,
            }),
            Rests::OnPlace,
        );
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let work = view.work();
    let project = view.head();
    let (choices, bases) = crate::measures::shape::functions::index_sides(view, |side, budget| {
        Choices::of(side, budget, NAME)
    })?;
    let mut others = Vec::new();
    let mut seen = 0;
    for record in project.records() {
        let file = view.sources().file(record.file).ok_or(Reason::PartUnread)?;
        if !file.class.may_get_finding() || !out.reads(ROW, record.language) {
            continue;
        }
        let notes = record.notes_of(NAME);
        work.draw(1 + notes.len() as u64)?;
        let mut remaining = notes;
        while let Some((site, rest)) = remaining.split_first() {
            remaining = rest;
            if site.kind != SITE {
                continue;
            }
            let n = rest.iter().take_while(|n| n.kind == DOMAIN).count();
            let labels = &rest[..n];
            remaining = &rest[n..];
            let size = Size::of(labels, record.language, &choices)?;
            seen += 1;
            let mut same = !changed::is_changed(file);
            if same {
                for base in &bases {
                    work.draw(1 + labels.len() as u64)?;
                    same &= Size::of(labels, record.language, base)? == size;
                }
            }
            let place = Place::lines(&file.path, LineRange::one(site.line));
            if !same {
                size.report(place, out);
            } else if let Some(value) = size.amount() {
                others.push(value);
            } else {
                out.unknown_before(ROW, place.gap(Reason::UnknownForm));
            }
        }
    }
    if view.all_files_available()
        && project.settings().gaps.is_empty()
        && project.records().iter().all(|r| r.gaps.is_empty())
    {
        out.weighed(ROW);
    }
    out.looked(ROW, seen);
    out.population(ROW, others);
    Ok(())
}
