//! Retired `spell.c`, `spellfile.c`, and `spellsuggest.c` (`REOVIM_RUST_CORE`):
//! all 58 C entry points, all 7 exported C globals, the 2 C-facing spell host
//! tables (`NavigationHost`, `WordListHost`), and their static callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case)]

use super::{
    builder,
    characters::{self, OFF_B_P_SPL, OFF_W_S, Table},
    commands, dictionary, file_read, language, lookup,
    models::Slang,
    navigation::{self, NavigationHost},
    output, phonetic, sugfile, suggest_command, suggest_drive, sugload,
    wordlist::{self, WordListHost},
};
pub(super) use crate::storage::{
    change::retired::reovim_storage_change_host, undo::retired::reovim_storage_undo_host,
};
use crate::{
    arglist::retired::get_arglist_exp,
    command::ranges::Exarg,
    decoration::ApiString,
    environment::home::home_replace_c,
    fileio::retired::c_buf_reload as buf_reload,
    garray::{GArray, string_len},
    hashtab::HashHost,
    message::{
        emsg, reovim_give_warning, reovim_msg, reovim_msg_clr_eos, reovim_msg_outtrans_long,
        reovim_msg_puts, reovim_msg_start, reovim_verbose_enter, reovim_verbose_leave,
    },
    options::OptionHost,
    startup::globals_retired,
    storage::{
        buffer::Host as BufferHost,
        buffer_retired::{
            buflist_findname_exp as buffer_findname_exp,
            reovim_storage_buffer_host as storage_buffer_host_raw,
        },
        memline::{
            Host as MemlineHost,
            lifecycle::LifecycleHost,
            native::{
                REOVIM_MEMLINE_HOST, REOVIM_STORAGE_LIFECYCLE_HOST, ml_get_buf as memline_get_buf,
                ml_get_buf_len,
            },
        },
        undo::retired::entry_bufIsChanged as bufIsChanged,
    },
    value::{
        expression::evaluator::vars::retired::{entry_eval_spell_expr, entry_get_spellword},
        mbyte::{self, Conversion},
        normal_mode::NormalHost,
        typval_retired::entry_tv_list_unref,
        window::{WindowHost, eval_retired::REOVIM_WINDOW_HOST},
    },
};
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr,
};

#[repr(C)]
struct OptVal {
    kind: i32,
    data: ApiString,
}

pub(super) use crate::autocmd::retired::reovim_autocmd_dispatch_host;
pub(super) use crate::command::ex_cmds_retired::reovim_printing_host;
pub(super) use crate::command::ex_docmd_retired::reovim_ex_service_host;
pub(super) use crate::decoration_provider::reovim_message_core_host;
pub(super) use crate::foundations::memory_retired::reovim_allocation_host;
pub(super) use crate::input::complete::retired::reovim_complete_host;
pub(super) use crate::input::os::retired::reovim_os_input_host;
pub(super) use crate::regex::reovim_regex_boundary_host;
pub(super) use crate::screen::retired::reovim_screen_host;
pub(super) use crate::search::patterns::retired::reovim_search_host;
pub(super) use crate::syntax::reovim_syntax_host;
pub(super) use crate::value::expression::text::retired::reovim_text_host;
pub(super) use crate::value::mbyte::retired::{reovim_mbyte_host, reovim_unicode_property};
pub(super) use crate::value::typval_retired::reovim_value_host;

#[inline]
pub(super) fn storage_buffer_host() -> *const BufferHost {
    (&raw const storage_buffer_host_raw).cast()
}
#[inline]
pub(super) fn option_host() -> &'static OptionHost {
    unsafe { &reovim_option_host }
}
#[inline]
pub(super) fn hash_host() -> &'static HashHost {
    unsafe { &reovim_hash_host }
}
#[inline]
pub(super) fn storage_lifecycle_host() -> &'static LifecycleHost {
    &REOVIM_STORAGE_LIFECYCLE_HOST.0
}
#[inline]
pub(super) fn window_host() -> &'static WindowHost {
    &REOVIM_WINDOW_HOST.0
}
#[inline]
pub(super) fn memline_host() -> &'static MemlineHost {
    &REOVIM_MEMLINE_HOST.0
}

macro_rules! global_ptr {
    ($fn_name:ident, $sym:ident, $ty:ty) => {
        #[inline]
        pub(super) fn $fn_name() -> *mut $ty {
            (&raw mut globals_retired::$sym).cast()
        }
    };
}
global_ptr!(curwin_ptr, curwin, *mut c_void);
global_ptr!(curbuf_ptr, curbuf, *mut c_void);
global_ptr!(firstbuf_ptr, firstbuf, *mut c_void);
global_ptr!(firstwin_ptr, firstwin, *mut c_void);
global_ptr!(p_enc_ptr, p_enc, *mut u8);
global_ptr!(p_arshape_ptr, p_arshape, i32);
global_ptr!(p_tbidi_ptr, p_tbidi, i32);
global_ptr!(p_ws_ptr, p_ws, i32);
global_ptr!(p_verbose_ptr, p_verbose, i64);
global_ptr!(p_msm_ptr, p_msm, *mut u8);
global_ptr!(p_sps_ptr, p_sps, *mut u8);
global_ptr!(starting_ptr, starting, i32);
global_ptr!(got_int_ptr, got_int, bool);
global_ptr!(iobuff_ptr, IObuff, u8);

#[inline]
unsafe fn give_warning(text: *const c_char, highlight: bool, history: bool) {
    unsafe {
        reovim_give_warning(
            text.cast(),
            highlight,
            history,
            &raw const reovim_message_core_host,
        )
    }
}
#[inline]
pub(super) unsafe fn verbose_enter() {
    unsafe { reovim_verbose_enter(&raw const reovim_message_core_host) }
}
#[inline]
pub(super) unsafe fn verbose_leave() {
    unsafe { reovim_verbose_leave(&raw const reovim_message_core_host) }
}
#[inline]
unsafe fn msg(s: *const u8, hl_id: i32) -> bool {
    unsafe { reovim_msg(s, hl_id, &raw const reovim_message_core_host) }
}
#[inline]
unsafe fn msg_start() {
    unsafe { reovim_msg_start(&raw const reovim_message_core_host) }
}
#[inline]
unsafe fn msg_puts(text: *const u8) {
    unsafe { reovim_msg_puts(text, &raw const reovim_message_core_host) }
}
#[inline]
unsafe fn msg_clr_eos() {
    unsafe { reovim_msg_clr_eos(&raw const reovim_message_core_host) }
}
#[inline]
unsafe fn msg_outtrans_long(text: *const u8, attr: i32) {
    unsafe { reovim_msg_outtrans_long(text, attr, &raw const reovim_message_core_host) }
}
#[inline]
unsafe fn ml_get_buf(buf: *mut c_void, lnum: i32) -> *const u8 {
    unsafe { memline_get_buf(buf, lnum).cast_const() }
}
#[inline]
unsafe fn eval_spell_expr(badword: *mut u8, expr: *mut u8) -> *mut c_void {
    unsafe { entry_eval_spell_expr(badword.cast_const(), expr).cast() }
}
#[inline]
unsafe fn get_spellword(list: *mut c_void, pp: *mut *const u8) -> i32 {
    unsafe { entry_get_spellword(list.cast(), pp) }
}
#[inline]
unsafe fn tv_list_unref(list: *mut c_void) {
    unsafe { entry_tv_list_unref(list.cast()) }
}
#[inline]
unsafe fn buflist_findname_exp(fname: *const u8) -> *mut c_void {
    unsafe { buffer_findname_exp(fname.cast_mut()) }
}
#[inline]
unsafe fn home_replace(
    buf: *mut c_void,
    src: *const u8,
    dst: *mut u8,
    len: usize,
    one: bool,
) -> usize {
    unsafe { home_replace_c(buf.cast_const(), src, dst, len, one) }
}

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_option_host: OptionHost;
    static reovim_hash_host: HashHost;
    pub(super) static reovim_normal_mode_host: NormalHost;
    pub(crate) static mut curwin: *mut c_void;
    pub(super) static hash_removed: u8;
    fn set_option_value_give_err(index: i32, value: OptVal, flags: i32);
    // External utf8proc / libc callbacks.
    pub(super) fn utf8proc_grapheme_break_stateful(c1: i32, c2: i32, state: *mut i32) -> bool;
    pub(super) fn utf8proc_decompose_char(
        codepoint: i32,
        dst: *mut i32,
        bufsize: isize,
        options: i32,
        last_boundclass: *mut i32,
    ) -> isize;
    fn strerror(errnum: c_int) -> *const c_char;
}

// Constants verified against macOS arm64 Neovim C headers.
pub(super) const IOSIZE: usize = 1025;
const MAXPATHL: usize = 4096;
pub(super) const UTF8PROC_CASEFOLD: i32 = 1024;
pub(super) const OPT_SPO_FLAG_CAMEL: u32 = 1;
pub(super) const OPT_SPO_FLAG_NOPLAINBUFFER: u32 = 2;
pub(crate) const HLF_SPB: i32 = 37;
pub(crate) const HLF_SPC: i32 = 38;
pub(crate) const HLF_SPR: i32 = 39;
pub(crate) const HLF_SPL: i32 = 40;
pub(super) const HLF_COUNT: i32 = 76;
pub(super) const EVENT_SPELLFILEMISSING: i32 = 106;
pub(super) const UPD_NOT_VALID: i32 = 40;
pub(super) const OPT_SPELLLANG: i32 = 286;
pub(super) const OPT_SPELL: i32 = 283;
const OPT_SPELLFILE: i32 = 285;
const OPT_LOCAL: i32 = 2;
const OPT_VAL_STRING: i32 = 2;
pub(super) const PFX_FLAGS: i32 = -256;
pub(super) const WFP_NC: i32 = 2;
pub(super) const WFP_UP: i32 = 4;
pub(super) const WFP_COMPPERMIT: i32 = 8;
pub(super) const WFP_COMPFORBID: i32 = 16;
pub(super) const COMP_CHECKDUP: i32 = 1;
pub(super) const COMP_CHECKREP: i32 = 2;
pub(super) const COMP_CHECKCASE: i32 = 4;
pub(super) const COMP_CHECKTRIPLE: i32 = 8;
pub(super) const CMD_SPELLWRONG: i32 = 427;
pub(super) const CMD_SPELLRARE: i32 = 425;
pub(super) const CMD_SPELLUNDO: i32 = 426;
pub(super) const SPELL_ADD_GOOD: i32 = 0;
pub(super) const SPELL_ADD_BAD: i32 = 1;
pub(super) const SPELL_ADD_RARE: i32 = 2;
const CONV_NONE: i32 = 0;
const VAR_LIST: i32 = 4;
const OK: i32 = 1;
const FAIL: i32 = 0;

// Struct sizes and field offsets verified against macOS arm64 Neovim C headers.
pub(super) const BUF_SIZE: usize = 12752;
pub(super) const SPELLINFO_SIZE: usize = 736;
pub(super) const BUF_ML_LINE_COUNT: usize = 8;
const BUF_ML_MFP: usize = 16;
const BUF_ORIG_MODE: usize = 368;
const SI_CONV: usize = 112;
const VC_TYPE: usize = 0;
const VC_FAIL: usize = 16;
const LIST_FIRST: usize = 0;
const LISTITEM_NEXT: usize = 0;
const LISTITEM_TV: usize = 16;
const TV_TYPE: usize = 0;
const TV_VAL: usize = 8;

#[inline]
fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

// ============================================================================
// Exported C globals from spell.c (7 symbols)
// ============================================================================

#[unsafe(no_mangle)]
pub static mut first_lang: *mut Slang = ptr::null_mut();

#[unsafe(no_mangle)]
pub static mut int_wordlist: *mut u8 = ptr::null_mut();

#[unsafe(no_mangle)]
pub static mut spelltab: Table = Table {
    word: [false; 256],
    upper: [false; 256],
    fold: [0; 256],
    capitals: [0; 256],
};

#[unsafe(no_mangle)]
pub static mut did_set_spelltab: bool = false;

#[unsafe(no_mangle)]
pub static mut e_format: *const u8 = c"E759: Format error in spell file".as_ptr().cast();

#[unsafe(no_mangle)]
pub static mut repl_from: *mut u8 = ptr::null_mut();

#[unsafe(no_mangle)]
pub static mut repl_to: *mut u8 = ptr::null_mut();

// ============================================================================
// File-private static state from spell.c, spellfile.c, spellsuggest.c
// ============================================================================

pub(super) static mut reovim_spell_language_recursive: bool = false;
pub(super) static mut spell_expand_need_cap: bool = false;
pub(super) static mut compress_start: i32 = 30000;
pub(super) static mut compress_inc: i32 = 100;
pub(super) static mut compress_added: i32 = 500000;
pub(super) static mut spell_suggest_timeout: i32 = 5000;
pub(super) static mut sps_flags: i32 = 1; // SPS_BEST
pub(super) static mut sps_limit: i32 = 9999;

// ============================================================================
// Static callbacks ported from spell.c, spellfile.c, spellsuggest.c
// ============================================================================

pub(super) unsafe extern "C-unwind" fn reovim_spell_navigation_warning(backwards: bool) {
    let text = if backwards {
        c"search hit TOP, continuing at BOTTOM"
    } else {
        c"search hit BOTTOM, continuing at TOP"
    };
    unsafe { give_warning(text.as_ptr(), true, false) };
}

pub(super) unsafe extern "C-unwind" fn reovim_spell_file_reading(notopen: bool, name: *const u8) {
    let fmt = if notopen {
        c"E484: Can't open file %s"
    } else {
        c"Reading spell file \"%s\""
    };
    unsafe {
        verbose_enter();
        crate::message::smsg_fmt(0, s(fmt), &[crate::message::FormatArg::Str(name)]);
        verbose_leave();
    }
}

pub(super) unsafe extern "C" fn reovim_spell_wordtree_compressing() {
    unsafe {
        msg_start();
        msg_puts(s(c"Compressing word tree..."));
        msg_clr_eos();
        *(&raw mut globals_retired::msg_didout).cast::<bool>() = false;
        *(&raw mut globals_retired::msg_col).cast::<i32>() = 0;
        crate::ui::ui_flush();
    }
}

pub(super) unsafe extern "C" fn reovim_spell_wordtree_compressed(
    spin: *mut c_void,
    name: *const u8,
    n: i32,
    tot: i32,
    perc: i64,
) {
    unsafe {
        let io = iobuff_ptr();
        crate::message::format_to_buf(
            io,
            IOSIZE,
            s(c"Compressed %s: %d of %d nodes; %d (%ld%%) remaining"),
            &[
                crate::message::FormatArg::Str(name),
                crate::message::FormatArg::Signed(n as i64),
                crate::message::FormatArg::Signed(tot as i64),
                crate::message::FormatArg::Signed((tot - n) as i64),
                crate::message::FormatArg::Signed(perc),
            ],
        );
        sugfile::reovim_spell_sugfile_say(spin, io);
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_spell_affix_reading(
    spin: *mut c_void,
    fname: *const u8,
) {
    unsafe {
        let io = iobuff_ptr();
        crate::message::format_to_buf(
            io,
            IOSIZE,
            s(c"Reading affix file %s..."),
            &[crate::message::FormatArg::Str(fname)],
        );
        sugfile::reovim_spell_sugfile_say(spin, io);
    }
}

pub(super) unsafe extern "C" fn reovim_spell_affix_conv_active(spin: *mut c_void) -> bool {
    unsafe { *spin.cast::<u8>().add(SI_CONV + VC_TYPE).cast::<i32>() != CONV_NONE }
}

pub(super) unsafe extern "C" fn reovim_spell_affix_convert(
    spin: *mut c_void,
    line: *mut u8,
) -> *mut u8 {
    unsafe {
        let conv = spin.cast::<u8>().add(SI_CONV).cast::<Conversion>();
        mbyte::string_convert(conv, line, ptr::null_mut())
    }
}

pub(super) unsafe extern "C" fn reovim_spell_affix_conv_setup_failed(
    spin: *mut c_void,
    enc: *mut u8,
) -> bool {
    unsafe {
        let conv = spin.cast::<u8>().add(SI_CONV).cast::<Conversion>();
        mbyte::convert_setup(conv, enc, *p_enc_ptr()) == FAIL
    }
}

pub(super) unsafe extern "C" fn reovim_spell_affix_conv_fail(spin: *mut c_void) {
    unsafe {
        *spin.cast::<u8>().add(SI_CONV + VC_FAIL).cast::<bool>() = true;
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_spell_wordfile_reading_dic(
    spin: *mut c_void,
    fname: *const u8,
) {
    unsafe {
        let io = iobuff_ptr();
        crate::message::format_to_buf(
            io,
            IOSIZE,
            s(c"Reading dictionary file %s..."),
            &[crate::message::FormatArg::Str(fname)],
        );
        sugfile::reovim_spell_sugfile_say(spin, io);
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_spell_wordfile_reading_words(
    spin: *mut c_void,
    fname: *const u8,
) {
    unsafe {
        let io = iobuff_ptr();
        crate::message::format_to_buf(
            io,
            IOSIZE,
            s(c"Reading word file %s..."),
            &[crate::message::FormatArg::Str(fname)],
        );
        sugfile::reovim_spell_sugfile_say(spin, io);
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_spell_wordfile_progress(
    lnum: i32,
    count: i32,
    w: *const u8,
) {
    let mut message = [0u8; 500 + 254];
    unsafe {
        crate::message::format_to_buf(
            message.as_mut_ptr(),
            message.len(),
            s(c"line %6d, word %6d - %s"),
            &[
                crate::message::FormatArg::Signed(lnum as i64),
                crate::message::FormatArg::Signed(count as i64),
                crate::message::FormatArg::Str(w),
            ],
        );
        msg_start();
        msg_outtrans_long(message.as_ptr(), 0);
        msg_clr_eos();
        *(&raw mut globals_retired::msg_didout).cast::<bool>() = false;
        *(&raw mut globals_retired::msg_col).cast::<i32>() = 0;
        crate::ui::ui_flush();
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_spell_wordfile_ignored(
    spin: *mut c_void,
    count: i32,
) {
    unsafe {
        let io = iobuff_ptr();
        let mut buf = [0u8; 64];
        let n = crate::message::format_into_stack_buf(
            &mut buf,
            format_args!("Ignored {count} words with non-ASCII characters"),
        );
        crate::message::copy_bytes_to_buf(io, IOSIZE, &buf[..n]);
        sugfile::reovim_spell_sugfile_say(spin, io);
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_spell_sugtable_append(
    buf: *mut c_void,
    lnum: i32,
    line: *mut u8,
    len: i32,
) -> bool {
    unsafe { crate::storage::memline::ml_append_buf(buf, lnum, line, len, true) == FAIL }
}

pub(super) unsafe extern "C" fn reovim_spell_sugfile_line_count(buf: *mut c_void) -> i32 {
    unsafe { *buf.cast::<u8>().add(BUF_ML_LINE_COUNT).cast::<i32>() }
}

pub(super) unsafe extern "C" fn reovim_spell_sugfile_line(
    buf: *mut c_void,
    lnum: i32,
    len: *mut i32,
) -> *const u8 {
    unsafe {
        *len = ml_get_buf_len(buf, lnum);
        ml_get_buf(buf, lnum)
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_spell_sugfile_show(text: *const u8) {
    unsafe {
        msg(text, 0);
        crate::ui::ui_flush();
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_spell_command_add_word(
    word: *mut u8,
    len: i32,
    what: i32,
    idx: i32,
    undo: bool,
) {
    unsafe {
        wordlist::reovim_spell_wordlist_add(
            word,
            len,
            what,
            idx,
            undo,
            &raw const reovim_spell_wordlist_host,
        )
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_spell_command_arglist(
    arg: *mut u8,
    fcount: *mut i32,
    fnames: *mut *mut *mut u8,
) -> bool {
    unsafe { get_arglist_exp(arg, fcount, fnames, false) == OK }
}

pub(super) unsafe extern "C-unwind" fn reovim_spell_command_mkspell(
    fcount: i32,
    fnames: *mut *mut u8,
    ascii: bool,
    over_write: bool,
) {
    unsafe { builder::reovim_spell_build(fcount, fnames, ascii, over_write, false) }
}

pub(super) unsafe extern "C" fn reovim_spell_builder_conv_none(spin: *mut c_void) {
    unsafe {
        *spin.cast::<u8>().add(SI_CONV + VC_TYPE).cast::<i32>() = CONV_NONE;
    }
}

pub(super) unsafe extern "C" fn reovim_spell_builder_conv_reset(spin: *mut c_void) {
    unsafe {
        let conv = spin.cast::<u8>().add(SI_CONV).cast::<Conversion>();
        mbyte::convert_setup(conv, ptr::null_mut(), ptr::null_mut());
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_spell_wordlist_message(
    kind: i32,
    fname: *const u8,
    word: *const u8,
    len: i32,
    n: i32,
) {
    unsafe {
        let cstr_prefix = |p: *const u8, max_len: i32| -> &[u8] {
            if p.is_null() || max_len <= 0 {
                return &[];
            }
            let cap = max_len as usize;
            let mut n = 0;
            while n < cap && *p.add(n) != 0 {
                n += 1;
            }
            core::slice::from_raw_parts(p, n)
        };
        match kind {
            1 => {
                emsg(s(c"E1280: Illegal character in word"));
            }
            2 => {
                crate::message::semsg_bytes(b"E764: Option 'spellfile' is not set");
            }
            3 => {
                let mut buf = [0u8; 64];
                let written = crate::message::format_into_stack_buf(
                    &mut buf,
                    format_args!("E765: 'spellfile' does not have {n} entries"),
                );
                crate::message::semsg_bytes(&buf[..written]);
            }
            4 => {
                emsg(s(c"E139: File is loaded in another buffer"));
            }
            5 => {
                let nb = (&raw mut globals_retired::NameBuff).cast::<u8>();
                home_replace(ptr::null_mut(), fname, nb, MAXPATHL, true);
                let mut out = b"Word '".to_vec();
                out.extend_from_slice(cstr_prefix(word, len));
                out.extend_from_slice(b"' removed from ");
                out.extend_from_slice(CStr::from_ptr(nb.cast()).to_bytes());
                crate::message::smsg_bytes(0, &out);
            }
            6 => {
                let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
                crate::message::semsg_fmt(
                    s(c"%s: %s"),
                    &[
                        crate::message::FormatArg::Str(s(c"Seek error in spellfile")),
                        crate::message::FormatArg::Str(strerror(err).cast::<u8>()),
                    ],
                );
            }
            7 => {
                crate::message::semsg_fmt(
                    s(c"E484: Can't open file %s"),
                    &[crate::message::FormatArg::Str(fname)],
                );
            }
            8 => {
                let nb = (&raw mut globals_retired::NameBuff).cast::<u8>();
                home_replace(ptr::null_mut(), fname, nb, MAXPATHL, true);
                let mut out = b"Word '".to_vec();
                out.extend_from_slice(cstr_prefix(word, len));
                out.extend_from_slice(b"' added to ");
                out.extend_from_slice(CStr::from_ptr(nb.cast()).to_bytes());
                crate::message::smsg_bytes(0, &out);
            }
            _ => {}
        }
    }
}

pub(super) unsafe extern "C" fn reovim_spell_wordlist_find_buffer(fname: *mut u8) -> *mut c_void {
    unsafe {
        let buf = buflist_findname_exp(fname);
        if buf.is_null() {
            return ptr::null_mut();
        }
        let mfp = *buf.cast::<u8>().add(BUF_ML_MFP).cast::<*mut c_void>();
        if mfp.is_null() { ptr::null_mut() } else { buf }
    }
}

pub(super) unsafe extern "C" fn reovim_spell_wordlist_changed(buf: *mut c_void) -> bool {
    unsafe { bufIsChanged(buf) }
}

pub(super) unsafe extern "C-unwind" fn reovim_spell_wordlist_reload(buf: *mut c_void) {
    unsafe {
        let orig_mode = *buf.cast::<u8>().add(BUF_ORIG_MODE).cast::<i32>();
        buf_reload(buf, orig_mode, false);
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_spell_wordlist_set(name: *const u8) {
    unsafe {
        let val = OptVal {
            kind: OPT_VAL_STRING,
            data: ApiString {
                data: name.cast_mut(),
                size: string_len(name),
            },
        };
        set_option_value_give_err(OPT_SPELLFILE, val, OPT_LOCAL);
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_spell_sugdrive_expr_each(
    badword: *mut u8,
    expr: *mut u8,
    visit: unsafe extern "C-unwind" fn(*mut c_void, *const u8, i32),
    ctx: *mut c_void,
) {
    unsafe {
        let list = eval_spell_expr(badword, expr);
        if !list.is_null() {
            let mut li = *list.cast::<u8>().add(LIST_FIRST).cast::<*mut c_void>();
            while !li.is_null() {
                let tv = li.cast::<u8>().add(LISTITEM_TV);
                if *tv.add(TV_TYPE).cast::<i32>() == VAR_LIST {
                    let sub = *tv.add(TV_VAL).cast::<*mut c_void>();
                    let mut p: *const u8 = ptr::null();
                    let score = get_spellword(sub, &mut p);
                    visit(ctx, p, score);
                }
                li = *li.cast::<u8>().add(LISTITEM_NEXT).cast::<*mut c_void>();
            }
            tv_list_unref(list);
        }
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_spell_sugdrive_notopen(fname: *const u8) {
    unsafe {
        crate::message::semsg_fmt(
            s(c"E484: Can't open file %s"),
            &[crate::message::FormatArg::Str(fname)],
        );
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_spell_sugcommand_message(
    kind: i32,
    n: i32,
    text: *const u8,
) {
    unsafe {
        let cstr_prefix = |p: *const u8, max_len: i32| -> &[u8] {
            if p.is_null() || max_len <= 0 {
                return &[];
            }
            let cap = max_len as usize;
            let mut len = 0;
            while len < cap && *p.add(len) != 0 {
                len += 1;
            }
            core::slice::from_raw_parts(p, len)
        };
        match kind {
            1 => {
                emsg(s(c"E756: Spell checking is not possible"));
            }
            2 => {
                msg(s(c"No suggestions"), 0);
            }
            3 => {
                let mut buf = [0u8; 64];
                let written = crate::message::format_into_stack_buf(
                    &mut buf,
                    format_args!("Only {} suggestions", n as i64),
                );
                crate::message::smsg_bytes(0, &buf[..written]);
            }
            4 => {
                let io = iobuff_ptr();
                let mut out = Vec::new();
                if *(&raw const globals_retired::cmdmsg_rl).cast::<bool>() {
                    out.extend_from_slice(b":ot \"");
                    out.extend_from_slice(cstr_prefix(text, n));
                    out.extend_from_slice(b"\" egnahC");
                } else {
                    out.extend_from_slice(b"Change \"");
                    out.extend_from_slice(cstr_prefix(text, n));
                    out.extend_from_slice(b"\" to:");
                }
                crate::message::copy_bytes_to_buf(io, IOSIZE, &out);
                msg_puts(io);
            }
            5 => {
                let io = iobuff_ptr();
                let mut out = b" < \"".to_vec();
                out.extend_from_slice(cstr_prefix(text, n));
                out.push(b'"');
                crate::message::copy_bytes_to_buf(io, IOSIZE, &out);
                msg_puts(io);
            }
            _ => {}
        }
    }
}

// ============================================================================
// Sync impls and the 2 remaining C-facing host tables (referenced by normal.c)
// ============================================================================

// SAFETY: Both host tables are immutable static descriptors pointing to
// process-lifetime Neovim/Rust globals and functions.
unsafe impl Sync for NavigationHost {}
unsafe impl Sync for WordListHost {}

#[inline]
pub(crate) unsafe fn window_spelllang(window: *mut c_void) -> *const u8 {
    unsafe {
        let syn = *window.cast::<u8>().add(OFF_W_S).cast::<*mut c_void>();
        *syn.cast::<u8>().add(OFF_B_P_SPL).cast::<*const u8>()
    }
}

/// Referenced by `normal.c` (`normal_mode` retired).
#[unsafe(no_mangle)]
pub static reovim_spell_navigation_host: NavigationHost = NavigationHost { _unused: 0 };

/// Referenced by `normal.c` (`normal_mode` retired).
#[unsafe(no_mangle)]
pub static reovim_spell_wordlist_host: WordListHost = WordListHost { _unused: 0 };

// ============================================================================
// Exported C entry points from spell.c (49 functions)
// ============================================================================

/// # Safety
/// Matches C `spell_check` ABI contract.
#[unsafe(export_name = "spell_check")]
pub unsafe extern "C-unwind" fn entry_spell_check(
    wp: *mut c_void,
    ptr: *mut u8,
    attrp: *mut i32,
    capcol: *mut i32,
    docount: bool,
) -> usize {
    unsafe { lookup::reovim_spell_lookup_check(wp, ptr, attrp, capcol, docount) }
}

/// # Safety
/// Matches C `match_checkcompoundpattern` ABI contract.
#[unsafe(export_name = "match_checkcompoundpattern")]
pub unsafe extern "C" fn entry_match_checkcompoundpattern(
    ptr: *mut u8,
    wlen: i32,
    gap: *mut GArray,
) -> bool {
    unsafe { dictionary::reovim_spell_dictionary_compound_pattern(ptr, wlen, gap) }
}

/// # Safety
/// Matches C `can_compound` ABI contract.
#[unsafe(export_name = "can_compound")]
pub unsafe extern "C" fn entry_can_compound(
    slang: *mut Slang,
    word: *const u8,
    flags: *const u8,
) -> bool {
    unsafe { dictionary::reovim_spell_dictionary_compound(slang, word, flags) }
}

/// # Safety
/// Matches C `match_compoundrule` ABI contract.
#[unsafe(export_name = "match_compoundrule")]
pub unsafe extern "C" fn entry_match_compoundrule(slang: *mut Slang, compflags: *const u8) -> bool {
    unsafe { dictionary::reovim_spell_dictionary_compound_rule(slang, compflags) }
}

/// # Safety
/// Matches C `valid_word_prefix` ABI contract.
#[unsafe(export_name = "valid_word_prefix")]
pub unsafe extern "C" fn entry_valid_word_prefix(
    totprefcnt: i32,
    arridx: i32,
    flags: i32,
    word: *mut u8,
    slang: *mut Slang,
    cond_req: bool,
) -> i32 {
    unsafe {
        dictionary::reovim_spell_dictionary_prefix(totprefcnt, arridx, flags, word, slang, cond_req)
    }
}

/// # Safety
/// Matches C `spell_valid_case` ABI contract.
#[unsafe(export_name = "spell_valid_case")]
pub unsafe extern "C" fn entry_spell_valid_case(wordflags: i32, treeflags: i32) -> bool {
    unsafe { characters::reovim_spell_valid_case(wordflags, treeflags) }
}

/// # Safety
/// Matches C `spell_check_window` ABI contract.
#[unsafe(export_name = "spell_check_window")]
pub unsafe extern "C" fn entry_spell_check_window(wp: *mut c_void) -> bool {
    unsafe { characters::reovim_spell_check_window(wp) }
}

/// # Safety
/// Matches C `no_spell_checking` ABI contract.
#[unsafe(export_name = "no_spell_checking")]
pub unsafe extern "C-unwind" fn entry_no_spell_checking(wp: *mut c_void) -> bool {
    unsafe { characters::reovim_spell_no_check(wp) }
}

/// # Safety
/// Matches C `spell_move_to` ABI contract.
#[unsafe(export_name = "spell_move_to")]
pub unsafe extern "C-unwind" fn entry_spell_move_to(
    wp: *mut c_void,
    dir: i32,
    behaviour: i32,
    curline: bool,
    attrp: *mut i32,
) -> usize {
    unsafe {
        navigation::reovim_spell_navigation_move(
            wp,
            dir,
            behaviour,
            curline,
            attrp,
            &raw const reovim_spell_navigation_host,
        )
    }
}

/// # Safety
/// Matches C `spell_cat_line` ABI contract.
#[unsafe(export_name = "spell_cat_line")]
pub unsafe extern "C" fn entry_spell_cat_line(buf: *mut u8, line: *mut u8, maxlen: i32) {
    unsafe { characters::reovim_spell_cat_line(buf, line, maxlen) }
}

/// # Safety
/// Matches C `spell_enc` ABI contract.
#[unsafe(export_name = "spell_enc")]
pub unsafe extern "C" fn entry_spell_enc() -> *mut u8 {
    unsafe { characters::reovim_spell_encoding() }
}

/// # Safety
/// Matches C `slang_alloc` ABI contract.
#[unsafe(export_name = "slang_alloc")]
pub unsafe extern "C" fn entry_slang_alloc(lang: *mut u8) -> *mut Slang {
    unsafe { dictionary::reovim_spell_dictionary_alloc(lang) }
}

/// # Safety
/// Matches C `slang_free` ABI contract.
#[unsafe(export_name = "slang_free")]
pub unsafe extern "C" fn entry_slang_free(lp: *mut Slang) {
    unsafe { dictionary::reovim_spell_dictionary_free(lp) }
}

/// # Safety
/// Matches C `slang_clear` ABI contract.
#[unsafe(export_name = "slang_clear")]
pub unsafe extern "C" fn entry_slang_clear(lp: *mut Slang) {
    unsafe { dictionary::reovim_spell_dictionary_clear(lp) }
}

/// # Safety
/// Matches C `slang_clear_sug` ABI contract.
#[unsafe(export_name = "slang_clear_sug")]
pub unsafe extern "C" fn entry_slang_clear_sug(lp: *mut Slang) {
    unsafe { dictionary::reovim_spell_dictionary_suggestion_clear(lp) }
}

/// # Safety
/// Matches C `count_common_word` ABI contract.
#[unsafe(export_name = "count_common_word")]
pub unsafe extern "C" fn entry_count_common_word(
    lp: *mut Slang,
    word: *mut u8,
    len: i32,
    count: u8,
) {
    unsafe { dictionary::reovim_spell_dictionary_count_word(lp, word, len, count) }
}

/// # Safety
/// Matches C `byte_in_str` ABI contract.
#[unsafe(export_name = "byte_in_str")]
pub unsafe extern "C" fn entry_byte_in_str(text: *mut u8, n: i32) -> bool {
    unsafe { characters::reovim_spell_byte_in(text, n) }
}

/// # Safety
/// Matches C `init_syl_tab` ABI contract.
#[unsafe(export_name = "init_syl_tab")]
pub unsafe extern "C" fn entry_init_syl_tab(slang: *mut Slang) -> i32 {
    unsafe { dictionary::reovim_spell_dictionary_syllable_init(slang) }
}

/// # Safety
/// Matches C `parse_spelllang` ABI contract.
#[unsafe(export_name = "parse_spelllang")]
pub unsafe extern "C-unwind" fn entry_parse_spelllang(wp: *mut c_void) -> *mut u8 {
    unsafe { language::reovim_spell_language_parse(wp) }
}

/// # Safety
/// Matches C `captype` ABI contract.
#[unsafe(export_name = "captype")]
pub unsafe extern "C" fn entry_captype(word: *const u8, end: *const u8) -> i32 {
    unsafe { characters::reovim_spell_caps(word, end) }
}

/// # Safety
/// Matches C `spell_delete_wordlist` ABI contract.
#[unsafe(export_name = "spell_delete_wordlist")]
pub unsafe extern "C" fn entry_spell_delete_wordlist() {
    unsafe { dictionary::reovim_spell_dictionary_wordlist_delete() }
}

/// # Safety
/// Matches C `spell_free_all` ABI contract.
#[unsafe(export_name = "spell_free_all")]
pub unsafe extern "C" fn entry_spell_free_all() {
    unsafe { dictionary::reovim_spell_dictionary_free_all() }
}

/// # Safety
/// Matches C `spell_reload` ABI contract.
#[unsafe(export_name = "spell_reload")]
pub unsafe extern "C-unwind" fn entry_spell_reload() {
    unsafe { dictionary::reovim_spell_dictionary_reload() }
}

/// # Safety
/// Matches C `open_spellbuf` ABI contract.
#[unsafe(export_name = "open_spellbuf")]
pub unsafe extern "C" fn entry_open_spellbuf() -> *mut c_void {
    unsafe { dictionary::reovim_spell_dictionary_open() }
}

/// # Safety
/// Matches C `close_spellbuf` ABI contract.
#[unsafe(export_name = "close_spellbuf")]
pub unsafe extern "C" fn entry_close_spellbuf(buf: *mut c_void) {
    unsafe { dictionary::reovim_spell_dictionary_close(buf) }
}

/// # Safety
/// Matches C `clear_spell_chartab` ABI contract.
#[unsafe(export_name = "clear_spell_chartab")]
pub unsafe extern "C" fn entry_clear_spell_chartab(sp: *mut Table) {
    unsafe { characters::reovim_spell_table_clear(sp) }
}

/// # Safety
/// Matches C `init_spell_chartab` ABI contract.
#[unsafe(export_name = "init_spell_chartab")]
pub unsafe extern "C" fn entry_init_spell_chartab() {
    unsafe { characters::reovim_spell_table_init() }
}

/// # Safety
/// Matches C `spell_iswordp` ABI contract.
#[unsafe(export_name = "spell_iswordp")]
pub unsafe extern "C" fn entry_spell_iswordp(p: *const u8, wp: *const c_void) -> bool {
    unsafe { characters::reovim_spell_isword(p, wp) }
}

/// # Safety
/// Matches C `spell_iswordp_nmw` ABI contract.
#[unsafe(export_name = "spell_iswordp_nmw")]
pub unsafe extern "C" fn entry_spell_iswordp_nmw(p: *const u8, wp: *mut c_void) -> bool {
    unsafe { characters::reovim_spell_isword_nmw(p, wp) }
}

/// # Safety
/// Matches C `spell_casefold` ABI contract.
#[unsafe(export_name = "spell_casefold")]
pub unsafe extern "C" fn entry_spell_casefold(
    wp: *const c_void,
    text: *const u8,
    len: i32,
    buf: *mut u8,
    buflen: i32,
) -> i32 {
    unsafe { characters::reovim_spell_casefold(wp, text, len, buf, buflen) }
}

/// # Safety
/// Matches C `check_need_cap` ABI contract.
#[unsafe(export_name = "check_need_cap")]
pub unsafe extern "C-unwind" fn entry_check_need_cap(wp: *mut c_void, lnum: i32, col: i32) -> bool {
    unsafe {
        navigation::reovim_spell_navigation_cap(
            wp,
            lnum,
            col,
            &raw const reovim_spell_navigation_host,
        )
    }
}

/// # Safety
/// Matches C `ex_spellrepall` ABI contract.
#[unsafe(export_name = "ex_spellrepall")]
pub unsafe extern "C-unwind" fn entry_ex_spellrepall(eap: *mut Exarg) {
    unsafe { output::reovim_spell_output_replace(eap) }
}

/// # Safety
/// Matches C `onecap_copy` ABI contract.
#[unsafe(export_name = "onecap_copy")]
pub unsafe extern "C" fn entry_onecap_copy(word: *const u8, wcopy: *mut u8, upper: bool) {
    unsafe { characters::reovim_spell_onecap(word, wcopy, upper) }
}

/// # Safety
/// Matches C `allcap_copy` ABI contract.
#[unsafe(export_name = "allcap_copy")]
pub unsafe extern "C" fn entry_allcap_copy(word: *const u8, wcopy: *mut u8) {
    unsafe { characters::reovim_spell_allcap(word, wcopy) }
}

/// # Safety
/// Matches C `nofold_len` ABI contract.
#[unsafe(export_name = "nofold_len")]
pub unsafe extern "C" fn entry_nofold_len(fword: *mut u8, flen: i32, word: *mut u8) -> i32 {
    unsafe { characters::reovim_spell_nofold_length(fword, flen, word) }
}

/// # Safety
/// Matches C `make_case_word` ABI contract.
#[unsafe(export_name = "make_case_word")]
pub unsafe extern "C" fn entry_make_case_word(fword: *mut u8, cword: *mut u8, flags: i32) {
    unsafe { characters::reovim_spell_make_case(fword, cword, flags) }
}

/// # Safety
/// Matches C `eval_soundfold` ABI contract.
#[unsafe(export_name = "eval_soundfold")]
pub unsafe extern "C" fn entry_eval_soundfold(word: *const u8) -> *mut u8 {
    unsafe { phonetic::reovim_spell_phonetic_eval(word) }
}

/// # Safety
/// Matches C `spell_soundfold` ABI contract.
#[unsafe(export_name = "spell_soundfold")]
pub unsafe extern "C" fn entry_spell_soundfold(
    slang: *mut Slang,
    inword: *mut u8,
    folded: bool,
    res: *mut u8,
) {
    unsafe { phonetic::reovim_spell_phonetic_fold(slang, inword, folded, res) }
}

/// # Safety
/// Matches C `ex_spellinfo` ABI contract.
#[unsafe(export_name = "ex_spellinfo")]
pub unsafe extern "C-unwind" fn entry_ex_spellinfo(eap: *mut Exarg) {
    unsafe { output::reovim_spell_output_info(eap) }
}

/// # Safety
/// Matches C `ex_spelldump` ABI contract.
#[unsafe(export_name = "ex_spelldump")]
pub unsafe extern "C-unwind" fn entry_ex_spelldump(eap: *mut Exarg) {
    unsafe { output::reovim_spell_output_ex_dump(eap) }
}

/// # Safety
/// Matches C `spell_dump_compl` ABI contract.
#[unsafe(export_name = "spell_dump_compl")]
pub unsafe extern "C-unwind" fn entry_spell_dump_compl(
    pat: *mut u8,
    ic: i32,
    dir: *mut i32,
    dumpflags_arg: i32,
) {
    unsafe { output::reovim_spell_output_dump(pat, ic, dir, dumpflags_arg) }
}

/// # Safety
/// Matches C `spell_to_word_end` ABI contract.
#[unsafe(export_name = "spell_to_word_end")]
pub unsafe extern "C" fn entry_spell_to_word_end(start: *mut u8, win: *mut c_void) -> *mut u8 {
    unsafe { characters::reovim_spell_word_end(start, win) }
}

/// # Safety
/// Matches C `spell_word_start` ABI contract.
#[unsafe(export_name = "spell_word_start")]
pub unsafe extern "C-unwind" fn entry_spell_word_start(startcol: i32) -> i32 {
    unsafe {
        navigation::reovim_spell_navigation_word_start(
            startcol,
            &raw const reovim_spell_navigation_host,
        )
    }
}

/// # Safety
/// Matches C `spell_expand_check_cap` ABI contract.
#[unsafe(export_name = "spell_expand_check_cap")]
pub unsafe extern "C-unwind" fn entry_spell_expand_check_cap(col: i32) {
    unsafe {
        navigation::reovim_spell_navigation_expand_cap(col, &raw const reovim_spell_navigation_host)
    }
}

/// # Safety
/// Matches C `expand_spelling` ABI contract.
#[unsafe(export_name = "expand_spelling")]
pub unsafe extern "C-unwind" fn entry_expand_spelling(
    lnum: i32,
    pat: *mut u8,
    matchp: *mut *mut *mut u8,
) -> i32 {
    unsafe {
        navigation::reovim_spell_navigation_expand(
            lnum,
            pat,
            matchp,
            &raw const reovim_spell_navigation_host,
        )
    }
}

/// # Safety
/// Matches C `valid_spelllang` ABI contract.
#[unsafe(export_name = "valid_spelllang")]
pub unsafe extern "C" fn entry_valid_spelllang(val: *const u8) -> bool {
    unsafe { characters::reovim_spell_valid_language(val) }
}

/// # Safety
/// Matches C `valid_spellfile` ABI contract.
#[unsafe(export_name = "valid_spellfile")]
pub unsafe extern "C" fn entry_valid_spellfile(val: *const u8) -> bool {
    unsafe { characters::reovim_spell_valid_file(val) }
}

/// # Safety
/// Matches C `did_set_spell_option` ABI contract.
#[unsafe(export_name = "did_set_spell_option")]
pub unsafe extern "C-unwind" fn entry_did_set_spell_option() -> *const u8 {
    unsafe { language::reovim_spell_language_option() }
}

/// # Safety
/// Matches C `compile_cap_prog` ABI contract.
#[unsafe(export_name = "compile_cap_prog")]
pub unsafe extern "C-unwind" fn entry_compile_cap_prog(synblock: *mut c_void) -> *const u8 {
    unsafe { language::reovim_spell_language_compile(synblock) }
}

// ============================================================================
// Exported C entry points from spellfile.c (6 functions)
// ============================================================================

/// # Safety
/// Matches C `spell_load_file` ABI contract.
#[unsafe(export_name = "spell_load_file")]
pub unsafe extern "C-unwind" fn entry_spell_load_file(
    fname: *mut u8,
    lang: *mut u8,
    old_lp: *mut Slang,
    silent: bool,
) -> *mut Slang {
    unsafe { file_read::reovim_spell_file_load(fname, lang, old_lp, silent) }
}

/// # Safety
/// Matches C `suggest_load_files` ABI contract.
#[unsafe(export_name = "suggest_load_files")]
pub unsafe extern "C-unwind" fn entry_suggest_load_files() {
    unsafe { sugload::reovim_spell_sugload_files() }
}

/// # Safety
/// Matches C `spell_check_msm` ABI contract.
#[unsafe(export_name = "spell_check_msm")]
pub unsafe extern "C" fn entry_spell_check_msm() -> i32 {
    unsafe { commands::reovim_spell_command_check_msm() }
}

/// # Safety
/// Matches C `ex_mkspell` ABI contract.
#[unsafe(export_name = "ex_mkspell")]
pub unsafe extern "C-unwind" fn entry_ex_mkspell(eap: *mut c_void) {
    unsafe { commands::reovim_spell_command_ex_mkspell(eap) }
}

/// # Safety
/// Matches C `ex_spell` ABI contract.
#[unsafe(export_name = "ex_spell")]
pub unsafe extern "C-unwind" fn entry_ex_spell(eap: *mut c_void) {
    unsafe { commands::reovim_spell_command_ex_spell(eap) }
}

/// # Safety
/// Matches C `spell_add_word` ABI contract.
#[unsafe(export_name = "spell_add_word")]
pub unsafe extern "C-unwind" fn entry_spell_add_word(
    word: *mut u8,
    len: i32,
    what: i32,
    idx: i32,
    undo: bool,
) {
    unsafe {
        wordlist::reovim_spell_wordlist_add(
            word,
            len,
            what,
            idx,
            undo,
            &raw const reovim_spell_wordlist_host,
        )
    }
}

// ============================================================================
// Exported C entry points from spellsuggest.c (3 functions)
// ============================================================================

/// # Safety
/// Matches C `spell_check_sps` ABI contract.
#[unsafe(export_name = "spell_check_sps")]
pub unsafe extern "C" fn entry_spell_check_sps() -> i32 {
    unsafe { suggest_drive::reovim_spell_sugdrive_check_sps() }
}

/// # Safety
/// Matches C `spell_suggest` ABI contract.
#[unsafe(export_name = "spell_suggest")]
pub unsafe extern "C-unwind" fn entry_spell_suggest(count: i32) {
    unsafe { suggest_command::reovim_spell_sugcommand(count) }
}

/// # Safety
/// Matches C `spell_suggest_list` ABI contract.
#[unsafe(export_name = "spell_suggest_list")]
pub unsafe extern "C-unwind" fn entry_spell_suggest_list(
    gap: *mut GArray,
    word: *mut u8,
    maxcount: i32,
    need_cap: bool,
    interactive: bool,
) {
    unsafe { suggest_drive::reovim_spell_sugdrive_list(gap, word, maxcount, need_cap, interactive) }
}
