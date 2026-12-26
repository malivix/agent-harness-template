//! The `Tree` type.

use super::{
    Argument, ArgumentMark, Call, CallMark, ClosureMark, FieldMark, FieldUse, Function,
    FunctionMark, Import, ImportMark, ImportName, ImportNameMark, Item, ItemMark, Literal,
    LiteralMark, Member, MemberMark, NameMark, NameReach, Node, Parameter, ParameterMark, TokenGap,
    TokenSpan, TypeMark,
};

/// What a tree reader writes for one file. Every list is in reading order, and places are tokens
/// of this file. A worker keeps one `Tree` and fills it again for each file; [`TreeReader::new`]
/// empties it.
///
/// [`TreeReader::new`]: crate::engine::TreeReader::new
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tree {
    /// The nodes. See `NodeKind`.
    pub nodes: Vec<Node>,
    /// The functions with a name.
    pub functions: Vec<FunctionMark>,
    /// The functions without a name. See `NodeKind`.
    pub closures: Vec<ClosureMark>,
    /// The declared names that other code can use. See `Item`.
    pub items: Vec<ItemMark>,
    /// The insides of types.
    pub types: Vec<TypeMark>,
    /// Fields and variants.
    pub members: Vec<MemberMark>,
    /// The written bases of types.
    pub bases: Vec<TokenSpan>,
    /// The parameters of the functions.
    pub parameters: Vec<ParameterMark>,
    /// The uses of fields.
    pub field_uses: Vec<FieldMark>,
    /// The imports.
    pub imports: Vec<ImportMark>,
    /// The names that imports bring.
    pub import_names: Vec<ImportNameMark>,
    /// The names that a script hands out under another name, without a path.
    pub exports: Vec<ImportNameMark>,
    /// The calls.
    pub calls: Vec<CallMark>,
    /// The arguments of the calls.
    pub arguments: Vec<ArgumentMark>,
    /// The tokens of paths of imports and of callees.
    pub segments: Vec<u32>,
    /// Numbers and texts.
    pub literals: Vec<LiteralMark>,
    /// The names that no other list has.
    pub names: Vec<NameMark>,
    /// What was not understood.
    pub gaps: Vec<TokenGap>,
}

impl Tree {
    /// The type parameters of a type, which stand in `names` from `start` on, hold up to `last`.
    /// Those of a type inside of it know their end already.
    pub(in crate::engine) fn end_names(&mut self, start: usize, last: u32) {
        for name in self.names.iter_mut().skip(start) {
            if name.reach == NameReach::Until(0) {
                name.reach = NameReach::Until(last);
            }
        }
    }

    /// The bytes that the rows for these lists have in a record.
    pub(in crate::engine) fn record_bytes(&self) -> usize {
        self.functions.len() * size_of::<Function>()
            + self.parameters.len() * size_of::<Parameter>()
            + self.items.len() * size_of::<Item>()
            + self.members.len() * size_of::<Member>()
            + self.field_uses.len() * size_of::<FieldUse>()
            + self.imports.len() * size_of::<Import>()
            + (self.import_names.len() + self.exports.len()) * size_of::<ImportName>()
            + self.calls.len() * size_of::<Call>()
            + self.arguments.len() * size_of::<Argument>()
            + self.literals.len() * size_of::<Literal>()
    }

    /// Makes room for all that `tokens` tokens can give in the longest lists. A call has at least
    /// three tokens, and an argument has its comma.
    pub(in crate::engine) fn reserve(&mut self, tokens: usize) {
        self.nodes.reserve_exact(tokens);
        self.segments.reserve_exact(tokens);
        self.literals.reserve_exact(tokens);
        self.calls.reserve_exact(tokens / 3);
        self.arguments.reserve_exact(tokens / 2);
    }

    /// Empties the lists and keeps their memory.
    pub(in crate::engine) fn clear(&mut self) {
        self.nodes.clear();
        self.functions.clear();
        self.closures.clear();
        self.items.clear();
        self.types.clear();
        self.members.clear();
        self.bases.clear();
        self.parameters.clear();
        self.field_uses.clear();
        self.imports.clear();
        self.import_names.clear();
        self.exports.clear();
        self.calls.clear();
        self.arguments.clear();
        self.segments.clear();
        self.literals.clear();
        self.names.clear();
        self.gaps.clear();
    }
}
