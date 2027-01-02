//! Median pairwise change in waiting time per unit of elapsed time.
use super::{Deserialize, EvidenceFact, Reason, records};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Series {
    revision: String,
    complete: bool,
    queue: String,
    unit: String,
    window: u32,
    reset: bool,
    count: usize,
    samples: Vec<[u32; 2]>,
}

#[derive(Clone, Copy)]
struct Slope {
    change: i64,
    elapsed: i64,
}

impl Slope {
    // Each elapsed time fits in 31 bits. A difference of two lags fits in 32
    // magnitude bits. Keep cross products exact, including opposite signs.
    fn cross(self, other: Self) -> i128 {
        i128::from(self.change) * i128::from(other.elapsed)
    }

    fn middle(self, other: Self) -> Result<f64, Reason> {
        let sum = self.cross(other) + other.cross(self);
        let part = u64::try_from(sum.unsigned_abs()).map_err(|_error| Reason::TooLarge)?;
        let whole =
            u64::try_from(2 * self.elapsed * other.elapsed).map_err(|_error| Reason::TooLarge)?;
        let number = |n| {
            crate::engine::answer::Amount::Count(n)
                .as_number()
                .ok_or(Reason::Undefined)
        };
        let value = number(part)? / number(whole)?;
        Ok(if sum < 0 { -value } else { value })
    }
}

impl Series {
    fn readings(&self, head: &Self) -> Result<[f64; 2], Reason> {
        if self.queue != head.queue
            || !records::label(&self.queue)
            || self.unit != "ms"
            || self.window != head.window
        {
            return Err(Reason::UnclearLink);
        }
        if !self.complete
            || self.reset
            || self.count != self.samples.len()
            || self.count < 2
            || self.samples[0][0] != 0
            || self.samples[self.count - 1][0] != self.window
            || self.samples.windows(2).any(|p| p[0][0] >= p[1][0])
        {
            return Err(Reason::ReportCut);
        }
        if self.count > 512 || i32::try_from(self.window).is_err() {
            return Err(Reason::TooLarge);
        }
        let mut slopes = Vec::with_capacity(self.count * (self.count - 1) / 2);
        for (i, &[t, lag]) in self.samples.iter().enumerate() {
            for &[earlier, old] in &self.samples[..i] {
                slopes.push(Slope {
                    change: i64::from(lag) - i64::from(old),
                    elapsed: i64::from(t - earlier),
                });
            }
        }
        // Select the median in linear time in the number of pairs.
        let order = |a: &Slope, b: &Slope| a.cross(*b).cmp(&b.cross(*a));
        let n = slopes.len();
        let (below, upper, _) = slopes.select_nth_unstable_by(n / 2, order);
        let lower = if n.is_multiple_of(2) {
            below
                .iter()
                .copied()
                .max_by(order)
                .ok_or(Reason::Undefined)?
        } else {
            *upper
        };
        let median = lower.middle(*upper)?;
        Ok([median, f64::from(self.samples[self.count - 1][1])])
    }
}

pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, before) = records::snapshots::<Series>(text, tree, bases, |w| &w.revision)?;
    let now = head.readings(&head)?;
    let prior = before
        .iter()
        .map(|w| w.readings(&head))
        .collect::<Result<Vec<_>, _>>()?;
    let payload = (head.window, head.count, now[1], &prior);
    Ok(vec![EvidenceFact {
        row: "consumer-lag-slope".into(),
        item: item.into(),
        unit: Some("s/s".into()),
        name: Some(head.queue),
        value: now[0],
        base: match prior.as_slice() {
            [one] => Some(one[0]),
            _ => None,
        },
        text: Some(serde_json::to_string(&payload).map_err(|_error| Reason::UnknownForm)?),
        path: None,
        line: None,
        tries: None,
    }])
}
