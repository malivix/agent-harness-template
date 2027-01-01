//! Class and method questions. None of the individual criteria is enough.
use super::super::{connections, members::Key, responses};
use super::FOREIGN;
use super::side::{Side, Usage};
use crate::engine::answer::{BaseMatch, Finding, Place, Reason};
use crate::engine::facts::NameId;
use crate::engine::{Project, Work};
use crate::measures::{Answers, View};
use std::collections::{BTreeMap, BTreeSet};

type Site = (Key, Option<NameId>);
struct Question {
    place: Place,
    result: Result<Option<String>, Reason>,
}
type Checks = BTreeMap<Site, Question>;

#[derive(Default)]
struct Class {
    external: BTreeSet<(Key, NameId)>,
    weight: u64,
    unknown: usize,
}
impl Class {
    fn method(&mut self, key: Key, method: &Usage, side: &Side) -> Result<Option<String>, Reason> {
        self.weight += method.weight;
        self.unknown += method.unclear.len();
        let own = method.used.get(&key).map_or(0, BTreeSet::len);
        let mut foreign = 0;
        let mut owners = 0;
        for (&owner, fields) in &method.used {
            if owner != key && !side.fields[&owner].choice {
                owners += 1;
                foreign += fields.len();
                self.external
                    .extend(fields.iter().map(|&name| (owner, name)));
            }
        }
        let possible = foreign + method.unclear.len();
        if possible <= 5 || 2 * own >= possible || owners > 5 {
            return Ok(None);
        }
        if !method.unclear.is_empty() {
            return Err(Reason::UnclearLink);
        }
        Ok(Some(format!(
            "This method uses {foreign} fields from {owners} other types and {own} of its own. Is it a deliberate adapter?"
        )))
    }
    fn check(
        &self,
        ty: &super::super::members::Record,
        calls: &responses::Calls,
        work: &Work,
    ) -> Result<Option<String>, Reason> {
        let n = self.external.len();
        let count = ty.methods.iter().filter(|m| m.visible).count();
        if self.weight < 47 || n + self.unknown <= 5 || count < 2 {
            return Ok(None);
        }
        if self.unknown > 0 || ty.fields_unclear || calls.unclear {
            return Err(Reason::UnclearLink);
        }
        let (all, tight, _) = connections::connected(ty, calls, count, work)?;
        if 3 * tight >= all {
            return Ok(None);
        }
        Ok(Some(format!(
            "The methods use {n} fields on other types. Their combined complexity is {} and {tight} of {all} public method pairs share a field. Do these responsibilities belong together?",
            self.weight
        )))
    }
}
fn checks(project: &Project, side: &Side, work: &Work) -> Result<Checks, Reason> {
    let calls = responses::read(project, &side.types, work)?;
    let mut result = Checks::new();
    for (&key, ty) in &side.types {
        let mut class = Class::default();
        for method in &ty.methods {
            let Some(u) = side.functions.get(&method.function) else {
                return Err(Reason::PartUnread);
            };
            let site = (key, Some(u.name));
            let hit = Question {
                place: u.place.clone(),
                result: class.method(key, u, side),
            };
            result
                .entry(site)
                .and_modify(|q| q.result = Err(Reason::UnclearLink))
                .or_insert(hit);
        }
        let Some(place) = ty.place.clone() else {
            continue;
        };
        let answer = if ty.unclear {
            Err(Reason::UnclearLink)
        } else {
            class.check(ty, &calls[&key], work)
        };
        if let Err(why) = answer
            && why != Reason::UnclearLink
        {
            return Err(why);
        }
        result.insert(
            (key, None),
            Question {
                place,
                result: answer,
            },
        );
    }
    Ok(result)
}

fn before(base: &Checks, site: Site) -> BaseMatch {
    match base.get(&site) {
        Some(Question {
            result: Ok(Some(_)),
            ..
        }) => BaseMatch::There,
        Some(Question {
            result: Err(why),
            place,
        }) => BaseMatch::NotKnown(place.gap(*why)),
        _ => BaseMatch::NotThere,
    }
}
pub(super) fn show(
    view: &View<'_>,
    out: &mut Answers<'_>,
    head: &Side,
    bases: &[Side],
    projects: &[Project],
) -> Result<(), Reason> {
    let current = checks(view.head(), head, view.work())?;
    let old = bases
        .iter()
        .zip(projects)
        .map(|(side, project)| checks(project, side, view.work()))
        .collect::<Result<Vec<_>, _>>()?;
    out.looked(FOREIGN, current.len() as u64);
    for (site, question) in current {
        let text = match question.result {
            Ok(Some(text)) => text,
            Ok(None) => continue,
            Err(why) => {
                out.unknown(FOREIGN, question.place.gap(why));
                continue;
            }
        };
        let mut hit = Finding::new(question.place, text);
        hit.links.certain = 1;
        hit.at_base = old.iter().map(|base| before(base, site)).collect();
        if hit.at_base.contains(&BaseMatch::There) {
            continue;
        }
        if hit
            .at_base
            .iter()
            .any(|b| matches!(b, BaseMatch::NotKnown(_)))
        {
            out.unknown(FOREIGN, hit.place.gap(Reason::UnclearLink));
        } else {
            out.finding(FOREIGN, hit);
        }
    }
    Ok(())
}
