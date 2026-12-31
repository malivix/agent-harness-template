//! Read operations on the call itself. A key protects just the message that carries it.
use super::{COMMIT, FileText, Notes, Reason, SEND, UNCERTAIN};
use crate::engine::facts::ArgumentMark;
use crate::measures::marks::code::Code;

fn key(name: &str) -> bool {
    matches!(
        name,
        "idempotency_key"
            | "idempotencyKey"
            | "IdempotencyKey"
            | "deduplication_id"
            | "deduplicationId"
    )
}
fn receiver(word: &str) -> bool {
    matches!(
        word,
        "db" | "tx"
            | "txn"
            | "transaction"
            | "conn"
            | "connection"
            | "session"
            | "database"
            | "Tx"
            | "DB"
    )
}

fn present(word: &str) -> bool {
    !matches!(
        word,
        "None" | "null" | "nil" | "undefined" | "''" | "\"\"" | "," | "}" | ""
    )
}

fn protected(code: &Code<'_>, arg: &ArgumentMark) -> bool {
    let first = arg.value.first;
    let last = arg.value.last;
    if let Some(i) = arg.name {
        return key(code.text(i)) && present(code.text(first));
    }
    if first == last {
        return key(code.text(first));
    }
    let mut open = first;
    if code.text(open) == "&" {
        open += 1;
    }
    // An options literal may start with a type (including a qualified Go or Rust type).
    while open < last && code.text(open) != "{" {
        if code.kind(open) != crate::engine::facts::TokenKind::Name
            && !matches!(code.text(open), "." | "::")
        {
            return false;
        }
        open += 1;
    }
    if open >= last || code.close(open) != last {
        return false;
    }
    let mut i = open + 1;
    while i < last {
        if (i == open + 1 || code.text(i - 1) == ",") && key(code.text(i).trim_matches(['\'', '"']))
        {
            match code.text(i + 1) {
                ":" if present(code.text(i + 2)) => return true,
                "," | "}" if code.text(i) == code.text(i).trim_matches(['\'', '"']) => return true,
                _ => {}
            }
        }
        i = code.close(i) + 1;
    }
    false
}

fn transaction(code: &Code<'_>, sql: &ArgumentMark) -> Option<u16> {
    let text = code.text(sql.value.first);
    if sql.value.first != sql.value.last || !text.starts_with(['\'', '"', '`']) {
        return Some(UNCERTAIN);
    }
    text.trim_matches(['\'', '"', '`', ';', ' '])
        .eq_ignore_ascii_case("commit")
        .then_some(COMMIT)
}
pub(in crate::measures::security) fn note(
    file: &FileText<'_>,
    notes: &mut Notes<'_>,
) -> Result<(), Reason> {
    let code = Code::new(file);
    for (row, call) in (0u32..).zip(&file.tree.calls) {
        let Some(_function) = call.function else {
            continue;
        };
        let path = call.callee.of(&file.tree.segments);
        let Some((&last, earlier)) = path.split_last() else {
            continue;
        };
        let name = code.text(last);
        let db = earlier
            .last()
            .is_some_and(|&index| receiver(code.text(index)));
        let arguments = call.arguments.of(&file.tree.arguments);
        let effect = match name {
            "commit" | "Commit" if db => COMMIT,
            "execute" | "Exec" | "exec" if db => {
                let Some(effect) = arguments.first().and_then(|arg| transaction(&code, arg)) else {
                    continue;
                };
                effect
            }
            "send_mail" | "sendMail" | "SendMail" | "send_email" | "sendEmail" | "SendEmail"
            | "send_message" | "sendMessage" | "SendMessage" | "publish" | "Publish"
            | "enqueue" | "Enqueue" => {
                if arguments.iter().any(|arg| protected(&code, arg)) {
                    continue;
                }
                SEND
            }
            _ => continue,
        };
        notes.add(
            if call.is_partial { UNCERTAIN } else { effect },
            row,
            None,
            0,
        )?;
    }
    Ok(())
}
