//! Incremental replacements for Neovim's C core. The C ABI stays unchanged.

/// Steel builds put the Rust heap (Steel VM, compiler, startup image) on
/// mimalloc so pages freed after init go back to the OS. See
/// `docs/steel/m3-allocator.md`.
#[cfg(feature = "steel")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

pub mod allocation;
pub mod api;
pub mod arglist;
pub mod autocmd;
pub mod codec;
pub mod command;
pub mod completion;
pub mod decoration_diagnostic;
pub mod decoration_lifecycle;
pub mod decoration_provider;
mod diff;
mod environment;
pub mod event;
pub mod extmark;
pub(crate) mod ffi;
mod fileio;
mod filesystem;
pub mod fold;
pub mod format;
mod foundations;
pub mod fuzzy;
pub use reovim_base::grapheme;
pub mod grid;
pub mod hashtab;
pub mod highlight;
pub(crate) mod host_tables;
pub mod input;
pub use reovim_base::key_trace;
pub mod keycodes;
pub mod linematch;
mod logging;
pub mod lua;
pub mod maps;
pub mod marktree;
pub mod matches;
pub mod menu;
pub mod mpack;
pub mod options;
mod os_libcall;
mod os_proc;
#[cfg(unix)]
mod os_pty;
mod os_shell;
mod os_signal;
mod os_time;
#[cfg(windows)]
mod os_win_conpty;
#[cfg(windows)]
mod os_win_console;
#[cfg(windows)]
mod os_win_pty;
pub mod paths;
pub mod quickfix;
pub mod regex;
pub use reovim_base::render;
pub(crate) mod script;
pub mod search;
mod shada;
pub mod signs;
pub mod spell;
mod startup;
#[cfg(feature = "steel")]
pub(crate) mod steel;

// Upstream Ex IDs remain stable. Steel commands extend the end of the table.
const EX_COMMAND_COUNT: i32 = 557 + if cfg!(feature = "steel") { 3 } else { 0 };
pub mod text;
pub mod text_unicode;
pub use reovim_base::unicode;
pub use reovim_base::utf8;
pub use reovim_base::utf8proc;
mod version;

/// Hash a NUL-terminated Neovim dictionary key with the upstream algorithm.
///
/// # Safety
/// `key` must point to readable memory through its first NUL byte.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_hash(mut key: *const u8) -> usize {
    // SAFETY: the caller guarantees a readable NUL-terminated key.
    unsafe {
        let mut hash = *key as usize;
        if hash == 0 {
            return 0;
        }
        key = key.add(1);
        while *key != 0 {
            hash = hash.wrapping_mul(101).wrapping_add(*key as usize);
            key = key.add(1);
        }
        hash
    }
}

/// Hash exactly `len` bytes, including embedded NUL bytes.
///
/// # Safety
/// For nonzero `len`, `key` must point to at least `len` readable bytes in one
/// allocation. For zero `len`, no pointer is dereferenced.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_hash_len(key: *const u8, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    // SAFETY: the caller guarantees len readable bytes in the same allocation.
    unsafe {
        let bytes = std::slice::from_raw_parts(key, len);
        const BASE: usize = 101;
        let (groups, tail) = bytes.as_chunks::<4>();
        let mut hash = 0usize;
        for group in groups {
            let part = usize::from(group[0]) * BASE.pow(3)
                + usize::from(group[1]) * BASE.pow(2)
                + usize::from(group[2]) * BASE
                + usize::from(group[3]);
            hash = hash.wrapping_mul(BASE.pow(4)).wrapping_add(part);
        }
        for &byte in tail {
            hash = hash.wrapping_mul(BASE).wrapping_add(usize::from(byte));
        }
        hash
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nul_and_explicit_length_have_different_semantics() {
        let key = b"a\0b\0";
        unsafe {
            assert_eq!(reovim_hash_hash(key.as_ptr()), 97);
            assert_eq!(reovim_hash_hash_len(key.as_ptr(), 3), 989_595);
            assert_eq!(reovim_hash_hash_len(std::ptr::null(), 0), 0);
        }
    }

    #[test]
    fn bytes_are_unsigned_and_overflow_wraps() {
        let key = [255u8; 128];
        let expected = key
            .iter()
            .fold(0usize, |h, &b| h.wrapping_mul(101).wrapping_add(b as usize));
        unsafe {
            assert_eq!(reovim_hash_hash_len(key.as_ptr(), key.len()), expected);
        }
    }
}

pub mod garray;
pub mod value;
pub mod viml;

pub mod cursor;

pub mod syntax;

pub mod decoration;
pub mod decoration_retired;

pub mod highlight_group;

mod runtime;
pub(crate) mod runtime_rs;
pub mod screen;

pub mod ui;

pub mod compositor;

pub mod drawline;

pub mod statusline;

pub mod profile;
mod profile_retired;

pub mod ex_session;

pub mod ex_eval;

pub mod storage;

pub mod popupmenu;

pub mod message;

pub mod ui_client;

mod terminal;
mod terminfo;
mod tui;

mod upcall_checks;
mod upcall_checks_l8_l9;
pub(crate) mod upcalls;
pub(crate) mod upcalls_l8_l9;

pub mod tag;
