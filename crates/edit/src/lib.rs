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

    pub fn cursor() -> *const crate::cursor::CursorHost {
        &raw const crate::cursor::retired::reovim_cursor_host
    }

    pub fn cursor_shape() -> *const crate::cursor::shape::Host {
        &raw const crate::cursor::shape_retired::reovim_cursor_shape_host
    }

    pub fn plines() -> *const crate::cursor::plines::Host {
        &raw const crate::cursor::plines::retired::reovim_plines_host
    }

    pub fn input_buffer() -> *const crate::input::buffer::BufferHost {
        (&raw const crate::input::buffer::retired::reovim_input_buffer_host).cast()
    }

    pub fn input() -> *const crate::input::InputHost {
        &raw const crate::foundations::cmdhist_retired::reovim_input_host
    }

    pub fn mark() -> *const crate::value::marks::MarkHost {
        (&raw const crate::value::marks::retired::reovim_mark_host).cast()
    }

    pub fn normal_mode() -> *const crate::value::normal_mode::NormalHost {
        &raw const crate::value::normal_mode::retired::reovim_normal_mode_host
    }

    pub fn os_input() -> *const crate::input::os::OsHost {
        (&raw const crate::input::os::retired::reovim_os_input_host).cast()
    }

    pub fn scroll() -> *const crate::cursor::viewport::scroll::ScrollHost {
        &raw const crate::cursor::viewport::retired::reovim_scroll_host
    }

    pub unsafe fn mouse() -> *const crate::cursor::mouse::Host {
        (&raw const crate::cursor::mouse::retired::reovim_mouse_host).cast()
    }

    pub unsafe fn mouse_control() -> *const crate::cursor::mouse::control::Host {
        &raw const crate::cursor::mouse::retired::reovim_mouse_control_host
    }

    pub unsafe fn ops() -> *const crate::value::operators::OpsHost {
        unsafe { (*normal_mode()).ops() }
    }

    pub unsafe fn register() -> *const crate::input::register::RegisterHost {
        &raw const crate::input::register::retired::reovim_register_host
    }

    pub unsafe fn state() -> *const crate::input::state::StateHost {
        crate::input::buffer::buffer_hf::state()
    }

    pub unsafe fn viewport() -> *const crate::cursor::viewport::Host {
        &raw const crate::cursor::viewport::retired::reovim_viewport_host
    }
}

pub mod value {
    pub use reovim_eval::value::*;

    // The private imports of `reovim_state::value` that the moved `use super::*` files rely on.
    use crate::garray::{self, ArrayHost, GArray};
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
