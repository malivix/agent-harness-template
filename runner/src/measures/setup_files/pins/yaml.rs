//! Only check reference fields in supported workflow, action and Compose structures.
use super::super::{Tree, workflow};
use super::{Kind, References};
use std::path::Path;

pub(super) fn applies(path: &Path, name: &str) -> bool {
    if workflow(path) || matches!(name, "action.yml" | "action.yaml") {
        return true;
    }
    let Some((stem, "yaml" | "yml")) = name.rsplit_once('.') else {
        return false;
    };
    matches!(stem.split('.').next(), Some("compose" | "docker-compose"))
}

pub(super) fn scan(tree: &Tree<'_>, refs: &mut References) {
    let path = &tree.yaml.path;
    if workflow(path) {
        for jobs in tree.roots("jobs") {
            for &job in &tree.children[jobs] {
                refs.job(tree, job);
            }
        }
    } else if path.file_stem().is_some_and(|name| name == "action") {
        for runs in tree.roots("runs") {
            refs.steps(tree, runs);
            if let Some(i) = tree.child(runs, "image") {
                let local = tree.text(i).is_some_and(|v| {
                    !v.is_empty() && !v.starts_with("docker://") && !v.contains(['$', '{', '}'])
                });
                if local {
                    refs.examined += 1;
                } else {
                    refs.image(tree, i);
                }
            }
        }
    } else {
        for i in tree.roots("services") {
            refs.services(tree, i);
        }
    }
}

impl References {
    fn job(&mut self, tree: &Tree<'_>, job: usize) {
        self.action(tree, job);
        self.steps(tree, job);
        if let Some(i) = tree.child(job, "container") {
            if tree.text(i).is_some() {
                self.image(tree, i);
            } else {
                self.image_field(tree, i);
            }
        }
        if let Some(i) = tree.child(job, "services") {
            self.services(tree, i);
        }
    }

    fn services(&mut self, tree: &Tree<'_>, i: usize) {
        for &service in &tree.children[i] {
            self.image_field(tree, service);
        }
    }
    fn image_field(&mut self, tree: &Tree<'_>, i: usize) {
        if let Some(key) = tree.child(i, "image") {
            self.image(tree, key);
        } else if tree.child(i, "<<").is_some() {
            self.unknown(&tree.yaml.path, tree.yaml.nodes[i].line);
        }
    }
    fn image(&mut self, tree: &Tree<'_>, i: usize) {
        let v = tree.text(i).unwrap_or_default();
        self.check(
            &tree.yaml.path,
            tree.yaml.nodes[i].line,
            Kind::Image,
            v.strip_prefix("docker://").unwrap_or(v),
        );
    }
    fn steps(&mut self, tree: &Tree<'_>, i: usize) {
        if let Some(steps) = tree.child(i, "steps") {
            for &step in &tree.children[steps] {
                self.action(tree, step);
            }
        }
    }
    fn action(&mut self, tree: &Tree<'_>, i: usize) {
        if let Some(key) = tree.child(i, "uses") {
            let text = tree.text(key).unwrap_or_default();
            if text.starts_with("./") {
                self.examined += 1;
            } else if text.starts_with("docker://") {
                self.image(tree, key);
            } else {
                self.check(
                    &tree.yaml.path,
                    tree.yaml.nodes[key].line,
                    Kind::Action,
                    text,
                );
            }
        }
    }
}
