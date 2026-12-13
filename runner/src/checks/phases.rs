//! Optional wall times for the parts of one check. Only fixed labels and numbers leave it.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use crate::exit::HarnessError;

/// Each phase runs at most once per step. Absent phases did not run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Phase {
    HeadList,
    BaseCheckout,
    BaseList,
    BaseCleanup,
    Compare,
}

impl Phase {
    fn name(self) -> &'static str {
        match self {
            Self::HeadList => "head_list",
            Self::BaseCheckout => "base_checkout",
            Self::BaseList => "base_list",
            Self::BaseCleanup => "base_cleanup",
            Self::Compare => "compare",
        }
    }
}

/// The measurements of one invocation. A failure still contributes its elapsed time.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Phases {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    phases_ms: BTreeMap<&'static str, u128>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    failed_phases: BTreeSet<&'static str>,
}

impl Phases {
    pub(crate) fn measure<T>(
        &mut self,
        phase: Phase,
        work: impl FnOnce() -> Result<T, HarnessError>,
    ) -> Result<T, HarnessError> {
        self.measure_with(phase, Instant::now, work)
    }

    fn measure_with<T>(
        &mut self,
        phase: Phase,
        mut now: impl FnMut() -> Instant,
        work: impl FnOnce() -> Result<T, HarnessError>,
    ) -> Result<T, HarnessError> {
        let start = now();
        let result = work();
        self.phases_ms
            .insert(phase.name(), now().duration_since(start).as_millis());
        if result.is_err() {
            self.failed_phases.insert(phase.name());
        }
        result
    }

    pub(crate) fn summary(&self) -> String {
        self.phases_ms
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.phases_ms.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn separate_times_keep_zero_and_truncate_each_duration_once() {
        let start = Instant::now();
        let mut ticks = [0, 17_999, 44_001, 44_002].into_iter();
        let mut now = || start + Duration::from_micros(ticks.next().unwrap());
        let mut phases = Phases::default();
        phases
            .measure_with(Phase::HeadList, &mut now, || Ok(()))
            .unwrap();
        phases
            .measure_with(Phase::BaseList, &mut now, || Ok(()))
            .unwrap();
        assert_eq!(phases.summary(), "base_list=0 head_list=17");
        assert_eq!(
            serde_json::json!(phases),
            serde_json::json!({"phases_ms":{"head_list":17,"base_list":0}})
        );
    }
}
