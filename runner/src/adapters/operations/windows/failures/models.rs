//! Likelihood estimates on a fixed interval. Normalize the exposure endpoint to one.

/// The exponential likelihood has a finite maximum when the mean is before halfway.
/// Basic Musa on execution time has the same mean curve as Goel–Okumoto.
pub(super) fn remaining(count: f64, mean: f64) -> Option<f64> {
    if mean >= 0.5 || mean <= 0.0 {
        return None;
    }
    let (mut lo, mut hi) = (0.0, 1.0 / mean);
    for _ in 0..80 {
        let x = f64::midpoint(lo, hi);
        let predicted = if x < 0.001 {
            0.5 - x / 12.0 + x.powi(3) / 720.0
        } else {
            1.0 / x - 1.0 / x.exp_m1()
        };
        if predicted > mean {
            lo = x;
        } else {
            hi = x;
        }
    }
    let estimate = count / hi.exp_m1();
    (estimate.is_finite() && estimate > 0.0).then_some(estimate)
}

/// For L faults left, integrated fault exposure is L plus the sum of failure times.
/// Maximize over the per-fault intensity first. Compare neighboring integer L values.
pub(super) fn finite_population(count: f64, sum: f64) -> Option<f64> {
    if count == 0.0 || 2.0 * sum >= count + 1.0 {
        return None;
    }
    let rising = |left: u32| {
        let n = f64::from(left);
        (count / (n + 1.0)).ln_1p() > count * (1.0 / (n + sum)).ln_1p()
    };
    let (mut lo, mut hi) = (0u32, 1u32);
    while rising(hi) {
        hi = hi.checked_mul(2)?;
    }
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if rising(mid) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    Some(f64::from(lo))
}

/// Match the maximum of the Musa–Okumoto profile likelihood including the
/// constant-rate boundary. Use c = ln(1 + b) for the normalized time parameter.
pub(super) fn logarithmic(times: &[f64], count: f64, hours: f64) -> Option<f64> {
    if times.is_empty() {
        return None;
    }
    let score = |c: f64| {
        let b = c.exp_m1();
        times.iter().map(|t| 1.0 / (1.0 + b * t)).sum::<f64>() / count + (-c).exp_m1() / c
    };
    let likelihood = |c: f64| {
        let b = c.exp_m1();
        count * (b / c).ln() - times.iter().map(|t| (b * t).ln_1p()).sum::<f64>()
    };
    let mut best = None;
    let mut maximum = 0.0;
    let mut left = 1e-8;
    let mut positive = score(left) > 0.0;
    for _ in 0..102 {
        let right = left * 1.25;
        let going_up = score(right) > 0.0;
        if positive && !going_up {
            let (mut lo, mut hi) = (left, right);
            for _ in 0..52 {
                let mid = f64::midpoint(lo, hi);
                if score(mid) > 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let value = likelihood(hi);
            if value > maximum {
                maximum = value;
                best = Some(-count * (-hi).exp_m1() / (hi * hours));
            }
        }
        left = right;
        positive = going_up;
    }
    best
}
