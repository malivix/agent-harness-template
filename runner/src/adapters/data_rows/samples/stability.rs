//! Reconstruct the simulated boundary from one split of the pooled bin counts.
use super::{Deserialize, Feature, Reading, Reason, digest};

#[test]
fn the_order_of_identical_terms_does_not_change_the_score() {
    let b = Bins {
        scheme: "a".repeat(64),
        seed: 0,
        draws: 100,
        percentile: 95,
        reference: vec![0, 0, 0, 0, 2],
        current: vec![2, 2, 2, 2, 0],
        boundary: vec![0, 2, 0, 0, 0],
    };
    let (observed, cut) = b.compare(&b, 2, 8, 1.0).unwrap();
    assert_eq!(observed.to_bits(), cut.to_bits());
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Bins {
    scheme: String,
    seed: u32,
    draws: u32,
    percentile: u32,
    reference: Vec<u32>,
    current: Vec<u32>,
    boundary: Vec<u32>,
}

fn valid(counts: &[u32], size: usize, total: u32) -> bool {
    counts.len() == size && counts.iter().map(|&x| u64::from(x)).sum::<u64>() == u64::from(total)
}

impl Bins {
    fn compare(&self, head: &Self, n: u32, m: u32, ks: f64) -> Result<(f64, f64), Reason> {
        let size = self.reference.len();
        if !(2..=128).contains(&size)
            || !(1..=10_000).contains(&self.draws)
            || !(1..=99).contains(&self.percentile)
            || !digest(&self.scheme)
            || !valid(&self.reference, size, n)
            || !valid(&self.current, size, m)
            || !valid(&self.boundary, size, n)
        {
            return Err(Reason::UnknownForm);
        }
        if self.scheme != head.scheme
            || self.reference != head.reference
            || self.seed != head.seed
            || self.percentile != head.percentile
            || self.draws != head.draws
        {
            return Err(Reason::UnclearLink);
        }
        let half = f64::from(u32::try_from(size).map_err(|_error| Reason::TooLarge)?) / 2.0;
        let term = |a, b| {
            let p = (f64::from(a) + 0.5) / (f64::from(n) + half);
            let q = (f64::from(b) + 0.5) / (f64::from(m) + half);
            // The score must be identical when a split and its complement swap.
            let difference = (p - q).abs();
            difference * (difference / p.min(q)).ln_1p()
        };
        let mut scores = Vec::with_capacity(size);
        let mut limits = Vec::with_capacity(size);
        let (mut left, mut right) = (0u32, 0u32);
        for ((&a, &b), &x) in self.reference.iter().zip(&self.current).zip(&self.boundary) {
            // The largest gap over all values also bounds the gap at each cut point.
            left += a;
            right += b;
            let gap = (f64::from(left) / f64::from(n) - f64::from(right) / f64::from(m)).abs();
            if gap > ks + 2.0 * f64::EPSILON {
                return Err(Reason::UnknownForm);
            }
            let y = (a + b).checked_sub(x).ok_or(Reason::UnknownForm)?;
            scores.push(term(a, b));
            limits.push(term(x, y));
        }
        // A permutation of the same terms must give the same floating-point sum.
        let sum = |mut terms: Vec<f64>| {
            terms.sort_unstable_by(f64::total_cmp);
            terms.into_iter().sum::<f64>()
        };
        Ok((sum(scores), sum(limits)))
    }

    pub(super) fn reading(
        &self,
        name: String,
        n: u32,
        series: &[(u32, &Feature)],
    ) -> Result<Reading, Reason> {
        let mut values = Vec::new();
        let mut limit = None;
        for &(m, feature) in series {
            let bins = feature.bins.as_ref().ok_or(Reason::NoBaseReport)?;
            let (index, cut) = bins.compare(self, n, m, feature.ks)?;
            limit.get_or_insert(cut);
            values.push(index);
        }
        let settings = (
            self.reference.len(),
            self.seed,
            self.draws,
            self.percentile,
            limit.ok_or(Reason::ReportCut)?,
        );
        Ok(Reading {
            name,
            unit: "index".into(),
            values,
            simulation: Some(settings),
        })
    }
}
