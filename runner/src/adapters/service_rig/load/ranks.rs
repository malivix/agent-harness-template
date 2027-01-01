//! Order statistics from linear subdivisions of powers of two.
//! Keep the values in each bin so a bin edge never moves a result over a limit.
use super::Reason;

#[derive(Default)]
pub(super) struct Histogram {
    bins: Vec<Vec<u32>>,
    size: usize,
}

impl Histogram {
    pub(super) fn record(&mut self, us: u32) {
        let shift = us.checked_ilog2().unwrap_or(0).saturating_sub(3);
        let index = (shift * 8 + (us >> shift)) as usize;
        if self.bins.len() <= index {
            self.bins.resize_with(index + 1, Vec::new);
        }
        self.bins[index].push(us);
        self.size += 1;
    }

    fn at(&mut self, mut rank: usize) -> Option<u32> {
        for bin in &mut self.bins {
            if rank < bin.len() {
                return Some(*bin.select_nth_unstable(rank).1);
            }
            rank -= bin.len();
        }
        None
    }

    pub(super) fn percentile(&mut self, percent: u32) -> Option<[f64; 3]> {
        let n = u32::try_from(self.size).ok()?;
        let needed = match percent {
            95 => 59,
            99 => 299,
            _ => return None,
        };
        if n < needed {
            return None;
        }
        let [lo, hi] = interval(n, percent)?;
        let center = (self.size * percent as usize).div_ceil(100) - 1;
        Some([self.at(lo)?, self.at(center)?, self.at(hi)?].map(f64::from))
    }
}

// For X ~ Binomial(n,p), use ranks L and U with P(X<L) and P(X>=U)
// each at most 5%. Generate weights relative to the mode to avoid
// underflow in p^n. Missing finite endpoints mean too few samples.
pub(super) fn interval(n: u32, percent: u32) -> Option<[usize; 2]> {
    let p = f64::from(percent);
    let odds = p / (100.0 - p);
    let mode = (n + 1) * percent / 100;
    let mut weights = vec![0.0; n as usize + 1];
    weights[mode as usize] = 1.0;
    for k in (1..=mode).rev() {
        weights[k as usize - 1] = weights[k as usize] * f64::from(k) / f64::from(n - k + 1) / odds;
    }
    for k in mode..n {
        weights[k as usize + 1] = weights[k as usize] * f64::from(n - k) / f64::from(k + 1) * odds;
    }
    let tail = weights.iter().sum::<f64>() * 0.05;
    let trim = |masses: &[f64]| {
        let mut sum = 0.0;
        masses
            .iter()
            .take_while(|&&weight| {
                sum += weight;
                sum <= tail
            })
            .count()
    };
    let low = trim(&weights).checked_sub(1)?;
    weights.reverse();
    let high = (n as usize).checked_sub(trim(&weights))?;
    (high < n as usize).then_some([low, high])
}

pub(super) fn summary(values: &mut [f64]) -> Result<[f64; 3], Reason> {
    let n = u32::try_from(values.len()).map_err(|_error| Reason::TooLarge)?;
    let [low, high] = interval(n, 50).ok_or(Reason::TooFewValues)?;
    let mid = values.len() / 2;
    let mut at = |i| *values.select_nth_unstable_by(i, f64::total_cmp).1;
    let center = if n.is_multiple_of(2) {
        at(mid - 1).midpoint(at(mid))
    } else {
        at(mid)
    };
    Ok([at(low), center, at(high)])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supported_ranks_include_the_finite_tail_at_minimum_size() {
        let mut h = Histogram::default();
        for n in 1..=300 {
            h.record(n);
            assert_eq!(h.percentile(95).is_some(), n >= 59);
            assert_eq!(h.percentile(99).is_some(), n >= 299);
        }
        assert_eq!(h.percentile(95).unwrap()[1].to_bits(), 285.0_f64.to_bits());
        assert_eq!(h.percentile(99).unwrap()[1].to_bits(), 297.0_f64.to_bits());
        assert_eq!(interval(5, 50), Some([0, 4]));
        assert_eq!(interval(4, 50), None);
    }
    #[test]
    fn tied_values_and_histogram_edges_match_direct_selection() {
        let mut samples = vec![0, u32::MAX, 0, 1, 1, 7, 8, 15, 16, 31, 32];
        samples.extend((0..32).flat_map(|i| [1_u32 << i, (1_u32 << i) - 1, (1_u32 << i) + 1]));
        let mut h = Histogram::default();
        for &v in samples.iter().rev() {
            h.record(v);
        }
        samples.sort_unstable();
        for (i, &v) in samples.iter().enumerate() {
            assert_eq!(h.at(i), Some(v));
        }
    }
}
