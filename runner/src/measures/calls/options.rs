//! Count the distinct combinations of finite parameters, without enumerating them.
use super::{Choices, Evidence, HashSet, NameId, Reason, Target, parameters::Parameters};
use crate::engine::facts::{Argument, ParameterKind};

enum Domain<'a> {
    Flag,
    Enum(&'a HashSet<NameId>),
    Present,
}

struct Column<'a> {
    position: usize,
    domain: Domain<'a>,
    nullable: bool,
}

pub(super) struct Domains<'a> {
    columns: Vec<Column<'a>>,
    possible: u64,
}

impl<'a> Domains<'a> {
    pub(super) fn of(
        target: &Target<'_>,
        choices: &'a Choices,
        bindings: &Parameters,
    ) -> Result<Option<Self>, Reason> {
        let mut columns = Vec::new();
        let mut possible = 1u64;
        let project = target.project;
        let params = target.function.parameters.of(&target.record.parameters);
        for (position, p) in params.iter().enumerate() {
            let written = p.written.map_or("", |n| project.name(n));
            let compact = written.replace(' ', "");
            let ty = compact
                .strip_prefix("Option<")
                .and_then(|s| s.strip_suffix('>'))
                .or_else(|| {
                    compact
                        .strip_prefix("Optional[")
                        .and_then(|s| s.strip_suffix(']'))
                })
                .or_else(|| compact.strip_suffix("|undefined"))
                .or_else(|| compact.strip_suffix("|None"))
                .unwrap_or(&compact);
            let default = bindings.default(position);
            let default_text = default.and_then(|a| a.value).map(|name| project.name(name));
            let nullable = ty != compact
                || default.is_some_and(|a| a.value.is_none())
                || matches!(default_text, Some("None" | "null"));
            let members = project
                .find(ty)
                .map(|name| choices.domain(target.record.language, name))
                .transpose()?
                .flatten();
            let (domain, size) = if matches!(ty, "bool" | "boolean")
                || ty.is_empty()
                    && matches!(default_text, Some("true" | "false" | "True" | "False"))
            {
                (Domain::Flag, 2 + u64::from(nullable))
            } else if let Some(values) = members {
                (
                    Domain::Enum(values),
                    values.len() as u64 + u64::from(nullable),
                )
            } else if p.kind == ParameterKind::Optional {
                (Domain::Present, 2)
            } else {
                continue;
            };
            columns.push(Column {
                position,
                domain,
                nullable,
            });
            possible = possible.checked_mul(size).ok_or(Reason::WorkLimit)?;
        }
        Ok((possible >= 8).then_some(Self { columns, possible }))
    }

    pub(super) fn tuple(
        &self,
        target: &Target<'_>,
        bindings: &Parameters,
        args: &[Option<Argument>],
    ) -> Result<Vec<u64>, Reason> {
        let project = target.project;
        let mut key = Vec::with_capacity(self.columns.len());
        for column in &self.columns {
            let supplied = args[column.position];
            if matches!(column.domain, Domain::Present) {
                key.push(u64::from(supplied.is_some()));
                continue;
            }
            let arg = supplied
                .or_else(|| bindings.default(column.position))
                .ok_or(Reason::UnknownForm)?;
            let Some(name) = arg.value else {
                if supplied.is_none() && column.nullable {
                    key.push(0);
                    continue;
                }
                return Err(Reason::UnknownForm);
            };
            let text = project.name(name);
            if column.nullable && matches!(text, "None" | "null" | "undefined") {
                key.push(0);
                continue;
            }
            let number = match column.domain {
                Domain::Flag if arg.form == crate::engine::facts::ValueForm::Name => {
                    return Err(Reason::UnknownForm);
                }
                Domain::Flag => match text {
                    "true" | "True" => 1,
                    "false" | "False" => 2,
                    _ => return Err(Reason::UnknownForm),
                },
                Domain::Enum(members) => {
                    if arg.form == crate::engine::facts::ValueForm::Name
                        && matches!(
                            target.record.language,
                            crate::engine::facts::SourceLanguage::TypeScript
                                | crate::engine::facts::SourceLanguage::Script
                        )
                    {
                        return Err(Reason::UnknownForm);
                    }
                    let last = text
                        .rsplit(['.', ':'])
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_matches(['\'', '"']);
                    let member = project
                        .find(last)
                        .filter(|n| members.contains(n))
                        .ok_or(Reason::UnknownForm)?;
                    u64::from(member.number()) + 1
                }
                Domain::Present => return Err(Reason::PartUnread),
            };
            key.push(number);
        }
        Ok(key)
    }

    pub(super) fn report(&self, target: &Target<'_>, used: u64, out: &mut Evidence) {
        if used.saturating_mul(2) < self.possible {
            let name = target.project.name(target.key.function);
            let text = format!(
                "{name} uses {used} of {} option combinations. Could one named choice replace the flags?",
                self.possible
            );
            out.hits.push((target.key.clone(), target.place(), text));
        }
    }
}
