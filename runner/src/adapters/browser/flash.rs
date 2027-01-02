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
        // Each event records which regions crossed in each direction. Pair only
        // transitions in the same regions. A pair consumes both transitions.
        let mut previous = vec![None; self.areas.len()];
        let mut ends = Vec::new();
        for pair in self.samples.windows(2) {
            let mut weight = 0;
            let mut start = pair[1].0;
            for (i, (&a, &b)) in pair[0].1.iter().zip(&pair[1].1).enumerate() {
                if a.min(b) >= 800 || a.abs_diff(b) < 100 {
                    continue;
                }
                let up = b > a;
                let time = pair[1].0;
                match previous[i] {
                    Some((other, t)) if other != up && time - t < 1000 => {
                        weight += u32::from(self.areas[i]);
                        start = start.min(t);
                        previous[i] = None;
                    }
                    _ => previous[i] = Some((up, time)),
                }
            }
            if weight >= 25 {
                ends.push((start, pair[1].0));
            }
        }
        let mut peak = 0;
        for (i, (_, end)) in ends.iter().enumerate() {
            let count = ends[..=i]
                .iter()
                .rev()
                .take_while(|(_, t)| end - t < 1000)
                .filter(|(start, _)| end - start < 1000)
                .count();
            peak = peak.max(u32::try_from(count).map_err(|_error| Reason::TooLarge)?);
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
