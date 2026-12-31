//! Answer each requested build comparison. The runner decides which changes matter.
use super::{
    Adapter, Builds, Evidence, EvidenceFact, HarnessError, LeftOut, Path, ROW, Reason, Records,
    Request, Room, Sizes, directory, load, project_root,
};
use super::{REPEAT, SCRIPT, TARGETS, repeat, scripts, targets};
use crate::git;

type Reader<T = Sizes> = fn(&Path, &str, &[String]) -> Result<Records<T>, Reason>;
type Encode<T> = fn(&str, &str, &str, &T) -> Result<EvidenceFact, Reason>;

fn example<T>(root: &Path, read: Reader<T>) -> Result<Records<T>, Reason> {
    read(&root.join("example"), "head", &["base".into()])
}
pub(super) fn data<T>(request: &Request, read: Reader<T>) -> Result<Records<T>, Reason> {
    let root = project_root(request);
    if request.tree.is_empty() && root == Path::new(&request.folder) {
        return example(root, read);
    }
    if !git::is_checkout_root(root).unwrap_or(false) {
        return Err(Reason::OtherTree);
    }
    let (Some(head), true) = git::head_and_clean(root).map_err(|_error| Reason::Unreadable)? else {
        return Err(Reason::OtherTree);
    };
    if request.tree != head {
        return Err(Reason::OtherTree);
    }
    let folder = git::own_dir(root)
        .map_err(|_error| Reason::Unreadable)?
        .join("harness");
    directory(&folder)?;
    read(&folder.join("builds"), &head, &request.bases)
}
fn fact(row: &str, item: &str, name: &str, (now, before): &Sizes) -> Result<EvidenceFact, Reason> {
    let number = |n: &u64| {
        n.to_string()
            .parse::<f64>()
            .map_err(|_error| Reason::UnknownForm)
    };
    let Some((base, more)) = before.split_first() else {
        return Err(Reason::NoBaseReport);
    };
    let text = (!more.is_empty()).then(|| {
        before
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    });
    Ok(EvidenceFact {
        item: item.into(),
        row: row.into(),
        name: Some(name.into()),
        value: number(now)?,
        base: if more.is_empty() {
            Some(number(base)?)
        } else {
            None
        },
        unit: Some(
            match row {
                TARGETS => "failed",
                REPEAT => "identical",
                _ => "bytes",
            }
            .into(),
        ),
        text,
        tries: None,
        path: None,
        line: None,
    })
}
fn response<T>(
    encode: Encode<T>,
    row: &str,
    records: &Result<Records<T>, Reason>,
    name: &str,
) -> Result<EvidenceFact, Reason> {
    let input = records.as_ref().map_err(|reason| *reason)?;
    let sizes = input
        .get(name)
        .ok_or(Reason::ItemLeftOut)?
        .as_ref()
        .map_err(|why| *why)?;
    encode(row, name, name, sizes)
}
fn respond<T>(
    request: &Request,
    row: &str,
    read: Reader<T>,
    encode: Encode<T>,
    answer: &mut Evidence,
) {
    if let Some(items) = request.items.get(row) {
        let done = answer.done.entry(row.to_owned()).or_default();
        if !items.is_empty() {
            let records = data(request, read);
            for name in items {
                match response(encode, row, &records, name) {
                    Ok(result) => {
                        done.push(name.clone());
                        answer.facts.push(result);
                    }
                    Err(why) => answer.left_out.push(LeftOut::new(row, name, why)),
                }
            }
        }
    }
    let root = Path::new(&request.folder);
    for probe in request.probes.iter().filter(|p| p.row == row) {
        if let Ok(artifacts) = example(&root.join(&probe.folder), read) {
            let facts = artifacts
                .iter()
                .filter_map(|(name, sizes)| encode(row, &probe.id, name, sizes.as_ref().ok()?).ok())
                .collect();
            answer.probe_facts.insert(probe.id.clone(), facts);
        }
    }
}

impl Adapter for Builds {
    fn name(&self) -> &'static str {
        "builds"
    }
    fn run(&self, request: &Request, _room: &Room) -> Result<Evidence, HarnessError> {
        let mut answer = Evidence::begin(request, "artifacts", "1");
        for (row, read) in [
            (ROW, load as Reader),
            (SCRIPT, scripts::load as Reader),
            (TARGETS, targets::load as Reader),
            (REPEAT, repeat::load as Reader),
        ] {
            respond(request, row, read, fact, &mut answer);
        }
        respond(
            request,
            "undeclared-build-inputs",
            super::inputs::load,
            super::inputs::encode,
            &mut answer,
        );
        respond(
            request,
            "setup-idempotence",
            super::inputs::setup,
            super::inputs::encode,
            &mut answer,
        );
        respond(
            request,
            "destroyed-stateful-parts",
            super::inputs::plans,
            super::inputs::encode,
            &mut answer,
        );
        respond(
            request,
            "infrastructure-drift",
            super::inputs::drift,
            super::inputs::encode,
            &mut answer,
        );
        Ok(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_previous_sizes_survive_the_checked_wire() {
        for n in 2..=4 {
            let key = "mac/app.zip";
            let request = Request {
                adapter: "builds".into(),
                rows: vec![ROW.into()],
                items: [(ROW.into(), vec![key.into()])].into(),
                bases: (0..n).map(|i| format!("base{i}")).collect(),
                ..Request::default()
            };
            let mut answer = Evidence::begin(&request, "artifacts", "1");
            answer.done.insert(ROW.into(), vec![key.into()]);
            let before = [7, 3, 5, 8][..n].to_vec();
            answer
                .facts
                .push(fact(ROW, key, key, &(10, before.clone())).unwrap());
            let data = answer.checked(&request, &[]);
            assert_eq!(data.facts.len(), 1);
            let record = &data.facts[0];
            assert_eq!(record.base, None);
            let expected = before
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(" ");
            assert_eq!(record.text.as_deref(), Some(expected.as_str()));
        }
    }

    #[test]
    fn a_missing_base_keeps_its_reason() {
        let missing = LeftOut::new(ROW, "linux/app.zip", Reason::NoBaseReport);
        assert_eq!(missing.reason(), Reason::NoBaseReport);
    }
}
