//! Asks the compiler whether a mutant that nobody noticed is the same program.
//!
//! Equal code proves it. Other code proves nothing. A small function can be missing in the code of
//! its crate, and then every mutant of it looks equal: so a third text that surely differs has to
//! give other code before the answer counts.

use std::collections::BTreeSet;
use std::time::Instant;

use super::list::Numbered;
use super::schema;
use super::shop::Shop;
use super::suite::Suite;

/// The most mutants that are compared. Each one costs up to two builds.
const MOST: usize = 10;

/// The numbers of the `survivors` that are the same program, and how many were compared. The copy
/// holds the files of the checkout as they are.
pub(super) fn find(
    suite: &dyn Suite,
    shop: &Shop<'_>,
    survivors: &[&Numbered],
    until: Instant,
) -> (BTreeSet<u32>, usize) {
    let mut equal = BTreeSet::new();
    let mut compared = 0;
    for own in survivors.iter().take(MOST) {
        if Instant::now() >= until {
            break;
        }
        let Some(is_equal) = is_equal(suite, shop, own, until) else {
            continue;
        };
        compared += 1;
        if is_equal {
            equal.insert(own.id);
        }
    }
    (equal, compared)
}

/// `None` when nobody can tell.
fn is_equal(suite: &dyn Suite, shop: &Shop<'_>, own: &Numbered, until: Instant) -> Option<bool> {
    let edit = own.place.edit.as_ref().ok()?;
    let file = shop.room.tree().join(&own.path);
    let text = std::fs::read_to_string(shop.checkout.join(&own.path)).ok()?;
    let code = |other: &str| {
        std::fs::write(&file, other).ok()?;
        suite.code(&own.path, until)
    };
    let compare = || {
        let plain = code(&text)?;
        if code(&schema::apply(own.language, &text, edit))? != plain {
            return Some(false);
        }
        (code(&schema::apply_end(own.language, &text, edit))? != plain).then_some(true)
    };
    let answer = compare();
    // The next one starts from the text as it is.
    std::fs::write(&file, &text).ok()?;
    answer
}
