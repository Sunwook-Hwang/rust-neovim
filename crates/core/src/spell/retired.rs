//! Retired `spell.c`, `spellfile.c`, and `spellsuggest.c` (`REOVIM_RUST_CORE`):
//! all 58 C entry points, `reovim_spell_wordtree_native_layout`, all 7 exported C
//! globals, all 24 spell host tables, and their static callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case)]

use super::{
    affix::AffixHost,
    builder::{self, BuilderHost},
    characters::{self, CharacterHost, Table},
    commands::{self, CommandHost as SpellCommandHost},
    dictionary::{self, DictionaryHost},
    file_read::{self, ReadHost},
    language::{self, LanguageHost},
    lookup::{self, LookupHost},
    models::Slang,
    navigation::{self, NavigationHost},
    output::{self, OutputHost},
    phonetic,
    sugfile::{self, SugFileHost},
    suggest_command::{self, CommandHost as SugCommandHost},
    suggest_drive::{self, DriveHost, FindHost},
    suggest_list::ListHost,
    suggest_score::ScoreHost,
    suggest_sound::SoundHost,
    suggest_walk::WalkHost,
    sugload::{self, SugLoadHost},
    sugtable::SugTableHost,
    wordfile::WordFileHost,
    wordlist::{self, WordListHost},
    wordtree::WordTreeHost,
    write::WriteHost,
};
use crate::{
    allocation::AllocationHost,
    autocmd::dispatch::DispatchHost,
    command::{printing::PrintingHost, ranges::Exarg, services::ServiceHost},
    decoration::ApiString,
    decoration_retired::reovim_decoration_lifecycle_host,
    garray::{GArray, string_len},
    hashtab::HashHost,
    input::{complete::CompleteHost, os::OsHost},
    message::Host as MessageHost,
    options::OptionHost,
    regex::boundaries::BoundaryHost,
    screen::ScreenHost,
    search::patterns::SearchHost,
    storage::{
        buffer::Host as BufferHost,
        change::retired::reovim_storage_change_host,
        memline::{Host as MemlineHost, lifecycle::LifecycleHost},
        undo::retired::reovim_storage_undo_host,
    },
    syntax::SyntaxHost,
    value::{
        ValueHost,
        expression::text::TextHost,
        mbyte::{self, Conversion, MbyteHost},
        normal_mode::NormalHost,
        window::WindowHost,
    },
};
use core::{
    ffi::{CStr, c_char, c_int, c_void},
    mem::size_of,
    ptr,
};

#[repr(C)]
struct OptVal {
    kind: i32,
    data: ApiString,
}

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    // External host tables still defined in C (already declared elsewhere in crate).
    static reovim_mbyte_host: MbyteHost;
    static reovim_option_host: OptionHost;
    static reovim_text_host: TextHost;
    static reovim_value_host: ValueHost;
    static reovim_allocation_host: AllocationHost;
    static reovim_hash_host: HashHost;
    static reovim_regex_boundary_host: BoundaryHost;
    static reovim_storage_lifecycle_host: LifecycleHost;
    static reovim_storage_buffer_host: BufferHost;
    static reovim_window_host: WindowHost;
    static reovim_autocmd_dispatch_host: DispatchHost;
    static reovim_ex_service_host: ServiceHost;
    static reovim_screen_host: ScreenHost;
    static reovim_memline_host: MemlineHost;
    static reovim_syntax_host: SyntaxHost;
    static reovim_os_input_host: OsHost;
    static reovim_message_core_host: MessageHost;
    static reovim_complete_host: CompleteHost;
    static reovim_search_host: SearchHost;
    static reovim_printing_host: PrintingHost;
    static reovim_normal_mode_host: NormalHost;

    // External C globals.
    static mut curwin: *mut c_void;
    static mut curbuf: *mut c_void;
    static mut firstbuf: *mut c_void;
    static mut firstwin: *mut c_void;
    static mut p_enc: *mut u8;
    static p_arshape: i32;
    static p_tbidi: i32;
    static p_ws: i32;
    static p_verbose: i64;
    static p_msm: *mut u8;
    static p_sps: *mut u8;
    static starting: i32;
    static mut got_int: bool;
    static mut IObuff: u8;
    static mut NameBuff: u8;
    static cmdmsg_rl: bool;
    static mut msg_didout: bool;
    static mut msg_col: i32;
    static hash_removed: u8;

    // External utf8proc / unicode callbacks.
    fn utf8proc_grapheme_break_stateful(c1: i32, c2: i32, state: *mut i32) -> bool;
    fn reovim_unicode_property(c: i32) -> u32;
    fn utf8proc_decompose_char(
        codepoint: i32,
        dst: *mut i32,
        bufsize: isize,
        options: i32,
        last_boundclass: *mut i32,
    ) -> isize;

    // External C functions used by spell callbacks.
    fn give_warning(text: *const c_char, highlight: bool, history: bool);
    fn verbose_enter();
    fn verbose_leave();
    fn msg(s: *const u8, hl_id: i32) -> bool;
    fn msg_start();
    fn msg_puts(text: *const u8);
    fn msg_clr_eos();
    fn msg_outtrans_long(text: *const u8, attr: i32);
    fn emsg(text: *const u8) -> bool;
    fn semsg(format: *const u8, ...) -> bool;
    fn smsg(highlight: i32, format: *const u8, ...) -> i32;
    fn vim_snprintf(out: *mut u8, size: usize, format: *const u8, ...) -> i32;
    fn strerror(errnum: c_int) -> *const c_char;
    fn ml_get_buf(buf: *mut c_void, lnum: i32) -> *const u8;
    fn ml_get_buf_len(buf: *mut c_void, lnum: i32) -> i32;
    fn get_arglist_exp(
        str: *mut u8,
        fcountp: *mut i32,
        fnamesp: *mut *mut *mut u8,
        wig: bool,
    ) -> i32;
    fn eval_spell_expr(badword: *mut u8, expr: *mut u8) -> *mut c_void;
    fn get_spellword(list: *mut c_void, pp: *mut *const u8) -> i32;
    fn tv_list_unref(list: *mut c_void);
    fn buflist_findname_exp(fname: *const u8) -> *mut c_void;
    fn bufIsChanged(buf: *mut c_void) -> bool;
    fn buf_reload(buf: *mut c_void, orig_mode: i32, reload_lnum: bool);
    fn set_option_value_give_err(index: i32, value: OptVal, flags: i32);
    fn home_replace(buf: *mut c_void, src: *const u8, dst: *mut u8, len: usize, one: bool)
    -> usize;
}

// Constants verified against macOS arm64 Neovim C headers.
const IOSIZE: usize = 1025;
const MAXPATHL: usize = 4096;
const UTF8PROC_CASEFOLD: i32 = 1024;
const OPT_SPO_FLAG_CAMEL: u32 = 1;
const OPT_SPO_FLAG_NOPLAINBUFFER: u32 = 2;
const HLF_SPB: i32 = 37;
const HLF_SPC: i32 = 38;
const HLF_SPR: i32 = 39;
const HLF_SPL: i32 = 40;
const HLF_COUNT: i32 = 76;
const EVENT_SPELLFILEMISSING: i32 = 106;
const UPD_NOT_VALID: i32 = 40;
const OPT_SPELLLANG: i32 = 286;
const OPT_SPELL: i32 = 283;
const OPT_SPELLFILE: i32 = 285;
const OPT_LOCAL: i32 = 2;
const OPT_VAL_STRING: i32 = 2;
const PFX_FLAGS: i32 = -256;
const WFP_NC: i32 = 2;
const WFP_UP: i32 = 4;
const WFP_COMPPERMIT: i32 = 8;
const WFP_COMPFORBID: i32 = 16;
const COMP_CHECKDUP: i32 = 1;
const COMP_CHECKREP: i32 = 2;
const COMP_CHECKCASE: i32 = 4;
const COMP_CHECKTRIPLE: i32 = 8;
const CMD_SPELLWRONG: i32 = 427;
const CMD_SPELLRARE: i32 = 425;
const CMD_SPELLUNDO: i32 = 426;
const SPELL_ADD_GOOD: i32 = 0;
const SPELL_ADD_BAD: i32 = 1;
const SPELL_ADD_RARE: i32 = 2;
const CONV_NONE: i32 = 0;
const VAR_LIST: i32 = 4;
const OK: i32 = 1;
const FAIL: i32 = 0;

// Struct sizes and field offsets verified against macOS arm64 Neovim C headers.
const BUF_SIZE: usize = 12752;
const SPELLINFO_SIZE: usize = 736;
const BUF_ML_LINE_COUNT: usize = 8;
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

static mut reovim_spell_language_recursive: bool = false;
static mut spell_expand_need_cap: bool = false;
static mut compress_start: i32 = 30000;
static mut compress_inc: i32 = 100;
static mut compress_added: i32 = 500000;
static mut spell_suggest_timeout: i32 = 5000;
static mut sps_flags: i32 = 1; // SPS_BEST
static mut sps_limit: i32 = 9999;

// ============================================================================
// Static callbacks ported from spell.c, spellfile.c, spellsuggest.c
// ============================================================================

unsafe extern "C-unwind" fn reovim_spell_navigation_warning(backwards: bool) {
    let text = if backwards {
        c"search hit TOP, continuing at BOTTOM"
    } else {
        c"search hit BOTTOM, continuing at TOP"
    };
    unsafe { give_warning(text.as_ptr(), true, false) };
}

unsafe extern "C-unwind" fn reovim_spell_file_reading(notopen: bool, name: *const u8) {
    let fmt = if notopen {
        c"E484: Can't open file %s"
    } else {
        c"Reading spell file \"%s\""
    };
    unsafe {
        verbose_enter();
        smsg(0, s(fmt), name);
        verbose_leave();
    }
}

unsafe extern "C" fn reovim_spell_wordtree_compressing() {
    unsafe {
        msg_start();
        msg_puts(s(c"Compressing word tree..."));
        msg_clr_eos();
        msg_didout = false;
        msg_col = 0;
        crate::ui::ui_flush();
    }
}

unsafe extern "C" fn reovim_spell_wordtree_compressed(
    spin: *mut c_void,
    name: *const u8,
    n: i32,
    tot: i32,
    perc: i64,
) {
    unsafe {
        let io = &raw mut IObuff;
        vim_snprintf(
            io,
            IOSIZE,
            s(c"Compressed %s: %d of %d nodes; %d (%ld%%) remaining"),
            name,
            n,
            tot,
            tot - n,
            perc,
        );
        sugfile::reovim_spell_sugfile_say(spin, io, &raw const reovim_spell_sugfile_host);
    }
}

unsafe extern "C-unwind" fn reovim_spell_affix_reading(spin: *mut c_void, fname: *const u8) {
    unsafe {
        let io = &raw mut IObuff;
        vim_snprintf(io, IOSIZE, s(c"Reading affix file %s..."), fname);
        sugfile::reovim_spell_sugfile_say(spin, io, &raw const reovim_spell_sugfile_host);
    }
}

unsafe extern "C" fn reovim_spell_affix_conv_active(spin: *mut c_void) -> bool {
    unsafe { *spin.cast::<u8>().add(SI_CONV + VC_TYPE).cast::<i32>() != CONV_NONE }
}

unsafe extern "C" fn reovim_spell_affix_convert(spin: *mut c_void, line: *mut u8) -> *mut u8 {
    unsafe {
        let conv = spin.cast::<u8>().add(SI_CONV).cast::<Conversion>();
        mbyte::string_convert(conv, line, ptr::null_mut())
    }
}

unsafe extern "C" fn reovim_spell_affix_conv_setup_failed(spin: *mut c_void, enc: *mut u8) -> bool {
    unsafe {
        let conv = spin.cast::<u8>().add(SI_CONV).cast::<Conversion>();
        mbyte::convert_setup(conv, enc, p_enc) == FAIL
    }
}

unsafe extern "C" fn reovim_spell_affix_conv_fail(spin: *mut c_void) {
    unsafe {
        *spin.cast::<u8>().add(SI_CONV + VC_FAIL).cast::<bool>() = true;
    }
}

unsafe extern "C-unwind" fn reovim_spell_wordfile_reading_dic(spin: *mut c_void, fname: *const u8) {
    unsafe {
        let io = &raw mut IObuff;
        vim_snprintf(io, IOSIZE, s(c"Reading dictionary file %s..."), fname);
        sugfile::reovim_spell_sugfile_say(spin, io, &raw const reovim_spell_sugfile_host);
    }
}

unsafe extern "C-unwind" fn reovim_spell_wordfile_reading_words(
    spin: *mut c_void,
    fname: *const u8,
) {
    unsafe {
        let io = &raw mut IObuff;
        vim_snprintf(io, IOSIZE, s(c"Reading word file %s..."), fname);
        sugfile::reovim_spell_sugfile_say(spin, io, &raw const reovim_spell_sugfile_host);
    }
}

unsafe extern "C-unwind" fn reovim_spell_wordfile_progress(lnum: i32, count: i32, w: *const u8) {
    let mut message = [0u8; 500 + 254];
    unsafe {
        vim_snprintf(
            message.as_mut_ptr(),
            message.len(),
            s(c"line %6d, word %6d - %s"),
            lnum,
            count,
            w,
        );
        msg_start();
        msg_outtrans_long(message.as_ptr(), 0);
        msg_clr_eos();
        msg_didout = false;
        msg_col = 0;
        crate::ui::ui_flush();
    }
}

unsafe extern "C-unwind" fn reovim_spell_wordfile_ignored(spin: *mut c_void, count: i32) {
    unsafe {
        let io = &raw mut IObuff;
        vim_snprintf(
            io,
            IOSIZE,
            s(c"Ignored %d words with non-ASCII characters"),
            count,
        );
        sugfile::reovim_spell_sugfile_say(spin, io, &raw const reovim_spell_sugfile_host);
    }
}

unsafe extern "C-unwind" fn reovim_spell_sugtable_append(
    buf: *mut c_void,
    lnum: i32,
    line: *mut u8,
    len: i32,
) -> bool {
    unsafe { crate::storage::memline::ml_append_buf(buf, lnum, line, len, true) == FAIL }
}

unsafe extern "C" fn reovim_spell_sugfile_line_count(buf: *mut c_void) -> i32 {
    unsafe { *buf.cast::<u8>().add(BUF_ML_LINE_COUNT).cast::<i32>() }
}

unsafe extern "C" fn reovim_spell_sugfile_line(
    buf: *mut c_void,
    lnum: i32,
    len: *mut i32,
) -> *const u8 {
    unsafe {
        *len = ml_get_buf_len(buf, lnum);
        ml_get_buf(buf, lnum)
    }
}

unsafe extern "C-unwind" fn reovim_spell_sugfile_show(text: *const u8) {
    unsafe {
        msg(text, 0);
        crate::ui::ui_flush();
    }
}

unsafe extern "C-unwind" fn reovim_spell_command_add_word(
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

unsafe extern "C-unwind" fn reovim_spell_command_arglist(
    arg: *mut u8,
    fcount: *mut i32,
    fnames: *mut *mut *mut u8,
) -> bool {
    unsafe { get_arglist_exp(arg, fcount, fnames, false) == OK }
}

unsafe extern "C-unwind" fn reovim_spell_command_mkspell(
    fcount: i32,
    fnames: *mut *mut u8,
    ascii: bool,
    over_write: bool,
) {
    unsafe {
        builder::reovim_spell_build(
            fcount,
            fnames,
            ascii,
            over_write,
            false,
            &raw const reovim_spell_builder_host,
        )
    }
}

unsafe extern "C" fn reovim_spell_builder_conv_none(spin: *mut c_void) {
    unsafe {
        *spin.cast::<u8>().add(SI_CONV + VC_TYPE).cast::<i32>() = CONV_NONE;
    }
}

unsafe extern "C" fn reovim_spell_builder_conv_reset(spin: *mut c_void) {
    unsafe {
        let conv = spin.cast::<u8>().add(SI_CONV).cast::<Conversion>();
        mbyte::convert_setup(conv, ptr::null_mut(), ptr::null_mut());
    }
}

unsafe extern "C-unwind" fn reovim_spell_wordlist_message(
    kind: i32,
    fname: *const u8,
    word: *const u8,
    len: i32,
    n: i32,
) {
    unsafe {
        match kind {
            1 => {
                emsg(s(c"E1280: Illegal character in word"));
            }
            2 => {
                semsg(s(c"E764: Option '%s' is not set"), s(c"spellfile"));
            }
            3 => {
                semsg(s(c"E765: 'spellfile' does not have %d entries"), n);
            }
            4 => {
                emsg(s(c"E139: File is loaded in another buffer"));
            }
            5 => {
                let nb = &raw mut NameBuff;
                home_replace(ptr::null_mut(), fname, nb, MAXPATHL, true);
                smsg(0, s(c"Word '%.*s' removed from %s"), len, word, nb);
            }
            6 => {
                let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
                semsg(
                    s(c"%s: %s"),
                    s(c"Seek error in spellfile"),
                    strerror(err).cast::<u8>(),
                );
            }
            7 => {
                semsg(s(c"E484: Can't open file %s"), fname);
            }
            8 => {
                let nb = &raw mut NameBuff;
                home_replace(ptr::null_mut(), fname, nb, MAXPATHL, true);
                smsg(0, s(c"Word '%.*s' added to %s"), len, word, nb);
            }
            _ => {}
        }
    }
}

unsafe extern "C" fn reovim_spell_wordlist_find_buffer(fname: *mut u8) -> *mut c_void {
    unsafe {
        let buf = buflist_findname_exp(fname);
        if buf.is_null() {
            return ptr::null_mut();
        }
        let mfp = *buf.cast::<u8>().add(BUF_ML_MFP).cast::<*mut c_void>();
        if mfp.is_null() { ptr::null_mut() } else { buf }
    }
}

unsafe extern "C" fn reovim_spell_wordlist_changed(buf: *mut c_void) -> bool {
    unsafe { bufIsChanged(buf) }
}

unsafe extern "C-unwind" fn reovim_spell_wordlist_reload(buf: *mut c_void) {
    unsafe {
        let orig_mode = *buf.cast::<u8>().add(BUF_ORIG_MODE).cast::<i32>();
        buf_reload(buf, orig_mode, false);
    }
}

unsafe extern "C-unwind" fn reovim_spell_wordlist_set(name: *const u8) {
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

unsafe extern "C-unwind" fn reovim_spell_sugdrive_expr_each(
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

unsafe extern "C-unwind" fn reovim_spell_sugdrive_notopen(fname: *const u8) {
    unsafe {
        semsg(s(c"E484: Can't open file %s"), fname);
    }
}

unsafe extern "C-unwind" fn reovim_spell_sugcommand_message(kind: i32, n: i32, text: *const u8) {
    unsafe {
        match kind {
            1 => {
                emsg(s(c"E756: Spell checking is not possible"));
            }
            2 => {
                msg(s(c"No suggestions"), 0);
            }
            3 => {
                smsg(0, s(c"Only %lld suggestions"), n as i64);
            }
            4 => {
                let fmt = if cmdmsg_rl {
                    s(c":ot \"%.*s\" egnahC")
                } else {
                    s(c"Change \"%.*s\" to:")
                };
                let io = &raw mut IObuff;
                vim_snprintf(io, IOSIZE, fmt, n, text);
                msg_puts(io);
            }
            5 => {
                let io = &raw mut IObuff;
                vim_snprintf(io, IOSIZE, s(c" < \"%.*s\""), n, text);
                msg_puts(io);
            }
            _ => {}
        }
    }
}

// ============================================================================
// Sync impls and all 24 host tables
// ============================================================================

// SAFETY: All 24 host tables are immutable static descriptors pointing to
// process-lifetime Neovim/Rust globals and functions.
unsafe impl Sync for CharacterHost {}
unsafe impl Sync for DictionaryHost {}
unsafe impl Sync for LookupHost {}
unsafe impl Sync for LanguageHost {}
unsafe impl Sync for NavigationHost {}
unsafe impl Sync for OutputHost {}
unsafe impl Sync for ReadHost {}
unsafe impl Sync for WordTreeHost {}
unsafe impl Sync for AffixHost {}
unsafe impl Sync for WordFileHost {}
unsafe impl Sync for SugTableHost {}
unsafe impl Sync for WriteHost {}
unsafe impl Sync for SugFileHost {}
unsafe impl Sync for SpellCommandHost {}
unsafe impl Sync for SugLoadHost {}
unsafe impl Sync for BuilderHost {}
unsafe impl Sync for WordListHost {}
unsafe impl Sync for ScoreHost {}
unsafe impl Sync for ListHost {}
unsafe impl Sync for SoundHost {}
unsafe impl Sync for DriveHost {}
unsafe impl Sync for FindHost {}
unsafe impl Sync for SugCommandHost {}
unsafe impl Sync for WalkHost {}

// --- From spell.c (6 host tables) ---

pub(crate) static reovim_spell_character_host: CharacterHost = CharacterHost {
    mbyte: &raw const reovim_mbyte_host,
    options: &raw const reovim_option_host,
    table: &raw mut spelltab,
    initialized: &raw mut did_set_spelltab,
    window: &raw mut curwin,
    buffer: &raw mut curbuf,
    // w_s, w_p_spell, b_p_spl, b_langp, b_spell_ismw, b_spell_ismw_mb, b_cjk, b_chartab
    offsets: [16, 1036, 1104, 792, 816, 1072, 1124, 5592],
    encoding: &raw mut p_enc,
    text: &raw const reovim_text_host,
    arabic: &raw const p_arshape,
    bidi: &raw const p_tbidi,
    breaks: utf8proc_grapheme_break_stateful,
    property: reovim_unicode_property,
    decomposition: utf8proc_decompose_char,
    folding: UTF8PROC_CASEFOLD,
};

#[inline]
pub(crate) unsafe fn window_spelllang(window: *mut c_void) -> *const u8 {
    unsafe {
        let syn = *window
            .cast::<u8>()
            .add(reovim_spell_character_host.offsets[0])
            .cast::<*mut c_void>();
        *syn.cast::<u8>()
            .add(reovim_spell_character_host.offsets[2])
            .cast::<*const u8>()
    }
}

pub(crate) static reovim_spell_dictionary_host: DictionaryHost = DictionaryHost {
    characters: &raw const reovim_spell_character_host,
    values: &raw const reovim_value_host,
    allocation: &raw const reovim_allocation_host,
    hashes: &raw const reovim_hash_host,
    regex: &raw const reovim_regex_boundary_host,
    memory: &raw const reovim_storage_lifecycle_host,
    buffer_size: BUF_SIZE,
    spell_offset: 11171, // buf_T.b_spell
    swap_offset: 10672,  // buf_T.b_p_swf
    first_language: &raw mut first_lang,
    wordlist: &raw mut int_wordlist,
    replacement: [&raw mut repl_to, &raw mut repl_from],
    first_buffer: &raw mut firstbuf,
    first_window: &raw mut firstwin,
    // buf_T.b_next, buf_T.b_s + synblock_T.b_langp, win_T.w_next
    offsets: [120, 12056, 112],
};

pub(crate) static reovim_spell_lookup_host: LookupHost = LookupHost {
    dictionary: &raw const reovim_spell_dictionary_host,
    // synblock_T.b_p_spo_flags, synblock_T.b_cap_prog
    offsets: [1120, 1088],
    camel: OPT_SPO_FLAG_CAMEL,
    attributes: [HLF_SPB, HLF_SPC, HLF_SPR, HLF_SPL],
};

pub(crate) static reovim_spell_language_host: LanguageHost = LanguageHost {
    dictionary: &raw const reovim_spell_dictionary_host,
    buffers: &raw const reovim_storage_buffer_host,
    windows: &raw const reovim_window_host,
    events: &raw const reovim_autocmd_dispatch_host,
    commands: &raw const reovim_ex_service_host,
    screen: &raw const reovim_screen_host,
    // win_T.w_buffer, buf_T.b_locked, buf_T.b_fname, synblock_T.b_p_spf, b_p_spc, b_cap_prog
    offsets: [8, 144, 176, 1096, 1080, 1088],
    recursive: &raw mut reovim_spell_language_recursive,
    starting: &raw const starting,
    missing_event: EVENT_SPELLFILEMISSING,
    invalid_redraw: UPD_NOT_VALID,
    invalid_argument: c"E474: Invalid argument".as_ptr().cast(),
};

/// Referenced by `normal.c`.
#[unsafe(no_mangle)]
pub static reovim_spell_navigation_host: NavigationHost = NavigationHost {
    lookup: &raw const reovim_spell_lookup_host,
    lines: &raw const reovim_memline_host,
    syntax: &raw const reovim_syntax_host,
    decorations: &raw const reovim_decoration_lifecycle_host,
    input: &raw const reovim_os_input_host,
    // win_T.w_buffer, win_T.w_cursor, buf_T.b_ml + ml_line_count, synblock_T.b_p_spo_flags
    offsets: [8, 136, 8, 1120],
    no_plain: OPT_SPO_FLAG_NOPLAINBUFFER,
    attribute_count: HLF_COUNT,
    interrupted: &raw const got_int,
    wrapscan: &raw const p_ws,
    need_cap: &raw mut spell_expand_need_cap,
    suggest: entry_spell_suggest_list,
    warning: reovim_spell_navigation_warning,
};

pub(crate) static reovim_spell_output_host: OutputHost = OutputHost {
    navigation: &raw const reovim_spell_navigation_host,
    commands: &raw const reovim_ex_service_host,
    messages: &raw const reovim_message_core_host,
    completion: &raw const reovim_complete_host,
    search: &raw const reovim_search_host,
    changes: &raw const reovim_storage_change_host,
    undo: &raw const reovim_storage_undo_host,
    printing: &raw const reovim_printing_host,
    buffers: &raw const reovim_storage_buffer_host,
    option_ids: [OPT_SPELLLANG, OPT_SPELL],
    invalid_redraw: UPD_NOT_VALID,
    io: &raw mut IObuff,
    io_capacity: IOSIZE,
};

// --- From spellfile.c (11 host tables) ---

pub(crate) static reovim_spell_file_read_host: ReadHost = ReadHost {
    language: &raw const reovim_spell_language_host,
    verbose: &raw const p_verbose,
    reading: reovim_spell_file_reading,
};

pub(crate) static reovim_spell_wordtree_host: WordTreeHost = WordTreeHost {
    read: &raw const reovim_spell_file_read_host,
    got_int: &raw const got_int,
    verbose: &raw const p_verbose,
    compress_start: &raw const compress_start,
    compress_inc: &raw const compress_inc,
    compress_added: &raw const compress_added,
    removed: &raw const hash_removed,
    compressing: reovim_spell_wordtree_compressing,
    compressed: reovim_spell_wordtree_compressed,
    foldroot: 0,
    foldwcount: 8,
    keeproot: 16,
    keepwcount: 24,
    sugtree: 40,
    blocks: 48,
    blocks_cnt: 56,
    compress_cnt: 64,
    first_free: 72,
    free_count: 80,
    msg_count: 144,
    verbose_flag: 140,
    debug: ptr::null(),
};

pub(crate) static reovim_spell_affix_host: AffixHost = AffixHost {
    tree: &raw const reovim_spell_wordtree_host,
    reading: reovim_spell_affix_reading,
    conv_active: reovim_spell_affix_conv_active,
    convert: reovim_spell_affix_convert,
    conv_setup_failed: reovim_spell_affix_conv_setup_failed,
    conv_fail: reovim_spell_affix_conv_fail,
    pfx_flags: PFX_FLAGS,
    wfp_nc: WFP_NC,
    wfp_up: WFP_UP,
    wfp_comppermit: WFP_COMPPERMIT,
    wfp_compforbid: WFP_COMPFORBID,
    comp_checkdup: COMP_CHECKDUP,
    comp_checkrep: COMP_CHECKREP,
    comp_checkcase: COMP_CHECKCASE,
    comp_checktriple: COMP_CHECKTRIPLE,
    ascii: 96,
    info: 152,
    rep: 184,
    repsal: 208,
    sal: 232,
    map: 608,
    comppat: 656,
    nobreak: 688,
    nosplitsugs: 276,
    nocompoundsugs: 280,
    nosugfile: 272,
    newprefid: 728,
    newcompid: 732,
    prefcond: 704,
    prefroot: 32,
    followup: 284,
    collapse: 288,
    rem_accents: 600,
    commonwords: 296,
    clear_chartab: 104,
    compmax: 640,
    compminlen: 644,
    compsylmax: 648,
    compoptions: 652,
    compflags: 680,
    syllable: 696,
    sofofr: 256,
    sofoto: 264,
    midword: 632,
};

pub(crate) static reovim_spell_wordfile_host: WordFileHost = WordFileHost {
    affix: &raw const reovim_spell_affix_host,
    reading_dic: reovim_spell_wordfile_reading_dic,
    reading_words: reovim_spell_wordfile_reading_words,
    progress: reovim_spell_wordfile_progress,
    ignored: reovim_spell_wordfile_ignored,
    region: 108,
    region_count: 160,
    region_name: 164,
};

pub(crate) static reovim_spell_sugtable_host: SugTableHost = SugTableHost {
    affix: &raw const reovim_spell_affix_host,
    append: reovim_spell_sugtable_append,
    spellbuf: 88,
};

pub(crate) static reovim_spell_write_host: WriteHost = WriteHost {
    words: &raw const reovim_spell_wordfile_host,
    isw: (&raw const spelltab).cast::<u8>().wrapping_add(0).cast(),
    isu: (&raw const spelltab).cast::<u8>().wrapping_add(256).cast(),
    fold: (&raw const spelltab).cast::<u8>().wrapping_add(512),
    add: 100,
    memtot: 136,
    sugtime: 592,
};

pub(crate) static reovim_spell_sugfile_host: SugFileHost = SugFileHost {
    write: &raw const reovim_spell_write_host,
    table: &raw const reovim_spell_sugtable_host,
    line_count: reovim_spell_sugfile_line_count,
    line: reovim_spell_sugfile_line,
    verbose_enter,
    verbose_leave,
    say: reovim_spell_sugfile_show,
};

pub(crate) static reovim_spell_command_host: SpellCommandHost = SpellCommandHost {
    affix: &raw const reovim_spell_affix_host,
    msm: &raw const p_msm,
    compress_start: &raw mut compress_start,
    compress_inc: &raw mut compress_inc,
    compress_added: &raw mut compress_added,
    first_lang: &raw const first_lang,
    add_word: reovim_spell_command_add_word,
    arglist: reovim_spell_command_arglist,
    mkspell: reovim_spell_command_mkspell,
    cmd_wrong: CMD_SPELLWRONG,
    cmd_rare: CMD_SPELLRARE,
    cmd_undo: CMD_SPELLUNDO,
    add_good: SPELL_ADD_GOOD,
    add_bad: SPELL_ADD_BAD,
    add_rare: SPELL_ADD_RARE,
    arg: 0,
    cmdidx: 64,
    forceit: 76,
    line2: 88,
};

pub(crate) static reovim_spell_sugload_host: SugLoadHost = SugLoadHost {
    table: &raw const reovim_spell_sugtable_host,
};

pub(crate) static reovim_spell_builder_host: BuilderHost = BuilderHost {
    sugfile: &raw const reovim_spell_sugfile_host,
    command: &raw const reovim_spell_command_host,
    spin_size: SPELLINFO_SIZE,
    conv_none: reovim_spell_builder_conv_none,
    conv_reset: reovim_spell_builder_conv_reset,
};

/// Referenced by `normal.c`.
#[unsafe(no_mangle)]
pub static reovim_spell_wordlist_host: WordListHost = WordListHost {
    builder: &raw const reovim_spell_builder_host,
    message: reovim_spell_wordlist_message,
    int_wordlist: &raw mut int_wordlist,
    find_buffer: reovim_spell_wordlist_find_buffer,
    buffer_changed: reovim_spell_wordlist_changed,
    buffer_reload: reovim_spell_wordlist_reload,
    set_spellfile: reovim_spell_wordlist_set,
    add_bad: SPELL_ADD_BAD,
    add_rare: SPELL_ADD_RARE,
};

// --- From spellsuggest.c (7 host tables) ---

pub(crate) static reovim_spell_score_host: ScoreHost = ScoreHost {
    dictionary: &raw const reovim_spell_dictionary_host,
};

pub(crate) static reovim_spell_suglist_host: ListHost = ListHost {
    score: &raw const reovim_spell_score_host,
    navigation: &raw const reovim_spell_navigation_host,
};

pub(crate) static reovim_spell_sugsound_host: SoundHost = SoundHost {
    list: &raw const reovim_spell_suglist_host,
    walk: &raw const reovim_spell_sugwalk_host,
    sps_flags: &raw const sps_flags,
    profiled: false,
};

pub(crate) static reovim_spell_sugdrive_host: DriveHost = DriveHost {
    sound: &raw const reovim_spell_sugsound_host,
    sugload: &raw const reovim_spell_sugload_host,
    sps: &raw const p_sps,
    sps_flags: &raw mut sps_flags,
    sps_limit: &raw mut sps_limit,
    got_int: &raw mut got_int,
    expr_each: reovim_spell_sugdrive_expr_each,
    notopen: reovim_spell_sugdrive_notopen,
};

pub(crate) static reovim_spell_sugfind_host: FindHost = FindHost {
    drive: &raw const reovim_spell_sugdrive_host,
    timeout: &raw mut spell_suggest_timeout,
};

pub(crate) static reovim_spell_sugcommand_host: SugCommandHost = SugCommandHost {
    find: &raw const reovim_spell_sugfind_host,
    normal: &raw const reovim_normal_mode_host,
    undo: &raw const reovim_storage_undo_host,
    changes: &raw const reovim_storage_change_host,
    message: reovim_spell_sugcommand_message,
};

pub(crate) static reovim_spell_sugwalk_host: WalkHost = WalkHost {
    find: &raw const reovim_spell_sugfind_host,
};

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
    unsafe {
        lookup::reovim_spell_lookup_check(
            wp,
            ptr,
            attrp,
            capcol,
            docount,
            &raw const reovim_spell_lookup_host,
        )
    }
}

/// # Safety
/// Matches C `match_checkcompoundpattern` ABI contract.
#[unsafe(export_name = "match_checkcompoundpattern")]
pub unsafe extern "C" fn entry_match_checkcompoundpattern(
    ptr: *mut u8,
    wlen: i32,
    gap: *mut GArray,
) -> bool {
    unsafe {
        dictionary::reovim_spell_dictionary_compound_pattern(
            ptr,
            wlen,
            gap,
            &raw const reovim_spell_dictionary_host,
        )
    }
}

/// # Safety
/// Matches C `can_compound` ABI contract.
#[unsafe(export_name = "can_compound")]
pub unsafe extern "C" fn entry_can_compound(
    slang: *mut Slang,
    word: *const u8,
    flags: *const u8,
) -> bool {
    unsafe {
        dictionary::reovim_spell_dictionary_compound(
            slang,
            word,
            flags,
            &raw const reovim_spell_dictionary_host,
        )
    }
}

/// # Safety
/// Matches C `match_compoundrule` ABI contract.
#[unsafe(export_name = "match_compoundrule")]
pub unsafe extern "C" fn entry_match_compoundrule(slang: *mut Slang, compflags: *const u8) -> bool {
    unsafe {
        dictionary::reovim_spell_dictionary_compound_rule(
            slang,
            compflags,
            &raw const reovim_spell_dictionary_host,
        )
    }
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
        dictionary::reovim_spell_dictionary_prefix(
            totprefcnt,
            arridx,
            flags,
            word,
            slang,
            cond_req,
            &raw const reovim_spell_dictionary_host,
        )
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
    unsafe { characters::reovim_spell_check_window(wp, &raw const reovim_spell_character_host) }
}

/// # Safety
/// Matches C `no_spell_checking` ABI contract.
#[unsafe(export_name = "no_spell_checking")]
pub unsafe extern "C-unwind" fn entry_no_spell_checking(wp: *mut c_void) -> bool {
    unsafe { characters::reovim_spell_no_check(wp, &raw const reovim_spell_character_host) }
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
    unsafe {
        characters::reovim_spell_cat_line(buf, line, maxlen, &raw const reovim_spell_character_host)
    }
}

/// # Safety
/// Matches C `spell_enc` ABI contract.
#[unsafe(export_name = "spell_enc")]
pub unsafe extern "C" fn entry_spell_enc() -> *mut u8 {
    unsafe { characters::reovim_spell_encoding(&raw const reovim_spell_character_host) }
}

/// # Safety
/// Matches C `slang_alloc` ABI contract.
#[unsafe(export_name = "slang_alloc")]
pub unsafe extern "C" fn entry_slang_alloc(lang: *mut u8) -> *mut Slang {
    unsafe {
        dictionary::reovim_spell_dictionary_alloc(lang, &raw const reovim_spell_dictionary_host)
    }
}

/// # Safety
/// Matches C `slang_free` ABI contract.
#[unsafe(export_name = "slang_free")]
pub unsafe extern "C" fn entry_slang_free(lp: *mut Slang) {
    unsafe { dictionary::reovim_spell_dictionary_free(lp, &raw const reovim_spell_dictionary_host) }
}

/// # Safety
/// Matches C `slang_clear` ABI contract.
#[unsafe(export_name = "slang_clear")]
pub unsafe extern "C" fn entry_slang_clear(lp: *mut Slang) {
    unsafe {
        dictionary::reovim_spell_dictionary_clear(lp, &raw const reovim_spell_dictionary_host)
    }
}

/// # Safety
/// Matches C `slang_clear_sug` ABI contract.
#[unsafe(export_name = "slang_clear_sug")]
pub unsafe extern "C" fn entry_slang_clear_sug(lp: *mut Slang) {
    unsafe {
        dictionary::reovim_spell_dictionary_suggestion_clear(
            lp,
            &raw const reovim_spell_dictionary_host,
        )
    }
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
    unsafe {
        dictionary::reovim_spell_dictionary_count_word(
            lp,
            word,
            len,
            count,
            &raw const reovim_spell_dictionary_host,
        )
    }
}

/// # Safety
/// Matches C `byte_in_str` ABI contract.
#[unsafe(export_name = "byte_in_str")]
pub unsafe extern "C" fn entry_byte_in_str(text: *mut u8, n: i32) -> bool {
    unsafe { characters::reovim_spell_byte_in(text, n, &raw const reovim_spell_character_host) }
}

/// # Safety
/// Matches C `init_syl_tab` ABI contract.
#[unsafe(export_name = "init_syl_tab")]
pub unsafe extern "C" fn entry_init_syl_tab(slang: *mut Slang) -> i32 {
    unsafe {
        dictionary::reovim_spell_dictionary_syllable_init(
            slang,
            &raw const reovim_spell_dictionary_host,
        )
    }
}

/// # Safety
/// Matches C `parse_spelllang` ABI contract.
#[unsafe(export_name = "parse_spelllang")]
pub unsafe extern "C-unwind" fn entry_parse_spelllang(wp: *mut c_void) -> *mut u8 {
    unsafe { language::reovim_spell_language_parse(wp, &raw const reovim_spell_language_host) }
}

/// # Safety
/// Matches C `captype` ABI contract.
#[unsafe(export_name = "captype")]
pub unsafe extern "C" fn entry_captype(word: *const u8, end: *const u8) -> i32 {
    unsafe { characters::reovim_spell_caps(word, end, &raw const reovim_spell_character_host) }
}

/// # Safety
/// Matches C `spell_delete_wordlist` ABI contract.
#[unsafe(export_name = "spell_delete_wordlist")]
pub unsafe extern "C" fn entry_spell_delete_wordlist() {
    unsafe {
        dictionary::reovim_spell_dictionary_wordlist_delete(&raw const reovim_spell_dictionary_host)
    }
}

/// # Safety
/// Matches C `spell_free_all` ABI contract.
#[unsafe(export_name = "spell_free_all")]
pub unsafe extern "C" fn entry_spell_free_all() {
    unsafe { dictionary::reovim_spell_dictionary_free_all(&raw const reovim_spell_dictionary_host) }
}

/// # Safety
/// Matches C `spell_reload` ABI contract.
#[unsafe(export_name = "spell_reload")]
pub unsafe extern "C-unwind" fn entry_spell_reload() {
    unsafe { dictionary::reovim_spell_dictionary_reload(&raw const reovim_spell_dictionary_host) }
}

/// # Safety
/// Matches C `open_spellbuf` ABI contract.
#[unsafe(export_name = "open_spellbuf")]
pub unsafe extern "C" fn entry_open_spellbuf() -> *mut c_void {
    unsafe { dictionary::reovim_spell_dictionary_open(&raw const reovim_spell_dictionary_host) }
}

/// # Safety
/// Matches C `close_spellbuf` ABI contract.
#[unsafe(export_name = "close_spellbuf")]
pub unsafe extern "C" fn entry_close_spellbuf(buf: *mut c_void) {
    unsafe {
        dictionary::reovim_spell_dictionary_close(buf, &raw const reovim_spell_dictionary_host)
    }
}

/// # Safety
/// Matches C `clear_spell_chartab` ABI contract.
#[unsafe(export_name = "clear_spell_chartab")]
pub unsafe extern "C" fn entry_clear_spell_chartab(sp: *mut Table) {
    unsafe { characters::reovim_spell_table_clear(sp, &raw const reovim_spell_character_host) }
}

/// # Safety
/// Matches C `init_spell_chartab` ABI contract.
#[unsafe(export_name = "init_spell_chartab")]
pub unsafe extern "C" fn entry_init_spell_chartab() {
    unsafe { characters::reovim_spell_table_init(&raw const reovim_spell_character_host) }
}

/// # Safety
/// Matches C `spell_iswordp` ABI contract.
#[unsafe(export_name = "spell_iswordp")]
pub unsafe extern "C" fn entry_spell_iswordp(p: *const u8, wp: *const c_void) -> bool {
    unsafe { characters::reovim_spell_isword(p, wp, &raw const reovim_spell_character_host) }
}

/// # Safety
/// Matches C `spell_iswordp_nmw` ABI contract.
#[unsafe(export_name = "spell_iswordp_nmw")]
pub unsafe extern "C" fn entry_spell_iswordp_nmw(p: *const u8, wp: *mut c_void) -> bool {
    unsafe { characters::reovim_spell_isword_nmw(p, wp, &raw const reovim_spell_character_host) }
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
    unsafe {
        characters::reovim_spell_casefold(
            wp,
            text,
            len,
            buf,
            buflen,
            &raw const reovim_spell_character_host,
        )
    }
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
    unsafe { output::reovim_spell_output_replace(eap, &raw const reovim_spell_output_host) }
}

/// # Safety
/// Matches C `onecap_copy` ABI contract.
#[unsafe(export_name = "onecap_copy")]
pub unsafe extern "C" fn entry_onecap_copy(word: *const u8, wcopy: *mut u8, upper: bool) {
    unsafe {
        characters::reovim_spell_onecap(word, wcopy, upper, &raw const reovim_spell_character_host)
    }
}

/// # Safety
/// Matches C `allcap_copy` ABI contract.
#[unsafe(export_name = "allcap_copy")]
pub unsafe extern "C" fn entry_allcap_copy(word: *const u8, wcopy: *mut u8) {
    unsafe { characters::reovim_spell_allcap(word, wcopy, &raw const reovim_spell_character_host) }
}

/// # Safety
/// Matches C `nofold_len` ABI contract.
#[unsafe(export_name = "nofold_len")]
pub unsafe extern "C" fn entry_nofold_len(fword: *mut u8, flen: i32, word: *mut u8) -> i32 {
    unsafe {
        characters::reovim_spell_nofold_length(
            fword,
            flen,
            word,
            &raw const reovim_spell_character_host,
        )
    }
}

/// # Safety
/// Matches C `make_case_word` ABI contract.
#[unsafe(export_name = "make_case_word")]
pub unsafe extern "C" fn entry_make_case_word(fword: *mut u8, cword: *mut u8, flags: i32) {
    unsafe {
        characters::reovim_spell_make_case(
            fword,
            cword,
            flags,
            &raw const reovim_spell_character_host,
        )
    }
}

/// # Safety
/// Matches C `eval_soundfold` ABI contract.
#[unsafe(export_name = "eval_soundfold")]
pub unsafe extern "C" fn entry_eval_soundfold(word: *const u8) -> *mut u8 {
    unsafe { phonetic::reovim_spell_phonetic_eval(word, &raw const reovim_spell_dictionary_host) }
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
    unsafe {
        phonetic::reovim_spell_phonetic_fold(
            slang,
            inword,
            folded,
            res,
            &raw const reovim_spell_dictionary_host,
        )
    }
}

/// # Safety
/// Matches C `ex_spellinfo` ABI contract.
#[unsafe(export_name = "ex_spellinfo")]
pub unsafe extern "C-unwind" fn entry_ex_spellinfo(eap: *mut Exarg) {
    unsafe { output::reovim_spell_output_info(eap, &raw const reovim_spell_output_host) }
}

/// # Safety
/// Matches C `ex_spelldump` ABI contract.
#[unsafe(export_name = "ex_spelldump")]
pub unsafe extern "C-unwind" fn entry_ex_spelldump(eap: *mut Exarg) {
    unsafe { output::reovim_spell_output_ex_dump(eap, &raw const reovim_spell_output_host) }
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
    unsafe {
        output::reovim_spell_output_dump(
            pat,
            ic,
            dir,
            dumpflags_arg,
            &raw const reovim_spell_output_host,
        )
    }
}

/// # Safety
/// Matches C `spell_to_word_end` ABI contract.
#[unsafe(export_name = "spell_to_word_end")]
pub unsafe extern "C" fn entry_spell_to_word_end(start: *mut u8, win: *mut c_void) -> *mut u8 {
    unsafe { characters::reovim_spell_word_end(start, win, &raw const reovim_spell_character_host) }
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
    unsafe { characters::reovim_spell_valid_language(val, &raw const reovim_spell_character_host) }
}

/// # Safety
/// Matches C `valid_spellfile` ABI contract.
#[unsafe(export_name = "valid_spellfile")]
pub unsafe extern "C" fn entry_valid_spellfile(val: *const u8) -> bool {
    unsafe { characters::reovim_spell_valid_file(val, &raw const reovim_spell_character_host) }
}

/// # Safety
/// Matches C `did_set_spell_option` ABI contract.
#[unsafe(export_name = "did_set_spell_option")]
pub unsafe extern "C-unwind" fn entry_did_set_spell_option() -> *const u8 {
    unsafe { language::reovim_spell_language_option(&raw const reovim_spell_language_host) }
}

/// # Safety
/// Matches C `compile_cap_prog` ABI contract.
#[unsafe(export_name = "compile_cap_prog")]
pub unsafe extern "C-unwind" fn entry_compile_cap_prog(synblock: *mut c_void) -> *const u8 {
    unsafe {
        language::reovim_spell_language_compile(synblock, &raw const reovim_spell_language_host)
    }
}

// ============================================================================
// Exported C entry points from spellfile.c (6 + 1 layout functions)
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
    unsafe {
        file_read::reovim_spell_file_load(
            fname,
            lang,
            old_lp,
            silent,
            &raw const reovim_spell_file_read_host,
        )
    }
}

/// # Safety
/// Matches C `suggest_load_files` ABI contract.
#[unsafe(export_name = "suggest_load_files")]
pub unsafe extern "C-unwind" fn entry_suggest_load_files() {
    unsafe { sugload::reovim_spell_sugload_files(&raw const reovim_spell_sugload_host) }
}

/// # Safety
/// Matches C `spell_check_msm` ABI contract.
#[unsafe(export_name = "spell_check_msm")]
pub unsafe extern "C" fn entry_spell_check_msm() -> i32 {
    unsafe { commands::reovim_spell_command_check_msm(&raw const reovim_spell_command_host) }
}

/// # Safety
/// Matches C `ex_mkspell` ABI contract.
#[unsafe(export_name = "ex_mkspell")]
pub unsafe extern "C-unwind" fn entry_ex_mkspell(eap: *mut c_void) {
    unsafe { commands::reovim_spell_command_ex_mkspell(eap, &raw const reovim_spell_command_host) }
}

/// # Safety
/// Matches C `ex_spell` ABI contract.
#[unsafe(export_name = "ex_spell")]
pub unsafe extern "C-unwind" fn entry_ex_spell(eap: *mut c_void) {
    unsafe { commands::reovim_spell_command_ex_spell(eap, &raw const reovim_spell_command_host) }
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

/// # Safety
/// `out` must have room for 12 `usize` entries (checked by `tests/spell_wordtree_layout.py`).
#[unsafe(export_name = "reovim_spell_wordtree_native_layout")]
pub unsafe extern "C" fn entry_wordtree_native_layout(out: *mut usize) -> usize {
    let values: [usize; 12] = [
        size_of::<WordTreeHost>(),
        48, // sizeof(wordnode_T)
        8,  // offsetof(wordnode_T, wn_u2)
        16, // offsetof(wordnode_T, wn_child)
        24, // offsetof(wordnode_T, wn_sibling)
        32, // offsetof(wordnode_T, wn_refs)
        36, // offsetof(wordnode_T, wn_byte)
        37, // offsetof(wordnode_T, wn_affixID)
        38, // offsetof(wordnode_T, wn_flags)
        40, // offsetof(wordnode_T, wn_region)
        8,  // offsetof(sblock_T, sb_next)
        16, // offsetof(sblock_T, sb_data)
    ];
    unsafe { ptr::copy_nonoverlapping(values.as_ptr(), out, values.len()) };
    values.len()
}

// ============================================================================
// Exported C entry points from spellsuggest.c (3 functions)
// ============================================================================

/// # Safety
/// Matches C `spell_check_sps` ABI contract.
#[unsafe(export_name = "spell_check_sps")]
pub unsafe extern "C" fn entry_spell_check_sps() -> i32 {
    unsafe { suggest_drive::reovim_spell_sugdrive_check_sps(&raw const reovim_spell_sugdrive_host) }
}

/// # Safety
/// Matches C `spell_suggest` ABI contract.
#[unsafe(export_name = "spell_suggest")]
pub unsafe extern "C-unwind" fn entry_spell_suggest(count: i32) {
    unsafe {
        suggest_command::reovim_spell_sugcommand(count, &raw const reovim_spell_sugcommand_host)
    }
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
    unsafe {
        suggest_drive::reovim_spell_sugdrive_list(
            gap,
            word,
            maxcount,
            need_cap,
            interactive,
            &raw const reovim_spell_sugfind_host,
        )
    }
}
