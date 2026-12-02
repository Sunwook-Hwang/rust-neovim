//! Language Server Protocol client services.
//!
//! Reproduces upstream `vim.lsp` on the wire for the surface FLASH uses.
//! Lua `vim.lsp` is unchanged; this client runs only when called from Steel.

// The Steel facade (`steel.rs`) is the only caller outside tests until it
// lands; drop this once it does.
#![allow(dead_code)]

pub use crate::api::native_call as api;
pub mod apply;
pub mod buf;
pub mod buf_feature;
pub mod changetracking;
pub mod client;
pub mod codelens;
mod color_presentation;
pub mod completion;
pub mod completion_editor;
pub mod convert;
pub mod diagnostics;
pub mod document_color;
pub mod editor;
pub mod edits;
pub mod ex_cmd;
pub mod float;
pub mod folding_range;
pub mod handlers;
pub mod inlay_hint;
#[cfg(feature = "steel")]
pub mod inline_completion;
pub mod inspect;
pub mod json;
#[cfg(feature = "steel")]
pub mod linked_editing_range;
pub mod log;
pub mod on_type_formatting;
pub mod position;
pub mod protocol;
pub mod rpc;
pub mod semantic_tokens;
pub mod semantic_tokens_editor;
pub mod signature_help;
pub mod state;
pub mod sync;
pub mod transport;
pub mod transport_uv;
pub mod upcall_exports_l9;
pub mod util;

/// Client id, 1-based like `vim.lsp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClientId(pub u32);

/// Column unit a server negotiated (`positionEncoding` / `offsetEncoding`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum OffsetEncoding {
    Utf8,
    #[default]
    Utf16,
    Utf32,
}

impl OffsetEncoding {
    pub fn name(self) -> &'static str {
        match self {
            OffsetEncoding::Utf8 => "utf-8",
            OffsetEncoding::Utf16 => "utf-16",
            OffsetEncoding::Utf32 => "utf-32",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "utf-8" => Some(OffsetEncoding::Utf8),
            "utf-16" => Some(OffsetEncoding::Utf16),
            "utf-32" => Some(OffsetEncoding::Utf32),
            _ => None,
        }
    }
}

/// An LSP position: zero-based line, column in the client's offset encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub line: u32,
    pub character: u32,
}
