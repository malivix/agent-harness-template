//! Supported operations on a single existing table.

use super::{Effect, Reason, Steps, end, identifier};
use crate::formats::sql::{lexer::Form, names::parts};
use std::collections::BTreeMap;

pub(super) struct Definition {
    pub(super) created: usize,
    columns: BTreeMap<String, Field>,
}

struct Field {
    kind: String,
    required: bool,
}

impl Definition {
    pub(super) fn read(at: &mut Steps<'_, '_>, created: usize) -> Result<Self, Reason> {
        let mut columns = BTreeMap::new();
        let mut primary = Vec::new();
        for part in parts(at.group()?.ok_or(Reason::UnknownForm)?) {
            let mut field = Steps::new(part);
            let named = field.eat(&["constraint"]);
            if named {
                identifier(&mut field)?;
            }
            if field.eat(&["primary", "key"]) {
                for key in parts(field.group()?.ok_or(Reason::UnknownForm)?) {
                    let mut member = Steps::new(key);
                    primary.push(identifier(&mut member)?);
                    end(&member)?;
                }
                continue;
            }
            if named || field.eat_any(&["check", "unique", "foreign", "exclude"]) {
                continue;
            }
            let name = identifier(&mut field)?;
            let kind = identifier(&mut field)?;
            let mut required = serial(&kind);
            while !field.rest().is_empty() {
                if field.eat(&["not", "null"]) || field.eat(&["primary", "key"]) {
                    required = true;
                } else if field.group()?.is_none() {
                    field.bump();
                }
            }
            if columns.insert(name, Field { kind, required }).is_some() {
                return Err(Reason::UnknownForm);
            }
        }
        for key in primary {
            columns.get_mut(&key).ok_or(Reason::UnknownForm)?.required = true;
        }
        Ok(Self { created, columns })
    }

    pub(super) fn effect(&mut self, at: &mut Steps<'_, '_>) -> Result<Effect, Reason> {
        let impact = if at.eat(&["add"]) {
            self.add(at)?
        } else if at.eat(&["drop"]) {
            at.eat(&["column"]);
            self.columns
                .remove(&identifier(at)?)
                .ok_or(Reason::UnknownForm)?;
            Effect::Metadata
        } else if at.eat(&["rename"]) {
            at.eat(&["column"]);
            let old = self
                .columns
                .remove(&identifier(at)?)
                .ok_or(Reason::UnknownForm)?;
            if !at.eat(&["to"]) || self.columns.insert(identifier(at)?, old).is_some() {
                return Err(Reason::UnknownForm);
            }
            Effect::Metadata
        } else if at.eat(&["alter"]) {
            at.eat(&["column"]);
            let field = self
                .columns
                .get_mut(&identifier(at)?)
                .ok_or(Reason::UnknownForm)?;
            alter_column(at, field)?
        } else {
            return Err(Reason::UnknownForm);
        };
        end(at)?;
        Ok(impact)
    }

    fn add(&mut self, at: &mut Steps<'_, '_>) -> Result<Effect, Reason> {
        let named = at.eat(&["constraint"]);
        if named {
            identifier(at)?;
        }
        if at.eat(&["check"]) {
            at.group()?
                .filter(|g| !g.is_empty())
                .ok_or(Reason::UnknownForm)?;
            return Ok(if at.eat(&["not", "valid"]) {
                Effect::Metadata
            } else {
                Effect::Scan
            });
        }
        if named || at.is_at(0, "foreign") || at.is_at(0, "unique") || at.is_at(0, "primary") {
            return Err(Reason::UnknownForm);
        }
        at.eat(&["column"]);
        let name = identifier(at)?;
        let kind = identifier(at)?;
        at.group()?;
        let mut rewrite = serial(&kind);
        if !rewrite && !builtin(&kind) {
            return Err(Reason::UnknownForm);
        }
        let mut required = rewrite;
        let mut supplied = false;
        while !at.rest().is_empty() {
            if at.eat(&["default"]) {
                supplied = !at.is_at(0, "null");
                rewrite |= volatile_default(at)?;
            } else if at.eat(&["not", "null"]) {
                required = true;
            } else if !at.eat(&["null"]) {
                return Err(Reason::UnknownForm);
            }
        }
        if self
            .columns
            .insert(name, Field { kind, required })
            .is_some()
        {
            return Err(Reason::UnknownForm);
        }
        Ok(if rewrite {
            Effect::Rewrite
        } else if required && !supplied {
            Effect::Scan
        } else {
            Effect::Metadata
        })
    }
}

fn alter_column(at: &mut Steps<'_, '_>, field: &mut Field) -> Result<Effect, Reason> {
    if at.eat(&["set", "not", "null"]) {
        let already = std::mem::replace(&mut field.required, true);
        return Ok(if already {
            Effect::Metadata
        } else {
            Effect::Scan
        });
    }
    if at.eat(&["drop", "not", "null"]) {
        field.required = false;
        return Ok(Effect::Metadata);
    }
    if at.eat(&["drop", "default"]) {
        return Ok(Effect::Metadata);
    }
    if at.eat(&["set", "default"]) {
        // SET DEFAULT changes future inserts, even with a volatile expression.
        volatile_default(at)?;
        return Ok(Effect::Metadata);
    }
    if at.eat(&["type"]) || at.eat(&["set", "data", "type"]) {
        let to = identifier(at)?;
        if serial(&to) {
            return Err(Reason::UnknownForm);
        }
        let rewrite = width(&field.kind)? != width(&to)?;
        field.kind = to;
        return Ok(if rewrite {
            Effect::Rewrite
        } else {
            Effect::Metadata
        });
    }
    Err(Reason::UnknownForm)
}

fn width(kind: &str) -> Result<u8, Reason> {
    match kind {
        "smallint" | "int2" | "smallserial" | "serial2" => Ok(2),
        "integer" | "int" | "int4" | "serial" | "serial4" => Ok(4),
        "bigint" | "int8" | "bigserial" | "serial8" => Ok(8),
        _ => Err(Reason::UnknownForm),
    }
}

fn volatile_default(at: &mut Steps<'_, '_>) -> Result<bool, Reason> {
    let volatile = at.eat_any(&["random", "clock_timestamp", "gen_random_uuid"]);
    if volatile || at.eat(&["now"]) {
        if at.group()?.is_none_or(|args| !args.is_empty()) {
            return Err(Reason::UnknownForm);
        }
    } else if at.peek().is_some_and(|t| t.form == Form::Value) {
        at.bump();
    } else if !at.eat_any(&["current_date", "current_timestamp", "true", "false", "null"]) {
        return Err(Reason::UnknownForm);
    }
    Ok(volatile)
}

fn serial(kind: &str) -> bool {
    matches!(
        kind,
        "smallserial" | "serial" | "bigserial" | "serial2" | "serial4" | "serial8"
    )
}

fn builtin(kind: &str) -> bool {
    width(kind).is_ok()
        || matches!(
            kind,
            "text"
                | "varchar"
                | "char"
                | "float"
                | "float4"
                | "float8"
                | "real"
                | "numeric"
                | "decimal"
                | "boolean"
                | "bool"
                | "timestamp"
                | "timestamptz"
                | "time"
                | "date"
                | "interval"
                | "uuid"
                | "json"
                | "jsonb"
                | "bytea"
        )
}
