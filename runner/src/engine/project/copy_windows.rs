//! Picks the windows of tokens that the search for copies starts from.

use super::super::facts::CopyMark;
use super::hashes::fold;
use super::token_facts::TokenFacts;

/// Tokens in a window.
pub(in crate::engine) const WINDOW: usize = 30;
/// Windows of which at least one is taken. So two equal runs of `WINDOW + CHOICE - 1` = 60
/// tokens always share a mark, and about one token of 16 has one.
const CHOICE: usize = 31;
/// The factor of the rolling hash, and the one that spreads its bits. Any odd numbers do.
const FACTORS: [u64; 2] = [0x9e37_79b9_7f4a_7c15, 0xd6e8_feb8_6659_fd93];

/// The marks of a file.
///
/// All names count as one, and so do all numbers and texts: a copy with new names has the same
/// marks. The windows go over the whole file, also over the ends of functions. Whoever wants
/// copies inside of functions compares the tokens with the rows of the functions.
///
/// This is winnowing: of each `CHOICE` windows in a row the one with the smallest hash is taken,
/// and it stays taken as long as it is one of them. So a table of equal rows gets few marks.
///
/// The hash is the same in each run, because the choice decides which copies a crowded text shows.
/// A prepared file gains nothing from that: two equal runs share a mark with any hash, what is
/// reported was compared, and a window that many places share is a doubt.
pub(in crate::engine) fn copy_marks(facts: &TokenFacts) -> Vec<CopyMark> {
    let [factor, spread] = FACTORS;
    let code_of = |number: u32| fold(u64::from(number) ^ spread, factor);
    let (name, value) = (code_of(u32::MAX), code_of(u32::MAX - 1));
    let oldest = (0..WINDOW).fold(1_u64, |power, _| power.wrapping_mul(factor));
    let mut marks = Vec::new();
    // The last tokens with their codes, and the last windows.
    let mut tokens = [(0_u32, 0_u64); WINDOW];
    let mut windows = [(u64::MAX, 0_u32); CHOICE];
    let mut taken = usize::MAX;
    let (mut hash, mut seen) = (0_u64, 0_usize);
    for (token, &number) in (0..).zip(&facts.number) {
        if number == TokenFacts::UNWRITTEN {
            continue;
        }
        let code = match number {
            0..TokenFacts::OPERANDS => code_of(number),
            _ if facts.name(number).is_some() => name,
            _ => value,
        };
        let place = seen % WINDOW;
        hash = hash.wrapping_mul(factor).wrapping_add(code);
        hash = hash.wrapping_sub(tokens[place].1.wrapping_mul(oldest));
        tokens[place] = (token, code);
        seen += 1;
        let Some(window) = seen.checked_sub(WINDOW) else {
            continue;
        };
        // The next place holds the oldest token, the first one of this window.
        let first = tokens[seen % WINDOW].0;
        windows[window % CHOICE] = (fold(hash ^ factor, spread), first);
        let Some(oldest_window) = (window + 1).checked_sub(CHOICE) else {
            continue;
        };
        let newest = windows[window % CHOICE].0;
        let is_gone = taken == usize::MAX || taken < oldest_window;
        if is_gone {
            // The last one of equal ones stays the longest.
            let smallest =
                (oldest_window..=window).min_by_key(|at| (windows[at % CHOICE].0, window - at));
            taken = smallest.unwrap_or(window);
        } else if newest < windows[taken % CHOICE].0 {
            taken = window;
        } else {
            continue;
        }
        let (best, start) = windows[taken % CHOICE];
        marks.push(CopyMark {
            hash: best,
            token: start,
            line: facts.line[start as usize],
        });
    }
    marks
}
