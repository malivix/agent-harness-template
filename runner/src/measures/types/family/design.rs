//! Project-level class measurements. A missing denominator leaves only that
//! factor and the expressions using it open.
mod members;
mod quality;
mod totals;
use super::super::relations;
use super::graph::Family;
use crate::engine::answer::{Gap, Reason, Rests};
use crate::engine::{Project, Work};
use crate::measures::shape::types::Scopes;
use crate::measures::{Answers, MeasureId, View, trends};
use totals::{Totals, ratio};

pub(in crate::measures::types) const FACTORS: MeasureId = MeasureId("mood-factors");
pub(in crate::measures::types) const QUALITY: MeasureId = MeasureId("qmood");

type Estimate = Result<(f64, String), Reason>;
fn show(
    view: &View<'_>,
    out: &mut Answers<'_>,
    row: MeasureId,
    results: Vec<(String, Estimate)>,
) -> Result<(), Reason> {
    let mut missing = Vec::new();
    for (name, result) in &results {
        if let Err(why) = result {
            missing.push(format!("{name} ({why})"));
            out.unresolved_item(row, Gap::whole(*why));
        }
    }
    let note = if missing.is_empty() {
        String::new()
    } else {
        format!(" Unknown: {}.", missing.join(", "))
    };
    for (name, result) in results {
        let Ok((value, text)) = result else { continue };
        let range = if row == FACTORS {
            0.0..=1.0
        } else {
            f64::MIN..=f64::MAX
        };
        let trend = trends::comparison(row, range, view, &name, value)?;
        out.estimate(
            row,
            (&name, value),
            Rests::OnScope,
            format!("{text}{trend}{note}"),
        );
    }
    Ok(())
}

fn factor(label: &str, part: u64, whole: u64, gap: Option<Reason>) -> Estimate {
    if let Some(why) = gap {
        return Err(why);
    }
    let value = ratio(part, whole).ok_or(Reason::Undefined)?;
    Ok((value, format!("{label}: {part} of {whole}.")))
}
fn ratios(view: &View<'_>, out: &mut Answers<'_>, t: &Totals) -> Result<(), Reason> {
    let m = &t.methods;
    let a = &t.fields;
    let open = t.parents_open.then_some(Reason::UnclearLink);
    let possible = (t.count * t.count.saturating_sub(1)).saturating_sub(2 * t.ancestors);
    // Each declaration has one visibility decision per other class.
    // A protected member is accessible to every distinct descendant.
    let hiding = |label, own: &totals::Members| {
        let others = t.count.saturating_sub(1);
        let gap = if own.protected == 0 { None } else { open };
        factor(
            label,
            (own.hidden * others).saturating_sub(own.visible_to_children),
            own.declared * others,
            gap,
        )
    };
    let factors = [
        ("MHF", hiding("Method and class pairs with no access", m)),
        ("AHF", hiding("Field and class pairs with no access", a)),
        (
            "MIF",
            factor(
                "Inherited methods",
                m.inherited,
                m.declared + m.inherited,
                open,
            ),
        ),
        (
            "AIF",
            factor(
                "Inherited fields",
                a.inherited,
                a.declared + a.inherited,
                open,
            ),
        ),
        (
            "PF",
            factor(
                "Overrides among possible replacements",
                t.overrides,
                t.opportunities,
                open,
            ),
        ),
        (
            "CF",
            factor(
                "Directed links between unrelated classes",
                t.directed,
                possible,
                open.or((t.gap != relations::Unclear::None).then_some(Reason::UnclearLink)),
            ),
        ),
    ];
    show(
        view,
        out,
        FACTORS,
        factors
            .into_iter()
            .map(|(name, result)| (name.to_owned(), result))
            .collect(),
    )
}

fn read<'a>(project: &'a Project, scopes: &Scopes<'a>, work: &Work) -> Result<Totals, Reason> {
    let graph = Family::read(project, scopes, work)?;
    let own = members::read(project, &graph, work)?;
    let links = relations::classes(project, scopes, &graph.keys, work)?;
    Totals::collect(&graph, &own, &links, work)
}

pub(in crate::measures::types) fn answer(
    view: &View<'_>,
    out: &mut Answers<'_>,
) -> Result<(), Gap> {
    view.remaining(|v| {
        let compare = out.is_due(QUALITY);
        let projects = if compare { v.bases() } else { Ok(&[][..]) };
        let scopes = Scopes::new(v, projects.map_or(0, <[Project]>::len));
        let head = read(v.head(), &scopes, v.work())?;
        if head.count == 0 {
            return Ok(());
        }
        if out.is_due(FACTORS) {
            out.looked(FACTORS, head.count);
            ratios(v, out, &head)?;
        }
        if compare {
            out.looked(QUALITY, head.count);
            let result = v.remaining(|part| {
                let projects = projects?;
                if projects.is_empty() {
                    return Err(Reason::NoMergeBase);
                }
                let bases = projects
                    .iter()
                    .map(|p| read(p, &scopes, part.work()))
                    .collect::<Result<Vec<_>, _>>()?;
                quality::report(part, out, &head, &bases)
            });
            if let Err(why) = result {
                out.unknown(QUALITY, Gap::whole(why));
            }
        }
        Ok(())
    })
    .map_err(Gap::whole)
}
