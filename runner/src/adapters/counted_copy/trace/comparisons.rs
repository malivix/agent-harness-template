//! An integer suite names one actual argument per completed test.
//! Check the relation against the observed branch without replaying code.
pub(super) mod ledger;
mod suite;
#[cfg(test)]
mod tests;

use super::{Reason, Report};
use crate::engine::facts::{KeptFunction, NodeKind, TokenKind};

#[derive(Debug)]
pub(in crate::adapters::counted_copy) struct Observation {
    pub line: u32,
    pub seen: u8,
    pub missing: u8,
    pub coverage: Result<suite::Coverage, Reason>,
    pub distance: Result<Option<(bool, u32)>, Reason>,
}

impl Observation {
    pub(in crate::adapters::counted_copy) fn result(
        &self,
        row: &str,
    ) -> Result<(u32, Option<String>), Reason> {
        Ok(match row {
            "boundary-coverage" => (u32::from(self.seen), None),
            "cell-table" => (u32::from(self.missing), None),
            "branch-distance" => match self.distance? {
                Some((side, steps)) => (steps, Some(side.to_string())),
                None => (0, None),
            },
            _ => return Err(Reason::UnknownForm),
        })
    }
}

struct Test<'a> {
    line: u32,
    op: &'a [u8],
    value: i32,
    reversed: bool,
    returns: [i32; 2],
}

fn integer(words: &[&[u8]]) -> Result<i32, Reason> {
    let (sign, n) = match words {
        [n] => ("", n),
        [b"-", n] => ("-", n),
        _ => return Err(Reason::UnknownForm),
    };
    if n.len() > 10 || !n.iter().all(u8::is_ascii_digit) {
        return Err(Reason::UnknownForm);
    }
    let n = std::str::from_utf8(n).map_err(|_error| Reason::UnknownForm)?;
    format!("{sign}{n}")
        .parse()
        .map_err(|_error| Reason::UnknownForm)
}

fn single(function: &KeptFunction) -> Result<Test<'_>, Reason> {
    use NodeKind::{Block, Condition, Function, If, Return};
    let nodes = &function.nodes;
    if nodes
        .iter()
        .map(|n| n.kind)
        .ne([Function, Block, If, Condition, Block, Return, Return])
    {
        return Err(Reason::UnknownForm);
    }
    relation(
        function,
        2,
        [
            literal(function, nodes[5].token + 1)?,
            literal(function, nodes[6].token + 1)?,
        ],
    )
}

pub(super) fn literal(function: &KeptFunction, first: u32) -> Result<i32, Reason> {
    let word = |i: u32| function.tokens.text(i, &function.text);
    let size = if word(first) == b"-" { 2 } else { 1 };
    if !matches!(word(first + size), b"" | b"\n" | b"}" | b";" | b"\r\n") {
        return Err(Reason::UnknownForm);
    }
    integer(&(first..first + size).map(word).collect::<Vec<_>>())
}

fn relation(function: &KeptFunction, offset: usize, returns: [i32; 2]) -> Result<Test<'_>, Reason> {
    let nodes = &function.nodes;
    let tokens = &function.tokens;
    let [param] = *function.parameters else {
        return Err(Reason::UnknownForm);
    };
    let word = |i: u32| tokens.text(i, &function.text);
    let at = nodes[offset].token;
    let mut start = at + 1;
    let mut end = nodes[offset + 2].token;
    if word(start) == b"(" && end > start && tokens.mate[start as usize] == end - 1 {
        start += 1;
        end -= 1;
    }
    if !(3..=4).contains(&end.saturating_sub(start)) {
        return Err(Reason::UnknownForm);
    }
    let matches = |i: u32| {
        tokens.kind[i as usize] == TokenKind::Name && tokens.value[i as usize] == param.number()
    };
    let (op, range, reversed) = if matches(start) {
        (start + 1, start + 2..end, false)
    } else if matches(end - 1) {
        (end - 2, start..end - 2, true)
    } else {
        return Err(Reason::UnknownForm);
    };
    let line = function.first_line - 1 + tokens.line_of(tokens.start[op as usize]);
    let value = integer(&range.map(word).collect::<Vec<_>>())?;
    Ok(Test {
        line,
        op: word(op),
        value,
        reversed,
        returns,
    })
}

impl Test<'_> {
    fn cells(&self) -> u8 {
        2 | u8::from(self.value > i32::MIN) | (u8::from(self.value < i32::MAX) << 2)
    }

    // Truth is constant within each open interval. Only its endpoint
    // adjacent to the literal can be closest to the opposite outcome.
    fn steps(&self, x: i32) -> Result<Option<u32>, Reason> {
        let taken = self.takes(x)?;
        let c = self.value;
        let mut nearest = None;
        for y in [c.checked_sub(1), Some(c), c.checked_add(1)]
            .into_iter()
            .flatten()
        {
            if self.takes(y)? != taken {
                nearest = Some(x.abs_diff(y).min(nearest.unwrap_or(u32::MAX)));
            }
        }
        Ok(nearest)
    }

    fn takes(&self, x: i32) -> Result<bool, Reason> {
        let (a, b) = if self.reversed {
            (self.value, x)
        } else {
            (x, self.value)
        };
        match self.op {
            b">" => Ok(a > b),
            b">=" => Ok(a >= b),
            b"<" => Ok(a < b),
            b"<=" => Ok(a <= b),
            b"==" | b"===" => Ok(a == b),
            b"!=" | b"!==" => Ok(a != b),
            _ => Err(Reason::UnknownForm),
        }
    }
}

pub(super) fn read(
    report: &Report,
    function: &KeptFunction,
    suite: &[u8],
    walks: &[Vec<usize>],
) -> Result<Vec<Observation>, Reason> {
    if report.comparison_suite.as_deref() != Some("integer-pairs-v1") {
        return Err(Reason::NotReported);
    }
    if suite.len() > 65536 || walks.len() > 256 {
        return Err(Reason::TooLarge);
    }
    let mut suite = suite::Suite::parse(suite)?;
    let coverage = suite.coverage();
    let cases = suite.cases;
    if cases.len() != walks.len() || cases.len() != report.original.tests.len() {
        return Err(Reason::ReportCut);
    }
    let test = single(function)?;
    let mut seen = 0;
    let mut missing = test.cells();
    let mut outcomes = 0u8;
    let mut nearest = None;
    for (i, [x, expected]) in cases.into_iter().enumerate() {
        let call = position(report, i, expected)?;
        let taken = test.takes(x)?;
        let path = if taken { [0, 1, 3] } else { [0, 2, 4] };
        if walks[call] != path || test.returns[usize::from(!taken)] != expected {
            return Err(Reason::ToolFailed);
        }
        missing &= !match x.cmp(&test.value) {
            std::cmp::Ordering::Less => 1,
            std::cmp::Ordering::Equal => 2,
            std::cmp::Ordering::Greater => 4,
        };
        outcomes |= 1 << u8::from(taken);
        if let Some(steps) = test.steps(x)? {
            nearest = Some(steps.min(nearest.unwrap_or(u32::MAX)));
        }
        seen |= match i64::from(x) - i64::from(test.value) {
            -1 => 1,
            0 => 2,
            1 => 4,
            _ => 0,
        };
    }
    Ok(vec![Observation {
        line: test.line,
        coverage,
        seen,
        missing,
        distance: match outcomes {
            3 => Ok(None),
            1 | 2 => nearest
                .map(|d| Some((outcomes == 1, d)))
                .ok_or(Reason::Undefined),
            _ => Err(Reason::NotReported),
        },
    }])
}

pub(super) fn position(report: &Report, i: usize, expected: i32) -> Result<usize, Reason> {
    let actual = report.original.tests.get(i).ok_or(Reason::ReportCut)?;
    if actual.id != format!("case-{i}")
        || actual.calls != 1
        || actual.observed != crate::sha256::hex(expected.to_string().as_bytes())
    {
        return Err(Reason::ToolFailed);
    }
    report
        .calls
        .iter()
        .position(|c| c.test == actual.id)
        .ok_or(Reason::ReportCut)
}
