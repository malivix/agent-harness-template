//! Emit declaration names only. Select the file before requesting its bytes.
use super::{Reason, SideSet, View};
use crate::engine::facts::PathClass;
use crate::formats::{FormatFile, FormatKind, Formats, YamlNode};
use crate::measures::names::historical;
use std::path::Path;

fn example(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if name == ".env"
        || name.starts_with(".env.")
        || path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("env"))
    {
        return matches!(
            name.rsplit('.').next(),
            Some("example" | "template" | "sample")
        ) || matches!(name, "example.env" | "sample.env" | "template.env");
    }
    path.iter().filter_map(|p| p.to_str()).any(|part| {
        part.split(['.', '-', '_'])
            .any(|s| matches!(s, "example" | "examples" | "sample" | "template"))
    })
}

fn words(text: &str, emit: &mut impl FnMut(&str)) {
    for word in text.split(|c: char| !c.is_ascii_alphanumeric() && !"_.:-".contains(c)) {
        let word = word.trim_matches(['.', ':']);
        if !word.is_empty() {
            emit(word);
        }
    }
}

fn manifest(text: &str, emit: &mut impl FnMut(&str)) {
    for line in text.lines().map(str::trim).filter(|s| !s.starts_with('#')) {
        let mut parts = line.split_ascii_whitespace();
        if matches!(parts.next(), Some("ENV" | "ARG"))
            && let Some(first) = parts.next()
        {
            emit(first.split('=').next().unwrap_or_default());
        }
        for rest in line.split("${").skip(1) {
            if let Some((key, _)) = rest.split_once(['}', ':']) {
                emit(key);
            }
        }
        for token in line.split(|c: char| c.is_whitespace() || "\"'{}[]();,".contains(c)) {
            if let Some((key, _)) = token.split_once(['=', ':']) {
                emit(key);
            }
            if let Some(key) = token.strip_prefix('$') {
                emit(key);
            }
        }
    }
}

fn dotted(nodes: &[YamlNode], node: &YamlNode) -> Option<String> {
    let mut keys = vec![node.key.as_deref()?];
    let mut length = keys[0].len();
    let mut parent = node.parent;
    while let Some(index) = parent {
        let at = nodes.get(index as usize)?;
        parent = at.parent;
        if let Some(key) = at.key.as_deref() {
            length += 1 + key.len();
            if length > 256 {
                return None;
            }
            keys.push(key);
        } else if parent.is_some() {
            return None;
        }
    }
    keys.reverse();
    Some(keys.join("."))
}

fn yaml(tree: &crate::formats::YamlTree, emit: &mut impl FnMut(&str)) {
    let nodes = &tree.nodes;
    let sample = example(&tree.path);
    for node in nodes {
        let parent = node.parent.and_then(|i| nodes.get(i as usize));
        let container = parent.and_then(|p| p.key.as_deref());
        let is_env = matches!(
            container,
            Some("env" | "environment" | "variables" | "data" | "stringData")
        );
        if sample && let Some(key) = dotted(nodes, node) {
            emit(&key);
        }
        if let Some(key) = &node.key
            && is_env
        {
            emit(key);
        }
        let Some(value) = node.value.as_ref().map(crate::formats::SettingText::reveal) else {
            continue;
        };
        if node.key.is_none() && is_env {
            emit(value.split('=').next().unwrap_or_default());
        } else if node.key.as_deref() == Some("name")
            && parent
                .and_then(|p| p.parent)
                .and_then(|i| nodes.get(i as usize))
                .and_then(|n| n.key.as_deref())
                == Some("env")
        {
            emit(value);
        } else if node.key.as_deref() == Some("run") {
            manifest(value, emit);
        }
    }
}

pub(super) fn visit(
    view: &View<'_>,
    side: SideSet,
    mut emit: impl FnMut(&str),
) -> Result<(), Reason> {
    for file in &view.sources().files {
        view.work().draw(1)?;
        if !file.side.has(side)
            || !file.class.may_get_finding()
            || (file.class == PathClass::Test && !file.path.starts_with(".github/workflows"))
        {
            continue;
        }
        let path = &file.path;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let kind = FormatKind::of(path);
        match kind {
            Some(FormatKind::Document) if !historical(path) => {
                words(&view.read_text(file)?, &mut emit);
            }
            Some(FormatKind::Manifest) => manifest(&view.read_text(file)?, &mut emit),
            _ if matches!(name, "Dockerfile" | "Containerfile")
                || name.starts_with("Dockerfile.") =>
            {
                manifest(&view.read_text(file)?, &mut emit);
            }
            Some(FormatKind::Yaml | FormatKind::Setting) => {
                let sample = example(path);
                if kind == Some(FormatKind::Setting) && !sample {
                    continue;
                }
                let text = view.read_text(file)?;
                let mut parsed = Formats::default();
                parsed.read(&FormatFile { path, text: &text }, view.work());
                if let Some(gap) = parsed.gaps.first() {
                    return Err(gap.reason);
                }
                for settings in parsed.settings {
                    for entry in settings.entries {
                        emit(&entry.name);
                    }
                }
                for tree in parsed.yaml {
                    yaml(&tree, &mut emit);
                }
            }
            _ => {}
        }
    }
    Ok(())
}
