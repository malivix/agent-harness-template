//! Match an optional value to the normal results of its own examples.
use super::{
    Answers, FALLBACK, Finding, Gap, LineRange, NAME, Place, Reason, Sides, Value, View, change_of,
    grouped, tool_reports,
};
use crate::adapters::fallback_form;
use crate::engine::answer::BaseMatch;
use crate::engine::facts::{ChangeStatus, PathClass, SideSet, SourceLanguage};
use std::collections::BTreeMap;

pub(super) fn report(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let mut seen = BTreeMap::new();
    if let Some(evidence) = tool_reports::evidence(view, out, FALLBACK, NAME) {
        for ((path, line, name), group) in grouped(evidence, FALLBACK)? {
            if seen.insert(path, (line, name, group)).is_some() {
                return Err(Reason::UnclearLink);
            }
        }
    }
    let one_base = view.bases().is_ok_and(|sides| sides.len() == 1);
    let before = view.indexed_files(SideSet::base(0));
    for file in &view.sources().files {
        if !file.side.has(SideSet::HEAD)
            || file.class != PathClass::Product
            || !file.language.is_some_and(|lang| out.reads(FALLBACK, lang))
        {
            continue;
        }
        let path = file.path.to_str().ok_or(Reason::Unreadable)?;
        let Some(change) = change_of(view.sources(), &file.path) else {
            // The adapter already checked the complete source and suite at this revision.
            seen.remove(path);
            continue;
        };
        let text = view.read_text(file)?;
        let Some((name, line, site, literal)) = fallback_form(&file.path, &text) else {
            out.unknown(FALLBACK, Gap::file(&file.path, Reason::UnknownForm));
            continue;
        };
        let place = Place::lines(&file.path, LineRange::one(site)).named(name);
        let group = seen.remove(path);
        if group
            .as_ref()
            .is_some_and(|(at, who, _)| *at != line || *who != name)
        {
            return Err(Reason::OtherTree);
        }
        let first = site - u32::from(file.language == Some(SourceLanguage::Python));
        if !change.touches(LineRange { first, last: site }) {
            continue;
        }
        let Some((_, _, group)) = group else {
            out.unknown(FALLBACK, place.gap(Reason::NotReported));
            continue;
        };
        let normal = group.count("normal")?;
        let equal = group.count("equal")?;
        if normal == 0 || equal > normal || group.values.len() != 2 {
            out.unknown(FALLBACK, place.gap(Reason::NotReported));
            continue;
        }
        if equal == 0 {
            continue;
        }
        let note = format!("The fallback {literal} also occurred as a normal result.");
        let mut hit = Finding::new(place, note);
        hit.sides = Sides::head(Value::count(equal));
        if one_base {
            let prior = change.old_path.as_ref().unwrap_or(&file.path);
            if let Some((_, old)) = before.get(prior.as_ref()) {
                let code = view.read_text(old)?;
                if let Some((previous, _, _, value)) = fallback_form(prior, &code)
                    && previous == name
                {
                    hit.at_base.push(BaseMatch::from(value == literal));
                }
            } else if change.status == ChangeStatus::Added {
                hit.at_base.push(BaseMatch::NotThere);
            }
        }
        out.finding(FALLBACK, hit);
    }
    if !seen.is_empty() {
        out.unknown(FALLBACK, Gap::whole(Reason::OtherTree));
    }
    Ok(())
}
