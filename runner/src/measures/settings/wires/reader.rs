//! Known argument positions for readers and writers. No payloads are kept.
use super::{FileText, Kind, Notes, QUERY, Reason, START, Side};
use crate::engine::facts::PathClass;
use crate::measures::marks::code::Code;
use Kind::{Cache, Column, Event, Flag, Permission, Route, Setting, Table, Topic, Translation};
use Side::{Read, Write};

fn call(owner: &str, word: &str) -> Option<(Kind, Side)> {
    let pair = match (owner, word) {
        (
            "cache" | "redis" | "memcache" | "storecache",
            "set" | "put" | "insert" | "setex" | "add",
        )
        | (_, "cacheset" | "setcache" | "writecache") => (Cache, Write),
        ("cache" | "redis" | "memcache" | "storecache", "get" | "lookup" | "fetch" | "has")
        | (_, "cacheget" | "getcache" | "readcache") => (Cache, Read),
        ("events" | "event" | "emitter" | "eventbus", "publish" | "dispatch" | "send")
        | (_, "emit" | "emitevent" | "dispatchevent" | "triggerevent") => (Event, Write),
        ("events" | "event" | "emitter" | "eventbus", "subscribe" | "listen" | "listenfor")
        | (_, "on" | "once" | "addeventlistener" | "onevent" | "addlistener") => (Event, Read),
        (_, "publish" | "publishmessage" | "publishtopic" | "produce")
        | ("kafka" | "broker" | "bus" | "producer" | "queue", "send" | "push") => (Topic, Write),
        (_, "subscribe" | "subscribeto" | "subscribetopic" | "consume")
        | ("kafka" | "broker" | "bus" | "consumer" | "queue", "listen" | "receive" | "pull") => {
            (Topic, Read)
        }
        (
            "permissions" | "permission" | "auth" | "acl",
            "grant" | "allow" | "register" | "define",
        )
        | (_, "grantpermission" | "registerpermission" | "definepermission") => (Permission, Write),
        (
            "permissions" | "permission" | "auth" | "acl",
            "check" | "can" | "has" | "require" | "allows",
        )
        | (_, "haspermission" | "requirepermission" | "checkpermission" | "can") => {
            (Permission, Read)
        }
        (_, "translate" | "gettext" | "tr" | "t") => (Translation, Read),
        (_, "addtranslation" | "registertranslation" | "settranslation") => (Translation, Write),
        (
            "flags" | "features" | "featureflags" | "toggles",
            "set" | "enable" | "define" | "register" | "add",
        )
        | (_, "defineflag" | "registerflag" | "setflag") => (Flag, Write),
        (
            "flags" | "features" | "featureflags" | "toggles",
            "enabled" | "isenabled" | "get" | "active" | "ison" | "has",
        )
        | (_, "featureenabled" | "isfeatureenabled" | "flagenabled" | "isflagenabled") => {
            (Flag, Read)
        }
        (
            "app" | "router" | "routes" | "server" | "mux" | "api",
            "get" | "post" | "put" | "delete" | "patch" | "route" | "handle" | "handlefunc"
            | "addroute",
        )
        | (_, "route" | "addroute" | "handlefunc") => (Route, Write),
        (
            "client" | "http" | "requests" | "axios" | "httpx",
            "get" | "post" | "put" | "delete" | "patch",
        )
        | (_, "fetch" | "callroute") => (Route, Read),
        (
            "config" | "cfg" | "settings" | "viper" | "environ",
            "set" | "setdefault" | "put" | "insert",
        )
        | (_, "setenv" | "setvar" | "putenv" | "setconfig") => (Setting, Write),
        ("config" | "cfg" | "settings" | "viper", "get" | "getstring" | "getbool" | "getint")
        | (_, "getconfig" | "readconfig") => (Setting, Read),
        (_, "createtable" | "writetable") => (Table, Write),
        (_, "readtable" | "fromtable") => (Table, Read),
        (_, "readcolumn") => (Column, Read),
        (_, "writecolumn") => (Column, Write),
        _ => return None,
    };
    Some(pair)
}

fn literal<'a>(code: &Code<'a>, at: u32) -> Option<&'a str> {
    let name = super::super::inputs::argument(code, at)?;
    (!name.contains(['\\', '$', '{', '}'])).then_some(name)
}
fn save(
    code: &Code<'_>,
    at: u32,
    (kind, side): (Kind, Side),
    key: Option<&str>,
    notes: &mut Notes<'_>,
) -> Result<(), Reason> {
    if kind == Route && key.is_some_and(|s| !s.starts_with('/')) {
        return Ok(());
    }
    let n = START + 2 * (kind as u16) + u16::from(side == Write);
    let key = key.filter(|s| super::identifier(s));
    notes.add(n, code.line(at), key, 0)
}
fn sql(code: &Code<'_>, at: u32, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let token = at + 2;
    let Some(text) = literal(code, token) else {
        return notes.add(QUERY, code.line(at), None, 0);
    };
    let start = code.start(token) + 1;
    let len = u32::try_from(text.len()).map_err(|_size| Reason::TooLarge)?;
    // Re-read the range only when the row runs. Never intern statement text.
    notes.add(
        QUERY,
        code.line(at),
        None,
        (i64::from(start) << 32) | i64::from(len),
    )
}

fn command(group: &str, word: &str) -> bool {
    matches!(
        group,
        "cli" | "parser" | "program" | "app" | "command" | "subparsers"
    ) && matches!(word, "command" | "subcommand" | "addparser" | "addcommand")
}

pub(super) fn read<const SURFACE: bool>(
    file: &FileText<'_>,
    notes: &mut Notes<'_>,
) -> Result<(), Reason> {
    if file.file.class != PathClass::Product {
        return Ok(());
    }
    let code = Code::new(file);
    // Method declarations in structural interfaces also look like calls.
    let declared = file
        .tree
        .functions
        .iter()
        .map(|f| f.name)
        .collect::<std::collections::HashSet<_>>();
    for at in 0..code.len() {
        if !code.is_name(at) || code.is_test(at) {
            continue;
        }
        let name = code.text(at);
        let prev = code.text(at.wrapping_sub(1));
        let next = code.text(at + 1);
        if matches!(prev, "fn" | "func" | "def" | "function" | "class") {
            continue;
        }
        let owner = if matches!(prev, "." | "::" | "?.") {
            code.text(at.wrapping_sub(2))
        } else {
            ""
        };
        if next == "["
            && matches!(name, "environ" | "env" | "config" | "settings" | "cfg")
            && code.text(code.close(at + 1) + 1) == "="
        {
            save(&code, at, (Setting, Write), literal(&code, at + 2), notes)?;
        }
        if owner == "env" && next == "=" && code.text(at.wrapping_sub(4)) == "process" {
            save(&code, at, (Setting, Write), Some(name), notes)?;
        }
        if next != "(" || declared.contains(&at) {
            continue;
        }
        let word = name.to_ascii_lowercase().replace('_', "");
        let group = owner.to_ascii_lowercase().replace('_', "");
        if matches!(
            word.as_str(),
            "execute" | "query" | "exec" | "queryrow" | "executemany"
        ) && matches!(
            group.as_str(),
            "db" | "cursor" | "sql" | "conn" | "connection" | "tx" | "pool"
        ) {
            sql(&code, at, notes)?;
        } else if SURFACE && command(&group, &word) {
            let key = literal(&code, at + 2).filter(|value| super::identifier(value));
            notes.add(super::COMMAND, code.line(at), key, 0)?;
        } else if let Some((kind, side)) = call(&group, &word) {
            let key = literal(&code, at + 2);
            if SURFACE
                && kind == Route
                && side == Write
                && matches!(word.as_str(), "get" | "post" | "put" | "delete" | "patch")
            {
                let route = key
                    .filter(|path| path.starts_with('/') && super::identifier(path))
                    .map(|path| format!("{} {path}", word.to_ascii_uppercase()));
                notes.add(
                    START + 2 * (Route as u16) + 1,
                    code.line(at),
                    route.as_deref(),
                    0,
                )?;
            } else {
                save(&code, at, (kind, side), key, notes)?;
            }
        }
    }
    Ok(())
}
