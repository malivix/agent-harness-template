//! Per-page receipts from the trusted esbuild export. No project command runs here.
use super::{
    BAD, BTreeMap, BTreeSet, Deserialize, Path, Reason, Records, component, directory, read_plain,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    complete: bool,
    head: String,
    bases: Vec<String>,
    builds: Vec<Build>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Build {
    revision: String,
    settings: Settings,
    files: Vec<Output>,
    pages: Vec<Page>,
}
#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Settings {
    bundler: String,
    version: String,
    target: String,
    options: Vec<String>,
    compressor: String,
    flags: Vec<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Output {
    path: String,
    raw: u64,
    gzip: u64,
    sha256: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    entry: String,
    files: Option<Vec<usize>>,
}

fn version(text: &str, counts: std::ops::RangeInclusive<usize>) -> bool {
    let mut parts = text.split('.');
    counts.contains(&parts.clone().count())
        && parts.all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

impl Settings {
    fn valid(&self) -> bool {
        self.bundler == "esbuild"
            && version(&self.version, 3..=3)
            && component(&self.target)
            && self
                .options
                .iter()
                .all(|o| !o.trim().is_empty() && !o.contains(char::is_control))
            && self
                .compressor
                .strip_prefix("gzip ")
                .or_else(|| self.compressor.strip_prefix("Apple gzip "))
                .is_some_and(|v| version(v, 2..=4))
            && self.flags == ["-9", "-n", "-c"]
    }
}

impl Output {
    fn valid(&self) -> bool {
        self.path.len() <= 512
            && self.path.split('/').all(component)
            && matches!(self.path.rsplit_once('.'), Some((_, "js" | "mjs" | "cjs")))
            && (1..=128 * 1024 * 1024).contains(&self.raw)
            && (20..=self.raw + self.raw / 100 + 64).contains(&self.gzip)
            && self.sha256.len() == 64
            && self
                .sha256
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    }
}
type Totals = BTreeMap<String, Result<u64, Reason>>;

impl Build {
    fn totals(&self) -> Result<Totals, Reason> {
        if self.files.len() > 8192 || self.pages.len() > 1024 {
            return Err(BAD);
        }
        let mut paths = BTreeSet::new();
        for file in &self.files {
            if !file.valid() || !paths.insert(&file.path) {
                return Err(BAD);
            }
        }
        let mut result = BTreeMap::new();
        for page in &self.pages {
            if page.entry.len() > 512 || !page.entry.split('/').all(component) {
                return Err(BAD);
            }
            let totals = self.sum(page);
            for (dim, bytes) in [
                ("raw", totals.map(|size| size.0)),
                ("gzip", totals.map(|size| size.1)),
            ] {
                if result
                    .insert(format!("{}#{dim}", page.entry), bytes)
                    .is_some()
                {
                    return Err(BAD);
                }
            }
        }
        Ok(result)
    }

    fn sum(&self, page: &Page) -> Result<(u64, u64), Reason> {
        let ids = page.files.as_ref().ok_or(Reason::NotRecorded)?;
        if ids.is_empty() || ids.len() > self.files.len() {
            return Err(BAD);
        }
        let mut used = BTreeSet::new();
        let mut sizes = (0, 0);
        for id in ids {
            let file = self.files.get(*id).ok_or(BAD)?;
            if !used.insert(id) {
                return Err(BAD);
            }
            // Both the list length and each contribution have an upper bound.
            sizes.0 += file.raw;
            sizes.1 += file.gzip;
        }
        Ok(sizes)
    }
}

fn check_outputs(builds: &[Build]) -> Result<(), Reason> {
    let mut seen = BTreeMap::new();
    for file in builds.iter().flat_map(|build| &build.files) {
        let pair = (file.raw, file.gzip);
        if seen
            .insert(&file.sha256, pair)
            .is_some_and(|old| old != pair)
        {
            return Err(BAD);
        }
    }
    Ok(())
}

fn ready(root: &Path) -> Result<(), Reason> {
    match root.join("scripts.pending").symlink_metadata() {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err(Reason::NotRecorded),
    }
}

pub(super) fn load(root: &Path, head: &str, bases: &[String]) -> Result<Records, Reason> {
    directory(root)?;
    ready(root)?;
    let path = root.join("scripts.json");
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err(Reason::NotRecorded);
    }
    let report: Report = serde_json::from_slice(&read_plain(&path)?).map_err(|_error| BAD)?;
    if report.format != 1
        || !report.complete
        || report.head != head
        || report.bases != bases
        || !(1..=4).contains(&bases.len())
        || bases.iter().collect::<BTreeSet<_>>().len() != bases.len()
    {
        return Err(BAD);
    }
    ready(root)?;
    check_outputs(&report.builds)?;
    let (current, older) = report.builds.split_first().ok_or(BAD)?;
    if current.revision != head || !current.settings.valid() || older.len() != bases.len() {
        return Err(BAD);
    }
    let mut previous = Vec::new();
    for (build, revision) in older.iter().zip(bases) {
        if build.revision != *revision || build.settings != current.settings {
            return Err(Reason::UnclearLink);
        }
        previous.push(build.totals()?);
    }
    let mut records = Records::new();
    for (key, now) in current.totals()? {
        let before = previous
            .iter()
            .map(|side| side.get(&key).copied().unwrap_or(Err(Reason::NoBaseReport)));
        records.insert(
            key.clone(),
            now.and_then(|n| Ok((n, before.collect::<Result<_, _>>()?))),
        );
    }
    Ok(records)
}
