//! Separate device classes, page views and interaction groups.
use super::{BTreeMap, Deserialize, PageResult, Reason, Recording};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Vitals {
    device: String,
    source: String,
    count: usize,
    views: Vec<Visit>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Visit {
    lcp_ms: u32,
    interactions: Vec<(u32, u32)>,
    shifts: Vec<(u32, f64, bool)>,
}

fn rank(mut data: Vec<f64>) -> Option<f64> {
    if data.len() < 4 {
        return None;
    }
    data.sort_unstable_by(f64::total_cmp);
    Some(data[(3 * data.len()).div_ceil(4) - 1])
}
// Add the reported decimal fractions before converting the session total
// back to a floating point reading. Up to 100,000 values in [0,1] fit.
fn shift_units(amount: f64) -> Result<u128, Reason> {
    if amount >= 1.0 {
        return Ok(10_u128.pow(30));
    }
    if amount == 0.0 {
        return Ok(0);
    }
    let text = amount.to_string();
    let digits = text.strip_prefix("0.").ok_or(Reason::UnknownForm)?;
    let mut units = 0_u128;
    for digit in digits.bytes().chain(std::iter::repeat(b'0')).take(30) {
        units = units * 10 + u128::from(digit - b'0');
    }
    Ok(units)
}
impl Visit {
    fn stability(&self) -> Result<f64, Reason> {
        let (mut first, mut last, mut previous) = (0, 0, 0);
        let mut peak = 0_u128;
        let mut session = 0_u128;
        for &(ms, amount, recent) in &self.shifts {
            if ms < previous || !(0.0..=1.0).contains(&amount) {
                return Err(Reason::ReportCut);
            }
            previous = ms;
            if recent {
                continue;
            }
            if session == 0 || ms - last >= 1000 || ms - first >= 5000 {
                first = ms;
                session = 0;
            }
            last = ms;
            session += shift_units(amount)?;
            peak = peak.max(session);
        }
        format!("{peak}e-30")
            .parse()
            .map_err(|_error| Reason::UnknownForm)
    }
    fn latency(&self) -> Option<f64> {
        let mut groups = BTreeMap::new();
        for &(id, ms) in &self.interactions {
            if id != 0 {
                let value = groups.entry(id).or_insert(0_u32);
                *value = (*value).max(ms);
            }
        }
        let mut durations = groups.into_values().collect::<Vec<_>>();
        durations.sort_unstable_by(|a, b| b.cmp(a));
        durations
            .get((durations.len() / 50).min(9))
            .copied()
            .map(f64::from)
    }
}
impl Vitals {
    fn metrics(&self, head: &Self) -> Result<[Option<f64>; 3], Reason> {
        if self.count != self.views.len()
            || self.count > 4096
            || self.count < 4
            || self.device != head.device
            || self.source != head.source
            || !matches!(self.source.as_str(), "lab" | "field")
            || !matches!(self.device.as_str(), "mobile" | "desktop")
        {
            return Err(Reason::UnclearLink);
        }
        let mut paint = Vec::new();
        let mut latency = Vec::new();
        let mut shifts = Vec::new();
        for v in &self.views {
            if v.lcp_ms == 0 || v.interactions.len() > 100_000 || v.shifts.len() > 100_000 {
                return Err(Reason::ReportCut);
            }
            paint.push(f64::from(v.lcp_ms));
            latency.extend(v.latency());
            shifts.push(v.stability()?);
        }
        Ok([rank(paint), rank(latency), rank(shifts)])
    }
}
impl Recording for Vitals {
    fn compare(&self, bases: &[&Self]) -> Result<Vec<PageResult>, Reason> {
        let current = self.metrics(self)?;
        let old = bases
            .iter()
            .map(|b| b.metrics(self))
            .collect::<Result<Vec<_>, _>>()?;
        let mut out = Vec::new();
        for (i, key) in ["LCP ms", "INP ms", "CLS"].into_iter().enumerate() {
            let label = format!("{} {} {key}", self.source, self.device);
            let earlier = old.iter().map(|m| m[i]).collect::<Option<Vec<_>>>();
            let (Some(now), Some(earlier)) = (current[i], earlier) else {
                continue;
            };
            let note = format!(
                "75th percentile over {} recorded {} views. INP excludes visits without interactions. Lab measurements cannot establish field performance.",
                self.count, self.source
            );
            out.push(PageResult {
                label,
                now,
                earlier,
                note,
            });
        }
        Ok(out)
    }
}
