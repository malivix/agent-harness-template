//! Keep only key names, positions and the surrounding function. Never read
//! process settings or record the value of a default.
use super::{FileText, NAME, Notes, Reason};
use crate::engine::facts::{FileRecord, Note, PathClass, RowRef, SourceLanguage, TokenKind};
use crate::measures::marks::code::Code;
use std::collections::HashSet;

const KEY: u16 = 4;
const DEFAULT: u16 = 5;
const DEFERRED: u16 = 6;
pub(super) fn sites(record: &FileRecord) -> impl Iterator<Item = &Note> {
    record
        .notes_of(NAME)
        .iter()
        .filter(|n| matches!(n.kind, KEY | DEFAULT | DEFERRED))
}
pub(super) fn owner(record: &FileRecord, n: &Note) -> Result<RowRef, Reason> {
    Ok(RowRef {
        file: record.file,
        row: u32::try_from(n.value).map_err(|_size| Reason::PartUnread)?,
    })
}
pub(super) fn deferred(n: &Note) -> bool {
    n.kind == DEFERRED
}

fn system(key: &str) -> bool {
    matches!(
        key,
        "PATH"
            | "HOME"
            | "USER"
            | "SHELL"
            | "PWD"
            | "TMPDIR"
            | "LANG"
            | "LC_ALL"
            | "TERM"
            | "CI"
            | "GITHUB_ACTIONS"
            | "HOSTNAME"
            | "TZ"
            | "XDG_CONFIG_HOME"
            | "XDG_CACHE_HOME"
            | "XDG_DATA_HOME"
            | "XDG_STATE_HOME"
    )
}

fn key_at<'a>(code: &Code<'a>, at: u32) -> Option<&'a str> {
    if code.kind(at) != TokenKind::Text || !matches!(code.text(at + 1), "," | ")" | "]") {
        return None;
    }
    let raw = code.text(at);
    let quote = raw.chars().next()?;
    if !matches!(quote, '\'' | '"' | '`') {
        return None;
    }
    let text = raw.strip_prefix(quote)?.strip_suffix(quote)?;
    (!text.is_empty()
        && text.len() <= 256
        && text
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.:-".contains(&c)))
    .then_some(text)
}

struct Read<'a> {
    name: Option<&'a str>,
    kind: u16,
}
fn read<'a>(code: &Code<'a>, i: u32, bare: &HashSet<&str>) -> Option<Read<'a>> {
    let word = code.text(i);
    let next = code.text(i + 1);
    let prev = code.text(i.wrapping_sub(1));
    let parent = code.text(i.wrapping_sub(2));
    let lang = code.file.language;
    let holder = matches!(word, "settings" | "config" | "cfg");
    let environment = match lang {
        SourceLanguage::Python => word == "environ" && (parent == "os" || bare.contains(word)),
        SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
            word == "env" && matches!(parent, "process" | "meta")
        }
        SourceLanguage::Go | SourceLanguage::Rust => false,
    };
    if environment
        && matches!(next, "." | "?.")
        && code.is_name(i + 2)
        && code.text(i + 3) != "("
        && lang != SourceLanguage::Python
    {
        if code.text(i + 3) == "=" {
            return None;
        }
        return Some(Read {
            name: Some(code.text(i + 2)),
            kind: if matches!(code.text(i + 3), "||" | "??") {
                DEFAULT
            } else {
                KEY
            },
        });
    }
    let at = if next == "[" && (environment || holder) {
        if code.text(code.close(i + 1) + 1) == "=" {
            return None;
        }
        i + 2
    } else if matches!(next, "." | "?.")
        && matches!(
            code.text(i + 2),
            "get" | "getString" | "getInt" | "getBool" | "Get" | "GetString" | "GetInt" | "GetBool"
        )
        && code.text(i + 3) == "("
        && (environment || holder || word == "viper")
    {
        i + 4
    } else if next == "("
        && match lang {
            SourceLanguage::Rust => {
                matches!(word, "var" | "var_os")
                    && ((prev == "::" && parent == "env") || bare.contains(word))
            }
            SourceLanguage::Python => {
                word == "getenv" && ((prev == "." && parent == "os") || bare.contains(word))
            }
            SourceLanguage::Go => {
                matches!(word, "Getenv" | "LookupEnv") && prev == "." && parent == "os"
            }
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                false
            }
        }
    {
        i + 2
    } else {
        return None;
    };
    let close = code.close(at - 1);
    let default = (code.text(at + 1) == "," && at + 2 < close)
        || matches!(code.text(close + 1), "??" | "||" | "or")
        || (code.text(close + 1) == "."
            && matches!(
                code.text(close + 2),
                "unwrap_or" | "unwrap_or_else" | "unwrap_or_default"
            ));
    Some(Read {
        name: key_at(code, at),
        kind: if default { DEFAULT } else { KEY },
    })
}

pub(super) fn note(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    if file.file.class != PathClass::Product {
        return Ok(());
    }
    let code = Code::new(file);
    let mut bare = HashSet::new();
    for i in 0..code.len() {
        if code.text(i) == "from" && code.text(i + 1) == "os" && code.text(i + 2) == "import" {
            bare.insert(code.text(i + 3));
        }
        if code.text(i) == "use"
            && code.text(i + 1) == "std"
            && code.text(i + 3) == "env"
            && code.text(i + 4) == "::"
        {
            bare.insert(code.text(i + 5));
        }
    }
    let mut closures = file.tree.closures.iter().peekable();
    let mut through = None;
    for (i, owner) in code.tokens_with_owner() {
        while let Some(c) = closures.next_if(|c| c.span.first <= i) {
            through = through.max(Some(c.span.last));
        }
        let Some(site) = read(&code, i, &bare) else {
            continue;
        };
        if code.is_test(i) || site.name.is_some_and(system) {
            continue;
        }
        let row = owner.unwrap_or(u32::MAX);
        let kind = if through.is_some_and(|end| i <= end) {
            DEFERRED
        } else {
            site.kind
        };
        notes.add(kind, code.line(i), site.name, i64::from(row))?;
    }
    Ok(())
}
