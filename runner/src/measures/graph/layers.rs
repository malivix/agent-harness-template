//! Approximate Decoupling Level and M-score on the same layered import graph.
use super::side::Side;
use crate::engine::Work;
use crate::engine::answer::{Gap, Reason, Rests};
use crate::measures::{Answers, MeasureId, View};

pub(super) const ROW: MeasureId = MeasureId("decoupling-m-score");
const DL: &str = "Decoupling Level";
const M: &str = "M-score";

#[derive(Clone, Default)]
struct Group {
    size: u32,
    depth: u32,
    inside: u32,
    incoming: u32,
    clients: u32,
    last: Option<u32>,
}

impl Group {
    fn contributions(&self, lower: u32) -> (f64, f64) {
        let size = f64::from(self.size);
        let penalty = if self.size > 5 {
            5_f64.ln() / size.ln()
        } else {
            1.0
        };
        let (dl, external) = if lower == 0 {
            (penalty, 1.0)
        } else {
            let below = f64::from(lower);
            (
                1.0 - f64::from(self.clients) / below,
                1.0 - f64::from(self.incoming) / (below * size),
            )
        };
        // Equation 7 applies the internal density penalty from five members.
        let internal = if self.size >= 5 {
            1.0 - f64::from(self.inside) / (size * (size - 1.0))
        } else {
            1.0
        };
        (size * dl, size * penalty * external * internal)
    }
}

fn measure(side: &Side<'_>, work: &Work) -> Result<(u32, f64, f64), Reason> {
    let graph = side.graph()?;
    let cycles = graph.components(work)?;
    let depths = graph.layers(work)?;
    work.draw(1 + u64::from(side.count()) * 5 + side.edges.len() as u64)?;
    let mut groups = vec![Group::default(); cycles.count as usize];
    let mut lower = vec![0_u32; cycles.count as usize];
    let index = |node: u32| cycles.of[node as usize] as usize;
    for node in side.modules() {
        let own = index(node);
        let depth = depths[node as usize];
        groups[own].depth = depth;
        groups[own].size += 1;
        lower[depth as usize] += 1;
        for &target in graph.targets(node) {
            let dest = index(target);
            let group = &mut groups[dest];
            if own == dest {
                group.inside += 1;
            } else {
                group.incoming += 1;
                // All links from this client arrive together, one per distinct target.
                if group.last != Some(node) {
                    group.clients += 1;
                    group.last = Some(node);
                }
            }
        }
    }
    // A client has greater depth than its dependencies. Exclude its own layer.
    let mut count = 0;
    for here in lower.iter_mut().rev() {
        count += std::mem::replace(here, count);
    }
    if count == 0 {
        return Err(Reason::Undefined);
    }
    let (mut dl, mut score) = (0.0, 0.0);
    for group in groups.iter().filter(|g| g.size > 0) {
        let (a, b) = group.contributions(lower[group.depth as usize]);
        dl += a;
        score += b;
    }
    Ok((count, dl / f64::from(count), score / f64::from(count)))
}

/// Use only the most recent twenty exact readings of the same quantity.
fn comparison(view: &View<'_>, name: &str, now: f64) -> Result<String, Reason> {
    let Some(history) = view
        .runs()
        .ok()
        .and_then(|runs| runs.past.as_ref().ok())
        .and_then(|past| past.values.as_ref().ok())
    else {
        return Ok(String::new());
    };
    let (mut sum, mut count) = (0.0, 0);
    for run in history.iter().rev() {
        view.work().draw(1 + run.values.len() as u64)?;
        if run.kind != "value" || run.check != "scheduled" {
            continue;
        }
        let mut matches = run
            .values
            .iter()
            .filter(|(row, item, _)| row == ROW.0 && item == name);
        let Some((_, _, data)) = matches.next() else {
            continue;
        };
        let Some(value) = data["number"].as_f64() else {
            break;
        };
        if matches.next().is_some() || data["bound"] != "exact" || !(0.0..=1.0).contains(&value) {
            break;
        }
        sum += value;
        count += 1;
        if count == 20 {
            let mean = sum / 20.0;
            return Ok(format!(
                " Mean of 20 earlier values {mean:.4}, change {:+.4}.",
                now - mean
            ));
        }
    }
    Ok(String::new())
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    view.remaining(|view| {
        let side = Side::resolved(view.head(), view.work())?;
        let (count, dl, score) = measure(&side, view.work())?;
        let rows = [
            (DL, dl, comparison(view, DL, dl)?),
            (M, score, comparison(view, M, score)?),
        ];
        out.looked(ROW, u64::from(count));
        for (name, value, change) in rows {
            out.estimate(
                ROW,
                (name, value),
                Rests::OnScope,
                format!("Estimate from import layers across {count} modules.{change}"),
            );
        }
        Ok(())
    })
    .map_err(Gap::whole)
}
