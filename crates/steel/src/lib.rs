//! L10 `reovim-steel`: embedded Steel Scheme runtime and `rvim/*` builtin modules.
#![allow(clippy::missing_safety_doc, dead_code, unused_imports)]

pub(crate) use reovim_base::{allocation, codec, text_unicode, utf8};
pub(crate) use reovim_command::command;
pub(crate) use reovim_edit::{cursor, input, value};
pub(crate) use reovim_features::fold;
pub(crate) use reovim_features::{profile, profile_retired};
pub(crate) use reovim_runtime::runtime;
pub(crate) use reovim_state::{
    autocmd, completion, decoration, environment, event, ffi, filesystem, garray, highlight,
    keycodes, linematch, message, options, regex, script, spell, startup, storage, upcalls_l8_l9,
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
extern crate mimalloc;
#[cfg(test)]
extern crate reovim_events;
#[cfg(test)]
extern crate reovim_features;
#[cfg(test)]
extern crate reovim_lua;
#[cfg(test)]
extern crate reovim_options;
#[cfg(test)]
extern crate reovim_ui;

pub(crate) use reovim_features::ex_eval;
