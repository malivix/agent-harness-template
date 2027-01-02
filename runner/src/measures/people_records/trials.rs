//! Compare the same set of tasks. Each task carries the same weight.
use super::{Answers, MeasureId, View, report};
use crate::engine::answer::{Amount, BaseValue, Place, Reason, Rests, Sides, Value};
use crate::fixture::Random;
use std::collections::BTreeMap;

pub(super) const ROW: MeasureId = MeasureId("pass-at-k");

/// Probability of at least one pass and of all passes without replacement.
fn rates(passes: u32, n: u32, k: u32) -> Result<[f64; 2], Reason> {
    if k == 0 || k > n || passes > n {
        return Err(Reason::NotRecorded);
    }
    // On the next draw, add the chance of a first pass after misses.
    // This also avoids subtracting two nearly equal numbers for rare passes.
    let mut any = if k > n - passes { 1.0 } else { 0.0 };
    let mut all = if k > passes { 0.0 } else { 1.0 };
    for i in 0..k {
        let left = f64::from(n - i);
        if k <= n - passes {
            any += (1.0 - any) * (f64::from(passes) / left);
        }
        if k <= passes {
            all *= f64::from(passes - i) / left;
        }
    }
    Ok([any, all])
}

type Pair = [[f64; 2]; 2];

/// Keep summation error small even when many task rates differ in magnitude.
fn mean(values: impl Iterator<Item = f64>, count: u32) -> f64 {
    let mut sum = 0.0;
    let mut correction = 0.0;
    for value in values {
        let adjusted = value - correction;
        let updated = sum + adjusted;
        correction = (updated - sum) - adjusted;
        sum = updated;
    }
    sum / f64::from(count)
}

fn averages(tasks: &[Pair], count: u32, k: u32, column: usize) -> (f64, f64) {
    let average = |side: usize| mean(tasks.iter().map(|task| task[side][column]), count);
    let (now, old) = (average(0), average(1));
    // At most a few rounding operations per draw, plus the paired means.
    let error = (4.0 * f64::from(k) + 4.0) * f64::EPSILON * now.max(old);
    if (now - old).abs() <= error {
        (old, old)
    } else {
        (now, old)
    }
}

fn paired(view: &View<'_>, k: u32, tasks: &[Pair]) -> Result<[(f64, f64); 2], Reason> {
    let n = u32::try_from(tasks.len()).map_err(|_size| Reason::TooLarge)?;
    let mut draws = [Vec::new(), Vec::new()];
    let mut seed = Random::new(0x7061_6972 + u64::from(k));
    for _ in 0..1000 {
        view.work().draw(1 + u64::from(n))?;
        let mut sum = [0.0; 2];
        for _ in tasks {
            let [now, old] = tasks[seed.below(n) as usize];
            for i in 0..2 {
                sum[i] += now[i] - old[i];
            }
        }
        for i in 0..2 {
            draws[i].push(sum[i] / f64::from(n));
        }
    }
    Ok(draws.map(|mut values| {
        values.sort_unstable_by(f64::total_cmp);
        (values[24], values[974])
    }))
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let trials = report(view)?
        .trials
        .as_ref()
        .filter(|t| t.complete && !t.tasks.is_empty())
        .ok_or(Reason::NotRecorded)?;
    let [now, old] = &trials.setups;
    if now.trim().is_empty() || old.trim().is_empty() || now.trim() == old.trim() {
        return Err(Reason::NotRecorded);
    }
    let k = trials.k;
    let mut tasks = BTreeMap::new();
    for (id, c, n, prior, total) in &trials.tasks {
        if id.trim().is_empty()
            || tasks.contains_key(id.trim())
            || k == 0
            || k > *n
            || k > *total
            || *c > *n
            || *prior > *total
        {
            return Err(Reason::NotRecorded);
        }
        view.work().draw(1 + 4 * u64::from(k))?;
        tasks.insert(id.trim(), [rates(*c, *n, k)?, rates(*prior, *total, k)?]);
    }
    let tasks: Vec<_> = tasks.into_values().collect();
    let count = u32::try_from(tasks.len()).map_err(|_size| Reason::TooLarge)?;
    let limits = paired(view, k, &tasks)?;
    for (index, (_, c, n, prior, total)) in trials.tasks.iter().enumerate() {
        out.completed_test(
            ROW,
            &format!("task {}", index + 1),
            BTreeMap::from([
                ("k", k as usize),
                ("passes", *c as usize),
                ("attempts", *n as usize),
                ("old_passes", *prior as usize),
                ("old_attempts", *total as usize),
            ]),
        );
    }
    out.looked(ROW, u64::from(count));
    for (i, name) in ["any pass", "all pass"].into_iter().enumerate() {
        let (current, earlier) = averages(&tasks, count, k, i);
        let (low, high) = limits[i];
        let value = |x| Value::exact(Amount::Number(x));
        let place = Place::project().named(name);
        let sides = Sides {
            head: value(current),
            bases: vec![BaseValue::same(value(earlier))],
        };
        let interval = if count == 1 {
            "One task cannot show between-task variation.".to_owned()
        } else {
            format!("95% paired bootstrap interval for the change [{low:.4}, {high:.4}].")
        };
        out.explain(ROW, &place, format!("{count} paired tasks, {k} attempts per draw. Earlier {earlier:.4}, change {:+.4}. {interval}",current-earlier));
        out.value(ROW, place, sides, Rests::OnPlace);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{averages, rates};
    #[test]
    fn a_real_difference_of_one_pass_in_a_billion_still_counts() {
        let pair = [rates(999_999_999, 1_000_000_000, 1).unwrap(), [1.0; 2]];
        let (now, old) = averages(&[pair], 1, 1, 0);
        assert!(now < old);
    }
    #[test]
    fn one_of_four_subsets_is_entirely_successful() {
        let [_, all] = rates(3, 4, 3).unwrap();
        assert_eq!(all.to_bits(), 0.25f64.to_bits());
    }

    #[test]
    fn small_samples_agree_with_enumeration() {
        for n in 1..=8u32 {
            for c in 0..=n {
                for k in 1..=n {
                    compare(c, n, k);
                }
            }
        }
    }

    fn compare(c: u32, n: u32, k: u32) {
        let mut counts = [0u32; 3];
        for subset in 0..1u32 << n {
            if subset.count_ones() == k {
                let successes = (subset & ((1 << c) - 1)).count_ones();
                counts[0] += u32::from(successes > 0);
                counts[1] += u32::from(successes == k);
                counts[2] += 1;
            }
        }
        for (i, p) in rates(c, n, k).unwrap().iter().enumerate() {
            assert!((p - f64::from(counts[i]) / f64::from(counts[2])).abs() < 1e-12);
        }
    }
}
