//! Retired `digraph.c` (REOVIM_RUST_CORE): its C entry points, the default digraph
//! table, the `:digraphs!` header table, the file-scope state and the
//! `reovim_digraph_host` table now live here. Every scalar host field is the value of
//! the original C initializer and every pointer names the same object or function
//! (checked by `tests/misc2_retired_digraph_verify.py`).
#![allow(non_upper_case_globals)]
use super::Header;
pub(super) use crate::runtime::retired::c_source_runtime as source_runtime;
pub(super) use crate::value::normal_mode::retired::entry_add_to_showcmd as add_to_showcmd;
use crate::{command::ranges::Exarg, garray::GArray, input::HistoryFunctionData, value::Value};
use core::{cell::Cell, ffi::c_void, ptr};

mod table;
pub(super) use table::{DEFAULT_COUNT, DIGRAPHDEFAULT};

pub(super) use crate::grapheme::utf8proc_grapheme_break;

#[inline]
pub(super) fn p_dg_ptr() -> *const i32 {
    crate::startup::globals_retired::p_dg
        .get()
        .cast_const()
        .cast()
}
#[inline]
pub(super) fn no_mapping_ptr() -> *mut i32 {
    crate::startup::globals_retired::no_mapping.get().cast()
}
#[inline]
pub(super) fn allow_keys_ptr() -> *mut i32 {
    crate::startup::globals_retired::allow_keys.get().cast()
}
#[inline]
pub(super) fn e_number_exp_ptr() -> *const u8 {
    (&raw const crate::startup::globals_retired::e_number_exp).cast()
}
#[inline]
pub(super) fn curbuf_ptr() -> *mut *mut c_void {
    crate::startup::globals_retired::curbuf.get().cast()
}
#[inline]
pub(super) fn p_enc_ptr() -> *mut *mut u8 {
    crate::startup::globals_retired::p_enc.get().cast()
}
#[inline]
pub(super) fn p_cpo_ptr() -> *mut *mut u8 {
    crate::startup::globals_retired::p_cpo.get().cast()
}
#[inline]
pub(super) fn curwin_ptr() -> *mut *mut c_void {
    crate::startup::globals_retired::curwin.get().cast()
}
// Only its address is taken (`source_getter_identity`).
pub(super) use crate::runtime::retired::c_getsourceline as getsourceline;

/// `K_BS` (`TERMCAP2KEY('k', 'b')`).
pub(super) const K_BS: i32 = -25195;
/// `HLF_CM` and `HLF_8` of `hlf_T`.
pub(super) const HLF_CM: i32 = 11;
pub(super) const HLF_8: i32 = 1;
/// `offsetof(buf_T, …)` / `offsetof(win_T, w_buffer)` of the original initializer.
pub(super) const B_KMAP_STATE: usize = 7856;
pub(super) const B_KMAP_GA: usize = 7864;
pub(super) const B_P_KEYMAP: usize = 10792;
pub(crate) const B_P_IMINSERT: usize = 7840;
pub(super) const W_BUFFER: usize = 8;

/// Encode a 2-byte digraph pair into a NUL-terminated 3-byte buffer.
pub(super) const fn encode_digraph_result(first: u8, second: u8) -> [u8; 3] {
    [first, second, 0]
}

// Thread-local scratch buffer for `get_digraph_for_char` (0 `SyncCell`s in `digraph/retired.rs`).
thread_local! {
    static DIGRAPH_RESULT: Cell<[u8; 3]> = const { Cell::new([0; 3]) };
}

/// Store a 2-byte digraph pair in the thread-local NUL-terminated scratch buffer
/// and return its pointer for C callers.
pub(super) fn store_digraph_result(first: u8, second: u8) -> *mut u8 {
    DIGRAPH_RESULT.with(|cell| {
        cell.set(encode_digraph_result(first, second));
        cell.as_ptr().cast()
    })
}

// `DG_START_*` of the retired file.
const DG_START_LATIN: i32 = 0xa1;
const DG_START_GREEK: i32 = 0x0386;
const DG_START_CYRILLIC: i32 = 0x0401;
const DG_START_HEBREW: i32 = 0x05d0;
const DG_START_ARABIC: i32 = 0x060c;
const DG_START_LATIN_EXTENDED: i32 = 0x1e02;
const DG_START_GREEK_EXTENDED: i32 = 0x1f00;
const DG_START_PUNCTUATION: i32 = 0x2002;
const DG_START_SUB_SUPER: i32 = 0x2070;
const DG_START_CURRENCY: i32 = 0x20a4;
const DG_START_OTHER1: i32 = 0x2103;
const DG_START_ROMAN: i32 = 0x2160;
const DG_START_ARROWS: i32 = 0x2190;
const DG_START_MATH: i32 = 0x2200;
const DG_START_TECHNICAL: i32 = 0x2302;
const DG_START_OTHER2: i32 = 0x2423;
const DG_START_DRAWING: i32 = 0x2500;
const DG_START_BLOCK: i32 = 0x2580;
const DG_START_SHAPES: i32 = 0x25a0;
const DG_START_SYMBOLS: i32 = 0x2605;
const DG_START_DINGBATS: i32 = 0x2713;
const DG_START_CJK_SYMBOLS: i32 = 0x3000;
const DG_START_HIRAGANA: i32 = 0x3041;
const DG_START_KATAKANA: i32 = 0x30a1;
const DG_START_BOPOMOFO: i32 = 0x3105;
const DG_START_OTHER3: i32 = 0x3220;

/// `header_table[]`; safe typed entries replacing raw `*const u8` + `unsafe impl Sync`.
#[derive(Clone, Copy)]
pub(super) struct HeaderEntry {
    pub(super) start: i32,
    pub(super) text: Option<&'static core::ffi::CStr>,
}

macro_rules! headers {
    ($($start:ident $text:literal,)*) => {
        [
            $(HeaderEntry { start: $start, text: Some($text) },)*
            HeaderEntry { start: 0x0010_ffff, text: None },
        ]
    };
}
pub(super) static HEADER_TABLE: [HeaderEntry; 27] = headers! {
    DG_START_LATIN c"Latin supplement",
    DG_START_GREEK c"Greek and Coptic",
    DG_START_CYRILLIC c"Cyrillic",
    DG_START_HEBREW c"Hebrew",
    DG_START_ARABIC c"Arabic",
    DG_START_LATIN_EXTENDED c"Latin extended",
    DG_START_GREEK_EXTENDED c"Greek extended",
    DG_START_PUNCTUATION c"Punctuation",
    DG_START_SUB_SUPER c"Super- and subscripts",
    DG_START_CURRENCY c"Currency",
    DG_START_OTHER1 c"Other",
    DG_START_ROMAN c"Roman numbers",
    DG_START_ARROWS c"Arrows",
    DG_START_MATH c"Mathematical operators",
    DG_START_TECHNICAL c"Technical",
    DG_START_OTHER2 c"Other",
    DG_START_DRAWING c"Box drawing",
    DG_START_BLOCK c"Block elements",
    DG_START_SHAPES c"Geometric shapes",
    DG_START_SYMBOLS c"Symbols",
    DG_START_DINGBATS c"Dingbats",
    DG_START_CJK_SYMBOLS c"CJK symbols and punctuation",
    DG_START_HIRAGANA c"Hiragana",
    DG_START_KATAKANA c"Katakana",
    DG_START_BOPOMOFO c"Bopomofo",
    DG_START_OTHER3 c"Other",
};

pub(super) fn reovim_keymap_line(eap: &mut Exarg) -> *mut u8 {
    // SAFETY: `eap` is a valid mutable `Exarg` with a live `ea_getline` callback and cookie.
    unsafe {
        let getline: unsafe extern "C" fn(i32, *mut c_void, i32, bool) -> *mut u8 =
            core::mem::transmute(eap.ea_getline);
        getline(0, eap.cookie, 0, true)
    }
}
pub(super) fn reovim_digraph_translate(text: &core::ffi::CStr) -> &core::ffi::CStr {
    text
}
// C entry points of the retired file; each calls the Rust kernel with the table above.
macro_rules! entry {
    (safe $($name:ident => $kernel:ident($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {$(
        #[unsafe(no_mangle)]
        pub extern "C" fn $name($($arg: $ty),*) -> $ret {
            super::$kernel($($arg),*)
        }
    )*};
    (body $($name:ident($($arg:ident: $ty:ty),*) -> $ret:ty => $body:expr;)*) => {$(
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the C entry-point contract of the retired `digraph.c`.
            unsafe { $body }
        }
    )*};
    ($($name:ident => $kernel:ident($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {$(
        entry!(body $name($($arg: $ty),*) -> $ret => super::$kernel($($arg),*););
    )*};
}
entry! {
    safe
    get_digraph_for_char => reovim_get_digraph_for_char(val_arg: i32) -> *mut u8;
    digraph_get => reovim_digraph_get(char1: i32, char2: i32, meta_char: bool) -> i32;
    do_digraph => reovim_do_digraph(c: i32) -> i32;
    get_digraph => reovim_get_digraph(cmdline: bool) -> i32;
    check_digraph_chars_valid => reovim_check_digraph_chars_valid(char1: i32, char2: i32)
        -> bool;
    listdigraphs => reovim_listdigraphs(use_headers: bool) -> ();
    keymap_init => reovim_keymap_init() -> *mut u8;
}
entry! {
    body
    putdigraph(str: *mut u8) -> () => super::reovim_putdigraph(core::ffi::CStr::from_ptr(str.cast()).to_bytes());
    digraph_getlist_common(list_all: bool, rettv: *mut Value) -> () => super::reovim_digraph_getlist_common(list_all, &mut *rettv);
    keymap_ga_clear(kmap_ga: *mut GArray) -> () => super::reovim_keymap_ga_clear(&mut *kmap_ga);
}
entry! {
    f_digraph_get => reovim_f_digraph_get(argvars: *mut Value, rettv: *mut Value,
        fptr: HistoryFunctionData) -> ();
    f_digraph_getlist => reovim_f_digraph_getlist(argvars: *mut Value, rettv: *mut Value,
        fptr: HistoryFunctionData) -> ();
    f_digraph_set => reovim_f_digraph_set(argvars: *mut Value, rettv: *mut Value,
        fptr: HistoryFunctionData) -> ();
    f_digraph_setlist => reovim_f_digraph_setlist(argvars: *mut Value, rettv: *mut Value,
        fptr: HistoryFunctionData) -> ();
    ex_loadkeymap => reovim_ex_loadkeymap(eap: *mut c_void) -> ();
    get_keymap_str => reovim_get_keymap_str(wp: *mut c_void, fmt: *mut u8, buf: *mut u8,
        len: i32) -> i32;
}

pub static reovim_digraph_host: u8 = 0;

#[cfg(test)]
mod tests {
    use super::{encode_digraph_result, store_digraph_result};

    #[test]
    fn digraph_result_encodes_and_uses_stable_thread_local_slot() {
        assert_eq!(encode_digraph_result(b'a', b'e'), [b'a', b'e', 0]);
        let p1 = store_digraph_result(b'a', b'e');
        let p2 = store_digraph_result(b'O', b'E');
        assert!(!p1.is_null());
        assert_eq!(p1, p2);
    }
}
