//! The pass over the tokens of each function: how many there are, which names they use and what
//! the hash of the body is.

use super::super::answer::Reason;
use super::super::facts::{
    BodyKey, Counts, FileText, NameFlags, NameUse, RowId, SourceLanguage, TokenKind,
};
use super::super::names::{CodeTexts, Texts, TokenMarks};
use super::hashes::Seeds;
use super::outline::Outline;
use super::token_facts::TokenFacts;

/// What the pass gives.
#[derive(Debug)]
pub(in crate::engine) struct OwnTokens {
    /// The counts of tokens and lines, by row. The others are 0.
    pub(in crate::engine) counts: Vec<Counts>,
    /// The hash of each function, by row.
    pub(in crate::engine) bodies: Vec<BodyKey>,
    /// The names in each function, by row, and then those at the top of the file. The names of
    /// one function are not sorted yet.
    pub(in crate::engine) uses: Vec<NameUse>,
    /// See `FileRecord::text_uses`. Sorted, each once.
    pub(in crate::engine) text_uses: Vec<NameUse>,
}

/// Works through the functions from the last to the first, so each inner one is done before the
/// one around it. Tokens of an inner function are not looked at again: the hash of the outer one
/// takes the hash of the inner one.
struct Pass<'a> {
    file: &'a FileText<'a>,
    facts: &'a TokenFacts,
    outline: &'a Outline,
    marks: &'a TokenMarks,
    counts: Vec<Counts>,
    bodies: Vec<BodyKey>,
    /// For each operand of the file: in which function it was seen last, and its place in `uses`.
    seen: Vec<(u32, u32)>,
    uses: Vec<(u32, NameFlags)>,
    /// The texts that can hold code, each with the row of its function.
    texts: Vec<(u32, u32)>,
}

/// Reads the tokens of `file`.
///
/// # Errors
///
/// As [`NameTable::add`](super::super::NameTable::add).
pub(in crate::engine) fn own_tokens(
    texts: &mut Texts<'_>,
    file: &FileText<'_>,
    facts: &TokenFacts,
    outline: &Outline,
    marks: &TokenMarks,
) -> Result<OwnTokens, Reason> {
    let functions = file.tree.functions.len();
    let operands = facts.codes.len() - TokenFacts::OPERANDS as usize;
    let mut pass = Pass {
        file,
        facts,
        outline,
        marks,
        counts: vec![Counts::default(); functions],
        bodies: vec![BodyKey::default(); functions],
        seen: vec![(0, 0); operands],
        uses: Vec::new(),
        texts: Vec::new(),
    };
    let mut groups = vec![0..0; functions + 1];
    let count = u32::try_from(outline.places().len()).unwrap_or(u32::MAX);
    for (position, place) in (0..count).zip(outline.places()).rev() {
        let start = pass.uses.len();
        let row = place.row as usize;
        (pass.counts[row], pass.bodies[row]) = pass.function(Some(position), place.row);
        groups[row] = start..pass.uses.len();
    }
    let start = pass.uses.len();
    pass.function(None, u32::MAX);
    groups[functions] = start..pass.uses.len();
    let mut uses = Vec::with_capacity(pass.uses.len());
    let function_of = |row: u32| ((row as usize) < functions).then(|| RowId::new(row));
    for (row, group) in (0..).zip(groups) {
        let function = function_of(row);
        for &(name, flags) in &pass.uses[group] {
            uses.push(NameUse::new(function, texts.name(name)?, flags));
        }
    }
    let code = CodeTexts::new(file);
    let mut text_uses = Vec::new();
    for &(row, token) in &pass.texts {
        for name in code.names(token) {
            let name = texts.table().add(name)?;
            text_uses.push(NameUse::new(function_of(row), name, NameFlags::KEY));
        }
    }
    text_uses.sort_unstable();
    text_uses.dedup();
    Ok(OwnTokens {
        counts: pass.counts,
        bodies: pass.bodies,
        uses,
        text_uses,
    })
}

impl Pass<'_> {
    /// `row` is only a mark for the top of the file, which has no name.
    fn function(&mut self, position: Option<u32>, row: u32) -> (Counts, BodyKey) {
        let seeds = Seeds::get();
        let own_name = self.file.tree.functions.get(row as usize);
        let own_name = own_name.map_or(u32::MAX, |mark| mark.name);
        let mut counts = Counts::default();
        let mut body = BodyKey::default();
        let mut operators = [0_u64; 4];
        let mut last_line = 0;
        let outline = self.outline;
        for (start, end, inner) in outline.own(position) {
            for token in start..end {
                let index = token as usize;
                let number = self.facts.number[index];
                if number == TokenFacts::UNWRITTEN {
                    continue;
                }
                counts.tokens += 1;
                let line = self.facts.line[index].max(last_line + 1);
                let own_last = self.facts.last_line(self.file.tokens, index);
                counts.code_lines += (own_last + 1).saturating_sub(line);
                last_line = own_last.max(last_line);
                if token != own_name {
                    body = seeds.add(body, self.facts.codes[number as usize]);
                }
                match number.checked_sub(TokenFacts::OPERANDS) {
                    None => {
                        counts.operators += 1;
                        operators[number as usize / 64] |= 1 << (number % 64);
                    }
                    Some(operand) => {
                        let is_new = self.operand(token, operand as usize, row);
                        counts.distinct_operands += u32::from(is_new);
                    }
                }
            }
            if let Some(inner) = inner {
                body = self.with_inner(body, inner);
            }
        }
        for (start, end, _) in outline.own(position) {
            self.text_names(start, end, row);
        }
        counts.operands = counts.tokens - counts.operators;
        counts.distinct_operators = operators.iter().map(|bits| bits.count_ones()).sum();
        (counts, body)
    }

    /// True when the function did not have it yet.
    #[inline]
    fn operand(&mut self, token: u32, operand: usize, row: u32) -> bool {
        // 0 is free: no function was here.
        let own = row.wrapping_add(2);
        let (last, place) = self.seen[operand];
        let is_new = last != own;
        let number = TokenFacts::OPERANDS + u32::try_from(operand).unwrap_or(0);
        if is_new {
            self.seen[operand] = (own, u32::MAX);
        }
        let Some(name) = self.facts.name(number) else {
            // In Rust the same text can stand in an attribute and outside of one.
            let can_be_code = match self.file.language {
                SourceLanguage::Python => is_new,
                SourceLanguage::Rust => true,
                SourceLanguage::Go
                | SourceLanguage::TypeScript
                | SourceLanguage::Script
                | SourceLanguage::JavaScript => false,
            };
            if can_be_code && self.file.tokens.kind[token as usize] == TokenKind::Text {
                self.texts.push((row, token));
            }
            return is_new;
        };
        let Some(flags) = self.marks.usage(self.file, token) else {
            return is_new;
        };
        let place = if is_new { u32::MAX } else { place };
        self.used(operand, place, name, flags);
        is_new
    }

    /// Adds a use of `name` to the one at `place` in `uses`, or as a new one.
    fn used(&mut self, operand: usize, place: u32, name: u32, flags: NameFlags) {
        if let Some((_, known)) = self.uses.get_mut(place as usize) {
            *known = known.with(flags);
        } else {
            self.seen[operand].1 = u32::try_from(self.uses.len()).unwrap_or(u32::MAX);
            self.uses.push((name, flags));
        }
    }

    /// The names that the texts of these tokens use. Nobody knows whether they mean a local name,
    /// so no link through one is certain, and none is lost.
    fn text_names(&mut self, start: u32, end: u32, row: u32) {
        let all = &self.file.tokens.text_names;
        let next = all.partition_point(|own| own.token < start);
        let own = row.wrapping_add(2);
        for text in all[next..].iter().take_while(|text| text.token < end) {
            // The first numbers of the operands are those of the names.
            let operand = text.name as usize;
            let (last, place) = self.seen[operand];
            let place = if last == own { place } else { u32::MAX };
            self.seen[operand] = (own, place);
            let flags = NameFlags::PLAIN.with(NameFlags::MADE_HERE);
            self.used(operand, place, text.name, flags);
        }
    }

    fn with_inner(&self, body: BodyKey, position: u32) -> BodyKey {
        let seeds = Seeds::get();
        let row = self.outline.places()[position as usize].row as usize;
        let name = self.file.tree.functions[row].name as usize;
        let name = self.facts.number.get(name);
        let code = name.and_then(|&number| self.facts.codes.get(number as usize));
        let [first, second] = self.bodies[row].0;
        let codes = [code.copied().unwrap_or(0), first, second];
        codes
            .into_iter()
            .fold(body, |key, next| seeds.add(key, next))
    }
}
