//! Short-circuit paths over plain Boolean parameters with known inputs.
use super::{Reason, Report, comparisons};
use crate::engine::facts::{KeptFunction, NodeKind, TokenKind};
use crate::engine::{EdgeKind, FlowEdge};
use std::collections::BTreeSet;

#[derive(Debug)]
pub(in crate::adapters::counted_copy) struct Decision {
    pub line: u32,
    pub terms: u32,
    pub values: u32,
    pub outcomes: u32,
    pub complete: u32,
    pub unique: Vec<String>,
    pub masking: Vec<String>,
    pub coupled: bool,
}

struct Expression {
    names: Vec<String>,
    args: Vec<usize>,
    ops: Vec<NodeKind>,
    line: u32,
}

struct Run {
    bits: u32,
    seen: u32,
    outcome: bool,
}

fn expression(f: &KeptFunction) -> Result<Expression, Reason> {
    use NodeKind::{And, Block, Condition, Function, If, Or, Return};
    let kinds: Vec<_> = f.nodes.iter().take(11).map(|n| n.kind).collect();
    let [
        Function,
        Block,
        If,
        Condition,
        ops @ ..,
        Block,
        Return,
        Return,
    ] = kinds.as_slice()
    else {
        return Err(Reason::UnknownForm);
    };
    if !(1..=3).contains(&ops.len())
        || !(2..=4).contains(&f.parameters.len())
        || ops.iter().any(|op| !matches!(op, And | Or))
    {
        return Err(Reason::UnknownForm);
    }
    let tokens = &f.tokens;
    let word = |i: u32| tokens.text(i, &f.text);
    let at = f.nodes[2].token;
    let mut start = at + 1;
    let mut end = f.nodes[4 + ops.len()].token;
    if word(start) == b"(" && end > start && tokens.mate[start as usize] == end - 1 {
        start += 1;
        end -= 1;
    }
    if end.saturating_sub(start) as usize != 2 * ops.len() + 1
        || comparisons::literal(f, f.nodes[5 + ops.len()].token + 1)? != 1
        || comparisons::literal(f, f.nodes[6 + ops.len()].token + 1)? != 0
    {
        return Err(Reason::UnknownForm);
    }
    let mut names = vec![];
    let mut args = vec![];
    for token in (start..end).step_by(2) {
        let i = token as usize;
        let arg = f
            .parameters
            .iter()
            .position(|p| p.number() == tokens.value[i])
            .ok_or(Reason::UnknownForm)?;
        if tokens.kind[i] != TokenKind::Name || word(token) != [b"abcd"[arg]] {
            return Err(Reason::UnknownForm);
        }
        args.push(arg);
        names.push(char::from(b"abcd"[arg]).to_string());
    }
    Ok(Expression {
        args,
        names,
        ops: ops.to_vec(),
        line: f.first_line - 1 + tokens.line_of(tokens.start[at as usize]),
    })
}

impl Expression {
    // The full input is specified by the test. Only positions in seen
    // are observations of executed operands.
    fn evaluate(&self, bits: u32) -> Run {
        let mut seen = 0;
        let mut term = true;
        for i in 0..self.args.len() {
            if i > 0 && self.ops[i - 1] == NodeKind::Or {
                if term {
                    break;
                }
                term = true;
            }
            if term {
                seen |= 1 << i;
                term = bits & (1 << i) != 0;
            }
        }
        Run {
            bits,
            seen,
            outcome: term,
        }
    }

    fn observe(&self, input: &str, edges: &[FlowEdge], walk: &[usize]) -> Result<Run, Reason> {
        let mut bits = 0;
        for (i, &param) in self.args.iter().enumerate() {
            if input.as_bytes()[param] == b'1' {
                bits |= 1 << i;
            }
        }
        let run = self.evaluate(bits);
        let mut seen = 0;
        for &index in walk {
            let edge = edges.get(index).ok_or(Reason::ReportCut)?;
            match edge.kind {
                EdgeKind::True | EdgeKind::False
                    if (1..=self.args.len()).contains(&(edge.from as usize)) =>
                {
                    let bit = 1 << (edge.from - 1);
                    if seen & bit != 0 || (bits & bit != 0) != (edge.kind == EdgeKind::True) {
                        return Err(Reason::ToolFailed);
                    }
                    seen |= bit;
                }
                EdgeKind::Next => {}
                EdgeKind::True | EdgeKind::False | EdgeKind::Back | EdgeKind::Error => {
                    return Err(Reason::UnknownForm);
                }
            }
        }
        let last = walk
            .last()
            .and_then(|i| edges.get(*i))
            .ok_or(Reason::ReportCut)?;
        if seen != run.seen || last.from as usize != self.args.len() + 1 + usize::from(!run.outcome)
        {
            return Err(Reason::ToolFailed);
        }
        Ok(run)
    }

    fn summarize(&self, runs: &[Run]) -> Result<Decision, Reason> {
        let mut high = 0;
        let mut low = 0;
        let mut outcomes = 0u32;
        let mut vectors = BTreeSet::new();
        let mut unique = vec![];
        let mut masking = vec![];
        let terms = u32::try_from(self.args.len()).map_err(|_error| Reason::TooLarge)?;
        for r in runs {
            high |= r.bits & r.seen;
            low |= !r.bits & r.seen;
            outcomes |= 1 << u8::from(r.outcome);
            if r.seen == (1 << terms) - 1 {
                vectors.insert(r.bits);
            }
        }
        for (i, name) in self.names.iter().enumerate() {
            let bit = 1 << i;
            let mut sensitive = 0u32;
            let mut alone = false;
            for r in runs.iter().filter(|r| r.seen & bit != 0) {
                if self.evaluate(r.bits ^ bit).outcome != r.outcome {
                    sensitive |= 1 << u8::from(r.outcome);
                }
                if runs
                    .iter()
                    .any(|q| q.outcome != r.outcome && q.seen & bit != 0 && q.bits == r.bits ^ bit)
                {
                    alone = true;
                }
            }
            if !alone {
                unique.push(name.clone());
            }
            if sensitive != 3 {
                masking.push(name.clone());
            }
        }
        let coupled = self.args.iter().collect::<BTreeSet<_>>().len() != self.args.len();
        Ok(Decision {
            line: self.line,
            terms,
            values: low.count_ones() + high.count_ones(),
            outcomes: outcomes.count_ones(),
            complete: u32::try_from(vectors.len()).map_err(|_error| Reason::TooLarge)?,
            unique,
            masking,
            coupled,
        })
    }
}

pub(super) fn read(
    report: &Report,
    function: &KeptFunction,
    edges: &[FlowEdge],
    walks: &[Vec<usize>],
    suite: &[u8],
) -> Result<Option<Decision>, Reason> {
    if report.comparison_suite.as_deref() != Some("boolean-pairs-v1") {
        // This complete walk is for a different kind of function. A wrong
        // suite tag on a Boolean decision must still invalidate the report.
        return if expression(function).is_err() {
            Ok(None)
        } else {
            Err(Reason::NotReported)
        };
    }
    if suite.len() > 65536 || walks.len() > 256 {
        return Err(Reason::TooLarge);
    }
    let cases: Vec<(String, u8)> =
        serde_json::from_slice(suite).map_err(|_error| Reason::UnknownForm)?;
    if cases.len() != walks.len() || cases.len() != report.original.tests.len() {
        return Err(Reason::ReportCut);
    }
    let expression = expression(function)?;
    let mut runs = Vec::new();
    for (i, (bits, expected)) in cases.iter().enumerate() {
        if bits.len() != function.parameters.len()
            || !bits.bytes().all(|b| matches!(b, b'0' | b'1'))
        {
            return Err(Reason::UnknownForm);
        }
        let call = comparisons::position(report, i, i32::from(*expected))?;
        let run = expression.observe(bits, edges, &walks[call])?;
        if u8::from(run.outcome) != *expected {
            return Err(Reason::ToolFailed);
        }
        runs.push(run);
    }
    expression.summarize(&runs).map(Some)
}

#[cfg(test)]
mod tests {
    use super::{Expression, NodeKind, Run};
    fn table(ops: &[NodeKind], bits: u32) -> Run {
        let mut start = 0;
        let mut seen = 0;
        for stop in 0..=ops.len() {
            if ops.get(stop) == Some(&NodeKind::And) {
                continue;
            }
            let mut ok = true;
            for k in start..=stop {
                seen |= 1 << k;
                if bits & (1 << k) == 0 {
                    ok = false;
                    break;
                }
            }
            if ok {
                return Run {
                    bits,
                    seen,
                    outcome: true,
                };
            }
            start = stop + 1;
        }
        Run {
            bits,
            seen,
            outcome: false,
        }
    }

    #[test]
    fn short_circuit_and_independent_effects_agree_with_the_complete_table() {
        for n in 2..=4 {
            for signs in 0..1 << (n - 1) {
                check_table(n, signs);
            }
        }
    }

    fn check_table(n: usize, signs: usize) {
        let ops = (0..n - 1)
            .map(|i| {
                if signs & (1 << i) == 0 {
                    NodeKind::Or
                } else {
                    NodeKind::And
                }
            })
            .collect();
        let expr = Expression {
            ops,
            names: (0..n).map(|i| i.to_string()).collect(),
            args: (0..n).collect(),
            line: 1,
        };
        let cases: Vec<_> = (0..1 << n).map(|bits| table(&expr.ops, bits)).collect();
        for a in &cases {
            let actual = expr.evaluate(a.bits);
            assert_eq!((actual.seen, actual.outcome), (a.seen, a.outcome));
            for b in &cases {
                let found = expr
                    .summarize(&[expr.evaluate(a.bits), expr.evaluate(b.bits)])
                    .unwrap();
                for i in 0..n {
                    let flip = 1 << i;
                    let opposite = (a.bits ^ b.bits) & flip != 0 && a.outcome != b.outcome;
                    let unique = opposite && a.bits ^ b.bits == flip;
                    let masking = opposite
                        && [a, b]
                            .iter()
                            .all(|r| cases[(r.bits ^ flip) as usize].outcome != r.outcome);
                    assert_eq!(!found.unique.contains(&i.to_string()), unique);
                    assert_eq!(!found.masking.contains(&i.to_string()), masking);
                }
            }
        }
    }
}
