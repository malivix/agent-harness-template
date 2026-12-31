//! Resolve calls once, including calls from the top level, and keep doubt local.
use super::{
    CONSTANT, Choices, Evidence, FunctionFlags, HashMap, HashSet, Key, LineRange, Link, MeasureId,
    NAME, NameId, OPTIONS, PathClass, Place, Project, Reason, RowRef, Target, Work, options,
    parameters,
};
use crate::engine::facts::{Argument, ParameterKind, ValueForm};
use parameters::Parameters;

pub(super) struct Scan<'a> {
    project: &'a Project,
    calls: HashMap<RowRef, Vec<RowRef>>,
    uncertain: HashSet<NameId>,
    wrapped: HashMap<RowRef, NameId>,
    choices: Choices,
    pub complete: bool,
}

impl<'a> Scan<'a> {
    pub(super) fn new(project: &'a Project, work: &Work) -> Result<Self, Reason> {
        let mut scan = Self {
            project,
            calls: HashMap::new(),
            uncertain: HashSet::new(),
            wrapped: HashMap::new(),
            choices: Choices::of(project, work, NAME)?,
            complete: project.settings().gaps.is_empty(),
        };
        let links = project.links(work)?;
        for record in project.records() {
            let file = record.file;
            scan.complete &= record.gaps.is_empty();
            if project
                .sources()
                .file(file)
                .ok_or(Reason::PartUnread)?
                .class
                != PathClass::Product
            {
                continue;
            }
            let notes = record.notes_of(NAME);
            work.draw(1 + (record.calls.len() + notes.len()) as u64)?;
            for note in notes.iter().filter(|n| n.kind == parameters::WRAPPED) {
                let row = u32::try_from(note.value).map_err(|_overflow| Reason::PartUnread)?;
                scan.wrapped
                    .insert(RowRef { file, row }, note.name.ok_or(Reason::PartUnread)?);
            }
            scan.uncertain.extend(
                notes
                    .iter()
                    .filter(|n| n.kind == parameters::CALLBACK)
                    .filter_map(|n| n.name),
            );
            for (row, call) in (0..).zip(&record.calls) {
                if call
                    .function
                    .is_some_and(|id| record.functions[id.index()].flags.has(FunctionFlags::TEST))
                {
                    continue;
                }
                let at = RowRef { file, row };
                match links.target(at) {
                    Link::Certain(to) => scan.calls.entry(to).or_default().push(at),
                    Link::Missing | Link::Doubtful { .. } => {
                        scan.uncertain
                            .extend(call.callee.of(&record.callee_names).last().copied());
                    }
                    Link::Local | Link::Outside(_) => {}
                }
            }
        }
        Ok(scan)
    }

    pub(super) fn inspect(&self, row: MeasureId, work: &Work) -> Result<Evidence, Reason> {
        let mut out = Evidence::default();
        for record in self.project.records() {
            let file = self
                .project
                .sources()
                .file(record.file)
                .ok_or(Reason::PartUnread)?;
            if file.class != PathClass::Product {
                continue;
            }
            work.draw(1 + record.functions.len() as u64)?;
            let notes = record.notes_of(NAME);
            for function in &record.functions {
                if function.parameters.is_empty()
                    || function.flags.has(FunctionFlags::TEST)
                    || function.flags.has(FunctionFlags::NO_BODY)
                {
                    continue;
                }
                out.examined += 1;
                if function.owner.is_some() {
                    continue;
                }
                let item = RowRef {
                    file: record.file,
                    row: function.item,
                };
                let key = Key {
                    path: std::sync::Arc::clone(&file.path),
                    function: function.name,
                    parameter: None,
                };
                let calls = self.calls.get(&item).map_or(&[][..], Vec::as_slice);
                let target = Target {
                    project: self.project,
                    notes,
                    key,
                    function,
                    record,
                    calls,
                };
                if let Err(why) = self.check(row, &target, &mut out, work) {
                    out.open.insert(target.key.clone(), target.place().gap(why));
                }
            }
        }
        Ok(out)
    }

    // Go allows a parameter or a declaration to hide true and false.
    fn flags(
        &self,
        record: &crate::engine::facts::FileRecord,
        call: &crate::engine::facts::Call,
        given: &mut [Option<Argument>],
        work: &Work,
    ) -> Result<(), Reason> {
        use crate::engine::facts::{NameFlags, NameUse, SourceLanguage};
        if record.language != SourceLanguage::Go {
            return Ok(());
        }
        let uses = self.project.uses(work)?;
        for arg in given.iter_mut().flatten() {
            let Some(name) = arg.value else { continue };
            if !matches!(self.project.name(name), "true" | "false") {
                continue;
            }
            let usage = NameUse::find(&record.name_uses, call.function, name);
            let local = usage.is_some_and(|n| n.flags().has(NameFlags::MADE_HERE));
            if uses.declarations(name).is_empty() && !local {
                arg.form = ValueForm::Flag;
            }
        }
        Ok(())
    }

    // Rust option literals keep the original argument index. Rust has no
    // keyword arguments, so binding a positional call preserves that order.
    fn unwrap(
        &self,
        file: crate::engine::facts::FileId,
        range: crate::engine::facts::Rows,
        given: &mut [Option<Argument>],
    ) {
        if self.wrapped.is_empty() {
            return;
        }
        for (row, arg) in range.numbers().zip(given.iter_mut().flatten()) {
            if let Some(&value) = self.wrapped.get(&RowRef { file, row }) {
                arg.value = Some(value);
            }
        }
    }

    fn check(
        &self,
        row: MeasureId,
        target: &Target<'_>,
        out: &mut Evidence,
        work: &Work,
    ) -> Result<(), Reason> {
        let params = target.function.parameters.of(&target.record.parameters);
        work.draw(params.len() as u64)?;
        if params
            .iter()
            .any(|p| matches!(p.kind, ParameterKind::Receiver | ParameterKind::Rest))
        {
            return Ok(());
        }
        if row == CONSTANT && target.visible() {
            return Ok(());
        }
        let bindings = Parameters::of(target)?;
        let domains = if row == OPTIONS {
            let Some(domains) = options::Domains::of(target, &self.choices, &bindings)? else {
                return Ok(());
            };
            Some(domains)
        } else {
            None
        };
        let at = RowRef {
            file: target.record.file,
            row: target.function.item,
        };
        let uses = self.project.uses(work)?;
        if self.uncertain.contains(&target.function.name)
            || uses.has_shared_user(at)
            || uses.direct_users(at).is_some_and(|(_, d)| !d.is_empty())
            || target.visible()
        {
            return Err(Reason::UnclearLink);
        }
        if target.calls.is_empty() {
            return Ok(());
        }
        let mut tuples = HashSet::new();
        let mut seen = vec![Observed::default(); params.len()];
        for caller in target.calls {
            let record = self.project.record(caller.file).ok_or(Reason::PartUnread)?;
            let call = &record.calls[caller.row as usize];
            let mut given = bindings.bind(call.arguments.of(&record.arguments), work)?;
            self.flags(record, call, &mut given, work)?;
            if let Some(domain) = &domains {
                self.unwrap(caller.file, call.arguments, &mut given);
                tuples.insert(domain.tuple(target, &bindings, &given)?);
            } else {
                for (observed, value) in seen.iter_mut().zip(given) {
                    observed.add(value);
                }
            }
        }
        if let Some(domain) = domains {
            domain.report(target, tuples.len() as u64, out);
        } else {
            for (i, sample) in seen.iter().enumerate() {
                if sample.constant() {
                    let name = params[i].name.ok_or(Reason::PartUnread)?;
                    constant(target, out, name, bindings.lines[i], sample.given);
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Default)]
struct Observed {
    literal: Option<NameId>,
    given: usize,
    mixed: bool,
    omitted: bool,
}

impl Observed {
    fn add(&mut self, argument: Option<Argument>) {
        let Some(arg) = argument else {
            self.omitted = true;
            return;
        };
        self.given += 1;
        if !matches!(arg.form, ValueForm::Flag | ValueForm::Literal) || arg.value.is_none() {
            self.mixed = true;
        }
        if let Some(value) = arg.value {
            self.mixed |= self.literal.replace(value).is_some_and(|old| old != value);
        }
    }

    fn constant(self) -> bool {
        self.given == 0 || (!self.omitted && !self.mixed && self.given >= 2)
    }
}

fn constant(target: &Target<'_>, out: &mut Evidence, name: NameId, line: u32, given: usize) {
    let key = Key {
        parameter: Some(name),
        ..target.key.clone()
    };
    let parameter = target.project.name(name);
    let place = Place::lines(&key.path, LineRange::one(line)).named(parameter);
    let function = target.project.name(key.function);
    let words = if given == 0 {
        format!("Every call to {function} leaves {parameter} at its default")
    } else {
        format!("All {given} calls to {function} give {parameter} the same value")
    };
    out.hits.push((key, place, words));
}
