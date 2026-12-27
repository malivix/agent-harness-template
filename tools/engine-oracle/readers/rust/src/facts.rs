//! Imports, calls, literals and declared types.

use proc_macro2::{Ident, Literal, Span, TokenStream, TokenTree};
use quote::ToTokens;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, Expr, Lit, Member, UseTree};

use crate::row::Row;

struct Walk<'a> {
    path: &'a str,
    found: Vec<Row>,
}

pub fn facts(tree: &syn::File, path: &str) -> Vec<Row> {
    let mut walk = Walk {
        path,
        found: Vec::new(),
    };
    walk.visit_file(tree);
    walk.found
}

/// One imported name.
struct Import<'a> {
    form: &'a str,
    module: &'a str,
    name: &'a str,
    alias: &'a str,
}

impl Walk<'_> {
    fn row(&self, kind: &str, at: Span) -> Row {
        Row::new(kind, self.path).number("line", at.start().line)
    }

    fn import(&mut self, at: Span, import: &Import<'_>) {
        let row = self
            .row("import", at)
            .text("form", import.form)
            .text("module", import.module)
            .text("name", import.name)
            .text("alias", import.alias)
            .number("level", 0)
            .flag("type_only", false);
        self.found.push(row);
    }

    fn used(&mut self, at: Span, module: &str, tree: &UseTree) {
        let form = "use";
        match tree {
            UseTree::Path(part) => {
                let joint = if module.is_empty() || module == "::" {
                    ""
                } else {
                    "::"
                };
                self.used(at, &format!("{module}{joint}{}", part.ident), &part.tree);
            }
            UseTree::Name(last) => {
                self.import(
                    at,
                    &Import {
                        form,
                        module,
                        name: &last.ident.to_string(),
                        alias: "",
                    },
                );
            }
            UseTree::Rename(last) => {
                let (name, alias) = (&last.ident.to_string(), &last.rename.to_string());
                self.import(
                    at,
                    &Import {
                        form,
                        module,
                        name,
                        alias,
                    },
                );
            }
            UseTree::Glob(_) => self.import(
                at,
                &Import {
                    form,
                    module,
                    name: "*",
                    alias: "",
                },
            ),
            UseTree::Group(group) => {
                for tree in &group.items {
                    self.used(at, module, tree);
                }
            }
        }
    }

    fn call(&mut self, at: Span, form: &str, callee: &str, args: usize) {
        let row = self
            .row("call", at)
            .text("form", form)
            .text("callee", callee)
            .number("args", args);
        self.found.push(row);
    }

    /// `syn` joins the sign of `Grid<-5>` with the number. Everywhere else it is an operator.
    fn literal(&mut self, form: &str, literal: &Literal) {
        let row = self
            .row("literal", literal.span())
            .text("form", form)
            .text("text", literal.to_string().trim_start_matches('-'));
        self.found.push(row);
    }

    /// The literals of a macro, whose content is known only as tokens.
    fn tokens(&mut self, tokens: TokenStream) {
        for token in tokens {
            match token {
                TokenTree::Group(group) => self.tokens(group.stream()),
                TokenTree::Literal(literal) if !is_comment(&literal) => {
                    self.literal(form(&Lit::new(literal.clone())), &literal);
                }
                _ => {}
            }
        }
    }

    fn declared(&mut self, form: &str, name: &Ident) {
        let row = self
            .row("type", name.span())
            .text("form", form)
            .text("name", &name.to_string());
        self.found.push(row);
    }
}

/// A doc comment inside a macro reaches us as the text of a `doc` attribute.
fn is_comment(literal: &Literal) -> bool {
    literal
        .span()
        .source_text()
        .is_some_and(|text| text.starts_with("//") || text.starts_with("/*"))
}

fn form(literal: &Lit) -> &'static str {
    match literal {
        Lit::Str(_) | Lit::ByteStr(_) | Lit::CStr(_) => "text",
        Lit::Byte(_) | Lit::Char(_) => "char",
        _ => "number",
    }
}

/// The path as written, with the `::` that can stand in front.
fn whole_path(path: &syn::Path) -> String {
    let lead = if path.leading_colon.is_some() {
        "::"
    } else {
        ""
    };
    format!("{lead}{}", path_names(path, 0))
}

fn path_names(path: &syn::Path, skip: usize) -> String {
    let names: Vec<_> = path
        .segments
        .iter()
        .skip(skip)
        .map(|part| part.ident.to_string())
        .collect();
    names.join("::")
}

/// The names of a chain; `?` stands for a start that is no name.
fn names(callee: &Expr) -> String {
    match callee {
        Expr::Paren(inner) => names(&inner.expr),
        Expr::Group(inner) => names(&inner.expr),
        Expr::Field(field) => {
            let member = match &field.member {
                Member::Named(name) => name.to_string(),
                Member::Unnamed(place) => place.index.to_string(),
            };
            format!("{}.{member}", names(&field.base))
        }
        Expr::Path(path) => match &path.qself {
            Some(owner) => format!("?::{}", path_names(&path.path, owner.position)),
            None => whole_path(&path.path),
        },
        _ => "?".to_owned(),
    }
}

/// The last name of a callee, or the last token of one without a name.
fn last_name(callee: &Expr) -> Span {
    match callee {
        Expr::Paren(inner) => last_name(&inner.expr),
        Expr::Group(inner) => last_name(&inner.expr),
        Expr::Field(field) => field.member.span(),
        Expr::Path(path) => path
            .path
            .segments
            .last()
            .map_or_else(Span::call_site, |last| last.ident.span()),
        // The end of one token is on its own line; a joined span would give the first line.
        other => last_token(other),
    }
}

fn last_token(node: &Expr) -> Span {
    match node.to_token_stream().into_iter().last() {
        Some(TokenTree::Group(group)) => group.span_close(),
        Some(token) => token.span(),
        None => Span::call_site(),
    }
}

impl<'ast> Visit<'ast> for Walk<'_> {
    fn visit_attribute(&mut self, _: &'ast Attribute) {}

    fn visit_token_stream(&mut self, raw: &'ast TokenStream) {
        if let Some(first) = raw.clone().into_iter().next() {
            self.found.push(self.row("gap", first.span()));
        }
    }

    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        if let Some(last) = node.path.segments.last() {
            self.call(last.ident.span(), "macro", &whole_path(&node.path), 0);
        }
        self.tokens(node.tokens.clone());
    }

    fn visit_item_macro(&mut self, node: &'ast syn::ItemMacro) {
        // With a name it is `macro_rules!`, which declares a macro and calls none.
        if node.ident.is_some() {
            self.tokens(node.mac.tokens.clone());
        } else {
            self.visit_macro(&node.mac);
        }
    }

    fn visit_item_use(&mut self, node: &'ast syn::ItemUse) {
        let lead = if node.leading_colon.is_some() {
            "::"
        } else {
            ""
        };
        self.used(node.use_token.span, lead, &node.tree);
    }

    fn visit_item_extern_crate(&mut self, node: &'ast syn::ItemExternCrate) {
        let alias = node
            .rename
            .as_ref()
            .map(|(_, name)| name.to_string())
            .unwrap_or_default();
        let name = &node.ident.to_string();
        self.import(
            node.extern_token.span,
            &Import {
                form: "extern",
                module: "",
                name,
                alias: &alias,
            },
        );
    }

    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        if node.content.is_none() {
            let name = &node.ident.to_string();
            self.import(
                node.mod_token.span,
                &Import {
                    form: "mod",
                    module: "",
                    name,
                    alias: "",
                },
            );
        }
        visit::visit_item_mod(self, node);
    }

    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        self.call(
            last_name(&node.func),
            "call",
            &names(&node.func),
            node.args.len(),
        );
        visit::visit_expr_call(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        let callee = format!("{}.{}", names(&node.receiver), node.method);
        self.call(node.method.span(), "call", &callee, node.args.len());
        visit::visit_expr_method_call(self, node);
    }

    fn visit_lit(&mut self, node: &'ast Lit) {
        if !matches!(node, Lit::Bool(_)) {
            let literal = match node {
                Lit::Str(l) => l.token(),
                Lit::ByteStr(l) => l.token(),
                Lit::CStr(l) => l.token(),
                Lit::Byte(l) => l.token(),
                Lit::Char(l) => l.token(),
                Lit::Int(l) => l.token(),
                Lit::Float(l) => l.token(),
                Lit::Verbatim(l) => l.clone(),
                _ => return,
            };
            self.literal(form(node), &literal);
        }
    }

    // Reached only for the text in `extern "C"`.
    fn visit_lit_str(&mut self, node: &'ast syn::LitStr) {
        self.literal("text", &node.token());
    }

    fn visit_item_struct(&mut self, node: &'ast syn::ItemStruct) {
        self.declared("struct", &node.ident);
        visit::visit_item_struct(self, node);
    }

    fn visit_item_enum(&mut self, node: &'ast syn::ItemEnum) {
        self.declared("enum", &node.ident);
        visit::visit_item_enum(self, node);
    }

    fn visit_item_union(&mut self, node: &'ast syn::ItemUnion) {
        self.declared("union", &node.ident);
        visit::visit_item_union(self, node);
    }

    fn visit_item_trait(&mut self, node: &'ast syn::ItemTrait) {
        self.declared("trait", &node.ident);
        visit::visit_item_trait(self, node);
    }

    fn visit_item_trait_alias(&mut self, node: &'ast syn::ItemTraitAlias) {
        self.declared("trait", &node.ident);
        visit::visit_item_trait_alias(self, node);
    }

    fn visit_item_type(&mut self, node: &'ast syn::ItemType) {
        self.declared("alias", &node.ident);
        visit::visit_item_type(self, node);
    }
}
