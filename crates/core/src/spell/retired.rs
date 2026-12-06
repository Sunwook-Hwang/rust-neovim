//! Retired `spell.c`, `spellfile.c`, and `spellsuggest.c` (`REOVIM_RUST_CORE`):
//! all 58 C entry points, all 7 exported C globals, the 2 C-facing spell host
//! tables (`NavigationHost`, `WordListHost`), and their static callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case)]

use super::{
    characters::{self, OFF_B_P_SPL, OFF_W_S},
    commands, dictionary, language, lookup, sugfile, suggest_command, suggest_drive,
};
use crate::{
    environment::home::home_replace_c,
    fileio::retired::c_buf_reload as buf_reload,
    garray::string_len,
    message::{
        emsg, reovim_give_warning, reovim_msg, reovim_msg_clr_eos, reovim_msg_outtrans_long,
        reovim_msg_puts, reovim_msg_start,
    },
    startup::globals_retired,
    storage::{
        buffer_retired::buflist_findname_exp as buffer_findname_exp,
        memline::native::{ml_get_buf as memline_get_buf, ml_get_buf_len},
        undo::retired::entry_bufIsChanged as bufIsChanged,
    },
    upcalls_l4_eval::{
        reovim_upcall_l4e_alist_exp as get_arglist_exp,
        reovim_upcall_l4e_v_spell_expr as entry_eval_spell_expr,
        reovim_upcall_l4e_v_spellword as entry_get_spellword,
    },
    value::{
        mbyte::{self, Conversion},
        typval_retired::entry_tv_list_unref,
    },
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::typed_refs::{BufferRef, WindowRef};

macro_rules! global_ptr {
    (cell $fn_name:ident, $sym:ident, $ty:ty) => {
        #[inline]
        pub(crate) fn $fn_name() -> *mut $ty {
            globals_retired::$sym.get().cast()
        }
    };
}
global_ptr!(cell curwin_ptr, curwin, *mut c_void);
global_ptr!(cell curbuf_ptr, curbuf, *mut c_void);
global_ptr!(cell firstbuf_ptr, firstbuf, *mut c_void);
global_ptr!(cell firstwin_ptr, firstwin, *mut c_void);
global_ptr!(cell p_enc_ptr, p_enc, *mut u8);
global_ptr!(cell p_arshape_ptr, p_arshape, i32);
global_ptr!(cell p_tbidi_ptr, p_tbidi, i32);
global_ptr!(cell p_ws_ptr, p_ws, i32);
global_ptr!(cell p_verbose_ptr, p_verbose, i64);
global_ptr!(cell p_msm_ptr, p_msm, *mut u8);
global_ptr!(cell p_sps_ptr, p_sps, *mut u8);
global_ptr!(cell starting_ptr, starting, i32);
global_ptr!(cell got_int_ptr, got_int, bool);
global_ptr!(cell iobuff_ptr, IObuff, u8);

pub(crate) use crate::message::{
    reovim_verbose_enter as verbose_enter, reovim_verbose_leave as verbose_leave,
};

#[inline]
fn navigation_warning_text(backwards: bool) -> &'static CStr {
    if backwards {
        c"search hit TOP, continuing at BOTTOM"
    } else {
        c"search hit BOTTOM, continuing at TOP"
    }
}

fn format_spell_ignored_msg(count: i32, buf: &mut [u8; 64]) -> usize {
    crate::message::format_into_stack_buf(
        buf,
        format_args!("Ignored {count} words with non-ASCII characters"),
    )
}

fn format_spell_only_suggestions(n: i32, buf: &mut [u8; 64]) -> usize {
    crate::message::format_into_stack_buf(buf, format_args!("Only {} suggestions", i64::from(n)))
}

/// Returns the NUL-terminated prefix of `p` capped at `max_len` bytes, or `&[]`
/// when `p` is null or `max_len <= 0`.
///
/// # Safety
/// If `p` is non-null and `max_len > 0`, `p` must be readable up to the first
/// NUL byte or `max_len` bytes, whichever comes first.
unsafe fn cstr_prefix_bytes<'a>(p: *const u8, max_len: i32) -> &'a [u8] {
    let Ok(cap) = usize::try_from(max_len) else {
        return &[];
    };
    if p.is_null() || cap == 0 {
        return &[];
    }
    // SAFETY: Caller guarantees `p` is readable up to NUL or `cap` bytes.
    unsafe {
        let mut n = 0;
        while n < cap && *p.add(n) != 0 {
            n += 1;
        }
        core::slice::from_raw_parts(p, n)
    }
}

/// Formats the status message for adding or removing a word from a spellfile.
fn format_wordlist_word_msg(added: bool, word: &[u8], path: &[u8]) -> Vec<u8> {
    let verb = if added {
        b"' added to ".as_slice()
    } else {
        b"' removed from ".as_slice()
    };
    let mut out = Vec::with_capacity(6 + word.len() + verb.len() + path.len());
    out.extend_from_slice(b"Word '");
    out.extend_from_slice(word);
    out.extend_from_slice(verb);
    out.extend_from_slice(path);
    out
}

/// Formats the suggestion prompt or trailing suffix for `:spell` / `z=`.
fn format_sugcommand_prompt(kind: i32, rtl: bool, text: &[u8]) -> Option<Vec<u8>> {
    match kind {
        4 => {
            let (prefix, suffix) = if rtl {
                (b":ot \"".as_slice(), b"\" egnahC".as_slice())
            } else {
                (b"Change \"".as_slice(), b"\" to:".as_slice())
            };
            let mut out = Vec::with_capacity(prefix.len() + text.len() + suffix.len());
            out.extend_from_slice(prefix);
            out.extend_from_slice(text);
            out.extend_from_slice(suffix);
            Some(out)
        }
        5 => {
            let mut out = Vec::with_capacity(4 + text.len() + 1);
            out.extend_from_slice(b" < \"");
            out.extend_from_slice(text);
            out.push(b'"');
            Some(out)
        }
        _ => None,
    }
}

// Constants verified against macOS arm64 Neovim C headers.
pub const IOSIZE: usize = 1025;
const MAXPATHL: usize = 4096;
pub const HLF_SPB: i32 = 37;
pub const HLF_SPC: i32 = 38;
pub const HLF_SPR: i32 = 39;
pub const HLF_SPL: i32 = 40;
pub(crate) const EVENT_SPELLFILEMISSING: i32 = 106;
const OPT_SPELLFILE: i32 = 285;
const OPT_LOCAL: i32 = 2;
const OPT_VAL_STRING: i32 = 2;
const CONV_NONE: i32 = 0;
const VAR_LIST: i32 = 4;
const OK: i32 = 1;
const FAIL: i32 = 0;

// Struct sizes and field offsets verified against macOS arm64 Neovim C headers.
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

pub use reovim_text::spell_dictionary::{first_lang, int_wordlist, repl_from, repl_to};

pub use reovim_text::spell_characters::{did_set_spelltab, spelltab};

// ============================================================================
// File-private static state from spell.c, spellfile.c, spellsuggest.c
// ============================================================================

// ============================================================================
// Static callbacks ported from spell.c, spellfile.c, spellsuggest.c
// ============================================================================

pub(crate) unsafe extern "C-unwind" fn reovim_spell_navigation_warning(backwards: bool) {
    let text = navigation_warning_text(backwards);
    // SAFETY: `text` is a valid static NUL-terminated C string.
    unsafe { reovim_give_warning(text.as_ptr().cast(), true, false) };
}

pub(crate) unsafe extern "C-unwind" fn reovim_spell_file_reading(notopen: bool, name: *const u8) {
    let fmt = if notopen {
        c"E484: Can't open file %s"
    } else {
        c"Reading spell file \"%s\""
    };
    // SAFETY: Caller passes a valid NUL-terminated `name` string matching `%s`.
    unsafe {
        verbose_enter();
        crate::message::smsg_fmt(0, s(fmt), &[crate::message::FormatArg::Str(name)]);
        verbose_leave();
    }
}

pub(crate) unsafe extern "C" fn reovim_spell_wordtree_compressing() {
    // SAFETY: Runs on the main editor thread with live message globals.
    unsafe {
        reovim_msg_start();
        reovim_msg_puts(s(c"Compressing word tree..."));
        reovim_msg_clr_eos();
        *globals_retired::msg_didout.get().cast::<bool>() = false;
        *globals_retired::msg_col.get().cast::<i32>() = 0;
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    }
}

pub(crate) unsafe extern "C" fn reovim_spell_wordtree_compressed(
    spin: *mut c_void,
    name: *const u8,
    n: i32,
    tot: i32,
    perc: i64,
) {
    // SAFETY: Caller passes valid `spellinfo_T` `spin` and NUL-terminated `name` on the main thread.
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

pub(crate) unsafe extern "C-unwind" fn reovim_spell_affix_reading(
    spin: *mut c_void,
    fname: *const u8,
) {
    // SAFETY: Caller passes valid `spin` and NUL-terminated `fname` on the main thread.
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

pub(crate) unsafe extern "C" fn reovim_spell_affix_conv_active(spin: *mut c_void) -> bool {
    // SAFETY: `spin` points to a valid `spellinfo_T` whose `si_conv.vc_type` is at `SI_CONV + VC_TYPE`.
    unsafe { *spin.cast::<u8>().add(SI_CONV + VC_TYPE).cast::<i32>() != CONV_NONE }
}

pub(crate) unsafe extern "C" fn reovim_spell_affix_convert(
    spin: *mut c_void,
    line: *mut u8,
) -> *mut u8 {
    // SAFETY: `spin` is a valid `spellinfo_T` and `line` is NUL-terminated.
    unsafe {
        let conv = spin.cast::<u8>().add(SI_CONV).cast::<Conversion>();
        mbyte::string_convert(conv, line, ptr::null_mut())
    }
}

pub(crate) unsafe extern "C" fn reovim_spell_affix_conv_setup_failed(
    spin: *mut c_void,
    enc: *mut u8,
) -> bool {
    // SAFETY: `spin` is a valid `spellinfo_T` and `enc` is a NUL-terminated encoding name.
    unsafe {
        let conv = spin.cast::<u8>().add(SI_CONV).cast::<Conversion>();
        mbyte::convert_setup(conv, enc, *p_enc_ptr()) == FAIL
    }
}

pub(crate) unsafe extern "C" fn reovim_spell_affix_conv_fail(spin: *mut c_void) {
    // SAFETY: `spin` points to a valid `spellinfo_T` whose `si_conv.vc_fail` is at `SI_CONV + VC_FAIL`.
    unsafe {
        *spin.cast::<u8>().add(SI_CONV + VC_FAIL).cast::<bool>() = true;
    }
}

pub(crate) unsafe extern "C-unwind" fn reovim_spell_wordfile_reading_dic(
    spin: *mut c_void,
    fname: *const u8,
) {
    // SAFETY: Caller passes valid `spin` and NUL-terminated `fname` on the main thread.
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

pub(crate) unsafe extern "C-unwind" fn reovim_spell_wordfile_reading_words(
    spin: *mut c_void,
    fname: *const u8,
) {
    // SAFETY: Caller passes valid `spin` and NUL-terminated `fname` on the main thread.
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

pub(crate) unsafe extern "C-unwind" fn reovim_spell_wordfile_progress(
    lnum: i32,
    count: i32,
    w: *const u8,
) {
    let mut message = [0u8; 500 + 254];
    // SAFETY: `message` is a valid stack buffer and `w` is a valid C string from the caller.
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
        reovim_msg_start();
        reovim_msg_outtrans_long(message.as_ptr(), 0);
        reovim_msg_clr_eos();
        *globals_retired::msg_didout.get().cast::<bool>() = false;
        *globals_retired::msg_col.get().cast::<i32>() = 0;
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    }
}

pub(crate) unsafe extern "C-unwind" fn reovim_spell_wordfile_ignored(
    spin: *mut c_void,
    count: i32,
) {
    let mut buf = [0u8; 64];
    let n = format_spell_ignored_msg(count, &mut buf);
    // SAFETY: Called on the main thread with a valid `spin` and `IObuff` scratch buffer.
    unsafe {
        let io = iobuff_ptr();
        crate::message::copy_bytes_to_buf(io, IOSIZE, &buf[..n]);
        sugfile::reovim_spell_sugfile_say(spin, io);
    }
}

pub(crate) unsafe extern "C-unwind" fn reovim_spell_sugtable_append(
    buf: *mut c_void,
    lnum: i32,
    line: *mut u8,
    len: i32,
) -> bool {
    // SAFETY: Caller passes a valid `buf_T` and readable `line` pointer.
    unsafe { crate::storage::memline::ml_append_buf(buf, lnum, line, len, true) == FAIL }
}

pub(crate) unsafe extern "C" fn reovim_spell_sugfile_line_count(buf: *mut c_void) -> i32 {
    // SAFETY: `buf` points to a valid `buf_T` whose `b_ml.ml_line_count` is at `BUF_ML_LINE_COUNT`.
    unsafe {
        let Some(buf_ref) = BufferRef::from_raw(buf) else {
            return 0;
        };
        *buf_ref
            .as_ptr()
            .cast::<u8>()
            .add(BUF_ML_LINE_COUNT)
            .cast::<i32>()
    }
}

pub(crate) unsafe extern "C" fn reovim_spell_sugfile_line(
    buf: *mut c_void,
    lnum: i32,
    len: *mut i32,
) -> *const u8 {
    // SAFETY: Caller guarantees `buf` is a live `buf_T` and `len` is writable.
    unsafe {
        *len = ml_get_buf_len(buf, lnum);
        memline_get_buf(buf, lnum).cast_const()
    }
}

pub(crate) unsafe extern "C-unwind" fn reovim_spell_sugfile_show(text: *const u8) {
    // SAFETY: Caller guarantees `text` is a valid NUL-terminated C string.
    unsafe {
        reovim_msg(text, 0);
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    }
}

pub(crate) unsafe extern "C-unwind" fn reovim_spell_command_arglist(
    arg: *mut u8,
    fcount: *mut i32,
    fnames: *mut *mut *mut u8,
) -> bool {
    // SAFETY: Caller passes a NUL-terminated `arg` and writable `fcount`/`fnames` out-pointers.
    unsafe { get_arglist_exp(arg, fcount, fnames, false) == OK }
}

pub(crate) unsafe extern "C" fn reovim_spell_builder_conv_none(spin: *mut c_void) {
    // SAFETY: `spin` points to a valid `spellinfo_T` whose `si_conv.vc_type` is at `SI_CONV + VC_TYPE`.
    unsafe {
        *spin.cast::<u8>().add(SI_CONV + VC_TYPE).cast::<i32>() = CONV_NONE;
    }
}

pub(crate) unsafe extern "C" fn reovim_spell_builder_conv_reset(spin: *mut c_void) {
    // SAFETY: `spin` points to a valid `spellinfo_T` whose `si_conv` is at `SI_CONV`.
    unsafe {
        let conv = spin.cast::<u8>().add(SI_CONV).cast::<Conversion>();
        mbyte::convert_setup(conv, ptr::null_mut(), ptr::null_mut());
    }
}

pub(crate) unsafe extern "C-unwind" fn reovim_spell_wordlist_message(
    kind: i32,
    fname: *const u8,
    word: *const u8,
    len: i32,
    n: i32,
) {
    // SAFETY: Caller supplies valid C strings (`fname`, `word`) for the selected `kind`.
    unsafe {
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
            5 | 8 => {
                let nb = globals_retired::NameBuff.get().cast::<u8>();
                home_replace_c(ptr::null(), fname, nb, MAXPATHL, true);
                let out = format_wordlist_word_msg(
                    kind == 8,
                    cstr_prefix_bytes(word, len),
                    CStr::from_ptr(nb.cast()).to_bytes(),
                );
                crate::message::smsg_bytes(0, &out);
            }
            6 => {
                let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
                crate::message::semsg_fmt(
                    s(c"%s: %s"),
                    &[
                        crate::message::FormatArg::Str(s(c"Seek error in spellfile")),
                        crate::message::FormatArg::Str(
                            crate::ffi::libc_ext::strerror(err).cast::<u8>(),
                        ),
                    ],
                );
            }
            7 => {
                crate::message::semsg_fmt(
                    s(c"E484: Can't open file %s"),
                    &[crate::message::FormatArg::Str(fname)],
                );
            }
            _ => {}
        }
    }
}

pub(crate) unsafe extern "C" fn reovim_spell_wordlist_find_buffer(fname: *mut u8) -> *mut c_void {
    // SAFETY: Caller passes a valid NUL-terminated path; `BUF_ML_MFP` is verified against `buf_T`.
    unsafe {
        let Some(buf_ref) = BufferRef::from_raw(buffer_findname_exp(fname)) else {
            return ptr::null_mut();
        };
        let mfp = *buf_ref
            .as_ptr()
            .cast::<u8>()
            .add(BUF_ML_MFP)
            .cast::<*mut c_void>();
        if mfp.is_null() {
            ptr::null_mut()
        } else {
            buf_ref.as_ptr()
        }
    }
}

pub(crate) unsafe extern "C" fn reovim_spell_wordlist_changed(buf: *mut c_void) -> bool {
    // SAFETY: Caller passes a valid `buf_T` pointer.
    unsafe { bufIsChanged(buf) }
}

pub(crate) unsafe extern "C-unwind" fn reovim_spell_wordlist_reload(buf: *mut c_void) {
    // SAFETY: `buf` points to a valid `buf_T` whose `b_orig_mode` is at `BUF_ORIG_MODE`.
    unsafe {
        let Some(buf_ref) = BufferRef::from_raw(buf) else {
            return;
        };
        let orig_mode = *buf_ref
            .as_ptr()
            .cast::<u8>()
            .add(BUF_ORIG_MODE)
            .cast::<i32>();
        buf_reload(buf_ref.as_ptr(), orig_mode, false);
    }
}

pub(crate) unsafe extern "C-unwind" fn reovim_spell_wordlist_set(name: *const u8) {
    // SAFETY: Caller passes a valid NUL-terminated option string on the main thread.
    unsafe {
        let val = crate::options::OptionValue {
            kind: OPT_VAL_STRING,
            data: crate::options::OptionData {
                string: crate::options::OptionString {
                    data: name.cast_mut(),
                    size: string_len(name),
                },
            },
        };
        crate::options::reovim_set_option_value_give_err(OPT_SPELLFILE, val, OPT_LOCAL);
    }
}

pub(crate) unsafe extern "C-unwind" fn reovim_spell_sugdrive_expr_each(
    badword: *mut u8,
    expr: *mut u8,
    visit: unsafe extern "C-unwind" fn(*mut c_void, *const u8, i32),
    ctx: *mut c_void,
) {
    // SAFETY: Evaluates `expr` against `badword` and walks the returned `list_T` before unreffing.
    unsafe {
        let list = entry_eval_spell_expr(badword.cast_const(), expr).cast::<c_void>();
        if !list.is_null() {
            let mut li = *list.cast::<u8>().add(LIST_FIRST).cast::<*mut c_void>();
            while !li.is_null() {
                let tv = li.cast::<u8>().add(LISTITEM_TV);
                if *tv.add(TV_TYPE).cast::<i32>() == VAR_LIST {
                    let sub = *tv.add(TV_VAL).cast::<*mut c_void>();
                    let mut p: *const u8 = ptr::null();
                    let score = entry_get_spellword(sub.cast(), &mut p);
                    visit(ctx, p, score);
                }
                li = *li.cast::<u8>().add(LISTITEM_NEXT).cast::<*mut c_void>();
            }
            entry_tv_list_unref(list.cast());
        }
    }
}

pub(crate) unsafe extern "C-unwind" fn reovim_spell_sugcommand_message(
    kind: i32,
    n: i32,
    text: *const u8,
) {
    // SAFETY: Caller supplies a valid `text` buffer of length `n` for kinds 4 and 5.
    unsafe {
        match kind {
            1 => {
                emsg(s(c"E756: Spell checking is not possible"));
            }
            2 => {
                reovim_msg(s(c"No suggestions"), 0);
            }
            3 => {
                let mut buf = [0u8; 64];
                let written = format_spell_only_suggestions(n, &mut buf);
                crate::message::smsg_bytes(0, &buf[..written]);
            }
            4 | 5 => {
                let rtl = *globals_retired::cmdmsg_rl.get().cast_const().cast::<bool>();
                if let Some(out) = format_sugcommand_prompt(kind, rtl, cstr_prefix_bytes(text, n)) {
                    let io = iobuff_ptr();
                    crate::message::copy_bytes_to_buf(io, IOSIZE, &out);
                    reovim_msg_puts(io);
                }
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

#[inline]
pub unsafe fn window_spelllang(window: *mut c_void) -> *const u8 {
    // SAFETY: Caller passes a live `win_T*` whose `w_s` points to its `synblock_T` with `b_p_spl`.
    unsafe {
        let Some(win_ref) = WindowRef::from_raw(window) else {
            return ptr::null();
        };
        let syn = *win_ref
            .as_ptr()
            .cast::<u8>()
            .add(OFF_W_S)
            .cast::<*mut c_void>();
        *syn.cast::<u8>().add(OFF_B_P_SPL).cast::<*const u8>()
    }
}

// ============================================================================
// Live C entry points from spell.c, spellfile.c, and spellsuggest.c
// ============================================================================

pub use characters::reovim_spell_check_window as entry_spell_check_window;
pub use commands::reovim_spell_command_check_msm as entry_spell_check_msm;
pub use dictionary::{
    reovim_spell_dictionary_free_all as entry_spell_free_all,
    reovim_spell_dictionary_wordlist_delete as entry_spell_delete_wordlist,
};
pub use language::reovim_spell_language_parse as entry_parse_spelllang;
pub use lookup::reovim_spell_lookup_check as entry_spell_check;
pub use suggest_command::reovim_spell_sugcommand as entry_spell_suggest;
pub use suggest_drive::{
    reovim_spell_sugdrive_check_sps as entry_spell_check_sps,
    reovim_spell_sugdrive_list as entry_spell_suggest_list,
};

/// # Safety
/// Matches C `ex_mkspell` ABI contract.
#[unsafe(export_name = "ex_mkspell")]
pub unsafe extern "C-unwind" fn entry_ex_mkspell(eap: *mut c_void) {
    // SAFETY: Caller passes a valid `exarg_T` pointer.
    unsafe { commands::reovim_spell_command_ex_mkspell(eap) }
}

/// # Safety
/// Matches C `ex_spell` ABI contract.
#[unsafe(export_name = "ex_spell")]
pub unsafe extern "C-unwind" fn entry_ex_spell(eap: *mut c_void) {
    // SAFETY: Caller passes a valid `exarg_T` pointer.
    unsafe { commands::reovim_spell_command_ex_spell(eap) }
}

#[cfg(test)]
mod tests {
    use super::{
        format_spell_ignored_msg, format_spell_only_suggestions, format_sugcommand_prompt,
        format_wordlist_word_msg, navigation_warning_text,
    };

    #[test]
    fn spell_navigation_and_count_formatters() {
        assert_eq!(
            navigation_warning_text(true),
            c"search hit TOP, continuing at BOTTOM"
        );
        assert_eq!(
            navigation_warning_text(false),
            c"search hit BOTTOM, continuing at TOP"
        );
        let mut buf = [0u8; 64];
        let n1 = format_spell_ignored_msg(7, &mut buf);
        assert_eq!(&buf[..n1], b"Ignored 7 words with non-ASCII characters");
        let n2 = format_spell_only_suggestions(3, &mut buf);
        assert_eq!(&buf[..n2], b"Only 3 suggestions");
    }

    #[test]
    fn formats_wordlist_add_and_remove_messages() {
        assert_eq!(
            format_wordlist_word_msg(true, b"reovim", b"~/.config/spell/en.add"),
            b"Word 'reovim' added to ~/.config/spell/en.add"
        );
        assert_eq!(
            format_wordlist_word_msg(false, b"typo", b"en.add"),
            b"Word 'typo' removed from en.add"
        );
    }

    #[test]
    fn formats_sugcommand_prompts_ltr_rtl_and_suffix() {
        assert_eq!(
            format_sugcommand_prompt(4, false, b"teh").as_deref(),
            Some(b"Change \"teh\" to:".as_slice())
        );
        assert_eq!(
            format_sugcommand_prompt(4, true, b"teh").as_deref(),
            Some(b":ot \"teh\" egnahC".as_slice())
        );
        assert_eq!(
            format_sugcommand_prompt(5, false, b"the").as_deref(),
            Some(b" < \"the\"".as_slice())
        );
        assert_eq!(format_sugcommand_prompt(99, false, b"x"), None);
    }
}
