//! Literal calls to selected response helpers. Never run or import the test.
use super::{
    Example, Reason,
    literal::{Source, Span},
};
use crate::engine::facts::SourceLanguage;

struct Reply {
    method: String,
    url: String,
    status: u16,
    body: Span,
}

impl Source<'_> {
    pub(super) fn example(&self, i: u32, scope: &mut Scope) -> Result<Option<Example>, Reason> {
        if self.language == SourceLanguage::Python {
            scope.advance(self, i);
        }
        let name = self.word(i);
        let fun = self.word(i + 2);
        let dot = self.word(i + 1) == ".";
        let call = match self.language {
            SourceLanguage::Python
                if dot
                    && self.word(i + 3) == "("
                    && ((name == "responses" && fun == "add")
                        || ((matches!(name, "requests_mock" | "respx" | "responses")
                            || scope.bound.contains_key(name))
                            && verb(fun))) =>
            {
                self.python(i)
            }
            SourceLanguage::Go
                if dot
                    && self.word(i + 3) == "("
                    && name == "httpmock"
                    && fun == "RegisterResponder" =>
            {
                self.responder(i)
            }
            SourceLanguage::Go
                if dot && name == "gock" && fun == "New" && self.word(i + 3) == "(" =>
            {
                self.chain(i + 3)
            }
            SourceLanguage::TypeScript | SourceLanguage::Script
                if name == "nock" && self.word(i + 1) == "(" =>
            {
                self.chain(i + 1)
            }
            SourceLanguage::TypeScript | SourceLanguage::Script
                if dot
                    && matches!(name, "http" | "rest")
                    && verb(fun)
                    && self.word(i + 3) == "(" =>
            {
                self.msw(i)
            }
            SourceLanguage::TypeScript
            | SourceLanguage::Script
            | SourceLanguage::JavaScript
            | SourceLanguage::Go
            | SourceLanguage::Python
            | SourceLanguage::Rust => return Ok(None),
        };
        let r = call.ok_or(Reason::UnknownForm)?;
        if !verb(&r.method) || !(100..600).contains(&r.status) {
            return Err(Reason::UnknownForm);
        }
        let body = self.value(r.body, 0)?;
        Ok(Some(Example {
            method: r.method.to_ascii_uppercase(),
            url: r.url,
            status: r.status,
            body,
            line: self.tokens.line_of(self.tokens.start[i as usize]),
        }))
    }
    fn method(&self, r: &Span) -> Option<String> {
        self.string(r).or_else(|| {
            if r.start + 3 != r.end || self.word(r.start + 1) != "." {
                return None;
            }
            let key = self.word(r.start + 2);
            Some(key.strip_prefix("Method").unwrap_or(key).into())
        })
    }
    fn status(&self, r: &Span) -> Option<u16> {
        if r.end == r.start + 1 {
            return self.word(r.start).parse().ok();
        }
        if r.end != r.start + 3 || self.word(r.start) != "http" || self.word(r.start + 1) != "." {
            return None;
        }
        match self.word(r.start + 2) {
            "StatusOK" => Some(200),
            "StatusCreated" => Some(201),
            "StatusAccepted" => Some(202),
            "StatusBadRequest" => Some(400),
            "StatusNotFound" => Some(404),
            "StatusInternalServerError" => Some(500),
            _ => None,
        }
    }
    fn kw(&self, args: &[Span], key: &str) -> Option<Span> {
        args.iter()
            .find(|r| self.word(r.start) == key && self.word(r.start + 1) == "=")
            .map(|r| r.start + 2..r.end)
    }
    fn python(&self, i: u32) -> Option<Reply> {
        let args = self.args(i + 3)?;
        if args
            .iter()
            .any(|r| matches!(self.word(r.start), "*" | "**"))
        {
            return None;
        }
        let fun = self.word(i + 2);
        let method = if fun == "add" {
            self.method(&self.kw(&args, "method").or_else(|| args.first().cloned())?)?
        } else {
            fun.into()
        };
        let url = self.string(
            &self
                .kw(&args, "url")
                .or_else(|| args.get(usize::from(fun == "add")).cloned())?,
        )?;
        let (body, status) = if self.word(i) == "respx" {
            let end = self.close(i + 3)?;
            if self.word(end + 1) != "." || self.word(end + 2) != "mock" {
                return None;
            }
            let ret = self.kw(&self.args(end + 3)?, "return_value")?;
            let open = ret.start
                + if self.word(ret.start) == "Response" {
                    1
                } else {
                    3
                };
            if self.word(open - 1) != "Response" || self.close(open)? + 1 != ret.end {
                return None;
            }
            let a = self.args(open)?;
            (
                self.kw(&a, "json")?,
                self.kw(&a, "status_code").or_else(|| a.first().cloned()),
            )
        } else {
            (
                self.kw(&args, "json")?,
                self.kw(&args, "status")
                    .or_else(|| self.kw(&args, "status_code")),
            )
        };
        Some(Reply {
            method,
            url,
            status: match status {
                None => 200,
                Some(s) => self.status(&s)?,
            },
            body,
        })
    }
    fn chain(&self, open: u32) -> Option<Reply> {
        let root = self.string(self.args(open)?.first()?)?;
        let start = self.close(open)? + 1;
        let method = self.word(start + 1).to_owned();
        if self.word(start) != "." || !verb(&method) {
            return None;
        }
        let path = self.string(self.args(start + 2)?.first()?)?;
        let url = format!("{}{}", root.trim_end_matches('/'), path);
        let reply = self.close(start + 2)? + 1;
        if self.word(reply) != "." || !matches!(self.word(reply + 1), "reply" | "Reply") {
            return None;
        }
        let args = self.args(reply + 2)?;
        let status = self.status(args.first()?)?;
        let body = if self.word(reply + 1) == "reply" {
            if args.len() != 2 {
                return None;
            }
            args.get(1)?.clone()
        } else {
            let next = self.close(reply + 2)? + 1;
            if self.word(next) != "." || self.word(next + 1) != "JSON" {
                return None;
            }
            self.args(next + 2)?.first()?.clone()
        };
        Some(Reply {
            method,
            url,
            status,
            body,
        })
    }
    fn responder(&self, i: u32) -> Option<Reply> {
        let args = self.args(i + 3)?;
        let method = self.method(args.first()?)?;
        let url = self.string(args.get(1)?)?;
        let body = args.get(2)?;
        let at = body.start;
        if self.word(at) != "httpmock"
            || self.word(at + 1) != "."
            || !matches!(
                self.word(at + 2),
                "NewJsonResponderOrPanic" | "NewJsonResponder"
            )
            || self.close(at + 3)? + 1 != body.end
        {
            return None;
        }
        let reply = self.args(at + 3)?;
        Some(Reply {
            method,
            url,
            status: self.status(reply.first()?)?,
            body: reply.get(1)?.clone(),
        })
    }
    fn msw(&self, call: u32) -> Option<Reply> {
        let args = self.args(call + 3)?;
        let method = self.word(call + 2).into();
        let url = self.string(args.first()?)?;
        let callback = args.get(1)?;
        let mut start = callback.start;
        if self.word(start) == "async" {
            start += 1;
        }
        let arrow = self.close(start).unwrap_or(start) + 1;
        if self.word(arrow) != "=>" {
            return None;
        }
        let mut at = arrow + 1;
        let mut end = callback.end;
        if self.word(at) == "{" && self.close(at)? + 1 == end && self.word(at + 1) == "return" {
            at += 2;
            end -= 1;
            if self.word(end - 1) == ";" {
                end -= 1;
            }
        }
        let mut status = 200;
        let mut body = None;
        if self.word(at) == "HttpResponse"
            && self.word(at + 1) == "."
            && self.word(at + 2) == "json"
            && self.close(at + 3)? + 1 == end
        {
            let parts = self.args(at + 3)?;
            body = Some(parts.first()?.clone());
            if parts.len() > 2 {
                return None;
            }
            if let Some(options) = parts.get(1) {
                status = self.status(&self.object(options, "status")?)?;
            }
        } else if self.word(at) == "res" && self.close(at + 1)? + 1 == end {
            let mut explicit = false;
            for r in self.args(at + 1)? {
                let i = r.start;
                if self.word(i) != "ctx"
                    || self.word(i + 1) != "."
                    || self.close(i + 3)? + 1 != r.end
                {
                    return None;
                }
                let parts = self.args(i + 3)?;
                let [value] = parts.as_slice() else {
                    return None;
                };
                match self.word(i + 2) {
                    "json" if body.is_none() => body = Some(value.clone()),
                    "status" if !explicit => {
                        status = self.status(value)?;
                        explicit = true;
                    }
                    _ => return None,
                }
            }
        }
        Some(Reply {
            method,
            url,
            status,
            body: body?,
        })
    }
}
fn verb(word: &str) -> bool {
    matches!(
        word.to_ascii_uppercase().as_str(),
        "GET" | "PUT" | "POST" | "PATCH" | "DELETE" | "HEAD" | "OPTIONS" | "TRACE"
    )
}

/// A `requests_mock` receiver is known only in its with block.
#[derive(Default)]
pub(super) struct Scope {
    stack: Vec<Option<String>>,
    bound: std::collections::BTreeMap<String, usize>,
}
impl Scope {
    fn advance(&mut self, src: &Source<'_>, at: u32) {
        use crate::engine::facts::TokenKind;
        let kind = src.tokens.kind[at as usize];
        if kind == TokenKind::Indent {
            let alias = at.checked_sub(10).and_then(|start| {
                let words = ["with", "requests_mock", ".", "Mocker", "(", ")", "as"];
                if !words
                    .iter()
                    .zip(start..)
                    .all(|(&word, i)| src.word(i) == word)
                    || src.word(start + 8) != ":"
                {
                    return None;
                }
                let name = src.word(start + 7).to_owned();
                *self.bound.entry(name.clone()).or_default() += 1;
                Some(name)
            });
            self.stack.push(alias);
        } else if kind == TokenKind::Dedent
            && let Some(Some(name)) = self.stack.pop()
            && let Some(n) = self.bound.get_mut(&name)
        {
            *n -= 1;
            if *n == 0 {
                self.bound.remove(&name);
            }
        }
    }
}
