//! One finite rule per report. Interleaved streams keep independent states.
use super::{EvidenceFact, Reason, records};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    name: String,
    language: String,
    path: String,
    line: u32,
    rule: [String; 3],
    streams: Vec<String>,
    head: Trace,
    bases: Vec<Trace>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trace {
    revision: String,
    complete: bool,
    count: usize,
    events: Vec<(usize, String, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Waiting,
    Open,
    Closed,
    Broken,
}

impl State {
    fn after(self, rule: &[String; 3], event: &str) -> Result<Self, Reason> {
        let [start, work, close] = rule;
        match self {
            Self::Waiting if event == start => Ok(Self::Open),
            Self::Open if event == work => Ok(Self::Open),
            Self::Open if event == close => Ok(Self::Closed),
            _ if rule.iter().any(|label| label == event) => Ok(Self::Broken),
            Self::Waiting | Self::Open | Self::Closed | Self::Broken => Err(Reason::UnknownForm),
        }
    }

    fn result(self) -> Option<f64> {
        match self {
            Self::Broken => Some(1.0),
            Self::Closed => Some(0.0),
            Self::Open | Self::Waiting => None,
        }
    }
}

impl Report {
    fn replay(&self, trace: &Trace, revision: &str) -> Result<BTreeMap<&str, State>, Reason> {
        if revision.is_empty() || trace.revision != revision {
            return Err(Reason::OtherTree);
        }
        if !trace.complete || trace.count != trace.events.len() {
            return Err(Reason::ReportCut);
        }
        let mut states = BTreeMap::new();
        for stream in &self.streams {
            if !records::label(stream) || states.insert(stream.as_str(), State::Waiting).is_some() {
                return Err(Reason::UnclearLink);
            }
        }
        for (i, (number, stream, event)) in trace.events.iter().enumerate() {
            if *number != i + 1 {
                return Err(Reason::ReportCut);
            }
            let state = states.get_mut(stream.as_str()).ok_or(Reason::UnclearLink)?;
            *state = state.after(&self.rule, event)?;
        }
        Ok(states)
    }

    fn validate(&self, item: &str) -> Result<(), Reason> {
        let ext = Path::new(&self.path).extension().and_then(|s| s.to_str());
        let [start, work, close] = &self.rule;
        if self.format != 1
            || self.line == 0
            || self.streams.is_empty()
            || !records::valid_target(&self.name, &self.path)
            || !matches!(
                (self.language.as_str(), ext),
                ("go", Some("go"))
                    | ("python", Some("py"))
                    | ("rust", Some("rs"))
                    | ("typescript", Some("ts" | "tsx"))
            )
            || self.rule.iter().any(|s| !records::label(s))
            || start == work
            || start == close
            || work == close
        {
            return Err(Reason::UnknownForm);
        }
        if self
            .streams
            .len()
            .saturating_mul(self.path.len() + item.len() + 512)
            > 8 << 20
        {
            return Err(Reason::TooLarge);
        }
        Ok(())
    }
}

pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let data: Report = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    data.validate(item)?;
    let ([base], [prior]) = (bases, data.bases.as_slice()) else {
        return Err(Reason::NoBaseReport);
    };
    let now = data.replay(&data.head, tree)?;
    let then = data.replay(prior, base)?;
    let mut facts = Vec::new();
    for (stream, state) in now {
        let before = then.get(stream).ok_or(Reason::UnclearLink)?.result();
        let pending = state.result().is_none() || before.is_none() && state != State::Broken;
        facts.push(EvidenceFact {
            row: "runtime-monitor".into(),
            item: item.into(),
            path: Some(data.path.clone()),
            line: Some(data.line),
            name: Some(format!("{}/{stream}", data.name)),
            value: state.result().unwrap_or_default(),
            base: before,
            unit: pending.then(|| "pending".into()),
            tries: None,
            text: Some("The stream broke its declared event order".into()),
        });
    }
    Ok(facts)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interleaved_streams_finish_independently() {
        let mut data = serde_json::json!({"format":1,"name":"batch","path":"work.rs","line":3,"language":"rust","streams":["a","b"],"rule":["open","use","end"],
           "head":{"revision":"new","complete":true,"count":5,"events":[[1,"a","open"],[2,"b","open"],[3,"a","end"],[4,"b","use"],[5,"a","use"]]},
           "bases":[{"revision":"old","complete":true,"count":4,"events":[[1,"a","open"],[2,"a","end"],[3,"b","open"],[4,"b","end"]]}]});
        let check = |v: &serde_json::Value| read(&v.to_string(), "record", "new", &["old".into()]);
        let facts = check(&data).unwrap();
        assert_eq!(facts[0].value, 1.0);
        assert_eq!(facts[0].base, Some(0.0));
        assert_eq!(facts[1].unit.as_deref(), Some("pending"));
        for (field, wrong) in [
            ("/head/complete", false.into()),
            ("/head/count", 4.into()),
            ("/head/events/2/0", 2.into()),
            ("/head/events/3/1", "other".into()),
            ("/head/events/0/2", "typo".into()),
            ("/rule/1", "open".into()),
            ("/streams/0", "b".into()),
            ("/bases/0/revision", "new".into()),
            ("/head/revision", "old".into()),
            ("/language", "python".into()),
        ] {
            let mut bad = data.clone();
            *bad.pointer_mut(field).unwrap() = wrong;
            assert!(check(&bad).is_err(), "{field}");
        }
        data["head"]["events"][4] = serde_json::json!([5, "b", "end"]);
        let done = check(&data).unwrap();
        assert!(done.iter().all(|f| f.value == 0.0 && f.unit.is_none()));
    }
}
