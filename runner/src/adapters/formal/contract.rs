//! Compatibility of an integer contract in a trusted comparison report.
//! Rebuild both questions and independently evaluate any supplied witness.
use super::{EvidenceFact, Reason};
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    tool: String,
    version: String,
    language: String,
    path: String,
    line: u32,
    name: String,
    head: Contract,
    bases: Vec<Contract>,
    questions: [Question; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Contract {
    revision: String,
    flag: Option<bool>,
    pre: Vec<Predicate>,
    post: Vec<Predicate>,
}

type Witness = (i64, i64, bool);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Question {
    input: String,
    status: String,
    witness: Option<Witness>,
}

#[derive(Deserialize)]
struct Predicate(i32, i32, i32, Comparison);

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Comparison {
    Lt,
    Le,
    Eq,
    Ge,
    Gt,
}

impl Predicate {
    fn holds(&self, (input, result, _): Witness) -> bool {
        let Self(a, c, k, op) = *self;
        let left = i128::from(a) * i128::from(input) + i128::from(c) * i128::from(result);
        let right = i128::from(k);
        match op {
            Comparison::Lt => left < right,
            Comparison::Le => left <= right,
            Comparison::Eq => left == right,
            Comparison::Ge => left >= right,
            Comparison::Gt => left > right,
        }
    }

    fn expression(&self) -> String {
        let Self(a, c, k, op) = *self;
        let integer = |x: i32| {
            if x < 0 {
                format!("(- {})", x.unsigned_abs())
            } else {
                x.to_string()
            }
        };
        let sign = match op {
            Comparison::Lt => "<",
            Comparison::Le => "<=",
            Comparison::Eq => "=",
            Comparison::Ge => ">=",
            Comparison::Gt => ">",
        };
        format!(
            "({sign} (+ (* {} n) (* {} r)) {})",
            integer(a),
            integer(c),
            integer(k)
        )
    }
}

impl Contract {
    fn accepts(&self, w: Witness) -> bool {
        self.flag.is_none_or(|b| b == w.2) && self.pre.iter().all(|p| p.holds(w))
    }
    fn allows(&self, w: Witness) -> bool {
        self.post.iter().all(|p| p.holds(w))
    }
    fn expressions(&self, rev: &str) -> Result<(String, String), Reason> {
        if rev.is_empty() || self.revision != rev {
            return Err(Reason::OtherTree);
        }
        if self.pre.iter().any(|p| p.1 != 0) {
            return Err(Reason::UnknownForm);
        }
        let join = |ps: &[Predicate], flag: Option<bool>| {
            if !(1..=64).contains(&ps.len()) {
                return Err(Reason::UnknownForm);
            }
            let start = match flag {
                Some(true) => "b ",
                Some(false) => "(not b) ",
                None => "",
            };
            let terms = ps
                .iter()
                .map(Predicate::expression)
                .collect::<Vec<_>>()
                .join(" ");
            Ok(format!("(and {start}{terms})"))
        };
        Ok((join(&self.pre, self.flag)?, join(&self.post, None)?))
    }
}

impl Question {
    fn check(&self, body: &str, holds: impl FnOnce(Witness) -> bool) -> Result<bool, Reason> {
        let script = format!(
            "(set-logic QF_LIA)\n(declare-const n Int)\n(declare-const r Int)\n(declare-const b Bool)\n(assert {body})\n"
        );
        if self.input != script {
            return Err(Reason::UnknownForm);
        }
        match (self.status.as_str(), self.witness) {
            ("unsat", None) => Ok(false),
            ("sat", Some(w)) => holds(w).then_some(true).ok_or(Reason::UnknownForm),
            _ => Err(Reason::NotReported),
        }
    }
}

pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let data: Report = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    let ext = Path::new(&data.path).extension().and_then(|s| s.to_str());
    if data.format != 1
        || data.tool != "z3"
        || data.version != "5.5.0"
        || !matches!(
            (data.language.as_str(), ext),
            ("rust", Some("rs")) | ("python", Some("py"))
        )
        || !super::valid_target(&data.name, &data.path)
        || data.line == 0
    {
        return Err(Reason::UnknownForm);
    }
    let ([base], [old]) = (bases, data.bases.as_slice()) else {
        return Err(Reason::NoBaseReport);
    };
    let now = &data.head;
    let (a, b) = old.expressions(base)?;
    let (c, d) = now.expressions(tree)?;
    let lost = data.questions[0].check(&format!("(and {a} (not {c}))"), |w| {
        old.accepts(w) && !now.accepts(w)
    })?;
    let relaxed = data.questions[1].check(&format!("(and {a} {c} {d} (not {b}))"), |w| {
        old.accepts(w) && now.accepts(w) && now.allows(w) && !old.allows(w)
    })?;
    let message = match (lost, relaxed) {
        (true, true) => "The contract rejects an old input and admits a previously excluded result",
        (true, false) => "The contract rejects a previously accepted input",
        (false, true) => "The contract admits a previously excluded result",
        (false, false) => "",
    };
    Ok(vec![EvidenceFact {
        row: "contract-weakened".into(),
        item: item.into(),
        path: Some(data.path),
        name: Some(data.name),
        line: Some(data.line),
        value: f64::from(u8::from(lost || relaxed)),
        base: Some(0.0),
        unit: None,
        tries: None,
        text: Some(message.into()),
    }])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn integer_terms_do_not_wrap_and_only_inputs_enter_preconditions() {
        let p = Predicate(i32::MIN, i32::MIN, i32::MAX, Comparison::Gt);
        assert!(p.holds((i64::MIN, i64::MIN, false)));
        assert!(!p.holds((i64::MAX, i64::MAX, true)));
        let c = Contract {
            revision: "new".into(),
            flag: None,
            pre: vec![p],
            post: vec![],
        };
        assert_eq!(c.expressions("new"), Err(Reason::UnknownForm));
    }
    #[test]
    fn a_solver_answer_needs_its_own_question_and_witness() {
        let mut q = Question {
            input: concat!(
                "(set-logic QF_LIA)\n(declare-const n Int)\n",
                "(declare-const r Int)\n(declare-const b Bool)\n(assert (> n 1))\n"
            )
            .into(),
            status: "sat".into(),
            witness: Some((3, 0, false)),
        };
        let check = |question: &Question| question.check("(> n 1)", |w| w.0 > 1);
        assert_eq!(check(&q), Ok(true));
        assert_eq!(q.check("(>= n 1)", |_| true), Err(Reason::UnknownForm));
        q.witness = Some((1, 0, false));
        assert_eq!(check(&q), Err(Reason::UnknownForm));
        q.status = "unsat".into();
        assert_eq!(check(&q), Err(Reason::NotReported));
        q.witness = None;
        assert_eq!(check(&q), Ok(false));
        q.status = "unknown".into();
        assert_eq!(check(&q), Err(Reason::NotReported));
    }
}
