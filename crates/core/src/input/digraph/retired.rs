//! Retired `digraph.c` (REOVIM_RUST_CORE): its C entry points, the default digraph
//! table, the `:digraphs!` header table, the file-scope state and the
//! `reovim_digraph_host` table now live here. Every scalar host field is the value of
//! the original C initializer and every pointer names the same object or function
//! (checked by `tests/misc2_retired_digraph_verify.py`).
#![allow(non_upper_case_globals)]
use super::{Digraph, DigraphHost, Header};
use crate::{
    command::{commandline::CommandlineHost, lines::LineHost, ranges::Exarg},
    garray::{ArrayHost, GArray},
    input::{HistoryFunctionData, InputHost, buffer::BufferHost, mapping::MappingHost},
    value::{Value, ValueHost},
};
use core::{ffi::c_void, ptr};

mod table;
use table::{DEFAULT_COUNT, DIGRAPHDEFAULT};

// Declarations mirror the C prototypes; other modules spell some of the same symbols with
// other pointee types.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_ex_line_host: LineHost;
    static reovim_commandline_host: CommandlineHost;
    static reovim_input_buffer_host: BufferHost;
    static reovim_input_host: InputHost;
    static reovim_array_host: ArrayHost;
    static reovim_value_host: ValueHost;
    static reovim_mapping_host: MappingHost;
    static p_dg: i32;
    static mut no_mapping: i32;
    static mut allow_keys: i32;
    static cmdline_star: i32;
    static msg_col: i32;
    static e_number_exp: u8;
    static mut curbuf: *mut c_void;
    static mut p_enc: *mut u8;
    static mut p_cpo: *mut u8;
    static mut curwin: *mut c_void;
    static mut emsg_skip: i32;
    fn add_to_showcmd(c: i32) -> bool;
    fn source_runtime(name: *mut u8, flags: i32) -> i32;
    fn utf8proc_grapheme_break(first: i32, second: i32) -> bool;
}
// Only its address is taken (`source_getter_identity`); spelled like the other declarations.
unsafe extern "C-unwind" {
    fn getsourceline(c: i32, cookie: *mut c_void, indent: i32, concat: bool) -> *mut u8;
}

/// `K_BS` (`TERMCAP2KEY('k', 'b')`).
const K_BS: i32 = -25195;
/// `HLF_CM` and `HLF_8` of `hlf_T`.
const HLF_CM: i32 = 11;
const HLF_8: i32 = 1;
/// `offsetof(buf_T, …)` / `offsetof(win_T, w_buffer)` of the original initializer.
const B_KMAP_STATE: usize = 7856;
const B_KMAP_GA: usize = 7864;
const B_P_KEYMAP: usize = 10792;
const B_P_IMINSERT: usize = 7840;
const W_BUFFER: usize = 8;

/// `static garray_T user_digraphs = { 0, 0, (int)sizeof(digr_T), 10, NULL };`
static mut user_digraphs: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: size_of::<Digraph>() as i32,
    growsize: 10,
    data: ptr::null_mut(),
};
static mut reovim_digraph_backspaced: i32 = 0;
static mut reovim_digraph_last_character: i32 = 0;
static mut reovim_digraph_result: [u8; 3] = [0; 3];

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
struct Headers([Header; 27]);
// SAFETY: the table is immutable; its pointers name string literals.
unsafe impl Sync for Headers {}
macro_rules! headers {
    ($($start:ident $text:literal,)*) => {
        Headers([$(Header { start: $start, text: $text.as_ptr().cast() },)*
                 Header { start: 0xfffffff, text: ptr::null() }])
    };
}
static header_table: Headers = headers! {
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

// `static` C callbacks of the retired file, ported one to one. `_()` does not translate in
// this build (`ENABLE_LIBINTL=OFF`).
unsafe extern "C" fn reovim_keymap_line(eap: *mut c_void) -> *mut u8 {
    unsafe {
        let eap = eap.cast::<Exarg>();
        let getline: unsafe extern "C" fn(i32, *mut c_void, i32, bool) -> *mut u8 =
            core::mem::transmute((*eap).ea_getline);
        getline(0, (*eap).cookie, 0, true)
    }
}
unsafe extern "C" fn reovim_digraph_translate(text: *const u8) -> *const u8 {
    text
}

// SAFETY: the table is immutable; its pointers name process-lifetime objects.
unsafe impl Sync for DigraphHost {}

#[unsafe(no_mangle)]
pub static reovim_digraph_host: DigraphHost = DigraphHost {
    lines: &raw const reovim_ex_line_host,
    commandline: &raw const reovim_commandline_host,
    source_getter_identity: getsourceline as *const c_void,
    pair_break: utf8proc_grapheme_break,
    buffers: &raw const reovim_input_buffer_host,
    input: &raw const reovim_input_host,
    arrays: &raw const reovim_array_host,
    values: &raw const reovim_value_host,
    users: &raw mut user_digraphs,
    defaults: (&raw const DIGRAPHDEFAULT).cast(),
    default_bytes: size_of::<[Digraph; DEFAULT_COUNT]>(),
    headers: (&raw const header_table).cast(),
    enabled: &raw const p_dg,
    backspaced: &raw mut reovim_digraph_backspaced,
    last_character: &raw mut reovim_digraph_last_character,
    result_buffer: (&raw mut reovim_digraph_result).cast(),
    backspace_key: K_BS,
    no_mapping: &raw mut no_mapping,
    allow_keys: &raw mut allow_keys,
    command_stars: &raw const cmdline_star,
    message_column: &raw const msg_col,
    title_highlight: HLF_CM,
    special_highlight: HLF_8,
    two_character_error: c"E1214: Digraph must be just two characters: %s"
        .as_ptr()
        .cast(),
    one_character_error: c"E1215: Digraph must be one character: %s".as_ptr().cast(),
    list_error: c"E1216: digraph_setlist() argument must be a list of lists with two items"
        .as_ptr()
        .cast(),
    number_error: &raw const e_number_exp,
    custom_title: c"Custom".as_ptr().cast(),
    show_command: add_to_showcmd,
    translate: reovim_digraph_translate,
    mappings: &raw const reovim_mapping_host,
    current_buffer: (&raw mut curbuf).cast_const(),
    keymap_state_offset: B_KMAP_STATE,
    keymap_array_offset: B_KMAP_GA,
    keymap_option_offset: B_P_KEYMAP,
    encoding: (&raw mut p_enc).cast_const(),
    compatibility: &raw mut p_cpo,
    source_runtime,
    current_window: &raw mut curwin,
    window_buffer_offset: W_BUFFER,
    insert_mode_offset: B_P_IMINSERT,
    error_skip: &raw mut emsg_skip,
    next_line: reovim_keymap_line,
};

// C entry points of the retired file; each calls the Rust kernel with the table above.
macro_rules! entry {
    ($($name:ident => $kernel:ident($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {$(
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { super::$kernel($($arg,)* &raw const reovim_digraph_host) }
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
