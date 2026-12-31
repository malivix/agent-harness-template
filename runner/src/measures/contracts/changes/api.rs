//! Compare only shapes reachable from a declared operation.
use super::{
    BTreeMap, Comparison, Contract, ContractField, ContractOperation, ContractType, Direction,
    HashSet, Reason, ResultOf, Work, scalar, unique,
};

type Types<'a> = BTreeMap<&'a str, &'a ContractType>;

struct Reader<'a, 'b> {
    old: Types<'a>,
    new: Types<'a>,
    seen: HashSet<(Direction, &'a str, &'a str)>,
    out: &'b mut Comparison,
    work: &'b Work,
}

pub(super) fn compare(
    work: &Work,
    before: &Contract,
    now: &Contract,
    out: &mut Comparison,
) -> ResultOf<()> {
    work.draw(
        (before.operations.len() + now.operations.len() + before.types.len() + now.types.len())
            as u64,
    )?;
    let operations = unique(&now.operations, |op| &op.name)?;
    let mut reader = Reader {
        work,
        out,
        old: unique(&before.types, |t| &t.name)?,
        new: unique(&now.types, |t| &t.name)?,
        seen: HashSet::new(),
    };
    for old in &before.operations {
        reader.out.owner = crate::sha256::hex(old.name.as_bytes()).into();
        if let Some(&next) = operations.get(old.name.as_str()) {
            match reader.operation(old, next) {
                Err(Reason::UnknownForm) => reader.out.open = Some(Reason::UnknownForm),
                other => other?,
            }
        } else {
            reader.out.note(
                &old.name,
                1,
                "An operation used by earlier clients is no longer declared.",
            );
        }
    }
    Ok(())
}

impl<'a> Reader<'a, '_> {
    fn operation(
        &mut self,
        old: &'a ContractOperation,
        new: &'a ContractOperation,
    ) -> ResultOf<()> {
        self.fields(
            Direction::Input,
            (&old.input, &new.input),
            new.line,
            Scope::Operation,
        )?;
        self.nested(Direction::Input, &old.input, &new.input, 0)?;
        self.work
            .draw((old.outputs.len() + new.outputs.len()) as u64)?;
        let outputs = unique(&new.outputs, |p| &p.0)?;
        for (key, prior) in &old.outputs {
            if key.contains(" link ") {
                continue;
            }
            let Some((_, new_type)) = outputs.get(key.as_str()) else {
                self.out.note(
                    key,
                    new.line,
                    "Earlier clients may expect a removed response status, header or media type.",
                );
                continue;
            };
            match (prior, new_type) {
                (Some(a), Some(b)) => self.at(key, Direction::Output, (a, b), (new.line, 0))?,
                (Some(_), None) => {
                    self.out
                        .note(key, new.line, "The earlier response schema is missing.");
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn fields(
        &mut self,
        direction: Direction,
        (old, new): (&'a [ContractField], &'a [ContractField]),
        site: u32,
        scope: Scope,
    ) -> ResultOf<()> {
        self.work.draw((old.len() + new.len()) as u64)?;
        let before = unique(old, |p| &p.name)?;
        let after = unique(new, |p| &p.name)?;
        let had_body = scope == Scope::Operation && before.keys().any(|k| k.starts_with("body "));
        for (name, field) in &before {
            if name.is_empty() || field.written.is_empty() {
                continue;
            }
            if matches!(*name, "(oneOf)" | "(anyOf)" | "(allOf)" | "*") {
                return Err(Reason::UnknownForm);
            }
            let Some(next) = after.get(name) else {
                if direction == Direction::Output {
                    self.out.note(
                        name,
                        site,
                        "An earlier client may read a removed response field.",
                    );
                } else if scope == Scope::Closed {
                    self.out.note(
                        name,
                        site,
                        "The new request rejects a field earlier clients could send.",
                    );
                } else if scope == Scope::Operation && name.starts_with("body ") {
                    self.out.note(
                        name,
                        site,
                        "An older request media type is no longer declared.",
                    );
                }
                continue;
            };
            if direction.breaks(field.is_needed.cmp(&next.is_needed)) {
                self.out.note(
                    name,
                    next.line,
                    match direction {
                        Direction::Input => "A field earlier callers could omit is now required.",
                        Direction::Output => {
                            "A response field that clients relied on may now be omitted."
                        }
                    },
                );
            }
        }
        for (name, field) in &after {
            if matches!(*name, "(oneOf)" | "(anyOf)" | "(allOf)" | "*") {
                return Err(Reason::UnknownForm);
            }
            if before.contains_key(name) || name.is_empty() || field.written.is_empty() {
                continue;
            }
            if direction == Direction::Output && scope == Scope::Closed {
                self.out.note(
                    name,
                    field.line,
                    "Earlier clients may reject an added response field.",
                );
            }
            if direction == Direction::Input
                && field.is_needed
                && !(had_body && name.starts_with("body "))
            {
                self.out.note(
                    name,
                    field.line,
                    "Earlier requests lack a newly required field.",
                );
            }
        }
        Ok(())
    }

    fn shape(
        &mut self,
        direction: Direction,
        (a, b): (&'a str, &'a str),
        line: u32,
        depth: u32,
    ) -> ResultOf<()> {
        self.work.draw((a.len() + b.len() + 1) as u64)?;
        if depth > 64 {
            return Err(Reason::TooDeep);
        }
        let a = resolve(&self.old, a, self.work)?;
        let b = resolve(&self.new, b, self.work)?;
        let left = self.old.get(a).copied();
        let right = self.new.get(b).copied();
        if let (None, None) = (left, right) {
            return self.primitive(direction, (a, b), line, depth);
        }
        if !self.seen.insert((direction, a, b)) {
            return Ok(());
        }
        let ls = left.map_or(&[][..], |t| t.fields.as_slice());
        let rs = right.map_or(&[][..], |t| t.fields.as_slice());
        let site = right.map_or(line, |t| t.line);
        let x = left.map_or(a, base_kind);
        let y = right.map_or(b, base_kind);
        let target = if direction == Direction::Input { y } else { x };
        let scope = if target
            .split_ascii_whitespace()
            .any(|s| s == "additionalProperties=false")
        {
            Scope::Closed
        } else {
            Scope::Object
        };
        self.fields(direction, (ls, rs), site, scope)?;
        self.alternatives(direction, ls, rs, site);
        if (x, y) != (a, b) {
            self.shape(direction, (x, y), site, depth + 1)?;
        }
        self.nested(direction, ls, rs, depth)
    }

    fn at(
        &mut self,
        key: &str,
        direction: Direction,
        pair: (&'a str, &'a str),
        (line, depth): (u32, u32),
    ) -> ResultOf<()> {
        self.work.draw(key.len() as u64)?;
        let saved = std::sync::Arc::clone(&self.out.owner);
        self.out.owner = crate::sha256::hex(format!("{saved}:{key}").as_bytes()).into();
        let result = self.shape(direction, pair, line, depth);
        self.out.owner = saved;
        result
    }

    fn nested(
        &mut self,
        direction: Direction,
        old: &'a [ContractField],
        new: &'a [ContractField],
        depth: u32,
    ) -> ResultOf<()> {
        let after = unique(new, |p| &p.name)?;
        for field in old {
            if let Some(next) = after.get(field.name.as_str())
                && !field.name.is_empty()
                && !field.written.is_empty()
            {
                self.at(
                    &field.name,
                    direction,
                    (&field.written, &next.written),
                    (next.line, depth + 1),
                )?;
            }
        }
        Ok(())
    }

    fn primitive(
        &mut self,
        direction: Direction,
        (a, b): (&'a str, &'a str),
        line: u32,
        depth: u32,
    ) -> ResultOf<()> {
        let mut left = a.to_owned();
        let mut right = b.to_owned();
        if let (Some((x, rest)), Some((y, tail))) = (array(a), array(b)) {
            self.shape(direction, (x, y), line, depth + 1)?;
            left = format!("array{rest}");
            right = format!("array{tail}");
        }
        if scalar::tighter(direction, &left, &right)? {
            self.out.note(
                a,
                line,
                match direction {
                    Direction::Input => {
                        "The new input type or limit rejects values earlier clients could send."
                    }
                    Direction::Output => {
                        "The response type or limit now permits values earlier clients may reject."
                    }
                },
            );
        }
        Ok(())
    }

    fn alternatives(
        &mut self,
        direction: Direction,
        old: &[ContractField],
        new: &[ContractField],
        line: u32,
    ) {
        let a = choices(old);
        let b = choices(new);
        let (sent, accepted) = match direction {
            Direction::Input => (a, b),
            Direction::Output => (b, a),
        };
        if !accepted.is_empty() && (sent.is_empty() || !sent.is_subset(&accepted)) {
            self.out.note(
                "choices",
                line,
                "The allowed values no longer match the earlier client.",
            );
        }
    }
}

fn base_kind(t: &ContractType) -> &str {
    t.fields
        .iter()
        .find(|f| f.name.is_empty())
        .map_or("object", |f| &f.written)
}

fn choices(fields: &[ContractField]) -> HashSet<&str> {
    fields
        .iter()
        .filter(|f| f.written.is_empty())
        .map(|f| f.name.as_str())
        .collect()
}

fn array(text: &str) -> Option<(&str, &str)> {
    text.strip_prefix('[')?.rsplit_once(']')
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Operation,
    Object,
    Closed,
}

/// Resolve only aliases. Recursive object fields are handled by the pair cache.
fn resolve<'a>(types: &Types<'a>, mut name: &'a str, work: &Work) -> ResultOf<&'a str> {
    for _ in 0..64 {
        work.draw(1 + name.len() as u64)?;
        let Some(t) = types.get(name) else {
            return Ok(name);
        };
        let [f] = t.fields.as_slice() else {
            return Ok(name);
        };
        if !f.name.is_empty() || !types.contains_key(f.written.as_str()) {
            return Ok(name);
        }
        name = &f.written;
    }
    Err(Reason::UnknownForm)
}
