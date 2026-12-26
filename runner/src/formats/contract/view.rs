//! The `View` type.

use std::collections::HashMap;

use super::super::{ContractKind, SettingText, YamlNode, YamlTree};
use crate::engine::answer::{LineRange, Reason};

/// The form that the keys of the first node name, or why nobody reads it. `None` for no contract.
pub(super) fn kind(tree: &YamlTree) -> Option<Result<ContractKind, Reason>> {
    let mut top = tree.nodes.iter().filter(|node| node.parent == Some(0));
    top.find_map(|node| {
        let value = node.value.as_ref()?.reveal();
        match node.key.as_deref()? {
            "openapi" if value.starts_with("3.") => Some(Ok(ContractKind::OpenApi)),
            "asyncapi" => Some(Err(Reason::NotBuilt)),
            "$schema" if value.contains("json-schema.org") => Some(Ok(ContractKind::JsonSchema)),
            _ => None,
        }
    })
}

/// The nodes of a file with the way from a node to those in it.
#[derive(Debug)]
pub(super) struct View<'a> {
    nodes: &'a [YamlNode],
    /// For each node the first one that does not belong to it.
    ends: Vec<usize>,
    /// Shared parts by the last two steps of their place: `schemas` and `Order`.
    shared: HashMap<(&'a str, &'a str), usize>,
}

impl<'a> View<'a> {
    pub(super) fn new(nodes: &'a [YamlNode]) -> Self {
        let mut ends: Vec<usize> = (1..=nodes.len()).collect();
        // Nodes stand after the one around them, so from the back each end is known in time.
        for (index, node) in nodes.iter().enumerate().rev() {
            if let Some(parent) = node.parent {
                let parent = parent as usize;
                ends[parent] = ends[parent].max(ends[index]);
            }
        }
        let mut view = Self {
            nodes,
            ends,
            shared: HashMap::new(),
        };
        let mut shared = HashMap::new();
        for kind in view.shared_kinds() {
            for part in view.children(kind) {
                shared.insert((view.key(kind), view.key(part)), part);
            }
        }
        view.shared = shared;
        view
    }

    /// The maps that hold shared parts.
    pub(super) fn shared_kinds(&self) -> Vec<usize> {
        let components = self.child(0, "components").into_iter();
        let own = ["$defs", "definitions"];
        components
            .flat_map(|node| self.children(node))
            .chain(own.iter().filter_map(|key| self.child(0, key)))
            .collect()
    }

    /// The nodes directly below `node`.
    pub(super) fn children(&self, node: usize) -> impl Iterator<Item = usize> {
        let end = self.ends[node];
        let mut next = node + 1;
        std::iter::from_fn(move || {
            let child = next;
            (child < end).then(|| {
                next = self.ends[child];
                child
            })
        })
    }

    pub(super) fn child(&self, node: usize, key: &str) -> Option<usize> {
        self.children(node).find(|child| self.key(*child) == key)
    }

    /// The key of a node. Empty for an item of a list.
    pub(super) fn key(&self, node: usize) -> &'a str {
        self.nodes[node].key.as_deref().unwrap_or_default()
    }

    /// The text of a node, or `None` for a map or a list.
    pub(super) fn text(&self, node: usize) -> Option<&'a str> {
        self.nodes[node].value.as_ref().map(SettingText::reveal)
    }

    /// The text below `key`.
    pub(super) fn text_of(&self, node: usize, key: &str) -> Option<&'a str> {
        self.text(self.child(node, key)?)
    }

    pub(super) fn line(&self, node: usize) -> u32 {
        self.nodes[node].line
    }

    /// The number of nodes in a node, with itself.
    pub(super) fn size(&self, node: usize) -> usize {
        self.ends[node] - node
    }

    /// The lines of a node with all in it.
    pub(super) fn lines(&self, node: usize) -> LineRange {
        let first = self.line(node);
        // An alias has the lines of its anchor in it, and they can be before it.
        let last = self.line(self.ends[node] - 1).max(first);
        LineRange { first, last }
    }

    /// The kind and the name in a reference to a shared part: `schemas` and `Order`.
    pub(super) fn named(reference: &str) -> Option<(&str, String)> {
        let place = reference.strip_prefix("#/")?;
        let place = place.strip_prefix("components/").unwrap_or(place);
        let (kind, name) = place.split_once('/')?;
        let is_whole = !name.contains('/');
        is_whole.then(|| (kind, name.replace("~1", "/").replace("~0", "~")))
    }

    /// Follows the reference in `node`, if it is one. `None` when it leads nowhere.
    pub(super) fn resolve(&self, mut node: usize) -> Option<usize> {
        // More steps than that are a circle.
        for _ in 0..8 {
            let Some(reference) = self.text_of(node, "$ref") else {
                return Some(node);
            };
            let (kind, name) = Self::named(reference)?;
            node = *self.shared.get(&(kind, name.as_str()))?;
        }
        None
    }

    /// True when a reference leads to this shared part.
    pub(super) fn has(&self, kind: &str, name: &str) -> bool {
        self.shared.contains_key(&(kind, name))
    }
}
