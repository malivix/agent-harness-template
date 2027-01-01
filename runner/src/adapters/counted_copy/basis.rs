//! Exact rank of completed edge-count vectors. Arithmetic overflow leaves a gap.
use crate::engine::{FlowEdge, Work, answer::Reason};

fn reaches(start: usize, next: &[Vec<usize>]) -> bool {
    let mut seen = vec![false; next.len()];
    let mut stack = vec![start];
    while let Some(at) = stack.pop() {
        if !seen[at] {
            seen[at] = true;
            stack.extend_from_slice(&next[at]);
        }
    }
    seen.into_iter().all(|yes| yes)
}

pub(super) fn dimension(n: usize, edges: &[FlowEdge]) -> Result<usize, Reason> {
    if n < 2 || n > edges.len() + 1 {
        return Err(Reason::UnknownForm);
    }
    let mut forward = vec![Vec::new(); n];
    let mut backward = vec![Vec::new(); n];
    for edge in edges {
        let (from, to) = (edge.from as usize, edge.to as usize);
        if from >= n - 1 || to == 0 || to >= n {
            return Err(Reason::UnknownForm);
        }
        forward[from].push(to);
        backward[to].push(from);
    }
    if !reaches(0, &forward) || !reaches(n - 1, &backward) {
        return Err(Reason::UnknownForm);
    }
    Ok(edges.len() + 2 - n)
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

// Cancel one pivot with integer operations. Divide by the common factor
// to keep the intermediate values small. Never round a nearly zero pivot.
fn cancel(row: &mut [i128], pivot: &[i128]) -> Option<()> {
    let (a, b) = (row[0], pivot[0]);
    let factor = i128::try_from(gcd(a.unsigned_abs(), b.unsigned_abs())).ok()?;
    let mut divisor = 0;
    for (x, y) in row.iter_mut().zip(pivot) {
        *x = x
            .checked_mul(b / factor)?
            .checked_sub(y.checked_mul(a / factor)?)?;
        divisor = gcd(divisor, x.unsigned_abs());
    }
    if divisor > 1 {
        let d = i128::try_from(divisor).ok()?;
        for x in row {
            *x /= d;
        }
    }
    Some(())
}

pub(super) fn complete(n: usize, edges: &[FlowEdge], walk: &[usize]) -> Result<(), Reason> {
    let mut at = 0;
    for &i in walk {
        let edge = edges.get(i).ok_or(Reason::UnknownForm)?;
        if edge.from as usize != at {
            return Err(Reason::UnknownForm);
        }
        at = edge.to as usize;
    }
    if at != n - 1 {
        return Err(Reason::ReportCut);
    }
    Ok(())
}

pub(super) fn of(
    n: usize,
    edges: &[FlowEdge],
    walks: &[Vec<usize>],
    work: &Work,
) -> Result<(u32, u32), Reason> {
    let width = edges.len();
    work.draw((n as u64 + width as u64) * 4)?;
    let total = dimension(n, edges)?;
    if walks.is_empty() {
        return Err(Reason::ReportCut);
    }
    let mut pivots: Vec<Option<Vec<i128>>> = vec![None; width];
    let mut rank = 0;
    let mut seen = std::collections::HashSet::new();
    for walk in walks {
        work.draw(walk.len() as u64)?;
        if !seen.insert(walk.as_slice()) {
            continue;
        }
        work.draw((width as u64) * 2)?;
        let mut row = vec![0_i128; width];
        complete(n, edges, walk)?;
        for &i in walk {
            row[i] += 1;
        }
        for (i, pivot) in pivots.iter_mut().enumerate() {
            if row[i] == 0 {
                continue;
            }
            if let Some(known) = pivot {
                work.draw((width - i) as u64 * 3)?;
                cancel(&mut row[i..], &known[i..]).ok_or(Reason::TooLarge)?;
            } else {
                rank += 1;
                // Limit the retained matrix to a million coefficients.
                if rank > total || rank > 1_000_000 / width {
                    return Err(Reason::TooLarge);
                }
                *pivot = Some(row);
                break;
            }
        }
    }
    let small = |v| u32::try_from(v).map_err(|_error| Reason::TooLarge);
    Ok((small(rank)?, small(total)?))
}
