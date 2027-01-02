//! Prints what the readers of the measure engine see, in the form of `tools/engine-oracle`, so
//! that both can be compared line by line (experiment X1). It is a tool for development.
//!
//! Use: `engine_dump <rust|go|python|typescript> <folder> [--facts]`.
//!
//! What the engine reads inside of a macro of Rust is left out, because the parsers of the oracle do
//! not read it. Its literals and gaps stay.
//!
//! What a `FileRecord` holds is printed from it, because the measures see nothing else: names, texts
//! up to 256 bytes, last lines, imports and callees. The tree gives what only the oracle has, such
//! as closures of their own. Where the counts of a record are not the sums of those rows, a `gap`
//! line says so.
//!
//! It differs from the form in two places. A `gap` line stands for each part that a reader of the
//! engine did not understand, with the reason, in every language. A Python name is printed as
//! written and not in the form NFKC.

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::Arc;

use harness_runner::engine::answer::Reason;
use harness_runner::engine::facts::{
    ByteOrigin, Call, CallForm, CallMark, FileId, FileLook, FileRecord, FileText, Function,
    FunctionFlags, FunctionMark, Import, ImportKind, ImportMark, ItemKind, Keyword, Literal,
    NameId, Node, NodeIndex, NodeKind, Operator, PathClass, SideSet, SourceFile, SourceLanguage,
    TokenKind, TokenSpan, Tokens, Tree, TypeForm, TypeMark,
};
use harness_runner::engine::{Fuel, NameTable, record, tokens, tree};
use harness_runner::message::Message;
use serde_json::{Map, Value, json};

fn main() -> ExitCode {
    let given: Vec<String> = std::env::args().skip(1).collect();
    let given: Vec<&str> = given.iter().map(String::as_str).collect();
    let (language, folder, mode) = match given[..] {
        [language, folder] => (language, folder, Mode::Functions),
        [language, folder, "--facts"] => (language, folder, Mode::Facts),
        _ => return failed("engine_dump <rust|go|python|typescript> <folder> [--facts]"),
    };
    match dump(language, Path::new(folder), mode) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => failed(&error.to_string()),
    }
}

fn failed(why: &str) -> ExitCode {
    // When stderr is closed, the exit code still says it.
    match Message::Diagnostic(vec![why.to_owned()]).show() {
        Ok(()) | Err(_) => ExitCode::from(2),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Functions,
    Facts,
}

fn dump(language: &str, folder: &Path, mode: Mode) -> Result<(), Box<dyn Error>> {
    let languages: &[SourceLanguage] = match language {
        "rust" => &[SourceLanguage::Rust],
        "go" => &[SourceLanguage::Go],
        "python" => &[SourceLanguage::Python],
        "typescript" => &[
            SourceLanguage::TypeScript,
            SourceLanguage::Script,
            SourceLanguage::JavaScript,
        ],
        _ => return Err(format!("no reader for {language}").into()),
    };
    let (paths, listed_by) = listed(folder)?;
    let mode_name = match mode {
        Mode::Functions => "functions",
        Mode::Facts => "facts",
    };
    let head = json!({"kind": "reader", "language": language, "parser": "harness engine",
        "mode": mode_name, "listed_by": listed_by});
    Message::Data(head.to_string()).show()?;
    let mut chosen = Vec::new();
    let mut files = 0_usize;
    for path in paths {
        let Some(own) = SourceLanguage::of(&path).filter(|own| languages.contains(own)) else {
            continue;
        };
        files += 1;
        if let Some(reason) = why_skipped(folder, &path) {
            Message::Data(file_line(&path, "skipped", &reason, b"").to_string()).show()?;
        } else {
            chosen.push((path, own));
        }
    }
    let mut buffers = (Tokens::default(), Tree::default());
    for (path, own) in chosen {
        let text = std::fs::read(folder.join(&path))?;
        Message::Data(read_file(&path, own, &text, mode, &mut buffers)).show()?;
    }
    Message::Data(json!({"kind": "end", "files": files}).to_string()).show()?;
    Ok(())
}

/// Paths, and who listed them: `git` or `walk`.
type Listed = (Vec<PathBuf>, &'static str);

/// The files below `folder`, sorted by their bytes, and who listed them. It asks the same
/// questions as `engine_oracle.py`.
fn listed(folder: &Path) -> Result<Listed, Box<dyn Error>> {
    let git = |args: &[&OsStr]| {
        let mut command = Command::new("git");
        command.arg("-C").arg(folder);
        command.args(["-c", "core.fsmonitor=false"]).args(args);
        command.output()
    };
    let whole = std::fs::canonicalize(folder)?;
    let question = ["rev-parse", "--is-inside-work-tree"].map(OsStr::new);
    let is_inside = git(&question)?.stdout.trim_ascii() == b"true";
    let ignored = [
        OsStr::new("check-ignore"),
        OsStr::new("--quiet"),
        whole.as_os_str(),
    ];
    let mut paths: Vec<Vec<u8>> = Vec::new();
    let by_git = is_inside && git(&ignored)?.status.code() != Some(0);
    if by_git {
        let list = [
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--deduplicate",
        ];
        let done = git(&list.map(OsStr::new))?;
        if !done.status.success() {
            return Err(String::from_utf8_lossy(&done.stderr).into());
        }
        let names = done.stdout.split(|&byte| byte == 0);
        paths.extend(names.filter(|name| !name.is_empty()).map(<[u8]>::to_vec));
    } else {
        let mut open = vec![PathBuf::new()];
        while let Some(place) = open.pop() {
            for entry in std::fs::read_dir(folder.join(&place))? {
                let entry = entry?;
                let path = place.join(entry.file_name());
                if !entry.file_type()?.is_dir() {
                    paths.push(path.into_os_string().into_encoded_bytes());
                } else if entry.file_name() != ".git" {
                    open.push(path);
                }
            }
        }
    }
    paths.sort_unstable();
    let paths = paths.iter().map(|path| path_of(path));
    Ok((paths.collect(), if by_git { "git" } else { "walk" }))
}

/// The path that Git prints as `bytes`. On Unix a name can be any bytes.
#[cfg(unix)]
fn path_of(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt as _;
    PathBuf::from(OsStr::from_bytes(bytes))
}

#[cfg(not(unix))]
fn path_of(bytes: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
}

fn why_skipped(folder: &Path, path: &Path) -> Option<String> {
    if path.to_str().is_none() {
        return Some("the path is not UTF-8".to_owned());
    }
    match std::fs::symlink_metadata(folder.join(path)) {
        Ok(data) if data.is_file() => None,
        Ok(_) => Some("no regular file".to_owned()),
        Err(error) => Some(error.to_string()),
    }
}

fn file_line(path: &Path, status: &str, reason: &str, text: &[u8]) -> Value {
    let is_text = std::str::from_utf8(text).is_ok();
    json!({"kind": "file", "path": path.to_string_lossy(), "status": status, "line": 0,
        "reason": reason, "utf8": is_text})
}

fn read_file(
    path: &Path,
    language: SourceLanguage,
    text: &[u8],
    mode: Mode,
    (tokens, tree): &mut (Tokens, Tree),
) -> String {
    if let Err(reason) = parse(language, text, tokens, tree) {
        return file_line(path, "refused", reason.text(), text).to_string();
    }
    let file = SourceFile {
        path: Arc::from(path),
        language: Some(language),
        class: PathClass::Product,
        new_class: None,
        hidden: false,
        side: SideSet::HEAD,
        origin: ByteOrigin::Disk,
        size: text.len() as u64,
        look: FileLook::Unknown,
    };
    let file = FileText {
        id: FileId(0),
        file: &file,
        language,
        text,
        tokens,
        tree,
    };
    let mut names = NameTable::default();
    let record = match record(&file, &mut names, &[]) {
        Ok(record) => record,
        Err(reason) => return file_line(path, "refused", reason.text(), text).to_string(),
    };
    let source = Source {
        macros: macros(tokens, tree),
        record,
        names,
        path: path.to_string_lossy().into_owned(),
        language,
        text,
        tokens,
        tree,
    };
    let mut lines = file_line(path, "read", "", text).to_string();
    let mut gaps = source.gaps();
    let rows = match mode {
        Mode::Functions => source.functions(&mut gaps),
        Mode::Facts => source.facts(),
    };
    for row in gaps.iter().chain(&rows) {
        // Writing to a `String` cannot fail.
        if write!(lines, "\n{row}").is_err() {
            break;
        }
    }
    lines
}

fn parse(
    language: SourceLanguage,
    text: &[u8],
    into: &mut Tokens,
    nodes: &mut Tree,
) -> Result<(), Reason> {
    tokens(language, text, &mut Fuel::for_text(text.len()), into)?;
    tree(language, text, into, &mut Fuel::for_tree(into.len()), nodes)
}

/// The brackets of all macros, as first and last token. The oracle does not look inside of them.
fn macros(tokens: &Tokens, tree: &Tree) -> Vec<(u32, u32)> {
    let nodes = tree.calls.iter();
    let nodes = nodes.filter_map(|mark| tree.nodes.get(mark.node.index()));
    let macros = nodes.filter(|node| node.has(Node::MACRO));
    // The bracket stands behind the name and the `!`.
    let opened = macros.map(|node| node.token + 2);
    let mates = opened.filter_map(|open| Some((open, *tokens.mate.get(open as usize)?)));
    // Those inside of another one add nothing, and the rest stand in order.
    let mut spans: Vec<(u32, u32)> = Vec::new();
    for (open, close) in mates.filter(|&(_, close)| close != Tokens::NONE) {
        if spans.last().is_none_or(|&(_, last)| last < open) {
            spans.push((open, close));
        }
    }
    spans
}

/// One file and what the readers found in it.
struct Source<'a> {
    /// Its rows stand in the order of the marks in the tree.
    record: FileRecord,
    names: NameTable,
    macros: Vec<(u32, u32)>,
    path: String,
    language: SourceLanguage,
    text: &'a [u8],
    tokens: &'a Tokens,
    tree: &'a Tree,
}

/// What the form has for each function, by its field.
#[derive(Clone, Copy, Default)]
struct Decisions {
    sum: u32,
    depth: u32,
    ifs: u32,
    loops: u32,
    endless: u32,
    switches: u32,
    arms: u32,
    defaults: u32,
    ternaries: u32,
    handlers: u32,
    list_loops: u32,
    list_filters: u32,
    ands: u32,
    ors: u32,
    coalesces: u32,
}

/// Something with a name or a body that code can stand in.
struct Place<'a> {
    first: u32,
    last: u32,
    name: String,
    /// What it is called as an owner. Empty for one that is passed over.
    owner_name: String,
    role: Role,
    /// Its node. A type has none.
    node: Option<NodeIndex>,
    /// Its row in the record. Only a function has one.
    row: Option<&'a Function>,
    counts: Decisions,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Function,
    Closure,
    /// A type or an `impl`. It owns functions and is none.
    Type,
}

/// An open node on the way down the tree.
struct Level {
    end: usize,
    place: Option<usize>,
    depth: u32,
}

/// Tokens. All answers are empty for a token that does not exist.
impl Source<'_> {
    fn name(&self, name: NameId) -> &str {
        self.names.name(name)
    }

    /// A name of the record with the `r#` that it does not keep, when `token` has it.
    fn raw(&self, token: u32, name: &str) -> String {
        let is_raw = self.tokens.text(token, self.text).starts_with(b"r#");
        format!("{}{name}", if is_raw { "r#" } else { "" })
    }

    /// False inside of a macro.
    fn is_outside(&self, token: u32) -> bool {
        let next = self.macros.partition_point(|&(open, _)| open <= token);
        next == 0 || self.macros[next - 1].1 < token
    }

    fn written(&self, token: u32) -> String {
        String::from_utf8_lossy(self.tokens.text(token, self.text)).into_owned()
    }

    fn written_or_none(&self, token: Option<u32>) -> String {
        token.map_or_else(String::new, |own| self.written(own))
    }

    /// The text from one token to the end of another, as it stands there.
    fn whole(&self, first: u32, last: u32) -> String {
        let start = self.tokens.start.get(first as usize);
        let end = self.tokens.end.get(last as usize);
        let (Some(&start), Some(&end)) = (start, end) else {
            return String::new();
        };
        let bytes = self.text.get(start as usize..end as usize);
        String::from_utf8_lossy(bytes.unwrap_or_default()).into_owned()
    }

    fn kind(&self, token: u32) -> TokenKind {
        let kind = self.tokens.kind.get(token as usize);
        kind.copied().unwrap_or(TokenKind::End)
    }

    fn value(&self, token: u32) -> u32 {
        let value = self.tokens.value.get(token as usize);
        value.copied().unwrap_or(0)
    }

    fn keyword(&self, token: u32) -> Option<Keyword> {
        (self.kind(token) == TokenKind::Keyword)
            .then(|| Keyword::from_code(self.value(token)))
            .flatten()
    }

    fn operator(&self, token: u32) -> Option<Operator> {
        (self.kind(token) == TokenKind::Operator)
            .then(|| Operator::from_code(self.value(token)))
            .flatten()
    }

    /// The last line of a closure. It has no row, and ends with no token that nobody wrote.
    fn end_line(&self, last: u32) -> u32 {
        let end = self.tokens.end.get(last as usize);
        self.tokens
            .line_of(end.copied().unwrap_or(0).saturating_sub(1))
    }

    fn mate(&self, token: u32) -> u32 {
        let mate = self.tokens.mate.get(token as usize);
        mate.copied()
            .filter(|&mate| mate != Tokens::NONE)
            .unwrap_or(token)
    }

    fn line(&self, token: u32) -> u32 {
        let start = self.tokens.start.get(token as usize);
        self.tokens.line_of(start.copied().unwrap_or(0))
    }

    fn find(&self, span: TokenSpan, wanted: Keyword) -> Option<u32> {
        (span.first..=span.last).find(|&token| self.keyword(token) == Some(wanted))
    }

    fn is_script(&self) -> bool {
        matches!(
            self.language,
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript
        )
    }

    fn row(&self, kind: &str, line: u32, fields: Value) -> Value {
        let mut row = Map::new();
        row.insert("kind".to_owned(), kind.into());
        row.insert("path".to_owned(), self.path.as_str().into());
        row.insert("line".to_owned(), line.into());
        if let Value::Object(fields) = fields {
            row.extend(fields);
        }
        Value::Object(row)
    }

    fn gaps(&self) -> Vec<Value> {
        let texts = self.tokens.gaps.iter();
        let texts = texts.map(|gap| (self.tokens.line_of(gap.start), gap.reason.text()));
        let parts = self.tree.gaps.iter();
        let parts = parts.map(|gap| (self.line(gap.span.first), gap.reason.text()));
        let mut found: Vec<(u32, &str)> = texts.chain(parts).collect();
        found.sort_unstable();
        let rows = found
            .into_iter()
            .map(|(line, reason)| self.gap(line, reason));
        rows.collect()
    }

    fn gap(&self, line: u32, reason: &str) -> Value {
        self.row("gap", line, json!({"reason": reason}))
    }
}

/// Functions.
impl Source<'_> {
    fn functions(&self, gaps: &mut Vec<Value>) -> Vec<Value> {
        let mut places = self.places();
        let around = Around::new(&places);
        self.count(&mut places);
        self.compare_counts(&places, &around, gaps);
        let rows = places.iter().enumerate().filter_map(|(index, place)| {
            let role = match place.role {
                Role::Function => "function",
                Role::Closure => "closure",
                Role::Type => return None,
            };
            let mut owner = around.parents[index];
            while let Some(outer) = owner.filter(|&outer| places[outer].owner_name.is_empty()) {
                // A nameless `impl` is an owner too, and its name is empty.
                owner = around.parents[outer].filter(|_| places[outer].role != Role::Type);
            }
            let owner = owner.map_or("", |owner| places[owner].owner_name.as_str());
            let owner = self.receiver(place).unwrap_or_else(|| owner.to_owned());
            let own = place.counts;
            let last = place
                .row
                .map_or_else(|| self.end_line(place.last), |row| row.lines.last);
            Some(
                json!({"kind": "function", "path": self.path, "first": self.line(place.first),
                "last": last, "role": role, "name": place.name, "owner": owner,
                "decisions": own.sum, "depth": own.depth, "ifs": own.ifs,
                "loops": own.loops, "endless": own.endless, "switches": own.switches,
                "arms": own.arms, "defaults": own.defaults, "ternaries": own.ternaries,
                "handlers": own.handlers, "list_loops": own.list_loops,
                "list_filters": own.list_filters, "ands": own.ands, "ors": own.ors,
                "coalesces": own.coalesces}),
            )
        });
        rows.collect()
    }

    /// Everything that can hold or own code, an outer one before its inner ones.
    fn places(&self) -> Vec<Place<'_>> {
        let functions = self.tree.functions.iter().zip(&self.record.functions);
        let functions = functions.filter(|(mark, _)| {
            !mark.flags.has(FunctionFlags::NO_BODY) && self.is_outside(mark.name)
        });
        let mut places: Vec<Place<'_>> = functions
            .map(|(mark, row)| self.function(mark, row))
            .collect();
        let closures = self.tree.closures.iter();
        let closures = closures.filter(|mark| self.is_outside(mark.span.first));
        places.extend(closures.map(|mark| Place {
            first: mark.span.first,
            last: mark.span.last,
            name: String::new(),
            owner_name: String::new(),
            role: Role::Closure,
            node: Some(mark.node),
            row: None,
            counts: Decisions::default(),
        }));
        places.extend(
            self.tree
                .types
                .iter()
                .filter_map(|mark| self.type_place(mark)),
        );
        // A type first, when a function starts with the same token.
        places.sort_by_key(|place| (place.first, std::cmp::Reverse(place.last)));
        places
    }

    fn function<'a>(&self, mark: &FunctionMark, row: &'a Function) -> Place<'a> {
        let name = self.function_name(mark, row);
        let (first, role) = self.start_and_role(mark);
        Place {
            first,
            last: mark.span.last,
            owner_name: name.clone(),
            name,
            role,
            node: Some(mark.node),
            row: Some(row),
            counts: Decisions::default(),
        }
    }

    fn function_name(&self, mark: &FunctionMark, row: &Function) -> String {
        // `export default function () {}` has only words where the name would stand.
        let word = self.keyword(mark.name);
        if matches!(word, Some(Keyword::Function | Keyword::Default)) && !self.is_member(mark) {
            return String::new();
        }
        self.raw(mark.name, self.name(row.name))
    }

    /// `{ default() {} }`, `function: () => 1` and `a.default = () => 1` do have such a name.
    fn is_member(&self, mark: &FunctionMark) -> bool {
        let next = self.operator(mark.name + 1);
        let is_method = self.keyword(mark.name) == Some(Keyword::Default)
            && matches!(next, Some(Operator::ParenOpen | Operator::Less));
        is_method || matches!(next, Some(Operator::Colon | Operator::Equal))
    }

    fn start_and_role(&self, mark: &FunctionMark) -> (u32, Role) {
        let first = mark.span.first;
        if !self.is_script() {
            let word = match self.language {
                SourceLanguage::Rust => Keyword::Fn,
                SourceLanguage::Go => Keyword::Func,
                SourceLanguage::Python
                | SourceLanguage::TypeScript
                | SourceLanguage::Script
                | SourceLanguage::JavaScript => {
                    return (first, Role::Function);
                }
            };
            return (self.find(mark.span, word).unwrap_or(first), Role::Function);
        }
        let role = if mark.flags.has(FunctionFlags::VALUE) {
            Role::Closure
        } else {
            Role::Function
        };
        let after_async = first + u32::from(self.keyword(first) == Some(Keyword::Async));
        let is_expression = self.keyword(after_async) == Some(Keyword::Function);
        if is_expression {
            return (after_async, role);
        }
        if role == Role::Closure {
            return (first, role);
        }
        (mark.name.max(first), role)
    }

    fn type_place(&self, mark: &TypeMark) -> Option<Place<'_>> {
        let item = self.tree.items.get(mark.item as usize)?;
        if !self.is_outside(item.name) {
            return None;
        }
        // Object types of TypeScript are passed over, and a Rust trait is an owner.
        if self.is_script() && mark.form != TypeForm::Record {
            return None;
        }
        // The type of `impl dyn A` and `impl (A, B)` has no name, and the item has its first token.
        // A class of a script can have a text or a keyword as its name: `{ "a": class {} }`.
        let kind = self.kind(item.name);
        let is_named = kind == TokenKind::Name
            || (matches!(kind, TokenKind::Keyword | TokenKind::Text)
                && self.language != SourceLanguage::Rust);
        let name = if is_named {
            self.written(item.name)
        } else {
            String::new()
        };
        Some(Place {
            first: item.span.first,
            last: item.span.last,
            name: String::new(),
            owner_name: name,
            role: Role::Type,
            node: None,
            row: None,
            counts: Decisions::default(),
        })
    }

    /// The type of a Go method.
    fn receiver(&self, place: &Place<'_>) -> Option<String> {
        let is_method = self.language == SourceLanguage::Go
            && place.role == Role::Function
            && self.operator(place.first + 1) == Some(Operator::ParenOpen);
        if !is_method {
            return None;
        }
        let (open, close) = (place.first + 1, self.mate(place.first + 1));
        let list =
            (open + 1..close).find(|&token| self.operator(token) == Some(Operator::BracketOpen));
        let names = open + 1..list.unwrap_or(close);
        let mut names = names
            .rev()
            .filter(|&token| self.kind(token) == TokenKind::Name);
        names.next().map(|name| self.written(name))
    }

    /// Counts each node for the function or closure around it in the tree.
    fn count(&self, places: &mut [Place<'_>]) {
        let rows = places.iter().enumerate();
        let rows: HashMap<usize, usize> = rows
            .filter_map(|(row, place)| Some((place.node?.index(), row)))
            .collect();
        let mut open: Vec<Level> = Vec::new();
        for (index, &node) in self.tree.nodes.iter().enumerate() {
            while open.pop_if(|level| level.end <= index).is_some() {}
            let outer = open.last();
            let (place, depth) = if matches!(node.kind, NodeKind::Function | NodeKind::Closure) {
                (rows.get(&index).copied(), 0)
            } else {
                let is_block = matches!(
                    node.kind,
                    NodeKind::If | NodeKind::Loop | NodeKind::Switch | NodeKind::Try
                );
                let opens = is_block && !(node.kind == NodeKind::If && node.has(Node::CHAINED));
                let depth = outer.map_or(0, |level| level.depth) + u32::from(opens);
                let place = outer.and_then(|level| level.place);
                if let Some(place) = place {
                    let own = &mut places[place].counts;
                    own.depth = own.depth.max(depth);
                    self.count_node(own, node, index);
                }
                (place, depth)
            };
            open.push(Level {
                end: index + 1 + node.size as usize,
                place,
                depth,
            });
        }
    }

    /// A row of the record has the counts of the function and of its closures. What only one of the
    /// two saw is a fault that no comparison with the oracle shows.
    fn compare_counts(&self, places: &[Place<'_>], around: &Around, gaps: &mut Vec<Value>) {
        let mut sums = vec![[0_u32; 6]; places.len()];
        for (index, place) in places.iter().enumerate() {
            let mut holder = index;
            while places[holder].row.is_none()
                && let Some(outer) = around.parents[holder]
            {
                holder = outer;
            }
            let own = place.counts;
            let parts = [
                own.ifs + own.ternaries,
                own.arms - own.defaults,
                own.ands + own.ors + own.coalesces,
                own.loops + own.endless + own.list_loops + own.list_filters,
                own.endless,
                own.handlers,
            ];
            for (sum, part) in sums[holder].iter_mut().zip(parts) {
                *sum += part;
            }
        }
        for (place, sum) in places.iter().zip(sums) {
            let Some(row) = place.row else { continue };
            let own = &row.counts;
            let counts = [
                own.decisions,
                own.arms,
                own.short_circuits,
                own.loops,
                own.endless_loops,
                own.handlers,
            ];
            // Inside of a macro only the record has something.
            let has_macro = self
                .macros
                .iter()
                .any(|&(open, _)| place.first < open && open < place.last);
            if !has_macro && counts.map(u32::from) != sum {
                let why = format!(
                    "the record of {} counts {counts:?} and not {sum:?}",
                    place.name
                );
                gaps.push(self.gap(self.line(place.first), &why));
            }
        }
    }

    fn count_node(&self, own: &mut Decisions, node: Node, index: usize) {
        let (field, decisions) = match node.kind {
            NodeKind::If => (&mut own.ifs, 1),
            NodeKind::Loop if node.has(Node::ENDLESS) => (&mut own.endless, 0),
            NodeKind::Loop => (&mut own.loops, 1),
            NodeKind::Ternary => (&mut own.ternaries, 1),
            NodeKind::Handler => (&mut own.handlers, 0),
            NodeKind::ListLoop => (&mut own.list_loops, 1),
            NodeKind::ListFilter => (&mut own.list_filters, 1),
            NodeKind::And => (&mut own.ands, 0),
            NodeKind::Or => (&mut own.ors, 0),
            NodeKind::Coalesce => (&mut own.coalesces, 0),
            NodeKind::Switch => {
                let (arms, defaults) = self.arms(node, index);
                own.arms += arms;
                own.defaults += defaults;
                let is_covered = defaults > 0
                    || self.language == SourceLanguage::Rust
                    || self.keyword(node.token) == Some(Keyword::Select);
                let ways = arms + u32::from(!is_covered && arms > 0);
                (&mut own.switches, ways.saturating_sub(1))
            }
            NodeKind::Function
            | NodeKind::Closure
            | NodeKind::Arm
            | NodeKind::DefaultArm
            | NodeKind::Try
            | NodeKind::Finally
            | NodeKind::Block
            | NodeKind::Condition
            | NodeKind::Statement
            | NodeKind::Assign
            | NodeKind::Define
            | NodeKind::Call
            | NodeKind::Await
            | NodeKind::Return
            | NodeKind::Throw
            | NodeKind::Break
            | NodeKind::Continue => return,
        };
        *field += 1;
        own.sum += decisions;
    }

    /// How many arms a switch has, and how many of them are for the rest.
    fn arms(&self, node: Node, index: usize) -> (u32, u32) {
        let end = index + 1 + node.size as usize;
        let mut next = index + 1;
        let (mut arms, mut defaults) = (0, 0);
        while let Some(part) = self.tree.nodes.get(next).filter(|_| next < end) {
            arms += u32::from(matches!(part.kind, NodeKind::Arm | NodeKind::DefaultArm));
            defaults += u32::from(part.kind == NodeKind::DefaultArm);
            next += 1 + part.size as usize;
        }
        (arms, defaults)
    }
}

/// Which place stands around which.
struct Around {
    parents: Vec<Option<usize>>,
}

impl Around {
    fn new(places: &[Place<'_>]) -> Self {
        let mut open: Vec<usize> = Vec::new();
        let parents = places.iter().enumerate().map(|(index, place)| {
            while open
                .pop_if(|outer| places[*outer].last < place.first)
                .is_some()
            {}
            let parent = open.last().copied();
            open.push(index);
            parent
        });
        Self {
            parents: parents.collect(),
        }
    }
}

/// Imports, calls, literals and types.
impl Source<'_> {
    fn facts(&self) -> Vec<Value> {
        let imports = self.tree.imports.iter().zip(&self.record.imports);
        let imports = imports
            .filter(|(mark, _)| self.is_outside(mark.token))
            .flat_map(|(mark, row)| self.import(mark, row));
        let calls = self.tree.calls.iter().zip(&self.record.calls);
        let calls = calls.filter_map(|(mark, row)| self.call(mark, row));
        // `import("m").T` is an import and no literal.
        let types = self.tree.imports.iter();
        let types = types.filter(|mark| self.is_script() && mark.kind == ImportKind::TypeOnly);
        let paths: HashSet<u32> = types
            .flat_map(|mark| mark.path.of(&self.tree.segments))
            .copied()
            .collect();
        let literals = self.tree.literals.iter().zip(&self.record.literals);
        let literals = literals
            .filter(|(mark, _)| self.is_outside(mark.token) && !paths.contains(&mark.token))
            .map(|(mark, row)| self.literal(mark.token, Some(row)));
        // The oracle has every literal in a macro, also those of attributes and gaps.
        let inside = self.macros.iter().flat_map(|&(open, close)| open..close);
        let inside = inside
            .filter(|&token| matches!(self.kind(token), TokenKind::Number | TokenKind::Text))
            .map(|token| self.literal(token, None));
        let declared = self
            .tree
            .types
            .iter()
            .filter_map(|mark| self.declared_type(mark));
        imports
            .chain(calls)
            .chain(literals)
            .chain(inside)
            .chain(declared)
            .collect()
    }

    fn import(&self, mark: &ImportMark, row: &Import) -> Vec<Value> {
        match self.language {
            SourceLanguage::Rust => self.rust_import(mark, row),
            SourceLanguage::Python => self.python_import(mark, row),
            SourceLanguage::Go => vec![self.go_import(mark, row)],
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                self.script_import(mark, row)
            }
        }
    }

    /// The names of an import with the new ones. The record has the name again where none is, so
    /// the tree says whether one was written.
    fn brought(&self, mark: &ImportMark, row: &Import) -> Vec<(u32, String, String)> {
        let marks = mark.names.of(&self.tree.import_names).iter();
        let rows = row.names.of(&self.record.import_names);
        let pairs = marks.zip(rows).map(|(own, there)| {
            let here = own.here.map(|here| self.raw(here, self.name(there.here)));
            let name = self.raw(own.name, self.name(there.name));
            (own.name, name, here.unwrap_or_default())
        });
        pairs.collect()
    }

    fn here(&self, mark: &ImportMark, row: &Import) -> String {
        let both = mark.here.zip(row.here);
        both.map_or_else(String::new, |(token, here)| {
            self.raw(token, self.name(here))
        })
    }

    fn rust_import(&self, mark: &ImportMark, row: &Import) -> Vec<Value> {
        let words = [
            (Keyword::Use, "use"),
            (Keyword::Extern, "extern"),
            (Keyword::Mod, "mod"),
        ];
        // `pub(in a::b) use` is the longest start.
        let start = (mark.token..mark.token.saturating_add(64)).find_map(|token| {
            let word = self.keyword(token)?;
            let (_, form) = words.iter().find(|(own, _)| *own == word)?;
            Some((token, *form))
        });
        let (token, form) = start.unwrap_or((mark.token, "use"));
        let mut parts = vec!["super".to_owned(); usize::from(row.level)];
        let path = self.name(row.path).split("::");
        let tokens = mark.path.of(&self.tree.segments).iter();
        parts.extend(tokens.zip(path).map(|(&own, part)| self.raw(own, part)));
        let line = |module: &[String], name: &str, alias: &str| {
            let outside = if row.is_global { "::" } else { "" };
            let written = format!("{outside}{}", module.join("::"));
            let fields = json!({"form": form, "module": written, "name": name, "alias": alias,
                "level": 0, "type_only": false});
            self.row("import", self.line(token), fields)
        };
        let names = self.brought(mark, row);
        if form == "use" && !names.is_empty() {
            let rows = names.iter().map(|(_, name, here)| line(&parts, name, here));
            return rows.collect();
        }
        let (last, module) = match parts.split_last() {
            Some((last, module)) => (last.as_str(), module),
            None => ("", &[][..]),
        };
        vec![line(module, last, &self.here(mark, row))]
    }

    fn python_import(&self, mark: &ImportMark, row: &Import) -> Vec<Value> {
        let is_from = self.keyword(mark.token) == Some(Keyword::From);
        let form = if is_from { "from" } else { "import" };
        let line = |name: &str, alias: &str| {
            let fields = json!({"form": form, "module": self.name(row.path), "name": name,
                "alias": alias, "level": row.level, "type_only": false});
            self.row("import", row.line, fields)
        };
        let names = self.brought(mark, row);
        if names.is_empty() {
            // The new name of a whole module: `import a.b as c`.
            return vec![line("", &self.here(mark, row))];
        }
        let rows = names
            .iter()
            .map(|(_, name, here)| line(if is_from { name } else { "" }, here));
        rows.collect()
    }

    fn go_import(&self, mark: &ImportMark, row: &Import) -> Value {
        let path = mark.path.of(&self.tree.segments).first();
        let path = path.copied().unwrap_or(mark.token);
        // The new name stands before the path: a name, `.` or `_`.
        let before = path.checked_sub(1).filter(|&token| {
            self.kind(token) == TokenKind::Name || self.operator(token) == Some(Operator::Dot)
        });
        let names = mark.names.of(&self.tree.import_names);
        let alias = names.first().and_then(|own| own.here).or(before);
        let fields = json!({"form": "import", "module": self.name(row.path),
            "name": "", "alias": self.written_or_none(alias),
            "level": 0, "type_only": false});
        self.row("import", self.line(alias.unwrap_or(path)), fields)
    }

    fn script_import(&self, mark: &ImportMark, row: &Import) -> Vec<Value> {
        let path = mark.path.of(&self.tree.segments).first();
        let path = path.copied().unwrap_or(mark.token);
        let is_only_type = row.kind == ImportKind::TypeOnly;
        let is_call = self.operator(path.saturating_sub(1)) == Some(Operator::ParenOpen);
        let word = path.saturating_sub(2);
        let form = if is_call && self.written(word) == "require" {
            "require"
        } else if is_call && is_only_type {
            "type"
        } else if is_call {
            "dynamic"
        } else if self.keyword(mark.token) == Some(Keyword::Export) {
            "export"
        } else {
            "import"
        };
        // The line is that of the keyword, also when the call stands inside of a longer statement.
        let is_old_form = self.keyword(mark.token) == Some(Keyword::Import) && form == "require";
        let token = if is_call && !is_old_form {
            word
        } else {
            mark.token
        };
        let line = |name: &str, alias: &str, is_type: bool| {
            let fields = json!({"form": form, "module": self.name(row.path),
                "name": name, "alias": alias, "level": 0, "type_only": is_type});
            self.row("import", self.line(token), fields)
        };
        let names = self.brought(mark, row);
        if is_old_form {
            let rows = row.names.of(&self.record.import_names).first();
            let alias = rows.map_or("", |own| self.name(own.here));
            return vec![line("", alias, is_only_type)];
        }
        if names.is_empty() || is_call {
            return vec![line("", "", is_only_type)];
        }
        let rows = names.iter().map(|(own, name, here)| {
            // `import D from "m"` brings the name `default`, which nobody wrote.
            if self.keyword(*own) == Some(Keyword::Import) {
                return line("default", here, is_only_type);
            }
            // `{ type a }` is only a type, and `{ type }` is a name.
            let before = own.saturating_sub(1);
            let is_type = self.written(before) == "type"
                && matches!(
                    self.operator(before.saturating_sub(1)),
                    Some(Operator::BraceOpen | Operator::Comma)
                );
            line(&unquoted(name), &unquoted(here), is_only_type || is_type)
        });
        rows.collect()
    }

    /// `None` inside of a macro.
    fn call(&self, mark: &CallMark, row: &Call) -> Option<Value> {
        let node = self.tree.nodes.get(mark.node.index());
        let token = node.map_or(0, |node| node.token);
        if !self.is_outside(token) {
            return None;
        }
        let has = |flag| node.is_some_and(|node| node.has(flag));
        let names = mark.callee.of(&self.tree.segments);
        let form = if has(Node::MACRO) {
            "macro"
        } else if self.is_tag(token, names) {
            "tag"
        } else if has(Node::NEW) {
            "new"
        } else {
            "call"
        };
        let count = if matches!(form, "macro" | "tag") {
            0
        } else {
            row.arguments.of(&self.record.arguments).len()
        };
        let start = self.before_type_arguments(token);
        let line = if start == token {
            row.line
        } else {
            self.line(start)
        };
        let fields = json!({"form": form, "callee": self.callee(row, names), "args": count});
        Some(self.row("call", line, fields))
    }

    fn callee(&self, row: &Call, tokens: &[u32]) -> String {
        let mut text = String::new();
        let names = row.callee.of(&self.record.callee_names);
        if row.form == CallForm::Partial || names.is_empty() {
            text.push('?');
        }
        for (&token, &name) in tokens.iter().zip(names) {
            let is_path = self.operator(token.saturating_sub(1)) == Some(Operator::PathSeparator);
            if is_path {
                text.push_str("::");
            } else if !text.is_empty() {
                text.push('.');
            }
            text.push_str(&self.raw(token, self.name(name)));
        }
        text
    }

    /// The token behind `<A, B<C>>`, or `token` itself when no such list starts there.
    fn after_type_arguments(&self, token: u32) -> u32 {
        let (mut next, mut open) = (token, 0_u32);
        loop {
            match self.operator(next) {
                Some(Operator::Less) => open += 1,
                Some(Operator::Greater) => open = open.saturating_sub(1),
                Some(Operator::ShiftRight) => open = open.saturating_sub(2),
                Some(Operator::ShiftRightZero) => open = open.saturating_sub(3),
                _ if self.kind(next) == TokenKind::End => return token,
                _ => {}
            }
            if open == 0 {
                return if next == token { token } else { next + 1 };
            }
            next += 1;
        }
    }

    /// The token before `<A, B<C>>` when `token` ends such a list, or `token` itself.
    fn before_type_arguments(&self, token: u32) -> u32 {
        let (mut next, mut open) = (token, 0_u32);
        loop {
            match self.operator(next) {
                Some(Operator::Greater) => open += 1,
                Some(Operator::ShiftRight) => open += 2,
                Some(Operator::ShiftRightZero) => open += 3,
                Some(Operator::Less) => open = open.saturating_sub(1),
                _ => {}
            }
            if open == 0 || next == 0 {
                return if next == token {
                    token
                } else {
                    next.saturating_sub(1)
                };
            }
            next -= 1;
        }
    }

    fn is_tag(&self, token: u32, names: &[u32]) -> bool {
        let next = self.after_type_arguments(names.last().copied().unwrap_or(token) + 1);
        self.is_script()
            && (self.kind(next) == TokenKind::TemplateStart
                || (self.kind(next) == TokenKind::Text && self.written(next).starts_with('`')))
    }

    /// A literal. One in a macro has no row.
    fn literal(&self, token: u32, row: Option<&Literal>) -> Value {
        let is_template = self.kind(token) == TokenKind::TemplateStart;
        let last = if is_template { self.mate(token) } else { token };
        let mut text = self.whole(token, last);
        // The record cuts a longer one.
        if let Some(row) = row.filter(|_| text.len() <= 256) {
            self.name(row.text).clone_into(&mut text);
        }
        let is_char = matches!(self.language, SourceLanguage::Rust | SourceLanguage::Go)
            && text.trim_start_matches('b').starts_with('\'');
        let form = if is_template {
            "template"
        } else if self.kind(token) == TokenKind::Number {
            "number"
        } else if is_char {
            "char"
        } else if self.is_script() && text.starts_with('/') {
            "regex"
        } else {
            "text"
        };
        self.row(
            "literal",
            row.map_or_else(|| self.line(token), |row| row.line),
            json!({"form": form, "text": text}),
        )
    }

    fn declared_type(&self, mark: &TypeMark) -> Option<Value> {
        let item = self.tree.items.get(mark.item as usize)?;
        let row = self.record.items.get(mark.item as usize)?;
        if !self.is_outside(item.name) {
            return None;
        }
        let owner = item
            .owner
            .and_then(|owner| self.tree.items.get(owner as usize));
        let is_part = owner.is_some_and(|owner| owner.kind == ItemKind::Type);
        if mark.form == TypeForm::Extension || (is_part && self.language == SourceLanguage::Rust) {
            return None;
        }
        let word = self.written(item.name.saturating_sub(1));
        let form = match (self.language, word.as_str()) {
            (SourceLanguage::Go, _) => self.go_type(item.name),
            (_, "struct") => "struct",
            (_, "enum") => "enum",
            (_, "union") => "union",
            (_, "trait") => "trait",
            (_, "interface") => "interface",
            (_, "type") => "alias",
            _ => "class",
        };
        let fields = json!({"form": form, "name": self.raw(item.name, self.name(row.name))});
        Some(self.row("type", self.line(item.name), fields))
    }

    fn go_type(&self, name: u32) -> &'static str {
        let mut next = name + 1;
        // Type parameters, but not the length of `type A [4]int`.
        let is_list = self.operator(next) == Some(Operator::BracketOpen)
            && self.kind(next + 1) == TokenKind::Name
            && self.operator(next + 2) != Some(Operator::BracketClose);
        if is_list {
            next = self.mate(next) + 1;
        }
        match (self.keyword(next), self.operator(next)) {
            (Some(Keyword::Struct), _) => "struct",
            (Some(Keyword::Interface), _) => "interface",
            (_, Some(Operator::Equal)) => "alias",
            _ => "defined",
        }
    }
}

fn unquoted(text: &str) -> String {
    let quotes = ['"', '\'', '`'];
    let inside = text
        .strip_prefix(quotes)
        .and_then(|rest| rest.strip_suffix(quotes));
    inside.unwrap_or(text).to_owned()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    type Fields = BTreeMap<String, String>;

    /// A line such as `function name=f text='"a"'`, with the quotes of a shell.
    fn wanted(line: &str) -> Fields {
        let mut words = vec!["kind=".to_owned()];
        let mut quote = None;
        let mut letters = line.chars();
        while let Some(letter) = letters.next() {
            match (letter, quote) {
                (_, Some(own)) if letter == own => quote = None,
                ('\\', Some('"')) => words.last_mut().unwrap().extend(letters.next()),
                ('\'' | '"', None) => quote = Some(letter),
                (' ', None) => words.push(String::new()),
                _ => words.last_mut().unwrap().push(letter),
            }
        }
        let fields = words.iter().filter_map(|word| word.split_once('='));
        fields
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect()
    }

    /// The fields of a row that say something, in the form of the hand-written answers.
    fn written(row: &Value) -> Fields {
        let fields = row.as_object().unwrap().iter();
        let fields = fields.filter(|&(name, value)| {
            name != "path" && ![json!(""), json!(0), json!(false)].contains(value)
        });
        let fields = fields.map(|(name, value)| {
            let text = value.as_str().map(str::to_owned);
            (name.clone(), text.unwrap_or_else(|| value.to_string()))
        });
        fields.collect()
    }

    fn rows(path: &str, text: &[u8], mode: Mode) -> Vec<Fields> {
        let path = Path::new(path);
        let language = SourceLanguage::of(path).unwrap();
        let lines = read_file(path, language, text, mode, &mut Default::default());
        let rows = lines.lines().skip(1);
        rows.map(|row| written(&serde_json::from_str(row).unwrap()))
            .collect()
    }

    /// The answers were written by hand, and the test of `tools/engine-oracle` compares them with
    /// the parsers of the languages.
    #[test]
    fn it_gives_the_answers_that_were_written_by_hand() {
        let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tools/engine-oracle/cases");
        for (language, shape, facts) in [
            ("rust", "shape.rs", "facts.rs"),
            ("go", "shape.go", "facts.go"),
            ("python", "shape.py", "facts.py"),
            ("typescript", "shape.ts", "facts.tsx"),
        ] {
            let folder = cases.join(language);
            for (name, mode, answer) in [
                (shape, Mode::Functions, "shape.functions"),
                (facts, Mode::Facts, "facts.facts"),
            ] {
                let text = std::fs::read(folder.join(name)).unwrap();
                let answer = std::fs::read_to_string(folder.join(answer)).unwrap();
                let mut answer: Vec<Fields> = answer.lines().map(wanted).collect();
                let mut found = rows(name, &text, mode);
                if mode == Mode::Facts {
                    answer.sort();
                    found.sort();
                }
                assert_eq!(found, answer, "{language} {name}");
            }
        }
    }

    /// The first token of a node does not say which function it belongs to.
    #[test]
    fn a_node_belongs_to_the_function_around_it_in_the_tree() {
        let text = "function f(x) { for (;;) { switch (x) { \
                    case 1: function g() {} for (const y of z) h(y); } } }";
        let found = rows("a.ts", text.as_bytes(), Mode::Functions);
        let field = |row: usize, name: &str| found[row].get(name).map(String::as_str);
        assert_eq!(
            [field(0, "name"), field(0, "depth")],
            [Some("f"), Some("3")]
        );
        assert_eq!(
            [field(1, "name"), field(1, "role")],
            [Some("g"), Some("function")]
        );
    }

    #[test]
    fn a_gap_says_why() {
        let found = rows("a.go", b"package a\nfunc f() { a := ? }", Mode::Functions);
        let gaps = found.iter().filter(|row| row["kind"] == "gap");
        let reasons: Vec<&str> = gaps.map(|row| row["reason"].as_str()).collect();
        assert!(!reasons.is_empty(), "{found:?}");
        assert!(reasons.iter().all(|reason| !reason.is_empty()));
    }

    /// The names, texts and lines are those of the record, and the measures see no others.
    #[test]
    fn a_row_has_what_the_record_says() {
        let text = "class C { [a.b]() { return `x\n${1}\ny` } }";
        let found = rows("a.ts", text.as_bytes(), Mode::Functions);
        let field = |name: &str| found[0].get(name).map(String::as_str);
        assert_eq!([field("name"), field("last")], [Some("[a.b]"), Some("3")]);
    }

    /// The parsers of the oracle do not read the inside of a macro.
    #[test]
    fn what_stands_in_a_macro_is_left_out() {
        let text = "a! { mod b; fn c() { d(1); m!(2) } #[e = \"f\"] struct G; } fn h() {}";
        assert_eq!(rows("a.rs", text.as_bytes(), Mode::Functions).len(), 1);
        let found = rows("a.rs", text.as_bytes(), Mode::Facts);
        let kinds: Vec<&str> = found.iter().map(|row| row["kind"].as_str()).collect();
        assert_eq!(kinds, ["call", "literal", "literal", "literal"]);
    }
}
