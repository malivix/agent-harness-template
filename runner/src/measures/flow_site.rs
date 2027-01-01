//! Pair the functions kept for flow with their counterparts at each base.
pub(super) mod ranked;
use super::View;
use super::shape::functions::{Old, bases, old};
use crate::engine::answer::{BaseValue, PairKind, Place, Reason, Value};
use crate::engine::facts::{Function, FunctionFlags, RowRef, SideSet, SourceFile};
use crate::engine::{Project, Work};

pub(super) struct Site<'a> {
    head: &'a Project,
    earlier: &'a [Project],
    file: &'a SourceFile,
    function: &'a Function,
    pub(super) at: RowRef,
    pub(super) sampled: bool,
    pub(super) same_file: bool,
}

pub(super) fn visit(view: &View<'_>, mut take: impl FnMut(Site<'_>)) -> Result<(), Reason> {
    let earlier = bases(view)?;
    let head = view.head();
    let kept = head.kept(view.work())?;
    view.work()
        .draw(kept.len() as u64 * (1 + earlier.len() as u64))?;
    for own in kept {
        let at = own.row;
        let function = head.function(at).ok_or(Reason::PartUnread)?;
        let file = view.sources().file(at.file).ok_or(Reason::PartUnread)?;
        if !file.class.may_get_finding() || function.flags.has(FunctionFlags::NO_BODY) {
            continue;
        }
        let same_file = (0..earlier.len()).all(|i| file.side.has(SideSet::base(i)));
        take(Site {
            head,
            earlier,
            file,
            function,
            at,
            sampled: own.in_sample,
            same_file,
        });
    }
    Ok(())
}

impl Site<'_> {
    pub(super) fn place(&self) -> Place {
        Place::lines(&self.file.path, self.function.lines).named(self.head.name(self.function.name))
    }

    /// Compute related values in one pass on each side. Equal tokens alone
    /// cannot settle equality because Python indentation can change the graph.
    pub(super) fn before<const N: usize>(
        &self,
        work: &Work,
        measure: impl Fn(&Project, RowRef, &Work) -> Result<[Value; N], Reason>,
    ) -> (bool, [Vec<BaseValue>; N]) {
        let mut same_tokens = true;
        let mut sides = std::array::from_fn(|_| Vec::new());
        if !self.same_file {
            for (i, base) in self.earlier.iter().enumerate() {
                let prior = old(base, i, self.at, self.file);
                same_tokens &= match prior {
                    Old::At(id, pair) if pair != PairKind::Guessed => base
                        .function(id)
                        .is_some_and(|f| f.body == self.function.body),
                    Old::At(..) | Old::Unknown | Old::Absent => false,
                };
                let results = self.values(base, &prior, |id| measure(base, id, work));
                for (column, value) in sides.iter_mut().zip(results) {
                    column.push(value);
                }
            }
        }
        (same_tokens, sides)
    }

    fn values<const N: usize>(
        &self,
        base: &Project,
        prior: &Old,
        measure: impl FnOnce(RowRef) -> Result<[Value; N], Reason>,
    ) -> [BaseValue; N] {
        let (at, pair) = match prior {
            Old::Absent => return std::array::from_fn(|_| BaseValue::Absent),
            Old::Unknown => return std::array::from_fn(|_| BaseValue::Unknown(Reason::PartUnread)),
            Old::At(at, pair) => (*at, *pair),
        };
        if base
            .function(at)
            .is_some_and(|f| f.flags.has(FunctionFlags::NO_BODY))
        {
            return std::array::from_fn(|_| BaseValue::Absent);
        }
        let path = base
            .sources()
            .file(at.file)
            .filter(|old| old.path != self.file.path)
            .map(|old| std::sync::Arc::clone(&old.path));
        match measure(at) {
            Ok(values) => values.map(|value| BaseValue::Known {
                value,
                pair,
                path: path.clone(),
            }),
            Err(why) => std::array::from_fn(|_| BaseValue::Unknown(why)),
        }
    }
}
