//! Retired `main.c` `EXTERN` globals (`REOVIM_RUST_CORE`) that still have Rust
//! readers (incl. build-generated option/ex/eval tables), with exact size, alignment, initial bytes, and pointer relocations.
#![allow(non_upper_case_globals, non_snake_case, dead_code)]

use crate::SyncCell;
use core::ffi::c_void;
#[cfg(windows)]
use core::sync::atomic::AtomicU8;
use core::sync::atomic::{AtomicBool, AtomicI16, AtomicI32, AtomicI64, AtomicPtr, AtomicU64};

#[repr(C, align(8))]
pub struct Align8<const N: usize>(pub [u8; N]);

#[unsafe(no_mangle)]
pub static Columns: AtomicI32 = AtomicI32::new(80);
pub static EVALARG_EVALUATE: SyncCell<Align8<32>> = SyncCell::new(Align8([
    1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
]));
#[unsafe(no_mangle)]
pub static Rows: AtomicI32 = AtomicI32::new(24);
#[unsafe(no_mangle)]
pub static State: AtomicI32 = AtomicI32::new(1);
#[unsafe(no_mangle)]
pub static cmdpreview: AtomicBool = AtomicBool::new(false);
/// The address of the current buffer, read and written by C: see [`crate::live_state`].
#[unsafe(no_mangle)]
pub static curbuf: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
/// The address of the current window, read and written by C: see [`crate::live_state`].
#[unsafe(no_mangle)]
pub static curwin: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
// The real `disptick_T` storage, exported for plugin `ffi.cdef` readers (statuscol.nvim).
#[unsafe(no_mangle)]
pub static display_tick: AtomicU64 = AtomicU64::new(0);
pub static empty_string_option: SyncCell<Align8<4>> = SyncCell::new(Align8([0; 4]));
/// Runtime counters reported by `nvim__stats()`.
#[repr(C)]
pub struct EditorStats {
    pub fsync: AtomicI64,
    pub redraw: AtomicI64,
    pub log_skip: AtomicI16,
}

pub static g_stats: EditorStats = EditorStats {
    fsync: AtomicI64::new(0),
    redraw: AtomicI64::new(0),
    log_skip: AtomicI16::new(0),
};
/// The address only: it is compared with that of the current window.
pub static last_cursormoved_win: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
pub static main_loop: SyncCell<Align8<1928>> = SyncCell::new(Align8([0; 1928]));
pub static msg_buf: SyncCell<Align8<480>> = SyncCell::new(Align8([0; 480]));
// The real `handle_T` storage, exported for plugin `ffi.cdef` readers (statuscol.nvim).
#[unsafe(no_mangle)]
pub static next_namespace_id: AtomicI32 = AtomicI32::new(1);
pub static nlua_global_refs: SyncCell<Align8<8>> = SyncCell::new(Align8([0; 8]));
#[unsafe(no_mangle)]
pub static no_mapping: AtomicI32 = AtomicI32::new(0);
pub static os_buf: SyncCell<Align8<4096>> = SyncCell::new(Align8([0; 4096]));
#[unsafe(no_mangle)]
pub static search_match_endcol: AtomicI32 = AtomicI32::new(0);
#[unsafe(no_mangle)]
pub static search_match_lines: AtomicI32 = AtomicI32::new(0);
/// Startup phase, a C `int` that test scripts read and set through LuaJIT's FFI; the editor uses
/// `editor_globals::starting()`.
#[unsafe(no_mangle)]
pub static starting: AtomicI32 = AtomicI32::new(2);
/// A C `bool` that test scripts set through LuaJIT's FFI: typed-ahead input counts as absent.
#[unsafe(no_mangle)]
pub static test_disable_char_avail: AtomicBool = AtomicBool::new(false);
#[unsafe(no_mangle)]
pub static textlock: AtomicI32 = AtomicI32::new(0);
// Exported for `ffi.cdef` readers: the locks for diffview-plus.nvim, the column for user configurations.
#[unsafe(no_mangle)]
pub static allbuf_lock: AtomicI32 = AtomicI32::new(0);
#[unsafe(no_mangle)]
pub static expr_map_lock: AtomicI32 = AtomicI32::new(0);
#[unsafe(no_mangle)]
pub static sc_col: AtomicI32 = AtomicI32::new(0);
pub static windowsVersion: Align8<22> = Align8([0; 22]);

#[cfg(windows)]
pub static p_ssl: AtomicI32 = AtomicI32::new(0);

#[cfg(windows)]
pub static p_csl: AtomicPtr<u8> = AtomicPtr::new(core::ptr::null_mut());

#[cfg(windows)]
pub static psepc: AtomicU8 = AtomicU8::new(b'\\');

#[cfg(windows)]
pub static psepcN: AtomicU8 = AtomicU8::new(b'/');

/// Live regex compile options key `(regexpengine, cpo_contains_l)` shared by
/// file-pattern and autocmd regex caches.
#[inline]
pub fn regex_compile_options_key() -> RegexCompileKey {
    use crate::live_state::{arabic_shaping, regexpengine};
    RegexCompileKey {
        engine: regexpengine() as i32,
        cpo_literal: crate::option_values::CPOPTIONS.has_flag(b'l'),
        arabic: arabic_shaping(),
        verbose: crate::option_values::VERBOSE.get() > 0,
    }
}

/// Options the regex compiler reads for every pattern. Two compiles of one pattern with equal
/// keys give equal programs, unless [`regex_program_embeds_state`] says otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct RegexCompileKey {
    /// `'regexpengine'`.
    pub engine: i32,
    /// `'cpoptions'` contains `l`.
    pub cpo_literal: bool,
    /// `'arabicshape'` without `'termbidi'`: lam and alef parse as one character.
    pub arabic: bool,
    /// `'verbose'`: a pattern that goes over to the other engine is told.
    pub verbose: bool,
}

static REGEX_PROGRAM_EMBEDS_STATE: AtomicBool = AtomicBool::new(false);

/// Whether the program the last `vim_regcomp` returned contains editor state outside
/// [`RegexCompileKey`]: the cursor (`\%.l`), the last substitute string (`~`), or members of an
/// option-defined class (`[[:keyword:]]` in the backtracking engine); or whether that compile gave
/// a message, which every use of the pattern has to give (`E864`, the other engine with
/// `'verbose'`). Such a program is right only for the call that compiled it, so nothing may keep it
/// for reuse.
#[inline]
pub fn regex_program_embeds_state() -> bool {
    REGEX_PROGRAM_EMBEDS_STATE.load(core::sync::atomic::Ordering::Relaxed)
}

/// Called by the regex compiler only.
#[inline]
pub fn set_regex_program_embeds_state(embeds: bool) {
    REGEX_PROGRAM_EMBEDS_STATE.store(embeds, core::sync::atomic::Ordering::Relaxed);
}
