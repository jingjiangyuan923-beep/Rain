//! Text buffer (`ropey`), open document store, sparse large-file reader, and code viewport.

pub mod buffer;
pub mod document;
pub mod large_file;
#[cfg(feature = "ui")]
pub mod view;
