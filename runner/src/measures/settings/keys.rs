//! Keep only key names, positions and the surrounding function. Never read
//! process settings or record the value of a default.
use super::{FileText, NAME, Notes, Reason};
use crate::engine::facts::{FileRecord, Note, PathClass, RowRef, SourceLanguage, TokenKind};
use crate::measures::marks::code::Code;
use std::collections::HashSet;

const KEY: u16 = 4;
const DEFAULT: u16 = 5;
const DEFERRED: u16 = 6;
const DEFERRED_DEFAULT: u16 = 7;
const SYSTEM: u16 = 8;
// Keep the distinction between an application path and a literal environment name.
const CONFIG: u16 = 16;
pub(super) fn config(n: &Note) -> bool {
    n.kind & CONFIG != 0
}
pub(super) fn system_reads(record: &FileRecord) -> u64 {
    record
        .notes_of(NAME)
        .iter()
        .filter(|n| n.kind == SYSTEM)
        .count() as u64
}
pub(super) fn sites(record: &FileRecord) -> impl Iterator<Item = &Note> {
    record.notes_of(NAME).iter().filter(|n| {
        matches!(
            n.kind & !CONFIG,
            KEY | DEFAULT | DEFERRED | DEFERRED_DEFAULT
        )
    })
}
pub(super) fn owner(record: &FileRecord, n: &Note) -> Result<RowRef, Reason> {
    Ok(RowRef {
        file: record.file,
        row: u32::try_from(n.value).map_err(|_size| Reason::PartUnread)?,
    })
}
pub(super) fn deferred(n: &Note) -> bool {
    matches!(n.kind & !CONFIG, DEFERRED | DEFERRED_DEFAULT)
}
pub(super) fn has_default(n: &Note) -> bool {
    matches!(n.kind & !CONFIG, DEFAULT | DEFERRED_DEFAULT)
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
    config: bool,
    name: Option<&'a str>,
    kind: u16,
}
#[derive(Default)]
struct Imports<'a> {
    modules: HashSet<&'a str>,
    functions: HashSet<&'a str>,
    maps: HashSet<&'a str>,
    parameters: HashSet<(u32, &'a str)>,
}
impl<'a> Imports<'a> {
    fn collect(code: &Code<'a>) -> Self {
        let tree = &code.file.tree;
        let mut names = Self::default();
        for (row, f) in (0u32..).zip(&tree.functions) {
            for param in f.parameters.of(&tree.parameters) {
                if let Some(token) = param.name {
                    names.parameters.insert((row, code.text(token)));
                }
            }
        }
        for item in &tree.imports {
            if item.level != 0 {
                continue;
            }
            let path = item.path.of(&tree.segments);
            let Some(&first) = path.first() else { continue };
            let root = code.text(first).trim_matches(['"', '\'', '`']);
            let last = path.last().map(|&at| code.text(at));
            let original = match (code.file.language, root, last) {
                (SourceLanguage::Python | SourceLanguage::Go, "os", _) => path.len() == 1,
                (SourceLanguage::Rust, "std", Some("std" | "env"))
                | (
                    SourceLanguage::TypeScript
                    | SourceLanguage::Script
                    | SourceLanguage::JavaScript,
                    "node:process" | "process",
                    _,
                ) => true,
                _ => false,
            };
            if !original {
                continue;
            }
            if let Some(here) = item.here {
                names.modules.insert(code.text(here));
            }
            for n in item.names.of(&tree.import_names) {
                let remote = code.text(n.name);
                let local = code.text(n.here.unwrap_or(n.name));
                match (root, remote) {
                    ("std", "var" | "var_os") if last == Some("env") => {
                        names.functions.insert(local);
                    }
                    ("os", "getenv") => {
                        names.functions.insert(local);
                    }
                    ("os", "environ") | ("node:process" | "process", "env") => {
                        names.maps.insert(local);
                    }
                    ("std", "env" | "self")
                    | ("node:process" | "process", "*" | "import" | "default") => {
                        names.modules.insert(local);
                    }
                    ("os", _) if code.file.language == SourceLanguage::Go => {
                        names.modules.insert(local);
                    }
                    _ => {}
                }
            }
        }
        names
    }
}
fn getter(lang: SourceLanguage, word: &str) -> bool {
    match lang {
        SourceLanguage::Rust => matches!(word, "var" | "var_os"),
        SourceLanguage::Go => matches!(word, "Getenv" | "LookupEnv"),
        SourceLanguage::Python => word == "getenv",
        SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => false,
    }
}
fn read_kind(code: &Code<'_>, at: u32) -> u16 {
    let close = code.close(at - 1);
    let default = (code.text(at + 1) == "," && at + 2 < close)
        || matches!(code.text(close + 1), "??" | "||" | "or")
        || (code.text(close + 1) == "."
            && matches!(
                code.text(close + 2),
                "unwrap_or" | "unwrap_or_else" | "unwrap_or_default"
            ));
    if default { DEFAULT } else { KEY }
}
fn read<'a>(code: &Code<'a>, i: u32, imports: &Imports<'_>, row: u32) -> Option<Read<'a>> {
    let word = code.text(i);
    let next = code.text(i + 1);
    let prev = code.text(i.wrapping_sub(1));
    let parent = code.text(i.wrapping_sub(2));
    let lang = code.file.language;
    let holder = matches!(word, "settings" | "config" | "cfg");
    let member = matches!(prev, "." | "::" | "?.");
    let object = if member { parent } else { word };
    if imports.parameters.contains(&(row, object)) {
        return None;
    }
    let standard = imports.modules.contains(parent)
        || match lang {
            SourceLanguage::Python | SourceLanguage::Go => parent == "os",
            SourceLanguage::Rust => parent == "env",
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                matches!(parent, "process" | "meta")
            }
        };
    let environment = if member {
        standard
            && match lang {
                SourceLanguage::Python => word == "environ",
                SourceLanguage::TypeScript
                | SourceLanguage::Script
                | SourceLanguage::JavaScript => word == "env",
                SourceLanguage::Rust | SourceLanguage::Go => false,
            }
    } else {
        imports.maps.contains(word)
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
            config: false,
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
        && ((member && standard && getter(lang, word))
            || (!member && imports.functions.contains(word)))
    {
        i + 2
    } else {
        return None;
    };
    Some(Read {
        config: !environment && next != "(",
        name: key_at(code, at),
        kind: read_kind(code, at),
    })
}

pub(super) fn note(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    if file.file.class != PathClass::Product {
        return Ok(());
    }
    let code = Code::new(file);
    let imports = Imports::collect(&code);
    let mut closures = file.tree.closures.iter().peekable();
    let mut through = None;
    for (i, owner) in code.tokens_with_owner() {
        while let Some(c) = closures.next_if(|c| c.span.first <= i) {
            through = through.max(Some(c.span.last));
        }
        let Some(site) = read(&code, i, &imports, owner.unwrap_or(u32::MAX)) else {
            continue;
        };
        if code.is_test(i) {
            continue;
        }
        if !site.config && site.name.is_some_and(system) {
            notes.add(SYSTEM, code.line(i), None, 0)?;
            continue;
        }
        let row = owner.unwrap_or(u32::MAX);
        let kind = if through.is_some_and(|end| i <= end) {
            if site.kind == DEFAULT {
                DEFERRED_DEFAULT
            } else {
                DEFERRED
            }
        } else {
            site.kind
        };
        let kind = if site.config { kind | CONFIG } else { kind };
        notes.add(kind, code.line(i), site.name, i64::from(row))?;
    }
    Ok(())
}
