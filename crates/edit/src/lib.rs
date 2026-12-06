//! L5 `reovim-edit`: input, cursor, normal mode, operators, marks, indent, and text objects.
#![allow(clippy::missing_safety_doc, dead_code, unused_imports)]

pub(crate) use reovim_base::{
    allocation, codec, garray, grapheme, hashtab, key_trace, keycodes, maps, render, text_unicode,
    unicode, utf8, utf8proc,
};
pub(crate) use reovim_command::{arglist, command};
pub(crate) use reovim_eval::ex_session;
pub(crate) use reovim_features::fold;
pub(crate) use reovim_features::{profile, profile_retired};
pub(crate) use reovim_state::{
    autocmd, completion, decoration, decoration_provider, environment, event, extmark, ffi, fileio,
    filesystem, format, highlight, linematch, logging, marktree, message, mpack, options, os_proc,
    os_shell, os_time, paths, regex, runtime, runtime_rs, script, search, spell, startup, storage,
    text, upcalls, upcalls_features, upcalls_l4_display, upcalls_l6_api, upcalls_l6_grid,
    upcalls_l6_screen, upcalls_l6_ui, upcalls_l8_l9,
};

pub mod foundations {
    pub use reovim_state::foundations::*;

    pub mod cmdhist_retired;
    pub mod state_retired;
}

/// L5 host-table accessors on top of the lower-layer ones in `reovim-state`.
pub mod host_tables {
    pub use reovim_state::host_tables::*;
}

pub mod value {
    pub use reovim_eval::value::*;

    // The private imports of `reovim_state::value` that the moved `use super::*` files rely on.
    use crate::garray::{self, GArray};
    use crate::hashtab::{HashItem, HashTable};
    use core::ffi::c_void;
    use core::mem::{offset_of, size_of};
    use core::ptr;

    pub mod cindent;
    pub mod indent;
    pub mod indent_options;
    pub mod marks;
    pub mod normal_events;
    pub mod normal_mode;
    pub mod operators;
    pub mod textformat;
    pub mod textobject;
    pub mod textobject_retired;
}

pub mod cursor;
pub mod input;
pub mod upcall_exports;

pub(crate) use reovim_features::ex_eval;
