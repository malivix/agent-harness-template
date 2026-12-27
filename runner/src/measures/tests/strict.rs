//! How much a check asks for, by its words. So a check that only changed is told from a weaker one.

use crate::engine::facts::SourceLanguage;

/// From nothing to all. What nobody knows stands last: it can be as strict as any other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Strict {
    /// It holds for every value: `assert!(true)`.
    Nothing,
    /// The test has to panic somewhere. A test that no longer does has to end well instead.
    Panic,
    /// There is a value, or no error.
    Guard,
    /// Many values pass: `x > 0`, `x != 3`, `a or b`.
    Truth,
    /// A part of the value, its type or the kind of an error.
    Part,
    /// One value.
    Exact,
    /// A form or a helper that is not known.
    Open,
}

const ALL: [Strict; 7] = [
    Strict::Nothing,
    Strict::Panic,
    Strict::Guard,
    Strict::Truth,
    Strict::Part,
    Strict::Exact,
    Strict::Open,
];

/// The lowest bits of the key of a check hold how strict it is.
const MASK: i64 = 7;

impl Strict {
    /// The key of a check whose text has the hash `hash`.
    pub(super) fn key(self, hash: i64) -> i64 {
        let place = ALL.iter().position(|own| *own == self);
        hash & !MASK | place.and_then(|at| i64::try_from(at).ok()).unwrap_or(0)
    }

    pub(super) fn of_key(key: i64) -> Self {
        let at = usize::try_from(key & MASK).unwrap_or(0);
        ALL.get(at).copied().unwrap_or(Self::Open)
    }

    /// True when this new check asks for no less than `old`, as far as anybody can say.
    pub(super) fn covers(self, old: Self) -> bool {
        self > Self::Panic && (self >= old || old == Self::Open)
    }
}

/// How strict the check `text` is, in the form of [`reader`](super::reader).
pub(super) fn of(text: &str, language: SourceLanguage) -> Strict {
    let (name, rest) = split_name(text);
    match language {
        SourceLanguage::Rust => rust(name, rest),
        SourceLanguage::Python => python(text, name, rest),
        SourceLanguage::Go => go(text),
        SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
            script(name, rest)
        }
    }
}

/// The first name of a text and what follows it.
fn split_name(text: &str) -> (&str, &str) {
    let end = text.find(|sign: char| !sign.is_alphanumeric() && sign != '_');
    text.split_at(end.unwrap_or(text.len()))
}

/// What stands in the brackets at the start of `text`, and what follows them.
fn bracket(text: &str) -> Option<(&str, &str)> {
    let inner = text.strip_prefix('(')?;
    let end = Outside::new(inner)
        .find(|(_, rest)| rest.starts_with(')'))?
        .0;
    Some((&inner[..end], &inner[end + 1..]))
}

/// The arguments of a call.
fn arguments(inner: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut start = 0;
    for (at, rest) in Outside::new(inner) {
        if rest.starts_with(',') {
            found.push(&inner[start..at]);
            start = at + 1;
        }
    }
    found.push(&inner[start..]);
    found
}

/// The places of a text outside of brackets and quotes, each with the text from there on. A bracket
/// that closes the text around it is outside too.
struct Outside<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Outside<'a> {
    fn new(text: &'a str) -> Self {
        Self { text, at: 0 }
    }
}

impl<'a> Iterator for Outside<'a> {
    type Item = (usize, &'a str);

    fn next(&mut self) -> Option<Self::Item> {
        let (start, rest) = (self.at, &self.text[self.at..]);
        let mut depth = 0_u32;
        let mut quote = None;
        let mut signs = rest.char_indices().peekable();
        while let Some((_, sign)) = signs.next() {
            match quote {
                Some(own) if sign == own => quote = None,
                Some(_) if sign == '\\' => _ = signs.next(),
                None if matches!(sign, '"' | '`') => quote = Some(sign),
                None if matches!(sign, '(' | '[' | '{') => depth += 1,
                None if matches!(sign, ')' | ']' | '}') => depth = depth.saturating_sub(1),
                Some(_) | None => {}
            }
            if depth == 0 && quote.is_none() {
                break;
            }
        }
        self.at = signs.peek().map_or(self.text.len(), |(at, _)| start + at);
        (!rest.is_empty()).then_some((start, rest))
    }
}

/// The place of the first of `signs` outside of brackets, with its length. One that starts with a space
/// is a word and ends where a longer one would go on: `x in(1,2)`.
fn sign_of(text: &str, signs: &[&str]) -> Option<(usize, usize)> {
    Outside::new(text).find_map(|(at, rest)| {
        let is_here = |sign: &&&str| {
            let after = rest.strip_prefix(**sign);
            let is_longer = |own: &str| {
                sign.starts_with(' ')
                    && own.starts_with(|next: char| next.is_alphanumeric() || next == '_')
            };
            after.is_some_and(|own| !is_longer(own))
        };
        let sign = signs.iter().find(is_here)?;
        Some((at, sign.len()))
    })
}

fn rust(name: &str, rest: &str) -> Strict {
    if name.is_empty() {
        // `#[should_panic]`
        return Strict::Panic;
    }
    let inner = rest.strip_prefix('!').and_then(bracket);
    match (name.trim_start_matches("debug_"), inner) {
        ("assert", Some((inner, _))) => truth(inner),
        ("assert_eq", Some((inner, _))) => equal(&arguments(inner)),
        ("assert_eq", None) => Strict::Exact,
        ("assert_ne", _) => Strict::Truth,
        _ => Strict::Open,
    }
}

fn python(text: &str, name: &str, rest: &str) -> Strict {
    if let Some(asked) = text.strip_prefix("assert ") {
        return truth(asked);
    }
    let inner = bracket(rest).map_or("", |(inner, _)| inner);
    let first = arguments(inner).first().copied().unwrap_or_default();
    match name {
        "raises" | "warns" | "assertRaises" | "assertWarns" => {
            // Each error is one of these.
            let is_wide = matches!(first, "Exception" | "BaseException" | "Warning");
            if is_wide { Strict::Truth } else { Strict::Part }
        }
        "assertTrue" => truth(first),
        "assertFalse"
        | "assertNotEqual"
        | "assertNotEquals"
        | "assertIsNot"
        | "assertNotIn"
        | "assertGreater"
        | "assertGreaterEqual"
        | "assertLess"
        | "assertLessEqual"
        | "assertNotIsInstance" => Strict::Truth,
        "assertIsNotNone" => Strict::Guard,
        "assertIn" | "assertIsInstance" | "assertRegex" | "assertAlmostEqual" => Strict::Part,
        "assertIsNone" => Strict::Exact,
        "assertIs" | "assertCountEqual" => equal(&arguments(inner)),
        _ if name.ends_with("Equal") => equal(&arguments(inner)),
        _ => Strict::Open,
    }
}

fn go(text: &str) -> Strict {
    if let Some(asked) = text.strip_prefix("if ") {
        // `got := f(); got != want`
        let asked = asked.rsplit(';').next().unwrap_or(asked);
        return failing(asked);
    }
    let before = text.split('(').rev().skip(1);
    let mut names = before.map(|part| part.rsplit(['.', ')']).next().unwrap_or(part));
    let known = names.find_map(|name| {
        Some(match name.trim_end_matches('f') {
            "NoError" | "NotNil" | "NotEmpty" | "NotZero" | "NotPanics" => Strict::Guard,
            "True" => holds(text),
            "NotEqual" => {
                let mut asked = go_arguments(text, name).into_iter().take(2);
                // `NotEmpty` and `NotNil` in other words.
                let is_there = asked.any(is_go_none);
                if is_there {
                    Strict::Guard
                } else {
                    Strict::Truth
                }
            }
            "False" | "NotContains" | "Greater" | "GreaterOrEqual" | "Less" | "LessOrEqual" => {
                Strict::Truth
            }
            "Contains" | "Subset" | "Regexp" | "IsType" | "Len" | "Error" | "ErrorIs"
            | "ErrorAs" | "ErrorContains" | "InDelta" | "WithinDuration" | "Panics" => Strict::Part,
            "Equal" | "EqualValues" | "Exactly" | "ElementsMatch" | "JSONEq" => {
                equal(&go_arguments(text, name))
            }
            "EqualError" | "Nil" | "Empty" | "Zero" => Strict::Exact,
            _ => return None,
        })
    });
    known.unwrap_or(Strict::Open)
}

/// What `require.True(t, x > 0)` asks for.
fn holds(text: &str) -> Strict {
    let asked = go_arguments(text, "True");
    asked.first().map_or(Strict::Open, |asked| truth(asked))
}

/// What the check `name` compares. The test itself, which can stand first, is left out.
fn go_arguments<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    let inner = text.split_once(name).map_or("", |(_, rest)| rest);
    let inner = bracket(inner.trim_start_matches('f')).map_or("", |(inner, _)| inner);
    let mut all = arguments(inner);
    let from = usize::from(all[0] == "t");
    all.split_off(from)
}

fn is_go_none(text: &str) -> bool {
    matches!(text, "nil" | "\"\"" | "0")
}

/// What a check asks for that compares the first two of `all`.
fn equal(all: &[&str]) -> Strict {
    let is_same = all.get(1).is_some_and(|other| is_same(all[0], other));
    if is_same {
        Strict::Nothing
    } else {
        Strict::Exact
    }
}

/// True for `1` and `1`, which are equal whatever is tested. A second call can give another answer.
fn is_same(one: &str, other: &str) -> bool {
    let one = one.trim();
    !one.is_empty() && one == other.trim() && !one.contains('(')
}

/// What a test in Go asks for that fails when `asked` holds.
fn failing(asked: &str) -> Strict {
    if let Some((at, length)) = sign_of(asked, &["||"]) {
        return failing(&asked[..at]).max(failing(&asked[at + length..]));
    }
    if sign_of(asked, &["&&"]).is_some() {
        return Strict::Truth;
    }
    if asked == "false" {
        return Strict::Nothing;
    }
    if let Some((at, length)) = sign_of(asked, &["!=", "=="]) {
        let (left, right) = (&asked[..at], &asked[at + length..]);
        let is_error = left.to_lowercase().contains("err");
        return match (&asked[at..at + length], is_go_none(right)) {
            ("!=", true) if is_error && right == "nil" => Strict::Guard,
            ("!=", _) if is_same(left, right) => Strict::Nothing,
            ("!=", _) => Strict::Exact,
            (_, true) if is_error => Strict::Part,
            (_, true) => Strict::Guard,
            _ => Strict::Truth,
        };
    }
    if sign_of(asked, &["<", ">"]).is_some() {
        return Strict::Truth;
    }
    match asked.strip_prefix('!') {
        Some(own) if own.contains("Equal(") => Strict::Exact,
        Some(own) if own.contains("Contains(") => Strict::Part,
        Some(own) if own.ends_with(')') => Strict::Open,
        _ if asked.ends_with(')') => Strict::Open,
        _ => Strict::Truth,
    }
}

/// What a condition asks for that has to hold.
fn truth(asked: &str) -> Strict {
    let asked = asked.trim();
    if sign_of(asked, &["||", " or", "=>", "|", " if"]).is_some_and(|(at, _)| at > 0) {
        return if asked.starts_with('|') {
            Strict::Open
        } else {
            Strict::Truth
        };
    }
    if let Some((at, length)) = sign_of(asked, &["&&", " and"]) {
        return truth(&asked[..at]).max(truth(&asked[at + length..]));
    }
    if matches!(asked, "true" | "True") {
        return Strict::Nothing;
    }
    let is_none = |text: &str| matches!(text, "None" | "null" | "undefined" | "nil");
    let signs: [(&str, Strict); 10] = [
        ("===", Strict::Exact),
        ("!==", Strict::Truth),
        ("==", Strict::Exact),
        ("!=", Strict::Truth),
        (" is not", Strict::Truth),
        (" is", Strict::Exact),
        (" not in", Strict::Truth),
        (" in", Strict::Part),
        ("<", Strict::Truth),
        (">", Strict::Truth),
    ];
    for (sign, strict) in signs {
        let Some((at, length)) = sign_of(asked, &[sign]) else {
            continue;
        };
        // `Vec::<u8>::new()`, `->`
        if length == 1 && (asked[..at].ends_with(':') || asked[..at].ends_with('-')) {
            return Strict::Open;
        }
        let is_there =
            strict == Strict::Truth && length > 1 && is_none(asked[at + length..].trim());
        if strict == Strict::Exact && is_same(&asked[..at], &asked[at + length..]) {
            return Strict::Nothing;
        }
        return if is_there { Strict::Guard } else { strict };
    }
    let call = asked
        .strip_suffix("()")
        .and_then(|own| own.rsplit(['.', ':']).next());
    if matches!(call, Some("is_some" | "is_ok" | "is_err")) {
        return Strict::Guard;
    }
    let is_call = asked.ends_with([')', '?', ']', '}']) || asked.starts_with("await ");
    let has = |name: &str| asked.contains(name);
    if is_call
        && [".contains(", ".starts_with(", ".startswith("]
            .into_iter()
            .any(has)
    {
        Strict::Part
    } else if is_call {
        Strict::Open
    } else {
        Strict::Truth
    }
}

fn script(name: &str, rest: &str) -> Strict {
    if name != "expect" {
        // `assert.equal(a, b)`, `assert(a)`
        let (method, inner) = rest.strip_prefix('.').map_or(("", rest), split_name);
        let inner = bracket(inner).map_or("", |(inner, _)| inner);
        let first = arguments(inner).first().copied().unwrap_or_default();
        return match method {
            "" | "ok" | "isTrue" | "isOk" => truth(first),
            _ if method.starts_with("not") || method.starts_with("isNot") => Strict::Truth,
            "throws" | "rejects" | "match" | "include" => Strict::Part,
            _ if method.to_lowercase().ends_with("equal") => equal(&arguments(inner)),
            _ => Strict::Open,
        };
    }
    let Some((asked, chain)) = bracket(rest) else {
        return Strict::Open;
    };
    let is_not = chain.starts_with(".not.");
    let matcher = chain.rsplit_once('(').map_or(chain, |_| chain);
    let last = matcher.split('(').next().unwrap_or(matcher);
    let last = last.rsplit('.').next().unwrap_or(last);
    match last {
        "toBeNull" | "toBeUndefined" if is_not => Strict::Guard,
        "toBeDefined" if !is_not => Strict::Guard,
        _ if last.starts_with("toThrow") && !is_not && !throws(asked, chain) => Strict::Nothing,
        _ if is_not => Strict::Truth,
        "toBeTruthy" | "toBeFalsy" => match truth(asked) {
            Strict::Exact | Strict::Part => Strict::Open,
            Strict::Nothing => Strict::Nothing,
            Strict::Panic | Strict::Guard | Strict::Truth | Strict::Open => Strict::Truth,
        },
        "toBeGreaterThan" | "toBeGreaterThanOrEqual" | "toBeLessThan" | "toBeLessThanOrEqual" => {
            Strict::Truth
        }
        "toContain" | "toContainEqual" | "toMatch" | "toMatchObject" | "toBeInstanceOf"
        | "toHaveProperty" | "toHaveLength" | "toBeCloseTo" => Strict::Part,
        "toBe" | "toEqual" | "toStrictEqual" => {
            let wanted = matcher.split_once('(').map_or("", |(_, wanted)| wanted);
            equal(&[asked, wanted.trim_end_matches(')')])
        }
        "toBeNull" | "toBeUndefined" | "toBeNaN" => Strict::Exact,
        _ if last.starts_with("toThrow") => Strict::Part,
        _ if last.ends_with("Snapshot") => Strict::Exact,
        _ => Strict::Open,
    }
}

/// True when `asked` can be a function, which `toThrow` calls. A value is no function: the error of
/// the call itself then passes the check.
fn throws(asked: &str, chain: &str) -> bool {
    let is_waited = chain.starts_with(".rejects") || chain.starts_with(".resolves");
    let is_function = ["=>", "function", ".bind("]
        .iter()
        .any(|own| asked.contains(own));
    is_waited || is_function || !asked.ends_with(')')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_is_as_strict_as_its_words() {
        let of = |language, text: &str| of(text, language);
        for (text, wanted) in [
            ("assert!(x)", Strict::Truth),
            ("assert!(x==3)", Strict::Exact),
            ("assert!(f(a==b)||c)", Strict::Truth),
            ("assert!(x.iter().all(|own|own==3))", Strict::Open),
            ("assert!(Vec::<u8>::new()==x)", Strict::Exact),
            ("assert!(f::<u8>(x))", Strict::Open),
            ("assert!(\"a==b\".contains(x))", Strict::Part),
            ("assert_matches!(x,Some(3))", Strict::Open),
            ("#[should_panic]", Strict::Panic),
        ] {
            assert_eq!(of(SourceLanguage::Rust, text), wanted, "{text}");
        }
        for (text, wanted) in [
            ("assert a==1 and b", Strict::Exact),
            ("assert x not in y", Strict::Truth),
            ("assert x not in(1,2)", Strict::Truth),
            ("assert x in(1,2)", Strict::Part),
            ("assert isinstance(x,A)", Strict::Open),
            ("assert await f(x)", Strict::Open),
            ("assertDictEqual(a,b)", Strict::Exact),
            ("assertTrue(x)", Strict::Truth),
            ("raises(ValueError,match=\"a\")", Strict::Part),
            ("raises(Exception)", Strict::Truth),
        ] {
            assert_eq!(of(SourceLanguage::Python, text), wanted, "{text}");
        }
        for (text, wanted) in [
            ("if got:=f();got!=want", Strict::Exact),
            ("if err!=nil||x!=3", Strict::Exact),
            ("if err!=nil", Strict::Guard),
            ("if err==nil", Strict::Part),
            ("if !reflect.DeepEqual(a,b)", Strict::Exact),
            ("if !ok", Strict::Truth),
            ("s.Require().Equal(2,f(1))", Strict::Exact),
            ("assert.Truef(t,x,\"a\")", Strict::Truth),
            ("s.True(x==3)", Strict::Exact),
            ("b.Assert(err,qt.Not(qt.IsNil))", Strict::Open),
            ("t.Fail", Strict::Open),
        ] {
            assert_eq!(of(SourceLanguage::Go, text), wanted, "{text}");
        }
        for (text, wanted) in [
            ("expect(f(a,\")\")).toBe(1)", Strict::Exact),
            ("expect(x).not.toEqual(1)", Strict::Truth),
            ("expect(own.holds(x))", Strict::Open),
            ("assert.strictEqual(a,b)", Strict::Exact),
            ("assert.ok(a===b)", Strict::Exact),
            ("assert(a)", Strict::Truth),
        ] {
            assert_eq!(of(SourceLanguage::TypeScript, text), wanted, "{text}");
        }
    }

    #[test]
    fn the_key_keeps_how_strict_a_check_is() {
        for strict in ALL {
            for hash in [i64::MIN, -9, 0, 12_345, i64::MAX] {
                assert_eq!(Strict::of_key(strict.key(hash)), strict);
            }
        }
        assert!(Strict::Exact.covers(Strict::Guard) && Strict::Open.covers(Strict::Exact));
        assert!(!Strict::Truth.covers(Strict::Exact) && !Strict::Nothing.covers(Strict::Open));
    }
}
