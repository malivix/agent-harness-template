//! Public method pairs linked by shared state, directly or through other pairs.
use super::members::{Record, Types};
use super::responses::{Calls, Groups};
use crate::engine::answer::{Amount, Reason, Rests, Sides, Value};
use crate::engine::{BitSet, Work};
use crate::measures::{Answers, MeasureId};
use std::collections::HashMap;

pub(super) const ROW: MeasureId = MeasureId("tcc-lcc");

/// Join smaller components to larger ones and count only newly connected pairs.
pub(super) struct Components {
    parent: Vec<usize>,
    size: Vec<u64>,
}

impl Components {
    pub(super) fn new(count: usize) -> Self {
        Self {
            parent: (0..count).collect(),
            size: vec![1; count],
        }
    }

    pub(super) fn root(&mut self, mut i: usize) -> usize {
        while self.parent[i] != i {
            self.parent[i] = self.parent[self.parent[i]];
            i = self.parent[i];
        }
        i
    }
    pub(super) fn join(&mut self, a: usize, b: usize) -> u64 {
        let mut left = self.root(a);
        let mut right = self.root(b);
        if left == right {
            return 0;
        }
        if self.size[left] < self.size[right] {
            std::mem::swap(&mut left, &mut right);
        }
        self.parent[right] = left;
        let new = self.size[left] * self.size[right];
        self.size[left] += self.size[right];
        new
    }
}

/// Follow private calls transitively. A mark for this traversal prevents
/// recursion and diamond paths from charging a field twice.
pub(super) fn connected(
    ty: &Record,
    calls: &Calls,
    count: usize,
    work: &Work,
) -> Result<(u64, u64, u64), Reason> {
    let n = u32::try_from(ty.fields.len()).map_err(|_overflow| Reason::TooLarge)?;
    let m = count as u64;
    let pairs = m.saturating_mul(m - 1) / 2;
    work.draw((pairs + m).saturating_mul(u64::from(n.div_ceil(64))))?;
    let fields: HashMap<_, _> = ty.fields.keys().copied().zip(0..).collect();
    let mut groups = Components::new(count);
    let mut prior = Vec::with_capacity(count);
    let mut seen = vec![usize::MAX; ty.methods.len()];
    let mut next = Vec::new();
    let mut tight = 0;
    let mut loose = 0;
    for (i, method) in ty.methods.iter().enumerate() {
        if !method.visible {
            continue;
        }
        let mut used = BitSet::with_room(n);
        next.push(i);
        while let Some(j) = next.pop() {
            if seen[j] == i {
                continue;
            }
            seen[j] = i;
            let own = &ty.methods[j].fields;
            work.draw(1 + own.len() as u64 + calls.helpers[j].len() as u64)?;
            for name in own {
                used.insert(fields[name]);
            }
            next.extend_from_slice(&calls.helpers[j]);
        }
        for (k, other) in prior.iter().enumerate() {
            if used.intersects(other) {
                tight += 1;
                loose += groups.join(k, prior.len());
            }
        }
        prior.push(used);
    }
    Ok((pairs, tight, loose))
}

pub(super) fn show(
    head: &Types,
    groups: &Groups,
    work: &Work,
    out: &mut Answers<'_>,
) -> Result<(), Reason> {
    out.looked(ROW, head.len() as u64);
    for (key, ty) in head {
        let Some(place) = &ty.place else { continue };
        let group = &groups[key];
        let count = ty.methods.iter().filter(|m| m.visible).count();
        if group.unclear || ty.fields_unclear {
            out.unresolved_item(ROW, place.gap(Reason::UnclearLink));
            continue;
        }
        if count < 2 || ty.fields.is_empty() {
            out.unresolved_item(ROW, place.gap(Reason::Undefined));
            continue;
        }
        let (all, tight, loose) = connected(ty, group, count, work)?;
        let name = place.name.as_deref().unwrap_or_default();
        for (label, n, how) in [
            ("TCC", tight, "share a field"),
            ("LCC", loose, "connect directly or through other pairs"),
        ] {
            let at = place.clone().named(&format!("{name} {label}"));
            let value = Value::exact(Amount::Share {
                part: n,
                whole: all,
            });
            out.explain(ROW,&at,format!("{n} of {all} public method pairs {how}, including fields used by private helpers."));
            out.value(ROW, at, Sides::head(value), Rests::OnPlace);
        }
    }
    Ok(())
}
