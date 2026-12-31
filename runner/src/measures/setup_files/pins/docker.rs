//! Compare FROM instructions without treating a stage alias as a registry image.
use super::{Kind, References};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

pub(super) fn is_build(name: &str) -> bool {
    name.split('.')
        .next()
        .is_some_and(|base| matches!(base, "Dockerfile" | "Containerfile"))
        || name.rsplit_once('.').is_some_and(|(_, s)| {
            s.eq_ignore_ascii_case("dockerfile") || s.eq_ignore_ascii_case("containerfile")
        })
}

pub(super) fn scan(path: &Arc<Path>, text: &str, refs: &mut References) {
    let mut stages = HashSet::new();
    let mut instruction = String::new();
    let mut parts = Vec::new();
    let mut start = 1;
    let mut escape = '\\';
    for (i, line) in (1u32..).zip(text.lines()) {
        let line = line.trim();
        if let Some(comment) = line.strip_prefix('#') {
            if comment.trim() == "escape=`" {
                escape = '`';
            }
            continue;
        }
        if line.is_empty() {
            continue;
        }
        if instruction.is_empty() {
            start = i;
        }
        parts.push((instruction.len(), i));
        if let Some(prefix) = line.strip_suffix(escape) {
            instruction.push_str(prefix);
            continue;
        }
        instruction.push_str(line);
        if !inspect(path, &instruction, &parts, &mut stages, refs) {
            return;
        }
        parts.clear();
        instruction.clear();
    }
    if !instruction.is_empty() {
        refs.unknown(path, start);
    }
}

fn inspect(
    path: &Arc<Path>,
    instruction: &str,
    parts: &[(usize, u32)],
    stages: &mut HashSet<String>,
    refs: &mut References,
) -> bool {
    let start = parts[0].1;
    let mut words = instruction.split_whitespace();
    if words.next().is_some_and(|s| s.eq_ignore_ascii_case("from")) {
        let mut args = words.skip_while(|s| s.starts_with("--"));
        let Some(image) = args.next() else {
            refs.unknown(path, start);
            return true;
        };
        if image.eq_ignore_ascii_case("scratch") || stages.contains(&image.to_ascii_lowercase()) {
            refs.examined += 1;
        } else {
            let offset = image.as_ptr() as usize - instruction.as_ptr() as usize;
            let line = parts
                .iter()
                .rev()
                .find(|(pos, _)| *pos <= offset)
                .map_or(start, |p| p.1);
            refs.check(path, line, Kind::Image, image);
        }
        if let Some(keyword) = args.next() {
            if keyword.eq_ignore_ascii_case("as")
                && let Some(alias) = args.next()
            {
                stages.insert(alias.to_ascii_lowercase());
            } else {
                refs.unknown(path, start);
            }
        }
    } else if instruction.contains("<<") {
        // A here-document can contain lines that look like instructions.
        refs.unknown(path, start);
        return false;
    }
    true
}
