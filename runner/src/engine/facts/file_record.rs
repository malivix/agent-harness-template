//! The `FileRecord` type.

use super::{
    Argument, Call, CopyMark, FieldUse, FileId, Function, Import, ImportName, Item, LineCounts,
    Literal, Load, Member, NameId, NameUse, Note, Parameter, SourceLanguage, TypeDecl,
};
use crate::engine::answer::Gap;
use crate::measures::UnitName;

/// All that stays of a source file. Text, tokens and tree are dropped after it.
///
/// Every list is a boxed slice in reading order. `Rows` and row numbers point into the same
/// record. The lists are always filled, whatever the due rows declare: an empty list means that
/// the file has none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRecord {
    /// The file.
    pub file: FileId,
    /// Its language.
    pub language: SourceLanguage,
    /// Its lines.
    pub lines: LineCounts,
    /// How many tokens it has, without the last one. It is the measure of work for joins.
    pub tokens: u32,
    /// Functions with a name.
    pub functions: Box<[Function]>,
    /// The parameters of the functions.
    pub parameters: Box<[Parameter]>,
    /// Declared names that other code can use. See [`Item`].
    pub items: Box<[Item]>,
    /// The insides of types.
    pub types: Box<[TypeDecl]>,
    /// Fields and variants.
    pub members: Box<[Member]>,
    /// The written bases of types.
    pub bases: Box<[NameId]>,
    /// Uses of fields.
    pub field_uses: Box<[FieldUse]>,
    /// Imports.
    pub imports: Box<[Import]>,
    /// The names that imports bring.
    pub import_names: Box<[ImportName]>,
    /// Names that a script hands out under another name: `export { a as b }`. One with a path
    /// behind it is an import.
    pub exports: Box<[ImportName]>,
    /// Modules that a call loads while this file is loaded.
    pub loads: Box<[Load]>,
    /// Calls.
    pub calls: Box<[Call]>,
    /// The names of what is called.
    pub callee_names: Box<[NameId]>,
    /// The arguments of the calls.
    pub arguments: Box<[Argument]>,
    /// Numbers and texts.
    pub literals: Box<[Literal]>,
    /// The names in each function, sorted, each pair once. [`NameUse::find`] searches them.
    pub name_uses: Box<[NameUse]>,
    /// The names in texts that can stand for code, sorted, each pair once: `"a.B"` in Python, and a
    /// text in an attribute of Rust. Only who reads the text knows whether it means an item, so
    /// such a use is never certain.
    pub text_uses: Box<[NameUse]>,
    /// The windows for the search of copies.
    pub copy_marks: Box<[CopyMark]>,
    /// What units wrote down.
    pub notes: Box<[Note]>,
    /// Parts that were not read.
    pub gaps: Box<[Gap]>,
}

impl FileRecord {
    /// The bytes of its lists.
    #[must_use]
    pub fn bytes(&self) -> usize {
        size_of_val(&*self.functions)
            + size_of_val(&*self.parameters)
            + size_of_val(&*self.items)
            + size_of_val(&*self.types)
            + size_of_val(&*self.members)
            + size_of_val(&*self.bases)
            + size_of_val(&*self.field_uses)
            + size_of_val(&*self.imports)
            + size_of_val(&*self.import_names)
            + size_of_val(&*self.exports)
            + size_of_val(&*self.loads)
            + size_of_val(&*self.calls)
            + size_of_val(&*self.callee_names)
            + size_of_val(&*self.arguments)
            + size_of_val(&*self.literals)
            + size_of_val(&*self.name_uses)
            + size_of_val(&*self.text_uses)
            + size_of_val(&*self.copy_marks)
            + size_of_val(&*self.notes)
            + size_of_val(&*self.gaps)
    }

    /// What `unit` wrote down. The notes of one unit stand together.
    #[must_use]
    pub fn notes_of(&self, unit: UnitName) -> &[Note] {
        let first = self.notes.iter().position(|note| note.unit == unit);
        let own = &self.notes[first.unwrap_or(self.notes.len())..];
        &own[..own.partition_point(|note| note.unit == unit)]
    }

    /// The record of a file without any row. Tests fill in what they need.
    #[must_use]
    pub fn empty(file: FileId, language: SourceLanguage) -> Self {
        Self {
            file,
            language,
            lines: LineCounts::default(),
            tokens: 0,
            functions: Box::default(),
            parameters: Box::default(),
            items: Box::default(),
            types: Box::default(),
            members: Box::default(),
            bases: Box::default(),
            field_uses: Box::default(),
            imports: Box::default(),
            import_names: Box::default(),
            exports: Box::default(),
            loads: Box::default(),
            calls: Box::default(),
            callee_names: Box::default(),
            arguments: Box::default(),
            literals: Box::default(),
            name_uses: Box::default(),
            text_uses: Box::default(),
            copy_marks: Box::default(),
            notes: Box::default(),
            gaps: Box::default(),
        }
    }
}
