//! A matching total proves coverage only after proving disjointness.
use crate::config::declared::DecisionTable;
use crate::engine::{
    Work,
    answer::{Finding, Place, Reason},
};
use crate::measures::{Answers, MeasureId, View};
use std::collections::BTreeSet;
use toml::Value;

pub(super) const ROW: MeasureId = MeasureId("decision-table-complete");
type Rule = Vec<Option<usize>>;
struct Table<'a> {
    source: &'a DecisionTable,
    columns: Vec<&'a [Value]>,
    rules: Vec<Rule>,
    size: u128,
}

fn simple(v: &Value) -> bool {
    matches!(v, Value::Boolean(_) | Value::Integer(_))
        || v.as_str()
            .is_some_and(|s| !s.trim().is_empty() && !s.contains(['\n', '\r']))
}

fn check_domain(values: &[Value], work: &Work) -> Result<(), Reason> {
    let Some(first) = values.first() else {
        return Err(Reason::UnknownForm);
    };
    for (i, v) in values.iter().enumerate() {
        work.draw(i as u64 + 1)?;
        if !simple(v)
            || v.as_str() == Some("*")
            || std::mem::discriminant(first) != std::mem::discriminant(v)
            || values[..i].contains(v)
        {
            return Err(Reason::UnknownForm);
        }
    }
    Ok(())
}

impl<'a> Table<'a> {
    fn read(source: &'a DecisionTable, work: &Work) -> Result<Self, Reason> {
        let width = source.columns.len();
        if width == 0 {
            return Err(Reason::UnknownForm);
        }
        if width > u128::BITS as usize {
            return Err(Reason::TooLarge);
        }
        work.draw((width as u64).saturating_mul(1 + source.rows.len() as u64))?;
        let mut size = 1u128;
        let mut columns = Vec::new();
        for (name, values) in &source.columns {
            if name.trim().is_empty() || name == "then" || name.contains(['\n', '\r']) {
                return Err(Reason::UnknownForm);
            }
            check_domain(values, work)?;
            size = size
                .checked_mul(values.len() as u128)
                .ok_or(Reason::TooLarge)?;
            columns.push(values.as_slice());
        }
        let mut rules = Vec::new();
        for row in &source.rows {
            if row.len() != width + 1 || !row.get("then").is_some_and(simple) {
                return Err(Reason::UnknownForm);
            }
            let mut cells = Vec::new();
            for (name, values) in &source.columns {
                let value = row.get(name).ok_or(Reason::UnknownForm)?;
                work.draw(values.len() as u64)?;
                cells.push(if value.as_str() == Some("*") {
                    None
                } else {
                    Some(
                        values
                            .iter()
                            .position(|v| v == value)
                            .ok_or(Reason::UnknownForm)?,
                    )
                });
            }
            rules.push(cells);
        }
        Ok(Self {
            source,
            columns,
            rules,
            size,
        })
    }

    fn overlap(&self, work: &Work) -> Result<Option<(usize, usize)>, Reason> {
        for (j, right) in self.rules.iter().enumerate() {
            for (i, left) in self.rules[..j].iter().enumerate() {
                work.draw(self.columns.len() as u64)?;
                if left
                    .iter()
                    .zip(right)
                    .all(|(a, b)| a.is_none() || b.is_none() || a == b)
                {
                    return Ok(Some((i + 1, j + 1)));
                }
            }
        }
        Ok(None)
    }

    fn disjoint_size(&self) -> u128 {
        self.rules
            .iter()
            .map(|rule| {
                rule.iter()
                    .zip(&self.columns)
                    .filter(|(cell, _)| cell.is_none())
                    .map(|(_, domain)| domain.len() as u128)
                    .product::<u128>()
            })
            .sum()
    }

    // A rule with no conditions left covers this whole branch. Skip columns
    // without constraints instead of expanding a long run of wildcards.
    fn missing(
        &self,
        work: &Work,
        rules: &[&Rule],
        from: usize,
        input: &mut [usize],
    ) -> Result<bool, Reason> {
        let width = self.columns.len();
        work.draw(1 + (width as u64) * (1 + rules.len() as u64))?;
        if rules.is_empty() {
            return Ok(true);
        }
        let mut split = width;
        for rule in rules {
            let Some(i) = rule[from..].iter().position(Option::is_some) else {
                return Ok(false);
            };
            split = split.min(from + i);
        }
        for option in 0..self.columns[split].len() {
            work.draw(1 + rules.len() as u64)?;
            input[split] = option;
            let rest: Vec<_> = rules
                .iter()
                .copied()
                .filter(|r| r[split].is_none_or(|v| v == option))
                .collect();
            if self.missing(work, &rest, split + 1, input)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn example(&self, work: &Work) -> Result<Option<String>, Reason> {
        let mut input = vec![0; self.columns.len()];
        let rules: Vec<_> = self.rules.iter().collect();
        if !self.missing(work, &rules, 0, &mut input)? {
            return Ok(None);
        }
        // Recheck the witness against every original row before reporting it.
        if self.rules.iter().any(|r| {
            r.iter()
                .zip(&input)
                .all(|(cell, &v)| cell.is_none_or(|n| n == v))
        }) {
            return Err(Reason::UnknownForm);
        }
        let names = self
            .source
            .columns
            .iter()
            .zip(input)
            .map(|((name, values), index)| format!("{name}={}", values[index]));
        Ok(Some(names.collect::<Vec<_>>().join(", ")))
    }

    fn report(&self, work: &Work, out: &mut Answers<'_>) -> Result<(), Reason> {
        let name = &self.source.name;
        let overlap = self.overlap(work)?;
        if overlap.is_none() && self.disjoint_size() == self.size {
            return Ok(());
        }
        let missing = self.example(work)?;
        let place = |kind: &str| Place::project().named(&format!("{name} {kind}"));
        if let Some((a, b)) = overlap {
            out.finding(
                ROW,
                Finding::new(
                    place("overlap"),
                    format!("Rules {a} and {b} overlap in {name}."),
                ),
            );
        }
        if let Some(input) = missing {
            out.finding(
                ROW,
                Finding::new(
                    place("missing"),
                    format!("No rule in {name} covers {input}."),
                ),
            );
        }
        Ok(())
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let tables = &view.declared()?.tables;
    if tables.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    let mut names = BTreeSet::new();
    for t in tables {
        if t.name.trim().is_empty() || t.name.contains(['\n', '\r']) || !names.insert(&t.name) {
            return Err(Reason::UnknownForm);
        }
    }
    out.looked(ROW, tables.len() as u64);
    for t in tables {
        Table::read(t, view.work())?.report(view.work(), out)?;
    }
    Ok(())
}
