//! Read completed test observations without executing a project test.
pub(crate) mod samples;
use super::{Adapter, Evidence, Request, Room, builds};
use crate::config::declared::BuildInput;
use crate::engine::answer::Reason;
use crate::exit::HarnessError;
use samples::{ContractSample, DeliverySample, EndSample, FailureSample};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub(super) const ADAPTER: NamedTests = NamedTests;
#[derive(Debug)]
pub(super) struct NamedTests;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TestRecord {
    pub name: String,
    pub test: String,
    pub producer: String,
    pub version: String,
    pub observed: Observed,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "row", rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) enum Observed {
    VisibleHiddenGap {
        visible: String,
        hidden: String,
    },
    UnreadableOldData {
        release: String,
        sample: String,
        sha256: String,
        current: samples::Decoding,
        previous: Vec<samples::Decoding>,
    },
    ContractViolations {
        label: String,
        kind: String,
        current: ContractSample,
        previous: Vec<ContractSample>,
    },
    LeaksAtTestEnd {
        runtime: String,
        suite: String,
        grace_ms: u32,
        current: EndSample,
        previous: Vec<EndSample>,
    },
    EveryFailurePoint {
        site: String,
        source: String,
        line: u32,
        current: FailureSample,
        previous: Vec<FailureSample>,
    },
    ConsumerBadDelivery {
        events: [String; 2],
        ordered: bool,
        current: Box<DeliverySample>,
        previous: Vec<DeliverySample>,
    },
    FullSmallDomain {
        arguments: Vec<String>,
        vs_bases: Vec<String>,
    },
    BoundedExhaustive {
        current: Vec<String>,
        previous: Vec<Vec<String>>,
    },
}

impl Observed {
    pub(crate) fn row(&self) -> &'static str {
        match self {
            Self::VisibleHiddenGap { .. } => "visible-hidden-gap",
            Self::UnreadableOldData { .. } => "unreadable-old-data",
            Self::ContractViolations { .. } => "contract-violations",
            Self::LeaksAtTestEnd { .. } => "leaks-at-test-end",
            Self::EveryFailurePoint { .. } => "every-failure-point",
            Self::ConsumerBadDelivery { .. } => "consumer-bad-delivery",
            Self::FullSmallDomain { .. } => "full-small-domain",
            Self::BoundedExhaustive { .. } => "bounded-exhaustive",
        }
    }
}

type Records = BTreeMap<String, Result<String, Reason>>;

fn read(root: &Path, head: &str, bases: &[String], row: &str) -> Result<Records, Reason> {
    let (_, checks) = builds::checked::<TestRecord>(root, row, "named-tests/1", head, bases)?;
    let mut records = Records::new();
    for check in checks {
        if check.observed.row() != row
            || !BuildInput::valid_step(&check.name)
            || records.contains_key(&check.name)
        {
            return Err(Reason::UnknownForm);
        }
        let text = serde_json::to_string(&check).map_err(|_error| Reason::UnknownForm)?;
        records.insert(check.name, Ok(text));
    }
    Ok(records)
}

impl Adapter for NamedTests {
    fn name(&self) -> &'static str {
        "named_tests"
    }
    fn run(&self, request: &Request, _room: &Room) -> Result<Evidence, HarnessError> {
        let mut answer = Evidence::begin(request, "named-tests", "1");
        for row in [
            "full-small-domain",
            "bounded-exhaustive",
            "visible-hidden-gap",
            "unreadable-old-data",
            "contract-violations",
            "leaks-at-test-end",
            "every-failure-point",
            "consumer-bad-delivery",
        ] {
            builds::respond(
                request,
                row,
                |root, head, bases| read(root, head, bases, row),
                builds::encode,
                &mut answer,
            );
        }
        Ok(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;
    use serde_json::{Value, json};

    #[test]
    fn only_a_complete_unambiguous_report_for_this_comparison_counts() {
        let folder = Fixture::new("named_test_receipts");
        let row = "full-small-domain";
        let record = json!({"name":"flag","test":"toggle","producer":"unit","version":"1",
            "observed":{"row":row,"arguments":["bool"],"vs_bases":["==","=!"]}});
        let good = json!({"format":1,"producer":"named-tests/1","head":"head","bases":["a","b"],"complete":true,"checks":[record]});
        let accepted = |report: &Value| {
            folder.write("full-small-domain.json", &report.to_string());
            read(folder.root(), "head", &["a".into(), "b".into()], row).is_ok()
        };
        assert!(accepted(&good));
        for (field, wrong) in [
            ("format", json!(0)),
            ("producer", json!("named-tests/2")),
            ("complete", json!(false)),
            ("head", json!("earlier")),
            ("bases", json!(["b", "a"])),
            ("bases", json!(["a"])),
            ("checks", json!([])),
            ("checks", json!([record, record])),
            ("unknown", json!(1)),
        ] {
            let mut input = good.clone();
            input[field] = wrong;
            assert!(!accepted(&input), "{field}");
        }
        let mut missing = good.clone();
        missing["checks"][0]
            .as_object_mut()
            .unwrap()
            .remove("version");
        assert!(!accepted(&missing));
        folder.write("full-small-domain.pending", "");
        assert!(!accepted(&good));
    }
}
