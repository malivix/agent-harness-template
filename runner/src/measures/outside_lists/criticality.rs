//! Show the published indicator per version and compare only dependency names new to all bases.
use super::{
    Answers, BaseValue, MeasureId, NAME, Packages, Place, Reason, Rests, SideSet, Sides, View,
    release_items,
};
use crate::engine::answer::{Amount, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
pub(super) const ROW: MeasureId = MeasureId("ossf-criticality");

type Values<'a> = HashMap<&'a str, Result<f64, Reason>>;
fn number(n: f64) -> Value {
    Value::exact(Amount::Number(n))
}
struct Earlier {
    names: BTreeSet<String>,
    versions: BTreeSet<String>,
    minimum: BaseValue,
}
impl Earlier {
    fn collect(view: &View<'_>, packages: Packages, values: &Values<'_>) -> Result<Self, Reason> {
        let mut keys = BTreeSet::new();
        let mut lowest = None;
        let mut names = BTreeSet::new();
        let mut gap = None;
        for ((_, name), versions) in packages.0 {
            names.insert(name);
            for key in versions {
                view.work().draw(1)?;
                keys.insert(key.clone());
                match values.get(key.as_str()).ok_or(Reason::ItemLeftOut)? {
                    Ok(value) => lowest = Some(lowest.map_or(*value, |old: f64| old.min(*value))),
                    Err(reason) => gap = Some(*reason),
                }
            }
        }
        let minimum = if let Some(why) = gap {
            BaseValue::Unknown(why)
        } else {
            lowest.map_or(BaseValue::Absent, |v| BaseValue::same(number(v)))
        };
        Ok(Self {
            names,
            versions: keys,
            minimum,
        })
    }
}
pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let evidence = view.evidence(NAME.0)?;
    out.looked(ROW, 0);
    let formats = view.formats()?;
    let bases = view.base_formats()?;
    if bases.is_empty() {
        return Err(Reason::NoMergeBase);
    }
    let keys = release_items(formats, bases);
    let today = crate::clock::utc_time(crate::clock::now());
    let mut stamp = None;
    let values = crate::measures::package_records::read(
        evidence,
        ROW,
        &keys,
        Reason::ItemLeftOut,
        |_, fact| {
            let current = crate::adapters::criticality_stamp(fact)?;
            if !evidence.tree.is_empty() && current.0 != &today[..10] {
                return Err(Reason::ListTooOld);
            }
            if stamp
                .replace(current)
                .is_some_and(|earlier| earlier != current)
            {
                return Err(Reason::UnclearLink);
            }
            Ok(fact.value)
        },
    )?;
    let head = Packages::read(view, out, ROW, SideSet::HEAD, formats)?;
    let mut earlier = Vec::new();
    for (i, base) in bases.iter().enumerate() {
        let prior = Packages::read(view, out, ROW, SideSet::base(i), base)?;
        earlier.push(Earlier::collect(view, prior, &values)?);
    }
    for left in evidence.left_out_of(ROW.0) {
        out.unresolved_item(
            ROW,
            crate::measures::tool_reports::gap(&left.item, left.reason()),
        );
    }
    if let Some((_, observed, version)) = stamp {
        let comparison = Comparison {
            bases: &earlier,
            values: &values,
            note: format!("published criticality on {observed} with {version}"),
        };
        comparison.show(view, out, &head)?;
    }
    Ok(())
}

struct Comparison<'a> {
    bases: &'a [Earlier],
    values: &'a Values<'a>,
    note: String,
}
impl Comparison<'_> {
    fn show(
        &self,
        view: &View<'_>,
        out: &mut Answers<'_>,
        packages: &Packages,
    ) -> Result<(), Reason> {
        let Self {
            bases,
            values,
            note,
        } = self;
        let mut unique = BTreeMap::new();
        for ((path, name), versions) in &packages.0 {
            for key in versions {
                view.work().draw(1)?;
                unique.entry(key).or_insert((path, name));
            }
        }
        for (key, (path, name)) in unique {
            let Ok(value) = values.get(key.as_str()).ok_or(Reason::ItemLeftOut)? else {
                continue;
            };
            let place = Place {
                path: Some(Arc::clone(path)),
                ..Place::project()
            }
            .named(key);
            let (informational, prior) = comparison(bases, name, key, *value);
            if informational {
                out.informational(ROW, &place);
            }
            out.looked(ROW, 1);
            let mut detail = format!("{note}, value {value:.5}");
            if !bases.iter().any(|base| base.names.contains(name)) {
                let minima = prior
                    .iter()
                    .map(|base| match base {
                        BaseValue::Known { value: old, .. } => old
                            .amount
                            .as_number()
                            .map_or_else(|| "unknown".to_owned(), |v| format!("{v:.5}")),
                        BaseValue::Absent => "none".to_owned(),
                        BaseValue::Unknown(_) => "unknown".to_owned(),
                    })
                    .collect::<Vec<_>>();
                detail.push_str(", earlier minimum ");
                detail.push_str(&minima.join(", "));
            }
            out.explain(ROW, &place, detail);
            out.value(
                ROW,
                place,
                Sides {
                    head: number(*value),
                    bases: prior,
                },
                Rests::OnPlace,
            );
        }
        Ok(())
    }
}
fn comparison(bases: &[Earlier], name: &str, key: &str, value: f64) -> (bool, Vec<BaseValue>) {
    let known = bases.iter().any(|b| b.names.contains(name));
    let prior = if known {
        bases
            .iter()
            .map(|base| {
                if base.versions.contains(key) {
                    BaseValue::same(number(value))
                } else {
                    BaseValue::Absent
                }
            })
            .collect()
    } else {
        bases.iter().map(|b| b.minimum.clone()).collect()
    };
    (
        known || bases.iter().any(|b| b.minimum == BaseValue::Absent),
        prior,
    )
}

#[test]
fn criticality_a_missing_minimum_in_either_parent_prevents_a_mark() {
    use crate::measures::{Catalog, Crossing};
    let catalog = Catalog::load().unwrap();
    let limit = &catalog.find(ROW.0).unwrap().text.limit;
    let mut parents = [
        Earlier {
            versions: BTreeSet::new(),
            names: BTreeSet::new(),
            minimum: BaseValue::Absent,
        },
        Earlier {
            versions: BTreeSet::new(),
            names: ["npm/a".to_owned()].into(),
            minimum: BaseValue::same(number(0.5)),
        },
    ];
    for _ in 0..2 {
        let (informational, prior) = comparison(&parents, "npm/b", "npm/b@1", 0.1);
        let sides = Sides {
            head: number(0.1),
            bases: prior,
        };
        let crossing = if informational {
            Crossing::NoMark
        } else {
            limit.crossing(&sides, &[])
        };
        assert_ne!(crossing, Crossing::Beyond);
        parents.reverse();
    }
}
