//! `harness owner-queue add|list|ask`: the owner queue of design D-6, `docs/owner-queue.md`.
//!
//! - `add --item "<text>" --why "<text>" --proposed "<text>" [--blocks "<text>"]` adds one T3
//!   row to the Open table with the next free `OQ-NNN` (IDs are never reused) and records an
//!   `owner-item` in the ledger. A T4 act is never queued: it is the owner's alone.
//! - `list` prints the open rows.
//! - `ask` prints **one** consolidated question that lists every open row, and records a
//!   `question` in the ledger. With no open row it asks nothing.
//!
//! The page and its tables are the template's `docs/owner-queue.md`; a missing page is created
//! with the same two tables.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::Report;
use crate::exit::{ExitCode, HarnessError};
use crate::ledger::{self, Class, Entry};

/// The page, relative to the root.
pub(super) const FILE: &str = "docs/owner-queue.md";

pub(super) const USAGE: &str = "usage: harness owner-queue add --item \"<text>\" --why \"<text>\" \
                     --proposed \"<text>\" [--blocks \"<text>\"] | list | ask";

const OPEN: &str = "## Open";
const ANSWERED: &str = "## Answered";
const HEADER: &str = "| ID | Date | Item | Tier | Why | Proposed answer | Blocks |";

/// The page written when there is none.
const NEW_PAGE: &str = "# Owner queue\n\nEvery item that waits for the owner (design D-6). \
Agents add T3 items with `harness owner-queue add` and ask one consolidated question with \
`harness owner-queue ask`.\n\n## Open\n\n| ID | Date | Item | Tier | Why | Proposed answer | \
Blocks |\n| --- | --- | --- | --- | --- | --- | --- |\n\n## Answered\n\n| ID | Date answered | \
Item | Owner's answer |\n| --- | --- | --- | --- |\n";

/// One open row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Item {
    /// `OQ-NNN`.
    pub(super) id: String,
    /// The cells after the ID, in table order.
    pub(super) cells: Vec<String>,
}

/// The new row's text, before it gets an ID and a date.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct NewItem {
    item: String,
    why: String,
    proposed: String,
    blocks: String,
}

fn usage(text: &str) -> HarnessError {
    HarnessError::Usage(format!("{text}\n{USAGE}"))
}

fn root() -> Result<PathBuf, HarnessError> {
    if let Some(root) = std::env::current_dir()
        .ok()
        .and_then(|here| crate::workspace::root_of(&here))
    {
        return Ok(root);
    }
    crate::repo::toplevel()
}

/// Runs the command.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    let root = root()?;
    let now = crate::clock::now();
    let vars: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    let report = match args.split_first() {
        Some((verb, rest)) if verb == "add" => add(&root, &parse_add(rest)?, now)?,
        Some((verb, [])) if verb == "list" => list(&root),
        Some((verb, [])) if verb == "ask" => ask(&root),
        _ => return Err(usage("unknown owner-queue command")),
    };
    if let Some((class, summary)) = ledger_event(args, &report) {
        let mut entry = Entry::new("owner", "owner-queue", class, now);
        entry.repo = ledger::repo_name(&root);
        entry.session = ledger::session_of(&vars);
        entry.summary = summary;
        // The ledger is a report: a write fault never changes the queue.
        let _ignored = ledger::append(&ledger::root_for(&root), &entry).is_ok();
    }
    Ok(report)
}

/// The ledger record an `add` or a real `ask` makes.
fn ledger_event(args: &[String], report: &Report) -> Option<(Class, String)> {
    let first = report.lines.first()?.clone();
    match args.first().map(String::as_str) {
        Some("add") => Some((Class::OwnerItem, first)),
        Some("ask") if report.lines.len() > 1 => Some((
            Class::Question,
            format!("asked about {} open items", report.lines.len() - 2),
        )),
        _ => None,
    }
}

fn parse_add(args: &[String]) -> Result<NewItem, HarnessError> {
    let mut new = NewItem::default();
    let mut words = args.iter();
    while let Some(flag) = words.next() {
        let value = words
            .next()
            .ok_or_else(|| usage(&format!("`{flag}` needs a value")))?;
        let value = cell(value);
        match flag.as_str() {
            "--item" => new.item = value,
            "--why" => new.why = value,
            "--proposed" => new.proposed = value,
            "--blocks" => new.blocks = value,
            "--tier" if value == "T3" => {}
            "--tier" => {
                return Err(usage(
                    "only T3 items are queued; a T4 act is the owner's alone and never queued",
                ));
            }
            other => return Err(usage(&format!("unknown flag `{other}`"))),
        }
    }
    if new.item.is_empty() || new.why.is_empty() || new.proposed.is_empty() {
        return Err(usage("`add` needs --item, --why and --proposed"));
    }
    if new.blocks.is_empty() {
        "nothing".clone_into(&mut new.blocks);
    }
    Ok(new)
}

/// `text` as one table cell: one line, with `|` escaped.
fn cell(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('|', "\\|")
}

fn read_page(root: &Path) -> String {
    std::fs::read_to_string(root.join(FILE)).unwrap_or_else(|_| NEW_PAGE.to_owned())
}

/// The open rows of `page`.
#[must_use]
pub(super) fn open_items(page: &str) -> Vec<Item> {
    let Some(start) = page.find(OPEN) else {
        return Vec::new();
    };
    let section = &page[start..];
    let section = section
        .find(ANSWERED)
        .map_or(section, |end| &section[..end]);
    section
        .lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("| OQ-")?;
            let cells: Vec<String> = rest
                .trim_end_matches('|')
                .split(" | ")
                .map(|cell| cell.trim().to_owned())
                .collect();
            let (number, others) = cells.split_first()?;
            Some(Item {
                id: format!("OQ-{number}"),
                cells: others.to_vec(),
            })
        })
        .collect()
}

/// The next free ID: one past the highest `OQ-NNN` anywhere on the page.
fn next_id(page: &str) -> String {
    let highest = page
        .match_indices("OQ-")
        .filter_map(|(at, _)| {
            let digits: String = page[at + 3..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            digits.parse::<u32>().ok()
        })
        .max()
        .unwrap_or(0);
    format!("OQ-{:03}", highest + 1)
}

fn add(root: &Path, new: &NewItem, now: u64) -> Result<Report, HarnessError> {
    let page = read_page(root);
    let id = next_id(&page);
    let date = crate::clock::utc_time(now)
        .chars()
        .take(10)
        .collect::<String>();
    let row = format!(
        "| {id} | {date} | {} | T3 | {} | **Proposed**: {} | {} |",
        new.item, new.why, new.proposed, new.blocks
    );
    let updated = insert_row(&page, &row).ok_or_else(|| HarnessError::Config {
        path: root.join(FILE),
        line: None,
        message: format!("no `{OPEN}` table with the header `{HEADER}`"),
    })?;
    let path = root.join(FILE);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| write_error(&path, &error))?;
    }
    std::fs::write(&path, updated).map_err(|error| write_error(&path, &error))?;
    Ok(Report {
        lines: vec![format!("owner-queue: added {id}: {}", new.item)],
        code: ExitCode::Success,
    })
}

fn write_error(path: &Path, error: &std::io::Error) -> HarnessError {
    HarnessError::Environment {
        what: format!("cannot write {}: {error}", path.display()),
        install: "check that docs/ is writable".to_owned(),
    }
}

/// `page` with `row` after the last row of the Open table.
fn insert_row(page: &str, row: &str) -> Option<String> {
    let start = page.find(OPEN)?;
    let header = start + page[start..].find(HEADER)?;
    let mut at = header;
    let mut lines = page[header..].split_inclusive('\n');
    for line in lines.by_ref() {
        if !line.starts_with('|') {
            break;
        }
        at += line.len();
    }
    let before = &page[..at];
    let joiner = if before.ends_with('\n') { "" } else { "\n" };
    Some(format!("{before}{joiner}{row}\n{}", &page[at..]))
}

fn list(root: &Path) -> Report {
    let items = open_items(&read_page(root));
    let mut lines: Vec<String> = items
        .iter()
        .map(|item| format!("{} {}", item.id, item.cells.join(" | ")))
        .collect();
    lines.push(format!("owner-queue: {} open", items.len()));
    Report {
        lines,
        code: ExitCode::Success,
    }
}

/// The one consolidated question (design D-6): every open item, each with the agent's proposed
/// answer, in one message.
fn ask(root: &Path) -> Report {
    let items = open_items(&read_page(root));
    if items.is_empty() {
        return Report {
            lines: vec!["owner-queue: nothing open; no question".to_owned()],
            code: ExitCode::Success,
        };
    }
    let mut lines = vec![format!(
        "Question for the owner ({} items in {FILE}): may I go ahead with each proposed answer \
         below? Reply per ID with yes, no or a changed answer.",
        items.len()
    )];
    for item in &items {
        let text = item.cells.get(1).map_or("", String::as_str);
        let proposed = item.cells.get(4).map_or("", String::as_str);
        let blocks = item.cells.get(5).map_or("", String::as_str);
        lines.push(format!(
            "- {}: {text}; {proposed}; blocks: {blocks}",
            item.id
        ));
    }
    lines.push("Until you answer, I keep working on tasks these items do not block.".to_owned());
    Report {
        lines,
        code: ExitCode::Success,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|word| (*word).to_owned()).collect()
    }

    fn new(item: &str) -> NewItem {
        parse_add(&words(&[
            "--item",
            item,
            "--why",
            "a gate | threshold",
            "--proposed",
            "raise to 90",
        ]))
        .unwrap()
    }

    #[test]
    fn add_numbers_rows_and_ask_asks_once() {
        let fixture = Fixture::new("owner_queue_add_ask");
        add(fixture.root(), &new("raise coverage"), 1_795_000_000).unwrap();
        let second = add(fixture.root(), &new("accept ADR-0003"), 1_795_000_000).unwrap();
        assert_eq!(second.lines, ["owner-queue: added OQ-002: accept ADR-0003"]);
        let page = std::fs::read_to_string(fixture.root().join(FILE)).unwrap();
        let items = open_items(&page);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, "OQ-001");
        assert_eq!(items[0].cells[0], "2026-11-18");
        assert_eq!(items[0].cells[3], "a gate \\| threshold");
        let question = ask(fixture.root()).lines;
        assert_eq!(question.len(), 4, "{question:?}");
        assert!(question[0].starts_with("Question for the owner (2 items"));
        assert_eq!(question.iter().filter(|line| line.contains('?')).count(), 1);
        assert!(question[2].starts_with("- OQ-002: accept ADR-0003; **Proposed**: raise to 90"));
        assert!(page.find("OQ-002").unwrap() < page.find(ANSWERED).unwrap());
    }

    #[test]
    fn ids_are_never_reused_and_the_template_page_takes_rows() {
        let template = include_str!("../../../template/docs/owner-queue.md");
        let answered = format!("{template}| OQ-007 | 2026-12-01 | x | yes |\n");
        assert_eq!(next_id(&answered), "OQ-008");
        let updated = insert_row(&answered, "| OQ-008 | d | i | T3 | w | p | b |").unwrap();
        assert_eq!(open_items(&updated).len(), 1);
        assert_eq!(open_items(&updated)[0].id, "OQ-008");
    }

    #[test]
    fn ask_with_nothing_open_asks_nothing_and_t4_is_refused() {
        let fixture = Fixture::new("owner_queue_empty");
        assert_eq!(
            ask(fixture.root()).lines,
            ["owner-queue: nothing open; no question"]
        );
        parse_add(&words(&[
            "--item",
            "release",
            "--why",
            "w",
            "--proposed",
            "p",
            "--tier",
            "T4",
        ]))
        .unwrap_err();
        parse_add(&words(&["--item", "x"])).unwrap_err();
    }
}
