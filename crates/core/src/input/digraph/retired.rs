//! Retired `digraph.c` (REOVIM_RUST_CORE): its C entry points, the default digraph
//! table, the `:digraphs!` header table, the file-scope state and the
//! `reovim_digraph_host` table now live here. Every scalar host field is the value of
//! the original C initializer and every pointer names the same object or function
//! (checked by `tests/misc2_retired_digraph_verify.py`).
#![allow(non_upper_case_globals)]
use super::{Digraph, Header};
pub(crate) use crate::command::ex_docmd_retired::reovim_commandline_host;
pub(super) use crate::command::ex_docmd_retired::reovim_ex_line_host;
pub(super) use crate::foundations::cmdhist_retired::reovim_input_host;
pub(super) use crate::foundations::garray_retired::reovim_array_host;
pub(crate) use crate::input::buffer::retired::reovim_input_buffer_host;
pub(crate) use crate::input::mapping::retired::reovim_mapping_host;
pub(super) use crate::runtime::retired::c_source_runtime as source_runtime;
pub(super) use crate::value::normal_mode::retired::entry_add_to_showcmd as add_to_showcmd;
pub(super) use crate::value::typval_retired::reovim_value_host;
use crate::{command::ranges::Exarg, garray::GArray, input::HistoryFunctionData, value::Value};
use core::{ffi::c_void, ptr};

mod table;
pub(super) use table::{DEFAULT_COUNT, DIGRAPHDEFAULT};

// Declarations mirror the C prototypes; other modules spell some of the same symbols with
// other pointee types.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    pub(super) fn utf8proc_grapheme_break(first: i32, second: i32) -> bool;
}

#[inline]
pub(super) fn p_dg_ptr() -> *const i32 {
    (&raw const crate::startup::globals_retired::p_dg).cast()
}
#[inline]
pub(super) fn no_mapping_ptr() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::no_mapping).cast()
}
#[inline]
pub(super) fn allow_keys_ptr() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::allow_keys).cast()
}
#[inline]
pub(super) fn cmdline_star_ptr() -> *const i32 {
    (&raw const crate::startup::globals_retired::cmdline_star).cast()
}
#[inline]
pub(super) fn msg_col_ptr() -> *const i32 {
    (&raw const crate::startup::globals_retired::msg_col).cast()
}
#[inline]
pub(super) fn e_number_exp_ptr() -> *const u8 {
    (&raw const crate::startup::globals_retired::e_number_exp).cast()
}
#[inline]
pub(super) fn curbuf_ptr() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::curbuf).cast()
}
#[inline]
pub(super) fn p_enc_ptr() -> *mut *mut u8 {
    (&raw mut crate::startup::globals_retired::p_enc).cast()
}
#[inline]
pub(super) fn p_cpo_ptr() -> *mut *mut u8 {
    (&raw mut crate::startup::globals_retired::p_cpo).cast()
}
#[inline]
pub(super) fn curwin_ptr() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::curwin).cast()
}
#[inline]
pub(super) fn emsg_skip_ptr() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::emsg_skip).cast()
}
// Only its address is taken (`source_getter_identity`); spelled like the other declarations.
unsafe extern "C-unwind" {
    pub(super) fn getsourceline(c: i32, cookie: *mut c_void, indent: i32, concat: bool) -> *mut u8;
}

/// `K_BS` (`TERMCAP2KEY('k', 'b')`).
pub(super) const K_BS: i32 = -25195;
/// `HLF_CM` and `HLF_8` of `hlf_T`.
pub(super) const HLF_CM: i32 = 11;
pub(super) const HLF_8: i32 = 1;
/// `offsetof(buf_T, …)` / `offsetof(win_T, w_buffer)` of the original initializer.
pub(super) const B_KMAP_STATE: usize = 7856;
pub(super) const B_KMAP_GA: usize = 7864;
pub(super) const B_P_KEYMAP: usize = 10792;
pub(super) const B_P_IMINSERT: usize = 7840;
pub(super) const W_BUFFER: usize = 8;

/// `static garray_T user_digraphs = { 0, 0, (int)sizeof(digr_T), 10, NULL };`
pub(super) static mut user_digraphs: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: size_of::<Digraph>() as i32,
    growsize: 10,
    data: ptr::null_mut(),
};
pub(super) static mut reovim_digraph_backspaced: i32 = 0;
pub(super) static mut reovim_digraph_last_character: i32 = 0;
pub(super) static mut reovim_digraph_result: [u8; 3] = [0; 3];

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

/// `header_table[]`; its texts are only read.
#[repr(transparent)]
pub(super) struct Headers([Header; 27]);
// SAFETY: all pointers point to static byte literals.
unsafe impl Sync for Headers {}

macro_rules! headers {
    ($($start:ident $text:literal,)*) => {
        Headers([
            $(Header { start: $start, text: $text.as_ptr().cast() },)*
            Header { start: 0x0010_ffff, text: ptr::null() },
        ])
    };
}
pub(super) static header_table: Headers = headers! {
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

pub(super) unsafe fn reovim_keymap_line(eap: *mut c_void) -> *mut u8 {
    unsafe {
        let eap = eap.cast::<Exarg>();
        let getline: unsafe extern "C" fn(i32, *mut c_void, i32, bool) -> *mut u8 =
            core::mem::transmute((*eap).ea_getline);
        getline(0, (*eap).cookie, 0, true)
    }
}
pub(super) unsafe fn reovim_digraph_translate(text: *const u8) -> *const u8 {
    text
}
// C entry points of the retired file; each calls the Rust kernel with the table above.
macro_rules! entry {
    ($($name:ident => $kernel:ident($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {$(
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { super::$kernel($($arg),*) }
        }
    )*};
}
entry! {
    do_digraph => reovim_do_digraph(c: i32) -> i32;
    get_digraph_for_char => reovim_get_digraph_for_char(val_arg: i32) -> *mut u8;
    get_digraph => reovim_get_digraph(cmdline: bool) -> i32;
    digraph_get => reovim_digraph_get(char1: i32, char2: i32, meta_char: bool) -> i32;
    check_digraph_chars_valid => reovim_check_digraph_chars_valid(char1: i32, char2: i32)
        -> bool;
    putdigraph => reovim_putdigraph(str: *mut u8) -> ();
    listdigraphs => reovim_listdigraphs(use_headers: bool) -> ();
    digraph_getlist_common => reovim_digraph_getlist_common(list_all: bool, rettv: *mut Value)
        -> ();
    f_digraph_get => reovim_f_digraph_get(argvars: *mut Value, rettv: *mut Value,
        fptr: HistoryFunctionData) -> ();
    f_digraph_getlist => reovim_f_digraph_getlist(argvars: *mut Value, rettv: *mut Value,
        fptr: HistoryFunctionData) -> ();
    f_digraph_set => reovim_f_digraph_set(argvars: *mut Value, rettv: *mut Value,
        fptr: HistoryFunctionData) -> ();
    f_digraph_setlist => reovim_f_digraph_setlist(argvars: *mut Value, rettv: *mut Value,
        fptr: HistoryFunctionData) -> ();
    keymap_init => reovim_keymap_init() -> *mut u8;
    ex_loadkeymap => reovim_ex_loadkeymap(eap: *mut c_void) -> ();
    keymap_ga_clear => reovim_keymap_ga_clear(kmap_ga: *mut GArray) -> ();
    get_keymap_str => reovim_get_keymap_str(wp: *mut c_void, fmt: *mut u8, buf: *mut u8,
        len: i32) -> i32;
}

#[unsafe(no_mangle)]
pub static reovim_digraph_host: u8 = 0;
