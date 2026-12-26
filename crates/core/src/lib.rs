//! Bedrock core: directories, index, markdown semantics, documents, search.

pub mod config;
pub mod doc;
pub mod error;
pub mod excalidraw;
pub mod extract;
pub mod fsutil;
pub mod index;
pub mod links;
pub mod merge;
pub mod props;
pub mod search;
pub mod switcher;
pub mod template;
pub mod vault;
pub mod walk;

pub use error::{Error, Result};
