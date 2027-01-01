//! TLC's final totals and complete action coverage for one named model.
use super::{EvidenceFact, Reason};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    model: String,
    actions: Vec<String>,
    head: Run,
    bases: Vec<Run>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    revision: String,
    output: String,
}

struct Totals {
    generated: u64,
    distinct: u64,
    queue: u64,
}

fn number(text: &str) -> Result<u64, Reason> {
    text.parse::<u64>()
        .ok()
        .filter(|n| *n < 9_000_000_000_000_000)
        .ok_or(Reason::UnknownForm)
}

fn totals(output: &str) -> Result<Totals, Reason> {
    let mut counts = None;
    let mut completed = false;
    let mut finished = false;
    let mut lines = output.lines();
    if !lines.next().is_some_and(|s| s.starts_with("TLC2 Version ")) {
        return Err(Reason::UnknownForm);
    }
    for line in lines {
        if finished || line.starts_with("Error:") || line.starts_with("TLC2 Version ") {
            return Err(Reason::UnknownForm);
        }
        if line == "Model checking completed. No error has been found." {
            if completed {
                return Err(Reason::UnknownForm);
            }
            completed = true;
        }
        if let Some(total) = line.strip_suffix(" states left on queue.") {
            let (g, rest) = total
                .split_once(" states generated, ")
                .ok_or(Reason::UnknownForm)?;
            let (d, q) = rest
                .split_once(" distinct states found, ")
                .ok_or(Reason::UnknownForm)?;
            let (generated, distinct, queue) = (number(g)?, number(d)?, number(q)?);
            if counts.is_some() || distinct == 0 || generated < distinct || queue > distinct {
                return Err(Reason::UnknownForm);
            }
            counts = Some(Totals {
                generated,
                distinct,
                queue,
            });
        }
        finished =
            line.starts_with("Finished in ") && line.contains(" at (") && line.ends_with(')');
    }
    let counts = counts.ok_or(Reason::ReportCut)?;
    if !finished || (counts.queue == 0) != completed {
        return Err(Reason::ReportCut);
    }
    Ok(counts)
}

fn label(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn actions(
    run: &Run,
    model: &str,
    expected: &BTreeSet<&str>,
) -> Result<BTreeMap<String, u64>, Reason> {
    let counts = totals(&run.output)?;
    if counts.queue != 0 {
        return Err(Reason::ReportCut);
    }
    let mut block = false;
    let mut ended = false;
    let mut seen = BTreeMap::new();
    let mut generated = 0_u64;
    let mut distinct = 0_u64;
    let suffix = format!(" of module {model}");
    for line in run.output.lines() {
        if line.starts_with("The coverage statistics at ") {
            if block || ended {
                return Err(Reason::UnknownForm);
            }
            block = true;
        } else if line == "End of statistics." {
            if !block {
                return Err(Reason::UnknownForm);
            }
            ended = true;
            block = false;
        } else if block && let Some(part) = line.strip_prefix('<') {
            let (site, n) = part.split_once(">: ").ok_or(Reason::UnknownForm)?;
            let Some((new, all)) = n.split_once(':') else {
                continue;
            };
            let (name, _) = site.split_once(" line ").ok_or(Reason::UnknownForm)?;
            let (new, all) = (number(new)?, number(all)?);
            if !site.ends_with(&suffix)
                || !expected.contains(name)
                || new > all
                || seen.insert(name.to_owned(), all).is_some()
            {
                return Err(Reason::UnknownForm);
            }
            distinct = distinct.checked_add(new).ok_or(Reason::TooLarge)?;
            generated = generated.checked_add(all).ok_or(Reason::TooLarge)?;
        }
    }
    if !ended
        || seen.len() != expected.len()
        || counts.generated != generated
        || counts.distinct != distinct
        || seen.get("Init") == Some(&0)
    {
        return Err(Reason::ReportCut);
    }
    Ok(seen)
}

pub(super) fn read(
    row: &str,
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let data: Report = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    if data.format != 1 || !label(&data.model) {
        return Err(Reason::UnknownForm);
    }
    if data.head.revision != tree {
        return Err(Reason::OtherTree);
    }
    let fact = |name: &str, value: f64| EvidenceFact {
        row: row.into(),
        item: item.into(),
        name: Some(format!("{} {name}", data.model)),
        path: None,
        line: None,
        value,
        base: None,
        unit: None,
        tries: None,
        text: None,
    };
    if row == "model-states-explored" {
        let c = totals(&data.head.output)?;
        let number = |name, n: u64| {
            let value = crate::engine::answer::Amount::Count(n)
                .as_number()
                .ok_or(Reason::TooLarge)?;
            let mut f = fact(name, value);
            f.unit = Some(name.into());
            Ok::<_, Reason>(f)
        };
        return Ok(vec![
            number("generated", c.generated)?,
            number("distinct", c.distinct)?,
            number("queue", c.queue)?,
        ]);
    }
    let ([base], [old]) = (bases, data.bases.as_slice()) else {
        return Err(Reason::NoBaseReport);
    };
    if old.revision != *base {
        return Err(Reason::OtherTree);
    }
    let mut expected = BTreeSet::from(["Init"]);
    if data.actions.is_empty()
        || data
            .actions
            .iter()
            .any(|a| !label(a) || !expected.insert(a.as_str()))
    {
        return Err(Reason::UnknownForm);
    }
    let now = actions(&data.head, &data.model, &expected)?;
    let before = actions(old, &data.model, &expected)?;
    let mut result = Vec::new();
    for name in &data.actions {
        let mut f = fact(name, f64::from(u8::from(now[name] == 0)));
        f.base = Some(f64::from(u8::from(before[name] == 0)));
        f.text = Some("The completed model run never took this action".to_owned());
        result.push(f);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &str = "TLC2 Version 2.19 (rev: example)
Model checking completed. No error has been found.
The coverage statistics at 2026-01-01 10:00:00
<Init line 1, col 1 to line 1, col 4 of module Count>: 1:1
<Advance line 2, col 1 to line 2, col 7 of module Count>: 1:1
<Stay line 3, col 1 to line 3, col 4 of module Count>: 0:1
End of statistics.
3 states generated, 2 distinct states found, 0 states left on queue.
Finished in 01s at (2026-01-01 10:00:01)
";

    #[test]
    fn the_action_table_names_one_model_and_one_known_base() {
        let record = serde_json::json!({
            "format":1,"model":"Count","actions":["Advance","Stay"],
            "head":{"revision":"new","output":SAMPLE},
            "bases":[{"revision":"old","output":SAMPLE}]
        });
        let check = |form: &serde_json::Value| {
            read(
                "dead-model-actions",
                &form.to_string(),
                "case",
                "new",
                &["old".into()],
            )
        };
        let facts = check(&record).unwrap();
        assert_eq!(facts.len(), 2);
        assert!(facts.iter().all(|fact| fact.base == Some(0.0)));
        for (field, wrong) in [
            ("/model", "Other".into()),
            ("/format", 2.into()),
            ("/head/revision", "other".into()),
            ("/bases/0/revision", "other".into()),
            ("/bases", serde_json::json!([])),
            (
                "/actions",
                serde_json::json!(["Advance", "Advance", "Stay"]),
            ),
            ("/actions", serde_json::json!(["Advance"])),
            (
                "/head/output",
                SAMPLE.replace("Finished in", "Stopped in").into(),
            ),
            (
                "/bases/0/output",
                SAMPLE
                    .replace("3 states generated", "4 states generated")
                    .into(),
            ),
            (
                "/head/output",
                SAMPLE.replace("0 states left", "1 states left").into(),
            ),
        ] {
            let mut bad = record.clone();
            *bad.pointer_mut(field).unwrap() = wrong;
            assert!(check(&bad).is_err(), "{field}");
        }
    }

    #[test]
    fn contradictory_or_cut_totals_never_confirm_completion() {
        let good = totals(SAMPLE).unwrap();
        assert_eq!((good.generated, good.distinct, good.queue), (3, 2, 0));
        for text in [
            SAMPLE.replace("3 states generated", "1 states generated"),
            SAMPLE.replace("2 distinct", "0 distinct"),
            SAMPLE.replace("0 states left", "3 states left"),
            SAMPLE.replace("0 states left", "1 states left"),
            SAMPLE.replace("Finished in", "Stopped in"),
            SAMPLE.replace("TLC2 Version", "Other"),
            SAMPLE.replace("Model checking completed.", "Error: stopped."),
            SAMPLE.repeat(2),
        ] {
            assert!(totals(&text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_missing_action_is_not_a_zero_and_a_stutter_is_a_use() {
        let steps = BTreeSet::from(["Init", "Advance", "Stay"]);
        let counts = |output| {
            actions(
                &Run {
                    revision: "a".into(),
                    output,
                },
                "Count",
                &steps,
            )
        };
        assert_eq!(counts(SAMPLE.to_owned()).unwrap()["Stay"], 1);
        for text in [
            SAMPLE.replace("<Stay ", "<Advance "),
            SAMPLE.replace("<Stay ", "<Other "),
            SAMPLE.replace("0:1\nEnd", "0:0\nEnd"),
            SAMPLE.replace("0:1\nEnd", "2:1\nEnd"),
            SAMPLE.replace("End of statistics.", ""),
            SAMPLE.replace("of module Count", "of module Other"),
        ] {
            assert!(counts(text.clone()).is_err(), "{text}");
        }
    }
}
