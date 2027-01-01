//! A repeated invocation does not add a neighbor.
use super::{Answers, MeasureId, Model, Read, SideSet, View, Work};
use crate::engine::answer::{BaseValue, Rests, Sides, Value};

pub(super) const ROW: MeasureId = MeasureId("service-coupling-indices");
const LABELS: [&str; 3] = ["incoming", "outgoing", "mutual"];

fn counts(model: &Model, work: &Work) -> Read<Vec<[u64; 3]>> {
    let graph = model.graph(work, super::Edges::All)?;
    let mut result = vec![[0, 0, 0]; model.services.len()];
    let mut reverse = vec![Vec::new(); model.services.len()];
    for (from, _) in (0u32..).zip(&model.services) {
        let targets = graph.targets(from);
        work.draw(targets.len() as u64 + 1)?;
        for &to in targets {
            reverse[to as usize].push(from);
        }
    }
    for (id, incoming) in (0u32..).zip(reverse) {
        let outgoing = graph.targets(id);
        work.draw((incoming.len() + outgoing.len() + 1) as u64)?;
        let mut back = incoming.iter().peekable();
        let mut mutual = 0;
        for to in outgoing {
            while back.next_if(|&n| n < to).is_some() {}
            if back.next_if(|&n| n == to).is_some() {
                mutual += 1;
            }
        }
        result[id as usize] = [incoming.len() as u64, outgoing.len() as u64, mutual];
    }
    Ok(result)
}
pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Read<()> {
    let bases = view.base_declared()?;
    let head = Model::read(view, out, ROW, SideSet::HEAD)?;
    let now = counts(&head, view.work())?;
    let mut previous = Vec::new();
    for (i, base) in bases.iter().enumerate() {
        if base.services.is_empty() {
            previous.push((std::collections::HashMap::new(), Vec::new()));
            continue;
        }
        let old = Model::read(view, out, ROW, SideSet::base(i))?;
        let prior = counts(&old, view.work())?;
        previous.push((old.by_name, prior));
    }
    out.looked(ROW, now.len() as u64);
    for (id, values) in (0u32..).zip(now) {
        let name = &head.services[id as usize].name;
        view.work().draw((previous.len() + 1) as u64)?;
        for (i, label) in LABELS.iter().enumerate() {
            let mut sides = Sides::head(Value::count(values[i]));
            for (names, earlier) in &previous {
                let base = names.get(name).map_or(BaseValue::Absent, |&n| {
                    BaseValue::same(Value::count(earlier[n as usize][i]))
                });
                sides.bases.push(base);
            }
            out.value(ROW, head.site(id, label), sides, Rests::OnPlace);
        }
    }
    Ok(())
}
