//! Prints what the readers of the measure engine see, in the form of `tools/engine-oracle`, so
//! that both can be compared line by line (experiment X1). It is a tool for development.
//!
//! Use: `engine_dump <rust|go|python|typescript> <folder> [--facts]`.
//!
//! It differs from the form in two places. A `gap` line stands for each part that a reader of the
//! engine did not understand, in every language. A Python name is printed as written and not in
//! the form NFKC.

use std::collections::HashSet;
use std::error::Error;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use harness_runner::engine::answer::Reason;
use harness_runner::engine::facts::{
    CallMark, FunctionFlags, FunctionMark, ImportKind, ImportMark, ImportNameMark, ItemKind,
    Keyword, Node, NodeKind, Operator, Rows, SourceLanguage, TokenKind, TokenSpan, Tokens, Tree,
    TypeForm, TypeMark,
};
use harness_runner::engine::{Fuel, tokens, tree};
use harness_runner::output;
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
    match output::error_line(why) {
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
        "typescript" => &[SourceLanguage::TypeScript, SourceLanguage::Script],
        _ => return Err(format!("no reader for {language}").into()),
    };
    let (paths, listed_by) = listed(folder)?;
    let mode_name = match mode {
        Mode::Functions => "functions",
        Mode::Facts => "facts",
    };
    let head = json!({"kind": "reader", "language": language, "parser": "harness engine",
        "mode": mode_name, "listed_by": listed_by});
    output::line(&head.to_string())?;
    let mut chosen = Vec::new();
    let mut files = 0_usize;
    for path in paths {
        let Some(own) = SourceLanguage::of(&path).filter(|own| languages.contains(own)) else {
            continue;
        };
        files += 1;
        if let Some(reason) = why_skipped(folder, &path) {
            output::line(&file_line(&path, "skipped", &reason, b"").to_string())?;
        } else {
            chosen.push((path, own));
        }
    }
    let mut buffers = (Tokens::default(), Tree::default());
    for (path, own) in chosen {
        let text = std::fs::read(folder.join(&path))?;
        output::line(&read_file(&path, own, &text, mode, &mut buffers))?;
    }
    output::line(&json!({"kind": "end", "files": files}).to_string())?;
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
    let source = Source {
        path: path.to_string_lossy().into_owned(),
        language,
        text,
        tokens,
        tree,
    };
    let mut lines = file_line(path, "read", "", text).to_string();
    let rows = match mode {
        Mode::Functions => source.functions(),
        Mode::Facts => source.facts(),
    };
    for row in source.gaps().into_iter().chain(rows) {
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

/// One file and what the readers found in it.
struct Source<'a> {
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
struct Place {
    first: u32,
    last: u32,
    name: String,
    /// What it is called as an owner. Empty for one that is passed over.
    owner_name: String,
    role: Role,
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

    fn before(&self, token: u32) -> Option<u32> {
        (0..token).rev().find(|&own| !self.is_unwritten(own))
    }

    fn is_unwritten(&self, token: u32) -> bool {
        matches!(
            self.kind(token),
            TokenKind::LineEnd | TokenKind::Indent | TokenKind::Dedent | TokenKind::End
        )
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

    /// The last line of the last token that somebody wrote.
    fn last_line(&self, span: TokenSpan) -> u32 {
        let mut last = span.last;
        while last > span.first && self.is_unwritten(last) {
            last -= 1;
        }
        let end = self.tokens.end.get(last as usize);
        let end = end.copied().unwrap_or(0).saturating_sub(1);
        self.tokens.line_of(end)
    }

    fn find(&self, span: TokenSpan, wanted: Keyword) -> Option<u32> {
        (span.first..=span.last).find(|&token| self.keyword(token) == Some(wanted))
    }

    fn is_script(&self) -> bool {
        matches!(
            self.language,
            SourceLanguage::TypeScript | SourceLanguage::Script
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
        let texts = texts.map(|gap| self.tokens.line_of(gap.start));
        let parts = self.tree.gaps.iter().map(|gap| self.line(gap.span.first));
        let mut lines: Vec<u32> = texts.chain(parts).collect();
        lines.sort_unstable();
        let rows = lines
            .into_iter()
            .map(|line| self.row("gap", line, json!({})));
        rows.collect()
    }
}

/// Functions.
impl Source<'_> {
    fn functions(&self) -> Vec<Value> {
        let mut places = self.places();
        let around = Around::new(&places);
        self.count(&mut places, &around);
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
            let span = TokenSpan {
                first: place.first,
                last: place.last,
            };
            Some(
                json!({"kind": "function", "path": self.path, "first": self.line(place.first),
                "last": self.last_line(span), "role": role, "name": place.name, "owner": owner,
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
    fn places(&self) -> Vec<Place> {
        let functions = self.tree.functions.iter();
        let functions = functions.filter(|mark| !mark.flags.has(FunctionFlags::NO_BODY));
        let mut places: Vec<Place> = functions.map(|mark| self.function(mark)).collect();
        places.extend(self.tree.closures.iter().map(|mark| Place {
            first: mark.span.first,
            last: mark.span.last,
            name: String::new(),
            owner_name: String::new(),
            role: Role::Closure,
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

    fn function(&self, mark: &FunctionMark) -> Place {
        let name = self.function_name(mark);
        let (first, role) = self.start_and_role(mark);
        Place {
            first,
            last: mark.span.last,
            owner_name: name.clone(),
            name,
            role,
            counts: Decisions::default(),
        }
    }

    fn function_name(&self, mark: &FunctionMark) -> String {
        // `export default function () {}` has only words where the name would stand.
        let word = self.keyword(mark.name);
        if matches!(word, Some(Keyword::Function | Keyword::Default)) && !self.is_member(mark) {
            return String::new();
        }
        if self.operator(mark.name) == Some(Operator::BracketOpen) {
            return self.whole(mark.name, self.mate(mark.name));
        }
        self.written(mark.name)
    }

    /// `{ default() {} }` and `function: () => 1` do have such a name.
    fn is_member(&self, mark: &FunctionMark) -> bool {
        let next = self.operator(mark.name + 1);
        let is_method = self.keyword(mark.name) == Some(Keyword::Default)
            && matches!(next, Some(Operator::ParenOpen | Operator::Less));
        is_method || next == Some(Operator::Colon)
    }

    fn start_and_role(&self, mark: &FunctionMark) -> (u32, Role) {
        let first = mark.span.first;
        if !self.is_script() {
            let word = match self.language {
                SourceLanguage::Rust => Keyword::Fn,
                SourceLanguage::Go => Keyword::Func,
                SourceLanguage::Python | SourceLanguage::TypeScript | SourceLanguage::Script => {
                    return (first, Role::Function);
                }
            };
            return (self.find(mark.span, word).unwrap_or(first), Role::Function);
        }
        let after_async = first + u32::from(self.keyword(first) == Some(Keyword::Async));
        let is_expression = self.keyword(after_async) == Some(Keyword::Function);
        if is_expression {
            let is_value = mark.flags.has(FunctionFlags::VALUE) || self.is_operand(first);
            let role = if is_value {
                Role::Closure
            } else {
                Role::Function
            };
            return (after_async, role);
        }
        if mark.flags.has(FunctionFlags::VALUE) {
            return (first, Role::Closure);
        }
        (mark.name.max(first), Role::Function)
    }

    /// True when a `function` here is a value and no declaration.
    fn is_operand(&self, token: u32) -> bool {
        let Some(before) = self.before(token) else {
            return false;
        };
        // `a = b[0]` can end without a semicolon, and then a declaration follows.
        let flags = self.tokens.flags.get(token as usize);
        let is_first = flags.is_some_and(|flags| flags & 1 != 0);
        match (self.operator(before), self.keyword(before)) {
            (Some(operator), _) if is_first => !matches!(
                operator,
                Operator::Semicolon
                    | Operator::BraceOpen
                    | Operator::BraceClose
                    | Operator::ParenClose
                    | Operator::BracketClose
                    | Operator::Greater
                    | Operator::ShiftRight
                    | Operator::Increment
                    | Operator::Decrement
                    | Operator::Not
            ),
            (Some(operator), _) => !matches!(
                operator,
                Operator::Semicolon
                    | Operator::BraceOpen
                    | Operator::BraceClose
                    | Operator::ParenClose
            ),
            (_, Some(word)) => {
                !is_first
                    && !matches!(
                        word,
                        Keyword::Export | Keyword::Default | Keyword::Else | Keyword::Do
                    )
            }
            _ => false,
        }
    }

    fn type_place(&self, mark: &TypeMark) -> Option<Place> {
        let item = self.tree.items.get(mark.item as usize)?;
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
            counts: Decisions::default(),
        })
    }

    /// The type of a Go method.
    fn receiver(&self, place: &Place) -> Option<String> {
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

    fn count(&self, places: &mut [Place], around: &Around) {
        let mut open: Vec<Level> = Vec::new();
        for (index, &node) in self.tree.nodes.iter().enumerate() {
            while open.pop_if(|level| level.end <= index).is_some() {}
            if matches!(node.kind, NodeKind::Function | NodeKind::Closure) {
                continue;
            }
            let mut place = around.function(places, node.token);
            // A ternary has the token of its first part, and that can be a function.
            if node.kind == NodeKind::Ternary
                && let Some(own) = place.filter(|&own| places[own].first == node.token)
            {
                place = around.outer_function(places, own);
            }
            let outer = open.last().filter(|level| level.place == place);
            let is_block = matches!(
                node.kind,
                NodeKind::If | NodeKind::Loop | NodeKind::Switch | NodeKind::Try
            );
            let opens = is_block && !(node.kind == NodeKind::If && node.has(Node::CHAINED));
            let depth = outer.map_or(0, |level| level.depth) + u32::from(opens);
            if let Some(place) = place {
                let own = &mut places[place].counts;
                own.depth = own.depth.max(depth);
                self.count_node(own, node, index);
            }
            open.push(Level {
                end: index + 1 + node.size as usize,
                place,
                depth,
            });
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
    fn new(places: &[Place]) -> Self {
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

    /// The innermost function around a token.
    fn function(&self, places: &[Place], token: u32) -> Option<usize> {
        let after = places.partition_point(|place| place.first <= token);
        let found = after.checked_sub(1)?;
        if places[found].last >= token && places[found].role != Role::Type {
            return Some(found);
        }
        let mut outer = self.outer_function(places, found);
        while let Some(own) = outer.filter(|&own| places[own].last < token) {
            outer = self.outer_function(places, own);
        }
        outer
    }

    /// The function around a place.
    fn outer_function(&self, places: &[Place], place: usize) -> Option<usize> {
        let mut found = self.parents[place];
        while let Some(own) = found.filter(|&own| places[own].role == Role::Type) {
            found = self.parents[own];
        }
        found
    }
}

/// Imports, calls, literals and types.
impl Source<'_> {
    fn facts(&self) -> Vec<Value> {
        let imports = self.tree.imports.iter().flat_map(|mark| self.import(mark));
        let calls = self.tree.calls.iter().map(|mark| self.call(mark));
        // `import("m").T` is an import and no literal.
        let types = self.tree.imports.iter();
        let types = types.filter(|mark| self.is_script() && mark.kind == ImportKind::TypeOnly);
        let paths: HashSet<u32> = types
            .flat_map(|mark| mark.path.of(&self.tree.segments))
            .copied()
            .collect();
        let literals = self.tree.literals.iter().map(|mark| mark.token);
        let literals = literals.filter(|token| !paths.contains(token));
        let literals = literals.map(|token| self.literal(token));
        let declared = self
            .tree
            .types
            .iter()
            .filter_map(|mark| self.declared_type(mark));
        imports
            .chain(calls)
            .chain(literals)
            .chain(declared)
            .collect()
    }

    fn import(&self, mark: &ImportMark) -> Vec<Value> {
        let names = mark.names.of(&self.tree.import_names);
        match self.language {
            SourceLanguage::Rust => self.rust_import(mark, names),
            SourceLanguage::Python => self.python_import(mark, names),
            SourceLanguage::Go => vec![self.go_import(mark, names)],
            SourceLanguage::TypeScript | SourceLanguage::Script => self.script_import(mark, names),
        }
    }

    fn rust_import(&self, mark: &ImportMark, names: &[ImportNameMark]) -> Vec<Value> {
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
        let path = mark.path.of(&self.tree.segments);
        let mut parts: Vec<String> = vec!["super".to_owned(); usize::from(mark.level)];
        parts.extend(path.iter().map(|&own| self.written(own)));
        let is_outside = form == "use" && self.operator(token + 1) == Some(Operator::PathSeparator);
        let row = |module: &[String], name: &str, alias: String| {
            let outside = if is_outside { "::" } else { "" };
            let written = format!("{outside}{}", module.join("::"));
            let fields = json!({"form": form, "module": written, "name": name, "alias": alias,
                "level": 0, "type_only": false});
            self.row("import", self.line(token), fields)
        };
        if form == "use" && !names.is_empty() {
            let rows = names.iter().map(|own| {
                let alias = self.written_or_none(own.here);
                row(&parts, &self.written(own.name), alias)
            });
            return rows.collect();
        }
        let alias = self.written_or_none(mark.here);
        let (last, module) = match parts.split_last() {
            Some((last, module)) => (last.as_str(), module),
            None => ("", &[][..]),
        };
        vec![row(module, last, alias)]
    }

    fn python_import(&self, mark: &ImportMark, names: &[ImportNameMark]) -> Vec<Value> {
        let path = mark.path.of(&self.tree.segments).iter();
        let module = path
            .map(|&own| self.written(own))
            .collect::<Vec<_>>()
            .join(".");
        let is_from = self.keyword(mark.token) == Some(Keyword::From);
        let form = if is_from { "from" } else { "import" };
        let row = |name: &str, alias: String| {
            let fields = json!({"form": form, "module": module, "name": name, "alias": alias,
                "level": mark.level, "type_only": false});
            self.row("import", self.line(mark.token), fields)
        };
        if names.is_empty() {
            // The new name of a whole module: `import a.b as c`.
            return vec![row("", self.written_or_none(mark.here))];
        }
        let rows = names.iter().map(|own| {
            let alias = self.written_or_none(own.here);
            let name = if is_from {
                self.written(own.name)
            } else {
                String::new()
            };
            row(&name, alias)
        });
        rows.collect()
    }

    fn go_import(&self, mark: &ImportMark, names: &[ImportNameMark]) -> Value {
        let path = mark.path.of(&self.tree.segments).first();
        let path = path.copied().unwrap_or(mark.token);
        // The new name stands before the path: a name, `.` or `_`.
        let before = path.checked_sub(1).filter(|&token| {
            self.kind(token) == TokenKind::Name || self.operator(token) == Some(Operator::Dot)
        });
        let alias = names.first().and_then(|own| own.here).or(before);
        let fields = json!({"form": "import", "module": unquoted(&self.written(path)),
            "name": "", "alias": self.written_or_none(alias),
            "level": 0, "type_only": false});
        self.row("import", self.line(alias.unwrap_or(path)), fields)
    }

    fn script_import(&self, mark: &ImportMark, names: &[ImportNameMark]) -> Vec<Value> {
        let path = mark.path.of(&self.tree.segments).first();
        let path = path.copied().unwrap_or(mark.token);
        let is_only_type = mark.kind == ImportKind::TypeOnly;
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
        let row_of = |name: &str, alias: String, is_type: bool| {
            let fields = json!({"form": form, "module": unquoted(&self.written(path)),
                "name": name, "alias": alias, "level": 0, "type_only": is_type});
            self.row("import", self.line(token), fields)
        };
        let row = |name: &str, alias: String| row_of(name, alias, is_only_type);
        if is_old_form {
            let alias = names
                .first()
                .map(|own| self.written(own.here.unwrap_or(own.name)));
            return vec![row("", alias.unwrap_or_default())];
        }
        if names.is_empty() || is_call {
            return vec![row("", String::new())];
        }
        let rows = names.iter().map(|own| {
            let alias = self.written_or_none(own.here);
            // `import D from "m"` brings the name `default`, which nobody wrote.
            if self.keyword(own.name) == Some(Keyword::Import) {
                return row("default", alias);
            }
            // `{ type a }` is only a type, and `{ type }` is a name.
            let before = own.name.saturating_sub(1);
            let is_type = self.written(before) == "type"
                && matches!(
                    self.operator(before.saturating_sub(1)),
                    Some(Operator::BraceOpen | Operator::Comma)
                );
            let name = unquoted(&self.written(own.name));
            row_of(&name, unquoted(&alias), is_only_type || is_type)
        });
        rows.collect()
    }

    fn call(&self, mark: &CallMark) -> Value {
        let node = self.tree.nodes.get(mark.node.index());
        let token = node.map_or(0, |node| node.token);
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
            Rows::len(mark.arguments)
        };
        let fields = json!({"form": form, "callee": self.callee(mark, names), "args": count});
        self.row("call", self.line(self.before_type_arguments(token)), fields)
    }

    fn callee(&self, mark: &CallMark, names: &[u32]) -> String {
        let mut text = String::new();
        if mark.is_partial || names.is_empty() {
            text.push('?');
        }
        for &name in names {
            let is_path = self.operator(name.saturating_sub(1)) == Some(Operator::PathSeparator);
            if is_path {
                text.push_str("::");
            } else if !text.is_empty() {
                text.push('.');
            }
            text.push_str(&self.written(name));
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

    fn literal(&self, token: u32) -> Value {
        let is_template = self.kind(token) == TokenKind::TemplateStart;
        let last = if is_template { self.mate(token) } else { token };
        let text = self.whole(token, last);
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
            self.line(token),
            json!({"form": form, "text": text}),
        )
    }

    fn declared_type(&self, mark: &TypeMark) -> Option<Value> {
        let item = self.tree.items.get(mark.item as usize)?;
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
        let fields = json!({"form": form, "name": self.written(item.name)});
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
