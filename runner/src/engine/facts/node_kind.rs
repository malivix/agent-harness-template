//! The `NodeKind` type.

/// What a node of the tree is. All four language readers write the same shapes, and flow and the
/// measures rely on them.
///
/// Children stand in the order of the text. `x?` means that it can be absent, `x*` any number.
/// Expressions leave only the nodes named here; everything else in them leaves none. Each simple
/// statement leaves a `Statement`, also when nothing of interest is in it.
///
/// | Node | Children | `count` |
/// | --- | --- | --- |
/// | `Function` | one `Block`; for a body that is one expression, one `Condition` | parameters |
/// | `Closure` | as `Function`; its nodes count for the function around it | parameters |
/// | `If` | `Condition`, `Block`, then (`Block` with `ELSE`, or `If` with `CHAINED`)? | - |
/// | `Loop` | `Statement`?, `Condition`?, (`Statement` with `UPDATE`)?, `Block`, (`Block` with `ELSE`)?. With `AFTER` the `Condition` stands behind the `Block`. With `ENDLESS` there is none | - |
/// | `Switch` | `Condition`?, (`Arm` or `DefaultArm`)* | arms |
/// | `Arm`, `DefaultArm` | `Condition`? for the pattern and its guard, `Block` | patterns |
/// | `Try` | `Block`, `Handler`*, (`Block` with `ELSE`)?, `Finally`? | - |
/// | `Handler` | `Condition`?, `Block` | caught types |
/// | `Finally` | `Block` | - |
/// | `Ternary` | three `Condition`s; the one that is tested has `TESTED` | - |
/// | `And`, `Or`, `Coalesce` | none; it stands where its operator stands | - |
/// | `Block` | statements and all nodes that are statements | - |
/// | `Condition`, `Statement` | the nodes of its expressions | - |
/// | `Assign`, `Define` | none; one node for each name that is written | - |
/// | `Call` | the nodes of its arguments | arguments |
/// | `Await`, `Break`, `Continue`, `ListLoop`, `ListFilter` | none | - |
/// | `Return`, `Throw` | the nodes of its expressions | - |
///
/// **Names that a signature makes.** The parameters of a closure and the named results of Go have
/// no rows of their own, so a `Statement` at the start of the body has a `Define` for each. The
/// parameters of a function with a name stand in `Tree::parameters`. `count` counts the receiver
/// of a method too: `self` of Rust and Python, and `(t T)` of Go.
///
/// **Jumps.** A `goto` of Go is a `Statement` whose token is the word `goto`.
///
/// **Which functions have a name.** In Rust, Python and Go only declared ones: a closure or a
/// `lambda` stays a `Closure`, also as the value of a variable. TypeScript and JavaScript declare
/// most functions as values, so there each function is a `Function` that the language itself gives
/// a name: `const f = () => 1`, `{ f: () => 1, g() {} }`, the field `f = () => 1` of a class, and
/// `call(function f() {})`. A value counts only when it is the whole one: `const f = wrap(() => 1)`
/// is a `Closure`. This is the rule for `name` in `tools/engine-oracle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum NodeKind {
    /// A function with a name, at any depth. Its token is the name, or the `[` of a computed one.
    Function,
    /// A function without a name. Its last token is in `Tree::closures`.
    Closure,
    /// An `if`.
    If,
    /// A loop of any form.
    Loop,
    /// A `match`, `switch` or `select`.
    Switch,
    /// One case with a pattern.
    Arm,
    /// The case for the rest: `_`, `default` or a bare name.
    DefaultArm,
    /// A `try`.
    Try,
    /// An `except` or `catch`.
    Handler,
    /// A `finally`.
    Finally,
    /// `a ? b : c`, or `b if a else c`.
    Ternary,
    /// `&&` or `and`. `RUN_START` marks the first of a run of equal operators.
    And,
    /// `||` or `or`. As `And`.
    Or,
    /// `??`. As `And`.
    Coalesce,
    /// Statements in sequence.
    Block,
    /// A condition, a pattern, the head of a loop, or an expression that stands for a body.
    Condition,
    /// A simple statement, also a declaration.
    Statement,
    /// A name that is written again. Its token is the name. `READS` for `x += 1`.
    Assign,
    /// A name that is made here, also by a loop, a pattern or a handler. Its token is the name.
    Define,
    /// A call. Its token is the last name of what is called, or the last token of that when it is
    /// no name. `MACRO` for a macro of Rust, whose inside leaves no nodes unless it holds items.
    /// `NEW` for `new A()`.
    Call,
    /// An `await`.
    Await,
    /// A `return`. `ON_ERROR` for the `?` of Rust, which leaves only on an error.
    Return,
    /// A `throw` or `raise`.
    Throw,
    /// A `break`. `LABELED` when it names its loop; the name is the next token.
    Break,
    /// A `continue`. As `Break`.
    Continue,
    /// A `for` in a comprehension.
    ListLoop,
    /// An `if` in a comprehension.
    ListFilter,
}
