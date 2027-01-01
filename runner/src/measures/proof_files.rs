//! Count written Rust proof functions independently of any prover's result.

mod admissions;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::Notes;
use crate::engine::answer::{Amount, Place, Reason, Rests, Sides, Value};
use crate::engine::facts::{FileText, FunctionFlags, PathClass, SourceLanguage, TokenKind};

pub(super) const UNIT: ProofFiles = ProofFiles;

#[derive(Debug)]
pub(super) struct ProofFiles;

const NAME: UnitName = UnitName("proof_files");
const RATIO: MeasureId = MeasureId("proof-code-ratio");
const HONEST: MeasureId = MeasureId("honest-proof");
const PROOF: u16 = 1;
const PRODUCT: u16 = 2;
const NAMED: u16 = 3;
const TOTAL: u16 = 4;
const UNCERTAIN: u16 = 5;

impl Unit for ProofFiles {
    fn name(&self) -> UnitName {
        NAME
    }

    fn builds(&self, row: MeasureId) -> bool {
        matches!(row, RATIO | HONEST)
    }

    fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
        if file.language == SourceLanguage::Rust && file.file.class.may_get_finding() {
            count(file, notes)?;
        }
        Ok(())
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[RATIO], |out| ratio(view, out));
        out.answer_due(&[HONEST], |out| admissions::compare(view, out));
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Declaration {
    Ordinary,
    Proof,
    Ignored,
    Conditional,
}

/// Walk backwards over just the attributes of this declaration.
fn attributes(file: &FileText<'_>, mut first: u32) -> impl Iterator<Item = (u32, u32)> {
    let text = |i| file.tokens.text(i, file.text);
    std::iter::from_fn(move || {
        if first == 0 || text(first - 1) != b"]" {
            return None;
        }
        let open = file.tokens.mate[(first - 1) as usize];
        if open == 0 || open >= first - 1 || text(open - 1) != b"#" {
            return None;
        }
        let bounds = (open, first);
        first = open - 1;
        Some(bounds)
    })
}

fn declaration(file: &FileText<'_>, start: u32) -> Declaration {
    let mut proof = false;
    let mut ignored = false;
    let mut conditional = false;
    let text = |i| file.tokens.text(i, file.text);
    for (open, first) in attributes(file, start) {
        let name = text(open + 1);
        if name == b"cfg_attr"
            && (open + 2..first.saturating_sub(3))
                .any(|i| text(i) == b"kani" && text(i + 1) == b"::" && text(i + 2) == b"proof")
        {
            return Declaration::Conditional;
        }
        conditional |= matches!(name, b"cfg" | b"cfg_attr");
        ignored |= name == b"ignore";
        if first - open == 5
            && text(open + 1) == b"kani"
            && text(open + 2) == b"::"
            && text(open + 3) == b"proof"
        {
            proof = true;
        }
    }
    match (proof, conditional, ignored) {
        (false, _, _) => Declaration::Ordinary,
        (true, true, _) => Declaration::Conditional,
        (true, false, true) => Declaration::Ignored,
        (true, false, false) => Declaration::Proof,
    }
}

fn count(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let text = |i| file.tokens.text(i, file.text);
    let mut products = HashSet::new();
    let mut calls = HashSet::new();
    let mut lines = file.tokens.line_reader();
    let mut written = [0_u32; 2];
    let mut previous = [0_u32; 2];
    let mut first_proof = true;
    let nested: HashMap<_, _> = file
        .tree
        .functions
        .iter()
        .filter(|f| f.owner.is_some())
        .map(|f| (f.span.first, f.span.last))
        .collect();
    for function in &file.tree.functions {
        if function.owner.is_some() || function.flags.has(FunctionFlags::NO_BODY) {
            continue;
        }
        let span = function.span;
        let attr = declaration(file, span.first);
        let is_proof = attr != Declaration::Ordinary;
        if attr == Declaration::Conditional {
            return notes.add(UNCERTAIN, 1, None, 0);
        }
        if is_proof {
            if first_proof {
                admissions::source(file, notes)?;
                first_proof = false;
            }
            admissions::read(file, function, attr, notes)?;
        }
        if !is_proof {
            if file.file.class != PathClass::Product || function.flags.has(FunctionFlags::TEST) {
                continue;
            }
            if !products.insert(text(function.name)) {
                return notes.add(UNCERTAIN, 1, None, 0);
            }
        }
        let side = usize::from(is_proof);
        let mut skip_through = function.name;
        for i in span.first..=span.last {
            let at = i as usize;
            let line = lines.at(file.tokens.start[at]);
            if line != previous[side] {
                written[side] += 1;
                previous[side] = line;
            }
            // A helper is written inside the proof but has a separate body.
            if let Some(&end) = nested.get(&i) {
                skip_through = skip_through.max(end);
            }
            if attr == Declaration::Proof
                && i > skip_through
                && i < span.last
                && file.tokens.kind[at] == TokenKind::Name
                && text(i + 1) == b"("
                && !matches!(text(i - 1), b"." | b"::" | b"fn")
            {
                calls.insert(text(i));
            }
        }
    }
    notes.add(PROOF, 1, None, i64::from(written[1]))?;
    notes.add(PRODUCT, 1, None, i64::from(written[0]))?;
    let named = products.intersection(&calls).count();
    notes.add(
        NAMED,
        1,
        None,
        i64::try_from(named).map_err(|_error| Reason::TooLarge)?,
    )?;
    notes.add(
        TOTAL,
        1,
        None,
        i64::try_from(products.len()).map_err(|_error| Reason::TooLarge)?,
    )
}

fn ratio(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let mut counts = [0_u32; 4];
    for record in view.head().records() {
        let notes = record.notes_of(NAME);
        view.work().draw(1 + notes.len() as u64)?;
        for note in notes {
            let index = match note.kind {
                PROOF => 0,
                PRODUCT => 1,
                NAMED => 2,
                TOTAL => 3,
                UNCERTAIN => return Err(Reason::UnknownForm),
                _ => continue,
            };
            let n = u32::try_from(note.value).map_err(|_error| Reason::TooLarge)?;
            counts[index] = counts[index].checked_add(n).ok_or(Reason::TooLarge)?;
        }
    }
    let [proofs, product, named, total] = counts;
    out.looked(RATIO, u64::from(proofs) + u64::from(product));
    if proofs == 0 {
        return Err(Reason::NothingDeclared);
    }
    let mut say = |label: &str, amount| {
        let place = Place::project().named(label);
        out.value(
            RATIO,
            place,
            Sides::head(Value::exact(amount)),
            Rests::OnPlace,
        );
    };
    say("proof lines", Amount::Count(proofs.into()));
    say("product lines", Amount::Count(product.into()));
    if product > 0 {
        let ratio = f64::from(proofs) / f64::from(product);
        say("proof lines per product line", Amount::Number(ratio));
    }
    if total > 0 {
        say(
            "functions named by proofs",
            Amount::Share {
                part: named.into(),
                whole: total.into(),
            },
        );
    }
    Ok(())
}
