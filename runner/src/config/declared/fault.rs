//! What a file can say that is no declaration, although each key is known.

use std::collections::BTreeSet;

use super::Declared;
use crate::exit::HarnessError;
use crate::measures::Catalog;

impl Declared {
    /// The first fault, or `None`. A limit that is no number would never be passed, a date that
    /// is none would never end, and nobody would look at an entry for a row that does not exist.
    pub(super) fn fault(&self) -> Result<Option<String>, HarnessError> {
        if !self.libraries.is_empty() && !crate::measures::valid_libraries(&self.libraries) {
            return Ok(Some(
                "each library needs a supported language, a new package and a job name".to_owned(),
            ));
        }
        if !super::Message::valid(&self.messages) {
            return Ok(Some("each message needs a distinct name and schema path with distinct earlier files of the same format".to_owned()));
        }
        if !super::ErasureStore::valid(&self.erasure_stores) {
            return Ok(Some("give each erasure store a unique label and use a nonempty label for a retention reason".into()));
        }
        if !super::Database::valid(&self.databases) {
            return Ok(Some("each database needs a distinct name and migration directory, a dialect and a positive major version if given".to_owned()));
        }
        if self
            .inventory_exclude
            .iter()
            .any(|entry| !crate::measures::valid_exclusion(&entry.file, &entry.package))
        {
            return Ok(Some(
                "each inventory exclusion needs a relative file and versioned package URL"
                    .to_owned(),
            ));
        }
        if !super::Contrast::valid(&self.contrast) || !super::Contrast::distinct(&self.contrast) {
            return Ok(Some("each contrast pair needs a distinct name within its CSS or JSON file and two token names".to_owned()));
        }
        if !super::Environment::valid(&self.environments) {
            return Ok(Some("each environment needs a distinct name and a distinct public example file inside the project".to_owned()));
        }
        if self.bans.iter().any(|ban| !ban.qualified()) {
            return Ok(Some(
                "a ban needs a qualified path such as os.getcwd or std::env::current_dir"
                    .to_owned(),
            ));
        }
        let shares = self.services.iter().filter_map(|one| one.availability);
        if let Some(share) = { shares }.find(|share| !(*share > 0.0 && *share < 1.0)) {
            return Ok(Some(format!(
                "the availability {share} is not between 0 and 1"
            )));
        }
        if let Some(limit) = self.limits.iter().find(|limit| !limit.value.is_finite()) {
            return Ok(Some(format!("the limit of `{}` is no number", limit.row)));
        }
        let ends = self.allowed.iter().map(|one| &one.until);
        let ends = ends.chain(self.options.iter().map(|one| &one.until));
        if let Some(end) = ends.flatten().find(|end| !is_date(end)) {
            return Ok(Some(format!("`{end}` is no date of the form YYYY-MM-DD")));
        }
        let named = self.limits.iter().map(|one| one.row.as_str());
        let named: BTreeSet<&str> = named
            .chain(self.allowed.iter().map(|one| one.row.as_str()))
            .collect();
        if named.is_empty() {
            return Ok(None);
        }
        let catalog = Catalog::load()?;
        let unknown = named.into_iter().find(|row| catalog.find(row).is_none());
        Ok(unknown.map(|row| format!("no measure has the name `{row}`")))
    }
}

/// A day of a year with four digits. Such dates sort as text.
fn is_date(text: &str) -> bool {
    let number = |part: &str, digits: usize| {
        let is_number = part.len() == digits && part.bytes().all(|byte| byte.is_ascii_digit());
        part.parse::<u32>().ok().filter(|_| is_number)
    };
    let mut parts = text.split('-');
    let mut next = |digits| parts.next().and_then(|part| number(part, digits));
    let (year, month, day) = (next(4), next(2), next(2));
    let days = match month {
        Some(1 | 3 | 5 | 7 | 8 | 10 | 12) => 31,
        Some(4 | 6 | 9 | 11) => 30,
        Some(2) => 29,
        _ => 0,
    };
    year.is_some() && day.is_some_and(|day| (1..=days).contains(&day)) && parts.next().is_none()
}
