//! Publication dates for one package from one source.
use crate::engine::answer::Reason;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Release {
    pub(super) version: String,
    pub(super) date: String,
    pub(super) stable: bool,
    pub(super) withdrawn: bool,
}

#[derive(Clone, Copy)]
pub(super) enum Choice {
    Latest,
    OlderThanAWeek,
}

#[derive(Debug, Default)]
pub(super) struct History<'a> {
    dates: HashMap<&'a str, i64>,
    latest: Option<&'a str>,
    eligible: Option<&'a str>,
}

/// Validated whole calendar day for a release date.
pub(crate) fn day(text: &str) -> Result<i64, Reason> {
    let unknown = Reason::UnknownForm;
    let parsed = text
        .parse::<toml::value::Datetime>()
        .map_err(|_date| unknown)?;
    let date = parsed.date.ok_or(unknown)?;
    if date.to_string() != text {
        return Err(unknown);
    }
    Ok(crate::clock::days_from_civil(
        date.year.into(),
        date.month.into(),
        date.day.into(),
    ))
}

impl<'a> History<'a> {
    pub(super) fn read(releases: &'a [Release], as_of: &str) -> Result<Self, Reason> {
        let today = day(as_of)?;
        let mut history = Self::default();
        if releases.is_empty() {
            return Err(Reason::NothingShown);
        }
        for release in releases {
            let when = day(&release.date)?;
            let version = &release.version;
            if when > today
                || version.is_empty()
                || !version
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.+~".contains(&b))
                || history.dates.insert(version, when).is_some()
            {
                return Err(Reason::UnknownForm);
            }
            if release.stable && !release.withdrawn {
                history.latest = history.latest.max(Some(&release.date));
                if today - when > 7 {
                    history.eligible = history.eligible.max(Some(&release.date));
                }
            }
        }
        Ok(history)
    }

    pub(super) fn target(&self, choice: Choice) -> Option<&str> {
        match choice {
            Choice::Latest => self.latest,
            Choice::OlderThanAWeek => self.eligible,
        }
    }

    #[cfg(test)]
    fn lag(&self, version: &str, choice: Choice) -> Result<i64, Reason> {
        let used = self.dates.get(version).ok_or(Reason::ItemLeftOut)?;
        Ok(day(self.target(choice).ok_or(Reason::NothingShown)?)? - used)
    }
}

#[cfg(test)]
mod tests;
