//! What the reader knows of the place where it stands.

/// What stands around the place of the reader. A function, class or object sets its own and puts
/// the old one back when it ends.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Scope {
    /// The function with a name, in `Tree::functions`.
    pub(super) function: Option<u32>,
    /// The function, type or module, in `Tree::items`.
    pub(super) owner: Option<u32>,
    pub(super) place: Place,
    /// The loops of this function.
    pub(super) loops: u8,
    /// A `break` left the loop or `switch` around, or some block with a label.
    pub(super) has_break: bool,
}

/// How far other code can see a name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Place {
    #[default]
    File,
    /// Inside an object literal, which gives no name to the outside.
    Object,
    /// Inside a function of any kind. Not even a variable is an item here.
    Function,
}
