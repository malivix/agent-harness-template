//! Compare positional names with the signature at the other end of the call.
use super::{
    Answers, Arc, BaseMatch, FileRecord, Finding, Function, FunctionFlags, Gap, HashMap, HashSet,
    LineRange, Link, MeasureId, NameId, Path, PathClass, Place, Project, Reason, RowRef, View,
    Work, changed,
};
use crate::engine::facts::{Argument, ParameterKind, ValueForm};
use crate::measures::word_list::words_of;

pub(super) const ROW: MeasureId = MeasureId("swapped-arguments");

struct Slot {
    position: usize,
    parameter: NameId,
    argument: NameId,
    wanted: HashSet<String>,
    given: HashSet<String>,
}

fn dice(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    let size = u32::try_from(a.len() + b.len()).unwrap_or(u32::MAX);
    let common = u32::try_from(a.intersection(b).count()).unwrap_or_default();
    2.0 * f64::from(common) / f64::from(size.max(1))
}

struct Exchange {
    positions: [usize; 2],
    arguments: [NameId; 2],
    gain: f64,
}

fn exchange(slots: &[Slot], work: &Work) -> Result<Option<Exchange>, Reason> {
    let mut best = None;
    let size = slots.len() as u64;
    let cost = size.saturating_mul(size);
    if cost > work.left() {
        return Err(Reason::WorkLimit);
    }
    work.draw(cost)?;
    for (i, left) in slots.iter().enumerate() {
        let own = dice(&left.given, &left.wanted);
        for right in &slots[i + 1..] {
            if left.argument == right.argument || left.parameter == right.parameter {
                continue;
            }
            let mut candidate = Exchange {
                positions: [left.position, right.position],
                arguments: [left.argument, right.argument],
                gain: 0.0,
            };
            if left.argument == right.parameter && right.argument == left.parameter {
                return Ok(Some(candidate));
            }
            work.draw(
                (left.given.len() + right.given.len() + left.wanted.len() + right.wanted.len())
                    as u64,
            )?;
            let first = dice(&left.given, &right.wanted) - own;
            let second = dice(&right.given, &left.wanted) - dice(&right.given, &right.wanted);
            let gain = first + second;
            if first > 0.0
                && second > 0.0
                && gain >= 0.6
                && best.as_ref().is_none_or(|old: &Exchange| old.gain < gain)
            {
                candidate.gain = gain;
                best = Some(candidate);
            }
        }
    }
    Ok(best)
}

fn compare(
    project: &Project,
    signature: (&FileRecord, &Function),
    args: &[Argument],
    work: &Work,
) -> Result<Option<Exchange>, Reason> {
    let (record, function) = signature;
    let params = function.parameters.of(&record.parameters);
    let mut slots = Vec::new();
    for (i, (arg, param)) in args
        .iter()
        .zip(params.iter().filter(|p| p.kind != ParameterKind::Receiver))
        .enumerate()
    {
        // The reader includes spreads under Other. Later positions may be displaced.
        if param.kind == ParameterKind::Rest || arg.form == ValueForm::Other {
            break;
        }
        if !matches!(arg.form, ValueForm::Name | ValueForm::Path) {
            continue;
        }
        let (Some(raw), Some(parameter)) = (arg.value, param.name) else {
            continue;
        };
        let text = project
            .name(raw)
            .rsplit(['.', ':'])
            .next()
            .unwrap_or("")
            .trim();
        let wanted = project.name(parameter);
        work.draw((text.len() + wanted.len()) as u64)?;
        if text != wanted {
            slots.push(Slot {
                position: i + 1,
                parameter,
                argument: project.find(text).unwrap_or(raw),
                wanted: words_of(wanted).collect(),
                given: words_of(text).collect(),
            });
        }
    }
    exchange(&slots, work)
}

#[derive(Hash, Eq, PartialEq)]
struct Key {
    path: Arc<Path>,
    owner: Option<NameId>,
    target: NameId,
    positions: [usize; 2],
    names: [NameId; 2],
}

#[derive(Default)]
struct Matches {
    hits: Vec<(Key, Finding)>,
    open: Vec<(NameId, Gap)>,
    examined: u64,
    complete: bool,
}

fn reversed(project: &Project, name: NameId) -> bool {
    words_of(project.name(name))
        .any(|word| matches!(word.as_str(), "swap" | "transpose" | "reverse"))
}

fn finding(
    path: &Arc<Path>,
    owner: Option<NameId>,
    name: NameId,
    place: Place,
    found: &Exchange,
) -> (Key, Finding) {
    let key = Key {
        path: Arc::clone(path),
        owner,
        target: name,
        positions: found.positions,
        names: found.arguments,
    };
    let [first, second] = found.positions;
    let reason = if found.gain > 0.0 {
        "similar names"
    } else {
        "exact match"
    };
    let words = format!(
        "Check arguments {first} and {second} of {} ({reason} in reverse order)",
        place.name.as_deref().unwrap_or("the function")
    );
    (key, Finding::new(place, words))
}

type Signatures<'a> = HashMap<RowRef, (&'a FileRecord, &'a Function)>;

fn signatures<'a>(
    project: &'a Project,
    work: &Work,
    result: &mut Matches,
) -> Result<Signatures<'a>, Reason> {
    let mut signatures = HashMap::new();
    for record in project.records() {
        work.draw(1 + record.functions.len() as u64)?;
        result.complete &= record.gaps.is_empty();
        for function in &record.functions {
            signatures.insert(
                RowRef {
                    file: record.file,
                    row: function.item,
                },
                (record.as_ref(), function),
            );
        }
    }

    Ok(signatures)
}

fn inspect(project: &Project, work: &Work) -> Result<Matches, Reason> {
    let links = project.links(work)?;
    let mut result = Matches {
        complete: project.settings().gaps.is_empty(),
        ..Matches::default()
    };
    let signatures = signatures(project, work, &mut result)?;
    for record in project.records() {
        let file = project
            .sources()
            .file(record.file)
            .ok_or(Reason::PartUnread)?;
        if file.class != PathClass::Product {
            continue;
        }
        work.draw(record.calls.len() as u64)?;
        for (row, call) in (0..).zip(&record.calls) {
            let owner = call.function.map(|id| &record.functions[id.index()]);
            let args = call.arguments.of(&record.arguments);
            work.draw(args.len() as u64)?;
            if args.len() < 2 || owner.is_some_and(|f| f.flags.has(FunctionFlags::TEST)) {
                continue;
            }
            result.examined += 1;
            if owner.is_some_and(|f| reversed(project, f.name))
                || args.iter().any(|a| a.name.is_some())
            {
                continue;
            }
            let Some(&name) = call.callee.of(&record.callee_names).last() else {
                continue;
            };
            let place =
                Place::lines(&file.path, LineRange::one(call.line)).named(project.name(name));
            let at = RowRef {
                file: record.file,
                row,
            };
            let target = match links.target(at) {
                Link::Certain(target) => target,
                Link::Doubtful { .. } | Link::Missing => {
                    if changed::is_changed(file)
                        && args
                            .iter()
                            .filter(|a| matches!(a.form, ValueForm::Name | ValueForm::Path))
                            .nth(1)
                            .is_some()
                    {
                        result.open.push((name, place.gap(Reason::UnclearLink)));
                    }
                    continue;
                }
                Link::Local | Link::Outside(_) => continue,
            };
            let Some(&signature) = signatures.get(&target) else {
                continue;
            };
            let other = project
                .sources()
                .file(target.file)
                .ok_or(Reason::PartUnread)?;
            if !changed::is_changed(file) && !changed::is_changed(other) {
                continue;
            }
            let Some(found) = compare(project, signature, args, work)? else {
                continue;
            };
            result.hits.push(finding(
                &file.path,
                owner.map(|f| f.name),
                name,
                place,
                &found,
            ));
        }
    }
    Ok(result)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let work = view.work();
    let moves: HashMap<_, _> = changed::moves(view.sources()).collect();
    let mut previous = Vec::new();
    let now = inspect(view.head(), work)?;
    let mut complete = now.complete && view.all_files_available();
    for base in view.bases()? {
        let old = inspect(base, work)?;
        let mut pool = changed::Pool::new();
        complete &= old.complete;
        for (mut key, _) in old.hits {
            if let Some(new) = moves.get(key.path.as_ref()) {
                key.path = Arc::clone(new);
            }
            pool.add(key);
        }
        previous.push((pool, old.open.into_iter().collect::<HashMap<_, _>>()));
    }
    out.looked(ROW, now.examined);
    for (_, gap) in now.open {
        out.unknown(ROW, gap);
    }
    for (key, mut hit) in now.hits {
        for (pool, open) in &mut previous {
            let known = pool.take(&key);
            let result = match (known, open.get(&key.target)) {
                (BaseMatch::NotThere, Some(gap)) => BaseMatch::NotKnown(gap.clone()),
                (other, _) => other,
            };
            hit.at_base.push(result);
        }
        out.finding(ROW, hit);
    }
    if complete {
        out.weighed(ROW);
    }
    Ok(())
}
