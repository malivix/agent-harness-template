//! Reads types of `GraphQL`. Each field of `Query`, `Mutation` and `Subscription` is an operation, and
//! so is each other field that takes something. A row of `extend` stands beside that of its type.

use std::collections::HashSet;

use super::super::{ContractField, ContractOperation, ContractType};
use super::idl::{Idl, Words};
use crate::engine::Work;
use crate::engine::answer::Reason;

type Rows = (Vec<ContractOperation>, Vec<ContractType>);

pub(super) fn read(text: &str, work: &Work) -> Result<Rows, Reason> {
    let reader = parse(text, work, None)?;
    let mut named: HashSet<&str> = reader.roots.iter().map(String::as_str).collect();
    if named.is_empty() {
        named.extend(["Query", "Mutation", "Subscription"]);
    }
    let is_operation = |(owner, operation): &(String, ContractOperation)| {
        !operation.input.is_empty() || named.contains(owner.as_str())
    };
    let operations = reader.operations.into_iter().filter(is_operation);
    let operations = operations.map(|(_, operation)| operation).collect();
    Ok((operations, reader.types))
}

#[derive(Debug, Default)]
pub(crate) struct Roles {
    pub(crate) types: std::collections::BTreeMap<String, String>,
    pub(crate) roots: std::collections::BTreeMap<String, String>,
}

pub(crate) fn graphql_roles(text: &str, work: &Work) -> Result<Roles, Reason> {
    parse(text, work, Some(Roles::default()))?
        .roles
        .ok_or(Reason::UnknownForm)
}

fn parse<'a>(text: &'a str, work: &'a Work, roles: Option<Roles>) -> Result<Reader<'a>, Reason> {
    let mut reader = Reader {
        roles,
        words: Words::new(text, Idl::GraphQl)?,
        work,
        roots: Vec::new(),
        operations: Vec::new(),
        types: Vec::new(),
    };
    while !reader.words.is_end() {
        reader.definition()?;
    }
    Ok(reader)
}

#[derive(Debug)]
struct Reader<'a> {
    roles: Option<Roles>,
    words: Words<'a>,
    work: &'a Work,
    /// The types that `schema` names.
    roots: Vec<String>,
    /// Each field of a type, with the name of the type.
    operations: Vec<(String, ContractOperation)>,
    types: Vec<ContractType>,
}

impl Reader<'_> {
    fn definition(&mut self) -> Result<(), Reason> {
        self.note();
        self.words.eat("extend");
        match self.words.peek().text {
            "schema" => self.schema(),
            "scalar" | "union" | "enum" | "type" | "interface" | "input" => self.type_row(),
            "directive" => self.directive(),
            // What a client asks promises nothing.
            "query" | "mutation" | "subscription" | "fragment" | "{" => self.query(),
            _ => Err(Reason::UnknownForm),
        }
    }

    fn schema(&mut self) -> Result<(), Reason> {
        self.words.next();
        self.directives()?;
        if self.words.eat("{") {
            while !self.words.eat("}") {
                self.note();
                let operation = self.words.name()?;
                self.words.expect(":")?;
                let name = self.words.name()?;
                if let Some(roles) = &mut self.roles
                    && roles
                        .roots
                        .insert(operation.text.to_owned(), name.text.to_owned())
                        .is_some()
                {
                    return Err(Reason::UnknownForm);
                }
                self.roots.push(name.text.to_owned());
            }
        }
        Ok(())
    }

    fn type_row(&mut self) -> Result<(), Reason> {
        let form = self.words.next().text;
        let name = self.words.name()?;
        if let Some(roles) = &mut self.roles
            && roles
                .types
                .insert(name.text.to_owned(), form.to_owned())
                .is_some()
        {
            return Err(Reason::UnknownForm);
        }
        if self.words.eat("implements") {
            self.words.eat("&");
            self.words.name()?;
            while self.words.eat("&") {
                self.words.name()?;
            }
        }
        self.directives()?;
        let mut fields = Vec::new();
        if form == "union" && self.words.eat("=") {
            self.words.eat("|");
            loop {
                let member = self.words.name()?;
                fields.push(field(member.text, String::new(), member.line));
                if !self.words.eat("|") {
                    break;
                }
            }
        } else if self.words.eat("{") {
            while !self.words.eat("}") {
                fields.push(self.member(form, name.text)?);
            }
        }
        self.types.push(ContractType {
            requires_object: false,
            name: name.text.to_owned(),
            fields,
            line: name.line,
        });
        Ok(())
    }

    /// Reads a value of an `enum` or a field.
    fn member(&mut self, form: &str, owner: &str) -> Result<ContractField, Reason> {
        self.note();
        if form == "enum" {
            let value = self.words.name()?;
            self.directives()?;
            return Ok(field(value.text, String::new(), value.line));
        }
        if form == "input" {
            return self.value();
        }
        let name = self.words.name()?;
        let mut input = Vec::new();
        if self.words.eat("(") {
            while !self.words.eat(")") {
                self.note();
                input.push(self.value()?);
            }
        }
        self.words.expect(":")?;
        let written = self.type_name()?;
        self.directives()?;
        // Each field repeats the name of its type.
        self.work.draw(owner.len() as u64)?;
        let operation = ContractOperation {
            name: format!("{owner}.{}", name.text),
            input,
            outputs: vec![(name.text.to_owned(), Some(written.clone()))],
            line: name.line,
        };
        self.operations.push((owner.to_owned(), operation));
        let is_needed = written.ends_with('!');
        Ok(ContractField {
            is_needed,
            ..field(name.text, written, name.line)
        })
    }

    /// Reads something that a caller gives. With a default it can be left out.
    fn value(&mut self) -> Result<ContractField, Reason> {
        let name = self.words.name()?;
        self.words.expect(":")?;
        let written = self.type_name()?;
        let has_default = self.words.eat("=");
        if has_default && self.words.group()?.is_empty() {
            self.words.eat("-");
            self.words.next();
        }
        self.directives()?;
        let is_needed = written.ends_with('!') && !has_default;
        Ok(ContractField {
            is_needed,
            ..field(name.text, written, name.line)
        })
    }

    /// `[Order!]!`.
    fn type_name(&mut self) -> Result<String, Reason> {
        let mut written = String::new();
        let mut depth = 0_usize;
        while self.words.eat("[") {
            written.push('[');
            depth += 1;
        }
        written.push_str(self.words.name()?.text);
        loop {
            if self.words.eat("!") {
                written.push('!');
            }
            if depth == 0 {
                return Ok(written);
            }
            self.words.expect("]")?;
            written.push(']');
            depth -= 1;
        }
    }

    fn directives(&mut self) -> Result<(), Reason> {
        while self.words.eat("@") {
            self.words.name()?;
            if self.words.peek().text == "(" {
                self.words.group()?;
            }
        }
        Ok(())
    }

    /// `directive @name(...) repeatable on FIELD | OBJECT`.
    fn directive(&mut self) -> Result<(), Reason> {
        self.words.next();
        self.words.expect("@")?;
        self.words.name()?;
        if self.words.peek().text == "(" {
            self.words.group()?;
        }
        self.words.eat("repeatable");
        self.words.expect("on")?;
        self.words.eat("|");
        self.words.name()?;
        while self.words.eat("|") {
            self.words.name()?;
        }
        Ok(())
    }

    fn query(&mut self) -> Result<(), Reason> {
        while self.words.peek().text != "{" {
            if self.words.is_end() {
                return Err(Reason::UnknownForm);
            }
            if self.words.group()?.is_empty() {
                self.words.next();
            }
        }
        self.words.group()?;
        Ok(())
    }

    /// Moves over a text for people.
    fn note(&mut self) {
        if self.words.peek().text.starts_with('"') {
            self.words.next();
        }
    }
}

fn field(name: &str, written: String, line: u32) -> ContractField {
    ContractField {
        name: name.to_owned(),
        written,
        is_needed: false,
        number: None,
        line,
    }
}
