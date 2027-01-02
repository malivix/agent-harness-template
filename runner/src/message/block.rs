//! The `Block` type of the `message` module, in its own file (CODE-13).

use super::clean::{brief, name, short};
use super::shape::{NAMES, Shape};
use super::{Level, Problem, count};
use crate::checks::mutants;

/// The problems of one check, in the order found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
    /// Whether they block.
    pub level: Level,
    /// The problems.
    pub problems: Vec<Problem>,
    /// What many of them are together, such as `25 places repeat other code`.
    pub together: Option<String>,
    /// Where all of them are, for those that are not shown.
    pub log: Option<String>,
    /// Facts about the check, such as that it ran twice.
    pub notes: Vec<String>,
    /// What to do about all problems.
    pub helps: Vec<String>,
    /// The problems belong together and have one help, so nothing stands between them.
    pub is_close: bool,
}

impl Block {
    /// Leave space for the result, rerun help and at least one cause per remaining check.
    pub(crate) fn early(&self, prefix: &[String], remaining: usize) -> Option<Vec<String>> {
        // Leave room for a heading, the first place and a count per group.
        // When space is tight the verdict still gives each failed check's total.
        // Reserve a full fact, a short location and the log reference too.
        let rows = prefix.len() + 4 + remaining.saturating_mul(3);
        let bytes = prefix.iter().map(|line| line.len() + 1).sum::<usize>()
            + 500
            + remaining.saturating_mul(super::clean::FACT_BYTES + 600);
        for shape in Shape::ALL {
            let mut lines = Vec::new();
            if !prefix.is_empty() && shape < Shape::NoHelp {
                lines.push(String::new());
            }
            lines.extend(self.lines(shape));
            let text = crate::checks::secrets::hidden(&lines.join("\n"));
            if shape == Shape::SharedLog
                || (rows + lines.len() <= super::RUN_LINES && bytes + text.len() < super::RUN_BYTES)
            {
                return Some(text.lines().map(str::to_owned).collect());
            }
        }
        None
    }

    /// A block of `problems` that fail the run.
    #[must_use]
    pub fn error(problems: Vec<Problem>) -> Self {
        Self {
            problems,
            ..Self::default()
        }
    }

    /// The most problems that `shape` shows. One more is shown too: a line about it takes as much
    /// room.
    fn most(&self, shape: Shape) -> usize {
        let check = self.problems.first().and_then(|one| one.check.as_deref());
        match self.level {
            // Somebody asked for them, and each is a test to write.
            Level::Warning if check == Some(mutants::ID) && shape <= Shape::Tight => 10,
            Level::Warning if check == Some(mutants::ID) && shape == Shape::FewPlaces => 5,
            Level::Error if shape >= Shape::FirstOnly => 1,
            Level::Error => 6,
            Level::Warning if shape >= Shape::FewPlaces => 1,
            Level::Warning => 3,
        }
    }

    pub(super) fn lines(&self, shape: Shape) -> Vec<String> {
        if self.problems.len() > 1
            && self
                .problems
                .first()
                .is_some_and(|one| one.check.as_deref() == Some("protected-diff"))
        {
            return self.protected(shape);
        }
        self.render(shape)
    }

    /// Show a representative path for each action. An owner review cannot
    /// take the place of removing a local file from the change.
    fn protected(&self, shape: Shape) -> Vec<String> {
        let mut groups: Vec<Self> = Vec::new();
        for problem in &self.problems {
            let same = groups.iter_mut().find(|group| {
                group
                    .problems
                    .first()
                    .is_some_and(|first| first.helps == problem.helps)
            });
            if let Some(group) = same {
                group.problems.push(problem.clone());
            } else {
                groups.push(Self {
                    level: self.level,
                    problems: vec![problem.clone()],
                    log: self.log.clone(),
                    ..Self::default()
                });
            }
        }
        if let Some(last) = groups.last_mut() {
            last.notes.clone_from(&self.notes);
            last.helps.clone_from(&self.helps);
        }
        groups
            .iter()
            .flat_map(|group| group.render(shape))
            .collect()
    }

    fn render(&self, shape: Shape) -> Vec<String> {
        if let [one] = &self.problems[..]
            && !(self.notes.is_empty() && self.helps.is_empty())
        {
            // What is about the check is about its only problem, and a help stays last.
            let mut one = one.clone();
            one.notes.extend(self.notes.iter().cloned());
            one.helps.extend(self.helps.iter().cloned());
            let block = Self {
                problems: vec![one],
                notes: Vec::new(),
                helps: Vec::new(),
                ..self.clone()
            };
            return block.lines(shape);
        }
        let all = self.problems.len();
        let most = self.most(shape);
        let shown = if most > 1 && all == most + 1 {
            all
        } else {
            most.min(all)
        };
        let shown = &self.problems[..shown];
        let protected = all > 1
            && self
                .problems
                .first()
                .is_some_and(|one| one.check.as_deref() == Some("protected-diff"));
        let is_group =
            all > self.most(Shape::Full) || (protected && !self.common_helps().is_empty());
        let mut lines = if is_group {
            self.group(shown)
        } else {
            self.singly(shown, shape)
        };
        let more = all - shown.len();
        if more > 0 && shape < Shape::SharedLog {
            let more = super::grouped(more);
            let more = match &self.log {
                Some(log) => format!("  = note: {more} more: {}", short(log)),
                None => format!("  = note: {more} more"),
            };
            // The help stays last.
            let helps = lines.iter().rev();
            let helps = helps.take_while(|line| line.starts_with("  = help: "));
            let at = lines.len() - helps.count();
            lines.splice(at..at, [more]);
        }
        let edge = shown
            .last()
            .map_or_else(|| "  ".to_owned(), |one| edge(one, shape));
        let edge = if is_group { "  " } else { &edge };
        if shape < Shape::NoReasons {
            let notes = self.notes.iter();
            lines.extend(notes.map(|note| format!("{edge}= note: {}", short(note))));
        }
        if shape < Shape::NoHelp {
            let common = self.common_helps().iter().filter(|_| is_group);
            let helps = common.chain(&self.helps);
            lines.extend(helps.map(|help| format!("{edge}= help: {}", short(help))));
        }
        lines
    }

    /// The helps that every problem has.
    fn common_helps(&self) -> &[String] {
        let common = self.problems.first().map_or(&[][..], |one| &one.helps[..]);
        if self.problems.iter().all(|one| one.helps == common) {
            common
        } else {
            &[]
        }
    }

    /// One line for all, and one for each place.
    fn group(&self, shown: &[Problem]) -> Vec<String> {
        let all = &self.problems;
        let first = all.first().map_or("", |one| one.fact.as_str());
        let is_same = all
            .iter()
            .all(|one| one.fact == first && one.place.is_some());
        let head = match &self.together {
            Some(together) => together.clone(),
            None if is_same => format!("{first} in {}", count(all.len(), "place")),
            None => count(all.len(), "finding"),
        };
        let place = |one: &Problem| match &one.place {
            Some(place) if is_same => format!("  --> {}", place.text()),
            Some(place) => format!("  --> {}: {}", place.text(), short(&one.fact)),
            None => format!("  | {}", short(&one.fact)),
        };
        let check = all.first().and_then(|one| one.check.as_deref());
        std::iter::once(self.head(check, &head))
            .chain(shown.iter().map(place))
            .collect()
    }

    fn head(&self, check: Option<&str>, fact: &str) -> String {
        let word = self.level.word();
        match check {
            Some(check) => format!("{word}[{}]: {}", super::plain(check), short(fact)),
            None => format!("{word}: {}", short(fact)),
        }
    }

    fn singly(&self, shown: &[Problem], shape: Shape) -> Vec<String> {
        let is_close = self.is_close || shape > Shape::Full;
        let mut lines = Vec::new();
        for (at, problem) in shown.iter().enumerate() {
            if at > 0 && !is_close {
                lines.push(String::new());
            }
            lines.extend(self.one(problem, shape));
            // An equal line stands once, after the last problem that has it.
            let later = shown.get(at + 1..).filter(|_| is_close).unwrap_or(&[]);
            let edge = edge(problem, shape);
            if shape < Shape::NoReasons {
                let notes = problem.notes.iter();
                let notes = notes.filter(|note| !later.iter().any(|one| one.notes.contains(note)));
                lines.extend(notes.map(|note| format!("{edge}= note: {}", short(note))));
            }
            if shape < Shape::NoHelp {
                let helps = problem.helps.iter();
                let helps = helps.filter(|help| !later.iter().any(|one| one.helps.contains(help)));
                lines.extend(helps.map(|help| format!("{edge}= help: {}", short(help))));
            }
        }
        lines
    }

    /// The fact, the place and what the tool printed.
    fn one(&self, problem: &Problem, shape: Shape) -> Vec<String> {
        let cause = telling(problem).filter(|_| shape >= Shape::NoReasons);
        let fact = match cause {
            Some(cause) => format!("{}{cause}", problem.fact),
            None => problem.fact.clone(),
        };
        let mut lines = vec![self.head(problem.check.as_deref(), &fact)];
        if let Some(place) = &problem.place {
            let margin = edge(problem, shape);
            let margin = margin.strip_suffix(' ').unwrap_or(&margin);
            // Without a source line two spaces are enough.
            let margin = if margin.len() < 2 { "  " } else { margin };
            lines.push(format!("{margin}--> {}", place.text()));
        }
        lines.extend(excerpt(problem, shape));
        if shape >= Shape::NoReasons {
            lines.extend(problem.lists.iter().filter_map(first_name));
            return lines;
        }
        lines.extend(problem.quote.iter().map(|line| {
            let line = format!("  | {}", short(line));
            line.trim_end().to_owned()
        }));
        for (title, names) in &problem.lists {
            lines.push(format!("  {}:", short(title)));
            let shown = names.iter().take(NAMES);
            lines.extend(shown.map(|one| format!("    {}", name(one))));
            if let Some(more) = names.len().checked_sub(NAMES).filter(|more| *more > 0) {
                lines.push(format!("    and {}", super::grouped(more) + " more"));
            }
        }
        lines
    }
}

/// The line number and the text of the place of `problem`, when `shape` shows them.
fn source(problem: &Problem, shape: Shape) -> Option<(u32, &str)> {
    let line = problem.place.as_ref()?.line?;
    let text = problem.source.as_deref()?;
    (shape == Shape::Full).then_some((line, text))
}

/// The spaces before `= note`: under the frame of a source line, else two.
fn edge(problem: &Problem, shape: Shape) -> String {
    let width = source(problem, shape).map_or(1, |(line, _)| line.to_string().len());
    " ".repeat(width + 1)
}

/// The source line in its frame, with a mark below the part that is meant.
fn excerpt(problem: &Problem, shape: Shape) -> Vec<String> {
    let Some((line, text)) = source(problem, shape) else {
        return Vec::new();
    };
    let edge = edge(problem, shape);
    // The mark below needs the same tabs.
    let text: Vec<String> = text.split('\t').map(short).collect();
    let text = text.join("\t");
    let mut lines = vec![format!("{edge}|"), format!("{line} | {text}")];
    let columns = problem.place.as_ref().and_then(|place| place.columns);
    if let Some((first, last)) = columns {
        let before = usize::try_from(first.saturating_sub(1)).unwrap_or(0);
        let length = usize::try_from(last.saturating_sub(first)).unwrap_or(0) + 1;
        let space = |char: char| if char == '\t' { '\t' } else { ' ' };
        let start: String = text.chars().take(before).map(space).collect();
        let room = text.chars().count().saturating_sub(before);
        lines.push(format!(
            "{edge}| {start}{}",
            "^".repeat(length.min(room.max(1)))
        ));
    }
    lines
}

/// The line of the quoted output that says most about the cause, for a run without room for all of
/// it: the first error, else the last line.
fn telling(problem: &Problem) -> Option<String> {
    let is_error = |line: &&String| {
        let line = super::plain(line).trim().to_ascii_lowercase();
        line.starts_with("error") || line.contains("error: ")
    };
    let mut quote = problem.quote.iter();
    if let Some(line) = quote.clone().find(is_error) {
        return Some(format!(": {}", brief(line.trim())));
    }
    let last = brief(quote.next_back()?.trim());
    Some(format!("; it printed last: {last}"))
}

/// The first name of a list, which stays as the first place of other problems does, and how many
/// there are.
fn first_name((title, names): &(String, Vec<String>)) -> Option<String> {
    let first = names.first()?;
    let all = match names.len() {
        1 => String::new(),
        all => format!(", first of {}", super::grouped(all)),
    };
    Some(format!("  {}{all}: {}", short(title), name(first)))
}
