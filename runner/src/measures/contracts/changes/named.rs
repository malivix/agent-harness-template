//! Compare public named declarations independently from operation order.
use super::{
    Comparison, Contract, ContractField, Direction, Reason, ResultOf, Version, View, unique,
};

fn matched<'a>(
    out: &mut Comparison,
    types: &super::BTreeMap<&str, &'a super::ContractType>,
    name: &str,
    missing: &'static str,
) -> Option<&'a super::ContractType> {
    out.owner = name.into();
    let current = types.get(name).copied();
    if current.is_none() {
        out.note(name, 1, missing);
    }
    current
}

pub(super) fn protobuf(
    view: &View<'_>,
    before: &Version<'_>,
    after: &Version<'_>,
    out: &mut Comparison,
) -> ResultOf<()> {
    let work = view.work();
    let (old, new) = (before.spec, after.spec);
    work.draw(
        (old.types.len() + new.types.len() + old.operations.len() + new.operations.len()) as u64,
    )?;
    let types = unique(&new.types, |t| &t.name)?;
    let saved = crate::formats::reservations(&view.read_text(before.source)?, work)?;
    for item in &old.types {
        let Some(now) = matched(
            out,
            &types,
            &item.name,
            "A named message or enum is no longer available to earlier clients.",
        ) else {
            continue;
        };
        work.draw((item.fields.len() + now.fields.len()) as u64)?;
        let prior = unique(&item.fields, |p| &p.name)?;
        let next = unique(&now.fields, |p| &p.name)?;
        for (name, field) in &prior {
            work.draw(item.name.len() as u64)?;
            if let Some(current) = next.get(name) {
                if field.number != current.number {
                    out.note(name, current.line, "A field or enum value changed number.");
                } else if field.written != current.written {
                    out.note(
                        &site(
                            &item.name,
                            field,
                            &format!("changed:{}:{}", field.written, current.written),
                        ),
                        current.line,
                        field_change(&field.written, &current.written),
                    );
                }
            } else {
                out.note(
                    &site(&item.name, field, "removed"),
                    now.line,
                    "An earlier client may use a removed field or enum value.",
                );
            }
        }
        let mut numbers = std::collections::BTreeSet::new();
        for (name, field) in next {
            if let Some(n) = field.number {
                numbers.insert(n);
            }
            if field.is_needed && !prior.contains_key(name) {
                out.note(
                    name,
                    field.line,
                    "Earlier senders lack a newly required field.",
                );
            }
        }
        if let Some(ranges) = saved.get(&item.name) {
            for &(first, last) in ranges {
                work.draw(1)?;
                if numbers.range(first..=last).next().is_some() {
                    out.note(
                        &first.to_string(),
                        now.line,
                        "An earlier version reserved a field number now in use.",
                    );
                }
            }
        }
    }
    methods(old, new, out)
}

fn field_change(old: &str, new: &str) -> &'static str {
    if old.strip_prefix("optional ") == Some(new) || new.strip_prefix("optional ") == Some(old) {
        "The optional label changed. Check how clients track field presence."
    } else if old.starts_with("oneof ") || new.starts_with("oneof ") {
        "A field declaration or its oneof group changed."
    } else {
        "A message field changed type or cardinality."
    }
}

fn methods(old: &Contract, new: &Contract, out: &mut Comparison) -> ResultOf<()> {
    let ops = unique(&new.operations, |op| &op.name)?;
    for op in &old.operations {
        out.owner = op.name.as_str().into();
        let Some(now) = ops.get(op.name.as_str()) else {
            out.note(
                &op.name,
                1,
                "An earlier client can no longer call a removed method.",
            );
            continue;
        };
        if op.input.first().map(|p| &p.written) != now.input.first().map(|p| &p.written)
            || op.outputs != now.outputs
        {
            out.note(
                &op.name,
                now.line,
                "A method uses a different message or stream type.",
            );
        }
    }
    Ok(())
}

fn site(owner: &str, field: &ContractField, what: &str) -> String {
    let message = owner.rsplit('.').next().unwrap_or(owner);
    format!(
        "buf:{what}:{message}:{}:{}",
        field.number.unwrap_or_default(),
        field.name
    )
}

pub(super) fn graphql(
    view: &View<'_>,
    before: &Version<'_>,
    after: &Version<'_>,
    out: &mut Comparison,
) -> ResultOf<()> {
    let (old, new, work) = (before.spec, after.spec, view.work());
    work.draw(
        (old.types.len() + new.types.len() + old.operations.len() + new.operations.len()) as u64,
    )?;
    let previous = unique(&old.operations, |op| &op.name)?;
    let current = unique(&new.operations, |op| &op.name)?;
    let roles = crate::formats::graphql_roles(&view.read_text(before.source)?, work)?;
    let next = crate::formats::graphql_roles(&view.read_text(after.source)?, work)?;
    if roles.roots != next.roots {
        return Err(Reason::UnknownForm);
    }
    let types = unique(&new.types, |t| &t.name)?;
    for item in &old.types {
        let Some(now) = matched(
            out,
            &types,
            &item.name,
            "A type available to earlier GraphQL clients is missing.",
        ) else {
            continue;
        };
        let role = roles.types.get(&item.name);
        if role != next.types.get(&item.name) {
            return Err(Reason::UnknownForm);
        }
        let direction = if role.is_some_and(|r| r == "input") {
            Direction::Input
        } else {
            Direction::Output
        };
        work.draw((item.fields.len() + now.fields.len()) as u64)?;
        graph_fields(direction, &item.fields, &now.fields, now.line, out)?;
        for field in &item.fields {
            work.draw(item.name.len() as u64)?;
            let name = format!("{}.{}", item.name, field.name);
            out.owner = name.as_str().into();
            let old_args = previous
                .get(name.as_str())
                .map_or(&[][..], |op| op.input.as_slice());
            let new_args = current
                .get(name.as_str())
                .map_or(&[][..], |op| op.input.as_slice());
            work.draw((old_args.len() + new_args.len()) as u64)?;
            graph_fields(Direction::Input, old_args, new_args, now.line, out)?;
        }
    }
    Ok(())
}

fn graph_fields(
    direction: Direction,
    old: &[ContractField],
    new: &[ContractField],
    line: u32,
    out: &mut Comparison,
) -> ResultOf<()> {
    let before = unique(old, |p| &p.name)?;
    let after = unique(new, |p| &p.name)?;
    for (name, field) in &before {
        let Some(next) = after.get(name) else {
            out.note(
                name,
                line,
                "An earlier query may name a removed field, argument or choice.",
            );
            continue;
        };
        if direction.breaks(field.is_needed.cmp(&next.is_needed))
            || !compatible(direction, &field.written, &next.written)
        {
            out.note(
                name,
                next.line,
                "Earlier clients may rely on the previous type or null handling.",
            );
        }
    }
    if direction == Direction::Input {
        for (name, field) in after {
            if field.is_needed && !before.contains_key(name) {
                out.note(
                    name,
                    field.line,
                    "Earlier queries lack a newly required input.",
                );
            }
        }
    }
    Ok(())
}

fn compatible(direction: Direction, mut a: &str, mut b: &str) -> bool {
    loop {
        if direction.breaks(a.ends_with('!').cmp(&b.ends_with('!'))) {
            return false;
        }
        a = a.trim_end_matches('!');
        b = b.trim_end_matches('!');
        if !(a.starts_with('[') && b.starts_with('[')) {
            return a == b;
        }
        let (Some(x), Some(y)) = (a[1..].strip_suffix(']'), b[1..].strip_suffix(']')) else {
            return false;
        };
        a = x;
        b = y;
    }
}
