//! Reads a function from its text, as the project does.

use std::path::Path;
use std::sync::Arc;

use super::super::super::facts::{
    ByteOrigin, FileId, FileLook, FileText, KeptFunction, PathClass, SideSet, SourceFile,
    SourceLanguage, Tokens, Tree,
};
use super::super::super::names::Texts;
use super::super::super::{Fuel, NameTable, kept, tokens, tree};

/// All functions of `text` in the order of the file.
pub(in crate::engine) fn functions(language: SourceLanguage, text: &str) -> Vec<KeptFunction> {
    let (mut list, mut nodes) = (Tokens::default(), Tree::default());
    tokens(
        language,
        text.as_bytes(),
        &mut Fuel::for_text(text.len()),
        &mut list,
    )
    .unwrap();
    let mut fuel = Fuel::for_tree(list.len());
    tree(language, text.as_bytes(), &list, &mut fuel, &mut nodes).unwrap();
    assert_eq!((list.gaps.len(), nodes.gaps.len()), (0, 0), "{text}");
    let file = SourceFile {
        path: Arc::from(Path::new("a")),
        language: Some(language),
        class: PathClass::Product,
        new_class: None,
        hidden: false,
        side: SideSet::HEAD,
        origin: ByteOrigin::Disk,
        size: 0,
        look: FileLook::default(),
    };
    let file = FileText {
        id: FileId(0),
        file: &file,
        language,
        text: text.as_bytes(),
        tokens: &list,
        tree: &nodes,
    };
    let mut names = NameTable::default();
    let mut texts = Texts::new(&file, &mut names);
    (0..u32::try_from(nodes.functions.len()).unwrap())
        .map(|row| kept::keep(&file, row, &mut texts).unwrap())
        .collect()
}
