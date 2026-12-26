//! The case that was written by hand for the second reader, `tools/engine-oracle`.

use std::collections::BTreeMap;

use super::super::super::super::facts::{ItemKind, Node, NodeKind, TokenSpan};
use super::{File, file};

const TEXT: &str = include_str!("../../../../../../tools/engine-oracle/cases/python/shape.py");
const WANTED: &str =
    include_str!("../../../../../../tools/engine-oracle/cases/python/shape.functions");

/// The fields of a function that are not 0 or empty.
type Fields = BTreeMap<String, String>;

#[test]
fn both_readers_see_the_same_functions() {
    let wanted: Vec<Fields> = WANTED
        .lines()
        .map(|line| {
            let parts = line.split(' ').filter_map(|part| part.split_once('='));
            // The decisions are a sum of the other fields.
            let parts = parts.filter(|(key, _)| *key != "decisions");
            parts
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect()
        })
        .collect();
    assert_eq!(functions(&file(TEXT)), wanted);
}

fn functions(file: &File<'_>) -> Vec<Fields> {
    let tree = &file.tree;
    let named = tree.functions.iter().map(|own| {
        let owner = own.owner.map(|item| tree.items[item as usize].name);
        (own.node, own.span, Some(own.name), owner)
    });
    let closures = tree
        .closures
        .iter()
        .map(|own| (own.node, own.span, None, around(file, own.span)));
    let mut all: Vec<_> = named.chain(closures).collect();
    all.sort_by_key(|(_, span, ..)| span.first);
    all.into_iter()
        .map(|(node, span, name, owner)| {
            let mut fields = counts(&tree.nodes, node.index());
            let mut add = |key: &str, value: String| fields.insert(key.to_owned(), value);
            let line = |token: u32| file.tokens.line_of(file.tokens.start[token as usize]);
            add("first", line(span.first).to_string());
            add("last", line(span.last).to_string());
            add(
                "role",
                if name.is_some() {
                    "function"
                } else {
                    "closure"
                }
                .to_owned(),
            );
            for (key, token) in [("name", name), ("owner", owner)] {
                if let Some(token) = token {
                    add(key, file.text(token).to_owned());
                }
            }
            fields
        })
        .collect()
}

/// The name of the innermost function or class around a closure.
fn around(file: &File<'_>, span: TokenSpan) -> Option<u32> {
    let items = file.tree.items.iter();
    let holds = |own: TokenSpan| own.first <= span.first && span.last <= own.last;
    items
        .filter(|item| matches!(item.kind, ItemKind::Function | ItemKind::Type))
        .rfind(|item| holds(item.span))
        .map(|item| item.name)
}

/// Counts the nodes of one function, without those of the functions and closures in it.
fn counts(nodes: &[Node], own: usize) -> Fields {
    let mut found: BTreeMap<&str, u32> = BTreeMap::new();
    let mut open: Vec<usize> = Vec::new();
    let end = own + 1 + nodes[own].size as usize;
    let mut index = own + 1;
    while index < end {
        let node = nodes[index];
        let after = index + 1 + node.size as usize;
        if matches!(node.kind, NodeKind::Function | NodeKind::Closure) {
            index = after;
            continue;
        }
        open.retain(|&open_end| open_end > index);
        let is_chained = node.kind == NodeKind::If && node.has(Node::CHAINED);
        let is_control = matches!(
            node.kind,
            NodeKind::If | NodeKind::Loop | NodeKind::Switch | NodeKind::Try
        );
        if is_control && !is_chained {
            open.push(after);
            let depth = u32::try_from(open.len()).unwrap();
            let deepest = found.entry("depth").or_default();
            *deepest = depth.max(*deepest);
        }
        for key in keys(node.kind) {
            *found.entry(key).or_default() += 1;
        }
        index += 1;
    }
    let found = found.into_iter();
    found
        .map(|(key, count)| (key.to_owned(), count.to_string()))
        .collect()
}

/// The names that the second reader has for what a node counts as.
fn keys(kind: NodeKind) -> &'static [&'static str] {
    const KEYS: [(NodeKind, &[&str]); 11] = [
        (NodeKind::If, &["ifs"]),
        (NodeKind::Loop, &["loops"]),
        (NodeKind::Switch, &["switches"]),
        (NodeKind::Arm, &["arms"]),
        (NodeKind::DefaultArm, &["arms", "defaults"]),
        (NodeKind::Handler, &["handlers"]),
        (NodeKind::Ternary, &["ternaries"]),
        (NodeKind::ListLoop, &["list_loops"]),
        (NodeKind::ListFilter, &["list_filters"]),
        (NodeKind::And, &["ands"]),
        (NodeKind::Or, &["ors"]),
    ];
    let row = KEYS.iter().find(|(own, _)| *own == kind);
    row.map_or(&[], |(_, keys)| *keys)
}
