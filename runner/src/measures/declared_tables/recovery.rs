//! Arithmetic on declared assumptions. The runner never contacts a queue or a store.
use crate::config::declared::{Promise, Queue, Quorum};
use crate::engine::answer::{Amount, Place, Reason, Rests, Sides, Value};
use crate::measures::{Answers, Crossing, MeasureId, View};
use std::collections::BTreeSet;

pub(super) const QUEUE: MeasureId = MeasureId("queue-drain-time");
pub(super) const QUORUM: MeasureId = MeasureId("quorum-overlap");

fn validate(
    view: &View<'_>,
    out: &mut Answers<'_>,
    row: MeasureId,
    entries: &[impl Promise],
) -> Result<(), Reason> {
    if entries.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    let mut names = BTreeSet::new();
    out.looked(row, entries.len() as u64);
    for (name, source, version) in entries.iter().map(Promise::header) {
        view.work()
            .draw(1 + name.len() as u64 + source.len() as u64)?;
        if version != 1
            || source.trim().is_empty()
            || name.trim().is_empty()
            || name.contains(['\n', '\r'])
            || !names.insert(name)
        {
            return Err(Reason::UnknownForm);
        }
    }
    Ok(())
}

// Keep the decimal duty fraction as an integer ratio. In particular,
// 100 workers active 29% of the time can keep up with exactly 29 arrivals.
fn fraction(value: f64) -> Result<(u128, u128), Reason> {
    if !(0.0..=1.0).contains(&value) {
        return Err(Reason::UnknownForm);
    }
    if value == 0.0 {
        return Ok((0, 1));
    }
    let text = value.to_string();
    let Some(s) = text.strip_prefix("0.") else {
        return Ok((1, 1));
    };
    let digits = u32::try_from(s.len()).map_err(|_size| Reason::TooLarge)?;
    let scale = 10u128.checked_pow(digits).ok_or(Reason::TooLarge)?;
    Ok((s.parse().map_err(|_number| Reason::UnknownForm)?, scale))
}
fn product(a: u128, b: u128) -> Result<u128, Reason> {
    a.checked_mul(b).ok_or(Reason::TooLarge)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "Only the displayed figures are rounded. The limit uses exact integer division."
)]
fn ratio(numerator: u128, denominator: u128) -> f64 {
    numerator as f64 / denominator as f64
}

fn estimate(q: &Queue, out: &mut Answers<'_>) -> Result<(), Reason> {
    let arrival = u128::from(q.arrivals_per_second);
    let waiting = match (q.backlog, q.outage_seconds) {
        (Some(n), None) => u128::from(n),
        (None, Some(duration)) => arrival * u128::from(duration),
        _ => return Err(Reason::UnknownForm),
    };
    let (active, scale) = fraction(q.active_fraction)?;
    let rate = u128::from(q.workers) * u128::from(q.per_worker_per_second);
    let capacity = product(rate, active)?;
    let spare = capacity.saturating_sub(product(arrival, scale)?);
    let (suffix, value, over, note) = if waiting > 0 && spare == 0 {
        (
            "never drains",
            Value::count(1),
            true,
            "The queue never drains at these rates.".to_owned(),
        )
    } else {
        let backlog = product(waiting, scale)?;
        let denominator = spare.max(1);
        let time = ratio(backlog, denominator);
        let over = backlog.div_ceil(denominator) > u128::from(q.recovery_seconds);
        (
            "seconds",
            Value::exact(Amount::Number(time)),
            over,
            format!("The queue drains in {time} seconds."),
        )
    };
    let place = Place::project().named(&format!("{} {suffix}", q.name));
    let effective = ratio(capacity, scale);
    out.declared_result(
        QUEUE,
        &place,
        if over {
            Crossing::Beyond
        } else {
            Crossing::Within
        },
    );
    let Queue {
        workers,
        per_worker_per_second,
        active_fraction,
        recovery_seconds,
        ..
    } = q;
    out.explain(
        QUEUE,
        &place,
        format!(
            "{note} {waiting} items wait. {workers} workers at {per_worker_per_second} per second \
        with active fraction {active_fraction} handle {effective} per second. \
        {arrival} arrive per second. The target is {recovery_seconds} seconds."
        ),
    );
    out.value(QUEUE, place, Sides::head(value), Rests::OnScope);
    Ok(())
}

pub(super) fn queues(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let models = &view.declared()?.queues;
    validate(view, out, QUEUE, models)?;
    for q in models {
        estimate(q, out)?;
    }
    Ok(())
}

fn shared(q: &Quorum) -> Result<u32, Reason> {
    if q.membership.trim().is_empty()
        || q.membership != q.read_membership
        || q.membership != q.write_membership
        || !(1..=q.replicas).contains(&q.read)
        || !(1..=q.replicas).contains(&q.write)
    {
        return Err(Reason::UnknownForm);
    }
    Ok(q.write.saturating_sub(q.replicas - q.read))
}
pub(super) fn quorums(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let models = &view.declared()?.quorums;
    validate(view, out, QUORUM, models)?;
    for q in models {
        view.work().draw(q.membership.len() as u64)?;
        let count = shared(q)?;
        let place = Place::project().named(&format!("{} replicas", q.name));
        if !q.fresh_reads {
            out.informational(QUORUM, &place);
        }
        let margin = i64::from(q.read) + i64::from(q.write) - i64::from(q.replicas);
        let note = if q.fresh_reads {
            "Overlap alone cannot prove fresh reads."
        } else {
            "The design makes no promise of fresh reads."
        };
        let Quorum {
            read,
            write,
            replicas,
            ..
        } = q;
        out.explain(
            QUORUM,
            &place,
            format!(
                "{read} read responses plus {write} write responses minus {replicas} replicas \
            give {margin}. At least {count} replicas are shared. {note}"
            ),
        );
        out.value(
            QUORUM,
            place,
            Sides::head(Value::count(u64::from(count))),
            Rests::OnScope,
        );
    }
    Ok(())
}
