//! Locate flag reads in the tested part of each branch.
use super::{BRANCH, DIRECT, FileText, Notes, Reason};
use crate::engine::facts::{Node, NodeKind, PathClass, TokenKind};
use crate::measures::marks::code::Code;

fn tested(code: &Code<'_>) -> Vec<bool> {
    let nodes = &code.file.tree.nodes;
    let mut mask = vec![false; code.len() as usize];
    let mut parents = Vec::new();
    let mut end = 0;
    for (i, node) in nodes.iter().enumerate() {
        while parents.last().is_some_and(|&(_, last)| last <= i) {
            parents.pop();
        }
        let next = i + 1 + node.size as usize;
        let condition = match parents.last() {
            Some((NodeKind::If | NodeKind::Switch | NodeKind::Loop, _)) => true,
            Some((NodeKind::Ternary, _)) => node.has(Node::TESTED),
            _ => false,
        };
        if node.kind == NodeKind::Condition && condition {
            let first = node.token.max(end);
            let last = nodes
                .get(next)
                .map_or(code.len(), |after| after.token)
                .min(code.len());
            if first < last {
                mask[first as usize..last as usize].fill(true);
                end = last;
            }
        }
        if node.size != 0 {
            parents.push((node.kind, next));
        }
    }
    mask
}

fn flag_group(name: &str) -> bool {
    matches!(
        name,
        "flags"
            | "features"
            | "feature_flags"
            | "featureFlags"
            | "toggles"
            | "switches"
            | "Flags"
            | "Features"
            | "feature"
            | "flag"
    )
}
fn lookup(code: &Code<'_>, at: u32) -> Option<u32> {
    let name = code.text(at);
    let next = code.text(at + 1);
    if next == "[" && flag_group(name) {
        return Some(at + 2);
    }
    if next != "(" {
        return None;
    }
    let group = code.text(at.wrapping_sub(2));
    let explicit = matches!(
        name,
        "feature_enabled"
            | "featureEnabled"
            | "isFeatureEnabled"
            | "is_feature_enabled"
            | "flag_enabled"
            | "flagEnabled"
            | "isFlagEnabled"
            | "is_flag_enabled"
            | "FeatureEnabled"
            | "FlagEnabled"
            | "isEnabled"
            | "is_enabled"
            | "IsEnabled"
            | "enabled"
            | "Enabled"
    );
    let method = flag_group(group)
        && matches!(
            name,
            "on" | "On"
                | "is_on"
                | "isOn"
                | "get"
                | "Get"
                | "active"
                | "Active"
                | "is_active"
                | "isActive"
                | "check"
                | "Check"
                | "has"
                | "Has"
        );
    let member = matches!(code.text(at.wrapping_sub(1)), "." | "::" | "?.");
    (method || (explicit && (!member || flag_group(group)))).then_some(at + 2)
}
// Only count the name itself when it is a boolean term of the test.
// A function argument, field, or operand of a comparison is not such a term.
fn direct(code: &Code<'_>, at: u32) -> bool {
    let prev = code.text(at.wrapping_sub(1));
    let next = code.text(at + 1);
    if !matches!(
        next,
        ")" | "{" | ":" | "?" | "&&" | "||" | "and" | "or" | "else"
    ) {
        return false;
    }
    if prev == "(" && code.is_name(at.wrapping_sub(2)) {
        return false;
    }
    matches!(
        prev,
        "if" | "elif"
            | "while"
            | "return"
            | "!"
            | "not"
            | "("
            | "and"
            | "or"
            | "||"
            | "&&"
            | "="
            | "=>"
    ) || next == "?" && !matches!(prev, "." | "?.")
}
pub(in crate::measures::settings) fn note(
    file: &FileText<'_>,
    notes: &mut Notes<'_>,
) -> Result<(), Reason> {
    if file.file.class != PathClass::Product {
        return Ok(());
    }
    let code = Code::new(file);
    let mask = tested(&code);
    for (at, used) in (0u32..).zip(mask) {
        if !used || !code.is_name(at) || code.is_test(at) {
            continue;
        }
        let key = if let Some(token) = lookup(&code, at) {
            let text = code.text(token);
            if code.kind(token) == TokenKind::Text
                && matches!(code.text(token + 1), ")" | "]" | ",")
            {
                let quote = text.chars().next().unwrap_or_default();
                text.strip_prefix(quote).and_then(|v| v.strip_suffix(quote))
            } else {
                None
            }
        } else if matches!(code.text(at.wrapping_sub(1)), "." | "::" | "?.")
            && flag_group(code.text(at.wrapping_sub(2)))
            && code.text(at + 1) != "("
        {
            Some(code.text(at))
        } else if direct(&code, at) {
            notes.add(DIRECT, code.line(at), Some(code.text(at)), 0)?;
            continue;
        } else {
            continue;
        };
        notes.add(BRANCH, code.line(at), key, 0)?;
    }
    Ok(())
}
