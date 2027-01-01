//! Compare the reachable message types only, without source lines or field order.
use super::{BTreeMap, BTreeSet, ContractOperation, Document, Reason, Work};
use crate::formats::ContractField;

type Field<'a> = (&'a str, &'a str, bool);

fn fields<'a>(
    list: &'a [ContractField],
    todo: &mut Vec<&'a str>,
    work: &Work,
) -> Result<Vec<Field<'a>>, Reason> {
    let mut keys = Vec::new();
    for field in list {
        work.draw((1 + field.name.len() + field.written.len()) as u64)?;
        todo.push(&field.written);
        keys.push((field.name.as_str(), field.written.as_str(), field.is_needed));
    }
    keys.sort_unstable();
    Ok(keys)
}

pub(super) fn digest(
    doc: &Document,
    op: &ContractOperation,
    work: &Work,
) -> Result<String, Reason> {
    let mut todo = Vec::new();
    let inputs = fields(&op.input, &mut todo, work)?;
    let mut outputs = Vec::new();
    for (name, ty) in &op.outputs {
        work.draw((1 + name.len() + op.name.len() + ty.as_ref().map_or(0, String::len)) as u64)?;
        if let Some(ty) = ty {
            todo.push(ty);
        }
        outputs.push((
            name,
            ty,
            doc.required.contains(&(op.name.clone(), name.clone())),
        ));
    }
    outputs.sort_unstable();
    let mut seen = BTreeSet::new();
    let mut shapes = BTreeMap::new();
    while let Some(mut name) = todo.pop() {
        while let Some(array) = name.strip_prefix('[') {
            work.draw(name.len() as u64)?;
            name = array.rsplit_once(']').ok_or(Reason::UnknownForm)?.0;
        }
        if !seen.insert(name) {
            continue;
        }
        work.draw(doc.spec.types.len() as u64)?;
        for ty in doc.spec.types.iter().filter(|ty| ty.name == name) {
            let value = (ty.requires_object, fields(&ty.fields, &mut todo, work)?);
            if shapes.insert(name, value).is_some() {
                return Err(Reason::UnclearLink);
            }
        }
    }
    let bytes =
        serde_json::to_vec(&(inputs, outputs, shapes)).map_err(|_error| Reason::UnknownForm)?;
    Ok(crate::sha256::hex(&bytes))
}
