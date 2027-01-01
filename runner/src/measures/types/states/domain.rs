//! Express finite observations as indices in declaration order.
use crate::engine::facts::{FileRecord, Link, NameId, RowRef, TypeDecl};
use crate::engine::{Project, Work, Written, answer::Reason};
use std::collections::{HashMap, HashSet};

pub(super) struct Resolver<'a> {
    pub project: &'a Project,
    pub work: &'a Work,
    pub written: Written<'a>,
    pub choices: HashMap<RowRef, HashSet<NameId>>,
}
impl Resolver<'_> {
    pub(super) fn target(&self, file: &FileRecord, path: &str) -> Result<Option<RowRef>, Reason> {
        self.work.draw(1 + path.len() as u64)?;
        let names: Option<Vec<_>> = path.split('.').map(|s| self.project.find(s)).collect();
        let Some(names) = names else { return Ok(None) };
        Ok(match self.written.resolve(file, &names)? {
            Link::Certain(at) => Some(at),
            Link::Doubtful { .. } | Link::Missing | Link::Local | Link::Outside(_) => None,
        })
    }

    fn domain(&self, file: &FileRecord, name: NameId) -> Result<Option<Domain>, Reason> {
        let raw = self.project.name(name);
        self.work.draw(raw.len() as u64)?;
        let text = raw.replace(' ', "");
        if matches!(text.as_str(), "bool" | "boolean") {
            return Ok(Some(Domain::Bool));
        }
        if (text.starts_with("Option<") && text.ends_with('>'))
            || (text.starts_with("Optional[") && text.ends_with(']'))
            || text.ends_with("|None")
            || text.ends_with("|null")
            || text.ends_with("|undefined")
        {
            return Ok(Some(Domain::Presence));
        }
        let Some(at) = self.target(file, &text.replace("::", "."))? else {
            return Ok(None);
        };
        Ok(self
            .choices
            .get(&at)
            .filter(|v| !v.is_empty())
            .map(|_| Domain::Enum(at)))
    }

    pub(super) fn layout(
        &self,
        file: &FileRecord,
        ty: &TypeDecl,
    ) -> Result<Option<Layout>, Reason> {
        let mut fields = Vec::new();
        let mut indices = HashMap::new();
        let mut product = 1u128;
        let mut bits = 0.;
        for member in ty.members.of(&file.members) {
            let Some(name) = member.written else {
                return Ok(None);
            };
            let Some(domain) = self.domain(file, name)? else {
                return Ok(None);
            };
            let size = match domain {
                Domain::Bool | Domain::Presence => 2,
                Domain::Enum(at) => self.choices[&at].len(),
            };
            product = product.saturating_mul(size as u128);
            bits += f64::from(u32::try_from(size).map_err(|_overflow| Reason::TooLarge)?).log2();
            if indices.insert(member.name, fields.len()).is_some() {
                return Ok(None);
            }
            fields.push(domain);
        }
        Ok(Some(Layout {
            indices,
            fields,
            product,
            bits,
        }))
    }
}

enum Domain {
    Bool,
    Presence,
    Enum(RowRef),
}
pub(super) struct Layout {
    indices: HashMap<NameId, usize>,
    fields: Vec<Domain>,
    pub product: u128,
    pub bits: f64,
}
impl Domain {
    fn value(
        &self,
        reader: &Resolver<'_>,
        file: &FileRecord,
        text: &str,
    ) -> Result<Option<Symbol>, Reason> {
        Ok(match self {
            Self::Bool => match text {
                "true" | "True" => Some(Symbol::On),
                "false" | "False" => Some(Symbol::Off),
                _ => None,
            },
            Self::Presence => match text {
                "+" | "true" | "false" | "True" | "False" => Some(Symbol::On),
                "None" | "null" | "undefined" => Some(Symbol::Off),
                _ => None,
            },
            Self::Enum(at) => {
                let Some((ty, name)) = text.split_once('.') else {
                    return Ok(None);
                };
                if reader.target(file, ty)? != Some(*at) {
                    return Ok(None);
                }
                reader
                    .project
                    .find(name)
                    .filter(|id| reader.choices[at].contains(id))
                    .map(Symbol::Case)
            }
        })
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Symbol {
    On,
    Off,
    Case(NameId),
}

impl Layout {
    pub(super) fn tuple(
        &self,
        reader: &Resolver<'_>,
        file: &FileRecord,
        values: &str,
    ) -> Result<Option<Vec<Symbol>>, Reason> {
        let parts = values.split_ascii_whitespace();
        if parts.clone().count() != self.fields.len() {
            return Ok(None);
        }
        let mut result = vec![None; self.fields.len()];
        for (i, pair) in parts.enumerate() {
            let (index, text) = if let Some((label, v)) = pair.split_once('=') {
                let Some(&j) = reader
                    .project
                    .find(label)
                    .and_then(|id| self.indices.get(&id))
                else {
                    return Ok(None);
                };
                (j, v)
            } else {
                (i, pair)
            };
            if result[index].is_some() {
                return Ok(None);
            }
            result[index] = self.fields[index].value(reader, file, text)?;
        }
        Ok(result.into_iter().collect())
    }
}
