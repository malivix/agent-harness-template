//! Match compiler results to combinations already declared at every base.
use super::{
    Answers, Declared, EvidenceFact, MeasureId, NAME, Place, Reason, View, gap, package_records,
    whole_number,
};
use crate::config::declared::BuildTarget;
use crate::engine::answer::{BaseMatch, Finding};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const ROW: MeasureId = MeasureId("builds-per-target");
type Matrix = BTreeMap<String, Result<(), Reason>>;

fn expand(target: &BuildTarget) -> Result<BTreeSet<String>, Reason> {
    let mut keys = BTreeSet::from([target.key().ok_or(Reason::UnknownForm)?]);
    let mut pair = target.clone();
    pair.options.clear();
    keys.insert(pair.key().ok_or(Reason::UnknownForm)?);
    for option in &target.options {
        pair.options = vec![option.clone()];
        keys.insert(pair.key().ok_or(Reason::UnknownForm)?);
    }
    Ok(keys)
}

fn matrix(bases: &[Declared]) -> Result<Matrix, Reason> {
    if bases.is_empty() {
        return Err(Reason::NoMergeBase);
    }
    let mut groups = BTreeMap::new();
    for (index, base) in bases.iter().enumerate() {
        let mut size = 0;
        for target in &base.build_targets {
            let key = (&target.manifest, &target.target);
            let per_side = groups.entry(key).or_insert_with(BTreeMap::new);
            let entry = per_side.entry(index);
            let unique = entry
                .and_modify(|slot| *slot = Err(Reason::UnknownForm))
                .or_insert_with(|| expand(target));
            size += unique.as_ref().map_or(1, BTreeSet::len);
            if size > 8192 || groups.len() > 8192 {
                return Err(Reason::TooLarge);
            }
        }
    }
    let mut result = Matrix::new();
    for ((manifest, target), sides) in groups {
        if sides.values().any(Result::is_err) {
            let identity = BuildTarget {
                manifest: manifest.clone(),
                target: target.clone(),
                options: Vec::new(),
            };
            let name = identity
                .key()
                .unwrap_or_else(|| format!("invalid target {}", result.len() + 1));
            result.insert(name, Err(Reason::UnknownForm));
            continue;
        }
        let mut counts = BTreeMap::new();
        for keys in sides.into_values() {
            for key in keys? {
                *counts.entry(key).or_insert(0usize) += 1;
            }
        }
        for (key, n) in counts {
            result.insert(
                key,
                if n == bases.len() {
                    Ok(())
                } else {
                    Err(Reason::UnclearLink)
                },
            );
        }
    }
    if result.len() > 8192 {
        return Err(Reason::TooLarge);
    }
    if result.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    Ok(result)
}

pub(crate) fn target_items(bases: &[Declared]) -> Vec<String> {
    matrix(bases)
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, r)| r.is_ok())
        .map(|(k, _)| k)
        .collect()
}

fn previous(name: &str, code: u64) -> Result<BaseMatch, Reason> {
    let reason = match code {
        0 => return Ok(BaseMatch::NotThere),
        1 => return Ok(BaseMatch::There),
        2 => Reason::NoBaseReport,
        3 => Reason::ToolAbsent,
        4 => Reason::ToolFailed,
        5 => Reason::UnclearLink,
        _ => return Err(Reason::UnknownForm),
    };
    Ok(BaseMatch::NotKnown(gap(name, reason)))
}

fn parse(name: &str, fact: &EvidenceFact, bases: usize) -> Result<(bool, Vec<BaseMatch>), Reason> {
    let bad = Reason::UnknownForm;
    if fact.path.is_some()
        || fact.line.is_some()
        || fact.tries.is_some()
        || fact.unit.as_deref() != Some("failed")
    {
        return Err(bad);
    }
    let failed = |n| match whole_number(n) {
        Some(0) => Ok(false),
        Some(1) => Ok(true),
        _ => Err(bad),
    };
    let prior = match (bases, fact.base, fact.text.as_deref()) {
        (1, Some(n), None) => vec![previous(name, whole_number(n).ok_or(bad)?)?],
        (2..=4, None, Some(s)) if s.len() == bases * 2 - 1 => s
            .split(' ')
            .map(|n| {
                if n.len() != 1 {
                    return Err(bad);
                }
                previous(name, n.parse().map_err(|_error| bad)?)
            })
            .collect::<Result<Vec<_>, _>>()?,
        _ => return Err(Reason::NoBaseReport),
    };
    if prior.len() != bases {
        return Err(bad);
    }
    Ok((failed(fact.value)?, prior))
}

fn manifests<'a>(view: &'a View<'_>, bases: usize) -> Result<BTreeSet<&'a str>, Reason> {
    let previous = view.base_formats()?;
    if previous.len() != bases {
        return Err(Reason::NoBaseReport);
    }
    let mut paths = None::<BTreeSet<&str>>;
    for side in std::iter::once(view.formats()?).chain(previous) {
        view.work()
            .draw((side.manifests.len() + side.gaps.len()) as u64)?;
        let mut present: BTreeSet<_> = side
            .manifests
            .iter()
            .filter_map(|m| m.path.to_str())
            .collect();
        for gap in &side.gaps {
            if let Some(name) = gap.path.to_str() {
                present.remove(name);
            }
        }
        if let Some(all) = paths.as_mut() {
            all.retain(|p| present.contains(p));
        } else {
            paths = Some(present);
        }
    }
    Ok(paths.unwrap_or_default())
}

pub(super) fn measure(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    out.looked(ROW, 0);
    let bases = view.base_declared()?;
    let pairs = matrix(bases)?;
    let total = pairs.len();
    view.work().draw((total * bases.len()) as u64)?;
    let projects = manifests(view, bases.len())?;
    let items: Vec<_> = pairs
        .iter()
        .filter(|(_, r)| r.is_ok())
        .map(|(key, _)| key.clone())
        .collect();
    let data = if items.is_empty() {
        std::collections::HashMap::new()
    } else {
        package_records::read(
            view.evidence(NAME.0)?,
            ROW,
            &items,
            Reason::NotReported,
            |name, fact| parse(name, fact, bases.len()),
        )?
    };
    let mut passed = 0;
    let mut broken = Vec::new();
    for (name, eligible) in pairs {
        view.work().draw(1)?;
        let result = eligible.and_then(|()| {
            let manifest = name.split_once('@').ok_or(Reason::UnknownForm)?.0;
            if !projects.contains(manifest) {
                return Err(Reason::Unreadable);
            }
            data.get(name.as_str()).ok_or(Reason::NotReported)?.clone()
        });
        match result {
            Err(why) => out.unresolved_item(ROW, gap(&name, why)),
            Ok((failed, prior)) => {
                out.looked(ROW, 1);
                if let Some(missing) = prior.iter().find_map(|m| {
                    if let BaseMatch::NotKnown(g) = m {
                        Some(g)
                    } else {
                        None
                    }
                }) {
                    out.unresolved_item(ROW, missing.clone());
                }
                if failed {
                    broken.push((name, prior));
                } else {
                    passed += 1;
                }
            }
        }
    }
    // Every combination is identified by the same manifest, target and
    // options on each side. Other gaps cannot change this pairing.
    out.weighed(ROW);
    let attempted = passed + broken.len();
    for (name, prior) in broken {
        let place = Place::project().named(&name);
        let mut finding = Finding::new(
            place,
            format!(
                "compilation failed, {passed} of {total} combinations passed, {attempted} checked"
            ),
        );
        finding.at_base = prior;
        out.finding(ROW, finding);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
