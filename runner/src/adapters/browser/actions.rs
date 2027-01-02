//! Operator model for a particular recorded task.
use super::{Deserialize, PageResult, Reason, Recording, records};
#[derive(Deserialize)]
#[serde(untagged)]
enum Action {
    Single((String,)),
    Many((String, u32)),
    Point((String, f64, f64)),
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Script {
    task: String,
    frequent: bool,
    count: usize,
    a_ms: u32,
    b_ms: u32,
    key_ms: u32,
    ops: Vec<Action>,
}
impl Script {
    fn estimate(&self, head: &Self) -> Result<(f64, String), Reason> {
        if self.count == 0
            || self.count != self.ops.len()
            || self.count > 4096
            || !records::label(&self.task)
            || self.key_ms == 0
            || self.b_ms == 0
            || self.task != head.task
            || self.frequent != head.frequent
            || self.key_ms != head.key_ms
            || self.a_ms != head.a_ms
            || self.b_ms != head.b_ms
        {
            return Err(Reason::UnclearLink);
        }
        let (mut keys, mut transfer, mut mental, mut point) = (0u32, 0u32, 0u32, 0u32);
        let mut waits = 0.0;
        let mut pointing = Vec::new();
        for op in &self.ops {
            match op {
                Action::Single((kind,)) if kind == "M" => mental += 1,
                Action::Single((kind,)) if kind == "H" => transfer += 1,
                Action::Many((kind, n)) if kind == "K" && *n > 0 => {
                    keys = keys.checked_add(*n).ok_or(Reason::TooLarge)?;
                }
                Action::Many((kind, n)) if kind == "wait" => waits += f64::from(*n),
                Action::Point((kind, d, w)) if kind == "P" && *d >= 0.0 && *w > 0.0 => {
                    point += 1;
                    pointing.push(
                        f64::from(self.a_ms)
                            + f64::from(self.b_ms) * (d / w).ln_1p() / std::f64::consts::LN_2,
                    );
                }
                Action::Single(_) | Action::Many(_) | Action::Point(_) => {
                    return Err(Reason::UnknownForm);
                }
            }
        }
        // The same actions in a different order must have exactly the same cost.
        pointing.sort_unstable_by(f64::total_cmp);
        let ms = waits
            + pointing.iter().sum::<f64>()
            + f64::from(keys) * f64::from(self.key_ms)
            + f64::from(mental) * 1350.0
            + f64::from(transfer) * 400.0;
        if !ms.is_finite() {
            return Err(Reason::TooLarge);
        }
        Ok((
            ms,
            format!(
                "Estimated task time in ms. {keys} keys, {transfer} transfers, {point} pointing actions and {mental} preparations. Trained-user model."
            ),
        ))
    }
}
impl Recording for Script {
    fn compare(&self, bases: &[&Self]) -> Result<Vec<PageResult>, Reason> {
        let (now, note) = self.estimate(self)?;
        let earlier = bases
            .iter()
            .map(|b| b.estimate(self).map(|p| p.0))
            .collect::<Result<_, _>>()?;
        let suffix = if self.frequent { "ms" } else { "ms (rare)" };
        Ok(vec![PageResult {
            label: format!("{} {suffix}", self.task),
            now,
            earlier,
            note,
        }])
    }
}
