//! The bytes of the rows of each kind. Every reader checks every bound, also behind a right seal.

mod byte_reader;
mod byte_writer;
pub mod commit_lines;
pub mod commits;
mod fault;
pub mod outside;

pub use byte_reader::ByteReader;
pub use byte_writer::ByteWriter;
pub use fault::CodecFault;

#[cfg(test)]
mod tests;
