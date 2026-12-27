//! Functions with their decisions and depth.

use proc_macro2::{Span, TokenStream};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, BinOp, Expr, Pat, Type};

use crate::row::Row;

#[derive(Default)]
struct Function {
    first: usize,
    last: usize,
    closure: bool,
    name: String,
    owner: String,
    decisions: usize,
    depth: usize,
    ifs: usize,
    loops: usize,
    endless: usize,
    switches: usize,
    arms: usize,
    defaults: usize,
    ands: usize,
    ors: usize,
}

enum Found {
    Function(Function),
    /// Syntax that `syn` keeps as raw tokens.
    Gap(usize),
}

/// Where the walk stands: in which function, below which name, in how many open blocks.
#[derive(Clone, Default)]
struct Place {
    /// Position in `found`; none outside every function.
    function: Option<usize>,
    owner: String,
    depth: usize,
}

#[derive(Default)]
struct Walk {
    found: Vec<Found>,
    /// Line and column of the first token of each entry of `found`.
    starts: Vec<(usize, usize)>,
    place: Place,
}

pub fn shape(tree: &syn::File, path: &str) -> Vec<Row> {
    let mut walk = Walk::default();
    walk.visit_file(tree);
    // `syn` visits the bounds of a function before its parameters, wherever they stand.
    let mut order: Vec<_> = walk.starts.iter().zip(&walk.found).collect();
    order.sort_by_key(|(start, _)| **start);
    order.iter().map(|(_, found)| row(found, path)).collect()
}

fn row(found: &Found, path: &str) -> Row {
    let f = match found {
        Found::Gap(line) => return Row::new("gap", path).number("line", *line),
        Found::Function(function) => function,
    };
    Row::new("function", path)
        .number("first", f.first)
        .number("last", f.last)
        .text("role", if f.closure { "closure" } else { "function" })
        .text("name", &f.name)
        .text("owner", &f.owner)
        .number("decisions", f.decisions)
        .number("depth", f.depth)
        .number("ifs", f.ifs)
        .number("loops", f.loops)
        .number("endless", f.endless)
        .number("switches", f.switches)
        .number("arms", f.arms)
        .number("defaults", f.defaults)
        .number("ternaries", 0)
        .number("handlers", 0)
        .number("list_loops", 0)
        .number("list_filters", 0)
        .number("ands", f.ands)
        .number("ors", f.ors)
        .number("coalesces", 0)
}

impl Walk {
    fn count(&mut self, add: impl FnOnce(&mut Function)) {
        let inside = self.place.function.and_then(|at| self.found.get_mut(at));
        if let Some(Found::Function(function)) = inside {
            add(function);
        }
    }

    /// Runs `inner` in another place and comes back.
    fn within(&mut self, place: Place, inner: impl FnOnce(&mut Self)) {
        let before = std::mem::replace(&mut self.place, place);
        inner(self);
        self.place = before;
    }

    fn owned_by(&mut self, owner: String, inner: impl FnOnce(&mut Self)) {
        self.within(
            Place {
                owner,
                ..self.place.clone()
            },
            inner,
        );
    }

    /// One more open control block.
    fn block(&mut self, inner: impl FnOnce(&mut Self)) {
        self.place.depth += 1;
        let depth = self.place.depth;
        self.count(|f| f.depth = f.depth.max(depth));
        inner(self);
        self.place.depth -= 1;
    }

    fn add(&mut self, first: Span, found: Found) {
        let start = first.start();
        self.starts.push((start.line, start.column));
        self.found.push(found);
    }

    fn function(
        &mut self,
        first: Span,
        last: Span,
        name: Option<String>,
        inner: impl FnOnce(&mut Self),
    ) {
        let owner = self.place.owner.clone();
        let place = Place {
            function: Some(self.found.len()),
            owner: name.clone().unwrap_or_else(|| owner.clone()),
            depth: 0,
        };
        let function = Function {
            first: first.start().line,
            last: last.end().line,
            closure: name.is_none(),
            name: name.unwrap_or_default(),
            owner,
            ..Function::default()
        };
        self.add(first, Found::Function(function));
        self.within(place, inner);
    }

    fn declared(&mut self, sig: &syn::Signature, block: &syn::Block) {
        let last = block.brace_token.span.close();
        self.function(
            sig.fn_token.span,
            last,
            Some(sig.ident.to_string()),
            |walk| {
                walk.visit_signature(sig);
                walk.visit_block(block);
            },
        );
    }

    fn chain(&mut self, node: &syn::ExprIf) {
        let mut node = node;
        loop {
            self.count(|f| {
                f.ifs += 1;
                f.decisions += 1;
            });
            self.visit_expr(&node.cond);
            self.visit_block(&node.then_branch);
            match node.else_branch.as_ref().map(|(_, rest)| &**rest) {
                Some(Expr::If(next)) => node = next,
                Some(rest) => return self.visit_expr(rest),
                None => return,
            }
        }
    }
}

fn is_default(pattern: &Pat) -> bool {
    match pattern {
        Pat::Wild(_) => true,
        Pat::Paren(inner) => is_default(&inner.pat),
        _ => false,
    }
}

/// The last name in the path of the type of an `impl`.
fn type_name(kind: &Type) -> String {
    match kind {
        Type::Path(path) => path
            .path
            .segments
            .last()
            .map(|last| last.ident.to_string())
            .unwrap_or_default(),
        Type::Reference(inner) => type_name(&inner.elem),
        Type::Ptr(inner) => type_name(&inner.elem),
        Type::Paren(inner) => type_name(&inner.elem),
        Type::Group(inner) => type_name(&inner.elem),
        _ => String::new(),
    }
}

fn first_token(node: &syn::ExprClosure) -> Span {
    let lifetimes = node.lifetimes.as_ref().map(|part| part.for_token.span);
    lifetimes
        .or(node.constness.as_ref().map(|word| word.span))
        .or(node.asyncness.as_ref().map(|word| word.span))
        .or(node.capture.as_ref().map(|word| word.span))
        .unwrap_or(node.inputs_begin.span)
}

impl<'ast> Visit<'ast> for Walk {
    // An attribute stands before the function and holds only tokens.
    fn visit_attribute(&mut self, _: &'ast Attribute) {}
    fn visit_macro(&mut self, _: &'ast syn::Macro) {}

    fn visit_token_stream(&mut self, raw: &'ast TokenStream) {
        if let Some(first) = raw.clone().into_iter().next() {
            self.add(first.span(), Found::Gap(first.span().start().line));
        }
    }

    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.declared(&node.sig, &node.block);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.declared(&node.sig, &node.block);
    }

    fn visit_trait_item_fn(&mut self, node: &'ast syn::TraitItemFn) {
        if let Some(block) = &node.default {
            self.declared(&node.sig, block);
        }
    }

    fn visit_expr_closure(&mut self, node: &'ast syn::ExprClosure) {
        self.function(first_token(node), node.body.span(), None, |walk| {
            visit::visit_expr_closure(walk, node)
        });
    }

    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        self.owned_by(type_name(&node.self_ty), |walk| {
            visit::visit_item_impl(walk, node)
        });
    }

    fn visit_item_trait(&mut self, node: &'ast syn::ItemTrait) {
        self.owned_by(node.ident.to_string(), |walk| {
            visit::visit_item_trait(walk, node)
        });
    }

    fn visit_expr_if(&mut self, node: &'ast syn::ExprIf) {
        self.block(|walk| walk.chain(node));
    }

    fn visit_local_init(&mut self, node: &'ast syn::LocalInit) {
        if node.diverge.is_none() {
            return visit::visit_local_init(self, node);
        }
        self.count(|f| {
            f.ifs += 1;
            f.decisions += 1;
        });
        self.block(|walk| visit::visit_local_init(walk, node));
    }

    fn visit_expr_match(&mut self, node: &'ast syn::ExprMatch) {
        let defaults = node.arms.iter().filter(|arm| is_default(&arm.pat)).count();
        self.count(|f| {
            f.switches += 1;
            f.arms += node.arms.len();
            f.defaults += defaults;
            // A `match` covers every value, so no value passes by.
            f.decisions += node.arms.len().saturating_sub(1);
        });
        self.block(|walk| visit::visit_expr_match(walk, node));
    }

    fn visit_expr_while(&mut self, node: &'ast syn::ExprWhile) {
        self.count(|f| {
            f.loops += 1;
            f.decisions += 1;
        });
        self.block(|walk| visit::visit_expr_while(walk, node));
    }

    fn visit_expr_for_loop(&mut self, node: &'ast syn::ExprForLoop) {
        self.count(|f| {
            f.loops += 1;
            f.decisions += 1;
        });
        self.block(|walk| visit::visit_expr_for_loop(walk, node));
    }

    fn visit_expr_loop(&mut self, node: &'ast syn::ExprLoop) {
        self.count(|f| f.endless += 1);
        self.block(|walk| visit::visit_expr_loop(walk, node));
    }

    fn visit_expr_binary(&mut self, node: &'ast syn::ExprBinary) {
        match node.op {
            BinOp::And(_) => self.count(|f| f.ands += 1),
            BinOp::Or(_) => self.count(|f| f.ors += 1),
            _ => {}
        }
        visit::visit_expr_binary(self, node);
    }
}
