//! Language Server Protocol client services.
//!
//! Reproduces upstream `vim.lsp` on the wire for the surface FLASH uses.
//! Lua `vim.lsp` is unchanged; this client runs only when called from Steel.

// The Steel facade (`steel.rs`) is the only caller outside tests until it
// lands; drop this once it does.
#![allow(dead_code)]

pub(crate) use crate::api::native_call as api;
pub(crate) mod apply;
pub(crate) mod buf;
pub(crate) mod changetracking;
pub(crate) mod client;
pub(crate) mod completion;
mod completion_editor;
pub(crate) mod convert;
mod diagnostics;
pub(crate) mod editor;
pub(crate) mod edits;
pub(crate) mod ex_cmd;
pub(crate) mod float;
pub(crate) mod handlers;
pub(crate) mod inspect;
pub(crate) mod json;
pub(crate) mod log;
pub(crate) mod position;
pub(crate) mod protocol;
pub(crate) mod rpc;
pub(crate) mod semantic_tokens;
mod semantic_tokens_editor;
pub(crate) mod state;
#[cfg(feature = "steel")]
pub(crate) mod steel;
pub(crate) mod sync;
pub(crate) mod transport;
pub(crate) mod transport_uv;
pub(crate) mod upcall_exports_l9;
pub(crate) mod util;

/// Client id, 1-based like `vim.lsp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct ClientId(pub(crate) u32);

/// Column unit a server negotiated (`positionEncoding` / `offsetEncoding`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum OffsetEncoding {
    Utf8,
    #[default]
    Utf16,
    Utf32,
}

impl OffsetEncoding {
    pub(crate) fn name(self) -> &'static str {
        match self {
            OffsetEncoding::Utf8 => "utf-8",
            OffsetEncoding::Utf16 => "utf-16",
            OffsetEncoding::Utf32 => "utf-32",
        }
    }

    pub(crate) fn from_name(name: &str) -> Option<Self> {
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
pub(crate) struct Position {
    pub(crate) line: u32,
    pub(crate) character: u32,
}
