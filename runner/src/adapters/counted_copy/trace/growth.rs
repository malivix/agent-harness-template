//! Compare measured block counts on the same size and seed grid.
use super::super::{EvidenceFact, GROWTH, text_of};
use super::{Examples, Reason, Report};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::Path;

const PROTOCOL: &str = "sized-seeds-v1";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Suite {
    sizes: Vec<u32>,
    seeds: Vec<u32>,
}

pub(in crate::adapters::counted_copy) fn read(
    path: &Path,
    root: &Path,
    revision: &str,
    bases: &[String],
    item: &str,
) -> Result<Vec<EvidenceFact>, Reason> {
    let [base] = bases else {
        return Err(Reason::NoMergeBase);
    };
    let Examples {
        report,
        walks,
        data,
        ..
    } = Examples::read(path, root, revision, PROTOCOL)?;
    let suite: Suite = serde_json::from_slice(&data).map_err(|_error| Reason::UnknownForm)?;
    suite.validate()?;
    let old_text = text_of(&crate::adapters::tool_reports::base_of(path))?;
    if old_text.len() > 8 << 20 {
        return Err(Reason::TooLarge);
    }
    let old: Report = serde_json::from_str(&old_text).map_err(|_error| Reason::UnknownForm)?;
    let now = &report.original.input;
    let prior = &old.original.input;
    if old.comparison_suite.as_deref() != Some(PROTOCOL)
        || old.function != report.function
        || old.path != report.path
        || old.suite != report.suite
        || old.original.tests != report.original.tests
        || now.suite != prior.suite
        || now.target != prior.target
        || now.build != prior.build
        || old.line == 0
        || report.line == 0
        || old.calls.len() != report.calls.len()
        || !super::digest(&prior.source)
    {
        return Err(Reason::OtherTree);
    }
    let previous = old.check(base)?;
    let value = suite.slope(&report, &walks)?;
    let before = suite.slope(&old, &previous)?;
    // The measure checks these against its indexed base, including in
    // in-memory fixtures. Never open a path taken from a base report.
    let link = serde_json::to_string(&(old.line, &prior.source, &old.suite, &prior.suite))
        .map_err(|_error| Reason::UnknownForm)?;
    Ok(vec![EvidenceFact {
        row: GROWTH.into(),
        item: item.into(),
        path: Some(report.path),
        line: Some(report.line),
        name: Some(report.function),
        value,
        base: Some(before),
        unit: Some("power".into()),
        text: Some(link),
        tries: None,
    }])
}

impl Suite {
    fn validate(&self) -> Result<(), Reason> {
        if self.sizes.len() < 3 || self.seeds.is_empty() {
            return Err(Reason::TooFewValues);
        }
        if self.sizes.len().saturating_mul(self.seeds.len()) > 256
            || self.sizes[0] == 0
            || self
                .sizes
                .windows(2)
                .any(|p| p[0].checked_mul(2) != Some(p[1]))
            || self.seeds.iter().collect::<BTreeSet<_>>().len() != self.seeds.len()
        {
            return Err(Reason::UnknownForm);
        }
        Ok(())
    }

    fn slope(&self, report: &Report, walks: &[Vec<usize>]) -> Result<f64, Reason> {
        let width = self.seeds.len();
        if self.sizes.len() * width != walks.len() || report.original.tests.len() != walks.len() {
            return Err(Reason::ReportCut);
        }
        let mut peaks = vec![0; self.sizes.len()];
        for (i, walk) in walks.iter().enumerate() {
            let test = &report.original.tests[i];
            let [count] = walk.as_slice() else {
                return Err(Reason::ReportCut);
            };
            if test.id != format!("case-{i}")
                || test.calls != 1
                || report.calls[i].test != test.id
                || *count == 0
            {
                return Err(Reason::UnknownForm);
            }
            let n = u32::try_from(*count).map_err(|_error| Reason::TooLarge)?;
            peaks[i / width] = peaks[i / width].max(n);
        }
        fit(&peaks[peaks.len() / 2..])
    }
}

// Consecutive doublings put the log2 sizes one unit apart. Translation
// of their origin has no effect on the least-squares slope.
fn fit(counts: &[u32]) -> Result<f64, Reason> {
    if counts.len() < 2 || counts.contains(&0) {
        return Err(Reason::TooFewValues);
    }
    let mut hull: Vec<(f64, f64)> = Vec::new();
    let scale = f64::from(counts[0]);
    for (&count, i) in counts.iter().zip(0_u32..) {
        let (x, y) = (f64::from(i), (f64::from(count) / scale).log2());
        while let [.., (a, b), (c, d)] = hull.as_slice() {
            // The log ratios of positive u32 counts are within ±32.
            // Treat a turn lost in subtraction roundoff as collinear.
            let error = 8.0 * 32.0 * f64::EPSILON * (x - a);
            if (d - b) * (x - c) - (y - d) * (c - a) > error {
                break;
            }
            hull.pop();
        }
        hull.push((x, y));
    }
    // Centre x before multiplying by y so a point on the mean contributes
    // exactly zero even when its log cannot be represented exactly.
    let n = f64::from(u32::try_from(hull.len()).map_err(|_error| Reason::TooLarge)?);
    let sum = hull.iter().map(|p| p.0).sum::<f64>();
    let (mut xy, mut xx) = (0.0, 0.0);
    for (x, y) in hull {
        let centred = n * x - sum;
        xy += centred * y;
        xx += centred * x;
    }
    // Keep 40 binary fractional bits so subtracting two slopes preserves
    // the exact half-step boundary despite log rounding.
    let units = 2.0_f64.powi(40);
    Ok((xy / xx * units).round_ties_even() / units)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ignore_points_below_the_upper_hull_and_use_all_its_vertices() {
        // Remaining points (0,0), (1,3), (3,4) have slope 17/14.
        let actual = fit(&[1, 8, 2, 16]).unwrap();
        assert!((actual - 17.0 / 14.0).abs() < 1e-12);
        assert!(fit(&[8, 8, 8]).unwrap().abs() < 1e-12);
        assert_eq!(fit(&[4]), Err(Reason::TooFewValues));
        assert_eq!(fit(&[0, 2]), Err(Reason::TooFewValues));
    }

    #[test]
    fn a_half_step_is_not_beyond_the_limit() {
        let old = fit(&[1, 7, 2]).unwrap();
        let now = fit(&[1, 2, 4]).unwrap();
        assert!(now - old <= 0.5);
    }

    #[test]
    fn scaling_the_counts_preserves_the_hull_and_limit() {
        let expected = fit(&[1, 2, 4, 4]).unwrap();
        let actual = fit(&[7, 14, 28, 28]).unwrap();
        let delta = fit(&[1, 3, 8]).unwrap() - fit(&[7, 14, 28]).unwrap();
        assert!(
            (actual - expected).abs() < 1e-12 && delta <= 0.5,
            "{actual} {expected} {delta}"
        );
    }

    #[test]
    fn every_seed_must_run_for_each_doubling() {
        for (sizes, seeds) in [
            (vec![1, 2], vec![0]),
            (vec![1, 2, 8], vec![0]),
            (vec![1, 2, 4], vec![2, 2]),
            (vec![0, 0, 0], vec![1]),
        ] {
            Suite { sizes, seeds }.validate().unwrap_err();
        }
    }
}
