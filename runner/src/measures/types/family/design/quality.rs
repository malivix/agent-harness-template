//! QMOOD. Each expression is normalized against one and the same base.
use super::super::super::relations::Unclear;
use super::{QUALITY, Totals, show};
use crate::engine::answer::{Amount, Reason};
use crate::measures::{Answers, View};
use std::fmt::Write as _;

#[derive(Clone, Copy)]
enum Property {
    Size,
    Roots,
    Ancestors,
    Hiding,
    Coupling,
    Cohesion,
    Composition,
    Inheritance,
    Polymorphism,
    Messaging,
    Complexity,
}
use Property::{
    Ancestors, Cohesion, Complexity, Composition, Coupling, Hiding, Inheritance, Messaging,
    Polymorphism, Roots, Size,
};

type Terms = &'static [(Property, f64)];
const MODELS: [(&str, Terms); 6] = [
    (
        "Reusability",
        &[
            (Coupling, -0.25),
            (Cohesion, 0.25),
            (Messaging, 0.5),
            (Size, 0.5),
        ],
    ),
    (
        "Flexibility",
        &[
            (Hiding, 0.25),
            (Coupling, -0.25),
            (Composition, 0.5),
            (Polymorphism, 0.5),
        ],
    ),
    (
        "Understandability",
        &[
            (Ancestors, -0.33),
            (Hiding, 0.33),
            (Coupling, -0.33),
            (Cohesion, 0.33),
            (Polymorphism, -0.33),
            (Complexity, -0.33),
            (Size, -0.33),
        ],
    ),
    (
        "Functionality",
        &[
            (Cohesion, 0.12),
            (Polymorphism, 0.22),
            (Messaging, 0.22),
            (Size, 0.22),
            (Roots, 0.22),
        ],
    ),
    (
        "Extendibility",
        &[
            (Ancestors, 0.5),
            (Coupling, -0.5),
            (Inheritance, 0.5),
            (Polymorphism, 0.5),
        ],
    ),
    (
        "Effectiveness",
        &[
            (Ancestors, 0.2),
            (Hiding, 0.2),
            (Composition, 0.2),
            (Inheritance, 0.2),
            (Polymorphism, 0.2),
        ],
    ),
];

impl Property {
    fn value(self, t: &Totals) -> Result<(&'static str, f64), Reason> {
        let count = Amount::Count(t.count)
            .as_number()
            .filter(|n| *n > 0.)
            .ok_or(Reason::Undefined)?;
        let mean = |n| Amount::Count(n).as_number().map(|x| x / count);
        let (name, value) = match self {
            Size => ("classes", Some(count)),
            Roots | Ancestors | Inheritance | Polymorphism if t.parents_open => {
                return Err(Reason::UnclearLink);
            }
            Roots => ("hierarchies", Amount::Count(t.hierarchies).as_number()),
            Ancestors => ("ancestors", mean(t.ancestors)),
            Hiding => ("hidden fields", t.encapsulation.value()),
            Coupling if t.gap >= Unclear::Signature || t.parents_open => {
                return Err(Reason::UnclearLink);
            }
            Coupling => ("typed neighbors", mean(t.typed)),
            Cohesion if t.parameters_open => return Err(Reason::UnclearLink),
            Cohesion => ("parameter cohesion", t.cohesion.value()),
            Composition if t.gap >= Unclear::Field => return Err(Reason::UnclearLink),
            Composition => ("class fields", mean(t.composed)),
            Inheritance => ("inherited share", t.abstraction.value()),
            Polymorphism => ("polymorphic methods", mean(t.polymorphic)),
            Messaging => (
                "public methods",
                mean(t.methods.declared - t.methods.hidden),
            ),
            Complexity => ("methods", mean(t.methods.declared)),
        };
        Ok((name, value.ok_or(Reason::Undefined)?))
    }
}
fn compare(head: &Totals, base: &Totals, terms: Terms) -> Result<(f64, String), Reason> {
    let mut total = 0.;
    let mut explain = String::from("Weighted changes relative to the base.");
    for &(property, weight) in terms {
        let (label, now) = property.value(head)?;
        let (_, old) = property.value(base)?;
        if old == 0. {
            return Err(Reason::Undefined);
        }
        total += weight * (now / old);
        write!(explain, " {weight:+.2} × {label} ({now:.4}/{old:.4}).")
            .map_err(|_| Reason::TooLarge)?;
    }
    Ok((total, explain))
}
pub(super) fn report(
    view: &View<'_>,
    out: &mut Answers<'_>,
    head: &Totals,
    bases: &[Totals],
) -> Result<(), Reason> {
    for (i, base) in bases.iter().enumerate() {
        let mut results = Vec::new();
        for (name, terms) in MODELS {
            let label = if bases.len() == 1 {
                name.to_owned()
            } else {
                format!("{name} (base {})", i + 1)
            };
            results.push((label, compare(head, base, terms)));
        }
        show(view, out, QUALITY, results)?;
    }
    Ok(())
}
