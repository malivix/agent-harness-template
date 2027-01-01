//! An integer suite names one actual argument per completed test.
//! Check the relation against the observed branch without replaying code.
use super::{Reason, Report};
use crate::engine::facts::{KeptFunction, NodeKind, TokenKind};

#[derive(Debug)]
pub(in crate::adapters::counted_copy) struct Observation {
    pub line: u32,
    pub seen: u8,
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
    let tokens = &function.tokens;
    let [param] = *function.parameters else {
        return Err(Reason::UnknownForm);
    };
    let word = |i: u32| tokens.text(i, &function.text);
    let at = nodes[2].token;
    let mut start = at + 1;
    let mut end = nodes[4].token;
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
    let result = |i: usize| {
        let first = nodes[i].token + 1;
        let size = if word(first) == b"-" { 2 } else { 1 };
        if !matches!(word(first + size), b"" | b"\n" | b"}" | b";" | b"\r\n") {
            return Err(Reason::UnknownForm);
        }
        integer(&(first..first + size).map(word).collect::<Vec<_>>())
    };
    Ok(Test {
        line,
        op: word(op),
        value,
        reversed,
        returns: [result(5)?, result(6)?],
    })
}

impl Test<'_> {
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
    let cases: Vec<[i32; 2]> =
        serde_json::from_slice(suite).map_err(|_error| Reason::UnknownForm)?;
    if cases.len() != walks.len() || cases.len() != report.original.tests.len() {
        return Err(Reason::ReportCut);
    }
    let test = single(function)?;
    let mut seen = 0;
    for (i, ([x, expected], actual)) in cases.into_iter().zip(&report.original.tests).enumerate() {
        if actual.id != format!("case-{i}")
            || actual.calls != 1
            || actual.observed != crate::sha256::hex(expected.to_string().as_bytes())
        {
            return Err(Reason::ToolFailed);
        }
        let call = report
            .calls
            .iter()
            .position(|c| c.test == actual.id)
            .ok_or(Reason::ReportCut)?;
        let taken = test.takes(x)?;
        let path = if taken { [0, 1, 3] } else { [0, 2, 4] };
        if walks[call] != path || test.returns[usize::from(!taken)] != expected {
            return Err(Reason::ToolFailed);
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
        seen,
    }])
}
