//! Fuel, work and the memory budget.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::super::answer::Reason;
use super::super::facts::{FactGroup, FactSet};
use super::super::{Budget, Fuel};
use super::Work;

const IMPORTS: FactSet = FactSet::of(&[FactGroup::Imports]);

#[test]
fn fuel_ends_and_stays_empty() {
    let mut fuel = Fuel::new(10);
    assert_eq!(fuel.draw(4), Ok(()));
    assert_eq!(fuel.draw(7), Err(Reason::OutOfFuel));
    assert_eq!(fuel.draw(1), Err(Reason::OutOfFuel), "no way back");
    assert_eq!(fuel.spent(), 10);
}

#[test]
fn fuel_grows_with_the_size() {
    let spent = |mut fuel: Fuel| {
        // Two draws are more than any tank holds, and the last one takes the rest.
        while fuel.draw(u64::MAX).is_ok() {}
        fuel.spent()
    };
    assert_eq!(spent(Fuel::for_text(100)), 1_400);
    assert_eq!(spent(Fuel::for_tree(100)), 2_600);
    assert_eq!(spent(Fuel::for_text(usize::MAX)), u64::MAX);
}

#[test]
fn work_stops_for_good_at_its_limit() {
    let work = Work::new(10, None, IMPORTS);
    assert_eq!(work.draw(10), Ok(()));
    assert_eq!(work.draw(1), Err(Reason::WorkLimit));
    assert_eq!(work.draw(0), Err(Reason::WorkLimit), "a unit cannot go on");
    assert_eq!(work.spent(), 10);
}

#[test]
fn work_asks_for_the_time_only_now_and_then() {
    let now = Instant::now();
    let past = now.checked_sub(Duration::from_secs(1)).unwrap_or(now);
    let work = Work::new(u64::MAX, Some(past), IMPORTS);
    assert_eq!(work.draw(1), Ok(()));
    assert_eq!(work.draw(1 << 20), Err(Reason::Deadline));
    assert_eq!(work.draw(1), Err(Reason::Deadline));
    let gate = Work::new(u64::MAX, None, IMPORTS);
    assert_eq!(gate.draw(1 << 40), Ok(()));
}

#[test]
fn work_knows_the_declared_facts() {
    let work = Work::new(10, None, IMPORTS);
    assert_eq!(work.need(FactGroup::Imports), Ok(()));
    assert_eq!(work.need(FactGroup::Links), Err(Reason::UndeclaredFact));
    assert_eq!(work.draw(1), Err(Reason::UndeclaredFact), "it stays");
}

#[test]
fn a_part_has_its_own_steps() {
    let work = Work::new(1, None, IMPORTS);
    let part = work.part(100);
    assert_eq!(part.draw(100), Ok(()));
    assert_eq!(work.draw(1), Ok(()));
    assert_eq!(part.draw(1), Err(Reason::WorkLimit));
}

#[test]
fn the_budget_is_never_exceeded() {
    let budget = Budget::new(100);
    let used = AtomicU64::new(0);
    let most = AtomicU64::new(0);
    std::thread::scope(|scope| {
        for worker in 0..8_u64 {
            let (budget, used, most) = (&budget, &used, &most);
            scope.spawn(move || {
                for round in 0..200 {
                    // Some ask for more than there is. They get all of it and do not hang.
                    let ticket = budget.reserve(1 + (worker * 37 + round) % 130);
                    let now = used.fetch_add(ticket.bytes(), Ordering::SeqCst) + ticket.bytes();
                    most.fetch_max(now, Ordering::SeqCst);
                    used.fetch_sub(ticket.bytes(), Ordering::SeqCst);
                }
            });
        }
    });
    assert!(most.into_inner() <= 100);
    assert_eq!(budget.reserve(100).bytes(), 100, "all of it came back");
}

#[test]
fn one_optional_comparison_cannot_invalidate_completed_rows() {
    let shared = Work::new(900, None, IMPORTS);
    shared.draw(200).unwrap();
    let local = shared.part(shared.left());
    local.draw(500).unwrap();
    assert_eq!(local.draw(201), Err(Reason::WorkLimit));
    assert_eq!(shared.settle(&local), Err(Reason::WorkLimit));
    assert_eq!(shared.stopped(), None);
    assert_eq!(shared.spent(), 700);
    assert_eq!(shared.left(), 200);
    shared.draw(200).unwrap();
}

#[test]
fn an_expired_optional_comparison_keeps_completed_rows() {
    let shared = Work::new(
        200_000,
        Some(Instant::now().checked_sub(Duration::from_secs(1)).unwrap()),
        IMPORTS,
    );
    let local = shared.part(shared.left());
    assert_eq!(local.draw(100_000), Err(Reason::Deadline));
    assert_eq!(shared.settle(&local), Err(Reason::Deadline));
    assert_eq!(shared.stopped(), None);
    assert_eq!(shared.left(), 100_000);
}
