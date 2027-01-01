//! Condition values and independent effects from verified Boolean inputs.
use super::{Answers, CONDITION, Group, MeasureId, View};
use crate::engine::answer::{Amount, Finding, LineRange, Place, Reason, Rests, Sides, Value};

impl Group<'_> {
    pub(super) fn decisions(
        &self,
        row: MeasureId,
        view: &View<'_>,
        mut site: Place,
        out: &mut Answers<'_>,
    ) -> Result<(), Reason> {
        if self.values.len() == 1 {
            let why = if self.values.contains_key("coupled") {
                Reason::UnclearLink
            } else if self.values.contains_key("unsupported") {
                Reason::UnknownForm
            } else {
                return Err(Reason::UnknownForm);
            };
            out.unresolved_item(row, site.gap(why));
            return Ok(());
        }
        let bounds = site.lines.ok_or(Reason::UnknownForm)?;
        let line = u32::try_from(self.count("line")?).map_err(|_error| Reason::UnknownForm)?;
        let n = self.count("terms")?;
        if !(bounds.first..=bounds.last).contains(&line) || !(2..=4).contains(&n) {
            return Err(Reason::UnknownForm);
        }
        site.lines = Some(LineRange::one(line));
        let name = site.name.as_deref().ok_or(Reason::UnknownForm)?;
        if row == CONDITION {
            let values = self.count("values")?;
            let outcomes = self.count("outcomes")?;
            if self.values.len() != 5 || values > 2 * n || !(1..=2).contains(&outcomes) {
                return Err(Reason::UnknownForm);
            }
            for (label, part, whole) in [
                ("conditions", values, 2 * n),
                ("conditions and decision", values + outcomes, 2 * n + 2),
                ("full vectors", self.count("complete")?, 1 << n),
            ] {
                if part > whole {
                    return Err(Reason::UnknownForm);
                }
                let sides = Sides::head(Value::exact(Amount::Share { part, whole }));
                out.value(
                    row,
                    site.clone().named(&format!("{name} {label}")),
                    sides,
                    Rests::OnPlace,
                );
            }
            return Ok(());
        }
        let path = site.path.as_deref().ok_or(Reason::UnknownForm)?;
        let critical = &view.declared()?.criticals;
        view.work().draw(1 + critical.len() as u64)?;
        let required = critical
            .iter()
            .any(|entry| entry.function == name && std::path::Path::new(&entry.path) == path);
        if !required && n < 3 {
            out.unresolved_item(row, site.gap(Reason::NothingDeclared));
            return Ok(());
        }
        let missing = self.count("missing")?;
        if self.values.len() != 3 || missing > n {
            return Err(Reason::UnknownForm);
        }
        if missing > 0 {
            if !required {
                out.informational(row, &site);
            }
            let text = self.values["missing"]
                .text
                .clone()
                .ok_or(Reason::UnknownForm)?;
            let mut finding = Finding::new(site, text);
            finding.sides = Sides::head(Value::count(missing));
            out.finding(row, finding);
        }
        Ok(())
    }
}
