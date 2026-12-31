//! Recognize a metric by its constructor or parameter type, not a method name alone.
use super::{Code, HashMap, METHOD, OPEN, SourceLanguage, TokenKind, UNBOUNDED};
use crate::engine::facts::FunctionMark;

type Owner = Option<u32>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Form {
    Macro,
    Unlabeled,
    List,
    Object,
    Slice,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Source<'a> {
    Module,
    Constructor,
    Instrument,
    Map(u32),
    Macro,
    Choice(&'a str),
    Count(i64),
}

fn constructor(word: &str) -> bool {
    matches!(
        word,
        "Counter"
            | "Gauge"
            | "Histogram"
            | "Summary"
            | "CounterVec"
            | "GaugeVec"
            | "HistogramVec"
            | "IntCounterVec"
            | "IntGaugeVec"
            | "NewCounter"
            | "NewGauge"
            | "NewHistogram"
            | "NewSummary"
            | "NewCounterVec"
            | "NewHistogramVec"
            | "NewGaugeVec"
            | "NewSummaryVec"
    )
}
fn metric_macro(name: &str) -> bool {
    matches!(
        name,
        "counter"
            | "gauge"
            | "histogram"
            | "increment_counter"
            | "increment_gauge"
            | "decrement_gauge"
    )
}
fn module(name: &str) -> bool {
    matches!(
        name,
        "metrics"
            | "prometheus"
            | "prom-client"
            | "prometheus_client"
            | "github.com/prometheus/client_golang/prometheus"
            | "github.com/prometheus/client_golang/prometheus/promauto"
    )
}
fn imported(word: &str) -> Source<'static> {
    if constructor(word) {
        Source::Constructor
    } else if metric_macro(word) {
        Source::Macro
    } else {
        Source::Module
    }
}

pub(super) struct Bindings<'a> {
    pub(super) guard: Option<super::guard::Guard<'a>>,
    pub(super) maps: HashMap<u32, Vec<Source<'a>>>,
    values: HashMap<(Owner, &'a str), Source<'a>>,
}

impl<'a> Bindings<'a> {
    pub(super) fn new(code: &Code<'a>) -> Self {
        let tree = code.file.tree;
        let mut values = HashMap::new();
        for import in &tree.imports {
            let path = import.path.of(&tree.segments);
            let Some(first) = path.first() else { continue };
            let root = code.text(*first).trim_matches(['\'', '"', '\x60']);
            if !module(root) || import.level != 0 {
                continue;
            }
            let last = path.last().map_or(root, |&i| code.text(i));
            let local = import.here.map_or_else(
                || {
                    last.rsplit('/')
                        .next()
                        .unwrap_or(last)
                        .trim_matches(['\'', '"', '\x60'])
                },
                |i| code.text(i),
            );
            if import.names.of(&tree.import_names).is_empty() {
                values.insert((None, local), imported(last));
            }
            for item in import.names.of(&tree.import_names) {
                let original = code.text(item.name);
                let default = if code.kind(item.name) == TokenKind::Text {
                    local
                } else {
                    original
                };
                let here = item.here.map_or(default, |i| code.text(i));
                values.insert((None, here), imported(original));
            }
        }
        Self {
            values,
            maps: HashMap::new(),
            guard: None,
        }
    }

    pub(super) fn get(&self, owner: Owner, name: &str) -> Option<Source<'a>> {
        self.values
            .get(&(owner, name))
            .or_else(|| self.values.get(&(None, name)))
            .copied()
    }

    pub(super) fn parameters(&mut self, code: &Code<'a>, id: u32, f: &FunctionMark) {
        for p in f.parameters.of(&code.file.tree.parameters) {
            let Some(key) = p.name else { continue };
            let name = code.text(key);
            let mut source = Source::Count(OPEN);
            if let Some(span) = p.written {
                let start = span.first + u32::from(matches!(code.text(span.first), "&" | "*"));
                let ty = code.text(start);
                if self.get(None, ty) == Some(Source::Constructor)
                    || (self.get(None, ty) == Some(Source::Module)
                        && constructor(code.text(start + 2)))
                {
                    source = Source::Instrument;
                } else if matches!(ty, "bool" | "boolean") {
                    source = Source::Count(2);
                } else if !matches!(
                    ty,
                    "str" | "String" | "string" | "int" | "number" | "usize" | "u64" | "u32"
                ) {
                    source = Source::Choice(ty);
                }
            }
            self.values.insert((Some(id), name), source);
        }
    }

    pub(super) fn invalidate(&mut self, code: &Code<'a>, owner: Owner, at: u32) {
        let key = code.text(at);
        let end = match code.text(at + 1) {
            "[" => code.close(at + 1),
            "." => at + 2,
            _ => return,
        };
        if (code.text(end + 1) == "=" || code.text(end + 1) == "(")
            && matches!(self.get(owner, key), Some(Source::Map(_)))
        {
            self.values.insert((owner, key), Source::Count(OPEN));
        }
    }

    pub(super) fn assign(&mut self, code: &Code<'a>, owner: Owner, at: u32) {
        let key = code.text(at - 1);
        let first = at + 1 + u32::from(code.text(at + 1) == "new");
        let source = self.get(owner, code.text(first));
        let next = code.text(first + 1);
        let make = source == Some(Source::Constructor) && next == "("
            || source == Some(Source::Module)
                && matches!(next, "." | "::")
                && constructor(code.text(first + 2));
        let map = if matches!(code.text(first), "{" | "[") {
            Some(first)
        } else if next == "." && code.text(first + 2) == "Labels" && code.text(first + 3) == "{" {
            Some(first + 3)
        } else {
            super::labels::entries(code, first)
        };
        let value = if make {
            Source::Instrument
        } else if let Some(start) = map {
            let group = super::labels::contents(code, self, owner, start + 1, code.close(start));
            self.maps.insert(start, group);
            Source::Map(start)
        } else if matches!(code.text(first), "format" | "string") {
            let open = first + 1 + u32::from(next == "!");
            let (start, end) = super::labels::source(code, first, code.close(open));
            self.domain(code, owner, start, end)
        } else if matches!(next, "." | "::") {
            self.domain(code, owner, first, first + 2)
        } else if matches!(code.kind(first + 1), TokenKind::LineEnd | TokenKind::End)
            || matches!(next, ";" | "," | "}")
        {
            self.domain(code, owner, first, first)
        } else {
            Source::Count(OPEN)
        };
        self.values.insert((owner, key), value);
    }

    pub(super) fn call(&self, code: &Code<'a>, owner: Owner, at: u32) -> Option<(Form, u32)> {
        let method = code.text(at);
        let behind = at >= 2 && matches!(code.text(at - 1), "." | "::");
        if code.text(at + 1) == "!" && code.file.language == SourceLanguage::Rust {
            let qualified = behind
                && metric_macro(method)
                && (code.text(at - 2) == "metrics"
                    || self.get(owner, code.text(at - 2)) == Some(Source::Module));
            return (qualified || self.get(owner, method) == Some(Source::Macro))
                .then_some((Form::Macro, at + 2));
        }
        if !behind
            || code.text(at + 1) != "("
            || self.get(owner, code.text(at - 2)) != Some(Source::Instrument)
        {
            return None;
        }
        let form = match method {
            "inc" | "dec" | "set" | "observe" | "startTimer"
                if matches!(
                    code.file.language,
                    SourceLanguage::TypeScript
                        | SourceLanguage::Script
                        | SourceLanguage::JavaScript
                ) && (matches!(self.get(owner, code.text(at + 2)), Some(Source::Map(_)))
                    || code.text(at + 3) == ","
                    || (code.text(at + 2) == "Object" && code.text(at + 4) == "fromEntries")) =>
            {
                Form::Object
            }
            "inc" | "Inc" | "dec" | "Dec" | "set" | "Set" | "Observe" | "observe" | "Add"
                if code.text(at + 2) != "{" =>
            {
                Form::Unlabeled
            }
            "labels" | "WithLabelValues" => Form::List,
            "With" => Form::Object,
            "with_label_values" => Form::Slice,
            "inc" | "dec" | "set" | "observe" | "startTimer" if code.text(at + 2) == "{" => {
                Form::Object
            }
            _ => return None,
        };
        Some((form, at + 1))
    }

    pub(super) fn domain(
        &self,
        code: &Code<'a>,
        owner: Owner,
        first: u32,
        last: u32,
    ) -> Source<'a> {
        let root = code.text(first);
        let source = self.get(owner, root);
        if first == last
            && (matches!(code.kind(first), TokenKind::Text | TokenKind::Number)
                || matches!(root, "true" | "false" | "True" | "False" | "None" | "null"))
        {
            return Source::Count(1);
        }
        if first + 2 <= last && code.text(first + 1) == "." {
            let member = code.text(first + 2);
            if code.kind(first) == TokenKind::Text && matches!(member, "to_owned" | "to_string") {
                return Source::Count(1);
            }
            if let Some(size) = self.guard.as_ref().and_then(|g| g.limit(code, first)) {
                return Source::Count(METHOD - size);
            }
            if matches!(member, "to_string" | "as_str" | "value" | "name" | "String") {
                return source.unwrap_or(Source::Count(OPEN));
            }
            if matches!(
                member,
                "id" | "ID"
                    | "Id"
                    | "uuid"
                    | "UUID"
                    | "user_id"
                    | "UserID"
                    | "path"
                    | "Path"
                    | "originalUrl"
                    | "url"
                    | "query"
                    | "ip"
                    | "URL"
            ) {
                return Source::Count(UNBOUNDED);
            }
            if matches!(member, "method" | "Method") && matches!(root, "req" | "request" | "r") {
                return Source::Count(METHOD);
            }
            return Source::Count(OPEN);
        }
        if first != last {
            return Source::Count(OPEN);
        }
        if let Some(found) = source
            && found != Source::Count(OPEN)
        {
            return found;
        }
        let id = root.strip_suffix("Id").or_else(|| root.strip_suffix("ID"));
        if root.ends_with("_id")
            || id.is_some_and(|stem| stem.ends_with(|c: char| c.is_ascii_lowercase()))
            || matches!(root, "uuid" | "raw_path" | "rawPath")
        {
            return Source::Count(UNBOUNDED);
        }
        Source::Count(OPEN)
    }
}
