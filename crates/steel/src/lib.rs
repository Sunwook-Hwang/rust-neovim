//! L10 `reovim-steel`: embedded Steel Scheme runtime and `rvim/*` builtin modules.
#![allow(clippy::missing_safety_doc, dead_code, unused_imports)]

pub(crate) use reovim_base::{allocation, codec, text_unicode, utf8};
pub(crate) use reovim_edit::{cursor, input, value};
pub(crate) use reovim_state::{
    autocmd, command, completion, decoration, environment, event, ffi, filesystem, fold, fuzzy,
    garray, highlight, keycodes, linematch, message, options, regex, runtime, script, spell,
    startup, storage, upcalls_l8_l9,
};
pub(crate) use reovim_ui::{api, host_tables, screen, statusline, ui};

pub mod runtime_rs {
    pub(crate) use reovim_runtime::runtime_rs::{defaults, glob, man, ui, wait};

    pub mod breadcrumbs;
    pub mod statusline;

    pub mod diagnostic {
        pub(crate) use reovim_runtime::runtime_rs::diagnostic::*;
        pub mod steel;
    }

    pub mod filetype {
        pub(crate) use reovim_runtime::runtime_rs::filetype::*;
        pub mod steel;
    }

    pub mod lsp {
        pub(crate) use reovim_lsp_ts::runtime_rs::lsp::*;
        pub mod steel;
    }

    pub mod plugins {
        pub(crate) use reovim_runtime::runtime_rs::plugins::*;
        pub mod steel;
    }

    pub mod process {
        pub(crate) use reovim_runtime::runtime_rs::process::*;
        pub mod steel;
    }

    pub mod treesitter {
        pub(crate) use reovim_lsp_ts::runtime_rs::treesitter::*;
        pub mod steel;
        pub mod steel_nodes;
    }

    pub mod uv {
        pub(crate) use reovim_runtime::runtime_rs::uv::*;
        pub mod steel;
    }
}

pub mod steel;
pub mod upcall_exports;

#[cfg(test)]
extern crate reovim_lua;
#[cfg(test)]
extern crate reovim_ui;
