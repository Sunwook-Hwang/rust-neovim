//! Incremental replacements for Neovim's C core. The C ABI stays unchanged.
#![allow(clippy::missing_safety_doc)]

pub use memchr;
pub use reovim_base::allocation;

/// Allocates `size` bytes via `xmalloc` and returns a `*mut u8` pointer.
///
/// # Safety
/// Delegates to the editor allocator; caller owns the returned buffer and must free it with `xfree`.
pub unsafe extern "C" fn xmalloc_u8(size: usize) -> *mut u8 {
    allocation::xmalloc(size).cast()
}
pub mod autocmd_facade;
pub use autocmd_facade as autocmd;
pub use reovim_base::codec;
pub mod completion_facade;
pub use completion_facade as completion;
pub mod decoration_provider;
pub mod environment;
pub mod event;
#[path = "../../state/src/event_multiqueue.rs"]
pub mod event_multiqueue;
#[path = "../../state/src/typed_refs.rs"]
pub mod typed_refs;
pub use typed_refs::{BufferRef, WindowRef};
pub mod ffi;
pub mod fileio;
pub mod filesystem;
pub mod format;
pub mod foundations;
pub use reovim_base::grapheme;
pub use reovim_base::hashtab;
pub mod highlight;
pub mod host_tables;
pub use reovim_base::key_trace;
pub use reovim_base::keycodes;
pub use reovim_storage::linematch;
pub mod key_lines;
pub mod logging;
pub use reovim_base::maps;
pub use reovim_storage::marktree;
pub mod mpack;
pub mod options_facade;
pub use options_facade as options;
pub mod os_libcall;
pub mod os_proc;
pub mod os_shell;
pub mod os_signal;
pub mod os_time;
#[cfg(windows)]
pub mod os_win_conpty;
#[cfg(windows)]
pub mod os_win_console;
pub mod paths;
pub mod regex;
pub use reovim_base::render;
pub mod script;
pub mod search;
pub mod spell;
pub mod startup;

pub const EX_COMMAND_COUNT: i32 = 557;
pub mod text;
pub use reovim_base::text_unicode;
pub use reovim_base::unicode;
pub use reovim_base::utf8;
pub use reovim_base::utf8proc;

pub use reovim_base::garray;
pub mod value;

pub mod decoration;
pub use reovim_storage::diff_engine;

pub mod runtime_facade;
pub use runtime_facade as runtime;
pub mod runtime_rs;

pub mod builtin_definitions;
pub mod ex_cmds_table;

pub mod storage;

pub mod message;

/// Safe zero/empty default for `cfg(test)` link-stub return values, replacing `mem::zeroed()`.
#[cfg(test)]
pub(crate) trait StubDefault {
    fn stub_default() -> Self;
}

#[cfg(test)]
impl StubDefault for () {
    fn stub_default() -> Self {}
}
#[cfg(test)]
impl StubDefault for bool {
    fn stub_default() -> Self {
        false
    }
}
#[cfg(test)]
impl StubDefault for i32 {
    fn stub_default() -> Self {
        0
    }
}
#[cfg(test)]
impl StubDefault for i64 {
    fn stub_default() -> Self {
        0
    }
}
#[cfg(test)]
impl StubDefault for u32 {
    fn stub_default() -> Self {
        0
    }
}
#[cfg(test)]
impl StubDefault for usize {
    fn stub_default() -> Self {
        0
    }
}
#[cfg(test)]
impl<T> StubDefault for *const T {
    fn stub_default() -> Self {
        core::ptr::null()
    }
}
#[cfg(test)]
impl<T> StubDefault for *mut T {
    fn stub_default() -> Self {
        core::ptr::null_mut()
    }
}
#[cfg(test)]
impl StubDefault for crate::value::abi_types::BlockSpan {
    fn stub_default() -> Self {
        Self::default()
    }
}
#[cfg(test)]
impl StubDefault for reovim_base::MarkView {
    fn stub_default() -> Self {
        Self {
            top_offset: 0,
            skipcol: 0,
        }
    }
}
#[cfg(test)]
impl StubDefault for crate::script::api_object::ApiObject {
    fn stub_default() -> Self {
        Self {
            kind: 0,
            data: crate::script::api_object::ApiData { integer: 0 },
        }
    }
}
#[cfg(test)]
impl StubDefault for crate::script::api_object::ApiArray {
    fn stub_default() -> Self {
        Self {
            size: 0,
            capacity: 0,
            items: core::ptr::null_mut(),
        }
    }
}
#[cfg(test)]
impl StubDefault for crate::script::api_object::ApiDict {
    fn stub_default() -> Self {
        Self {
            size: 0,
            capacity: 0,
            items: core::ptr::null_mut(),
        }
    }
}

/// Defines `cfg(test)` link stubs for upcalls whose real definitions live in upper crates, so
/// `cargo test -p reovim-state` links. A stub returns the safe empty value of its return type; a
/// `singleton` stub returns a pointer to its own zeroed cell, like the real singleton accessors.
#[cfg(test)]
macro_rules! upcall_link_test_stubs {
    (singleton $($n:ident() -> *mut $t:ty;)*) => {$(
        #[unsafe(export_name = stringify!($n))]
        pub(crate) unsafe extern "C-unwind" fn $n() -> *mut $t {
            static CELL: reovim_base::SyncCell<[u64; 8]> = reovim_base::SyncCell::new([0; 8]);
            CELL.get().cast()
        }
    )*};
    (safe: $($n:ident($($t:ty),*) $(-> $r:ty)?;)*) => {$(
        #[unsafe(export_name = stringify!($n))]
        #[allow(non_snake_case)]
        pub(crate) extern "C-unwind" fn $n($(_: $t),*) $(-> $r)? {
            crate::StubDefault::stub_default()
        }
    )*};
    ($($n:ident($($t:ty),*) $(-> $r:ty)?;)*) => {$(
        #[unsafe(export_name = stringify!($n))]
        #[allow(non_snake_case)]
        pub(crate) unsafe extern "C-unwind" fn $n($(_: $t),*) $(-> $r)? {
            crate::StubDefault::stub_default()
        }
    )*};
}
#[cfg(test)]
pub(crate) use upcall_link_test_stubs;

pub mod option_callbacks;
mod upcall_checks_l2;
mod upcall_checks_l2_storage;
mod upcall_checks_l3;
pub mod upcall_exports_l0;
pub mod upcall_exports_l2;
pub mod upcall_exports_l3;
pub mod upcall_exports_l4;
pub mod upcalls;
pub mod upcalls_events;
pub mod upcalls_features;
pub mod upcalls_l2;
pub mod upcalls_l2_storage;
pub mod upcalls_l3;
pub mod upcalls_l4_display;
pub mod upcalls_l4_eval;
pub mod upcalls_l5_cursor;
pub mod upcalls_l5_edit;
pub mod upcalls_l5_input;
pub mod upcalls_l6_api;
pub mod upcalls_l6_grid;
pub mod upcalls_l6_screen;
pub mod upcalls_l6_ui;
pub mod upcalls_l8_l9;
pub mod upcalls_options;
pub mod upcalls_runtime;

include!(concat!(env!("OUT_DIR"), "/nvim_version.rs"));

pub const RVI_VERSION_CSTR: &[u8] = concat!("rvim ", env!("RVI_VERSION"), "\0").as_bytes();

/// The entry of a higher crate that the text crate calls and the unit tests here link.
#[cfg(test)]
mod test_stubs {
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_do_in_runtimepath(
        _: &core::ffi::CStr,
        _: i32,
        _: &mut dyn FnMut(&[&core::ffi::CStr], bool),
    ) -> i32 {
        0
    }
}
