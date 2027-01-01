//! Translate option values once, before projecting onto pairs or triples.
use crate::config::declared::Combinations;
use crate::engine::{Work, answer::Reason};
use std::collections::{BTreeMap, BTreeSet};

type Pattern = Vec<(usize, usize)>;
pub(super) struct Space<'a> {
    pub spec: &'a Combinations,
    pub axes: Vec<(&'a str, &'a [String])>,
    pub tests: Vec<Vec<usize>>,
    pub excluded: Vec<Pattern>,
}
fn pattern(
    axes: &[(&str, &[String])],
    values: &BTreeMap<String, String>,
    work: &Work,
) -> Result<Pattern, Reason> {
    if values.is_empty() {
        return Err(Reason::UnknownForm);
    }
    work.draw(axes.len() as u64)?;
    let mut ids = Vec::new();
    for (i, &(key, domain)) in axes.iter().enumerate() {
        if let Some(value) = values.get(key) {
            work.draw(1 + domain.len() as u64)?;
            let index = domain
                .iter()
                .position(|v| v == value)
                .ok_or(Reason::UnknownForm)?;
            ids.push((i, index));
        }
    }
    if ids.len() != values.len() {
        return Err(Reason::UnknownForm);
    }
    Ok(ids)
}

impl<'a> Space<'a> {
    pub(super) fn read(spec: &'a Combinations, work: &Work) -> Result<Self, Reason> {
        if spec.version != 1
            || spec.name.trim().is_empty()
            || spec.name.contains(['\n', '\r'])
            || spec.source.trim().is_empty()
            || spec.options.is_empty()
            || !matches!(spec.strength, None | Some(1..=3))
        {
            return Err(Reason::UnknownForm);
        }
        let mut axes = Vec::new();
        for (key, values) in &spec.options {
            work.draw(1 + key.len() as u64 + values.len() as u64)?;
            if key.trim().is_empty() || key.contains(['\n', '\r']) || values.is_empty() {
                return Err(Reason::UnknownForm);
            }
            let mut distinct = BTreeSet::new();
            for text in values {
                work.draw(1 + text.len() as u64)?;
                if text.trim().is_empty() || text.contains(['\n', '\r']) || !distinct.insert(text) {
                    return Err(Reason::UnknownForm);
                }
            }
            axes.push((key.as_str(), values.as_slice()));
        }
        let excluded = spec
            .exclude
            .iter()
            .map(|rule| pattern(&axes, rule, work))
            .collect::<Result<Vec<_>, _>>()?;
        let mut space = Self {
            spec,
            axes,
            tests: Vec::new(),
            excluded,
        };
        for row in &spec.completed {
            let cells = pattern(&space.axes, row, work)?;
            let ids: Vec<_> = cells.into_iter().map(|(_, value)| value).collect();
            if ids.len() != space.axes.len() || !space.valid(&ids, work)? {
                return Err(Reason::UnknownForm);
            }
            space.tests.push(ids);
        }
        Ok(space)
    }
    pub(super) fn valid(&self, ids: &[usize], work: &Work) -> Result<bool, Reason> {
        for pattern in &self.excluded {
            work.draw(1 + pattern.len() as u64)?;
            if pattern.iter().all(|&(axis, value)| ids[axis] == value) {
                return Ok(false);
            }
        }
        Ok(true)
    }
    pub(super) fn changed(
        &self,
        old: &[Option<&Combinations>],
        work: &Work,
    ) -> Result<Vec<bool>, Reason> {
        let mut flags = Vec::new();
        for &(name, domain) in &self.axes {
            let now: BTreeSet<_> = domain.iter().collect();
            let mut changed = false;
            for base in old {
                let Some(values) = base.and_then(|s| s.options.get(name)) else {
                    changed = true;
                    break;
                };
                work.draw(1 + domain.len() as u64 + values.len() as u64)?;
                let set: BTreeSet<_> = values.iter().collect();
                if set.len() != values.len() || set.is_empty() {
                    return Err(Reason::UnknownForm);
                }
                changed |= now != set;
            }
            flags.push(changed);
        }
        Ok(flags)
    }
}
