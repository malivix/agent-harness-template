//! Reads Protocol Buffers. A name has its package before it, and a type stands as written.

use super::super::{ContractField, ContractOperation, ContractType};
use super::idl::{Idl, Word, Words};
use crate::engine::answer::Reason;
use crate::engine::{Limits, Work};

type Rows = (Vec<ContractOperation>, Vec<ContractType>);
type Reserved = std::collections::BTreeMap<String, Vec<(u32, u32)>>;

pub(super) fn read(text: &str, work: &Work) -> Result<Rows, Reason> {
    Ok(parse(text, work, None)?.rows)
}

/// Only an explicit proto3 declaration establishes open enum behavior.
pub(crate) fn proto3(text: &str) -> Result<bool, Reason> {
    let mut words = Words::new(text, Idl::Protobuf)?;
    Ok(words.eat("syntax")
        && words.eat("=")
        && matches!(words.next().text, "\"proto3\"" | "'proto3'")
        && words.eat(";"))
}

pub(crate) fn reservations(text: &str, work: &Work) -> Result<Reserved, Reason> {
    parse(text, work, Some(Reserved::new()))?
        .reserved
        .ok_or(Reason::UnknownForm)
}

fn parse<'a>(
    text: &'a str,
    work: &'a Work,
    reserved: Option<Reserved>,
) -> Result<Reader<'a>, Reason> {
    let mut reader = Reader {
        reserved,
        words: Words::new(text, Idl::Protobuf)?,
        work,
        rows: Rows::default(),
    };
    let mut package = String::new();
    while !reader.words.is_end() {
        match reader.words.peek().text {
            "package" => {
                reader.words.next();
                package = reader.path()?;
                package.push('.');
                reader.words.expect(";")?;
            }
            "syntax" | "edition" | "import" | "option" => reader.words.statement()?,
            _ => reader.definition(&package, 0)?,
        }
    }
    Ok(reader)
}

#[derive(Debug)]
struct Reader<'a> {
    reserved: Option<Reserved>,
    words: Words<'a>,
    work: &'a Work,
    rows: Rows,
}

impl Reader<'_> {
    fn definition(&mut self, scope: &str, depth: u32) -> Result<(), Reason> {
        self.pass_visibility();
        let word = self.words.next();
        match word.text {
            "message" => {
                let name = self.words.name()?;
                self.message(scope, name, depth)
            }
            "enum" => self.values(scope),
            "extend" => {
                let name = format!("extend {}", self.path()?);
                self.words.expect("{")?;
                self.fields(name, word.line, scope, depth)
            }
            "service" => self.service(scope),
            ";" => Ok(()),
            _ => Err(Reason::UnknownForm),
        }
    }

    /// Moves over `local` or `export` before a message or an enum. Before a name each is a type.
    fn pass_visibility(&mut self) {
        let is_mark = matches!(self.words.peek().text, "export" | "local");
        let is_kind = matches!(self.words.peek_at(1).text, "enum" | "message");
        if is_mark && is_kind && self.words.peek_at(2).text != "=" {
            self.words.next();
        }
    }

    fn message(&mut self, scope: &str, name: Word<'_>, depth: u32) -> Result<(), Reason> {
        let full = format!("{scope}{}", name.text);
        // Names grow with the depth.
        self.work.draw(full.len() as u64)?;
        self.words.expect("{")?;
        let inside = format!("{full}.");
        self.fields(full, name.line, &inside, depth + 1)
    }

    /// Reads what stands in a message, behind its `{`. `scope` is before the names in it.
    fn fields(&mut self, name: String, line: u32, scope: &str, depth: u32) -> Result<(), Reason> {
        if depth > Limits::DEPTH {
            return Err(Reason::TooDeep);
        }
        let mut fields = Vec::new();
        let mut choice = String::new();
        loop {
            self.pass_visibility();
            match self.words.peek().text {
                "}" => {
                    self.words.next();
                    if choice.is_empty() {
                        break;
                    }
                    choice.clear();
                }
                "message" | "enum" | "extend" => self.definition(scope, depth)?,
                "reserved" if self.reserved.is_some() => self.keep_numbers(&name)?,
                "option" | "extensions" | "reserved" => self.words.statement()?,
                "oneof" if choice.is_empty() => {
                    self.words.next();
                    choice = format!("oneof {} ", self.words.name()?.text);
                    self.words.expect("{")?;
                }
                ";" => {
                    self.words.next();
                }
                _ => {
                    let field = self.field(&choice, scope, depth)?;
                    fields.push(field);
                }
            }
        }
        self.rows.1.push(ContractType {
            name,
            fields,
            line,
            requires_object: false,
        });
        Ok(())
    }

    fn keep_numbers(&mut self, owner: &str) -> Result<(), Reason> {
        self.words.expect("reserved")?;
        if self.words.peek().text.starts_with(['\'', '"']) {
            return self.words.statement();
        }
        self.work.draw(owner.len() as u64)?;
        let all = self.reserved.as_mut().ok_or(Reason::UnknownForm)?;
        let ranges = all.entry(owner.to_owned()).or_default();
        loop {
            let first = number(self.words.next().text).ok_or(Reason::UnknownForm)?;
            let last = if self.words.eat("to") {
                if self.words.eat("max") {
                    536_870_911
                } else {
                    number(self.words.next().text).ok_or(Reason::UnknownForm)?
                }
            } else {
                first
            };
            if first == 0 || first > last || last > 536_870_911 {
                return Err(Reason::UnknownForm);
            }
            ranges.push((first, last));
            if self.words.eat(";") {
                return Ok(());
            }
            self.words.expect(",")?;
        }
    }

    fn field(&mut self, choice: &str, scope: &str, depth: u32) -> Result<ContractField, Reason> {
        let first = self.words.peek().text;
        let has_label = matches!(first, "optional" | "repeated" | "required");
        // Each field repeats the name of its choice.
        self.work.draw(choice.len() as u64)?;
        let mut written = choice.to_owned();
        if has_label {
            self.words.next();
            written.push_str(first);
            written.push(' ');
        }
        let is_group = self.words.peek().text == "group" && self.words.peek_at(2).text == "=";
        let is_map = self.words.peek().text == "map" && self.words.peek_at(1).text == "<";
        if is_map {
            self.words.next();
            self.words.next();
            let key = self.path()?;
            self.words.expect(",")?;
            let value = self.path()?;
            for part in ["map<", &key, ",", &value, ">"] {
                written.push_str(part);
            }
            self.words.expect(">")?;
        } else {
            written.push_str(&self.path()?);
        }
        let name = self.words.name()?;
        self.words.expect("=")?;
        let number = number(self.words.next().text).ok_or(Reason::UnknownForm)?;
        self.options()?;
        let mut field = ContractField {
            name: name.text.to_owned(),
            written,
            is_needed: first == "required",
            number: Some(number),
            line: name.line,
        };
        if is_group {
            field.written.push(' ');
            field.written.push_str(name.text);
            field.name.make_ascii_lowercase();
            self.message(scope, name, depth)?;
        } else {
            self.words.expect(";")?;
        }
        Ok(field)
    }

    fn values(&mut self, scope: &str) -> Result<(), Reason> {
        let name = self.words.name()?;
        self.words.expect("{")?;
        let mut fields = Vec::new();
        while !self.words.eat("}") {
            let is_statement = matches!(self.words.peek().text, "option" | "reserved")
                && self.words.peek_at(1).text != "=";
            if is_statement {
                self.words.statement()?;
                continue;
            }
            if self.words.eat(";") {
                continue;
            }
            let value = self.words.name()?;
            self.words.expect("=")?;
            let sign = if self.words.eat("-") { "-" } else { "" };
            let written = self.words.next().text;
            let amount = number(written).ok_or(Reason::UnknownForm)?;
            self.options()?;
            self.words.expect(";")?;
            fields.push(ContractField {
                name: value.text.to_owned(),
                written: format!("{sign}{written}"),
                is_needed: false,
                number: sign.is_empty().then_some(amount),
                line: value.line,
            });
        }
        self.work.draw(scope.len() as u64)?;
        self.rows.1.push(ContractType {
            requires_object: false,
            name: format!("{scope}{}", name.text),
            fields,
            line: name.line,
        });
        Ok(())
    }

    fn service(&mut self, scope: &str) -> Result<(), Reason> {
        let service = self.words.name()?.text;
        self.words.expect("{")?;
        while !self.words.eat("}") {
            match self.words.next().text {
                "option" => self.words.statement()?,
                ";" => {}
                "rpc" => {
                    let name = self.words.name()?;
                    let input = self.message_type()?;
                    self.words.expect("returns")?;
                    let output = self.message_type()?;
                    if self.words.group()?.is_empty() {
                        self.words.expect(";")?;
                    }
                    // Each call repeats the names around it.
                    self.work.draw((scope.len() + service.len()) as u64)?;
                    self.rows.0.push(ContractOperation {
                        name: format!("{scope}{service}.{}", name.text),
                        input: vec![ContractField {
                            name: "request".to_owned(),
                            written: input,
                            is_needed: true,
                            number: None,
                            line: name.line,
                        }],
                        outputs: vec![("response".to_owned(), Some(output))],
                        line: name.line,
                    });
                }
                _ => return Err(Reason::UnknownForm),
            }
        }
        Ok(())
    }

    /// `(stream shop.Order)`.
    fn message_type(&mut self) -> Result<String, Reason> {
        self.words.expect("(")?;
        let before = if self.words.eat("stream") {
            "stream "
        } else {
            ""
        };
        let name = self.path()?;
        self.words.expect(")")?;
        Ok(format!("{before}{name}"))
    }

    /// A name with dots.
    fn path(&mut self) -> Result<String, Reason> {
        let mut path = String::new();
        if self.words.eat(".") {
            path.push('.');
        }
        path.push_str(self.words.name()?.text);
        while self.words.eat(".") {
            path.push('.');
            path.push_str(self.words.name()?.text);
        }
        Ok(path)
    }

    /// Moves over `[...]`. An edition can make a field needed there.
    fn options(&mut self) -> Result<(), Reason> {
        if self.words.peek().text != "[" {
            return Ok(());
        }
        let options = self.words.group()?;
        let is_needed = options.iter().any(|word| word.text == "LEGACY_REQUIRED");
        (!is_needed).then_some(()).ok_or(Reason::UnknownForm)
    }
}

fn number(text: &str) -> Option<u32> {
    let hex = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"));
    match (hex, text.strip_prefix('0')) {
        (Some(digits), _) => u32::from_str_radix(digits, 16).ok(),
        (None, Some(digits)) if !digits.is_empty() => u32::from_str_radix(digits, 8).ok(),
        _ => text.parse().ok(),
    }
}
