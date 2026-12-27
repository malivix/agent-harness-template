//! Reads TOML into nodes.

use std::borrow::Cow;

use toml::Spanned;
use toml::de::{DeTable, DeValue};

use super::node::{Node, Value};
use crate::engine::answer::Reason;

/// Reads a whole file. The parser stops at 80 levels, so the steps down here are few.
pub(in crate::formats) fn parse(text: &str) -> Result<Node<'_>, Reason> {
    let table = DeTable::parse(text).map_err(|_error| Reason::UnknownForm)?;
    let breaks = text.bytes().enumerate().filter(|(_, byte)| *byte == b'\n');
    let lines: Vec<usize> = breaks.map(|(at, _)| at).collect();
    Ok(Node {
        value: fields(table.into_inner(), &lines),
        line: 1,
    })
}

fn line(lines: &[usize], at: usize) -> u32 {
    let above = lines.partition_point(|&end| end < at);
    u32::try_from(above).map_or(u32::MAX, |above| above.saturating_add(1))
}

/// The parser sorts keys by name, and their places give the order of the file back.
fn fields<'a>(table: DeTable<'a>, lines: &[usize]) -> Value<'a> {
    let mut found: Vec<_> = table.into_iter().collect();
    found.sort_by_key(|(key, _)| key.span().start);
    let nodes = found.into_iter().map(|(key, own)| {
        let line = line(lines, key.span().start);
        let value = value(own.into_inner(), lines);
        (key.into_inner(), Node { value, line })
    });
    Value::Table(nodes.collect())
}

fn value<'a>(own: DeValue<'a>, lines: &[usize]) -> Value<'a> {
    let item = |item: Spanned<DeValue<'a>>| Node {
        line: line(lines, item.span().start),
        value: value(item.into_inner(), lines),
    };
    match own {
        DeValue::String(text) => Value::Text(text),
        DeValue::Integer(number) => Value::Plain(Cow::Owned(number.to_string())),
        DeValue::Float(number) => Value::Plain(Cow::Owned(number.to_string())),
        DeValue::Boolean(flag) => Value::Plain(Cow::Borrowed(if flag { "true" } else { "false" })),
        DeValue::Datetime(time) => Value::Plain(Cow::Owned(time.to_string())),
        DeValue::Array(items) => Value::List(items.into_iter().map(item).collect()),
        DeValue::Table(table) => fields(table, lines),
    }
}
