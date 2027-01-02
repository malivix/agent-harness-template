//! Test single-output functional dependencies supplied by a project.
use crate::config::declared::ColumnRule;
use crate::engine::{Work, answer::Reason};
use std::collections::{BTreeMap, BTreeSet};

struct Model<'a> {
    all: u64,
    rules: Vec<(u64, u64)>,
    work: &'a Work,
}

impl Model<'_> {
    fn closure(&self, mut set: u64) -> Result<u64, Reason> {
        loop {
            self.work.draw(1 + self.rules.len() as u64)?;
            let previous = set;
            for &(by, field) in &self.rules {
                if by & set == by {
                    set |= field;
                }
            }
            if previous == set {
                return Ok(set);
            }
        }
    }

    /// A column belongs to a minimal key iff some set needs it to
    /// determine the table. Include all mandatory columns up front.
    fn prime(&self, field: u64) -> Result<bool, Reason> {
        let optional = self.rules.iter().fold(0, |mask, (_, f)| mask | f);
        let required = self.all & !optional;
        let choices = optional & !field;
        let mut subset = choices;
        loop {
            let set = required | subset;
            if self.closure(set)? != self.all && self.closure(set | field)? == self.all {
                return Ok(true);
            }
            if subset == 0 {
                return Ok(false);
            }
            subset = (subset - 1) & choices;
        }
    }
}

pub(super) fn violations<'a>(
    work: &Work,
    rule: &'a ColumnRule,
    columns: &BTreeSet<&str>,
) -> Result<BTreeMap<&'a str, String>, Reason> {
    let mut found = BTreeMap::new();
    if rule.dependencies.is_empty() {
        return Ok(found);
    }
    if !rule.complete {
        return Err(Reason::PartUnread);
    }
    if columns.len() > u64::BITS as usize {
        return Err(Reason::TooLarge);
    }
    let bits: BTreeMap<_, _> = columns
        .iter()
        .enumerate()
        .map(|(i, &s)| (s, 1_u64 << i))
        .collect();
    let bit = |name: &str| bits.get(name).copied().ok_or(Reason::UnclearLink);
    let mut model = Model {
        work,
        all: bits.values().fold(0, |mask, b| mask | b),
        rules: Vec::new(),
    };
    for d in &rule.dependencies {
        work.draw(1 + d.by.len() as u64)?;
        let mut by = 0;
        for name in &d.by {
            let x = bit(name)?;
            if by & x != 0 {
                return Err(Reason::UnknownForm);
            }
            by |= x;
        }
        model.rules.push((by, bit(&d.field)?));
    }
    let mut tested = 0;
    for (d, &(by, field)) in rule.dependencies.iter().zip(&model.rules) {
        if by & field != 0 || tested & field != 0 || model.closure(by)? == model.all {
            continue;
        }
        tested |= field;
        if !model.prime(field)? {
            let source = if d.by.is_empty() {
                "the empty set".to_owned()
            } else {
                d.by.join(", ")
            };
            found.insert(d.field.as_str(), source);
        }
    }
    Ok(found)
}
