//! Relative luminance in thousandths. Each region is a share of the same field.
use super::{Deserialize, PageResult, Reason, Recording};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Frames {
    areas: Vec<u8>,
    interval_ms: u32,
    samples: Vec<(u32, Vec<u16>)>,
}
impl Frames {
    fn validate(&self) -> Result<(), Reason> {
        if self.areas.is_empty()
            || self.areas.len() > 100
            || self.areas.contains(&0)
            || self.areas.iter().copied().map(u32::from).sum::<u32>() != 100
            || self.samples.len() > 100_000
            || !(1..=50).contains(&self.interval_ms)
            || self.samples.last().is_none_or(|(t, _)| *t < 1000)
        {
            return Err(Reason::ReportCut);
        }
        for (i, (t, values)) in self.samples.iter().enumerate() {
            if *t != u32::try_from(i).map_err(|_error| Reason::TooLarge)? * self.interval_ms
                || values.len() != self.areas.len()
                || values.iter().any(|v| *v > 1000)
            {
                return Err(Reason::ReportCut);
            }
        }
        Ok(())
    }
    fn peak(&self) -> Result<u32, Reason> {
        self.validate()?;
        // One bit per percent of the field. A transition in a region moves
        // all of its bits at once. Pair transitions afresh inside each window.
        let mut offset = 0;
        let mut masks = Vec::new();
        for &area in &self.areas {
            masks.push(((1_u128 << area) - 1) << offset);
            offset += area;
        }
        let mut changes = Vec::new();
        for pair in self.samples.windows(2) {
            let (mut up, mut down) = (0_u128, 0_u128);
            for ((&a, &b), &mask) in pair[0].1.iter().zip(&pair[1].1).zip(&masks) {
                if a.min(b) >= 800 || a.abs_diff(b) < 100 {
                    continue;
                }
                if b > a {
                    up |= mask;
                } else {
                    down |= mask;
                }
            }
            if up | down != 0 {
                changes.push((pair[1].0, up, down));
            }
        }
        let mut peak = 0_u32;
        let mut work = 0;
        for (i, (start, _, _)) in changes.iter().enumerate() {
            let (mut light, mut dark) = (0_u128, 0_u128);
            let mut count = 0;
            for &(t, up, down) in &changes[i..] {
                if t - start >= 1000 {
                    break;
                }
                work += 1;
                if work > 8_000_000 {
                    return Err(Reason::WorkLimit);
                }
                let paired = (up & dark) | (down & light);
                light = (light | up) & !paired;
                dark = (dark | down) & !paired;
                if paired.count_ones() >= 25 {
                    count += 1;
                }
            }
            peak = peak.max(count);
        }
        Ok(peak)
    }
}
impl Recording for Frames {
    fn compare(&self, bases: &[&Self]) -> Result<Vec<PageResult>, Reason> {
        let now = f64::from(self.peak()?);
        let mut earlier = Vec::new();
        for prior in bases {
            if prior.interval_ms != self.interval_ms || prior.samples.len() != self.samples.len() {
                return Err(Reason::UnclearLink);
            }
            earlier.push(f64::from(prior.peak()?));
        }
        Ok(vec![PageResult{label:"flashes per second".into(),now,earlier,note:"Opposing luminance changes covering at least 25% of the recorded field. Viewing geometry is assumed. This does not test red flashes.".into()}])
    }
}
