use super::{BTreeSet, Deserialize, PageResult, Reason, Recording, records};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Audit {
    engine: String,
    count: usize,
    issues: Vec<(String, String)>,
}
impl Audit {
    fn checked(&self, head: &Self) -> Result<BTreeSet<(&str, &str)>, Reason> {
        if self.engine != head.engine
            || !records::label(&self.engine)
            || self.count != self.issues.len()
            || self.count > 4096
        {
            return Err(Reason::UnclearLink);
        }
        let mut keys = BTreeSet::new();
        for (rule, element) in &self.issues {
            if !records::label(&rule.replace('-', "_"))
                || !records::label(element)
                || !keys.insert((rule.as_str(), element.as_str()))
            {
                return Err(Reason::UnclearLink);
            }
        }
        Ok(keys)
    }
}
impl Recording for Audit {
    fn compare(&self, bases: &[&Self]) -> Result<Vec<PageResult>, Reason> {
        let old = bases
            .iter()
            .map(|b| b.checked(self))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(self.checked(self)?.into_iter().map(|key|{
            let (rule,id)=key;
            let name=format!("{rule} / {id}");
            let note=format!("{} reported {rule} on this element. Automatic checks cover only some barriers.",self.engine);
            PageResult::binary(&name,1.0,old.iter().map(|b|b.contains(&key)),&note)
        }).collect())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Keys {
    task: String,
    exit: String,
    goal: bool,
    count: usize,
    steps: Vec<(String, String, bool)>,
}
impl Keys {
    fn keyboard(key: &str) -> bool {
        matches!(
            key,
            "Tab"
                | "ShiftTab"
                | "Enter"
                | "Space"
                | "Escape"
                | "ArrowDown"
                | "ArrowUp"
                | "ArrowLeft"
                | "ArrowRight"
                | "Home"
                | "End"
                | "PageUp"
                | "PageDown"
                | "Delete"
                | "Backspace"
        ) || (key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric())
    }
    fn outcome(&self, head: &Self) -> Result<Option<&'static str>, Reason> {
        if self.count < 2
            || self.count > 4096
            || self.count != self.steps.len()
            || self.task != head.task
            || self.exit != head.exit
            || !records::label(&self.task)
            || !records::label(&self.exit)
            || self.count != head.count
        {
            return Err(Reason::ReportCut);
        }
        for ((key, id, _), (expected, _, _)) in self.steps.iter().zip(&head.steps) {
            if key != expected || !records::label(id) || !Self::keyboard(key) {
                return Err(Reason::UnclearLink);
            }
        }
        let Some((key, last, _)) = self.steps.last() else {
            return Err(Reason::ReportCut);
        };
        if !matches!(key.as_str(), "Tab" | "ShiftTab") {
            return Err(Reason::ReportCut);
        }
        Ok(if self.steps.iter().any(|s| !s.2) {
            Some("Focus was invisible during the recorded task.")
        } else if last != &self.exit || self.steps[self.count - 2].1 == *last {
            Some("The last key did not move focus to the declared exit.")
        } else if !self.goal {
            Some("The recorded keys did not reach the declared goal.")
        } else {
            None
        })
    }
}
impl Recording for Keys {
    fn compare(&self, bases: &[&Self]) -> Result<Vec<PageResult>, Reason> {
        let issue = self.outcome(self)?;
        let old = bases
            .iter()
            .map(|b| b.outcome(self))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(vec![PageResult::binary(
            &self.task,
            f64::from(issue.is_some()),
            old.iter().map(Option::is_some),
            issue.unwrap_or_default(),
        )])
    }
}
