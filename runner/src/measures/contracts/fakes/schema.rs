//! Check the selected response, including the status and the JSON media type.
use super::{Contract, Example, Reason};
use crate::{
    engine::Work,
    formats::response::{Schema, matches_path, response},
};

type ResultOf<T> = Result<T, Reason>;

pub(super) fn check(
    specs: &[&Contract],
    e: &Example,
    work: &Work,
) -> ResultOf<Option<&'static str>> {
    let path = path(&e.url)?;
    let mut best = None;
    let mut tied = false;
    for &spec in specs {
        work.draw(1 + spec.operations.len() as u64)?;
        for op in &spec.operations {
            work.draw((op.name.len() + path.len()) as u64)?;
            let Some((method, pattern)) = op.name.split_once(' ') else {
                continue;
            };
            if method != e.method || !matches_path(pattern, path) {
                continue;
            }
            let exact = pattern == path;
            match best {
                Some((was, _, _)) if was == exact => tied = true,
                Some((true, _, _)) => {}
                _ => {
                    best = Some((exact, spec, op));
                    tied = false;
                }
            }
        }
    }
    let (_, spec, op) = best.filter(|_| !tied).ok_or(Reason::UnknownForm)?;
    let Some(written) = response(op, e.status, work)? else {
        return Ok(Some(
            "The test response has no matching status or JSON media type.",
        ));
    };
    if (Schema { spec, work }).accepts(written, &e.body, 0)? {
        Ok(None)
    } else {
        Ok(Some(
            "The test response does not fit the declared JSON schema.",
        ))
    }
}

fn path(url: &str) -> ResultOf<&str> {
    let url = url.split(['?', '#']).next().ok_or(Reason::UnknownForm)?;
    if url.starts_with('/') {
        return Ok(url);
    }
    let (_, rest) = url.split_once("://").ok_or(Reason::UnknownForm)?;
    Ok(rest.find('/').map_or("/", |i| &rest[i..]))
}
