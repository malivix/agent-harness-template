//! Compare published error identifiers with literal uses in product code.
use super::{Answers, FileText, MeasureId, NAME, Notes, Project, Reason, View};
use crate::config::declared::ErrorCodes;
use crate::engine::answer::{BaseMatch, Finding, LineRange, Place};
use crate::engine::facts::{PathClass, SideSet, SourceLanguage, TokenKind};
use crate::formats::{SettingText, published_texts};
use crate::measures::marks::code::Code;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub(super) const ROW: MeasureId = MeasureId("stable-error-codes");
const CANDIDATE: u16 = 120;

fn identifier(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 64
        && key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}
fn content(text: &str, lang: SourceLanguage) -> Option<&str> {
    if lang == SourceLanguage::Rust
        && let Some(raw) = text.strip_prefix('r')
    {
        let (prefix, body) = raw.split_once('"')?;
        if !prefix.bytes().all(|c| c == b'#') {
            return None;
        }
        return body.strip_suffix(prefix)?.strip_suffix('"');
    }
    let quote = text.chars().next()?;
    if !matches!(quote, '"' | '\'' | '`') {
        return None;
    }
    text.strip_prefix(quote)?.strip_suffix(quote)
}
pub(super) fn note(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    if file.file.class != PathClass::Product {
        return Ok(());
    }
    let code = Code::new(file);
    for literal in &file.tree.literals {
        let i = literal.token;
        let prev = i.wrapping_sub(1);
        if code.kind(i) != TokenKind::Text
            || code.is_test(i)
            || code.text(prev) == "+"
            || code.text(i + 1) == "+"
            || code.kind(prev) == TokenKind::Text
            || code.kind(i + 1) == TokenKind::Text
        {
            continue;
        }
        if let Some(key) = content(code.text(i), file.language).filter(|s| identifier(s)) {
            notes.add(CANDIDATE, code.line(i), Some(key), 0)?;
        }
    }
    Ok(())
}

struct Contract<'a> {
    file: &'a Path,
    pattern: regex::Regex,
}
impl<'a> Contract<'a> {
    fn new(rule: &'a ErrorCodes) -> Result<Self, Reason> {
        let file = Path::new(&rule.file);
        if !crate::scaffold::lock::is_inside(&rule.file)
            || file.extension().is_none_or(|ext| ext != "toml")
            || rule.pattern.len() > 256
        {
            return Err(Reason::UnknownForm);
        }
        let pattern = regex::RegexBuilder::new(&format!(r"\A(?:{})\z", rule.pattern))
            .size_limit(1 << 20)
            .build()
            .map_err(|_syntax| Reason::UnknownForm)?;
        if pattern.is_match("") {
            return Err(Reason::UnknownForm);
        }
        Ok(Self { file, pattern })
    }
}
#[derive(Default)]
struct Inventory {
    used: BTreeMap<String, Place>,
    published: BTreeMap<String, (Place, SettingText)>,
    present: bool,
}
impl Inventory {
    fn collect(
        view: &View<'_>,
        project: &Project,
        side: SideSet,
        rule: &Contract<'_>,
        out: &mut Answers<'_>,
    ) -> Result<Self, Reason> {
        let mut this = Self::default();
        this.read_list(view, side, rule, out)?;
        super::inputs::each_product(view, project, |record, file| {
            for n in record.notes_of(NAME).iter().filter(|n| n.kind == CANDIDATE) {
                let key = project.name(n.name.ok_or(Reason::PartUnread)?);
                view.work().draw(key.len() as u64)?;
                if !rule.pattern.is_match(key) {
                    continue;
                }
                let at = Place::lines(&file.path, LineRange::one(n.line));
                if this.used.get(key).is_none_or(|old| at < *old) {
                    this.used.insert(key.to_owned(), at);
                }
            }
            Ok(())
        })?;
        Ok(this)
    }
    fn read_list(
        &mut self,
        view: &View<'_>,
        side: SideSet,
        rule: &Contract<'_>,
        out: &mut Answers<'_>,
    ) -> Result<(), Reason> {
        view.work().draw(view.sources().files.len() as u64)?;
        let Some((id, file)) = view
            .sources()
            .numbered()
            .find(|(_, f)| f.side.has(side) && f.path.as_ref() == rule.file)
        else {
            return Ok(());
        };
        if !file.class.may_get_finding() || file.look.is_link() {
            return Err(Reason::PartUnread);
        }
        let text = view.read_text(file)?;
        for entry in published_texts(&text)? {
            if !identifier(&entry.name) || !rule.pattern.is_match(&entry.name) {
                return Err(Reason::UnknownForm);
            }
            self.published.insert(
                entry.name,
                (
                    Place::lines(&file.path, LineRange::one(entry.line)),
                    entry.value,
                ),
            );
        }
        out.inspected(ROW, side, id);
        self.present = true;
        Ok(())
    }
    fn unlisted(&self, key: &str) -> bool {
        self.used.contains_key(key) && !self.published.contains_key(key)
    }
    fn change(&self, old: &Self, key: &str) -> Option<(Place, &'static str)> {
        let (prior, text) = old.published.get(key)?;
        let Some((now, current)) = self.published.get(key) else {
            return Some((prior.clone(), "was removed from the published list"));
        };
        if old.used.contains_key(key) && !self.used.contains_key(key) {
            return Some((prior.clone(), "is no longer in product code"));
        }
        (current != text).then(|| (now.clone(), "has changed published text"))
    }
    fn compare(&self, prior: &[Self], allowed: &BTreeSet<&str>, out: &mut Answers<'_>) {
        let keys: BTreeSet<_> = prior
            .iter()
            .flat_map(|inv| inv.published.keys())
            .chain(self.used.keys())
            .collect();
        out.looked(ROW, keys.len() as u64);
        for key in keys {
            let change = prior.iter().find_map(|old| self.change(old, key));
            // A pre-existing omission is different from the loss of a released code.
            let unlisted = change.is_none();
            let (at, why) = if let Some((at, why)) = change {
                if allowed.contains(key.as_str()) {
                    out.declared_break(ROW, at);
                    continue;
                }
                (at, why)
            } else if let Some(at) = self.used.get(key)
                && self.unlisted(key)
            {
                (at.clone(), "is missing from the published list")
            } else {
                continue;
            };
            let mut hit = Finding::new(
                at,
                format!("Error code `{key}` {why}. Check the published contract."),
            );
            hit.at_base = prior
                .iter()
                .map(|old| BaseMatch::from(unlisted && old.unlisted(key)))
                .collect();
            out.finding(ROW, hit);
        }
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>, now: u64) -> Result<(), Reason> {
    let bases = crate::measures::shape::functions::bases(view)?;
    let rules = view.base_declared()?;
    if rules.len() != bases.len() {
        return Err(Reason::NoMergeBase);
    }
    let mut prior_rules = rules.iter().filter_map(|d| d.error_codes.as_ref());
    let rule = prior_rules
        .next()
        .or(view
            .optional_declarations()?
            .and_then(|d| d.error_codes.as_ref()))
        .ok_or(Reason::NothingDeclared)?;
    if prior_rules.any(|other| other != rule) {
        return Err(Reason::UnknownForm);
    }
    if !super::complete(view, bases) {
        return Err(Reason::PartUnread);
    }
    let contract = Contract::new(rule)?;
    let head = Inventory::collect(view, view.head(), SideSet::HEAD, &contract, out)?;
    let mut prior = Vec::new();
    for (i, (project, declared)) in bases.iter().zip(rules).enumerate() {
        let old = Inventory::collect(view, project, SideSet::base(i), &contract, out)?;
        if !old.present && declared.error_codes.is_some() {
            return Err(Reason::PartUnread);
        }
        prior.push(old);
    }
    if !head.present && prior.iter().all(|p| p.published.is_empty()) {
        return Err(Reason::PartUnread);
    }
    let day = crate::clock::utc_time(now);
    let approved = super::approved(ROW, rules, &day[..10]);
    head.compare(&prior, &approved, out);
    out.weighed(ROW);
    Ok(())
}
