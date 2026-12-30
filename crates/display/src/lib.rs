//! L4 parallel sibling crate `reovim-display`: buffer display & alignment subsystems
//! (`diff`, and upcoming `fold`, `highlight_group`, `decoration`, `extmark`, `fuzzy`, `profile`).
#![allow(clippy::missing_safety_doc, dead_code, unused_imports)]

pub(crate) use reovim_base::{
    allocation, codec, grapheme, key_trace, render, text_unicode, unicode, utf8, utf8proc,
};
pub(crate) use reovim_features::fold;
pub(crate) use reovim_features::{profile, profile_retired};
pub(crate) use reovim_state::*;

pub mod decoration;
pub mod decoration_diagnostic;
pub mod decoration_lifecycle;
pub mod decoration_provider;
pub mod decoration_retired;
pub mod decoration_table;
pub mod diff;
pub mod extmark;
pub mod fuzzy;
pub mod highlight {
    pub use crate::highlight_core as core;
    pub use reovim_state::highlight::{
        HlAttrs, reovim_cterm_blend, reovim_cterm2rgb, reovim_hl_blend, reovim_hl_combine,
        reovim_hl_combine_ae, reovim_hl_force_colors, reovim_rgb_blend, reovim_rgb2cterm,
    };
}
pub mod highlight_core;
pub mod highlight_group;
pub mod os_shell;
pub mod upcall_exports;

pub(crate) use reovim_features::ex_eval;
