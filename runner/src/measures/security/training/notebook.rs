//! Use executed Python source only. Never infer execution order from display order.
use super::Reason;
use serde::Deserialize;

#[derive(Deserialize)]
struct Book {
    nbformat: u32,
    cells: Vec<Cell>,
    #[serde(default)]
    metadata: Metadata,
}
#[derive(Default, Deserialize)]
struct Metadata {
    language_info: Option<Language>,
    kernelspec: Option<Kernel>,
}
#[derive(Deserialize)]
struct Language {
    name: String,
}
#[derive(Deserialize)]
struct Kernel {
    language: Option<String>,
}
#[derive(Deserialize)]
struct Cell {
    #[serde(rename = "cell_type")]
    kind: String,
    execution_count: Option<u64>,
    source: Source,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Source {
    Text(String),
    Lines(Vec<String>),
}

pub(super) struct Script {
    pub text: String,
    pub cells: Vec<usize>,
}
impl Script {
    pub(super) fn plain(text: String) -> Self {
        Self {
            text,
            cells: Vec::new(),
        }
    }
    pub(super) fn notebook(raw: &str) -> Result<Self, Reason> {
        let book: Book = serde_json::from_str(raw).map_err(|_syntax| Reason::UnknownForm)?;
        let languages = [
            book.metadata.language_info.map(|info| info.name),
            book.metadata.kernelspec.and_then(|k| k.language),
        ];
        if book.nbformat != 4
            || languages
                .into_iter()
                .flatten()
                .any(|name| !name.eq_ignore_ascii_case("python"))
        {
            return Err(Reason::UnknownForm);
        }
        let mut code = Vec::new();
        for (index, cell) in book.cells.into_iter().enumerate() {
            match cell.kind.as_str() {
                "raw" | "markdown" => continue,
                "code" => {}
                _ => return Err(Reason::UnknownForm),
            }
            let source = match cell.source {
                Source::Text(s) => s,
                Source::Lines(lines) => lines.concat(),
            };
            if source.trim().is_empty() {
                continue;
            }
            if source
                .lines()
                .any(|line| line.trim_start().starts_with(['%', '!', '?']))
            {
                return Err(Reason::UnknownForm);
            }
            let order = cell
                .execution_count
                .filter(|&n| n > 0)
                .ok_or(Reason::UnknownForm)?;
            code.push((order, index + 1, source));
        }
        code.sort_unstable_by_key(|item| item.0);
        let mut script = Self::plain(String::new());
        for (expected, (order, cell, source)) in (1u64..).zip(code) {
            if expected != order {
                return Err(Reason::UnknownForm);
            }
            script.cells.extend(source.lines().map(|_line| cell));
            script.text.push_str(&source);
            if !source.ends_with('\n') {
                script.text.push('\n');
            }
        }
        Ok(script)
    }
}
