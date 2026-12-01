//! Regex compiler/executor kernels borrow C state; allocation and host services stay C-owned.
pub mod boundaries;
use crate::{
    garray::{self, GArray},
    unicode, utf8,
    value::{StaticList10, Value},
};
mod bt;
use reovim_text::regex_cache as cache;
use reovim_text::regex_equivalence as equivalence;
mod nfa;
mod substitute;
pub(crate) mod upcall_exports;
use core::{
    ffi::c_void,
    mem::{offset_of, size_of},
    ptr,
    sync::atomic::{AtomicU64, Ordering},
};

pub(super) static REGCOMP_COUNT: AtomicU64 = AtomicU64::new(0);

pub(crate) fn dump_regcomp_stats_if_requested() {
    if let Ok(path) = std::env::var("RVI_REGCOMP_STATS_PATH") {
        let count = REGCOMP_COUNT.load(Ordering::Relaxed);
        let _ = std::fs::write(path, count.to_string());
    }
}
pub(crate) use substitute::{reovim_vim_regsub, reovim_vim_regsub_multi};

use crate::decoration_provider::reovim_message_core_host;
use crate::foundations::memory_retired::reovim_allocation_host;
use crate::input::os::retired::reovim_os_input_host;
use crate::startup::globals_retired;
use crate::storage::memline::native::REOVIM_MEMLINE_HOST;
use crate::value::{
    expression::{
        evaluator::vars::retired::reovim_evaluator_host, text::retired::reovim_text_host,
    },
    mbyte::retired::reovim_mbyte_host,
    typval_retired::reovim_value_host,
};

use crate::ffi::libc_ext::{atoi, snprintf, strchr, strncmp, strnlen, strstr, strtol};
use crate::foundations::garray_retired::reovim_array_host;
pub(crate) use crate::grapheme::utf8proc_grapheme_break_stateful;
use crate::text_unicode::reovim_utf8proc_decompose_casefold as utf8proc_decompose_char;

impl RegexHost {
    #[inline(always)]
    pub(crate) unsafe fn alloc(&self, size: usize) -> *mut c_void {
        unsafe { crate::allocation::reovim_xmalloc(size, &raw const reovim_allocation_host) }
    }
    #[inline(always)]
    pub(crate) unsafe fn free(&self, ptr: *mut c_void) {
        unsafe { crate::allocation::reovim_xfree(ptr, &raw const reovim_allocation_host) }
    }
    #[inline(always)]
    pub(crate) const fn bt_program_offset(&self) -> usize {
        45
    }
    #[inline(always)]
    pub(crate) const fn buffer_line_count(&self) -> usize {
        8
    }
    #[inline(always)]
    pub(crate) const fn buffer_tabstop(&self) -> usize {
        10696
    }
    #[inline(always)]
    pub(crate) const fn window_curswant(&self) -> usize {
        148
    }
    #[inline(always)]
    pub(crate) const fn buffer_visual_start(&self) -> usize {
        1424
    }
    #[inline(always)]
    pub(crate) const fn buffer_visual_end(&self) -> usize {
        1436
    }
    #[inline(always)]
    pub(crate) const fn buffer_visual_mode(&self) -> usize {
        1448
    }
    #[inline(always)]
    pub(crate) const fn buffer_visual_want(&self) -> usize {
        1452
    }
    #[inline(always)]
    pub(crate) const fn backpos_size(&self) -> i32 {
        16
    }
    #[inline]
    pub(crate) unsafe fn calloc(&self, count: usize, size: usize) -> *mut c_void {
        unsafe { crate::allocation::reovim_xcalloc(count, size, &raw const reovim_allocation_host) }
    }
    #[inline]
    pub(crate) unsafe fn message(&self, msg: *const u8) {
        unsafe {
            let translated = (crate::input::prompt::prompt_hf::translate)(msg);
            crate::message::reovim_emsg(translated, &raw const reovim_message_core_host);
        }
    }
    #[inline]
    pub(crate) unsafe fn message_arg(&self, msg: *const u8, arg: *const u8) {
        unsafe {
            let translated = (crate::input::prompt::prompt_hf::translate)(msg);
            snprintf(
                reovim_message_core_host.error_buffer(),
                reovim_message_core_host.io_capacity(),
                translated,
                arg,
            );
            crate::message::reovim_semsg(&raw const reovim_message_core_host);
        }
    }
    #[inline]
    pub(crate) unsafe fn switch_message(&self, pat: *const u8) {
        unsafe {
            crate::message::reovim_verbose_enter(&raw const reovim_message_core_host);
            let msg = (crate::input::prompt::prompt_hf::translate)(
                c"Switching to backtracking RE engine for pattern: "
                    .as_ptr()
                    .cast(),
            );
            crate::message::reovim_msg_puts(msg, &raw const reovim_message_core_host);
            crate::message::reovim_msg_puts(pat, &raw const reovim_message_core_host);
            crate::message::reovim_verbose_leave(&raw const reovim_message_core_host);
        }
    }
    #[inline]
    pub(crate) unsafe fn internal_message(&self, msg: *const u8) {
        unsafe {
            let translated = (crate::input::prompt::prompt_hf::translate)(msg);
            crate::message::reovim_iemsg(translated, &raw const reovim_message_core_host);
        }
    }
    #[inline]
    pub(crate) unsafe fn fold(&self, c: i32) -> i32 {
        unsafe { crate::text_unicode::reovim_text_fold(c, 1024, utf8proc_decompose_char) }
    }
    #[inline]
    pub(crate) unsafe fn compare(&self, a: *const u8, b: *const u8, na: usize, nb: usize) -> i32 {
        unsafe {
            crate::text_unicode::reovim_text_utf_compare(
                a,
                b,
                na,
                nb,
                1024,
                utf8proc_decompose_char,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn strnicmp(&self, a: *const u8, b: *const u8, n: usize) -> i32 {
        unsafe {
            crate::text_unicode::reovim_text_utf_compare(a, b, n, n, 1024, utf8proc_decompose_char)
        }
    }
    #[inline]
    pub(crate) unsafe fn get_line(&self, buf: *mut c_void, line: i32) -> *mut u8 {
        unsafe {
            crate::storage::memline::reovim_ml_get_buf(buf, line, &raw const REOVIM_MEMLINE_HOST.0)
        }
    }
    #[inline]
    pub(crate) unsafe fn cpo(&self) {
        unsafe {
            crate::regex::boundaries::reovim_regex_cpo_flags(&raw const reovim_regex_boundary_host);
        }
    }
    #[inline]
    pub(crate) unsafe fn poll_breakcheck(&self) {
        unsafe {
            crate::input::os::reovim_os_breakcheck(&raw const reovim_os_input_host);
        }
    }
    #[inline]
    pub(crate) unsafe fn getdigits(&self, pp: *mut *mut u8, strict: bool, def: i32) -> i32 {
        unsafe {
            crate::value::expression::text::reovim_getdigits_int(
                &raw const reovim_text_host,
                pp,
                strict,
                def,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn iscomposing(&self, c: i32) -> bool {
        unsafe { crate::value::mbyte::iscomposing_legacy_direct(c) }
    }
    #[inline]
    pub(crate) unsafe fn grow(&self, array: *mut GArray, count: i32) {
        unsafe {
            crate::garray::reovim_ga_grow(&raw const reovim_array_host, array, count);
        }
    }
    #[inline]
    pub(crate) unsafe fn is_ident(&self, c: i32) -> bool {
        unsafe { crate::text::reovim_text_chartab(c, reovim_text_host.chartab(), 0x20, false) }
    }
    #[inline]
    pub(crate) unsafe fn is_word(&self, c: i32) -> bool {
        unsafe {
            crate::regex::boundaries::reovim_regex_word(c, &raw const reovim_regex_boundary_host)
        }
    }
    #[inline]
    pub(crate) unsafe fn word_text(&self, p: *const u8, buf: *const c_void) -> bool {
        unsafe {
            crate::value::expression::text::reovim_vim_iswordp_buf(
                &raw const reovim_text_host,
                p,
                buf.cast_mut(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn recursive_error(&self) {
        unsafe { self.message(c"E956: Cannot use pattern recursively".as_ptr().cast()) }
    }
    #[inline]
    pub(crate) unsafe fn sub_too_long(&self) {
        unsafe { self.message(c"E1240: Resulting text too long".as_ptr().cast()) }
    }
    #[inline]
    pub(crate) unsafe fn is_print(&self, c: i32) -> bool {
        unsafe { crate::value::mbyte::isprintc_direct(c) }
    }
    #[inline]
    pub(crate) unsafe fn is_lower(&self, c: i32) -> bool {
        unsafe { crate::value::mbyte::reovim_mb_islower(c, &raw const reovim_mbyte_host) }
    }
    #[inline]
    pub(crate) unsafe fn is_upper(&self, c: i32) -> bool {
        unsafe { crate::value::mbyte::reovim_mb_isupper(c, &raw const reovim_mbyte_host) }
    }
    #[inline]
    pub(crate) unsafe fn mark_position(&self, buf: *mut c_void, name: i32, pos: *mut Pos) -> bool {
        unsafe {
            let fm = crate::upcalls_l5_edit::reovim_upcall_l5e_m_get(
                buf,
                *self.current_win(),
                ptr::null_mut(),
                0,
                name,
            );
            if fm.is_null() {
                return false;
            }
            *pos = Pos {
                line: (*fm).position.line,
                col: (*fm).position.col,
            };
            true
        }
    }
    #[inline]
    pub(crate) unsafe fn case_upper(&self, c: i32) -> i32 {
        unsafe { crate::value::mbyte::reovim_mb_toupper(c, &raw const reovim_mbyte_host) }
    }
    #[inline]
    pub(crate) unsafe fn case_lower(&self, c: i32) -> i32 {
        unsafe { crate::value::mbyte::reovim_mb_tolower(c, &raw const reovim_mbyte_host) }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Pos {
    pub line: i32,
    pub col: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union Location {
    pub ptr: *mut u8,
    pub pos: Pos,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Saved {
    pub location: Location,
    pub len: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SaveExpr {
    pub location: Location,
}
#[repr(C)]
pub struct RegItem {
    pub state: i32,
    pub no: i16,
    pub scan: *mut u8,
    pub saved: Saved,
}
#[repr(C)]
pub struct Behind {
    pub after: Saved,
    pub behind: Saved,
    pub need_clear: i32,
    pub start: [SaveExpr; 10],
    pub end: [SaveExpr; 10],
}
#[repr(C)]
pub struct ParseState {
    pub parse: *mut u8,
    pub prev_len: i32,
    pub current: i32,
    pub prev: i32,
    pub prevprev: i32,
    pub next: i32,
    pub start: i32,
    pub prev_start: i32,
    pub groups: i32,
}
pub use crate::value::abi_types::{Match, Prog};
#[repr(C)]
pub struct MultiMatch {
    pub prog: *mut Prog,
    pub start: [Pos; 10],
    pub end: [Pos; 10],
    pub col: i32,
    pub ic: i32,
    pub maxcol: i32,
}
#[repr(C)]
pub struct ExtMatch {
    pub refs: i16,
    pub matches: [*mut u8; 10],
}
#[repr(C)]
pub struct Rex {
    pub single: *mut Match,
    pub multi: *mut MultiMatch,
    pub startp: *mut *mut u8,
    pub endp: *mut *mut u8,
    pub startpos: *mut Pos,
    pub endpos: *mut Pos,
    pub win: *mut c_void,
    pub buf: *mut c_void,
    pub first: i32,
    pub maxline: i32,
    pub linebreak: bool,
    pub line_number: i32,
    pub line: *mut u8,
    pub input: *mut u8,
    pub clear: i32,
    pub clear_z: i32,
    pub ic: bool,
    pub icombine: bool,
    pub nobreak: bool,
    pub maxcol: i32,
    pub zend: i32,
    pub backref: i32,
    pub groups: i32,
    pub listid: i32,
    pub alt_listid: i32,
    pub zgroups: i32,
}
#[repr(C)]
pub struct SubMatch {
    pub single: *mut Match,
    pub multi: *mut MultiMatch,
    pub first: i32,
    pub maxline: i32,
    pub linebreak: i32,
}
#[repr(C)]
pub struct State {
    pub c: i32,
    pub out: *mut State,
    pub out1: *mut State,
    pub id: i32,
    pub last: [i32; 2],
    pub val: i32,
}
#[repr(C)]
pub union PtrList {
    pub next: *mut PtrList,
    pub state: *mut State,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Frag {
    pub start: *mut State,
    pub out: *mut PtrList,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MultiPos {
    pub start_line: i32,
    pub end_line: i32,
    pub start_col: i32,
    pub end_col: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LinePos {
    pub start: *mut u8,
    pub end: *mut u8,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union Positions {
    pub multi: [MultiPos; 10],
    pub single: [LinePos; 10],
}
#[repr(C)]
pub struct Sub {
    pub used: i32,
    pub positions: Positions,
    pub original_col: i32,
}
#[repr(C)]
pub struct Subs {
    pub normal: Sub,
    pub syntax: Sub,
}
#[repr(C)]
pub struct Pim {
    pub result: i32,
    pub state: *mut State,
    pub subs: Subs,
    pub end: Location,
}
#[repr(C)]
pub struct Thread {
    pub state: *mut State,
    pub count: i32,
    pub pim: Pim,
    pub subs: Subs,
}
#[repr(C)]
pub struct StateList {
    pub threads: *mut Thread,
    pub n: i32,
    pub len: i32,
    pub id: i32,
    pub has_pim: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct FirstByteSet {
    pub exact_mask: u128,
    pub ic_mask: u128,
    pub exact_bytes: [u8; 3],
    pub ic_bytes: [u8; 3],
    pub exact_len: u8,
    pub ic_len: u8,
    pub ic_stop_non_ascii: bool,
}

impl FirstByteSet {
    pub(crate) fn from_exact_mask(exact_mask: u128) -> Self {
        if exact_mask == 0 {
            return Self::default();
        }
        let mut ic_mask = exact_mask;
        for b in b'A'..=b'Z' {
            if (exact_mask & (1u128 << b)) != 0 {
                ic_mask |= 1u128 << (b + 32);
            }
        }
        for b in b'a'..=b'z' {
            if (exact_mask & (1u128 << b)) != 0 {
                ic_mask |= 1u128 << (b - 32);
            }
        }
        let ic_stop_non_ascii = (ic_mask & ((1u128 << b'k') | (1u128 << b's'))) != 0;

        let extract = |mask: u128| -> ([u8; 3], u8) {
            let pop = mask.count_ones();
            if pop == 0 {
                return ([0; 3], 0);
            }
            if pop > 3 {
                return ([0; 3], 4);
            }
            let mut bytes = [0u8; 3];
            let mut m = mask;
            for slot in bytes.iter_mut().take(pop as usize) {
                let tz = m.trailing_zeros() as u8;
                *slot = tz;
                m &= m - 1;
            }
            (bytes, pop as u8)
        };
        let (exact_bytes, exact_len) = extract(exact_mask);
        let (ic_bytes, ic_len) = extract(ic_mask);
        Self {
            exact_mask,
            ic_mask,
            exact_bytes,
            ic_bytes,
            exact_len,
            ic_len,
            ic_stop_non_ascii,
        }
    }

    #[inline(always)]
    pub(crate) fn is_enabled(&self, ic: bool) -> bool {
        if ic {
            self.ic_len != 0
        } else {
            self.exact_len != 0
        }
    }

    #[inline]
    pub(crate) fn find_in_slice(&self, slice: &[u8], ic: bool) -> Option<usize> {
        let (mask, bytes, len, stop_non_ascii) = if ic {
            (
                self.ic_mask,
                self.ic_bytes,
                self.ic_len,
                self.ic_stop_non_ascii,
            )
        } else {
            (self.exact_mask, self.exact_bytes, self.exact_len, false)
        };
        if !stop_non_ascii && len == 1 {
            // SAFETY: `slice.as_ptr()` is valid for `slice.len()` bytes.
            let hit = unsafe {
                crate::ffi::libc_ext::memchr(
                    slice.as_ptr().cast(),
                    i32::from(bytes[0]),
                    slice.len(),
                )
            };
            return if hit.is_null() {
                None
            } else {
                // SAFETY: `hit` lies within `slice`.
                Some(unsafe { hit.cast::<u8>().offset_from(slice.as_ptr()) as usize })
            };
        }
        if !stop_non_ascii {
            if len == 2 {
                return memchr::memchr2(bytes[0], bytes[1], slice);
            }
            if len == 3 {
                return memchr::memchr3(bytes[0], bytes[1], bytes[2], slice);
            }
        }
        for (i, &b) in slice.iter().enumerate() {
            if b < 128 {
                if (mask & (1u128 << b)) != 0 {
                    return Some(i);
                }
            } else if stop_non_ascii {
                return Some(i);
            }
        }
        None
    }
}

#[repr(C)]
pub struct NfaProg {
    pub engine: *mut c_void,
    pub flags: u32,
    pub engine_number: u32,
    pub re_flags: u32,
    pub in_use: bool,
    pub start: *mut State,
    pub anchored: i32,
    pub first: i32,
    pub text: *mut u8,
    pub zend: i32,
    pub backref: i32,
    pub zgroups: i32,
    pub pattern: *mut u8,
    pub groups: i32,
    pub states: i32,
    pub first_bytes: FirstByteSet,
    pub state: [State; 0],
}
#[repr(C)]
pub struct AChar {
    pub c: u32,
    pub isolated: u32,
    pub initial: u32,
    pub medial: u32,
    pub final_form: u32,
}

/// `offsetof(win_T, w_cursor)`.
pub(crate) const WINDOW_CURSOR: usize = 136;
/// `offsetof(win_T, w_buffer)`.
pub(crate) const WINDOW_BUFFER: usize = 8;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct RegexHost(pub u8);
impl RegexHost {
    #[inline(always)]
    pub(crate) fn grapheme_break(&self) -> crate::grapheme::Break {
        utf8proc_grapheme_break_stateful
    }
    #[inline(always)]
    pub(crate) fn prevchr_len(&self) -> *mut i32 {
        &raw mut PREVCHR_LEN
    }
    #[inline(always)]
    pub(crate) fn curchr(&self) -> *mut i32 {
        &raw mut CURCHR
    }
    #[inline(always)]
    pub(crate) fn prevchr(&self) -> *mut i32 {
        &raw mut PREVCHR
    }
    #[inline(always)]
    pub(crate) fn prevprevchr(&self) -> *mut i32 {
        &raw mut PREVPREVCHR
    }
    #[inline(always)]
    pub(crate) fn nextchr(&self) -> *mut i32 {
        &raw mut NEXTCHR
    }
    #[inline(always)]
    pub(crate) fn at_start(&self) -> *mut i32 {
        &raw mut AT_START
    }
    #[inline(always)]
    pub(crate) fn prev_at_start(&self) -> *mut i32 {
        &raw mut PREV_AT_START
    }
    #[inline(always)]
    pub(crate) fn regnpar(&self) -> *mut i32 {
        &raw mut REGNPAR
    }
    #[inline(always)]
    pub(crate) fn regnzpar(&self) -> *mut i32 {
        &raw mut REGNZPAR
    }
    #[inline(always)]
    pub(crate) fn re_has_z(&self) -> *mut i32 {
        &raw mut RE_HAS_Z
    }
    /// Set when the pattern being compiled embeds the previous substitute string (`~`).
    #[inline(always)]
    pub(crate) fn uses_prev_sub(&self) -> *mut bool {
        &raw mut USES_PREV_SUB
    }
    #[inline(always)]
    pub(crate) fn had_eol(&self) -> *mut i32 {
        &raw mut HAD_EOL
    }
    #[inline(always)]
    pub(crate) fn reg_magic(&self) -> *mut i32 {
        &raw mut REG_MAGIC
    }
    #[inline(always)]
    pub(crate) fn reg_string(&self) -> *mut i32 {
        &raw mut REG_STRING
    }
    #[inline(always)]
    pub(crate) fn reg_strict(&self) -> *mut i32 {
        &raw mut REG_STRICT
    }
    #[inline(always)]
    pub(crate) fn num_complex_braces(&self) -> *mut i32 {
        &raw mut NUM_COMPLEX_BRACES
    }
    #[inline(always)]
    pub(crate) fn reg_toolong(&self) -> *mut i32 {
        &raw mut REG_TOOLONG
    }
    #[inline(always)]
    pub(crate) fn nstate(&self) -> *mut i32 {
        &raw mut NSTATE
    }
    #[inline(always)]
    pub(crate) fn istate(&self) -> *mut i32 {
        &raw mut ISTATE
    }
    #[inline(always)]
    pub(crate) fn nfa_ll_index(&self) -> *mut i32 {
        &raw mut NFA_LL_INDEX
    }
    #[inline(always)]
    pub(crate) fn wants_nfa(&self) -> *mut bool {
        &raw mut WANTS_NFA
    }
    #[inline(always)]
    pub(crate) fn reg_cpo_lit(&self) -> *mut i32 {
        &raw mut REG_CPO_LIT
    }
    #[inline(always)]
    pub(crate) fn rc_did_emsg(&self) -> *mut bool {
        &raw mut RC_DID_EMSG
    }
    #[inline(always)]
    pub(crate) fn regparse(&self) -> *mut *mut u8 {
        &raw mut REGPARSE
    }
    #[inline(always)]
    pub(crate) fn regflags(&self) -> *mut u32 {
        &raw mut REGFLAGS
    }
    #[inline(always)]
    pub(crate) fn regsize(&self) -> *mut i64 {
        &raw mut REGSIZE
    }
    #[inline(always)]
    pub(crate) fn regcode(&self) -> *mut *mut u8 {
        &raw mut REGCODE
    }
    #[inline(always)]
    pub(crate) fn post_start(&self) -> *mut *mut i32 {
        &raw mut POST_START
    }
    #[inline(always)]
    pub(crate) fn post_end(&self) -> *mut *mut i32 {
        &raw mut POST_END
    }
    #[inline(always)]
    pub(crate) fn post_ptr(&self) -> *mut *mut i32 {
        &raw mut POST_PTR
    }
    #[inline(always)]
    pub(crate) fn state_ptr(&self) -> *mut *mut State {
        &raw mut STATE_PTR
    }
    #[inline(always)]
    pub(crate) fn rex(&self) -> *mut Rex {
        &raw mut REX
    }
    #[inline(always)]
    pub(crate) fn rsm(&self) -> *mut SubMatch {
        &raw mut RSM
    }
    #[inline(always)]
    pub(crate) fn regstack(&self) -> *mut GArray {
        &raw mut REGSTACK
    }
    #[inline(always)]
    pub(crate) fn had_endbrace(&self) -> *mut u8 {
        (&raw mut HAD_ENDBRACE).cast()
    }
    #[inline(always)]
    pub(crate) fn class_tab(&self) -> *mut i16 {
        (&raw mut CLASS_TAB).cast()
    }
    #[inline(always)]
    pub(crate) fn class_done(&self) -> *mut bool {
        &raw mut REOVIM_CLASS_DONE
    }
    #[inline(always)]
    pub(crate) fn reg_startzp(&self) -> *mut *mut u8 {
        (&raw mut REG_STARTZP).cast()
    }
    #[inline(always)]
    pub(crate) fn reg_endzp(&self) -> *mut *mut u8 {
        (&raw mut REG_ENDZP).cast()
    }
    #[inline(always)]
    pub(crate) fn reg_startzpos(&self) -> *mut Pos {
        (&raw mut REG_STARTZPOS).cast()
    }
    #[inline(always)]
    pub(crate) fn reg_endzpos(&self) -> *mut Pos {
        (&raw mut REG_ENDZPOS).cast()
    }
    #[inline(always)]
    pub(crate) fn reg_tofree(&self) -> *mut *mut u8 {
        &raw mut REG_TOFREE
    }
    #[inline(always)]
    pub(crate) fn reg_tofreelen(&self) -> *mut u32 {
        &raw mut REG_TOFREELEN
    }
    #[inline(always)]
    pub(crate) fn eval_result(&self) -> *mut *mut u8 {
        (&raw mut EVAL_RESULT).cast()
    }
    #[inline(always)]
    pub(crate) fn decomp(&self) -> *const [i32; 3] {
        DECOMP_TABLE.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn nfa_engine(&self) -> *const c_void {
        (&raw const NFA_REGENGINE).cast()
    }
    #[inline(always)]
    pub(crate) fn maxmem(&self) -> *const i64 {
        ptr::null()
    }
    #[inline(always)]
    pub(crate) fn got_int(&self) -> *const bool {
        (&raw const globals_retired::got_int).cast()
    }
    #[inline(always)]
    pub(crate) fn time_limit(&self) -> *mut *mut u64 {
        &raw mut NFA_TIME_LIMIT
    }
    #[inline(always)]
    pub(crate) fn timed_out(&self) -> *mut *mut i32 {
        &raw mut NFA_TIMED_OUT
    }
    #[inline(always)]
    pub(crate) fn arabic_shape(&self) -> *const i32 {
        (&raw const globals_retired::p_arshape).cast()
    }
    #[inline(always)]
    pub(crate) fn terminal_bidi(&self) -> *const i32 {
        (&raw const globals_retired::p_tbidi).cast()
    }
    #[inline(always)]
    pub(crate) fn meta_flags(&self) -> *const u8 {
        META_FLAGS.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn breakcheck_count(&self) -> *mut i32 {
        &raw mut REOVIM_BREAKCHECK_COUNT
    }
    #[inline(always)]
    pub(crate) fn current_buf(&self) -> *mut *mut c_void {
        (&raw mut globals_retired::curbuf).cast()
    }
    #[inline(always)]
    pub(crate) fn tokens(&self) -> *const i32 {
        REOVIM_REGEX_TOKENS.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn end_position(&self) -> *mut *mut SaveExpr {
        &raw mut NFA_ENDP
    }
    #[inline(always)]
    pub(crate) fn add_temp(&self) -> *mut Subs {
        &raw mut REOVIM_ADDSTATE_TEMP
    }
    #[inline(always)]
    pub(crate) fn add_depth(&self) -> *mut i32 {
        &raw mut REOVIM_ADDSTATE_DEPTH
    }
    #[inline(always)]
    pub(crate) fn ext_in(&self) -> *mut *mut ExtMatch {
        &raw mut RE_EXTMATCH_IN
    }
    #[inline(always)]
    pub(crate) fn ext_out(&self) -> *mut *mut ExtMatch {
        &raw mut RE_EXTMATCH_OUT
    }
    #[inline(always)]
    pub(crate) fn time_count(&self) -> *mut i32 {
        &raw mut NFA_TIME_COUNT
    }
    #[inline(always)]
    pub(crate) fn matched(&self) -> *mut i32 {
        &raw mut REOVIM_NFA_MATCH
    }
    #[inline(always)]
    pub(crate) fn current_win(&self) -> *mut *mut c_void {
        (&raw mut globals_retired::curwin).cast()
    }
    #[inline(always)]
    pub(crate) fn visual_pos(&self) -> *const crate::value::mbyte::Position {
        (&raw const globals_retired::VIsual).cast()
    }
    #[inline(always)]
    pub(crate) fn visual_active(&self) -> *const bool {
        (&raw const globals_retired::VIsual_active).cast()
    }
    #[inline(always)]
    pub(crate) fn visual_mode(&self) -> *const i32 {
        (&raw const globals_retired::VIsual_mode).cast()
    }
    #[inline(always)]
    pub(crate) fn selection(&self) -> *const *mut u8 {
        (&raw const globals_retired::p_sel).cast()
    }
    #[inline(always)]
    pub(crate) fn option_engine(&self) -> *mut i64 {
        ptr::null_mut()
    }
    #[inline(always)]
    pub(crate) fn compiler_engine(&self) -> *mut i32 {
        &raw mut REGEXP_ENGINE
    }
    #[inline(always)]
    pub(crate) fn called_emsg(&self) -> *const i32 {
        (&raw const globals_retired::called_emsg).cast()
    }
    #[inline(always)]
    pub(crate) fn verbose(&self) -> *const i64 {
        (&raw const globals_retired::p_verbose).cast()
    }
    #[inline(always)]
    pub(crate) fn rex_in_use(&self) -> *mut bool {
        &raw mut REX_IN_USE
    }
    #[inline(always)]
    pub(crate) fn extmatch_flags(&self) -> *mut i32 {
        &raw mut REG_DO_EXTMATCH
    }
    #[inline(always)]
    pub(crate) fn values(&self) -> *const crate::value::ValueHost {
        &raw const reovim_value_host
    }
    #[inline(always)]
    pub(crate) fn can_submatch(&self) -> *mut bool {
        &raw mut CAN_F_SUBMATCH
    }
    #[inline(always)]
    pub(crate) fn previous_sub(&self) -> *mut *mut u8 {
        &raw mut REG_PREV_SUB
    }
    #[inline(always)]
    pub(crate) fn previous_sub_len(&self) -> *mut usize {
        &raw mut REG_PREV_SUBLEN
    }
    #[inline(always)]
    pub(crate) fn bt_engine(&self) -> *mut c_void {
        (&raw mut BT_REGENGINE).cast()
    }
    #[inline(always)]
    pub(crate) fn nfa_flags(&self) -> *const i32 {
        &raw const NFA_RE_FLAGS
    }
    #[inline(always)]
    pub(crate) fn sub_nesting(&self) -> *mut i32 {
        &raw mut REOVIM_SUB_NESTING
    }
    #[inline(always)]
    pub(crate) fn backpos(&self) -> *mut GArray {
        &raw mut BACKPOS
    }
    #[inline(always)]
    pub(crate) fn one_exactly(&self) -> *mut i32 {
        &raw mut ONE_EXACTLY
    }
    #[inline(always)]
    pub(crate) fn brace_min(&self) -> *mut i64 {
        (&raw mut BRACE_MIN).cast()
    }
    #[inline(always)]
    pub(crate) fn brace_max(&self) -> *mut i64 {
        (&raw mut BRACE_MAX).cast()
    }
    #[inline(always)]
    pub(crate) fn brace_count(&self) -> *mut i32 {
        (&raw mut BRACE_COUNT).cast()
    }
    #[inline(always)]
    pub(crate) fn brace_simple_min(&self) -> *mut i64 {
        &raw mut BL_MINVAL
    }
    #[inline(always)]
    pub(crate) fn brace_simple_max(&self) -> *mut i64 {
        &raw mut BL_MAXVAL
    }
    #[inline(always)]
    pub(crate) const fn window_cursor(&self) -> usize {
        WINDOW_CURSOR
    }
    #[inline(always)]
    pub(crate) const fn window_buffer(&self) -> usize {
        WINDOW_BUFFER
    }
    #[inline(always)]
    pub(crate) fn behind_position(&self) -> *mut Saved {
        &raw mut BEHIND_POS
    }
}
macro_rules! kernel { ($(#[$attr:meta])* $name:ident, ($h:ident $(,$a:ident:$t:ty)*) -> $ret:ty, $body:block) => {
 $(#[$attr])*
 #[allow(non_snake_case,unused_variables,unused_unsafe)]
 unsafe fn $name($h:&RegexHost,$($a:$t),*) -> $ret { unsafe {$body} }
}; }
#[inline]
fn advance_breakcheck(count: &mut i32) -> bool {
    *count += 1;
    if *count >= 10_000 {
        *count = 0;
        true
    } else {
        false
    }
}

#[inline]
unsafe fn reg_breakcheck(h: &RegexHost) {
    unsafe {
        if !(*h.rex()).nobreak && advance_breakcheck(&mut *h.breakcheck_count()) {
            h.poll_breakcheck();
        }
    }
}
#[inline]
unsafe fn legacy_composing(h: &RegexHost, c: i32) -> bool {
    // The pinned utf8proc Mn/Me categories begin at U+0300.
    unsafe { c >= 0x300 && h.iscomposing(c) }
}
#[inline]
pub(crate) unsafe fn cluster(h: &RegexHost, p: *const u8) -> usize {
    unsafe {
        // A non-NUL ASCII byte followed by ASCII/NUL has no combining suffix.
        if (1..128).contains(&*p) && *p.add(1) < 128 {
            return 1;
        }
        crate::grapheme::reovim_cluster_len(
            p,
            0,
            false,
            crate::regex::utf8proc_grapheme_break_stateful,
            arabic_enabled(h),
        ) as usize
    }
}
#[inline]
unsafe fn arabic_enabled(h: &RegexHost) -> bool {
    unsafe { *h.arabic_shape() != 0 && *h.terminal_bidi() == 0 }
}
#[inline]
unsafe fn compose(h: &RegexHost, first: *const u8, second: *const u8, state: *mut i32) -> bool {
    unsafe {
        crate::grapheme::reovim_composinglike(
            first,
            second,
            state,
            crate::regex::utf8proc_grapheme_break_stateful,
            arabic_enabled(h),
        )
    }
}
#[inline]
fn char_bytes(c: i32) -> usize {
    if c < 0x80 {
        1
    } else if c < 0x800 {
        2
    } else if c < 0x10000 {
        3
    } else if c < 0x200000 {
        4
    } else if c < 0x4000000 {
        5
    } else {
        6
    }
}
#[inline]
unsafe fn duplicate(h: &RegexHost, s: *const u8, n: usize) -> *mut u8 {
    unsafe {
        let p = h.alloc(n + 1).cast::<u8>();
        ptr::copy_nonoverlapping(s, p, n);
        *p.add(n) = 0;
        p
    }
}
#[inline]
unsafe fn compare_bytes(a: *const u8, b: *const u8, n: usize) -> i32 {
    unsafe { strncmp(a.cast(), b.cast(), n) }
}

#[inline]
unsafe fn find_char(_h: &RegexHost, p: *const u8, c: i32) -> *mut u8 {
    unsafe {
        if c <= 0 {
            return ptr::null_mut();
        }
        if c < 128 {
            return strchr(p, c);
        }
        let mut encoded = [0u8; 7];
        unicode::reovim_utf_char2bytes(c, encoded.as_mut_ptr());
        strstr(p, encoded.as_ptr())
    }
}

kernel!(no_Magic,(h,x:i32)->i32, {
    if x < 0 { x + 256 } else { x }
});
kernel!(toggle_Magic,(h,x:i32)->i32, {
    if x < 0 { x + 256 } else { x - 256 }
});
kernel!(re_multi_type,(h,c:i32)->i32, {
    match c + 256 {
        64 | 61 | 63 => 1,
        42 | 43 | 123 => 2,
        _ => 0,
    }
});
kernel!(backslash_trans,(h,c:i32)->i32, {
    match c {
        114 => 13,
        116 => 9,
        101 => 27,
        98 => 8,
        _ => c,
    }
});
// Class names contain no NUL: stop on the first differing byte before reading further.
#[inline(always)]
unsafe fn class_name_matches<const N: usize>(p: *const u8, name: &[u8; N]) -> bool {
    for (i, &byte) in name.iter().enumerate().skip(1) {
        if unsafe { *p.add(i) } != byte {
            return false;
        }
    }
    true
}
kernel!(get_char_class,(h,pp:*mut *mut u8)->i32, {
    let p = *pp;
    if *p.add(1) != b':' {
        return 99;
    }
    macro_rules! class {
        ($name:literal, $id:literal) => {
            if class_name_matches(p.add(2), $name) {
                *pp = p.add($name.len() + 2);
                return $id;
            }
        };
    }
    match *p.add(2) {
        b'a' => {
            class!(b"alnum:]", 0);
            class!(b"alpha:]", 1);
        }
        b'b' => {
            class!(b"backspace:]", 14);
            class!(b"blank:]", 2);
        }
        b'c' => {
            class!(b"cntrl:]", 3);
        }
        b'd' => {
            class!(b"digit:]", 4);
        }
        b'e' => {
            class!(b"escape:]", 15);
        }
        b'f' => {
            class!(b"fname:]", 18);
        }
        b'g' => {
            class!(b"graph:]", 5);
        }
        b'i' => {
            class!(b"ident:]", 16);
        }
        b'k' => {
            class!(b"keyword:]", 17);
        }
        b'l' => {
            class!(b"lower:]", 6);
        }
        b'p' => {
            class!(b"print:]", 7);
            class!(b"punct:]", 8);
        }
        b'r' => {
            class!(b"return:]", 13);
        }
        b's' => {
            class!(b"space:]", 9);
        }
        b't' => {
            class!(b"tab:]", 12);
        }
        b'u' => {
            class!(b"upper:]", 10);
        }
        b'x' => {
            class!(b"xdigit:]", 11);
        }
        _ => {}
    }
    99
});
kernel!(init_class_tab,(h)->(), {
    if *h.class_done() {
        return;
    }
    for i in 0..256 {
        *h.class_tab().add(i) = match i {
            48..=55 => 15,
            56..=57 => 11,
            97..=102 => 122,
            103..=122 => 120,
            65..=70 => 186,
            71..=90 => 184,
            95 => 24,
            _ => 0,
        };
    }
    *h.class_tab().add(32) |= 256;
    *h.class_tab().add(9) |= 256;
    *h.class_done() = true;
});
kernel!(get_equi_class,(h,pp:*mut *mut u8)->i32, {
    let p = *pp;
    if *p.add(1) == b'=' && *p.add(2) != 0 {
        let n = cluster(h, p.add(2));
        if *p.add(n + 2) == b'=' && *p.add(n + 3) == b']' {
            *pp = p.add(n + 4);
            return utf8::reovim_utf_ptr2char(p.add(2));
        }
    }
    0
});
kernel!(get_coll_element,(h,pp:*mut *mut u8)->i32, {
    let p = *pp;
    if *p != 0 && *p.add(1) == b'.' && *p.add(2) != 0 {
        let n = cluster(h, p.add(2));
        if *p.add(n + 2) == b'.' && *p.add(n + 3) == b']' {
            *pp = p.add(n + 4);
            return utf8::reovim_utf_ptr2char(p.add(2));
        }
    }
    0
});
kernel!(skip_anyof,(h,p:*mut u8)->*mut u8, {
    let mut p = p;
    if *p == b'^' {
        p = p.add(1)
    }
    if *p == b']' || *p == b'-' {
        p = p.add(1)
    }
    while *p != 0 && *p != b']' {
        let n = cluster(h, p);
        if n > 1 {
            p = p.add(n)
        } else if *p == b'-' {
            p = p.add(1);
            if *p != 0 && *p != b']' {
                p = p.add(cluster(h, p));
            }
        } else if *p == b'\\'
            && (b"]^-n\\".contains(&*p.add(1))
                || (*h.reg_cpo_lit() == 0 && b"nrtebdoxuU".contains(&*p.add(1))))
        {
            p = p.add(2)
        } else if *p == b'[' {
            if get_char_class(h, &mut p) == 99
                && get_equi_class(h, &mut p) == 0
                && get_coll_element(h, &mut p) == 0
                && *p != 0
            {
                p = p.add(1)
            }
        } else {
            p = p.add(1)
        }
    }
    p
});
kernel!(skip_regexp_err,(h,start:*mut u8,delimiter:i32,magic:i32)->*mut u8, {
    let p = skip_regexp_ex(
        h,
        start,
        delimiter,
        magic,
        ptr::null_mut(),
        ptr::null_mut(),
        ptr::null_mut(),
    );
    if i32::from(*p as i8) != delimiter {
        h.message_arg(
            c"E654: Missing delimiter after search pattern: %s"
                .as_ptr()
                .cast(),
            start,
        );
        ptr::null_mut()
    } else {
        p
    }
});
kernel!(skip_regexp_ex,(h,start:*mut u8,delimiter:i32,magic:i32,newp:*mut *mut u8,dropped:*mut i32,magic_value:*mut i32)->*mut u8, {
    let mut start = start;
    let mut p = start;
    let mut mode = if magic != 0 { 3 } else { 2 };
    let mut n = 0;
    h.cpo();
    while *p != 0 {
        if i32::from(*p as i8) == delimiter {
            break;
        }
        if (*p == b'[' && mode >= 3) || (*p == b'\\' && *p.add(1) == b'[' && mode <= 2) {
            p = skip_anyof(h, p.add(1));
            if *p == 0 {
                break;
            }
        } else if *p == b'\\' && *p.add(1) != 0 {
            if delimiter == 63 && !newp.is_null() && *p.add(1) == b'?' {
                if n == 0 {
                    n = garray::string_len(start)
                }
                if (*newp).is_null() {
                    let offset = p.offset_from(start);
                    *newp = duplicate(h, start, n);
                    start = *newp;
                    p = start.offset(offset)
                }
                if !dropped.is_null() {
                    *dropped += 1
                }
                ptr::copy(p.add(1), p, n - (p.add(1).offset_from(start) as usize) + 1);
            } else {
                p = p.add(1)
            }
            if *p == b'v' {
                mode = 4
            } else if *p == b'V' {
                mode = 1
            }
        }
        p = p.add(cluster(h, p));
    }
    if !magic_value.is_null() {
        *magic_value = mode
    }
    p
});
kernel!(initchr,(h,s:*mut u8)->(), {
    *h.regparse() = s;
    *h.prevchr_len() = 0;
    *h.curchr() = -1;
    *h.prevprevchr() = -1;
    *h.prevchr() = -1;
    *h.nextchr() = -1;
    *h.at_start() = 1;
    *h.prev_at_start() = 0;
});
kernel!(save_parse_state,(h,p:*mut ParseState)->(), {
    *p = ParseState {
        parse: *h.regparse(),
        prev_len: *h.prevchr_len(),
        current: *h.curchr(),
        prev: *h.prevchr(),
        prevprev: *h.prevprevchr(),
        next: *h.nextchr(),
        start: *h.at_start(),
        prev_start: *h.prev_at_start(),
        groups: *h.regnpar(),
    };
});
kernel!(restore_parse_state,(h,p:*mut ParseState)->(), {
    *h.regparse() = (*p).parse;
    *h.prevchr_len() = (*p).prev_len;
    *h.curchr() = (*p).current;
    *h.prevchr() = (*p).prev;
    *h.prevprevchr() = (*p).prevprev;
    *h.nextchr() = (*p).next;
    *h.at_start() = (*p).start;
    *h.prev_at_start() = (*p).prev_start;
    *h.regnpar() = (*p).groups;
});
kernel!(skipchr,(h)->(), {
    let p = *h.regparse();
    let mut n = usize::from(*p == b'\\');
    if *p.add(n) != 0 {
        n += utf8::byte_length(p.add(n), usize::MAX)
    }
    *h.prevchr_len() = n as i32;
    *h.regparse() = p.add(n);
    *h.prev_at_start() = *h.at_start();
    *h.at_start() = 0;
    *h.prevprevchr() = *h.prevchr();
    *h.prevchr() = *h.curchr();
    *h.curchr() = *h.nextchr();
    *h.nextchr() = -1;
});
kernel!(skipchr_keepstart,(h)->(), {
    let (a, b, c) = (*h.prev_at_start(), *h.prevchr(), *h.prevprevchr());
    skipchr(h);
    *h.at_start() = a;
    *h.prevchr() = b;
    *h.prevprevchr() = c;
});
kernel!(getchr,(h)->i32, {
    let c = peekchr(h);
    skipchr(h);
    c
});
kernel!(ungetchr,(h)->(), {
    *h.nextchr() = *h.curchr();
    *h.curchr() = *h.prevchr();
    *h.prevchr() = *h.prevprevchr();
    *h.at_start() = *h.prev_at_start();
    *h.prev_at_start() = 0;
    *h.regparse() = (*h.regparse()).sub(*h.prevchr_len() as usize);
});
#[inline]
fn hex(c: u8) -> i64 {
    match c {
        b'0'..=b'9' => i64::from(c - b'0'),
        b'a'..=b'f' => i64::from(c - b'a' + 10),
        b'A'..=b'F' => i64::from(c - b'A' + 10),
        _ => -1,
    }
}
kernel!(gethexchrs,(h,max:i32)->i64, {
    let mut n = 0i64;
    let mut used = 0;
    for _ in 0..max {
        let c = hex(**h.regparse());
        if c < 0 {
            break;
        }
        n = n.wrapping_shl(4) | c;
        *h.regparse() = (*h.regparse()).add(1);
        used += 1;
    }
    if used == 0 { -1 } else { n }
});
kernel!(getdecchrs,(h)->i64, {
    let mut n = 0i64;
    let mut used = false;
    while (**h.regparse()).is_ascii_digit() {
        n = n
            .wrapping_mul(10)
            .wrapping_add(i64::from(**h.regparse() - b'0'));
        *h.regparse() = (*h.regparse()).add(1);
        *h.curchr() = -1;
        used = true;
    }
    if used { n } else { -1 }
});
kernel!(getoctchrs,(h)->i64, {
    let mut n = 0i64;
    let mut used = false;
    for _ in 0..3 {
        let c = **h.regparse();
        if n >= 32 || !(b'0'..=b'7').contains(&c) {
            break;
        }
        n = n.wrapping_shl(3) | i64::from(c - b'0');
        *h.regparse() = (*h.regparse()).add(1);
        used = true;
    }
    if used { n } else { -1 }
});
kernel!(read_limits,(h,min:*mut i32,max:*mut i32)->i32, {
    let reverse = **h.regparse() == b'-';
    if reverse {
        *h.regparse() = (*h.regparse()).add(1)
    }
    let first = *h.regparse();
    *min = h.getdigits(h.regparse(), false, 0);
    if **h.regparse() == b',' {
        *h.regparse() = (*h.regparse()).add(1);
        *max = if (**h.regparse()).is_ascii_digit() {
            h.getdigits(h.regparse(), false, 32767 << 16)
        } else {
            32767 << 16
        }
    } else {
        *max = if (*first).is_ascii_digit() {
            *min
        } else {
            32767 << 16
        }
    }
    if **h.regparse() == b'\\' {
        *h.regparse() = (*h.regparse()).add(1)
    }
    if **h.regparse() != b'}' {
        h.message_arg(
            c"E554: Syntax error in %s{...}".as_ptr().cast(),
            if *h.reg_magic() == 4 {
                c"".as_ptr().cast()
            } else {
                c"\\".as_ptr().cast()
            },
        );
        *h.rc_did_emsg() = true;
        return 0;
    }
    if (!reverse && *min > *max) || (reverse && *min < *max) {
        ptr::swap(min, max)
    }
    skipchr(h);
    1
});
kernel!(reg_getline_common,(h,n:i32,flags:i32,line:*mut *mut u8,length:*mut i32)->(), {
    let r = &*h.rex();
    let (first, max) = if flags & 4 != 0 {
        ((*h.rsm()).first + n, (*h.rsm()).maxline)
    } else {
        (r.first + n, r.maxline)
    };
    if first < 1 || n > max {
        if flags & 1 != 0 {
            *line = if first < 1 {
                ptr::null_mut()
            } else {
                c"".as_ptr().cast_mut().cast()
            }
        }
        if flags & 2 != 0 {
            *length = 0
        }
        return;
    }
    if flags & 1 != 0 {
        *line = h.get_line(r.buf, first)
    }
    if flags & 2 != 0 {
        *length = reovim_regex_line_len(r.buf, first)
    }
});
#[inline]
unsafe fn line(h: &RegexHost, n: i32) -> *mut u8 {
    unsafe {
        let mut p = ptr::null_mut();
        reg_getline_common(h, n, 1, &mut p, ptr::null_mut());
        p
    }
}
#[inline]
unsafe fn line_len(h: &RegexHost, n: i32) -> i32 {
    unsafe {
        let mut len = 0;
        reg_getline_common(h, n, 2, ptr::null_mut(), &mut len);
        len
    }
}
kernel!(make_extmatch,(h)->*mut ExtMatch, {
    let p = h.calloc(1, size_of::<ExtMatch>()).cast::<ExtMatch>();
    (*p).refs = 1;
    p
});
kernel!(ref_extmatch,(h,p:*mut ExtMatch)->*mut ExtMatch, {
    if !p.is_null() {
        (*p).refs = (*p).refs.wrapping_add(1)
    }
    p
});
kernel!(unref_extmatch,(h,p:*mut ExtMatch)->(), {
    if !p.is_null() {
        (*p).refs = (*p).refs.wrapping_sub(1);
        if (*p).refs <= 0 {
            for s in (*p).matches {
                h.free(s.cast())
            }
            h.free(p.cast());
        }
    }
});
kernel!(reg_prev_class,(h)->i32, {
    let r = &*h.rex();
    if r.input > r.line {
        let p = r.input.sub(1);
        reovim_regex_class(p.sub(reovim_regex_head_off(r.line, p) as usize), r.buf)
    } else {
        -1
    }
});
kernel!(prog_magic_wrong,(h)->i32, {
    let r = &*h.rex();
    let p = if r.single.is_null() {
        (*r.multi).prog
    } else {
        (*r.single).prog
    };
    if (*p).engine.cast_const() == h.nfa_engine() {
        return 0;
    }
    if *p.cast::<u8>().add(h.bt_program_offset()) != 0o234 {
        h.message(c"E44: Corrupted regexp program".as_ptr().cast());
        return 1;
    }
    0
});
kernel!(cleanup_subexpr,(h)->(), {
    let r = h.rex();
    if (*r).clear == 0 {
        return;
    }
    if (*r).single.is_null() {
        ptr::write_bytes((*r).startpos, 255, 10);
        ptr::write_bytes((*r).endpos, 255, 10)
    } else {
        ptr::write_bytes((*r).startp, 0, 10);
        ptr::write_bytes((*r).endp, 0, 10)
    }
    (*r).clear = 0;
});
kernel!(cleanup_zsubexpr,(h)->(), {
    let r = h.rex();
    if (*r).clear_z == 0 {
        return;
    }
    if (*r).single.is_null() {
        ptr::write_bytes(h.reg_startzpos(), 255, 10);
        ptr::write_bytes(h.reg_endzpos(), 255, 10)
    } else {
        ptr::write_bytes(h.reg_startzp(), 0, 10);
        ptr::write_bytes(h.reg_endzp(), 0, 10)
    }
    (*r).clear_z = 0;
});
kernel!(reg_nextline,(h)->(), {
    (*h.rex()).line_number += 1;
    (*h.rex()).line = line(h, (*h.rex()).line_number);
    (*h.rex()).input = (*h.rex()).line;
    reg_breakcheck(h);
});
kernel!(match_with_backref,(h,start_line:i32,start_col:i32,end_line:i32,end_col:i32,bytes:*mut i32)->i32, {
    let mut n = start_line;
    let mut col = start_col;
    if !bytes.is_null() {
        *bytes = 0
    }
    loop {
        let r = h.rex();
        if (*r).line != *h.reg_tofree() {
            let len = garray::string_len((*r).line);
            if (*h.reg_tofree()).is_null() || len >= *h.reg_tofreelen() as usize {
                h.free((*h.reg_tofree()).cast());
                *h.reg_tofree() = h.alloc(len + 50).cast();
                *h.reg_tofreelen() = (len + 50) as u32;
            }
            let offset = (*r).input.offset_from((*r).line);
            ptr::copy_nonoverlapping((*r).line, *h.reg_tofree(), len + 1);
            (*r).line = *h.reg_tofree();
            (*r).input = (*h.reg_tofree()).offset(offset);
        }
        let p = line(h, n);
        debug_assert!(!p.is_null());
        let mut len = if n == end_line {
            end_col - col
        } else {
            line_len(h, n) - col
        };
        if ((!(*r).ic) && cstrncmp(h, p.offset(col as isize), (*r).input, &mut len) != 0)
            || ((*r).ic && h.strnicmp(p.offset(col as isize), (*r).input, len as usize) != 0)
        {
            return 5;
        }
        if !bytes.is_null() {
            *bytes += len
        }
        if n == end_line {
            break;
        }
        if (*r).line_number >= (*r).maxline {
            return 5;
        }
        reg_nextline(h);
        if !bytes.is_null() {
            *bytes = 0
        }
        n += 1;
        col = 0;
        if *h.got_int() {
            return 1;
        }
    }
    4
});
kernel!(re_mult_next,(h,what:*mut u8)->bool, {
    if re_multi_type(h, peekchr(h)) == 2 {
        h.message_arg(c"E888: (NFA regexp) cannot repeat %s".as_ptr().cast(), what);
        *h.rc_did_emsg() = true;
        false
    } else {
        true
    }
});
kernel!(mb_decompose,(h,c:i32,a:*mut i32,b:*mut i32,d:*mut i32)->(), {
    if (0xfb20..=0xfb4f).contains(&c) {
        let v = *h.decomp().add((c - 0xfb20) as usize);
        *a = v[0];
        *b = v[1];
        *d = v[2]
    } else {
        *a = c;
        *b = 0;
        *d = 0;
    }
});
kernel!(cstrncmp,(h,a:*mut u8,b:*mut u8,n:*mut i32)->i32, {
    let r = h.rex();
    let mut result;
    if !(*r).ic {
        result = compare_bytes(a, b, *n as usize)
    } else {
        let mut p = a;
        let mut left = *n;
        let mut count = 0;
        if left > 0 && *p != 0 {
            let first_width = cluster(h, a);
            left -= first_width as i32;
            p = p.add(first_width);
            count = 1;
            while left > 0 && *p != 0 {
                left -= first_width as i32;
                p = p.add(cluster(h, p));
                count += 1;
            }
        }
        p = b;
        while count > 0 && *p != 0 {
            p = p.add(cluster(h, p));
            count -= 1;
        }
        let bytes = p.offset_from(b) as i32;
        result = h.compare(a, b, *n as usize, bytes as usize);
        if result == 0 && bytes < *n {
            *n = bytes
        }
    }
    if result != 0 && (*r).icombine {
        let mut p = a;
        let mut q = b;
        let (mut c1, mut c2) = (0, 0);
        while p.offset_from(a) < *n as isize {
            c1 = utf8::reovim_utf_ptr2char(p);
            p = p.add(cluster(h, p));
            c2 = utf8::reovim_utf_ptr2char(q);
            q = q.add(cluster(h, q));
            if c1 != c2 && (!(*r).ic || h.fold(c1) != h.fold(c2)) {
                let (mut base1, mut base2, mut unused) = (0, 0, 0);
                mb_decompose(h, c1, &mut base1, &mut unused, &mut unused);
                mb_decompose(h, c2, &mut base2, &mut unused, &mut unused);
                c1 = base1;
                c2 = base2;
                if c1 != c2 && (!(*r).ic || h.fold(c1) != h.fold(c2)) {
                    break;
                }
            }
        }
        result = c2 - c1;
        if result == 0 {
            *n = q.offset_from(b) as i32
        }
    }
    result
});
static CSTRCHR_IC_SCALAR_BYTES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Dump ignorecase scalar-byte scan count if `RVI_REGEX_IC_STATS_PATH` is set.
pub fn dump_regex_ic_stats() {
    if let Ok(path) = std::env::var("RVI_REGEX_IC_STATS_PATH")
        && !path.is_empty()
    {
        let count = CSTRCHR_IC_SCALAR_BYTES.load(std::sync::atomic::Ordering::Relaxed);
        let _ = std::fs::write(&path, format!("{{\"scalar_bytes\":{count}}}\n"));
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn memchr_ic_non_ascii_avx2(haystack: &[u8], lower: u8) -> (usize, Option<usize>) {
    use core::arch::x86_64::{
        __m256i, _mm256_cmpeq_epi8, _mm256_loadu_si256, _mm256_movemask_epi8, _mm256_or_si256,
        _mm256_set1_epi8,
    };
    let len = haystack.len();
    let ptr = haystack.as_ptr();
    let mut i = 0usize;
    let v_case = _mm256_set1_epi8(0x20);
    let v_lower = _mm256_set1_epi8(lower as i8);
    // SAFETY: caller verified AVX2 support; `i + 32 <= len` guarantees 32 readable bytes.
    while i + 32 <= len {
        let v = unsafe { _mm256_loadu_si256(ptr.add(i).cast::<__m256i>()) };
        let eq = _mm256_cmpeq_epi8(_mm256_or_si256(v, v_case), v_lower);
        let mask = _mm256_movemask_epi8(_mm256_or_si256(eq, v));
        if mask != 0 {
            return (i, Some(i + (mask as u32).trailing_zeros() as usize));
        }
        i += 32;
    }
    (i, None)
}

/// Find the first byte in `haystack` matching ASCII letter `lower` (`b'a'..=b'z'`)
/// case-insensitively (`(b | 0x20) == lower`). When `stop_non_ascii` is true (needed
/// for `b'k'`/`b's'` whose Unicode case-folding has non-ASCII preimages U+212A/U+017F),
/// also stops at the first byte `>= 0x80` so the caller can decode UTF-8.
#[inline]
fn memchr_ic_ascii_letter(haystack: &[u8], lower: u8, stop_non_ascii: bool) -> Option<usize> {
    debug_assert!(lower.is_ascii_lowercase());
    if !stop_non_ascii {
        return memchr::memchr2(lower, lower ^ 0x20, haystack);
    }
    let len = haystack.len();
    let ptr = haystack.as_ptr();
    let mut i = 0usize;

    #[cfg(target_arch = "aarch64")]
    {
        use core::arch::aarch64::{
            vceqq_u8, vcgeq_u8, vdupq_n_u8, vget_lane_u64, vld1q_u8, vmaxvq_u8, vorrq_u8,
            vreinterpret_u64_u8, vreinterpretq_u16_u8, vshrn_n_u16,
        };
        // SAFETY: NEON is mandatory on aarch64; `i + 16 <= len` guarantees 16 readable bytes.
        unsafe {
            let v_case = vdupq_n_u8(0x20);
            let v_lower = vdupq_n_u8(lower);
            let v_hi = vdupq_n_u8(0x80);
            while i + 16 <= len {
                let v = vld1q_u8(ptr.add(i));
                let eq = vorrq_u8(vceqq_u8(vorrq_u8(v, v_case), v_lower), vcgeq_u8(v, v_hi));
                if vmaxvq_u8(eq) != 0 {
                    let nibbles = vshrn_n_u16(vreinterpretq_u16_u8(eq), 4);
                    let mask = vget_lane_u64(vreinterpret_u64_u8(nibbles), 0);
                    return Some(i + (mask.trailing_zeros() as usize >> 2));
                }
                i += 16;
            }
        }
    }

    #[cfg(target_arch = "x86_64")]
    {
        if len >= 32 && std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: runtime AVX2 detection succeeded above.
            let (next_i, found) = unsafe { memchr_ic_non_ascii_avx2(haystack, lower) };
            if found.is_some() {
                return found;
            }
            i = next_i;
        }
        use core::arch::x86_64::{
            __m128i, _mm_cmpeq_epi8, _mm_loadu_si128, _mm_movemask_epi8, _mm_or_si128,
            _mm_set1_epi8,
        };
        // SAFETY: SSE2 is mandatory on baseline x86-64; `i + 16 <= len` guarantees 16 readable bytes.
        unsafe {
            let v_case = _mm_set1_epi8(0x20);
            let v_lower = _mm_set1_epi8(lower as i8);
            while i + 16 <= len {
                let v = _mm_loadu_si128(ptr.add(i).cast::<__m128i>());
                let eq = _mm_cmpeq_epi8(_mm_or_si128(v, v_case), v_lower);
                let mask = _mm_movemask_epi8(_mm_or_si128(eq, v));
                if mask != 0 {
                    return Some(i + (mask as u32).trailing_zeros() as usize);
                }
                i += 16;
            }
        }
    }

    // Portable 8-byte SWAR loop (handles non-SIMD targets and 8..15-byte SIMD tails).
    const LO: u64 = 0x0101_0101_0101_0101;
    const HI: u64 = 0x8080_8080_8080_8080;
    const CASE: u64 = 0x2020_2020_2020_2020;
    let target = LO * u64::from(lower);
    while i + 8 <= len {
        // SAFETY: `i + 8 <= len` guarantees 8 readable bytes.
        let word = unsafe { ptr.add(i).cast::<u64>().read_unaligned() };
        let diff = (word | CASE) ^ target;
        let hit = (diff.wrapping_sub(LO) & !diff & HI) | (word & HI);
        if hit != 0 {
            #[cfg(target_endian = "little")]
            let lane = (hit.trailing_zeros() >> 3) as usize;
            #[cfg(target_endian = "big")]
            let lane = (hit.leading_zeros() >> 3) as usize;
            return Some(i + lane);
        }
        i += 8;
    }

    while i < len {
        let b = haystack[i];
        if (b | 0x20) == lower || b >= 0x80 {
            return Some(i);
        }
        i += 1;
    }
    None
}

unsafe fn cstrchr_known_len(h: &RegexHost, s: *const u8, len: usize, c: i32) -> *mut u8 {
    // SAFETY: caller guarantees `s` points to a NUL-terminated string of at least `len` bytes
    // and `h` is a valid process-lifetime `RegexHost`.
    unsafe {
        if !(*h.rex()).ic {
            if c <= 0 {
                return ptr::null_mut();
            }
            if c < 128 {
                return crate::ffi::libc_ext::memchr(s.cast(), c, len).cast::<u8>();
            }
            return find_char(h, s, c);
        }
        if (65..=90).contains(&c) || (97..=122).contains(&c) {
            let lower = (c as u8) | 0x20;
            let stop_non_ascii = matches!(lower, b'k' | b's');
            let slice = core::slice::from_raw_parts(s, len);
            let mut pos = 0usize;
            while pos < len {
                let Some(off) = memchr_ic_ascii_letter(&slice[pos..], lower, stop_non_ascii) else {
                    return ptr::null_mut();
                };
                let idx = pos + off;
                let b = slice[idx];
                if b < 128 {
                    return s.add(idx).cast_mut();
                }
                let p = s.add(idx);
                let decoded = utf8::reovim_utf_ptr2char(p);
                if (decoded < 128 || decoded != i32::from(b)) && h.fold(decoded) == i32::from(lower)
                {
                    return p.cast_mut();
                }
                pos = idx + cluster(h, p);
            }
            return ptr::null_mut();
        }
        if c <= 128 {
            if c <= 0 {
                return ptr::null_mut();
            }
            return crate::ffi::libc_ext::memchr(s.cast(), c, len).cast::<u8>();
        }
        let lower = h.fold(c);
        let mut p = s;
        while *p != 0 {
            while *p != 0 && *p < 128 {
                CSTRCHR_IC_SCALAR_BYTES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let byte = i32::from(*p);
                if literal_fold(h, byte) == lower {
                    return p.cast_mut();
                }
                p = p.add(if *p.add(1) < 128 { 1 } else { cluster(h, p) });
            }
            if *p == 0 {
                break;
            }
            let decoded = utf8::reovim_utf_ptr2char(p);
            if (decoded < 128 || decoded != i32::from(*p)) && h.fold(decoded) == lower {
                return p.cast_mut();
            }
            p = p.add(cluster(h, p));
        }
        ptr::null_mut()
    }
}

kernel!(cstrchr,(h,s:*const u8,c:i32)->*mut u8, {
    if !(*h.rex()).ic {
        return find_char(h, s, c);
    }
    let len = garray::string_len(s);
    cstrchr_known_len(h, s, len, c)
});
kernel!(fill_submatch_list,(h,argc:i32,argv:*mut Value,skip:i32,function:*mut c_void)->i32, {
    let (mut count, mut varargs) = (0, false);
    reovim_regex_function_arity(function, &mut count, &mut varargs);
    if !varargs && count <= skip {
        return skip;
    }
    let list = (*argv.offset(skip as isize)).data.list;
    reovim_regex_static_list(list.cast::<StaticList10>());
    let mut item = (*list).first;
    for i in 0..10 {
        let m = (*h.rsm()).single;
        let start = (*m).start[i];
        let end = (*m).end[i];
        let s = if start.is_null() || end.is_null() {
            ptr::null_mut()
        } else {
            duplicate(h, start, end.offset_from(start) as usize)
        };
        (*item).value.kind = 2;
        (*item).value.data.string = s;
        item = (*item).next;
    }
    skip + 1
});
kernel!(clear_submatch_list,(h,s:*mut StaticList10)->(), {
    let mut item = (*s).list.first;
    while !item.is_null() {
        h.free((*item).value.data.string.cast());
        item = (*item).next;
    }
});
kernel!(free_resub_eval_result,(h)->(), {
    for i in 0..4 {
        let p = h.eval_result().add(i);
        h.free((*p).cast());
        *p = ptr::null_mut();
    }
});
kernel!(init_regexec_multi,(h,m:*mut MultiMatch,win:*mut c_void,buf:*mut c_void,n:i32)->(), {
    let r = h.rex();
    (*r).single = ptr::null_mut();
    (*r).multi = m;
    (*r).buf = buf;
    (*r).win = win;
    (*r).first = n;
    (*r).maxline = *buf.cast::<u8>().add(h.buffer_line_count()).cast::<i32>() - n;
    (*r).linebreak = false;
    (*r).ic = (*m).ic != 0;
    (*r).icombine = false;
    (*r).nobreak = (*(*m).prog).re_flags & 16 != 0;
    (*r).maxcol = (*m).maxcol;
});
kernel!(regcomp_start,(h,s:*mut u8,flags:i32)->(), {
    initchr(h, s);
    *h.reg_magic() = if flags & 1 != 0 { 3 } else { 2 };
    *h.reg_string() = flags & 2;
    *h.reg_strict() = flags & 4;
    h.cpo();
    *h.num_complex_braces() = 0;
    *h.regnpar() = 1;
    ptr::write_bytes(h.had_endbrace(), 0, 10);
    *h.regnzpar() = 1;
    *h.re_has_z() = 0;
    *h.uses_prev_sub() = false;
    *h.regsize() = 0;
    *h.reg_toolong() = 0;
    *h.regflags() = 0;
    *h.had_eol() = 0;
});
kernel!(use_multibytecode,(h,c:i32)->bool, {
    char_bytes(c) > 1 && (re_multi_type(h, peekchr(h)) != 0 || h.iscomposing(c))
});
kernel!(regc,(h,b:i32)->(), {
    if *h.regcode() as usize == usize::MAX {
        *h.regsize() += 1
    } else {
        **h.regcode() = b as u8;
        *h.regcode() = (*h.regcode()).add(1);
    }
});
kernel!(regmbc,(h,c:i32)->(), {
    if *h.regcode() as usize == usize::MAX {
        *h.regsize() += char_bytes(c) as i64
    } else {
        let n = unicode::reovim_utf_char2bytes(c, *h.regcode());
        *h.regcode() = (*h.regcode()).add(n as usize);
    }
});
kernel!(regnode,(h,op:i32)->*mut u8, {
    let p = *h.regcode();
    if p as usize == usize::MAX {
        *h.regsize() += 3
    } else {
        *p = op as u8;
        *p.add(1) = 0;
        *p.add(2) = 0;
        *h.regcode() = p.add(3);
    }
    p
});
kernel!(re_put_uint32,(h,p:*mut u8,value:u32)->*mut u8, {
    ptr::copy_nonoverlapping(value.to_be_bytes().as_ptr(), p, 4);
    p.add(4)
});
kernel!(regnext,(h,p:*mut u8)->*mut u8, {
    if p as usize == usize::MAX || *h.reg_toolong() != 0 {
        return ptr::null_mut();
    }
    let n = (usize::from(*p.add(1)) << 8) | usize::from(*p.add(2));
    if n == 0 {
        ptr::null_mut()
    } else if *p == 4 {
        p.sub(n)
    } else {
        p.add(n)
    }
});
kernel!(regtail,(h,p:*mut u8,value:*const u8)->(), {
    if p as usize == usize::MAX {
        return;
    }
    let mut scan = p;
    loop {
        let next = regnext(h, scan);
        if next.is_null() {
            break;
        }
        scan = next;
    }
    let n = if *scan == 4 {
        scan.cast_const().offset_from(value)
    } else {
        value.offset_from(scan)
    } as i32;
    if n > 65535 {
        *h.reg_toolong() = 1
    } else {
        *scan.add(1) = (n as u32 >> 8) as u8;
        *scan.add(2) = n as u8;
    }
});
kernel!(regoptail,(h,p:*mut u8,value:*mut u8)->(), {
    if !p.is_null() && p as usize != usize::MAX && (*p == 3 || (140..=149).contains(&*p)) {
        regtail(h, p.add(3), value)
    }
});
#[inline]
unsafe fn insert(h: &RegexHost, op: i32, p: *mut u8, n: usize) -> bool {
    unsafe {
        if *h.regcode() as usize == usize::MAX {
            *h.regsize() += n as i64;
            return false;
        }
        let count = (*h.regcode()).offset_from(p) as usize;
        ptr::copy(p, p.add(n), count);
        *h.regcode() = (*h.regcode()).add(n);
        *p = op as u8;
        *p.add(1) = 0;
        *p.add(2) = 0;
        true
    }
}
kernel!(reginsert,(h,op:i32,p:*mut u8)->(), {
    insert(h, op, p, 3);
});
kernel!(reginsert_nr,(h,op:i32,n:i64,p:*mut u8)->(), {
    if insert(h, op, p, 7) {
        debug_assert!(n >= 0 && n as u64 <= u64::from(u32::MAX));
        re_put_uint32(h, p.add(3), n as u32);
    }
});
kernel!(reginsert_limits,(h,op:i32,min:i64,max:i64,p:*mut u8)->(), {
    if insert(h, op, p, 11) {
        debug_assert!(min >= 0 && min as u64 <= u64::from(u32::MAX));
        debug_assert!(max >= 0 && max as u64 <= u64::from(u32::MAX));
        let next = re_put_uint32(h, p.add(3), min as u32);
        let end = re_put_uint32(h, next, max as u32);
        regtail(h, p, end);
    }
});
kernel!(seen_endbrace,(h,n:i32)->i32, {
    if *h.had_endbrace().offset(n as isize) == 0 {
        let mut p = *h.regparse();
        while *p != 0 {
            if *p == b'@' && *p.add(1) == b'<' && (*p.add(2) == b'!' || *p.add(2) == b'=') {
                break;
            }
            p = p.add(1)
        }
        if *p == 0 {
            h.message(c"E65: Illegal back reference".as_ptr().cast());
            *h.rc_did_emsg() = true;
            return 0;
        }
    }
    1
});
kernel!(coll_get_char,(h)->i32, {
    let c = **h.regparse();
    *h.regparse() = (*h.regparse()).add(1);
    let mut n = match c {
        b'd' => getdecchrs(h),
        b'o' => getoctchrs(h),
        b'x' => gethexchrs(h, 2),
        b'u' => gethexchrs(h, 4),
        b'U' => gethexchrs(h, 8),
        _ => -1,
    };
    if n < 0 {
        *h.regparse() = (*h.regparse()).sub(1);
        n = 92;
    }
    n.min(i64::from(i32::MAX)) as i32
});
kernel!(reg_save,(h,s:*mut Saved,array:*mut GArray)->(), {
    (*s).location = if (*h.rex()).single.is_null() {
        Location {
            pos: Pos {
                line: (*h.rex()).line_number,
                col: (*h.rex()).input.offset_from((*h.rex()).line) as i32,
            },
        }
    } else {
        Location {
            ptr: (*h.rex()).input,
        }
    };
    (*s).len = (*array).len;
});
kernel!(reg_restore,(h,s:*mut Saved,array:*mut GArray)->(), {
    let r = h.rex();
    if (*r).single.is_null() {
        if (*r).line_number != (*s).location.pos.line {
            (*r).line_number = (*s).location.pos.line;
            (*r).line = line(h, (*r).line_number)
        }
        (*r).input = (*r).line.offset((*s).location.pos.col as isize)
    } else {
        (*r).input = (*s).location.ptr
    }
    (*array).len = (*s).len;
});
kernel!(reg_save_equal,(h,s:*const Saved)->bool, {
    let r = &*h.rex();
    if r.single.is_null() {
        r.line_number == (*s).location.pos.line
            && r.input == r.line.offset((*s).location.pos.col as isize)
    } else {
        r.input == (*s).location.ptr
    }
});
kernel!(save_se_multi,(h,s:*mut SaveExpr,p:*mut Pos)->(), {
    (*s).location.pos = *p;
    *p = Pos {
        line: (*h.rex()).line_number,
        col: (*h.rex()).input.offset_from((*h.rex()).line) as i32,
    };
});
kernel!(save_se_one,(h,s:*mut SaveExpr,p:*mut *mut u8)->(), {
    (*s).location.ptr = *p;
    *p = (*h.rex()).input;
});
kernel!(regstack_push,(h,state:i32,scan:*mut u8)->*mut RegItem, {
    let a = h.regstack();
    if i64::from((*a).len as u32 >> 10) >= maxmem_value(h) {
        h.message(
            c"E363: Pattern uses more memory than 'maxmempattern'"
                .as_ptr()
                .cast(),
        );
        return ptr::null_mut();
    }
    h.grow(a, size_of::<RegItem>() as i32);
    let p = (*a).data.add((*a).len as usize).cast::<RegItem>();
    (*p).state = state;
    (*p).scan = scan;
    (*a).len += size_of::<RegItem>() as i32;
    p
});
kernel!(regstack_pop,(h,scan:*mut *mut u8)->(), {
    let a = h.regstack();
    let p = (*a).data.add((*a).len as usize).cast::<RegItem>().sub(1);
    *scan = (*p).scan;
    (*a).len -= size_of::<RegItem>() as i32;
});
kernel!(save_subexpr,(h,s:*mut Behind)->(), {
    let r = h.rex();
    (*s).need_clear = (*r).clear;
    if (*r).clear != 0 {
        return;
    }
    for i in 0..10 {
        if (*r).single.is_null() {
            (*s).start[i].location.pos = *(*r).startpos.add(i);
            (*s).end[i].location.pos = *(*r).endpos.add(i)
        } else {
            (*s).start[i].location.ptr = *(*r).startp.add(i);
            (*s).end[i].location.ptr = *(*r).endp.add(i);
        }
    }
});
kernel!(restore_subexpr,(h,s:*mut Behind)->(), {
    let r = h.rex();
    (*r).clear = (*s).need_clear;
    if (*r).clear != 0 {
        return;
    }
    for i in 0..10 {
        if (*r).single.is_null() {
            *(*r).startpos.add(i) = (*s).start[i].location.pos;
            *(*r).endpos.add(i) = (*s).end[i].location.pos
        } else {
            *(*r).startp.add(i) = (*s).start[i].location.ptr;
            *(*r).endp.add(i) = (*s).end[i].location.ptr;
        }
    }
});
kernel!(re_num_cmp,(h,value:u32,p:*const u8)->i32, {
    let n = u32::from_be_bytes([*p.add(3), *p.add(4), *p.add(5), *p.add(6)]);
    i32::from(match *p.add(7) {
        b'>' => value > n,
        b'<' => value < n,
        _ => value == n,
    })
});
kernel!(nfa_regcomp_start,(h,s:*mut u8,flags:i32)->(), {
    *h.nstate() = 0;
    *h.istate() = 0;
    let n = (garray::string_len(s) + 1) * 25 + 1000;
    *h.post_start() = h.alloc(n * size_of::<i32>()).cast();
    *h.post_ptr() = *h.post_start();
    *h.post_end() = (*h.post_start()).add(n);
    *h.wants_nfa() = false;
    (*h.rex()).zend = 0;
    (*h.rex()).backref = 0;
    regcomp_start(h, s, flags);
});
#[inline]
unsafe fn token(h: &RegexHost, n: usize) -> i32 {
    unsafe { *h.tokens().add(n) }
}
#[inline]
unsafe fn zero_width(h: &RegexHost, c: i32, anchor: bool) -> bool {
    unsafe {
        (8..=12).any(|i| c == token(h, i))
            || (c >= token(h, 8) && c <= token(h, 9))
            || (c >= token(h, 11) && c <= token(h, 12))
            || [4, 5, 6, 7].into_iter().any(|i| c == token(h, i))
            || (!anchor
                && [0, 1, 2, 3, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25]
                    .into_iter()
                    .any(|i| c == token(h, i)))
    }
}
kernel!(nfa_get_reganch,(h,start:*mut State,depth:i32)->i32, {
    if depth > 4 {
        return 0;
    }
    let mut p = start;
    while !p.is_null() {
        let c = (*p).c;
        if c == token(h, 0) || c == token(h, 1) {
            return 1;
        }
        if zero_width(h, c, true) {
            p = (*p).out
        } else if c == token(h, 13) {
            return i32::from(
                nfa_get_reganch(h, (*p).out, depth + 1) != 0
                    && nfa_get_reganch(h, (*p).out1, depth + 1) != 0,
            );
        } else {
            return 0;
        }
    }
    0
});
kernel!(nfa_get_regstart,(h,start:*mut State,depth:i32)->i32, {
    if depth > 4 {
        return 0;
    }
    let mut p = start;
    while !p.is_null() {
        let c = (*p).c;
        if zero_width(h, c, false) {
            p = (*p).out
        } else if c == token(h, 13) {
            let a = nfa_get_regstart(h, (*p).out, depth + 1);
            let b = nfa_get_regstart(h, (*p).out1, depth + 1);
            return if a == b { a } else { 0 };
        } else {
            return c.max(0);
        }
    }
    0
});
kernel!(nfa_get_match_text,(h,start:*mut State)->*mut u8, {
    let mut p = start;
    if (*p).c != token(h, 8) {
        return ptr::null_mut();
    }
    p = (*p).out;
    let mut len = 0;
    while (*p).c > 0 {
        len += char_bytes((*p).c);
        p = (*p).out;
    }
    if (*p).c != token(h, 26) || (*(*p).out).c != token(h, 27) {
        return ptr::null_mut();
    }
    let ret = h.alloc(len).cast::<u8>();
    p = (*(*start).out).out;
    let mut out = ret;
    while (*p).c > 0 {
        out = out.add(unicode::reovim_utf_char2bytes((*p).c, out) as usize);
        p = (*p).out;
    }
    *out = 0;
    ret
});
kernel!(realloc_post_list,(h)->(), {
    let start = *h.post_start();
    let n = (*h.post_end()).offset_from(start) as usize * 3 / 2;
    let offset = (*h.post_ptr()).offset_from(start);
    let p = reovim_regex_realloc(start.cast(), n * size_of::<i32>()).cast::<i32>();
    *h.post_ptr() = p.offset(offset);
    *h.post_end() = p.add(n);
    *h.post_start() = p;
});
kernel!(#[inline] alloc_state,(h,c:i32,out:*mut State,out1:*mut State)->*mut State, {
    if *h.istate() >= *h.nstate() {
        return ptr::null_mut();
    }
    let p = (*h.state_ptr()).offset(*h.istate() as isize);
    *h.istate() += 1;
    (*p).c = c;
    (*p).out = out;
    (*p).out1 = out1;
    (*p).val = 0;
    (*p).id = *h.istate();
    (*p).last = [0, 0];
    p
});
kernel!(frag,(h,start:*mut State,out:*mut PtrList)->Frag, {
    Frag { start, out }
});
kernel!(list1,(h,out:*mut *mut State)->*mut PtrList, {
    let p = out.cast::<PtrList>();
    (*p).next = ptr::null_mut();
    p
});
kernel!(patch,(h,list:*mut PtrList,state:*mut State)->(), {
    let mut p = list;
    while !p.is_null() {
        let next = (*p).next;
        (*p).state = state;
        p = next;
    }
});
kernel!(append,(h,first:*mut PtrList,last:*mut PtrList)->*mut PtrList, {
    let mut p = first;
    while !(*p).next.is_null() {
        p = (*p).next;
    }
    (*p).next = last;
    first
});
kernel!(#[inline] st_push,(h,s:Frag,p:*mut *mut Frag,end:*mut Frag)->(), {
    if *p < end {
        **p = s;
        *p = (*p).add(1);
    }
});
kernel!(#[inline] st_pop,(h,p:*mut *mut Frag,start:*mut Frag)->Frag, {
    *p = (*p).wrapping_offset(-1);
    if *p < start {
        Frag {
            start: ptr::null_mut(),
            out: ptr::null_mut(),
        }
    } else {
        **p
    }
});
kernel!(copy_pim,(h,to:*mut Pim,from:*mut Pim)->(), {
    (*to).result = (*from).result;
    (*to).state = (*from).state;
    copy_sub(h, &raw mut (*to).subs.normal, &raw mut (*from).subs.normal);
    if (*h.rex()).zgroups != 0 {
        copy_sub(h, &raw mut (*to).subs.syntax, &raw mut (*from).subs.syntax)
    }
    (*to).end = (*from).end;
});
kernel!(clear_sub,(h,s:*mut Sub)->(), {
    if (*h.rex()).single.is_null() {
        ptr::write_bytes(
            (&raw mut (*s).positions.multi).cast::<MultiPos>(),
            255,
            (*h.rex()).groups as usize,
        )
    } else {
        ptr::write_bytes(
            (&raw mut (*s).positions.single).cast::<LinePos>(),
            0,
            (*h.rex()).groups as usize,
        )
    }
    (*s).used = 0;
});
kernel!(#[inline(always)] copy_sub,(h,to:*mut Sub,from:*mut Sub)->(), {
    let used = (*from).used;
    (*to).used = used;
    if used <= 0 {
        return;
    }
    if to == from {
        return;
    }
    let multi = (*h.rex()).single.is_null();
    if used == 1 {
        // Both position representations occupy one 16-byte capture slot.
        ptr::copy(
            (&raw const (*from).positions).cast::<u8>(),
            (&raw mut (*to).positions).cast::<u8>(),
            size_of::<MultiPos>(),
        );
    } else if used == 2 {
        ptr::copy(
            (&raw const (*from).positions).cast::<u8>(),
            (&raw mut (*to).positions).cast::<u8>(),
            2 * size_of::<MultiPos>(),
        );
    } else if used == 3 {
        ptr::copy(
            (&raw const (*from).positions).cast::<u8>(),
            (&raw mut (*to).positions).cast::<u8>(),
            3 * size_of::<MultiPos>(),
        );
    } else if used == 4 {
        ptr::copy(
            (&raw const (*from).positions).cast::<u8>(),
            (&raw mut (*to).positions).cast::<u8>(),
            4 * size_of::<MultiPos>(),
        );
    } else if used == 10 {
        // The full initialized capture set has a fixed ABI size.
        ptr::copy(
            (&raw const (*from).positions).cast::<u8>(),
            (&raw mut (*to).positions).cast::<u8>(),
            10 * size_of::<MultiPos>(),
        );
    } else if multi {
        ptr::copy(
            (&raw const (*from).positions.multi).cast::<MultiPos>(),
            (&raw mut (*to).positions.multi).cast::<MultiPos>(),
            used as usize,
        );
    } else {
        ptr::copy(
            (&raw const (*from).positions.single).cast::<LinePos>(),
            (&raw mut (*to).positions.single).cast::<LinePos>(),
            used as usize,
        );
    }
    if multi {
        (*to).original_col = (*from).original_col;
    }
});
kernel!(copy_sub_off,(h,to:*mut Sub,from:*mut Sub)->(), {
    (*to).used = (*to).used.max((*from).used);
    if (*from).used <= 1 {
        return;
    }
    let n = ((*from).used - 1) as usize;
    if size_of::<LinePos>() == size_of::<MultiPos>() || (*h.rex()).single.is_null() {
        ptr::copy(
            (&raw const (*from).positions.multi)
                .cast::<MultiPos>()
                .add(1),
            (&raw mut (*to).positions.multi).cast::<MultiPos>().add(1),
            n,
        )
    } else {
        ptr::copy(
            (&raw const (*from).positions.single)
                .cast::<LinePos>()
                .add(1),
            (&raw mut (*to).positions.single).cast::<LinePos>().add(1),
            n,
        )
    }
});
kernel!(copy_ze_off,(h,to:*mut Sub,from:*mut Sub)->(), {
    if (*h.rex()).zend == 0 {
        return;
    }
    if (*h.rex()).single.is_null() {
        if (*from).positions.multi[0].end_line >= 0 {
            (*to).positions.multi[0].end_line = (*from).positions.multi[0].end_line;
            (*to).positions.multi[0].end_col = (*from).positions.multi[0].end_col;
        }
    } else if !(*from).positions.single[0].end.is_null() {
        (*to).positions.single[0].end = (*from).positions.single[0].end;
    }
});
kernel!(pim_equal,(h,a:*const Pim,b:*const Pim)->bool, {
    let au = a.is_null() || (*a).result == 0;
    let bu = b.is_null() || (*b).result == 0;
    if au {
        return bu;
    }
    if bu || (*(*a).state).id != (*(*b).state).id {
        return false;
    }
    if (*h.rex()).single.is_null() {
        (*a).end.pos.line == (*b).end.pos.line && (*a).end.pos.col == (*b).end.pos.col
    } else {
        (*a).end.ptr == (*b).end.ptr
    }
});
kernel!(has_state_with_pos,(h,l:*mut StateList,state:*mut State,subs:*mut Subs,pim:*mut Pim)->bool, {
    // Empty lists must not dereference the optional query state or captures.
    if (*l).n <= 0 {
        return false;
    }
    // An active query rejects inactive or different Pim before copying through
    // capture slots. Keep the original order for the common inactive query.
    if !pim.is_null() && (*pim).result != 0 {
        for i in 0..(*l).n {
            let t = (*l).threads.offset(i as isize);
            if (*(*t).state).id == (*state).id
                && pim_equal(h, &raw const (*t).pim, pim)
                && nfa::sub_equal(h, &raw mut (*t).subs.normal, &raw mut (*subs).normal)
                && ((*h.rex()).zgroups == 0
                    || nfa::sub_equal(h, &raw mut (*t).subs.syntax, &raw mut (*subs).syntax))
            {
                return true;
            }
        }
    } else {
        for i in 0..(*l).n {
            let t = (*l).threads.offset(i as isize);
            if (*(*t).state).id == (*state).id
                && nfa::sub_equal(h, &raw mut (*t).subs.normal, &raw mut (*subs).normal)
                && ((*h.rex()).zgroups == 0
                    || nfa::sub_equal(h, &raw mut (*t).subs.syntax, &raw mut (*subs).syntax))
                && pim_equal(h, &raw const (*t).pim, pim)
            {
                return true;
            }
        }
    }
    false
});
kernel!(state_in_list,(h,l:*mut StateList,state:*mut State,subs:*mut Subs)->bool, {
    (*state).last[*h.nfa_ll_index() as usize] == (*l).id
        && ((*h.rex()).backref == 0 || has_state_with_pos(h, l, state, subs, ptr::null_mut()))
});
kernel!(nfa_save_listids,(h,p:*mut NfaProg,list:*mut i32)->(), {
    let states = (&raw mut (*p).state).cast::<State>();
    for offset in 0..(*p).states {
        let state = states.offset(offset as isize);
        *list.offset(((*p).states - 1 - offset) as isize) = (*state).last[1];
        (*state).last[1] = 0;
    }
});
kernel!(nfa_restore_listids,(h,p:*mut NfaProg,list:*const i32)->(), {
    let states = (&raw mut (*p).state).cast::<State>();
    for offset in 0..(*p).states {
        (*states.offset(offset as isize)).last[1] =
            *list.offset(((*p).states - 1 - offset) as isize);
    }
});
kernel!(nfa_re_num_cmp,(h,value:u64,op:i32,pos:u64)->bool, {
    match op {
        1 => pos > value,
        2 => pos < value,
        _ => value == pos,
    }
});
kernel!(nfa_did_time_out,(h)->i32, {
    let limit = *h.time_limit();
    if !limit.is_null() && crate::profile_retired::profile_passed_limit(*limit) {
        if !(*h.timed_out()).is_null() {
            **h.timed_out() = 1
        }
        1
    } else {
        0
    }
});
kernel!(nfa_regfree,(h,p:*mut Prog)->(), {
    if !p.is_null() {
        let n = p.cast::<NfaProg>();
        h.free((*n).text.cast());
        h.free((*n).pattern.cast());
        h.free(p.cast());
    }
});
#[repr(C)]
#[derive(Copy, Clone)]
pub struct ArabicHost(pub u8);
#[inline]
unsafe fn achar(_h: &ArabicHost, c: i32) -> *mut AChar {
    unsafe {
        let mut low = 0;
        let mut high = ARABIC_TABLE.len();
        while low < high {
            let mid = (low + high) / 2;
            let p = ARABIC_TABLE.as_ptr().cast_mut().add(mid);
            if (*p).c == c as u32 {
                return p;
            }
            if (c as u32) < (*p).c {
                high = mid
            } else {
                low = mid + 1
            }
        }
        ptr::null_mut()
    }
}
#[inline]
unsafe fn join(h: &ArabicHost, a: i32, b: i32) -> bool {
    unsafe {
        let p = achar(h, a);
        let q = achar(h, b);
        !p.is_null()
            && !q.is_null()
            && ((*p).initial != 0 || (*p).medial != 0)
            && ((*q).final_form != 0 || (*q).medial != 0)
    }
}
#[inline]
fn lam_isolated(c: i32) -> i32 {
    match c {
        0x622 => 0xfef5,
        0x623 => 0xfef7,
        0x625 => 0xfef9,
        0x627 => 0xfefb,
        _ => 0,
    }
}
#[inline]
fn lam_final(c: i32) -> i32 {
    match c {
        0x622 => 0xfef6,
        0x623 => 0xfef8,
        0x625 => 0xfefa,
        0x627 => 0xfefc,
        _ => 0,
    }
}
#[inline]
unsafe fn arabic_ok(h: &ArabicHost, c: i32) -> bool {
    unsafe { c == 0xfeff || !achar(h, c).is_null() }
}
#[inline]
unsafe fn arabic_valid(h: &ArabicHost, c: i32) -> bool {
    unsafe { arabic_ok(h, c) && c != 0x621 }
}
unsafe fn shape(
    h: &ArabicHost,
    c: i32,
    compose: *mut i32,
    prev: i32,
    prev_compose: i32,
    next: i32,
) -> i32 {
    unsafe {
        if !arabic_ok(h, c) {
            return c;
        }
        let enabled = reovim_arabic_enabled();
        let current_lam = enabled && c == 0x644 && lam_isolated(*compose) != 0;
        let prev_lam = enabled && prev == 0x644 && lam_isolated(prev_compose) != 0;
        let shaped = if current_lam {
            let result = if arabic_valid(h, prev) && join(h, prev, 0x644) && !prev_lam {
                lam_final(*compose)
            } else {
                lam_isolated(*compose)
            };
            *compose = 0;
            result
        } else {
            let p = achar(h, c);
            let backward = !prev_lam && join(h, prev, c);
            let forward = join(h, c, next);
            if backward {
                if forward {
                    (*p).medial as i32
                } else {
                    (*p).final_form as i32
                }
            } else if forward {
                (*p).initial as i32
            } else {
                (*p).isolated as i32
            }
        };
        if shaped == 0 { c } else { shaped }
    }
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IndentHost(pub u8);
unsafe fn tabstop_set(_h: &IndentHost, var: *mut u8, array: *mut *mut i32) -> bool {
    unsafe {
        tabstop_set_with(
            var,
            array,
            crate::upcalls_l5_edit::reovim_upcall_l5e_i_native_message,
            crate::upcalls_l5_edit::reovim_upcall_l5e_i_native_message_arg,
        )
    }
}
unsafe fn tabstop_set_with(
    var: *mut u8,
    array: *mut *mut i32,
    message: unsafe extern "C-unwind" fn(*const u8),
    message_arg: unsafe extern "C-unwind" fn(*const u8, *const u8),
) -> bool {
    unsafe {
        if *var == 0 || (*var == b'0' && *var.add(1) == 0) {
            *array = ptr::null_mut();
            return true;
        }
        let mut count = 1usize;
        let mut p = var;
        while *p != 0 {
            if p == var || *p.sub(1) == b',' {
                let mut end = ptr::null_mut();
                if strtol(p, &mut end, 10) <= 0 {
                    if end != p {
                        message(c"E487: Argument must be positive".as_ptr().cast())
                    } else {
                        message_arg(c"E475: Invalid argument: %s".as_ptr().cast(), p)
                    }
                    return false;
                }
            }
            if !(*p).is_ascii_digit() {
                if *p == b',' && p > var && *p.sub(1) != b',' && *p.add(1) != 0 {
                    count += 1
                } else {
                    message_arg(c"E475: Invalid argument: %s".as_ptr().cast(), var);
                    return false;
                }
            }
            p = p.add(1);
        }
        *array = crate::ffi::libc_ext::malloc((count + 1) * size_of::<i32>()).cast();
        **array = count as i32;
        p = var;
        let mut i = 1;
        while *p != 0 {
            let n = atoi(p);
            if n <= 0 || n > 9999 {
                message_arg(c"E475: Invalid argument: %s".as_ptr().cast(), p);
                crate::ffi::libc_ext::free((*array).cast());
                *array = ptr::null_mut();
                return false;
            }
            *(*array).add(i) = n;
            i += 1;
            while *p != 0 && *p != b',' {
                p = p.add(1)
            }
            if *p != 0 {
                p = p.add(1)
            }
        }
        true
    }
}
unsafe fn tabstop_at(_h: &IndentHost, col: i32, ts: i64, vts: *const i32, left: bool) -> i32 {
    unsafe {
        if vts.is_null() || *vts == 0 {
            return ts as i32;
        }
        let end = vts.offset(*vts as isize);
        let mut current = vts.add(1);
        let mut total = 0;
        while current <= end {
            total += *current;
            if total > col {
                return if left && current == vts.add(1) {
                    col
                } else {
                    *current.sub(usize::from(left))
                };
            }
            current = current.add(1);
        }
        *end
    }
}
unsafe fn tabstop_start(_h: &IndentHost, col: i32, ts: i32, vts: *mut i32) -> i32 {
    unsafe {
        if vts.is_null() || *vts == 0 {
            return col - col % ts;
        }
        let end = vts.offset(*vts as isize);
        let mut current = vts.add(1);
        let mut total = 0;
        while current <= end {
            let width = *current;
            total += width;
            if total > col {
                return total - width;
            }
            current = current.add(1);
        }
        let width = *end;
        let excess = total % width;
        col - (col - excess) % width
    }
}
unsafe fn tabstop_fromto(
    _h: &IndentHost,
    start: i32,
    end: i32,
    ts: i32,
    vts: *const i32,
    tabs: *mut i32,
    spaces: *mut i32,
) {
    unsafe {
        let mut left = end - start;
        let ts = if ts == 0 {
            crate::upcalls_l5_edit::reovim_upcall_l5e_i_native_tabstop()
        } else {
            ts
        };
        debug_assert!(ts != 0);
        if vts.is_null() || *vts == 0 {
            let first = ts - start % ts;
            let mut count = 0;
            if left >= first {
                left -= first;
                count += 1
            }
            count += left / ts;
            left -= left / ts * ts;
            *tabs = count;
            *spaces = left;
            return;
        }
        let count = *vts;
        let mut total = 0;
        let mut index = 1;
        let mut padding = 0;
        while index <= count {
            total += *vts.offset(index as isize);
            if total > start {
                padding = total - start;
                break;
            }
            index += 1;
        }
        if index > count {
            let width = *vts.offset(count as isize);
            padding = width - (start - total) % width
        }
        if left < padding {
            *tabs = 0;
            *spaces = left;
            return;
        }
        *tabs = 1;
        left -= padding;
        while left != 0 {
            index += 1;
            if index > count {
                break;
            }
            padding = *vts.offset(index as isize);
            if left < padding {
                *spaces = left;
                return;
            }
            *tabs += 1;
            left -= padding;
        }
        let width = *vts.offset(count as isize);
        *tabs += left / width;
        *spaces = left % *vts.offset(count as isize);
    }
}
unsafe fn tabstop_eq(_h: &IndentHost, a: *const i32, b: *const i32) -> bool {
    unsafe {
        if a.is_null() != b.is_null() {
            return false;
        }
        if a == b {
            return true;
        }
        if *a != *b {
            return false;
        }
        let count = *a;
        if count > 16 {
            if *a.add(1) != *b.add(1) {
                return false;
            }
            return core::slice::from_raw_parts(a.add(2), count as usize - 1)
                == core::slice::from_raw_parts(b.add(2), count as usize - 1);
        }
        for i in 1..=count {
            if *a.offset(i as isize) != *b.offset(i as isize) {
                return false;
            }
        }
        true
    }
}
unsafe fn tabstop_copy(_h: &IndentHost, a: *const i32) -> *mut i32 {
    unsafe {
        if a.is_null() {
            return ptr::null_mut();
        }
        let count = (*a + 1) as usize;
        let p = crate::ffi::libc_ext::malloc(count * size_of::<i32>()).cast::<i32>();
        ptr::copy_nonoverlapping(a, p, count);
        p
    }
}
unsafe fn tabstop_count(_h: &IndentHost, a: *mut i32) -> i32 {
    unsafe { if a.is_null() { 0 } else { *a } }
}
unsafe fn tabstop_first(_h: &IndentHost, a: *mut i32) -> i32 {
    unsafe { if a.is_null() { 8 } else { *a.add(1) } }
}

#[cfg(test)]
mod indent_host_tests {
    use super::*;
    use std::sync::{LazyLock, Mutex};

    static ERRORS: LazyLock<Mutex<Vec<String>>> = LazyLock::new(|| Mutex::new(Vec::new()));

    unsafe extern "C-unwind" fn test_msg(msg: *const u8) {
        let s = unsafe { std::ffi::CStr::from_ptr(msg.cast()) }
            .to_string_lossy()
            .into_owned();
        ERRORS.lock().unwrap().push(s);
    }
    unsafe extern "C-unwind" fn test_msg_arg(msg: *const u8, arg: *const u8) {
        let m = unsafe { std::ffi::CStr::from_ptr(msg.cast()) }.to_string_lossy();
        let a = unsafe { std::ffi::CStr::from_ptr(arg.cast()) }.to_string_lossy();
        ERRORS.lock().unwrap().push(m.replace("%s", &a));
    }

    #[test]
    fn tabstop_set_uses_direct_strtol_and_atoi_without_host_callbacks() {
        let h = IndentHost(0);
        unsafe {
            let mut arr: *mut i32 = ptr::null_mut();
            let mut spec = *b"4,8,12\0";
            assert!(tabstop_set_with(
                spec.as_mut_ptr(),
                &mut arr,
                test_msg,
                test_msg_arg,
            ));
            assert!(!arr.is_null());
            assert_eq!(core::slice::from_raw_parts(arr, 4), &[3, 4, 8, 12]);
            assert_eq!(tabstop_count(&h, arr), 3);
            assert_eq!(tabstop_first(&h, arr), 4);
            assert_eq!(tabstop_at(&h, 0, 8, arr, false), 4);
            assert_eq!(tabstop_at(&h, 5, 8, arr, false), 8);
            assert_eq!(tabstop_start(&h, 6, 8, arr), 4);
            let copy = tabstop_copy(&h, arr);
            assert!(tabstop_eq(&h, arr, copy));
            crate::ffi::libc_ext::free(copy.cast());
            crate::ffi::libc_ext::free(arr.cast());

            let cases: &[(&str, bool, &str, &[i32])] = &[
                ("", true, "", &[]),
                ("0", true, "", &[]),
                ("1", true, "", &[1, 1]),
                ("8", true, "", &[1, 8]),
                ("1,2,3", true, "", &[3, 1, 2, 3]),
                ("9999", true, "", &[1, 9999]),
                ("10000", false, "E475: Invalid argument: 10000", &[]),
                ("-1", false, "E487: Argument must be positive", &[]),
                ("+1", false, "E475: Invalid argument: +1", &[]),
                (" 1", false, "E475: Invalid argument:  1", &[]),
                ("a", false, "E475: Invalid argument: a", &[]),
                ("1,", false, "E475: Invalid argument: 1,", &[]),
                ("1,,2", false, "E475: Invalid argument: ,2", &[]),
                ("1,0", false, "E487: Argument must be positive", &[]),
                ("0,1", false, "E487: Argument must be positive", &[]),
                ("1,-1", false, "E487: Argument must be positive", &[]),
                (
                    "2147483648",
                    false,
                    "E475: Invalid argument: 2147483648",
                    &[],
                ),
                ("4294967297", true, "", &[1, 1]),
                (
                    "999999999999999999999",
                    false,
                    "E475: Invalid argument: 999999999999999999999",
                    &[],
                ),
                ("1,2x", false, "E475: Invalid argument: 1,2x", &[]),
            ];
            for &(input, expected_ok, expected_err, expected_arr) in cases {
                ERRORS.lock().unwrap().clear();
                let mut buf = input.as_bytes().to_vec();
                buf.push(0);
                let mut out: *mut i32 = ptr::null_mut();
                let ok = tabstop_set_with(buf.as_mut_ptr(), &mut out, test_msg, test_msg_arg);
                assert_eq!(ok, expected_ok, "input={input:?}");
                let errs = ERRORS.lock().unwrap().clone();
                if expected_err.is_empty() {
                    assert!(errs.is_empty(), "input={input:?} errs={errs:?}");
                } else {
                    assert_eq!(errs, vec![expected_err.to_string()], "input={input:?}");
                }
                if expected_arr.is_empty() {
                    assert!(out.is_null(), "input={input:?}");
                } else {
                    assert!(!out.is_null(), "input={input:?}");
                    assert_eq!(
                        core::slice::from_raw_parts(out, expected_arr.len()),
                        expected_arr,
                        "input={input:?}"
                    );
                    crate::ffi::libc_ext::free(out.cast());
                }
            }
        }
    }
}

/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_no_Magic(x: i32, host: *const RegexHost) -> i32 {
    unsafe { no_Magic(&*host, x) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_toggle_Magic(x: i32, host: *const RegexHost) -> i32 {
    unsafe { toggle_Magic(&*host, x) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_re_multi_type(c: i32, host: *const RegexHost) -> i32 {
    unsafe { re_multi_type(&*host, c) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_backslash_trans(c: i32, host: *const RegexHost) -> i32 {
    unsafe { backslash_trans(&*host, c) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_get_char_class(pp: *mut *mut u8, host: *const RegexHost) -> i32 {
    unsafe { get_char_class(&*host, pp) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_init_class_tab(host: *const RegexHost) {
    unsafe { init_class_tab(&*host) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_get_equi_class(pp: *mut *mut u8, host: *const RegexHost) -> i32 {
    unsafe { get_equi_class(&*host, pp) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_get_coll_element(pp: *mut *mut u8, host: *const RegexHost) -> i32 {
    unsafe { get_coll_element(&*host, pp) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_skip_anyof(p: *mut u8, host: *const RegexHost) -> *mut u8 {
    unsafe { skip_anyof(&*host, p) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_skip_regexp_err(
    startp: *mut u8,
    delim: i32,
    magic: i32,
    host: *const RegexHost,
) -> *mut u8 {
    unsafe { skip_regexp_err(&*host, startp, delim, magic) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_skip_regexp_ex(
    startp: *mut u8,
    dirc: i32,
    magic: i32,
    newp: *mut *mut u8,
    dropped: *mut i32,
    magic_val: *mut i32,
    host: *const RegexHost,
) -> *mut u8 {
    unsafe { skip_regexp_ex(&*host, startp, dirc, magic, newp, dropped, magic_val) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_initchr(str: *mut u8, host: *const RegexHost) {
    unsafe { initchr(&*host, str) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_save_parse_state(ps: *mut ParseState, host: *const RegexHost) {
    unsafe { save_parse_state(&*host, ps) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_restore_parse_state(ps: *mut ParseState, host: *const RegexHost) {
    unsafe { restore_parse_state(&*host, ps) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_skipchr(host: *const RegexHost) {
    unsafe { skipchr(&*host) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_skipchr_keepstart(host: *const RegexHost) {
    unsafe { skipchr_keepstart(&*host) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_getchr(host: *const RegexHost) -> i32 {
    unsafe { getchr(&*host) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_ungetchr(host: *const RegexHost) {
    unsafe { ungetchr(&*host) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_gethexchrs(maxinputlen: i32, host: *const RegexHost) -> i64 {
    unsafe { gethexchrs(&*host, maxinputlen) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_getdecchrs(host: *const RegexHost) -> i64 {
    unsafe { getdecchrs(&*host) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_getoctchrs(host: *const RegexHost) -> i64 {
    unsafe { getoctchrs(&*host) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_read_limits(
    minval: *mut i32,
    maxval: *mut i32,
    host: *const RegexHost,
) -> i32 {
    unsafe { read_limits(&*host, minval, maxval) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_reg_getline_common(
    lnum: i32,
    flags: i32,
    line: *mut *mut u8,
    length: *mut i32,
    host: *const RegexHost,
) {
    unsafe { reg_getline_common(&*host, lnum, flags, line, length) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_make_extmatch(host: *const RegexHost) -> *mut ExtMatch {
    unsafe { make_extmatch(&*host) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_ref_extmatch(
    em: *mut ExtMatch,
    host: *const RegexHost,
) -> *mut ExtMatch {
    unsafe { ref_extmatch(&*host, em) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_unref_extmatch(em: *mut ExtMatch, host: *const RegexHost) {
    unsafe { unref_extmatch(&*host, em) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_reg_prev_class(host: *const RegexHost) -> i32 {
    unsafe { reg_prev_class(&*host) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_prog_magic_wrong(host: *const RegexHost) -> i32 {
    unsafe { prog_magic_wrong(&*host) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_cleanup_subexpr(host: *const RegexHost) {
    unsafe { cleanup_subexpr(&*host) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_cleanup_zsubexpr(host: *const RegexHost) {
    unsafe { cleanup_zsubexpr(&*host) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_reg_nextline(host: *const RegexHost) {
    unsafe { reg_nextline(&*host) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_match_with_backref(
    start_lnum: i32,
    start_col: i32,
    end_lnum: i32,
    end_col: i32,
    bytelen: *mut i32,
    host: *const RegexHost,
) -> i32 {
    unsafe { match_with_backref(&*host, start_lnum, start_col, end_lnum, end_col, bytelen) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_re_mult_next(what: *mut u8, host: *const RegexHost) -> bool {
    unsafe { re_mult_next(&*host, what) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_mb_decompose(
    c: i32,
    c1: *mut i32,
    c2: *mut i32,
    c3: *mut i32,
    host: *const RegexHost,
) {
    unsafe { mb_decompose(&*host, c, c1, c2, c3) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_cstrncmp(
    s1: *mut u8,
    s2: *mut u8,
    n: *mut i32,
    host: *const RegexHost,
) -> i32 {
    unsafe { cstrncmp(&*host, s1, s2, n) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_cstrchr(s: *const u8, c: i32, host: *const RegexHost) -> *mut u8 {
    unsafe { cstrchr(&*host, s, c) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_fill_submatch_list(
    argc: i32,
    argv: *mut Value,
    argskip: i32,
    fp: *mut c_void,
    host: *const RegexHost,
) -> i32 {
    unsafe { fill_submatch_list(&*host, argc, argv, argskip, fp) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_clear_submatch_list(sl: *mut StaticList10, host: *const RegexHost) {
    unsafe { clear_submatch_list(&*host, sl) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_free_resub_eval_result(host: *const RegexHost) {
    unsafe { free_resub_eval_result(&*host) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_init_regexec_multi(
    rmp: *mut MultiMatch,
    win: *mut c_void,
    buf: *mut c_void,
    lnum: i32,
    host: *const RegexHost,
) {
    unsafe { init_regexec_multi(&*host, rmp, win, buf, lnum) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_regcomp_start(
    expr: *mut u8,
    re_flags: i32,
    host: *const RegexHost,
) {
    unsafe { regcomp_start(&*host, expr, re_flags) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_use_multibytecode(c: i32, host: *const RegexHost) -> bool {
    unsafe { use_multibytecode(&*host, c) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_regc(b: i32, host: *const RegexHost) {
    unsafe { regc(&*host, b) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_regmbc(c: i32, host: *const RegexHost) {
    unsafe { regmbc(&*host, c) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_regnode(op: i32, host: *const RegexHost) -> *mut u8 {
    unsafe { regnode(&*host, op) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_re_put_uint32(
    p: *mut u8,
    val: u32,
    host: *const RegexHost,
) -> *mut u8 {
    unsafe { re_put_uint32(&*host, p, val) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_regnext(p: *mut u8, host: *const RegexHost) -> *mut u8 {
    unsafe { regnext(&*host, p) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_regtail(p: *mut u8, val: *const u8, host: *const RegexHost) {
    unsafe { regtail(&*host, p, val) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_regoptail(p: *mut u8, val: *mut u8, host: *const RegexHost) {
    unsafe { regoptail(&*host, p, val) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_reginsert(op: i32, opnd: *mut u8, host: *const RegexHost) {
    unsafe { reginsert(&*host, op, opnd) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_reginsert_nr(
    op: i32,
    val: i64,
    opnd: *mut u8,
    host: *const RegexHost,
) {
    unsafe { reginsert_nr(&*host, op, val, opnd) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_reginsert_limits(
    op: i32,
    minval: i64,
    maxval: i64,
    opnd: *mut u8,
    host: *const RegexHost,
) {
    unsafe { reginsert_limits(&*host, op, minval, maxval, opnd) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_seen_endbrace(refnum: i32, host: *const RegexHost) -> i32 {
    unsafe { seen_endbrace(&*host, refnum) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_coll_get_char(host: *const RegexHost) -> i32 {
    unsafe { coll_get_char(&*host) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_reg_save(
    save: *mut Saved,
    gap: *mut GArray,
    host: *const RegexHost,
) {
    unsafe { reg_save(&*host, save, gap) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_reg_restore(
    save: *mut Saved,
    gap: *mut GArray,
    host: *const RegexHost,
) {
    unsafe { reg_restore(&*host, save, gap) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_reg_save_equal(save: *const Saved, host: *const RegexHost) -> bool {
    unsafe { reg_save_equal(&*host, save) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_save_se_multi(
    savep: *mut SaveExpr,
    posp: *mut Pos,
    host: *const RegexHost,
) {
    unsafe { save_se_multi(&*host, savep, posp) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_save_se_one(
    savep: *mut SaveExpr,
    pp: *mut *mut u8,
    host: *const RegexHost,
) {
    unsafe { save_se_one(&*host, savep, pp) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_regstack_push(
    state: i32,
    scan: *mut u8,
    host: *const RegexHost,
) -> *mut RegItem {
    unsafe { regstack_push(&*host, state, scan) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_regstack_pop(scan: *mut *mut u8, host: *const RegexHost) {
    unsafe { regstack_pop(&*host, scan) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_save_subexpr(bp: *mut Behind, host: *const RegexHost) {
    unsafe { save_subexpr(&*host, bp) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_restore_subexpr(bp: *mut Behind, host: *const RegexHost) {
    unsafe { restore_subexpr(&*host, bp) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_re_num_cmp(
    val: u32,
    scan: *const u8,
    host: *const RegexHost,
) -> i32 {
    unsafe { re_num_cmp(&*host, val, scan) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_nfa_regcomp_start(
    expr: *mut u8,
    re_flags: i32,
    host: *const RegexHost,
) {
    unsafe { nfa_regcomp_start(&*host, expr, re_flags) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_nfa_get_reganch(
    start: *mut State,
    depth: i32,
    host: *const RegexHost,
) -> i32 {
    unsafe { nfa_get_reganch(&*host, start, depth) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_nfa_get_regstart(
    start: *mut State,
    depth: i32,
    host: *const RegexHost,
) -> i32 {
    unsafe { nfa_get_regstart(&*host, start, depth) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_nfa_get_match_text(
    start: *mut State,
    host: *const RegexHost,
) -> *mut u8 {
    unsafe { nfa_get_match_text(&*host, start) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_realloc_post_list(host: *const RegexHost) {
    unsafe { realloc_post_list(&*host) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_alloc_state(
    c: i32,
    out: *mut State,
    out1: *mut State,
    host: *const RegexHost,
) -> *mut State {
    unsafe { alloc_state(&*host, c, out, out1) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_frag(
    start: *mut State,
    out: *mut PtrList,
    host: *const RegexHost,
) -> Frag {
    unsafe { frag(&*host, start, out) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_list1(
    outp: *mut *mut State,
    host: *const RegexHost,
) -> *mut PtrList {
    unsafe { list1(&*host, outp) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_patch(l: *mut PtrList, s: *mut State, host: *const RegexHost) {
    unsafe { patch(&*host, l, s) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_append(
    l1: *mut PtrList,
    l2: *mut PtrList,
    host: *const RegexHost,
) -> *mut PtrList {
    unsafe { append(&*host, l1, l2) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_st_push(
    s: Frag,
    p: *mut *mut Frag,
    stack_end: *mut Frag,
    host: *const RegexHost,
) {
    unsafe { st_push(&*host, s, p, stack_end) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_st_pop(
    p: *mut *mut Frag,
    stack: *mut Frag,
    host: *const RegexHost,
) -> Frag {
    unsafe { st_pop(&*host, p, stack) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_copy_pim(to: *mut Pim, from: *mut Pim, host: *const RegexHost) {
    unsafe { copy_pim(&*host, to, from) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_clear_sub(sub: *mut Sub, host: *const RegexHost) {
    unsafe { clear_sub(&*host, sub) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
// Keep ABI fixed-span specialization outside the inlined Rust NFA kernel.
pub unsafe extern "C" fn reovim_copy_sub(to: *mut Sub, from: *mut Sub, host: *const RegexHost) {
    unsafe {
        let h = &*host;
        let used = (*from).used;
        (*to).used = used;
        if used <= 0 {
            return;
        }
        if to == from {
            return;
        }
        let multi = (*h.rex()).single.is_null();
        if used == 1 {
            // Both position representations occupy one 16-byte capture slot.
            ptr::copy(
                (&raw const (*from).positions).cast::<u8>(),
                (&raw mut (*to).positions).cast::<u8>(),
                size_of::<MultiPos>(),
            );
        } else if used == 2 {
            ptr::copy(
                (&raw const (*from).positions).cast::<u8>(),
                (&raw mut (*to).positions).cast::<u8>(),
                2 * size_of::<MultiPos>(),
            );
        } else if used == 3 {
            ptr::copy(
                (&raw const (*from).positions).cast::<u8>(),
                (&raw mut (*to).positions).cast::<u8>(),
                3 * size_of::<MultiPos>(),
            );
        } else if multi {
            ptr::copy(
                (&raw const (*from).positions.multi).cast::<MultiPos>(),
                (&raw mut (*to).positions.multi).cast::<MultiPos>(),
                used as usize,
            );
        } else if used == 4 {
            ptr::copy(
                (&raw const (*from).positions.single).cast::<LinePos>(),
                (&raw mut (*to).positions.single).cast::<LinePos>(),
                4,
            );
        } else if used == 10 {
            ptr::copy(
                (&raw const (*from).positions.single).cast::<LinePos>(),
                (&raw mut (*to).positions.single).cast::<LinePos>(),
                10,
            );
        } else {
            ptr::copy(
                (&raw const (*from).positions.single).cast::<LinePos>(),
                (&raw mut (*to).positions.single).cast::<LinePos>(),
                used as usize,
            );
        }
        if multi {
            (*to).original_col = (*from).original_col;
        }
    }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_copy_sub_off(to: *mut Sub, from: *mut Sub, host: *const RegexHost) {
    unsafe { copy_sub_off(&*host, to, from) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_copy_ze_off(to: *mut Sub, from: *mut Sub, host: *const RegexHost) {
    unsafe { copy_ze_off(&*host, to, from) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_pim_equal(
    one: *const Pim,
    two: *const Pim,
    host: *const RegexHost,
) -> bool {
    unsafe { pim_equal(&*host, one, two) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_has_state_with_pos(
    l: *mut StateList,
    state: *mut State,
    subs: *mut Subs,
    pim: *mut Pim,
    host: *const RegexHost,
) -> bool {
    unsafe { has_state_with_pos(&*host, l, state, subs, pim) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_state_in_list(
    l: *mut StateList,
    state: *mut State,
    subs: *mut Subs,
    host: *const RegexHost,
) -> bool {
    unsafe { state_in_list(&*host, l, state, subs) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_nfa_save_listids(
    prog: *mut NfaProg,
    list: *mut i32,
    host: *const RegexHost,
) {
    unsafe { nfa_save_listids(&*host, prog, list) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_nfa_restore_listids(
    prog: *mut NfaProg,
    list: *const i32,
    host: *const RegexHost,
) {
    unsafe { nfa_restore_listids(&*host, prog, list) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_nfa_re_num_cmp(
    val: u64,
    op: i32,
    pos: u64,
    host: *const RegexHost,
) -> bool {
    unsafe { nfa_re_num_cmp(&*host, val, op, pos) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_nfa_did_time_out(host: *const RegexHost) -> i32 {
    unsafe { nfa_did_time_out(&*host) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_nfa_regfree(prog: *mut Prog, host: *const RegexHost) {
    unsafe { nfa_regfree(&*host, prog) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_find_achar(c: i32, host: *const ArabicHost) -> *mut AChar {
    unsafe { achar(&*host, c) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_chg_c_laa2i(hid_c: i32, _host: *const ArabicHost) -> i32 {
    lam_isolated(hid_c)
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_chg_c_laa2f(hid_c: i32, _host: *const ArabicHost) -> i32 {
    lam_final(hid_c)
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_can_join(c1: i32, c2: i32, host: *const ArabicHost) -> i32 {
    unsafe { i32::from(join(&*host, c1, c2)) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_A_is_iso(c: i32, host: *const ArabicHost) -> bool {
    unsafe { !achar(&*host, c).is_null() }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_A_is_ok(c: i32, host: *const ArabicHost) -> bool {
    unsafe { arabic_ok(&*host, c) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_A_is_valid(c: i32, host: *const ArabicHost) -> bool {
    unsafe { arabic_valid(&*host, c) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_arabic_shape(
    c: i32,
    c1p: *mut i32,
    prev_c: i32,
    prev_c1: i32,
    next_c: i32,
    host: *const ArabicHost,
) -> i32 {
    unsafe { shape(&*host, c, c1p, prev_c, prev_c1, next_c) }
}

static ARABIC_TABLE: [AChar; 54] = [
    AChar {
        c: 0x0621,
        isolated: 0xfe80,
        initial: 0,
        medial: 0,
        final_form: 0,
    },
    AChar {
        c: 0x0622,
        isolated: 0xfe81,
        initial: 0,
        medial: 0,
        final_form: 0xfe82,
    },
    AChar {
        c: 0x0623,
        isolated: 0xfe83,
        initial: 0,
        medial: 0,
        final_form: 0xfe84,
    },
    AChar {
        c: 0x0624,
        isolated: 0xfe85,
        initial: 0,
        medial: 0,
        final_form: 0xfe86,
    },
    AChar {
        c: 0x0625,
        isolated: 0xfe87,
        initial: 0,
        medial: 0,
        final_form: 0xfe88,
    },
    AChar {
        c: 0x0626,
        isolated: 0xfe89,
        initial: 0xfe8b,
        medial: 0xfe8c,
        final_form: 0xfe8a,
    },
    AChar {
        c: 0x0627,
        isolated: 0xfe8d,
        initial: 0,
        medial: 0,
        final_form: 0xfe8e,
    },
    AChar {
        c: 0x0628,
        isolated: 0xfe8f,
        initial: 0xfe91,
        medial: 0xfe92,
        final_form: 0xfe90,
    },
    AChar {
        c: 0x0629,
        isolated: 0xfe93,
        initial: 0,
        medial: 0,
        final_form: 0xfe94,
    },
    AChar {
        c: 0x062a,
        isolated: 0xfe95,
        initial: 0xfe97,
        medial: 0xfe98,
        final_form: 0xfe96,
    },
    AChar {
        c: 0x062b,
        isolated: 0xfe99,
        initial: 0xfe9b,
        medial: 0xfe9c,
        final_form: 0xfe9a,
    },
    AChar {
        c: 0x062c,
        isolated: 0xfe9d,
        initial: 0xfe9f,
        medial: 0xfea0,
        final_form: 0xfe9e,
    },
    AChar {
        c: 0x062d,
        isolated: 0xfea1,
        initial: 0xfea3,
        medial: 0xfea4,
        final_form: 0xfea2,
    },
    AChar {
        c: 0x062e,
        isolated: 0xfea5,
        initial: 0xfea7,
        medial: 0xfea8,
        final_form: 0xfea6,
    },
    AChar {
        c: 0x062f,
        isolated: 0xfea9,
        initial: 0,
        medial: 0,
        final_form: 0xfeaa,
    },
    AChar {
        c: 0x0630,
        isolated: 0xfeab,
        initial: 0,
        medial: 0,
        final_form: 0xfeac,
    },
    AChar {
        c: 0x0631,
        isolated: 0xfead,
        initial: 0,
        medial: 0,
        final_form: 0xfeae,
    },
    AChar {
        c: 0x0632,
        isolated: 0xfeaf,
        initial: 0,
        medial: 0,
        final_form: 0xfeb0,
    },
    AChar {
        c: 0x0633,
        isolated: 0xfeb1,
        initial: 0xfeb3,
        medial: 0xfeb4,
        final_form: 0xfeb2,
    },
    AChar {
        c: 0x0634,
        isolated: 0xfeb5,
        initial: 0xfeb7,
        medial: 0xfeb8,
        final_form: 0xfeb6,
    },
    AChar {
        c: 0x0635,
        isolated: 0xfeb9,
        initial: 0xfebb,
        medial: 0xfebc,
        final_form: 0xfeba,
    },
    AChar {
        c: 0x0636,
        isolated: 0xfebd,
        initial: 0xfebf,
        medial: 0xfec0,
        final_form: 0xfebe,
    },
    AChar {
        c: 0x0637,
        isolated: 0xfec1,
        initial: 0xfec3,
        medial: 0xfec4,
        final_form: 0xfec2,
    },
    AChar {
        c: 0x0638,
        isolated: 0xfec5,
        initial: 0xfec7,
        medial: 0xfec8,
        final_form: 0xfec6,
    },
    AChar {
        c: 0x0639,
        isolated: 0xfec9,
        initial: 0xfecb,
        medial: 0xfecc,
        final_form: 0xfeca,
    },
    AChar {
        c: 0x063a,
        isolated: 0xfecd,
        initial: 0xfecf,
        medial: 0xfed0,
        final_form: 0xfece,
    },
    AChar {
        c: 0x0640,
        isolated: 0,
        initial: 0x0640,
        medial: 0x0640,
        final_form: 0x0640,
    },
    AChar {
        c: 0x0641,
        isolated: 0xfed1,
        initial: 0xfed3,
        medial: 0xfed4,
        final_form: 0xfed2,
    },
    AChar {
        c: 0x0642,
        isolated: 0xfed5,
        initial: 0xfed7,
        medial: 0xfed8,
        final_form: 0xfed6,
    },
    AChar {
        c: 0x0643,
        isolated: 0xfed9,
        initial: 0xfedb,
        medial: 0xfedc,
        final_form: 0xfeda,
    },
    AChar {
        c: 0x0644,
        isolated: 0xfedd,
        initial: 0xfedf,
        medial: 0xfee0,
        final_form: 0xfede,
    },
    AChar {
        c: 0x0645,
        isolated: 0xfee1,
        initial: 0xfee3,
        medial: 0xfee4,
        final_form: 0xfee2,
    },
    AChar {
        c: 0x0646,
        isolated: 0xfee5,
        initial: 0xfee7,
        medial: 0xfee8,
        final_form: 0xfee6,
    },
    AChar {
        c: 0x0647,
        isolated: 0xfee9,
        initial: 0xfeeb,
        medial: 0xfeec,
        final_form: 0xfeea,
    },
    AChar {
        c: 0x0648,
        isolated: 0xfeed,
        initial: 0,
        medial: 0,
        final_form: 0xfeee,
    },
    AChar {
        c: 0x0649,
        isolated: 0xfeef,
        initial: 0,
        medial: 0,
        final_form: 0xfef0,
    },
    AChar {
        c: 0x064a,
        isolated: 0xfef1,
        initial: 0xfef3,
        medial: 0xfef4,
        final_form: 0xfef2,
    },
    AChar {
        c: 0x064b,
        isolated: 0xfe70,
        initial: 0,
        medial: 0,
        final_form: 0,
    },
    AChar {
        c: 0x064c,
        isolated: 0xfe72,
        initial: 0,
        medial: 0,
        final_form: 0,
    },
    AChar {
        c: 0x064d,
        isolated: 0xfe74,
        initial: 0,
        medial: 0,
        final_form: 0,
    },
    AChar {
        c: 0x064e,
        isolated: 0xfe76,
        initial: 0,
        medial: 0xfe77,
        final_form: 0,
    },
    AChar {
        c: 0x064f,
        isolated: 0xfe78,
        initial: 0,
        medial: 0xfe79,
        final_form: 0,
    },
    AChar {
        c: 0x0650,
        isolated: 0xfe7a,
        initial: 0,
        medial: 0xfe7b,
        final_form: 0,
    },
    AChar {
        c: 0x0651,
        isolated: 0xfe7c,
        initial: 0,
        medial: 0xfe7c,
        final_form: 0,
    },
    AChar {
        c: 0x0652,
        isolated: 0xfe7e,
        initial: 0,
        medial: 0xfe7f,
        final_form: 0,
    },
    AChar {
        c: 0x0653,
        isolated: 0,
        initial: 0,
        medial: 0,
        final_form: 0,
    },
    AChar {
        c: 0x0654,
        isolated: 0,
        initial: 0,
        medial: 0,
        final_form: 0,
    },
    AChar {
        c: 0x0655,
        isolated: 0,
        initial: 0,
        medial: 0,
        final_form: 0,
    },
    AChar {
        c: 0x067e,
        isolated: 0xfb56,
        initial: 0xfb58,
        medial: 0xfb59,
        final_form: 0xfb57,
    },
    AChar {
        c: 0x0686,
        isolated: 0xfb7a,
        initial: 0xfb7c,
        medial: 0xfb7d,
        final_form: 0xfb7b,
    },
    AChar {
        c: 0x0698,
        isolated: 0xfb8a,
        initial: 0,
        medial: 0,
        final_form: 0xfb8b,
    },
    AChar {
        c: 0x06a9,
        isolated: 0xfb8e,
        initial: 0xfb90,
        medial: 0xfb91,
        final_form: 0xfb8f,
    },
    AChar {
        c: 0x06af,
        isolated: 0xfb92,
        initial: 0xfb94,
        medial: 0xfb95,
        final_form: 0xfb93,
    },
    AChar {
        c: 0x06cc,
        isolated: 0xfbfc,
        initial: 0xfbfe,
        medial: 0xfbff,
        final_form: 0xfbfd,
    },
];

unsafe extern "C" fn reovim_arabic_enabled() -> bool {
    crate::value::mbyte::MbyteHost::arabic_shaping()
}

#[unsafe(export_name = "reovim_arabic_host")]
pub static REOVIM_ARABIC_HOST: ArabicHost = ArabicHost(0);

/// # Safety
/// Retains Neovim's `arabic_maycombine` C entry point contract.
pub unsafe extern "C" fn entry_arabic_maycombine(two: i32) -> bool {
    crate::grapheme::reovim_arabic_maycombine(two, unsafe { reovim_arabic_enabled() })
}

/// # Safety
/// Retains Neovim's `arabic_combine` C entry point contract.
pub unsafe extern "C" fn entry_arabic_combine(one: i32, two: i32) -> bool {
    crate::grapheme::reovim_arabic_combine(one, two, unsafe { reovim_arabic_enabled() })
}

/// # Safety
/// Retains Neovim's `arabic_shape` C entry point contract.
pub unsafe extern "C" fn entry_arabic_shape(
    c: i32,
    c1p: *mut i32,
    prev_c: i32,
    prev_c1: i32,
    next_c: i32,
) -> i32 {
    unsafe { shape(&REOVIM_ARABIC_HOST, c, c1p, prev_c, prev_c1, next_c) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_tabstop_set(
    var: *mut u8,
    array: *mut *mut i32,
    host: *const IndentHost,
) -> bool {
    unsafe { tabstop_set(&*host, var, array) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_tabstop_at(
    col: i32,
    ts: i64,
    vts: *const i32,
    left: bool,
    host: *const IndentHost,
) -> i32 {
    unsafe { tabstop_at(&*host, col, ts, vts, left) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_tabstop_start(
    col: i32,
    ts: i32,
    vts: *mut i32,
    host: *const IndentHost,
) -> i32 {
    unsafe { tabstop_start(&*host, col, ts, vts) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_tabstop_fromto(
    start_col: i32,
    end_col: i32,
    ts_arg: i32,
    vts: *const i32,
    ntabs: *mut i32,
    nspcs: *mut i32,
    host: *const IndentHost,
) {
    unsafe { tabstop_fromto(&*host, start_col, end_col, ts_arg, vts, ntabs, nspcs) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_tabstop_eq(
    ts1: *const i32,
    ts2: *const i32,
    host: *const IndentHost,
) -> bool {
    unsafe { tabstop_eq(&*host, ts1, ts2) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_tabstop_copy(
    oldts: *const i32,
    host: *const IndentHost,
) -> *mut i32 {
    unsafe { tabstop_copy(&*host, oldts) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_tabstop_count(ts: *mut i32, host: *const IndentHost) -> i32 {
    unsafe { tabstop_count(&*host, ts) }
}
/// # Safety
/// Pointers and host state follow the original C function contract.
#[allow(non_snake_case)]
pub unsafe extern "C" fn reovim_tabstop_first(ts: *mut i32, host: *const IndentHost) -> i32 {
    unsafe { tabstop_first(&*host, ts) }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn regex_struct_invariants() {
        assert_eq!(offset_of!(Pos, line), 0);
        assert!(offset_of!(Pos, col) >= size_of::<i32>());
        assert_eq!(offset_of!(Saved, location), 0);
        assert_eq!(offset_of!(SaveExpr, location), 0);
        assert_eq!(offset_of!(RegItem, state), 0);
        assert_eq!(offset_of!(Behind, after), 0);
        assert_eq!(offset_of!(ParseState, parse), 0);
        assert_eq!(offset_of!(Prog, engine), 0);
        assert_eq!(offset_of!(Match, prog), 0);
        assert_eq!(offset_of!(MultiMatch, prog), 0);
        assert_eq!(offset_of!(ExtMatch, refs), 0);
        assert_eq!(offset_of!(Rex, single), 0);
        assert_eq!(offset_of!(SubMatch, single), 0);
        assert_eq!(offset_of!(State, c), 0);
        assert_eq!(offset_of!(PtrList, next), 0);
        assert_eq!(offset_of!(PtrList, state), 0);
        assert_eq!(offset_of!(Frag, start), 0);
        assert_eq!(offset_of!(MultiPos, start_line), 0);
        assert_eq!(offset_of!(LinePos, start), 0);
        assert_eq!(offset_of!(Sub, used), 0);
        assert_eq!(offset_of!(Subs, normal), 0);
        assert_eq!(offset_of!(Pim, result), 0);
        assert_eq!(offset_of!(Thread, state), 0);
        assert_eq!(offset_of!(StateList, threads), 0);
        // NfaProg and BtProg share the Prog prefix at offset 0.
        assert_eq!(offset_of!(NfaProg, engine), offset_of!(Prog, engine));
        assert_eq!(offset_of!(NfaProg, flags), offset_of!(Prog, flags));
        assert_eq!(
            offset_of!(NfaProg, engine_number),
            offset_of!(Prog, engine_number)
        );
        assert_eq!(offset_of!(NfaProg, re_flags), offset_of!(Prog, re_flags));
        assert_eq!(offset_of!(NfaProg, in_use), offset_of!(Prog, in_use));

        assert_eq!(offset_of!(AChar, c), 0);
        assert_eq!(size_of::<ArabicHost>(), 1);
        assert_eq!(size_of::<IndentHost>(), 1);
    }
}
kernel!(skip_to_start,(h,c:i32,col:*mut i32)->i32, {
    let r = h.rex();
    let p = if (*r).single.is_null() {
        let total_len = line_len(h, (*r).line_number);
        if *col >= total_len {
            ptr::null_mut()
        } else {
            cstrchr_known_len(
                h,
                (*r).line.offset(*col as isize),
                (total_len - *col) as usize,
                c,
            )
        }
    } else {
        cstrchr(h, (*r).line.offset(*col as isize), c)
    };
    if p.is_null() {
        0
    } else {
        *col = p.offset_from((*r).line) as i32;
        1
    }
});
#[inline(always)]
unsafe fn literal_fold(h: &RegexHost, c: i32) -> i32 {
    // ASCII folding is invariant in the pinned utf_fold implementation.
    if (0..128).contains(&c) {
        if (65..=90).contains(&c) { c + 32 } else { c }
    } else {
        unsafe { h.fold(c) }
    }
}
/// Ranges up to this width are checked by folding every member, as Neovim does.
const RANGE_FOLD_SCAN_LIMIT: i64 = 256;
/// Every code point whose fold differs from itself, as `(fold, code point)`
/// sorted by fold. Folding is the identity outside 0..=0x10FFFF.
static FOLD_PREIMAGES: std::sync::OnceLock<Box<[(i32, i32)]>> = std::sync::OnceLock::new();
fn fold_preimages(fold: impl Fn(i32) -> i32, universe: core::ops::Range<i32>) -> Box<[(i32, i32)]> {
    let mut table: Vec<(i32, i32)> = universe
        .filter_map(|c| {
            let f = fold(c);
            (f != c).then_some((f, c))
        })
        .collect();
    table.sort_unstable();
    table.into_boxed_slice()
}
/// Whether some `c` in `low..=high` has `fold(c) == fold(current)`. Wide ranges
/// answer from the preimage table instead of folding every member.
fn range_contains_fold<'a>(
    fold: impl Fn(i32) -> i32,
    preimages: impl FnOnce() -> &'a [(i32, i32)],
    low: i32,
    high: i32,
    current: i32,
) -> bool {
    let target = fold(current);
    if i64::from(high) - i64::from(low) < RANGE_FOLD_SCAN_LIMIT {
        return (low..=high).any(|c| fold(c) == target);
    }
    // Members that fold to themselves can only be `target` itself.
    if (low..=high).contains(&target) && fold(target) == target {
        return true;
    }
    let table = preimages();
    let start = table.partition_point(|&(f, _)| f < target);
    table[start..]
        .iter()
        .take_while(|&&(f, _)| f == target)
        .any(|&(_, c)| (low..=high).contains(&c))
}
/// The `ignorecase` branch of a collection range (`[a-z]`, `[가-힣]`, ...).
unsafe fn range_contains_folded(h: &RegexHost, low: i32, high: i32, current: i32) -> bool {
    let fold = |c| unsafe { literal_fold(h, c) };
    range_contains_fold(
        fold,
        || FOLD_PREIMAGES.get_or_init(|| fold_preimages(fold, 0..0x11_0000)),
        low,
        high,
        current,
    )
}
#[inline]
unsafe fn complete_literal_tail(text: *const u8, len: usize) -> bool {
    // Equal bytes imply equal decoded characters unless the pattern ends
    // inside a sequence which continues in the input. Inspect at most six
    // bytes, including Neovim's legacy 5/6-byte encodings.
    unsafe {
        if len == 0 {
            return true;
        }
        let mut tail = 1;
        while tail < len && tail < 6 && *text.add(len - tail) & 0xc0 == 0x80 {
            tail += 1;
        }
        utf8::lead_length(*text.add(len - tail)) <= tail
    }
}
kernel!(find_match_text,(h,start:*mut i32,first:i32,text:*mut u8)->i32, {
    let r = h.rex();
    let mut col = *start;
    let first_len = char_bytes(first);
    let len = garray::string_len(text);
    let text_is_ascii = core::slice::from_raw_parts(text, len).is_ascii();
    let ascii = !(*r).ic && text_is_ascii;
    let ascii_ic = (*r).ic && text_is_ascii;
    let exact = !(*r).ic && (ascii || complete_literal_tail(text, len));
    loop {
        let mut first_bytes = first_len;
        if first_bytes > 1
            && utf8::byte_length((*r).line.offset(col as isize), usize::MAX) != first_bytes
        {
            first_bytes = char_bytes(h.fold(first))
        }
        let mut b = (*r).line.offset(col as isize + first_bytes as isize);
        let matched;
        if ascii {
            matched = compare_bytes(text, b, len) == 0;
            if matched {
                b = b.add(len)
            }
        } else if ascii_ic {
            let mut i = 0usize;
            let mut non_ascii = false;
            let mut same = true;
            while i < len {
                let bb = *b.add(i);
                if bb == 0 {
                    same = false;
                    break;
                }
                if bb >= 128 {
                    non_ascii = true;
                    break;
                }
                if !bb.eq_ignore_ascii_case(&*text.add(i)) {
                    same = false;
                    break;
                }
                i += 1;
            }
            if !non_ascii {
                matched = same;
                if matched {
                    b = b.add(len);
                }
            } else {
                let mut a = text;
                let mut u_same = true;
                while *a != 0 {
                    let (n, c) = utf8::decode_with_length(a);
                    let (m, d) = utf8::decode_with_length(b);
                    if c != d && literal_fold(h, c) != literal_fold(h, d) {
                        u_same = false;
                        break;
                    }
                    a = a.add(n);
                    b = b.add(m);
                }
                matched = u_same;
            }
        } else if exact && compare_bytes(text, b, len) == 0 {
            // Byte-identical complete sequences need no Unicode decoding.
            matched = true;
            b = b.add(len);
        } else {
            let mut a = text;
            let mut same = true;
            while *a != 0 {
                let (n, c) = utf8::decode_with_length(a);
                let (m, d) = utf8::decode_with_length(b);
                if c != d && (!(*r).ic || literal_fold(h, c) != literal_fold(h, d)) {
                    same = false;
                    break;
                }
                a = a.add(n);
                b = b.add(m);
            }
            matched = same;
        }
        if matched && (*b < 128 || !h.iscomposing(utf8::reovim_utf_ptr2char(b))) {
            cleanup_subexpr(h);
            if (*r).single.is_null() {
                *(*r).startpos = Pos {
                    line: (*r).line_number,
                    col,
                };
                *(*r).endpos = Pos {
                    line: (*r).line_number,
                    col: b.offset_from((*r).line) as i32,
                };
            } else {
                *(*r).startp = (*r).line.offset(col as isize);
                *(*r).endp = b;
            }
            *start = col;
            return 1;
        }
        col += first_len as i32;
        if skip_to_start(h, first, &mut col) == 0 {
            break;
        }
    }
    *start = col;
    0
});
static NFA_REGTRY_NO_FIRST_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

/// Dump NFA `nfa_regtry` call count (for patterns without a single `first` char)
/// if `RVI_NFA_PREFILTER_STATS_PATH` is set.
pub fn dump_nfa_prefilter_stats() {
    if let Ok(path) = std::env::var("RVI_NFA_PREFILTER_STATS_PATH")
        && !path.is_empty()
    {
        let count = NFA_REGTRY_NO_FIRST_COUNT.load(std::sync::atomic::Ordering::Relaxed);
        let _ = std::fs::write(&path, format!("{{\"regtry_calls\":{count}}}\n"));
    }
}

kernel!(nfa_regexec_both,(h,input:*mut u8,start:i32,time:*mut u64,timed_out:*mut i32)->i32, {
    let r = h.rex();
    let mut col = start;
    let (p, input) = if (*r).single.is_null() {
        let m = (*r).multi;
        (*r).startpos = (&raw mut (*m).start).cast::<Pos>();
        (*r).endpos = (&raw mut (*m).end).cast::<Pos>();
        ((*m).prog.cast::<NfaProg>(), line(h, 0))
    } else {
        let m = (*r).single;
        (*r).startp = (&raw mut (*m).start).cast::<*mut u8>();
        (*r).endp = (&raw mut (*m).end).cast::<*mut u8>();
        ((*m).prog.cast::<NfaProg>(), input)
    };
    if p.is_null() || input.is_null() {
        h.internal_message(c"E38: Null argument".as_ptr().cast());
        return 0;
    }
    if (*p).flags & 1 != 0 {
        (*r).ic = true
    } else if (*p).flags & 2 != 0 {
        (*r).ic = false
    }
    if (*p).flags & 8 != 0 {
        (*r).icombine = true
    }
    (*r).line = input;
    (*r).line_number = 0;
    (*r).zend = (*p).zend;
    (*r).backref = (*p).backref;
    (*r).groups = (*p).groups;
    (*r).listid = 1;
    (*r).alt_listid = 2;
    if (*p).anchored != 0 && col > 0 {
        return 0;
    }
    (*r).clear = 1;
    (*r).zgroups = i32::from((*p).zgroups == 1);
    (*r).clear_z = (*r).zgroups;
    if (*p).first != 0 {
        if skip_to_start(h, (*p).first, &mut col) == 0 {
            return 0;
        }
        if !(*p).text.is_null() && *(*p).text != 0 && !(*r).icombine {
            let result = find_match_text(h, &mut col, (*p).first, (*p).text);
            if (*r).single.is_null() {
                (*(*r).multi).col = col
            } else {
                (*(*r).single).col = col
            }
            return result;
        }
    } else if !(*r).icombine && (*p).anchored == 0 && (*p).first_bytes.is_enabled((*r).ic) {
        let total_len = if (*r).single.is_null() {
            line_len(h, (*r).line_number) as usize
        } else {
            garray::string_len((*r).line)
        };
        if col < 0 || (col as usize) >= total_len {
            return 0;
        }
        let slice = core::slice::from_raw_parts(
            (*r).line.offset(col as isize),
            total_len - col as usize,
        );
        match (*p).first_bytes.find_in_slice(slice, (*r).ic) {
            Some(off) => col += off as i32,
            None => return 0,
        }
    }
    if (*r).maxcol > 0 && col >= (*r).maxcol {
        return 0;
    }
    *h.nstate() = 0;
    let states = (&raw mut (*p).state).cast::<State>();
    for i in 0..(*p).states {
        let s = states.offset(i as isize);
        (*s).id = i;
        (*s).last = [0, 0];
    }
    if (*p).first == 0 {
        NFA_REGTRY_NO_FIRST_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    let result = nfa::nfa_regtry(h, p, col, time, timed_out);
    if result > 0 {
        if (*r).single.is_null() {
            let m = (*r).multi;
            let a = (*m).start[0];
            let b = (*m).end[0];
            if b.line < a.line || (b.line == a.line && b.col < a.col) {
                (*m).end[0] = a
            }
        } else {
            let m = (*r).single;
            if (*m).end[0] < (*m).start[0] {
                (*m).end[0] = (*m).start[0]
            }
            (*m).col = col
        }
    }
    result
});
kernel!(nfa_regexec_nl,(h,m:*mut Match,input:*mut u8,col:i32,linebreak:bool)->i32, {
    let r = h.rex();
    (*r).single = m;
    (*r).multi = ptr::null_mut();
    (*r).maxline = 0;
    (*r).linebreak = linebreak;
    (*r).buf = *h.current_buf();
    (*r).win = ptr::null_mut();
    (*r).ic = (*m).ic;
    (*r).icombine = false;
    (*r).nobreak = (*(*m).prog).re_flags & 16 != 0;
    (*r).maxcol = 0;
    nfa_regexec_both(h, input, col, ptr::null_mut(), ptr::null_mut())
});
/// # Safety
/// The C bridge preserves the original multi-line execution contract.
pub unsafe extern "C" fn reovim_nfa_multi_bridge(
    m: *mut MultiMatch,
    win: *mut c_void,
    buf: *mut c_void,
    n: i32,
    col: i32,
    time: *mut u64,
    timed: *mut i32,
    host: *const RegexHost,
) -> i32 {
    unsafe {
        init_regexec_multi(&*host, m, win, buf, n);
        nfa_regexec_both(&*host, ptr::null_mut(), col, time, timed)
    }
}

/// # Safety
/// Follows the original C regex controller contract.
pub unsafe extern "C" fn reovim_skip_to_start(
    c: i32,
    colp: *mut i32,
    host: *const RegexHost,
) -> i32 {
    unsafe { skip_to_start(&*host, c, colp) }
}
/// # Safety
/// Follows the original C regex controller contract.
pub unsafe extern "C" fn reovim_find_match_text(
    startcol: *mut i32,
    regstart: i32,
    match_text: *mut u8,
    host: *const RegexHost,
) -> i32 {
    unsafe { find_match_text(&*host, startcol, regstart, match_text) }
}
/// # Safety
/// Follows the original C regex controller contract.
pub unsafe extern "C" fn reovim_nfa_regexec_both(
    line: *mut u8,
    startcol: i32,
    tm: *mut u64,
    timed_out: *mut i32,
    host: *const RegexHost,
) -> i32 {
    unsafe { nfa_regexec_both(&*host, line, startcol, tm, timed_out) }
}
/// # Safety
/// Follows the original C regex controller contract.
pub unsafe extern "C" fn reovim_nfa_regexec_nl(
    rmp: *mut Match,
    line: *mut u8,
    col: i32,
    line_lbr: bool,
    host: *const RegexHost,
) -> i32 {
    unsafe { nfa_regexec_nl(&*host, rmp, line, col, line_lbr) }
}
#[inline]
unsafe fn peekchr(h: &RegexHost) -> i32 {
    unsafe { peekchr_inner(h, false) }
}
unsafe fn peekchr_inner(h: &RegexHost, after_slash: bool) -> i32 {
    unsafe {
        if *h.curchr() != -1 {
            return *h.curchr();
        }
        let p = *h.regparse();
        let mut c = i32::from(*p);
        *h.curchr() = c;
        let magic = *h.reg_magic();
        match *p {
            b'.' | b'[' | b'~' => {
                if magic >= 3 {
                    c -= 256;
                }
            }
            b'(' | b')' | b'{' | b'%' | b'+' | b'=' | b'?' | b'@' | b'!' | b'&' | b'|' | b'<'
            | b'>' | b'#' | b'"' | b'\'' | b',' | b'-' | b':' | b';' | b'`' | b'/' => {
                if magic == 4 {
                    c -= 256;
                }
            }
            b'*' => {
                if magic >= 3
                    && *h.at_start() == 0
                    && !(*h.prev_at_start() != 0 && *h.prevchr() == i32::from(b'^') - 256)
                    && (after_slash || !matches!(*h.prevchr(), -216 | -218 | -132))
                {
                    c -= 256;
                }
            }
            b'^' => {
                if magic >= 2
                    && (*h.at_start() != 0
                        || magic == 4
                        || matches!(*h.prevchr(), -216 | -132 | -218 | -146)
                        || no_Magic(h, *h.prevchr()) == 40 && *h.prevprevchr() == 37 - 256)
                {
                    c -= 256;
                    *h.at_start() = 1;
                    *h.prev_at_start() = 0;
                }
            }
            b'$' => {
                if magic >= 2 {
                    let mut next = p.add(1);
                    let mut all = magic == 4;
                    while *next == b'\\'
                        && matches!(*next.add(1), b'c' | b'C' | b'm' | b'M' | b'v' | b'V' | b'Z')
                    {
                        match *next.add(1) {
                            b'v' => all = true,
                            b'm' | b'M' | b'V' => all = false,
                            _ => {}
                        }
                        next = next.add(2);
                    }
                    if *next == 0
                        || *next == b'\\' && matches!(*next.add(1), b'|' | b'&' | b')' | b'n')
                        || all && matches!(*next, b'|' | b'&' | b')')
                        || magic == 4
                    {
                        c -= 256;
                    }
                }
            }
            b'\\' => {
                let following = *p.add(1);
                if following == 0 {
                    c = 92;
                } else if following <= b'~' && *h.meta_flags().add(following as usize) != 0 {
                    *h.curchr() = -1;
                    *h.prev_at_start() = *h.at_start();
                    *h.at_start() = 0;
                    *h.regparse() = p.add(1);
                    c = toggle_Magic(h, peekchr_inner(h, true));
                    *h.regparse() = p;
                } else if b"nrtebdoxuU".contains(&following) {
                    c = backslash_trans(h, i32::from(following));
                } else if magic == 1 && matches!(following, b'$' | b'^') {
                    c = toggle_Magic(h, i32::from(following));
                } else {
                    c = if following < 128 {
                        i32::from(following)
                    } else {
                        utf8::reovim_utf_ptr2char(p.add(1))
                    };
                }
            }
            _ => {
                if c >= 128 {
                    c = utf8::reovim_utf_ptr2char(p);
                }
            }
        }
        *h.curchr() = c;
        c
    }
}
/// # Safety
/// Host parser fields and the terminated expression satisfy the pinned editor contract.
pub unsafe extern "C" fn reovim_peekchr(host: *const RegexHost) -> i32 {
    unsafe { peekchr(&*host) }
}
unsafe fn reg_match_visual(h: &RegexHost) -> bool {
    unsafe {
        type Position = crate::value::mbyte::Position;
        let rex = h.rex();
        if (*rex).buf != *h.current_buf() || (*h.visual_pos()).line == 0 || !(*rex).single.is_null()
        {
            return false;
        }
        let win = if (*rex).win.is_null() {
            *h.current_win()
        } else {
            (*rex).win
        };
        let mut top: Position;
        let mut bottom: Position;
        let mode;
        let want;
        if *h.visual_active() {
            top = *h.visual_pos();
            bottom = ptr::read(win.cast::<u8>().add(h.window_cursor()).cast::<Position>());
            mode = *h.visual_mode();
            want = ptr::read(win.cast::<u8>().add(h.window_curswant()).cast::<i32>());
        } else {
            let b = (*h.current_buf()).cast::<u8>();
            top = ptr::read(b.add(h.buffer_visual_start()).cast::<Position>());
            bottom = ptr::read(b.add(h.buffer_visual_end()).cast::<Position>());
            mode = ptr::read(b.add(h.buffer_visual_mode()).cast::<i32>());
            want = ptr::read(b.add(h.buffer_visual_want()).cast::<i32>());
        }
        if (top.line, top.col) >= (bottom.line, bottom.col) {
            core::mem::swap(&mut top, &mut bottom);
        }
        if !*h.visual_active() {
            let lines = ptr::read(
                (*h.current_buf())
                    .cast::<u8>()
                    .add(h.buffer_line_count())
                    .cast::<i32>(),
            );
            bottom.line = bottom.line.min(lines);
        }
        let line = (*rex).line_number + (*rex).first;
        if line < top.line || line > bottom.line {
            return false;
        }
        let col = (*rex).input.offset_from((*rex).line) as i32;
        if mode == 118 {
            if line == top.line && col < top.col
                || line == bottom.line && col >= bottom.col + i32::from(**h.selection() != b'e')
            {
                return false;
            }
        } else if mode == 22 {
            let mut start = 0;
            let mut end = 0;
            let mut start2 = 0;
            let mut end2 = 0;
            crate::upcalls_l5_cursor::reovim_upcall_l5c_getvvcol(
                win,
                &mut top,
                &mut start,
                ptr::null_mut(),
                &mut end,
            );
            crate::upcalls_l5_cursor::reovim_upcall_l5c_getvvcol(
                win,
                &mut bottom,
                &mut start2,
                ptr::null_mut(),
                &mut end2,
            );
            start = start.min(start2);
            end = end.max(end2);
            if top.col == i32::MAX || bottom.col == i32::MAX || want == i32::MAX {
                end = i32::MAX;
            }
            (*rex).line = h.get_line((*rex).buf, (*rex).line_number + (*rex).first);
            (*rex).input = (*rex).line.add(col as usize);
            let width = reovim_regex_virtual_width(
                win,
                (*rex).first + (*rex).line_number,
                (*rex).line,
                col,
            );
            if width < start || width > end - i32::from(**h.selection() == b'e') {
                return false;
            }
        }
        true
    }
}
/// # Safety
/// Regex state, window offsets and visual positions satisfy the pinned editor contract.
pub unsafe extern "C" fn reovim_reg_match_visual(host: *const RegexHost) -> bool {
    unsafe { reg_match_visual(&*host) }
}
unsafe fn report_re_switch(h: &RegexHost, pattern: *const u8) {
    unsafe {
        if *h.verbose() > 0 {
            h.switch_message(pattern);
        }
    }
}
unsafe fn vim_regcomp(h: &RegexHost, expr_arg: *const u8, flags: i32) -> *mut Prog {
    unsafe {
        let mut expr = expr_arg;
        let opt_engine = *option_engine_ptr(h) as i32;
        let extmatch = *h.extmatch_flags();
        let can_cache = !expr_arg.is_null() && extmatch == 0;
        let mut pat_bytes: &[u8] = &[];
        let mut cpo_lit = false;
        if can_cache {
            let pat_len = garray::string_len(expr_arg);
            pat_bytes = core::slice::from_raw_parts(expr_arg, pat_len);
            let cpo: *mut u8 = *(&raw const globals_retired::p_cpo).cast::<*mut u8>();
            cpo_lit = !cpo.is_null() && !strchr(cpo, i32::from(b'l')).is_null();
            if let Some((cached_prog, had_eol)) =
                cache::lookup(pat_bytes, flags, opt_engine, cpo_lit)
            {
                *h.had_eol() = had_eol;
                return cached_prog;
            }
        }
        *h.compiler_engine() = opt_engine;
        if compare_bytes(expr, c"\\%#=".as_ptr().cast(), 4) == 0 {
            let engine = i32::from(*expr.add(4)) - 48;
            if (0..=2).contains(&engine) {
                *h.compiler_engine() = engine;
                expr = expr.add(5);
            } else {
                h.message(c"E864: \\%#= can only be followed by 0, 1, or 2. The automatic engine will be used ".as_ptr().cast());
                *h.compiler_engine() = 0;
            }
        }
        (*h.rex()).buf = *h.current_buf();
        let errors = *h.called_emsg();
        REGCOMP_COUNT.fetch_add(1, Ordering::Relaxed);
        let mut prog = if *h.compiler_engine() != 1 {
            nfa::nfa_regcomp(
                h,
                expr.cast_mut(),
                flags + if *h.compiler_engine() == 0 { 8 } else { 0 },
            )
        } else {
            bt::bt_regcomp(h, expr.cast_mut(), flags)
        };
        if prog.is_null() && *h.compiler_engine() == 0 && *h.called_emsg() == errors {
            *h.compiler_engine() = 1;
            report_re_switch(h, expr);
            prog = bt::bt_regcomp(h, expr.cast_mut(), flags);
        }
        if !prog.is_null() {
            (*prog).engine_number = *h.compiler_engine() as u32;
            (*prog).re_flags = flags as u32;
            if can_cache && *h.re_has_z() == 0 && !*h.uses_prev_sub() {
                cache::insert(pat_bytes, flags, opt_engine, cpo_lit, prog, *h.had_eol());
            }
        }
        prog
    }
}
unsafe fn vim_regexec_string(
    h: &RegexHost,
    m: *mut Match,
    line: *const u8,
    col: i32,
    nl: bool,
) -> bool {
    unsafe {
        if (*(*m).prog).in_use {
            h.recursive_error();
            return false;
        }
        (*(*m).prog).in_use = true;
        let busy = *h.rex_in_use();
        let mut saved = core::mem::MaybeUninit::<Rex>::uninit();
        if busy {
            ptr::copy_nonoverlapping(h.rex(), saved.as_mut_ptr(), 1);
        }
        *h.rex_in_use() = true;
        (*h.rex()).startp = ptr::null_mut();
        (*h.rex()).endp = ptr::null_mut();
        (*h.rex()).startpos = ptr::null_mut();
        (*h.rex()).endpos = ptr::null_mut();
        let mut result = reovim_regex_exec_string(m, line, col, nl);
        (*(*m).prog).in_use = false;
        if (*(*m).prog).engine_number == 0 && result == -1 {
            let opt_engine = option_engine_ptr(h);
            let option = *opt_engine as i32;
            let flags = (*(*m).prog).re_flags as i32;
            let pattern = (*(*m).prog.cast::<NfaProg>()).pattern;
            let pattern = duplicate(h, pattern, garray::string_len(pattern));
            *opt_engine = 1;
            entry_vim_regfree((*m).prog);
            report_re_switch(h, pattern);
            (*m).prog = vim_regcomp(h, pattern, flags);
            if !(*m).prog.is_null() {
                (*(*m).prog).in_use = true;
                result = reovim_regex_exec_string(m, line, col, nl);
                (*(*m).prog).in_use = false;
            }
            h.free(pattern.cast());
            *opt_engine = i64::from(option);
        }
        *h.rex_in_use() = busy;
        if busy {
            ptr::copy_nonoverlapping(saved.as_ptr(), h.rex(), 1);
        }
        result > 0
    }
}
#[inline]
#[allow(clippy::too_many_arguments)]
unsafe fn execute_multi(
    h: &RegexHost,
    m: *mut MultiMatch,
    win: *mut c_void,
    buf: *mut c_void,
    line_number: i32,
    col: i32,
    time: *mut u64,
    timeout: *mut i32,
) -> i32 {
    unsafe {
        let engine = (*(*m).prog).engine;
        if engine.cast_const() == h.nfa_engine() {
            init_regexec_multi(h, m, win, buf, line_number);
            nfa_regexec_both(h, ptr::null_mut(), col, time, timeout)
        } else if engine == h.bt_engine() {
            init_regexec_multi(h, m, win, buf, line_number);
            bt::bt_regexec_both(h, ptr::null_mut(), col, time, timeout)
        } else {
            reovim_regex_exec_multi(m, win, buf, line_number, col, time, timeout)
        }
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn vim_regexec_multi(
    h: &RegexHost,
    m: *mut MultiMatch,
    win: *mut c_void,
    buf: *mut c_void,
    line: i32,
    col: i32,
    time: *mut u64,
    timeout: *mut i32,
) -> i32 {
    unsafe {
        if (*(*m).prog).in_use {
            h.recursive_error();
            return 0;
        }
        (*(*m).prog).in_use = true;
        let busy = *h.rex_in_use();
        let mut saved = core::mem::MaybeUninit::<Rex>::uninit();
        if busy {
            ptr::copy_nonoverlapping(h.rex(), saved.as_mut_ptr(), 1);
        }
        *h.rex_in_use() = true;
        let mut result = execute_multi(h, m, win, buf, line, col, time, timeout);
        (*(*m).prog).in_use = false;
        if (*(*m).prog).engine_number == 0 && result == -1 {
            let opt_engine = option_engine_ptr(h);
            let option = *opt_engine as i32;
            let flags = (*(*m).prog).re_flags as i32;
            let previous = (*m).prog;
            let pattern = (*previous.cast::<NfaProg>()).pattern;
            let pattern = duplicate(h, pattern, garray::string_len(pattern));
            *opt_engine = 1;
            report_re_switch(h, pattern);
            *h.extmatch_flags() = 3;
            (*m).prog = vim_regcomp(h, pattern, flags);
            *h.extmatch_flags() = 0;
            if (*m).prog.is_null() {
                (*m).prog = previous;
            } else {
                entry_vim_regfree(previous);
                (*(*m).prog).in_use = true;
                result = execute_multi(h, m, win, buf, line, col, time, timeout);
                (*(*m).prog).in_use = false;
            }
            h.free(pattern.cast());
            *opt_engine = i64::from(option);
        }
        *h.rex_in_use() = busy;
        if busy {
            ptr::copy_nonoverlapping(saved.as_ptr(), h.rex(), 1);
        }
        result.max(0)
    }
}
/// # Safety
/// Compiler expression and shared host state follow the pinned editor contract.
pub unsafe extern "C" fn reovim_vim_regcomp(
    expr: *const u8,
    flags: i32,
    host: *const RegexHost,
) -> *mut Prog {
    unsafe { vim_regcomp(&*host, expr, flags) }
}
/// # Safety
/// Pattern and verbosity services are valid borrowed editor state.
pub unsafe extern "C" fn reovim_report_re_switch(pattern: *const u8, host: *const RegexHost) {
    unsafe {
        report_re_switch(&*host, pattern);
    }
}
/// # Safety
/// Match, terminated input and host state follow the pinned editor contract.
pub unsafe extern "C" fn reovim_vim_regexec_string(
    m: *mut Match,
    line: *const u8,
    col: i32,
    nl: bool,
    host: *const RegexHost,
) -> bool {
    unsafe { vim_regexec_string(&*host, m, line, col, nl) }
}
/// # Safety
/// Match, buffer, window and optional timeout state follow the pinned editor contract.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_vim_regexec_multi(
    m: *mut MultiMatch,
    win: *mut c_void,
    buf: *mut c_void,
    line: i32,
    col: i32,
    time: *mut u64,
    timeout: *mut i32,
    host: *const RegexHost,
) -> i32 {
    unsafe { vim_regexec_multi(&*host, m, win, buf, line, col, time, timeout) }
}
unsafe fn submatch_line(h: &RegexHost, n: i32) -> *mut u8 {
    unsafe {
        let mut p = ptr::null_mut();
        reg_getline_common(h, n, 5, &mut p, ptr::null_mut());
        p
    }
}
unsafe fn submatch_length(h: &RegexHost, n: i32) -> i32 {
    unsafe {
        let mut len = 0;
        reg_getline_common(h, n, 6, ptr::null_mut(), &mut len);
        len
    }
}
unsafe fn reg_submatch(h: &RegexHost, no: i32) -> *mut u8 {
    unsafe {
        if !*h.can_submatch() || no < 0 {
            return ptr::null_mut();
        }
        let n = no as usize;
        let rsm = h.rsm();
        if !(*rsm).single.is_null() {
            let m = (*rsm).single;
            let start = (*m).start[n];
            let end = (*m).end[n];
            return if start.is_null() || end.is_null() {
                ptr::null_mut()
            } else {
                duplicate(h, start, end.offset_from(start) as usize)
            };
        }
        let mut output: *mut u8 = ptr::null_mut();
        for round in 0..2 {
            let m = (*rsm).multi;
            let start = (*m).start[n];
            let end = (*m).end[n];
            if start.line < 0 || end.line < 0 {
                return ptr::null_mut();
            }
            let s = submatch_line(h, start.line);
            if s.is_null() {
                break;
            }
            let s = s.add(start.col as usize);
            let mut len;
            if start.line == end.line {
                len = (end.col - start.col) as usize;
                if round == 1 {
                    ptr::copy_nonoverlapping(s, output, len);
                    *output.add(len) = 0;
                }
                len += 1;
            } else {
                len = (submatch_length(h, start.line) - start.col) as usize;
                if round == 1 {
                    ptr::copy_nonoverlapping(s, output, garray::string_len(s) + 1);
                    *output.add(len) = b'\n';
                }
                len += 1;
                let mut line = start.line + 1;
                while line < end.line {
                    let s = submatch_line(h, line);
                    if round == 1 {
                        ptr::copy_nonoverlapping(s, output.add(len), garray::string_len(s) + 1);
                    }
                    len += submatch_length(h, line) as usize;
                    if round == 1 {
                        *output.add(len) = b'\n';
                    }
                    len += 1;
                    line += 1;
                }
                if round == 1 {
                    // strncpy pads the last capture slice after an embedded NUL.
                    let s = submatch_line(h, line);
                    let width = end.col as usize;
                    crate::text::reovim_text_stpncpy(output.add(len), s, width);
                }
                len += end.col as usize;
                if round == 1 {
                    *output.add(len) = 0;
                }
                len += 1;
            }
            if output.is_null() {
                output = h.alloc(len).cast();
            }
        }
        output
    }
}
unsafe fn reg_submatch_list(h: &RegexHost, no: i32) -> *mut crate::value::List {
    unsafe {
        if !*h.can_submatch() || no < 0 {
            return ptr::null_mut();
        }
        let n = no as usize;
        let rsm = h.rsm();
        let list;
        if (*rsm).single.is_null() {
            let m = (*rsm).multi;
            let start = (*m).start[n];
            let end = (*m).end[n];
            if start.line < 0 || end.line < 0 {
                return ptr::null_mut();
            }
            list = crate::value::reovim_tv_list_alloc(
                h.values(),
                (end.line - start.line + 1) as isize,
            );
            let s = submatch_line(h, start.line).add(start.col as usize);
            if start.line == end.line {
                crate::value::reovim_tv_list_append_string(
                    h.values(),
                    list,
                    s,
                    (end.col - start.col) as isize,
                );
            } else {
                crate::value::reovim_tv_list_append_string(h.values(), list, s, -1);
                for line in start.line + 1..end.line {
                    crate::value::reovim_tv_list_append_string(
                        h.values(),
                        list,
                        submatch_line(h, line),
                        -1,
                    );
                }
                crate::value::reovim_tv_list_append_string(
                    h.values(),
                    list,
                    submatch_line(h, end.line),
                    end.col as isize,
                );
            }
        } else {
            let m = (*rsm).single;
            let start = (*m).start[n];
            let end = (*m).end[n];
            if start.is_null() || end.is_null() {
                return ptr::null_mut();
            }
            list = crate::value::reovim_tv_list_alloc(h.values(), 1);
            crate::value::reovim_tv_list_append_string(
                h.values(),
                list,
                start,
                end.offset_from(start),
            );
        }
        if !list.is_null() {
            (*list).refs += 1;
        }
        list
    }
}
/// # Safety
/// Submatch index and active replacement state satisfy the pinned editor contract.
pub unsafe extern "C" fn reovim_reg_submatch(no: i32, host: *const RegexHost) -> *mut u8 {
    unsafe { reg_submatch(&*host, no) }
}
/// # Safety
/// Submatch index and list allocation state satisfy the pinned editor contract.
pub unsafe extern "C" fn reovim_reg_submatch_list(
    no: i32,
    host: *const RegexHost,
) -> *mut crate::value::List {
    unsafe { reg_submatch_list(&*host, no) }
}
unsafe fn regtilde(h: &RegexHost, source: *mut u8, magic: i32, preview: bool) -> *mut u8 {
    unsafe {
        let tilde: &[u8] = if magic != 0 { b"~" } else { b"\\~" };
        let mut newsub = source;
        let mut length = 0usize;
        let mut p = newsub;
        while *p != 0 {
            if compare_bytes(p, tilde.as_ptr(), tilde.len()) == 0 {
                let prefix = p.offset_from(newsub) as usize;
                let postfix = p.add(tilde.len());
                if length == 0 {
                    length = garray::string_len(newsub);
                }
                length -= tilde.len();
                let postfix_len = length - prefix;
                let new_len = prefix + *h.previous_sub_len() + postfix_len;
                if new_len > 0 && !(*h.previous_sub()).is_null() {
                    if new_len > i32::MAX as usize {
                        h.sub_too_long();
                        if newsub != source {
                            h.free(newsub.cast());
                        }
                        return source;
                    }
                    let replacement = h.alloc(new_len + 1).cast::<u8>();
                    ptr::copy_nonoverlapping(newsub, replacement, prefix);
                    ptr::copy_nonoverlapping(
                        *h.previous_sub(),
                        replacement.add(prefix),
                        *h.previous_sub_len(),
                    );
                    ptr::copy_nonoverlapping(
                        postfix,
                        replacement.add(prefix + *h.previous_sub_len()),
                        garray::string_len(postfix) + 1,
                    );
                    if newsub != source {
                        h.free(newsub.cast());
                    }
                    newsub = replacement;
                    length = new_len;
                    p = newsub.add(prefix + *h.previous_sub_len());
                } else {
                    ptr::copy(postfix, p, postfix_len + 1);
                }
            } else {
                if *p == b'\\' && *p.add(1) != 0 {
                    p = p.add(1);
                }
                p = p.add(cluster(h, p));
            }
        }
        if !preview {
            length = p.offset_from(newsub) as usize;
            h.free((*h.previous_sub()).cast());
            *h.previous_sub() = if length == 0 {
                ptr::null_mut()
            } else {
                duplicate(h, newsub, length)
            };
            *h.previous_sub_len() = length;
        }
        newsub
    }
}
/// # Safety
/// Writable source and previous replacement ownership follow the pinned editor contract.
pub unsafe extern "C" fn reovim_regtilde(
    source: *mut u8,
    magic: i32,
    preview: bool,
    host: *const RegexHost,
) -> *mut u8 {
    unsafe { regtilde(&*host, source, magic, preview) }
}

unsafe fn reg_equi_class(h: &RegexHost, c: i32) {
    unsafe {
        if let Some(chars) = equivalence::members(c, false) {
            for &code in chars {
                regmbc(h, code);
            }
        } else {
            regmbc(h, c);
        }
    }
}
/// # Safety
/// Bytecode emission state satisfies the pinned compiler contract.
pub unsafe extern "C" fn reovim_reg_equi_class(c: i32, host: *const RegexHost) {
    unsafe {
        reg_equi_class(&*host, c);
    }
}

#[cfg(test)]
mod literal_boundary_tests {
    use super::*;

    #[test]
    fn byte_fast_path_never_accepts_a_truncated_character() {
        let mut seed = 0x6e656f76696du64;
        for _ in 0..100_000 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let len = (seed as usize % 6) + 1;
            let mut pattern = [0u8; 7];
            let mut input = [0u8; 14];
            for i in 0..len {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                pattern[i] = ((seed >> 32) as u8).max(1);
                input[i] = pattern[i];
            }
            for byte in &mut input[len..len + 6] {
                *byte = 0x80;
            }
            // SAFETY: both arrays end in NUL and remain readable through each sequence.
            unsafe {
                if complete_literal_tail(pattern.as_ptr(), len) {
                    let (mut a, mut b) = (pattern.as_ptr(), input.as_ptr());
                    while *a != 0 {
                        let (n, c) = utf8::decode_with_length(a);
                        let (m, d) = utf8::decode_with_length(b);
                        assert_eq!(c, d, "pattern={pattern:x?}");
                        a = a.add(n);
                        b = b.add(m);
                    }
                }
            }
        }
        for prefix in [
            b"\xe2".as_slice(),
            b"\xe2\x82",
            b"\xf0\x90\x80",
            b"\xfc\x80\x80\x80\x80",
        ] {
            // SAFETY: the helper reads only the supplied prefix, bounded by its length.
            assert!(!unsafe { complete_literal_tail(prefix.as_ptr(), prefix.len()) });
        }
    }
}

#[cfg(test)]
mod range_fold_tests {
    use super::{RANGE_FOLD_SCAN_LIMIT, fold_preimages, range_contains_fold};

    /// Synthetic fold with ASCII lowering, many-to-one targets, a fold chain
    /// (not idempotent) and a target that lies outside its preimages' block.
    fn fold(c: i32) -> i32 {
        match c {
            65..=90 => c + 32,
            0x17f => 's' as i32,
            0x212a => 'k' as i32,
            0x400..=0x40f => c + 0x50,
            0x1000 => 0x1001,
            0x1001 => 0x1002,
            0x2000..=0x20ff if c % 3 == 0 => c + 1,
            0x3000..=0x30ff => 0x5555,
            _ => c,
        }
    }

    #[test]
    fn wide_range_fold_matches_member_scan() {
        let table = fold_preimages(fold, 0..0x6000);
        let wide = RANGE_FOLD_SCAN_LIMIT as i32;
        let ranges = [
            (0x41, 0x41 + wide - 1), // scan path
            (0x41, 0x41 + wide),     // first table path width
            (0x100, 0x2200),
            (0x0, 0x5fff),
            (0x1001, 0x1001 + wide),
            (0x1002, 0x1002 + wide),
            (0x3080, 0x3080 + wide),
            (0x5000, 0x5600),
            (0x5556, 0x5556 + wide),
            (10, 5),
        ];
        for &(low, high) in &ranges {
            // The member scan's answer for every input: folds reachable from the range.
            let folds: std::collections::HashSet<i32> = (low..=high).map(fold).collect();
            for c in 0..0x6000 {
                let expected = folds.contains(&fold(c));
                let actual = range_contains_fold(fold, || &table, low, high, c);
                assert_eq!(actual, expected, "range {low:#x}-{high:#x} char {c:#x}");
            }
        }
    }
}

#[cfg(test)]
mod breakcheck_tests {
    #[test]
    fn shared_poll_counter_retains_fast_threshold_and_reset() {
        for initial in [0, 999, 9_998, 9_999, 10_000, 99_999] {
            let mut count = initial;
            let mut polls = 0;
            for _ in 0..20_000 {
                polls += usize::from(super::advance_breakcheck(&mut count));
            }
            assert_eq!(polls, 2);
            assert_eq!(count, if initial < 10_000 { initial } else { 9_999 });
        }
    }
}

#[inline]
pub(crate) unsafe fn option_engine_ptr(h: &RegexHost) -> *mut i64 {
    unsafe {
        if !h.option_engine().is_null() {
            return h.option_engine();
        }
        static mut CACHED: *mut i64 = ptr::null_mut();
        if CACHED.is_null() {
            let idx = crate::options::lookup::reovim_find_option(c"regexpengine".as_ptr().cast());
            let opt = crate::options::retired::get_option(idx);
            CACHED = *opt
                .cast::<u8>()
                .add(crate::options::OPTION_VAR)
                .cast::<*mut i64>();
        }
        CACHED
    }
}

#[inline]
pub(crate) unsafe fn maxmem_value(h: &RegexHost) -> i64 {
    unsafe {
        if !h.maxmem().is_null() {
            return *h.maxmem();
        }
        static mut CACHED: *const i64 = ptr::null();
        if CACHED.is_null() {
            let idx = crate::options::lookup::reovim_find_option(c"maxmempattern".as_ptr().cast());
            let opt = crate::options::retired::get_option(idx);
            CACHED = *opt
                .cast::<u8>()
                .add(crate::options::OPTION_VAR)
                .cast::<*const i64>();
        }
        *CACHED
    }
}

#[repr(C)]
struct RegEngine {
    regcomp: unsafe extern "C" fn(*mut u8, i32) -> *mut Prog,
    regfree: unsafe extern "C" fn(*mut Prog),
    regexec_nl: unsafe extern "C" fn(*mut Match, *mut u8, i32, bool) -> i32,
    regexec_multi: unsafe extern "C" fn(
        *mut MultiMatch,
        *mut c_void,
        *mut c_void,
        i32,
        i32,
        *mut u64,
        *mut i32,
    ) -> i32,
}

unsafe extern "C" fn bt_regcomp_entry(expr: *mut u8, re_flags: i32) -> *mut Prog {
    unsafe { bt::bt_regcomp(&reovim_regex_host, expr, re_flags) }
}
unsafe extern "C" fn bt_regfree_entry(prog: *mut Prog) {
    unsafe { boundaries::reovim_regex_bt_free(prog, &reovim_regex_boundary_host) }
}
unsafe extern "C" fn bt_regexec_nl_entry(
    rmp: *mut Match,
    line: *mut u8,
    col: i32,
    line_lbr: bool,
) -> i32 {
    unsafe {
        boundaries::reovim_regex_bt_string(rmp, line, col, line_lbr, &reovim_regex_boundary_host)
    }
}
#[allow(clippy::too_many_arguments)]
unsafe extern "C" fn bt_regexec_multi_entry(
    rmp: *mut MultiMatch,
    win: *mut c_void,
    buf: *mut c_void,
    lnum: i32,
    col: i32,
    tm: *mut u64,
    timed_out: *mut i32,
) -> i32 {
    unsafe {
        boundaries::reovim_regex_bt_multi(
            rmp,
            win,
            buf,
            lnum,
            col,
            tm,
            timed_out,
            &reovim_regex_boundary_host,
        )
    }
}
unsafe extern "C" fn nfa_regcomp_entry(expr: *mut u8, re_flags: i32) -> *mut Prog {
    unsafe { nfa::nfa_regcomp(&reovim_regex_host, expr, re_flags) }
}
unsafe extern "C" fn nfa_regfree_entry(prog: *mut Prog) {
    unsafe { reovim_nfa_regfree(prog, &reovim_regex_host) }
}
unsafe extern "C" fn nfa_regexec_nl_entry(
    rmp: *mut Match,
    line: *mut u8,
    col: i32,
    line_lbr: bool,
) -> i32 {
    unsafe { reovim_nfa_regexec_nl(rmp, line, col, line_lbr, &reovim_regex_host) }
}
#[allow(clippy::too_many_arguments)]
unsafe extern "C" fn nfa_regexec_multi_entry(
    rmp: *mut MultiMatch,
    win: *mut c_void,
    buf: *mut c_void,
    lnum: i32,
    col: i32,
    tm: *mut u64,
    timed_out: *mut i32,
) -> i32 {
    unsafe { reovim_nfa_multi_bridge(rmp, win, buf, lnum, col, tm, timed_out, &reovim_regex_host) }
}

static mut BT_REGENGINE: RegEngine = RegEngine {
    regcomp: bt_regcomp_entry,
    regfree: bt_regfree_entry,
    regexec_nl: bt_regexec_nl_entry,
    regexec_multi: bt_regexec_multi_entry,
};
static NFA_REGENGINE: RegEngine = RegEngine {
    regcomp: nfa_regcomp_entry,
    regfree: nfa_regfree_entry,
    regexec_nl: nfa_regexec_nl_entry,
    regexec_multi: nfa_regexec_multi_entry,
};

// File-scope state of the retired regexp.c.
static mut PREVCHR_LEN: i32 = 0;
static mut CURCHR: i32 = 0;
static mut PREVCHR: i32 = 0;
static mut PREVPREVCHR: i32 = 0;
static mut NEXTCHR: i32 = 0;
static mut AT_START: i32 = 0;
static mut PREV_AT_START: i32 = 0;
static mut REGNPAR: i32 = 0;
static mut REGNZPAR: i32 = 0;
static mut RE_HAS_Z: i32 = 0;
static mut USES_PREV_SUB: bool = false;
static mut HAD_EOL: i32 = 0;
static mut REG_MAGIC: i32 = 0;
static mut REG_STRING: i32 = 0;
static mut REG_STRICT: i32 = 0;
static mut NUM_COMPLEX_BRACES: i32 = 0;
static mut REG_TOOLONG: i32 = 0;
static mut NSTATE: i32 = 0;
static mut ISTATE: i32 = 0;
static mut NFA_LL_INDEX: i32 = 0;
static mut WANTS_NFA: bool = false;
static mut REG_CPO_LIT: i32 = 0;
static mut RC_DID_EMSG: bool = false;
static mut REGPARSE: *mut u8 = ptr::null_mut();
static mut REGFLAGS: u32 = 0;
static mut REGSIZE: i64 = 0;
static mut REGCODE: *mut u8 = ptr::null_mut();
static mut POST_START: *mut i32 = ptr::null_mut();
static mut POST_END: *mut i32 = ptr::null_mut();
static mut POST_PTR: *mut i32 = ptr::null_mut();
static mut STATE_PTR: *mut State = ptr::null_mut();
static mut REX: Rex = unsafe { core::mem::zeroed() };
static mut RSM: SubMatch = unsafe { core::mem::zeroed() };
static mut REGSTACK: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: 0,
    growsize: 0,
    data: ptr::null_mut(),
};
static mut HAD_ENDBRACE: [u8; 10] = [0; 10];
static mut CLASS_TAB: [i16; 256] = [0; 256];
static mut REOVIM_CLASS_DONE: bool = false;
static mut REG_STARTZP: [*mut u8; 10] = [ptr::null_mut(); 10];
static mut REG_ENDZP: [*mut u8; 10] = [ptr::null_mut(); 10];
static mut REG_STARTZPOS: [Pos; 10] = [Pos { line: 0, col: 0 }; 10];
static mut REG_ENDZPOS: [Pos; 10] = [Pos { line: 0, col: 0 }; 10];
static mut REG_TOFREE: *mut u8 = ptr::null_mut();
static mut REG_TOFREELEN: u32 = 0;
static mut EVAL_RESULT: [*mut u8; 10] = [ptr::null_mut(); 10];
static mut NFA_TIME_LIMIT: *mut u64 = ptr::null_mut();
static mut NFA_TIMED_OUT: *mut i32 = ptr::null_mut();
static mut REOVIM_BREAKCHECK_COUNT: i32 = 0;
static mut NFA_ENDP: *mut SaveExpr = ptr::null_mut();
static mut REOVIM_ADDSTATE_TEMP: Subs = unsafe { core::mem::zeroed() };
static mut REOVIM_ADDSTATE_DEPTH: i32 = 0;
static mut RE_EXTMATCH_IN: *mut ExtMatch = ptr::null_mut();
static mut RE_EXTMATCH_OUT: *mut ExtMatch = ptr::null_mut();
static mut NFA_TIME_COUNT: i32 = 0;
static mut REOVIM_NFA_MATCH: i32 = 0;
static mut REGEXP_ENGINE: i32 = 0;
static mut REX_IN_USE: bool = false;
static mut REG_DO_EXTMATCH: i32 = 0;
static mut CAN_F_SUBMATCH: bool = false;
static mut REG_PREV_SUB: *mut u8 = ptr::null_mut();
static mut REG_PREV_SUBLEN: usize = 0;
static mut NFA_RE_FLAGS: i32 = 0;
static mut REOVIM_SUB_NESTING: i32 = 0;
static mut BACKPOS: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: 0,
    growsize: 0,
    data: ptr::null_mut(),
};
static mut ONE_EXACTLY: i32 = 0;
static mut BRACE_MIN: [i64; 10] = [0; 10];
static mut BRACE_MAX: [i64; 10] = [0; 10];
static mut BRACE_COUNT: [i32; 10] = [0; 10];
static mut BL_MINVAL: i64 = 0;
static mut BL_MAXVAL: i64 = 0;
static mut BEHIND_POS: Saved = unsafe { core::mem::zeroed() };

static META_FLAGS: [u8; 128] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 1, 1, 0, 1, 1, 1, 1, 0, 0, 1, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 1, 1, 1, 1,
    1, 1, 0, 1, 1, 0, 1, 0, 1, 1, 0, 1, 1, 1, 0, 1, 1, 0, 0, 1, 0, 1, 1, 1, 1, 0, 1, 1, 0, 0, 0, 1,
    0, 1, 0, 1, 1, 0, 1, 0, 1, 1, 0, 1, 1, 1, 1, 1, 1, 0, 0, 1, 0, 1, 1, 1, 1, 0, 1, 1, 1, 0, 1, 0,
];

static DECOMP_TABLE: [[i32; 3]; 48] = [
    [0x5e2, 0, 0],
    [0x5d0, 0, 0],
    [0x5d3, 0, 0],
    [0x5d4, 0, 0],
    [0x5db, 0, 0],
    [0x5dc, 0, 0],
    [0x5dd, 0, 0],
    [0x5e8, 0, 0],
    [0x5ea, 0, 0],
    [b'+' as i32, 0, 0],
    [0x5e9, 0x5c1, 0],
    [0x5e9, 0x5c2, 0],
    [0x5e9, 0x5c1, 0x5bc],
    [0x5e9, 0x5c2, 0x5bc],
    [0x5d0, 0x5b7, 0],
    [0x5d0, 0x5b8, 0],
    [0x5d0, 0x5b4, 0],
    [0x5d1, 0x5bc, 0],
    [0x5d2, 0x5bc, 0],
    [0x5d3, 0x5bc, 0],
    [0x5d4, 0x5bc, 0],
    [0x5d5, 0x5bc, 0],
    [0x5d6, 0x5bc, 0],
    [0xfb37, 0, 0],
    [0x5d8, 0x5bc, 0],
    [0x5d9, 0x5bc, 0],
    [0x5da, 0x5bc, 0],
    [0x5db, 0x5bc, 0],
    [0x5dc, 0x5bc, 0],
    [0xfb3d, 0, 0],
    [0x5de, 0x5bc, 0],
    [0xfb3f, 0, 0],
    [0x5e0, 0x5bc, 0],
    [0x5e1, 0x5bc, 0],
    [0xfb42, 0, 0],
    [0x5e3, 0x5bc, 0],
    [0x5e4, 0x5bc, 0],
    [0xfb45, 0, 0],
    [0x5e6, 0x5bc, 0],
    [0x5e7, 0x5bc, 0],
    [0x5e8, 0x5bc, 0],
    [0x5e9, 0x5bc, 0],
    [0x5ea, 0x5bc, 0],
    [0x5d5, 0x5b9, 0],
    [0x5d1, 0x5bf, 0],
    [0x5db, 0x5bf, 0],
    [0x5e4, 0x5bf, 0],
    [0x5d0, 0x5dc, 0],
];

static REOVIM_REGEX_TOKENS: [i32; 28] = [
    -1008, -1004, -1006, -1005, -1001, -1000, -855, -842, -957, -948, -999, -937, -928, -1024,
    -854, -853, -852, -851, -850, -849, -848, -847, -846, -845, -844, -843, -947, -1023,
];

pub(crate) unsafe extern "C" fn reovim_regex_realloc(ptr: *mut c_void, size: usize) -> *mut c_void {
    unsafe { crate::allocation::reovim_xrealloc(ptr, size, &raw const reovim_allocation_host) }
}
pub(crate) unsafe extern "C" fn reovim_regex_head_off(base: *const u8, p: *const u8) -> i32 {
    unsafe { crate::value::mbyte::reovim_utf_head_off(base, p, &raw const reovim_mbyte_host) }
}
pub(crate) unsafe extern "C" fn reovim_regex_line_len(buf: *mut c_void, lnum: i32) -> i32 {
    unsafe { crate::storage::memline::native::ml_get_buf_len(buf, lnum) }
}
pub(crate) unsafe extern "C" fn reovim_regex_static_list(list: *mut StaticList10) {
    unsafe { crate::value::reovim_tv_list_init_static10(&raw const reovim_value_host, list) }
}
pub(crate) unsafe extern "C" fn reovim_regex_class(p: *const u8, buf: *const c_void) -> i32 {
    unsafe {
        let chartab = buf.cast::<u8>().add(5592).cast::<u64>();
        let b0 = *p;
        if b0 < 0x80 {
            if b0 == 0 || b0 == b' ' || b0 == b'\t' {
                return 0;
            }
            let word = (*chartab.add((b0 >> 6) as usize) & (1u64 << (b0 & 63))) != 0;
            return if word { 2 } else { 1 };
        }
        crate::unicode::reovim_mb_class(
            p,
            chartab,
            crate::input::edit::reovim_input_unicode_property,
        )
    }
}
unsafe extern "C" fn reovim_regex_alloc_u8(size: usize) -> *mut u8 {
    unsafe { crate::allocation::reovim_xmalloc(size, &raw const reovim_allocation_host).cast() }
}
pub(crate) unsafe extern "C" fn reovim_regex_is_file(c: i32) -> bool {
    unsafe {
        if c >= 0x100 {
            return true;
        }
        if c <= 0 {
            return false;
        }
        (*reovim_text_host.chartab().add(c as usize) & 0x40) != 0
    }
}
unsafe extern "C" fn reovim_regex_is_word_buf(c: i32, buf: *mut c_void) -> bool {
    unsafe {
        if c < 0 {
            return false;
        }
        if c < 0x100 {
            let chartab = buf.cast::<u8>().add(5592).cast::<u64>();
            return (*chartab.add((c as usize) >> 6) & (1u64 << (c & 63))) != 0;
        }
        let Some(ch) = char::from_u32(c as u32) else {
            return false;
        };
        let mut bytes = [0u8; 8];
        let n = ch.encode_utf8(&mut bytes).len();
        bytes[n] = 0;
        crate::value::expression::text::reovim_vim_iswordp_buf(
            &raw const reovim_text_host,
            bytes.as_ptr(),
            buf,
        )
    }
}
pub(crate) unsafe extern "C" fn reovim_regex_class_error(c: i64) {
    unsafe {
        snprintf(
            reovim_message_core_host.error_buffer(),
            reovim_message_core_host.io_capacity(),
            c"E877: (NFA regexp) Invalid character class: %lld"
                .as_ptr()
                .cast(),
            c,
        );
        crate::message::reovim_siemsg(&raw const reovim_message_core_host);
    }
}
pub(crate) unsafe extern "C" fn reovim_regex_virtual_width(
    win: *mut c_void,
    line: i32,
    text: *const u8,
    col: i32,
) -> i32 {
    unsafe {
        let mut csarg: crate::input::edit::text::CharacterSizeContext = core::mem::zeroed();
        let cstype = crate::upcalls_l5_cursor::reovim_upcall_l5c_init_charsize_arg(
            (&raw mut csarg).cast(),
            win,
            line,
            text.cast_mut(),
        );
        if cstype == 1 {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_linesize_fast(
                (&raw const csarg).cast(),
                0,
                col,
            )
        } else {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_linesize_regular(
                (&raw mut csarg).cast(),
                0,
                col,
            )
        }
    }
}
pub(crate) unsafe extern "C" fn reovim_regex_function_arity(
    p: *const c_void,
    argc: *mut i32,
    varargs: *mut bool,
) {
    unsafe {
        *argc = *p.cast::<u8>().add(16).cast::<i32>();
        *varargs = *p.cast::<bool>();
    }
}
pub(crate) unsafe extern "C" fn reovim_regex_exec_string(
    m: *mut Match,
    s: *const u8,
    col: i32,
    nl: bool,
) -> i32 {
    unsafe {
        let engine = (*(*m).prog).engine.cast::<RegEngine>();
        ((*engine).regexec_nl)(m, s.cast_mut(), col, nl)
    }
}
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe extern "C" fn reovim_regex_exec_multi(
    m: *mut MultiMatch,
    w: *mut c_void,
    b: *mut c_void,
    line: i32,
    col: i32,
    t: *mut u64,
    timeout: *mut i32,
) -> i32 {
    unsafe {
        let engine = (*(*m).prog).engine.cast::<RegEngine>();
        ((*engine).regexec_multi)(m, w, b, line, col, t, timeout)
    }
}
pub(crate) unsafe extern "C" fn reovim_regex_bt_error(kind: i32, magic: bool, c: i32) {
    let slash: *const u8 = if magic {
        c"".as_ptr().cast()
    } else {
        c"\\".as_ptr().cast()
    };
    unsafe {
        let mh = &raw const reovim_message_core_host;
        let buf = reovim_message_core_host.error_buffer();
        let cap = reovim_message_core_host.io_capacity();
        match kind {
            0 => {
                snprintf(
                    buf,
                    cap,
                    c"E59: Invalid character after %s@".as_ptr().cast(),
                    slash,
                );
                crate::message::reovim_semsg(mh);
            }
            1 => {
                snprintf(
                    buf,
                    cap,
                    c"E60: Too many complex %s{...}s".as_ptr().cast(),
                    slash,
                );
                crate::message::reovim_semsg(mh);
            }
            2 => {
                snprintf(buf, cap, c"E61: Nested %s*".as_ptr().cast(), slash);
                crate::message::reovim_semsg(mh);
            }
            3 => {
                snprintf(buf, cap, c"E62: Nested %s%c".as_ptr().cast(), slash, c);
                crate::message::reovim_semsg(mh);
            }
            4 => {
                snprintf(buf, cap, c"E51: Too many %s(".as_ptr().cast(), slash);
                crate::message::reovim_semsg(mh);
            }
            5 => {
                snprintf(buf, cap, c"E53: Unmatched %s%%(".as_ptr().cast(), slash);
                crate::message::reovim_semsg(mh);
            }
            6 => {
                snprintf(buf, cap, c"E54: Unmatched %s(".as_ptr().cast(), slash);
                crate::message::reovim_semsg(mh);
            }
            7 => {
                snprintf(buf, cap, c"E55: Unmatched %s)".as_ptr().cast(), slash);
                crate::message::reovim_semsg(mh);
            }
            8 => {
                crate::message::reovim_iemsg(c"E38: Null argument".as_ptr().cast(), mh);
            }
            9 => {
                snprintf(
                    buf,
                    cap,
                    c"E869: (NFA) Unknown operator '\\@%c'".as_ptr().cast(),
                    c,
                );
                crate::message::reovim_semsg(mh);
            }
            10 => {
                snprintf(
                    buf,
                    cap,
                    c"E1281: Atom '\\%%#=%c' must be at the start of the pattern"
                        .as_ptr()
                        .cast(),
                    c,
                );
                crate::message::reovim_semsg(mh);
            }
            11 => {
                snprintf(
                    buf,
                    cap,
                    c"E1204: No Number allowed after .: '\\%%%c'"
                        .as_ptr()
                        .cast(),
                    c,
                );
                crate::message::reovim_semsg(mh);
            }
            12 => {
                snprintf(
                    buf,
                    cap,
                    c"E64: %s%c follows nothing".as_ptr().cast(),
                    slash,
                    c,
                );
                crate::message::reovim_semsg(mh);
            }
            13 => {
                snprintf(
                    buf,
                    cap,
                    c"E877: (NFA regexp) Invalid character class: %lld"
                        .as_ptr()
                        .cast(),
                    i64::from(c),
                );
                crate::message::reovim_semsg(mh);
            }
            14 => {
                snprintf(
                    buf,
                    cap,
                    c"E866: (NFA regexp) Misplaced %c".as_ptr().cast(),
                    c as i8 as i32,
                );
                crate::message::reovim_semsg(mh);
            }
            15 => {
                snprintf(
                    buf,
                    cap,
                    c"E867: (NFA) Unknown operator '\\z%c'".as_ptr().cast(),
                    c,
                );
                crate::message::reovim_semsg(mh);
            }
            16 => {
                snprintf(
                    buf,
                    cap,
                    c"E1273: (NFA regexp) missing value in '\\%%%c'"
                        .as_ptr()
                        .cast(),
                    c,
                );
                crate::message::reovim_semsg(mh);
            }
            17 => {
                snprintf(
                    buf,
                    cap,
                    c"E867: (NFA) Unknown operator '\\%%%c'".as_ptr().cast(),
                    c,
                );
                crate::message::reovim_semsg(mh);
            }
            _ => {}
        }
    }
}
pub(crate) unsafe extern "C" fn reovim_regex_sub_error(kind: i32) {
    unsafe {
        let mh = &raw const reovim_message_core_host;
        match kind {
            0 => {
                crate::message::reovim_emsg(c"E38: Null argument".as_ptr().cast(), mh);
            }
            1 => {
                crate::message::reovim_emsg(
                    c"E1290: substitute nesting too deep".as_ptr().cast(),
                    mh,
                );
            }
            2 => {
                crate::message::reovim_iemsg(
                    c"vim_regsub_both(): not enough space".as_ptr().cast(),
                    mh,
                );
            }
            3 => {
                crate::message::reovim_iemsg(c"E43: Damaged match string".as_ptr().cast(), mh);
            }
            _ => {}
        }
    }
}
pub(crate) unsafe extern "C" fn reovim_regex_sub_evaluate(s: *mut u8) -> *mut u8 {
    unsafe { crate::command::ex_docmd_retired::setting_native::evaluate(s, true, false) }
}
unsafe extern "C" fn reovim_regex_rem_backslash(p: *const u8) -> bool {
    unsafe { *p == b'\\' && *p.add(1) != 0 }
}
pub(crate) unsafe extern "C" fn reovim_regex_escape_backslash(s: *mut u8) -> *mut u8 {
    unsafe {
        crate::text_unicode::reovim_text_escape(
            s,
            c"\\".as_ptr().cast(),
            b'\\' as core::ffi::c_char,
            false,
            reovim_regex_rem_backslash,
            utf8proc_grapheme_break_stateful,
            *(&raw const globals_retired::p_arshape).cast::<i32>() != 0
                && *(&raw const globals_retired::p_tbidi).cast::<i32>() == 0,
            reovim_regex_alloc_u8,
        )
    }
}
unsafe extern "C" fn fill_submatch_list_cb(
    argc: i32,
    argv: *mut Value,
    argskip: i32,
    fp: *mut c_void,
) -> i32 {
    unsafe { fill_submatch_list(&reovim_regex_host, argc, argv, argskip, fp) }
}
pub(crate) unsafe extern "C" fn reovim_regex_sub_call(
    expr: *mut Value,
    argv: *mut Value,
    ret: *mut Value,
) {
    #[repr(C, align(8))]
    struct FuncExeBuf([u8; 64]);
    let mut call = FuncExeBuf([0u8; 64]);
    unsafe {
        let base = call.0.as_mut_ptr();
        *base.cast::<unsafe extern "C" fn(i32, *mut Value, i32, *mut c_void) -> i32>() =
            fill_submatch_list_cb;
        *base.add(24).cast::<bool>() = true;
        let v_type = *expr.cast::<i32>();
        let vval = *expr.cast::<u8>().add(8).cast::<*mut c_void>();
        let name = if v_type == 3 {
            vval.cast::<u8>()
        } else {
            *base.add(32).cast::<*mut c_void>() = vval;
            crate::value::expression::evaluator::retired::hosts::expression_partial_name(vval)
        };
        reovim_evaluator_host.call_func(name, -1, ret, 1, argv, base.cast());
    }
}

// SAFETY: immutable host tables pointing to process-lifetime Native/Rust globals.
unsafe impl Sync for RegexHost {}
unsafe impl Sync for boundaries::BoundaryHost {}

/// Retired `regexp.c` host table (`reovim_regex_host`).
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_regex_host: RegexHost = RegexHost(0);

/// Retired `regexp.c` boundary host table (`reovim_regex_boundary_host`).
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_regex_boundary_host: boundaries::BoundaryHost = boundaries::BoundaryHost(0);

/// # Safety
/// Retains Neovim's C `re_multiline` entry point contract.
pub unsafe extern "C" fn entry_re_multiline(prog: *const Prog) -> i32 {
    unsafe { boundaries::reovim_regex_multiline(prog, &reovim_regex_boundary_host) }
}
/// # Safety
/// Retains Neovim's C `skip_regexp` entry point contract.
pub unsafe extern "C" fn entry_skip_regexp(startp: *mut u8, delim: i32, magic: i32) -> *mut u8 {
    unsafe { boundaries::reovim_regex_skip(startp, delim, magic, &reovim_regex_boundary_host) }
}
/// # Safety
/// Retains Neovim's C `skip_regexp_err` entry point contract.
pub unsafe extern "C" fn entry_skip_regexp_err(startp: *mut u8, delim: i32, magic: i32) -> *mut u8 {
    unsafe { skip_regexp_err(&reovim_regex_host, startp, delim, magic) }
}
/// # Safety
/// Retains Neovim's C `skip_regexp_ex` entry point contract.
pub unsafe extern "C" fn entry_skip_regexp_ex(
    startp: *mut u8,
    dirc: i32,
    magic: i32,
    newp: *mut *mut u8,
    dropped: *mut i32,
    magic_val: *mut i32,
) -> *mut u8 {
    unsafe {
        skip_regexp_ex(
            &reovim_regex_host,
            startp,
            dirc,
            magic,
            newp,
            dropped,
            magic_val,
        )
    }
}
/// # Safety
/// Retains Neovim's C `ref_extmatch` entry point contract.
pub unsafe extern "C" fn entry_ref_extmatch(em: *mut ExtMatch) -> *mut ExtMatch {
    unsafe { ref_extmatch(&reovim_regex_host, em) }
}
/// # Safety
/// Retains Neovim's C `unref_extmatch` entry point contract.
pub unsafe extern "C" fn entry_unref_extmatch(em: *mut ExtMatch) {
    unsafe { unref_extmatch(&reovim_regex_host, em) }
}
/// # Safety
/// Retains Neovim's C `regtilde` entry point contract.
pub unsafe extern "C" fn entry_regtilde(source: *mut u8, magic: i32, preview: bool) -> *mut u8 {
    unsafe { regtilde(&reovim_regex_host, source, magic, preview) }
}
/// # Safety
/// Retains Neovim's C `vim_regsub` entry point contract.
pub unsafe extern "C" fn entry_vim_regsub(
    rmp: *mut Match,
    source: *mut u8,
    expr: *mut Value,
    dest: *mut u8,
    destlen: i32,
    flags: i32,
) -> i32 {
    unsafe {
        substitute::reovim_vim_regsub(rmp, source, expr, dest, destlen, flags, &reovim_regex_host)
    }
}
/// # Safety
/// Retains Neovim's C `vim_regsub_multi` entry point contract.
pub unsafe extern "C" fn entry_vim_regsub_multi(
    rmp: *mut MultiMatch,
    lnum: i32,
    source: *mut u8,
    dest: *mut u8,
    destlen: i32,
    flags: i32,
) -> i32 {
    unsafe {
        substitute::reovim_vim_regsub_multi(
            rmp,
            lnum,
            source,
            dest,
            destlen,
            flags,
            &reovim_regex_host,
        )
    }
}
/// # Safety
/// Retains Neovim's C `free_resub_eval_result` entry point contract.
pub unsafe extern "C" fn entry_free_resub_eval_result() {
    unsafe { free_resub_eval_result(&reovim_regex_host) }
}
/// # Safety
/// Retains Neovim's C `reg_submatch` entry point contract.
pub unsafe extern "C" fn entry_reg_submatch(no: i32) -> *mut u8 {
    unsafe { reg_submatch(&reovim_regex_host, no) }
}
/// # Safety
/// Retains Neovim's C `reg_submatch_list` entry point contract.
pub unsafe extern "C" fn entry_reg_submatch_list(no: i32) -> *mut crate::value::List {
    unsafe { reg_submatch_list(&reovim_regex_host, no) }
}
/// # Safety
/// Retains Neovim's C `vim_regcomp_had_eol` entry point contract.
pub unsafe extern "C" fn entry_vim_regcomp_had_eol() -> i32 {
    unsafe { boundaries::reovim_regex_had_eol(&reovim_regex_boundary_host) }
}
/// # Safety
/// Retains Neovim's C `vim_regcomp` entry point contract.
pub unsafe extern "C" fn entry_vim_regcomp(expr_arg: *const u8, re_flags: i32) -> *mut Prog {
    unsafe { vim_regcomp(&reovim_regex_host, expr_arg, re_flags) }
}
/// # Safety
/// Retains Neovim's C `vim_regfree` entry point contract.
pub unsafe extern "C" fn entry_vim_regfree(prog: *mut Prog) {
    unsafe { boundaries::reovim_regex_free_program(prog, &reovim_regex_boundary_host) }
}
/// # Safety
/// Retains Neovim's C `free_regexp_stuff` entry point contract.
pub unsafe extern "C" fn entry_free_regexp_stuff() {
    unsafe { boundaries::reovim_regex_free_scratch(&reovim_regex_boundary_host) }
}
/// # Safety
/// Retains Neovim's C `vim_regexec_prog` entry point contract.
pub unsafe extern "C" fn entry_vim_regexec_prog(
    prog: *mut *mut Prog,
    ignore_case: bool,
    line: *const u8,
    col: i32,
) -> bool {
    unsafe {
        boundaries::reovim_regex_exec_program(
            prog,
            ignore_case,
            line,
            col,
            &reovim_regex_boundary_host,
        )
    }
}
/// # Safety
/// Retains Neovim's C `vim_regexec` entry point contract.
pub unsafe extern "C" fn entry_vim_regexec(rmp: *mut Match, line: *const u8, col: i32) -> bool {
    unsafe { boundaries::reovim_regex_exec(rmp, line, col, &reovim_regex_boundary_host) }
}
/// # Safety
/// Retains Neovim's C `vim_regexec_nl` entry point contract.
pub unsafe extern "C" fn entry_vim_regexec_nl(rmp: *mut Match, line: *const u8, col: i32) -> bool {
    unsafe { boundaries::reovim_regex_exec_newlines(rmp, line, col, &reovim_regex_boundary_host) }
}
/// # Safety
/// Retains Neovim's C `vim_regexec_multi` entry point contract.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn entry_vim_regexec_multi(
    rmp: *mut MultiMatch,
    win: *mut c_void,
    buf: *mut c_void,
    lnum: i32,
    col: i32,
    tm: *mut u64,
    timed_out: *mut i32,
) -> i32 {
    unsafe { vim_regexec_multi(&reovim_regex_host, rmp, win, buf, lnum, col, tm, timed_out) }
}

pub(crate) mod direct {
    use super::reovim_regtilde;

    pub(crate) unsafe fn regtilde(source: *mut u8, magic: i32, preview: bool) -> *mut u8 {
        unsafe {
            reovim_regtilde(
                source,
                magic,
                preview,
                &raw const crate::regex::reovim_regex_host,
            )
        }
    }
}

/// SIMD-accelerated per-line pre-filter extracted from a compiled `NfaProg`.
///
/// When `SearchFastFilter::from_multi_match` returns `Some`, a buffer line slice `&line[col..len]`
/// cannot match the regex unless `line_may_match` returns `true`. Returning `true` still delegates
/// to `reovim_vim_regexec_multi`, preserving every Vim match semantic bit-for-bit.
#[derive(Copy, Clone)]
pub(crate) struct SearchFastFilter {
    prog: *mut Prog,
    first: u8,
    tail: *const u8,
    tail_len: usize,
    ic: bool,
    stop_non_ascii: bool,
}

impl SearchFastFilter {
    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn from_nfa_fields(
        prog: *mut Prog,
        anchored: i32,
        first: i32,
        flags: u32,
        caller_ic: bool,
        text: *const u8,
        text_len: usize,
        text_is_ascii: bool,
    ) -> Option<Self> {
        if anchored != 0
            || flags & 8 != 0
            || !(1..128).contains(&first)
            || first == i32::from(b'\n')
        {
            return None;
        }
        let ic = if flags & 1 != 0 {
            true
        } else if flags & 2 != 0 {
            false
        } else {
            caller_ic
        };
        let first_byte = first as u8;
        if ic && first_byte.is_ascii_alphabetic() {
            let lower = first_byte | 0x20;
            let stop_non_ascii = matches!(lower, b'k' | b's');
            let (tail, tail_len) = if !text.is_null() && text_len > 0 && text_is_ascii {
                (text, text_len)
            } else {
                (ptr::null(), 0)
            };
            return Some(Self {
                prog,
                first: lower,
                tail,
                tail_len,
                ic: true,
                stop_non_ascii,
            });
        }
        let (tail, tail_len) = if !ic && !text.is_null() && text_len > 0 && text_is_ascii {
            (text, text_len)
        } else {
            (ptr::null(), 0)
        };
        Some(Self {
            prog,
            first: first_byte,
            tail,
            tail_len,
            ic: false,
            stop_non_ascii: false,
        })
    }

    /// Extract a fast pre-filter from `matched` if `matched.prog` is a compatible `NfaProg`.
    ///
    /// # Safety
    /// `h` and `matched` must be valid for the current regex execution, and `matched.prog`
    /// must remain alive while the returned filter is used.
    #[inline]
    pub(crate) unsafe fn from_multi_match(h: &RegexHost, matched: &MultiMatch) -> Option<Self> {
        // SAFETY: caller guarantees `h` and `matched` are valid and `matched.prog` is live.
        unsafe {
            let prog = matched.prog;
            if prog.is_null() || (*prog).engine.cast_const() != h.nfa_engine() {
                return None;
            }
            let nfa = prog.cast::<NfaProg>();
            let text = (*nfa).text.cast_const();
            let (text_len, text_is_ascii) = if !text.is_null() && *text != 0 {
                let len = garray::string_len(text);
                let ascii = core::slice::from_raw_parts(text, len).is_ascii();
                (len, ascii)
            } else {
                (0, false)
            };
            Self::from_nfa_fields(
                prog,
                (*nfa).anchored,
                (*nfa).first,
                (*nfa).flags,
                matched.ic != 0,
                text,
                text_len,
                text_is_ascii,
            )
        }
    }

    #[inline(always)]
    pub(crate) fn matches_prog(&self, prog: *mut Prog) -> bool {
        self.prog == prog
    }

    /// Returns `false` if `line[col..len]` provably cannot contain a match for `self.prog`.
    ///
    /// # Safety
    /// `line` must point to at least `len` readable bytes.
    #[inline]
    pub(crate) unsafe fn line_may_match(&self, line: *const u8, len: usize, col: usize) -> bool {
        // SAFETY: caller guarantees `line` has at least `len` readable bytes and `self.tail`
        // points to `self.tail_len` live bytes from the compiled `NfaProg`.
        unsafe {
            if col >= len {
                return false;
            }
            let slice = core::slice::from_raw_parts(line.add(col), len - col);
            if self.ic {
                let mut pos = 0usize;
                while pos < slice.len() {
                    let Some(off) =
                        memchr_ic_ascii_letter(&slice[pos..], self.first, self.stop_non_ascii)
                    else {
                        return false;
                    };
                    let idx = pos + off;
                    if slice[idx] >= 128 {
                        return true;
                    }
                    if self.tail_len == 0 {
                        return true;
                    }
                    let rest = &slice[idx + 1..];
                    if rest.len() < self.tail_len {
                        return false;
                    }
                    let tail = core::slice::from_raw_parts(self.tail, self.tail_len);
                    let cand = &rest[..self.tail_len];
                    if cand.iter().any(|&b| b >= 128) || cand.eq_ignore_ascii_case(tail) {
                        return true;
                    }
                    pos = idx + 1;
                }
                return false;
            }
            if self.tail_len == 0 {
                return !crate::ffi::libc_ext::memchr(
                    slice.as_ptr().cast(),
                    i32::from(self.first),
                    slice.len(),
                )
                .is_null();
            }
            let need = self.tail_len + 1;
            let tail = core::slice::from_raw_parts(self.tail, self.tail_len);
            let mut cur = slice.as_ptr();
            let end = cur.add(slice.len());
            loop {
                let rem = end.offset_from(cur) as usize;
                if rem < need {
                    return false;
                }
                let hit = crate::ffi::libc_ext::memchr(
                    cur.cast(),
                    i32::from(self.first),
                    rem - self.tail_len,
                )
                .cast::<u8>();
                if hit.is_null() {
                    return false;
                }
                if core::slice::from_raw_parts(hit.add(1), self.tail_len) == tail {
                    return true;
                }
                cur = hit.add(1);
            }
        }
    }
}

#[cfg(test)]
mod rs071_simd_ic_tests {
    use super::*;

    #[test]
    fn memchr_ic_ascii_letter_matches_across_lengths_and_alignments() {
        let mut buf = vec![b'x'; 73];
        assert_eq!(memchr_ic_ascii_letter(&buf, b'f', false), None);
        for pos in [0, 1, 7, 8, 15, 16, 17, 31, 32, 63, 72] {
            buf.fill(b'x');
            buf[pos] = if pos % 2 == 0 { b'f' } else { b'F' };
            assert_eq!(memchr_ic_ascii_letter(&buf, b'f', false), Some(pos));
        }
        let boundary = b"@`[{\x7f\x80\xff";
        for ch in b'a'..=b'z' {
            assert_eq!(memchr_ic_ascii_letter(boundary, ch, false), None);
        }
        let utf8_line = "pre \u{212A}elvin".as_bytes();
        assert_eq!(memchr_ic_ascii_letter(utf8_line, b'k', true), Some(4));
        assert_eq!(memchr_ic_ascii_letter(utf8_line, b'f', false), None);
        for pos in [0, 1, 7, 8, 15, 16, 17, 31, 32, 33, 47, 48, 63, 64, 72] {
            buf.fill(b'x');
            buf[pos] = if pos % 3 == 0 {
                b'k'
            } else if pos % 3 == 1 {
                b'K'
            } else {
                0xE2
            };
            assert_eq!(memchr_ic_ascii_letter(&buf, b'k', true), Some(pos));
        }
        buf.fill(b'x');
        assert_eq!(memchr_ic_ascii_letter(&buf, b'k', true), None);
    }

    #[test]
    fn search_fast_filter_ic_and_exact() {
        let tail = b"oobar";
        let f = SearchFastFilter::from_nfa_fields(
            ptr::null_mut(),
            0,
            i32::from(b'f'),
            0,
            true,
            tail.as_ptr(),
            tail.len(),
            true,
        )
        .expect("ic filter");
        // SAFETY: all slices are valid stack literals.
        unsafe {
            assert!(f.line_may_match(b"prefix FoObAr suffix".as_ptr(), 20, 0));
            assert!(!f.line_may_match(b"prefix foobaz suffix".as_ptr(), 20, 0));
            assert!(!f.line_may_match(b"no match at all".as_ptr(), 15, 0));
        }
    }
}
