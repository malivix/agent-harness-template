//! Count simple query forms on demand. A star in a function argument or
//! inside the projection of EXISTS tells us nothing about the result.

use super::{Reason, Token, lexer};

#[derive(Default)]
enum Group {
    #[default]
    Ordinary,
    Exists,
    DistinctOn,
}

#[derive(Default)]
struct Frame {
    group: Group,
    projection: bool,
}

#[derive(Default)]
pub(crate) struct Patterns {
    pub(crate) stars: u64,
    pub(crate) leading: u64,
    pub(crate) random: u64,
    pub(crate) uncertain: bool,
}

pub(crate) fn query_patterns(text: &str) -> Result<Patterns, Reason> {
    let tokens = lexer::tokens(text)?;
    // SELECT in a privilege list does not start a result set.
    if tokens
        .first()
        .is_some_and(|t| t.is("grant") || t.is("revoke"))
    {
        return Ok(Patterns::default());
    }
    let mut result = Patterns::default();
    let mut stack = Vec::new();
    let mut frame = Frame::default();
    let mut after_distinct = None;
    for (i, t) in tokens.iter().enumerate() {
        let previous = tokens[..i].last();
        let rest = &tokens[i + 1..];
        if t.text == "(" {
            let group = match &tokens[..i] {
                [.., prior] if prior.is("exists") => Group::Exists,
                [.., distinct, on] if distinct.is("distinct") && on.is("on") => Group::DistinctOn,
                _ => Group::Ordinary,
            };
            let nested = Frame {
                group,
                projection: false,
            };
            stack.push(std::mem::replace(&mut frame, nested));
        } else if t.text == ")" {
            if matches!(frame.group, Group::DistinctOn) {
                after_distinct = Some(i + 1);
            }
            frame = stack.pop().ok_or(Reason::UnknownForm)?;
        } else if t.is("select") {
            frame.projection = !matches!(frame.group, Group::Exists);
        } else if t.is("from") || t.is("where") || t.is("group") || t.is("order") {
            frame.projection = false;
        }
        if frame.projection
            && t.text == "*"
            && (after_distinct == Some(i) || previous.is_some_and(projection_start))
        {
            result.stars += 1;
        }
        if t.is("like") || t.is("ilike") {
            match leading_wildcard(rest) {
                Some(true) => result.leading += 1,
                Some(false) => (),
                None => result.uncertain = true,
            }
        }
        if t.is("order")
            && let [by, random, left, right, ..] = rest
            && by.is("by")
            && random.is("random")
            && left.text == "("
            && right.text == ")"
        {
            result.random += 1;
        }
    }
    if !stack.is_empty() {
        return Err(Reason::UnknownForm);
    }
    Ok(result)
}

fn projection_start(t: &Token<'_>) -> bool {
    matches!(t.text, "." | ",") || t.is("select") || t.is("all") || t.is("distinct")
}

fn literal<'a>(token: &Token<'a>) -> Option<&'a str> {
    token.text.strip_prefix('\'')?.strip_suffix('\'')
}

fn leading_wildcard(tokens: &[Token<'_>]) -> Option<bool> {
    let pattern = literal(tokens.first()?)?;
    let explicit = tokens.get(1).is_some_and(|t| t.is("escape"));
    // The first literal alone cannot establish the value of an expression.
    if let Some(next) = tokens.get(if explicit { 3 } else { 1 })
        && !matches!(next.text, "," | ")")
        && ![
            "and",
            "or",
            "order",
            "group",
            "having",
            "limit",
            "offset",
            "then",
            "as",
            "union",
            "returning",
            "from",
        ]
        .iter()
        .any(|word| next.is(word))
    {
        return None;
    }
    let escape = if explicit {
        let raw = literal(tokens.get(2)?)?;
        match raw {
            "" => None,
            "''" => Some('\''),
            _ if raw.chars().count() == 1 => raw.chars().next(),
            _ => return None,
        }
    } else {
        Some('\\')
    };
    let first = pattern.chars().next();
    Some(matches!(first, Some('%' | '_')) && first != escape)
}
