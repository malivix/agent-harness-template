//! LCOV: `SF:<path>`, then the records of the file up to `end_of_record`.
//!
//! | Record | Means |
//! | --- | --- |
//! | `DA:<line>,<count>` | a line |
//! | `BRDA:<line>,<block>,<branch>,<count>` | a way out of a decision |
//! | `FN:<line>[,<last line>],<name>` and `FNDA:<count>,<name>` | a function |
//! | `FNL:<number>,<line>[,<last line>]` and `FNA:<number>,<count>,<name>` | the same since LCOV 2.2 |

use std::collections::HashMap;

use super::ran_lines::{RanLines, has_run, line_number};
use super::report_root::ReportRoot;
use crate::engine::answer::Reason;

/// Names and sums that no row needs.
const OTHER: &[&str] = &[
    "TN", "VER", "FNF", "FNH", "BRF", "BRH", "LF", "LH", "MCDC", "MCF", "MCH",
];

/// The file that is open.
#[derive(Debug)]
struct Open<'a> {
    file: RanLines,
    /// It belongs to the project.
    is_ours: bool,
    /// The first line of each function, by its name or number. `None` when two have one name.
    starts: HashMap<&'a str, Option<u32>>,
}

impl<'a> Open<'a> {
    fn new(path: Option<String>) -> Self {
        Self {
            is_ours: path.is_some(),
            file: RanLines {
                path: path.unwrap_or_default(),
                ..RanLines::default()
            },
            starts: HashMap::new(),
        }
    }

    /// Takes one record, or says that nobody knows its key.
    fn add(&mut self, key: &str, value: &'a str) -> Result<(), Reason> {
        let pair = |text: &'a str| text.split_once(',').ok_or(Reason::ReportCut);
        let first = |text: &'a str| line_number(text.split(',').next().unwrap_or_default());
        match key {
            "DA" => {
                let (line, count) = pair(value)?;
                // A checksum can follow.
                let ran = has_run(count.split(',').next().unwrap_or_default())?;
                *self.file.line(line_number(line)?) |= ran;
            }
            "BRDA" => {
                let (line, rest) = pair(value)?;
                let (name, count) = rest.rsplit_once(',').ok_or(Reason::ReportCut)?;
                // `-` says that the decision itself never ran.
                let ran = count != "-" && has_run(count)?;
                let way = (line_number(line)?, name.to_owned());
                *self.file.branches.entry(way).or_default() |= ran;
            }
            "FN" => {
                let (_, name) = value.rsplit_once(',').ok_or(Reason::ReportCut)?;
                self.start(name, first(value)?);
            }
            "FNL" => {
                let (number, lines) = pair(value)?;
                self.start(number, first(lines)?);
            }
            "FNDA" => {
                let (count, name) = pair(value)?;
                let ran = has_run(count)?;
                if let Some(own) = self.function(name) {
                    *own |= ran;
                }
            }
            "FNA" => {
                let (number, rest) = pair(value)?;
                let ran = has_run(pair(rest)?.0)?;
                if let Some(own) = self.function(number) {
                    *own |= ran;
                }
            }
            _ if OTHER.contains(&key) => {}
            _ => return Err(Reason::UnknownForm),
        }
        Ok(())
    }

    fn start(&mut self, name: &'a str, line: u32) {
        let known = self.starts.entry(name).or_insert(Some(line));
        if *known != Some(line) {
            *known = None;
        }
    }

    /// Whether the function with this name or number ran. `None` when nobody knows where it is.
    fn function(&mut self, name: &str) -> Option<&mut bool> {
        let line = (*self.starts.get(name)?)?;
        Some(self.file.functions.entry(line).or_default())
    }
}

/// The files of the project in the report.
///
/// # Errors
///
/// [`Reason::ReportCut`] for a report that ends inside of a file or has no file, and
/// [`Reason::UnknownForm`] for one with other words.
pub(super) fn read(text: &str, place: &ReportRoot) -> Result<Vec<RanLines>, Reason> {
    let mut files = Vec::new();
    let mut open: Option<Open<'_>> = None;
    let mut has_end = false;
    for line in text
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
    {
        if line == "end_of_record" {
            let own = open.take().ok_or(Reason::ReportCut)?;
            files.extend(own.is_ours.then_some(own.file));
            has_end = true;
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            // The first line tells another form from a cut one.
            let is_other = !has_end && open.is_none();
            return Err(if is_other {
                Reason::UnknownForm
            } else {
                Reason::ReportCut
            });
        };
        match &mut open {
            None if key == "SF" => open = Some(Open::new(place.path_of(value))),
            Some(_) if key == "SF" => return Err(Reason::ReportCut),
            Some(own) => own.add(key, value)?,
            None if OTHER.contains(&key) => {}
            None => return Err(Reason::UnknownForm),
        }
    }
    if open.is_some() || !has_end {
        return Err(Reason::ReportCut);
    }
    Ok(files)
}
