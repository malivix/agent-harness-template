//! The short forms of a file of cases: what stands on both sides, and numbered files and lines.

use std::collections::BTreeMap;

use super::Case;

/// The files of one side, by path.
type Files = BTreeMap<String, String>;

/// `@01..29@`: each number of it, with as many digits as the first.
struct Numbers<'a> {
    /// How it is written.
    form: String,
    first: &'a str,
    last: u8,
}

impl<'a> Numbers<'a> {
    /// The first ones in `text`.
    fn find(text: &'a str) -> Option<Self> {
        text.split('@').find_map(|part| {
            let (first, last) = part.split_once("..")?;
            let form = format!("@{part}@");
            let is_rising = first.parse::<u8>().ok()? <= last.parse().ok()?;
            (is_rising && text.contains(&form)).then_some(Self {
                form,
                first,
                last: last.parse().ok()?,
            })
        })
    }

    /// `text` once for each number.
    fn each(&self, text: &str) -> Vec<(u8, String)> {
        let first = self.first.parse().unwrap_or(self.last);
        let one = |number| (number, text.replace(&self.form, &self.digits(number)));
        (first..=self.last).map(one).collect()
    }

    fn digits(&self, number: impl Into<u16>) -> String {
        format!("{:0width$}", number.into(), width = self.first.len())
    }
}

/// Writes the short forms of `case` out in full.
///
/// # Errors
///
/// The path that one side has twice.
pub(super) fn write_out(case: &mut Case) -> Result<(), String> {
    let both = files(&std::mem::take(&mut case.both))?;
    case.files = files(&case.files)?;
    case.base = case.base.as_ref().map(files).transpose()?;
    if both.is_empty() {
        return Ok(());
    }
    for side in [&mut case.files, case.base.get_or_insert_default()] {
        for (path, text) in &both {
            // What one side says about a file is more exact.
            side.entry(path.clone()).or_insert_with(|| text.clone());
        }
    }
    Ok(())
}

fn files(short: &Files) -> Result<Files, String> {
    let mut full = Files::new();
    for (path, text) in short {
        let made = Numbers::find(path).map_or_else(
            || vec![(path.clone(), text.clone())],
            |numbers| {
                let paths = numbers.each(path).into_iter();
                let file = |(number, name)| {
                    let next = numbers.digits(u16::from(number) + 1);
                    let own = text.replace("@n@", &numbers.digits(number));
                    (name, own.replace("@n+1@", &next))
                };
                paths.map(file).collect()
            },
        );
        for (name, own) in made {
            if full.insert(name.clone(), lines(&own)).is_some() {
                return Err(name);
            }
        }
    }
    Ok(full)
}

/// `text` with each numbered line once for each of its numbers.
fn lines(text: &str) -> String {
    let mut full = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        match Numbers::find(line) {
            Some(numbers) => full.extend(numbers.each(line).into_iter().map(|(_, line)| line)),
            None => full.push_str(line),
        }
    }
    full
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::RowCases;
    use super::*;

    fn read(fault: &str) -> Result<Case, String> {
        let text = format!("[rust.fault]\n{fault}");
        let cases = RowCases::read(&text, Path::new("cases.toml"));
        let mut cases = cases.map_err(|error| error.to_string())?;
        Ok(cases.remove("rust").unwrap().fault.unwrap())
    }

    fn side(files: &[(&str, &str)]) -> Files {
        let own = |(path, text): &(&str, &str)| ((*path).to_owned(), (*text).to_owned());
        files.iter().map(own).collect()
    }

    #[test]
    fn numbered_files_and_lines_are_written_out() {
        let case = read(
            "files = { 'm@08..10@.py' = \"import m@n+1@\\nM@n@ = 1\\n\", \
             'hub.py' = \"import a\\nimport m@1..2@ as n@1..2@\\nHUB = 1\\n\" }",
        );
        let expected = side(&[
            (
                "hub.py",
                "import a\nimport m1 as n1\nimport m2 as n2\nHUB = 1\n",
            ),
            ("m08.py", "import m09\nM08 = 1\n"),
            ("m09.py", "import m10\nM09 = 1\n"),
            ("m10.py", "import m11\nM10 = 1\n"),
        ]);
        let case = case.unwrap();
        assert_eq!((case.files, case.base), (expected, None));
        // The highest number has a next one too.
        let last = read("files = { 'm@255..255@' = '@n+1@' }").unwrap();
        assert_eq!(last.files, side(&[("m255", "256")]));
    }

    #[test]
    fn what_stands_on_both_sides_gives_way_to_what_one_side_says() {
        let case =
            read("both = { 'a' = '1', 'b' = '1' }\nfiles = { 'b' = '2' }\nbase = { 'old' = '3' }");
        let case = case.unwrap();
        assert_eq!(case.files, side(&[("a", "1"), ("b", "2")]));
        let base = side(&[("a", "1"), ("b", "1"), ("old", "3")]);
        assert_eq!(case.base, Some(base));
        let same = read("both = { 'a' = '1' }").unwrap();
        assert_eq!(same.base, Some(same.files));
    }

    #[test]
    fn other_signs_stay_and_a_path_that_one_side_has_twice_is_an_error() {
        let text = "@a..b@ @3..1@ 1..2 @1..999@ @n@ a@b.c";
        let case = read(&format!("files = {{ 'a' = '{text}' }}")).unwrap();
        assert_eq!(case.files["a"], text);
        let error = read("files = { 'm1' = '', 'm@1..2@' = '' }").unwrap_err();
        assert!(error.contains("`m1` stands there twice"), "{error}");
    }
}
