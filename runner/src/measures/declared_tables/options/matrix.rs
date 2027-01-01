//! A workflow lists planned configurations. Only a matching completed
//! configuration in the declaration counts as an observation.
use super::domain::Space;
use crate::engine::{Work, answer::Reason};
use crate::formats::{Formats, YamlNode};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

struct Tree<'a> {
    nodes: &'a [YamlNode],
    children: Vec<Vec<usize>>,
}
impl<'a> Tree<'a> {
    fn new(nodes: &'a [YamlNode], work: &Work) -> Result<Self, Reason> {
        work.draw(1 + nodes.len() as u64 * 4)?;
        let mut children = vec![Vec::new(); nodes.len()];
        for (i, node) in nodes.iter().enumerate() {
            if let Some(parent) = node.parent {
                children
                    .get_mut(parent as usize)
                    .ok_or(Reason::UnknownForm)?
                    .push(i);
            }
        }
        Ok(Self { nodes, children })
    }
    fn map(&self, at: usize) -> Result<BTreeMap<&'a str, usize>, Reason> {
        let node = self.nodes.get(at).ok_or(Reason::UnknownForm)?;
        if node.value.is_some() || node.tag.is_some() {
            return Err(Reason::UnknownForm);
        }
        let mut keys = BTreeMap::new();
        for &i in &self.children[at] {
            let key = self.nodes[i].key.as_deref().ok_or(Reason::UnknownForm)?;
            if key == "<<" || keys.insert(key, i).is_some() {
                return Err(Reason::UnknownForm);
            }
        }
        Ok(keys)
    }
    fn scalar(&self, i: usize) -> Result<&'a str, Reason> {
        let node = &self.nodes[i];
        let value = node.value.as_ref().ok_or(Reason::UnknownForm)?.reveal();
        if node.tag.is_some() || value.contains("${{") {
            return Err(Reason::UnknownForm);
        }
        Ok(value)
    }
    fn list(&self, i: usize) -> Result<&[usize], Reason> {
        let node = &self.nodes[i];
        if node.value.is_some()
            || node.tag.is_some()
            || self.children[i]
                .iter()
                .any(|&v| self.nodes[v].key.is_some())
        {
            return Err(Reason::UnknownForm);
        }
        Ok(&self.children[i])
    }
    fn patterns(
        &self,
        at: Option<usize>,
        full: usize,
    ) -> Result<Vec<BTreeMap<&'a str, &'a str>>, Reason> {
        let mut result = Vec::new();
        let Some(at) = at else { return Ok(result) };
        for &row in self.list(at)? {
            let fields = self.map(row)?;
            if fields.is_empty() || full != 0 && fields.len() != full {
                return Err(Reason::UnknownForm);
            }
            let mut values = BTreeMap::new();
            for (name, i) in fields {
                values.insert(name, self.scalar(i)?);
            }
            result.push(values);
        }
        Ok(result)
    }
}

fn check(tree: &Tree<'_>, job: &str, space: &Space<'_>, work: &Work) -> Result<(), Reason> {
    let mut at = 0;
    for key in ["jobs", job, "strategy", "matrix"] {
        at = *tree.map(at)?.get(key).ok_or(Reason::UnknownForm)?;
    }
    let mut keys = tree.map(at)?;
    let included = tree.patterns(keys.remove("include"), space.axes.len())?;
    let excluded = tree.patterns(keys.remove("exclude"), 0)?;
    let mut planned = BTreeMap::new();
    for (name, i) in keys {
        let mut axis = BTreeSet::new();
        for &part in tree.list(i)? {
            axis.insert(tree.scalar(part)?);
        }
        if axis.is_empty() || !space.spec.options.contains_key(name) {
            return Err(Reason::UnknownForm);
        }
        planned.insert(name, axis);
    }
    let width = space.axes.len();
    if planned.len() != width && (!planned.is_empty() || included.is_empty()) {
        return Err(Reason::UnknownForm);
    }
    for pattern in included.iter().chain(&excluded) {
        if pattern.keys().any(|&k| !space.spec.options.contains_key(k)) {
            return Err(Reason::UnknownForm);
        }
    }
    for test in &space.spec.completed {
        work.draw(
            (1 + width as u64).saturating_mul(1 + included.len() as u64 + excluded.len() as u64),
        )?;
        let fits = |rule: &BTreeMap<&str, &str>| {
            rule.iter()
                .all(|(&key, &v)| test.get(key).is_some_and(|s| s == v))
        };
        let in_axes = test.iter().all(|(k, v)| {
            planned
                .get(k.as_str())
                .is_some_and(|set| set.contains(v.as_str()))
        });
        if !(included.iter().any(fits) || in_axes && !excluded.iter().any(fits)) {
            return Err(Reason::UnknownForm);
        }
    }
    Ok(())
}

pub(super) fn verify(space: &Space<'_>, formats: &Formats, work: &Work) -> Result<(), Reason> {
    match (&space.spec.workflow, &space.spec.job) {
        (None, None) => Ok(()),
        (Some(path), Some(job)) if !job.trim().is_empty() => {
            let path = Path::new(path);
            work.draw(1 + formats.yaml.len() as u64)?;
            let tree = formats
                .yaml
                .iter()
                .find(|f| &*f.path == path)
                .ok_or(Reason::PartUnread)?;
            check(&Tree::new(&tree.nodes, work)?, job, space, work)
        }
        _ => Err(Reason::UnknownForm),
    }
}
