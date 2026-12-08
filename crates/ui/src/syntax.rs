//! Syntax state uses native storage and preserves state transitions across callbacks.
use crate::garray::GArray;
use crate::hashtab::HashTable;
use crate::regex::{ExtMatch, Pos};
use core::cell::{Cell, RefCell};
use core::ffi::c_void;
use core::mem;
use core::ptr;
use reovim_state::typed_refs::{LiveBuffer, LiveWindow, LiveWindowMut, buf, win};
use std::collections::HashMap;
use std::sync::Arc;

type IdList = Arc<[i16]>;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
enum ContList {
    #[default]
    None,
    AllNonContained,
    List(IdList),
}

impl ContList {
    #[inline]
    fn from_opt(list: Option<IdList>) -> Self {
        list.map_or(Self::None, Self::List)
    }

    #[inline]
    fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
}

#[inline]
fn id_list_opt_ptr_eq(a: Option<&IdList>, b: Option<&IdList>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        _ => false,
    }
}
/// `offsetof(buf_T, b_mod_xlines)`.
pub const BUF_MOD_XLINES: usize = 284;
/// `offsetof(expand_T, xp_buf)`.
pub(crate) const XP_BUF: usize = 120;
/// `sizeof(((expand_T *)0)->xp_buf)`.
pub(crate) const XP_BUF_LEN: usize = 256;

pub(crate) mod syn_hf {
    use super::*;

    #[inline(always)]
    pub(crate) fn syn_tm() -> *mut u64 {
        SYN_TM.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_syn_tm(value: *mut u64) {
        SYN_TM.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn current_syn_inc_tag() -> i32 {
        CURRENT_SYN_INC_TAG.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_current_syn_inc_tag(value: i32) {
        CURRENT_SYN_INC_TAG.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn running_syn_inc_tag() -> i32 {
        RUNNING_SYN_INC_TAG.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_running_syn_inc_tag(value: i32) {
        RUNNING_SYN_INC_TAG.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn syn_time_on() -> bool {
        SYN_TIME_ON.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_syn_time_on(value: bool) {
        SYN_TIME_ON.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn did_syntax_onoff() -> bool {
        DID_SYNTAX_ONOFF.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_did_syntax_onoff(value: bool) {
        DID_SYNTAX_ONOFF.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn display_tick() -> u64 {
        // SAFETY: `display_tick` is a main-thread `SyncCell<Align8<8>>` holding a `u64`.
        unsafe {
            *globals_retired::display_tick
                .get()
                .cast_const()
                .cast::<u64>()
        }
    }
    #[inline(always)]
    pub(crate) fn rows() -> i32 {
        crate::value::window::host::rows_val()
    }
    #[inline(always)]
    pub(crate) fn changedtick() -> i64 {
        REOVIM_SYNTAX_CHANGEDTICK.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_changedtick(value: i64) {
        REOVIM_SYNTAX_CHANGEDTICK.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn curwin() -> *mut c_void {
        crate::value::window::host::curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr)
    }
    #[inline(always)]
    pub(crate) fn set_curwin(win: *mut c_void) {
        // SAFETY: `curwin` is a main-thread `SyncCell<Align8<8>>` holding `*mut c_void`.
        unsafe { *globals_retired::curwin.get().cast::<*mut c_void>() = win };
    }
    #[inline(always)]
    pub(crate) fn curbuf() -> *mut c_void {
        crate::value::window::host::curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr)
    }
    #[inline(always)]
    pub(crate) fn set_curbuf(buf: *mut c_void) {
        // SAFETY: `curbuf` is a main-thread `SyncCell<Align8<8>>` holding `*mut c_void`.
        unsafe { *globals_retired::curbuf.get().cast::<*mut c_void>() = buf };
    }
    #[inline(always)]
    pub(crate) fn got_int() -> bool {
        // SAFETY: `got_int` is a main-thread `SyncCell<Align8<1>>` holding a `bool`.
        unsafe { *globals_retired::got_int.get().cast_const().cast::<bool>() }
    }
    #[inline(always)]
    pub(crate) fn depth() -> i32 {
        REOVIM_SYNTAX_DEPTH.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_depth(value: i32) {
        REOVIM_SYNTAX_DEPTH.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn last_matchgroup() -> i32 {
        LAST_MATCHGROUP.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_last_matchgroup(value: i32) {
        LAST_MATCHGROUP.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn columns() -> i32 {
        crate::value::window::host::columns_val()
    }
    #[inline(always)]
    pub(crate) fn syn_cmdlinep() -> *mut *mut u8 {
        SYN_CMDLINEP.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_syn_cmdlinep(value: *mut *mut u8) {
        SYN_CMDLINEP.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn expand_what() -> i32 {
        EXPAND_WHAT.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_expand_what(value: i32) {
        EXPAND_WHAT.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn cpo() -> *mut *mut u8 {
        globals_retired::p_cpo.get().cast()
    }
    #[inline(always)]
    pub(crate) fn try_next_column() -> bool {
        REOVIM_SYNTAX_TRY_NEXT_COLUMN.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_try_next_column(value: bool) {
        REOVIM_SYNTAX_TRY_NEXT_COLUMN.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) const fn xp_buf() -> usize {
        XP_BUF
    }
    #[inline(always)]
    pub(crate) const fn xp_buf_len() -> usize {
        XP_BUF_LEN
    }

    #[inline(always)]
    pub(crate) const fn block_isk() -> usize {
        1160
    }
    #[inline(always)]
    pub(crate) const fn block_chartab() -> usize {
        1128
    }
    #[inline(always)]
    pub(crate) const fn buf_smc() -> usize {
        10680
    }
    #[inline(always)]
    pub(crate) const fn directory_highlight() -> i32 {
        5
    }
    #[inline(always)]
    pub(crate) const fn block_size() -> usize {
        1168
    }
    #[inline(always)]
    pub(crate) const fn block_spc() -> usize {
        1080
    }
    #[inline(always)]
    pub(crate) const fn block_spf() -> usize {
        1096
    }
    #[inline(always)]
    pub(crate) const fn block_spl() -> usize {
        1104
    }
    #[inline(always)]
    pub(crate) const fn block_spo() -> usize {
        1112
    }
    #[inline(always)]
    pub(crate) const fn xp_context() -> usize {
        8
    }
    #[inline(always)]
    pub(crate) const fn xp_pattern() -> usize {
        0
    }
    #[inline(always)]
    pub(crate) const fn expand_syntax() -> i32 {
        12
    }
    #[inline(always)]
    pub(crate) const fn expand_highlight() -> i32 {
        13
    }
    #[inline(always)]
    pub(crate) const fn expand_nothing() -> i32 {
        0
    }
    pub(crate) use crate::fold::reovim_fold_method_syntax as fold_syntax;
    pub(crate) use crate::fold::reovim_fold_update_all as fold_update;
    pub(crate) use crate::os_time::reovim_os_hrtime as clock;
    pub(crate) use crate::storage::memline::reovim_ml_get_buf as line;
    pub(crate) use crate::storage::memline::reovim_ml_get_length as line_len;
    pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck as poll;
    #[inline]
    pub(crate) fn advance_slice(bytes: &[u8]) -> i32 {
        match bytes {
            [] | [0, ..] => 0,
            [a] if *a < 0x80 => 1,
            [a, b, ..] if *a < 0x80 && *b < 0x80 && !(*a == b'\r' && *b == b'\n') => 1,
            _ => crate::grapheme::cluster_len_slice::<false>(
                bytes,
                crate::value::mbyte::arabic_shaping(),
                |a, b, state| reovim_base::utf8proc::grapheme_break_stateful(a, b, Some(state)),
            ) as i32,
        }
    }
    pub(crate) use crate::allocation::reovim_xstrnsave as strndup;
    pub(crate) use crate::message::reovim_msg_advance as advance_col;
    pub(crate) use crate::message::reovim_msg_outnum as outnum;
    pub(crate) use crate::message::reovim_msg_outtrans as msg_outtrans;
    pub(crate) use crate::message::reovim_msg_outtrans_len as msg_outtrans_len;
    pub(crate) use crate::message::reovim_msg_putchar as putchar;
    pub(crate) use crate::message::reovim_msg_puts as puts;
    pub(crate) use crate::message::reovim_msg_puts_hl as puts_hl;
    pub(crate) use crate::message::reovim_msg_puts_title as title;
    pub(crate) use crate::options::reovim_clear_string_option as clear_option;
    pub(crate) use crate::regex::boundaries::reovim_regex_free_program as regfree;
    pub(crate) use crate::text::reovim_save_upper as save_upper;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_t_vim_iswordp_buf as word;
    pub(crate) use crate::value::typval_retired::reovim_value_translate as translate;
    pub(crate) use reovim_expr::value::expression::text::reovim_str_foldcase as foldcase;
    #[inline]
    pub(crate) unsafe fn error(kind: i32, s: *const u8) {
        // SAFETY: `error` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            match kind {
                0 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E390: Illegal argument: %s".as_ptr().cast(),
                    s,
                ),
                1 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E391: No such syntax cluster: %s".as_ptr().cast(),
                    s,
                ),
                2 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E392: No such syntax cluster: %s".as_ptr().cast(),
                    s,
                ),
                3 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E28: No such highlight group name: %s".as_ptr().cast(),
                    s,
                ),
                4 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E410: Invalid :syntax subcommand: %s".as_ptr().cast(),
                    s,
                ),
                5 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E475: Invalid argument: %s".as_ptr().cast(),
                    s,
                ),
                6 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E484: Can't open file %s".as_ptr().cast(),
                    s,
                ),
                7 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E401: Pattern delimiter not found: %s".as_ptr().cast(),
                    s,
                ),
                8 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E402: Garbage after pattern: %s".as_ptr().cast(),
                    s,
                ),
                9 => (crate::value::typval_retired::reovim_value_message)(
                    c"E395: Contains argument not accepted here".as_ptr().cast(),
                ),
                10 => (crate::value::typval_retired::reovim_value_message)(
                    c"E844: Invalid cchar value".as_ptr().cast(),
                ),
                11 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E394: Didn't find region item for %s".as_ptr().cast(),
                    s,
                ),
                12 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E405: Missing equal sign: %s".as_ptr().cast(),
                    s,
                ),
                13 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E406: Empty argument: %s".as_ptr().cast(),
                    s,
                ),
                14 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E407: %s not allowed here".as_ptr().cast(),
                    s,
                ),
                15 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E408: %s must be first in contains list".as_ptr().cast(),
                    s,
                ),
                16 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E409: Unknown group name: %s".as_ptr().cast(),
                    s,
                ),
                17 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E789: Missing ']': %s".as_ptr().cast(),
                    s,
                ),
                18 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E398: Missing '=': %s".as_ptr().cast(),
                    s,
                ),
                19 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E399: Not enough arguments: syntax region %s"
                        .as_ptr()
                        .cast(),
                    s,
                ),
                20 => (crate::value::typval_retired::reovim_value_string_error)(
                    c"E404: Illegal arguments: %s".as_ptr().cast(),
                    s,
                ),
                21 => {
                    crate::message::reovim_msg(s, 0);
                }
                _ => {}
            }
        }
    }
    pub(crate) use crate::allocation::xstrdup as duplicate;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_check_nextcmd as check_nextcmd;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_find_nextcmd as find_nextcmd;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd as command;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_p_do_unlet as unlet;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_t_buf_init_chartab as init_chartab;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_var_value as get_var;
    pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_v_internal_str as set_var;
    pub(crate) use crate::value::mbyte::isprintc_direct as printable;
    pub(crate) use crate::value::typval_retired::reovim_value_message as plain_error;
    pub(crate) use reovim_features::profile::reovim_profile_divide as profile_divide;
    pub(crate) use reovim_state::paths::native::is_absolute as path_absolute;
}

macro_rules! export {
 (safe_entry $c_name:literal, $entry:ident, $symbol:ident, $kernel:ident, ($($n:ident:$ty:ty),*)->$ret:ty) => {
 pub fn $symbol($($n:$ty),*)->$ret {
  $kernel($($n),*)
 }
 /// # Safety
 /// Retains Neovim's C syntax.c entry point contract.
 #[unsafe(export_name = $c_name)]
 pub unsafe extern "C" fn $entry($($n:$ty),*)->$ret {
  $kernel($($n),*)
 }
 };
 (entry $c_name:literal, $entry:ident, $symbol:ident, $kernel:ident, ($($n:ident:$ty:ty),*)->$ret:ty) => {
 /// # Safety
 /// The caller supplies native layouts and live pointers following the original C contract.
 pub unsafe extern "C" fn $symbol($($n:$ty),*)->$ret {
  // SAFETY: Caller satisfies the syntax ABI contract for pointer arguments.
  unsafe { $kernel($($n),*) }
 }
 /// # Safety
 /// Retains Neovim's C syntax.c entry point contract.
 #[unsafe(export_name = $c_name)]
 pub unsafe extern "C" fn $entry($($n:$ty),*)->$ret {
  // SAFETY: Caller satisfies Neovim's C `syntax.c` entry point contract.
  unsafe { $kernel($($n),*) }
 }
 };
 (entry_body $c_name:literal, $entry:ident, $symbol:ident, ($($n:ident:$ty:ty),*)->$ret:ty, $body:expr) => {
 /// # Safety
 /// The caller supplies native layouts and live pointers following the original C contract.
 pub unsafe extern "C" fn $symbol($($n:$ty),*)->$ret {
  // SAFETY: Caller satisfies the syntax ABI contract for pointer arguments.
  unsafe { $body }
 }
 /// # Safety
 /// Retains Neovim's C syntax.c entry point contract.
 #[unsafe(export_name = $c_name)]
 pub unsafe extern "C" fn $entry($($n:$ty),*)->$ret {
  // SAFETY: Caller satisfies Neovim's C `syntax.c` entry point contract.
  unsafe { $body }
 }
 };
 (entry_keep_body $c_name:literal, $entry:ident, $symbol:ident, ($($n:ident:$ty:ty),*)->$ret:ty, $body:expr) => {
 /// # Safety
 /// The caller supplies native layouts and live pointers following the original C contract.
 #[unsafe(no_mangle)]
 pub unsafe extern "C" fn $symbol($($n:$ty),*)->$ret {
  // SAFETY: Caller satisfies the syntax ABI contract for pointer arguments.
  unsafe { $body }
 }
 /// # Safety
 /// Retains Neovim's C syntax.c entry point contract.
 #[unsafe(export_name = $c_name)]
 pub unsafe extern "C" fn $entry($($n:$ty),*)->$ret {
  // SAFETY: Caller satisfies Neovim's C `syntax.c` entry point contract.
  unsafe { $body }
 }
 };
}

#[inline]
fn empty_option() -> *mut u8 {
    crate::options::host::empty()
}
#[inline]
fn include_default_ptr() -> *mut i32 {
    crate::highlight_group::include_default().cast_mut()
}
use crate::screen::field;
use crate::screen::load;
#[derive(Clone, Default)]
pub struct SpSyn {
    inc_tag: i32,
    id: i16,
    cont_in_list: Option<IdList>,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SynTime {
    total: u64,
    slowest: u64,
    count: i32,
    matched: i32,
}
impl SynTime {
    fn clear(&mut self) {
        *self = Self::default();
    }
}

#[inline]
fn empty_regex_match() -> crate::regex::Match {
    crate::regex::Match {
        prog: ptr::null_mut(),
        start: [ptr::null_mut(); 10],
        end: [ptr::null_mut(); 10],
        col: 0,
        ic: false,
    }
}

#[inline]
fn empty_multi_match() -> crate::regex::MultiMatch {
    const ZERO_POS: Pos = Pos { line: 0, col: 0 };
    crate::regex::MultiMatch {
        prog: ptr::null_mut(),
        start: [ZERO_POS; 10],
        end: [ZERO_POS; 10],
        col: 0,
        ic: 0,
        maxcol: 0,
    }
}

#[inline]
fn ascii_alpha_prefix(bytes: &[u8]) -> &[u8] {
    let end = bytes
        .iter()
        .position(|b| !b.is_ascii_alphabetic())
        .unwrap_or(bytes.len());
    &bytes[..end]
}
#[derive(Default)]
struct SynStatePool {
    entries: Vec<SynState>,
    target_len: i32,
    allocated: bool,
    last_tick: u64,
}

impl SynStatePool {
    fn free_count(&self) -> i32 {
        (self.target_len - self.entries.len() as i32).max(0)
    }

    fn find_entry(&self, lnum: i32) -> Option<usize> {
        self.entries
            .partition_point(|e| e.lnum <= lnum)
            .checked_sub(1)
    }
}

#[derive(Default)]
struct SynBlockStore {
    patterns: Vec<SynPattern>,
    clusters: Vec<SynCluster>,
    keywords: HashMap<Vec<u8>, Vec<KeywordEntry>>,
    keywords_ic: HashMap<Vec<u8>, Vec<KeywordEntry>>,
    states: SynStatePool,
}

thread_local! {
    static SYN_STORES: RefCell<HashMap<usize, SynBlockStore>> =
        RefCell::new(HashMap::new());
}

#[inline]
fn block_key(block: *const SynBlock) -> usize {
    block as usize
}

fn with_store<R>(key: usize, f: impl FnOnce(&SynBlockStore) -> R) -> Option<R> {
    SYN_STORES.with(|stores| stores.borrow().get(&key).map(f))
}

fn with_store_mut<R>(key: usize, f: impl FnOnce(&mut SynBlockStore) -> R) -> R {
    SYN_STORES.with(|stores| {
        let mut map = stores.borrow_mut();
        let store = map.entry(key).or_default();
        f(store)
    })
}

fn with_patterns<R>(key: usize, f: impl FnOnce(&[SynPattern]) -> R) -> R {
    SYN_STORES.with(|stores| {
        let map = stores.borrow();
        let pats = map.get(&key).map_or(&[][..], |s| s.patterns.as_slice());
        f(pats)
    })
}

fn with_clusters<R>(key: usize, f: impl FnOnce(&[SynCluster]) -> R) -> R {
    SYN_STORES.with(|stores| {
        let map = stores.borrow();
        let clusters = map.get(&key).map_or(&[][..], |s| s.clusters.as_slice());
        f(clusters)
    })
}
#[derive(Clone)]
pub struct SynPattern {
    kind: u8,
    syncing: bool,
    match_id: i16,
    off_flags: i16,
    offsets: [i32; 7],
    flags: i32,
    cchar: i32,
    ic: i32,
    sync_idx: i32,
    line_id: i32,
    start_col: i32,
    cont_list: Option<IdList>,
    next_list: Option<IdList>,
    syn: SpSyn,
    pattern: Option<std::ffi::CString>,
    prog: *mut c_void,
    time: SynTime,
}
impl SynPattern {
    #[inline]
    fn pattern_bytes(&self) -> &[u8] {
        self.pattern
            .as_deref()
            .map_or(&[][..], core::ffi::CStr::to_bytes)
    }

    #[inline]
    fn pattern_cstr_ptr(&self) -> *const u8 {
        self.pattern
            .as_deref()
            .map_or(ptr::null(), |c| c.as_ptr().cast())
    }
}
impl Default for SynPattern {
    #[inline]
    fn default() -> Self {
        Self {
            kind: 0,
            syncing: false,
            match_id: 0,
            off_flags: 0,
            offsets: [0; 7],
            flags: 0,
            cchar: 0,
            ic: 0,
            sync_idx: 0,
            line_id: 0,
            start_col: 0,
            cont_list: None,
            next_list: None,
            syn: SpSyn::default(),
            pattern: None,
            prog: ptr::null_mut(),
            time: SynTime::default(),
        }
    }
}
#[repr(C)]
pub struct SynBlock {
    keywords: HashTable,
    keywords_ic: HashTable,
    error: bool,
    slow: bool,
    ic: i32,
    foldlevel: i32,
    spell: i32,
    patterns: GArray,
    clusters: GArray,
    spell_cluster: i32,
    nospell_cluster: i32,
    containedin: i32,
    sync_flags: i32,
    sync_id: i16,
    sync_minlines: i32,
    sync_maxlines: i32,
    sync_linebreaks: i32,
    linecont_pattern: *mut u8,
    linecont_prog: *mut c_void,
    linecont_time: SynTime,
    linecont_ic: i32,
    topgroup: i32,
    conceal: i32,
    folditems: i32,
    state_array: *mut SynState,
    state_len: i32,
    first: *mut SynState,
    firstfree: *mut SynState,
    free_count: i32,
    check_lnum: i32,
    last_tick: u64,
}
impl SynBlock {
    fn is_present(&self) -> bool {
        self.patterns.len != 0
            || self.clusters.len != 0
            || self.keywords.used > 0
            || self.keywords_ic.used > 0
    }

    #[inline]
    fn default_can_spell(&self) -> bool {
        if self.spell == 0 {
            self.spell_cluster == 0
        } else {
            self.spell == 1
        }
    }
}
#[derive(Clone)]
pub struct StateItem {
    idx: i32,
    id: i32,
    trans_id: i32,
    match_lnum: i32,
    start_col: i32,
    match_end: Pos,
    highlight_start: Pos,
    highlight_end: Pos,
    end_of_end: Pos,
    end_idx: i32,
    ends: i32,
    attr: i32,
    flags: i32,
    seqnr: i32,
    cchar: i32,
    cont_list: ContList,
    next_list: Option<IdList>,
    extmatch: *mut ExtMatch,
}
impl Default for StateItem {
    fn default() -> Self {
        Self {
            idx: 0,
            id: 0,
            trans_id: 0,
            match_lnum: 0,
            start_col: 0,
            match_end: Pos { line: 0, col: 0 },
            highlight_start: Pos { line: 0, col: 0 },
            highlight_end: Pos { line: 0, col: 0 },
            end_of_end: Pos { line: 0, col: 0 },
            end_idx: 0,
            ends: 0,
            attr: 0,
            flags: 0,
            seqnr: 0,
            cchar: 0,
            cont_list: ContList::None,
            next_list: None,
            extmatch: ptr::null_mut(),
        }
    }
}
#[derive(Clone, Copy)]
struct BufState {
    idx: i32,
    flags: i32,
    seqnr: i32,
    cchar: i32,
    extmatch: *mut ExtMatch,
}
impl Default for BufState {
    fn default() -> Self {
        Self {
            idx: 0,
            flags: 0,
            seqnr: 0,
            cchar: 0,
            extmatch: ptr::null_mut(),
        }
    }
}
const FIXED_SAVED_STATE_CAP: usize = 7;

#[derive(Clone)]
enum StateStorage {
    Inline {
        buf: [BufState; FIXED_SAVED_STATE_CAP],
        len: u8,
    },
    Heap(Vec<BufState>),
}

impl Default for StateStorage {
    fn default() -> Self {
        Self::Inline {
            buf: [BufState::default(); FIXED_SAVED_STATE_CAP],
            len: 0,
        }
    }
}

impl StateStorage {
    fn as_slice(&self) -> &[BufState] {
        match self {
            Self::Inline { buf, len } => &buf[..usize::from(*len)],
            Self::Heap(vec) => vec.as_slice(),
        }
    }

    fn clear(&mut self) {
        *self = Self::default();
    }

    fn replace_from<F>(&mut self, items: &[StateItem], mut ref_extmatch: F)
    where
        F: FnMut(*mut ExtMatch) -> *mut ExtMatch,
    {
        if items.len() <= FIXED_SAVED_STATE_CAP {
            let mut buf = [BufState::default(); FIXED_SAVED_STATE_CAP];
            for (dst, si) in buf.iter_mut().zip(items.iter()) {
                *dst = BufState {
                    idx: si.idx,
                    flags: si.flags,
                    seqnr: si.seqnr,
                    cchar: si.cchar,
                    extmatch: ref_extmatch(si.extmatch),
                };
            }
            *self = Self::Inline {
                buf,
                len: items.len() as u8,
            };
        } else {
            let vec = items
                .iter()
                .map(|si| BufState {
                    idx: si.idx,
                    flags: si.flags,
                    seqnr: si.seqnr,
                    cchar: si.cchar,
                    extmatch: ref_extmatch(si.extmatch),
                })
                .collect();
            *self = Self::Heap(vec);
        }
    }
}

pub struct SynState {
    next: *mut SynState,
    lnum: i32,
    storage: StateStorage,
    next_flags: i32,
    next_list: Option<IdList>,
    tick: u64,
    change_lnum: i32,
}

impl Default for SynState {
    fn default() -> Self {
        Self {
            next: ptr::null_mut(),
            lnum: 0,
            storage: StateStorage::default(),
            next_flags: 0,
            next_list: None,
            tick: 0,
            change_lnum: 0,
        }
    }
}

impl SynState {
    fn saved_slice(&self) -> &[BufState] {
        self.storage.as_slice()
    }
}
const HL_TRANSP: i32 = 0x02;
const HL_ONELINE: i32 = 0x04;
const HL_SYNC: i32 = 0x30;
const HL_MATCH: i32 = 0x40;
const HL_KEEPEND: i32 = 0x400;
const HL_FOLD: i32 = 0x2000;
const HL_EXTEND: i32 = 0x4000;
const HL_MATCHCONT: i32 = 0x8000;
const HL_TRANS_CONT: i32 = 0x10000;
const HL_CONCEAL: i32 = 0x20000;
fn syn_set_timeout(tm: *mut u64) {
    syn_hf::set_syn_tm(tm);
}
export!(safe_entry "syn_set_timeout", entry_syn_set_timeout, reovim_syn_set_timeout, syn_set_timeout,(tm:*mut u64)->());
#[inline]
fn syn_id_attr(id: i32) -> i32 {
    // SAFETY: Highlight group table is live on the main editor thread.
    unsafe { reovim_syntax_id_attr(id) }
}

#[inline]
fn syn_ref_extmatch(em: *mut ExtMatch) -> *mut ExtMatch {
    // SAFETY: `em` is null or a valid ref-counted `ExtMatch` on the main editor thread.
    unsafe { crate::regex::reovim_ref_extmatch(em) }
}

#[inline]
fn syn_unref_extmatch(em: *mut ExtMatch) {
    // SAFETY: `em` is null or a valid ref-counted `ExtMatch` owned by syntax state.
    unsafe { crate::regex::reovim_unref_extmatch(em) }
}

#[inline]
fn syn_buf_line_count(buf: *mut c_void) -> i32 {
    // SAFETY: `buf` is null or a live `buf_T` on the main editor thread.
    unsafe { LiveBuffer::from_raw(buf) }.map_or(0, LiveBuffer::line_count)
}

#[inline]
fn syn_set_ext_in(em: *mut ExtMatch) {
    // SAFETY: `ext_in` and `em` are valid on the main editor thread.
    unsafe {
        crate::regex::reovim_unref_extmatch(*crate::regex::ext_in());
        *crate::regex::ext_in() = crate::regex::reovim_ref_extmatch(em);
    }
}

fn syn_extmatch_equal(ic: bool, left: *mut ExtMatch, right: *mut ExtMatch) -> bool {
    if left.is_null() || right.is_null() {
        return false;
    }
    // SAFETY: `left` and `right` are non-null `ExtMatch` pointers with live NUL-terminated matches.
    unsafe {
        for j in 0..10 {
            let a = (*left).matches[j];
            let b = (*right).matches[j];
            if a != b
                && (a.is_null()
                    || b.is_null()
                    || crate::value::mbyte::reovim_mb_strcmp_ic(
                        ic,
                        a,
                        b,
                        1 << 10,
                        utf8proc_decompose_char,
                        strcmp,
                    ) != 0)
            {
                return false;
            }
        }
    }
    true
}

fn syn_foldcase_into<'a>(src: &[u8], dst: &'a mut [u8]) -> &'a [u8] {
    // SAFETY: `src` is valid for `src.len()` bytes and `dst` is writable for `dst.len()` bytes.
    unsafe {
        syn_hf::foldcase(
            src.as_ptr(),
            src.len() as i32,
            dst.as_mut_ptr(),
            dst.len() as i32,
        );
    }
    core::ffi::CStr::from_bytes_until_nul(dst).map_or(dst, core::ffi::CStr::to_bytes)
}

#[inline]
fn syn_translated_msg(msg: &'static core::ffi::CStr) {
    // SAFETY: `msg` is a static NUL-terminated literal passed to translate/msg host.
    unsafe {
        let text = syn_hf::translate(msg.as_ptr().cast());
        crate::message::reovim_msg(text, 0);
    }
}

fn clear_syn_state(p: &mut SynState) {
    for item in p.storage.as_slice() {
        syn_unref_extmatch(item.extmatch);
    }
    p.storage.clear();
    p.next_list = None;
}
fn clear_current_state() {
    let mut items = with_rt_mut(|rt| mem::take(&mut rt.current_state));
    for item in items.drain(..) {
        syn_unref_extmatch(item.extmatch);
    }
    with_rt_mut(|rt| {
        if rt.current_state.capacity() < items.capacity() {
            rt.current_state = items;
        }
    });
}
impl Default for SynRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl SynRuntime {
    pub const fn new() -> Self {
        Self {
            current_attr: 0,
            current_id: 0,
            current_trans_id: 0,
            current_flags: 0,
            current_seqnr: 0,
            current_sub_char: 0,
            keepend_level: -1,
            next_seqnr: 1,
            next_match_col: 0,
            next_match_m_endpos: Pos { line: 0, col: 0 },
            next_match_h_startpos: Pos { line: 0, col: 0 },
            next_match_h_endpos: Pos { line: 0, col: 0 },
            next_match_idx: 0,
            next_match_flags: 0,
            next_match_eos_pos: Pos { line: 0, col: 0 },
            next_match_eoe_pos: Pos { line: 0, col: 0 },
            next_match_end_idx: 0,
            next_match_extmatch: ptr::null_mut(),
            current_lnum: 0,
            current_col: 0,
            current_state_stored: false,
            current_finished: false,
            current_state: Vec::new(),
            current_state_valid: false,
            current_next_list: None,
            current_next_flags: 0,
            current_line_id: 0,
            syn_win: ptr::null_mut(),
            syn_buf: ptr::null_mut(),
            syn_block: ptr::null_mut(),
        }
    }

    fn invalidate_fields(&mut self) {
        self.current_state_valid = false;
        self.current_next_list = None;
        self.keepend_level = -1;
        self.next_match_idx = -1;
        self.next_match_end_idx = 0;
        self.current_state_stored = false;
    }

    fn pop_state_bookkeeping_after_pop(&mut self) {
        self.next_match_idx = -1;
        if self.keepend_level >= self.current_state.len() as i32 {
            self.keepend_level = -1;
        }
    }

    fn pop_state_bookkeeping(&mut self) {
        self.current_state.pop();
        self.pop_state_bookkeeping_after_pop();
    }
}
fn invalidate_current_state() {
    clear_current_state();
    with_rt_mut(|rt| rt.invalidate_fields());
}
fn validate_current_state() {
    with_rt_mut(|rt| rt.current_state_valid = true);
}
const CHARTAB_LEN: usize = 32;

/// Pure Safe Rust helper that saves the current 32-byte buffer chartab and installs the
/// syntax block's chartab in its place.
fn swap_chartab(
    buf_chartab: &mut [u8; CHARTAB_LEN],
    block_chartab: &[u8; CHARTAB_LEN],
) -> [u8; CHARTAB_LEN] {
    let saved = *buf_chartab;
    *buf_chartab = *block_chartab;
    saved
}

/// Pure Safe Rust target pool length calculation for `syn_stack_alloc`.
fn syn_stack_target_len(buf_lines: i32, screen_rows: i32) -> i32 {
    ((buf_lines + buf_lines / 2) / 16 + screen_rows * 2).clamp(150, 1000)
}

/// Pure Safe Rust slice shift removing `patterns[index]` and adjusting `HL_SYNC` indices.
/// Returns the new slice length (`patterns.len() - 1`).
/// Pure Safe Rust helper computing the next search column after a syntax `skip` match.
fn advance_skip_column(column: i32, pos_col: i32, match_end_col: i32, line_len: i32) -> i32 {
    if pos_col <= column {
        column + 1
    } else if pos_col <= match_end_col {
        pos_col
    } else {
        match_end_col.max(pos_col.min(line_len))
    }
}

fn remove_pattern_at_slice(patterns: &mut [SynPattern], index: usize) -> usize {
    debug_assert!(index < patterns.len());
    patterns[index..].rotate_left(1);
    let new_len = patterns.len() - 1;
    adjust_sync_indices_on_remove(&mut patterns[..new_len], index as i32);
    new_len
}

/// Pure Safe Rust match-offset base selection for `syn_apply_match_offset`.
/// Returns `(line, col, char_offset)` before line clamping and character stepping.
fn resolve_match_offset_base(
    m: &crate::regex::MultiMatch,
    pat: &SynPattern,
    index: i32,
    extra: i32,
    is_start: bool,
) -> (i32, i32, i32) {
    let bit = if is_start { index + 7 } else { index };
    let use_alt = i32::from(pat.off_flags) & (1 << bit) != 0;
    let offset = pat.offsets[index as usize] + if use_alt { extra } else { 0 };
    if is_start == use_alt {
        (m.end[0].line, m.end[0].col, offset)
    } else {
        (m.start[0].line, m.start[0].col, offset)
    }
}

/// Pure Safe Rust character-offset stepper over a line byte slice for `syn_apply_match_offset`.
fn step_line_by_chars(
    line_len: usize,
    start_col: usize,
    char_offset: i32,
    mut advance_at: impl FnMut(usize) -> usize,
    mut prev_step_at: impl FnMut(usize) -> usize,
) -> usize {
    let mut col = start_col.min(line_len);
    if char_offset > 0 {
        let mut remaining = char_offset;
        while remaining > 0 && col < line_len {
            remaining -= 1;
            let step = advance_at(col).max(1);
            col = (col + step).min(line_len);
        }
    } else if char_offset < 0 {
        let mut remaining = char_offset;
        while remaining < 0 && col > 0 {
            remaining += 1;
            let step = prev_step_at(col).max(1);
            col = col.saturating_sub(step);
        }
    }
    col
}

/// RAII guard that installs the active window's syntax `b_chartab` onto `syn_buf` and restores
/// the previous 32-byte buffer chartab on drop (replacing manual `MaybeUninit<[u8; 32]>` +
/// `save_chartab`/`restore_chartab` raw `ptr::copy` pairs).
struct ChartabGuard {
    saved: Option<[u8; CHARTAB_LEN]>,
}

impl ChartabGuard {
    fn install() -> Self {
        let (syn_block, syn_win, syn_buf) = with_rt(|rt| (rt.syn_block, rt.syn_win, rt.syn_buf));
        // SAFETY: `syn_block`, `syn_win`, and `syn_buf` are live during active syntax matching.
        unsafe {
            if load::<*mut u8>(syn_block.cast(), syn_hf::block_isk()) == empty_option() {
                return Self { saved: None };
            }
            let buf_tab = &mut *field::<[u8; CHARTAB_LEN]>(syn_buf, buf::CHARTAB.offset());
            let block = LiveWindow::from_raw(syn_win)
                .map_or(ptr::null_mut(), |w| w.read(win::SYNTAX).cast::<SynBlock>());
            let block_tab = &*field::<[u8; CHARTAB_LEN]>(block.cast(), syn_hf::block_chartab());
            Self {
                saved: Some(swap_chartab(buf_tab, block_tab)),
            }
        }
    }
}

impl Drop for ChartabGuard {
    fn drop(&mut self) {
        if let Some(saved) = self.saved {
            let (syn_win, syn_buf) = with_rt(|rt| (rt.syn_win, rt.syn_buf));
            // SAFETY: `syn_win` and `syn_buf` remain live until `ChartabGuard` drops.
            unsafe {
                let block = LiveWindow::from_raw(syn_win)
                    .map_or(ptr::null_mut(), |w| w.read(win::SYNTAX).cast::<SynBlock>());
                if load::<*mut u8>(block.cast(), syn_hf::block_isk()) != empty_option() {
                    let buf_tab = &mut *field::<[u8; CHARTAB_LEN]>(syn_buf, buf::CHARTAB.offset());
                    *buf_tab = saved;
                }
            }
        }
    }
}
fn syn_stack_free_block(block: &mut SynBlock) {
    // Always invalidate cached runtime state for `block` (even if the state pool was not yet
    // allocated) so stale `StateItem.idx` or dangling `syn_block` pointers never survive
    // `:syntax clear`, `:syntax match/region/cluster/sync`, or `reset_synblock`.
    if with_rt(|rt| rt.syn_block == ptr::from_mut(block)) {
        invalidate_current_state();
        with_rt_mut(|rt| rt.syn_block = ptr::null_mut());
    }
    let key = block_key(block);
    let freed = SYN_STORES.with(|stores| {
        let mut map = stores.borrow_mut();
        let Some(store) = map.get_mut(&key) else {
            return Vec::new();
        };
        store.states.allocated = false;
        store.states.target_len = 0;
        let entries = mem::take(&mut store.states.entries);
        if store.patterns.is_empty()
            && store.clusters.is_empty()
            && store.keywords.is_empty()
            && store.keywords_ic.is_empty()
        {
            map.remove(&key);
        }
        entries
    });
    for mut entry in freed {
        clear_syn_state(&mut entry);
    }
    block.state_array = ptr::null_mut();
    block.first = ptr::null_mut();
    block.firstfree = ptr::null_mut();
    block.state_len = 0;
    block.free_count = 0;
}
fn syn_stack_free_all(block: &mut SynBlock) {
    syn_stack_free_block(block);
    let block_ptr: *mut SynBlock = block;
    for window in crate::value::window::host::windows_live_iter() {
        if window.read(win::SYNTAX).cast::<SynBlock>() == block_ptr
            && syn_hf::fold_syntax(window.as_ptr())
        {
            // SAFETY: `window` is live on the main editor thread and uses syntax folding.
            unsafe { syn_hf::fold_update(window.as_ptr()) };
        }
    }
}
export!(entry_body "syn_stack_free_all", entry_syn_stack_free_all, reovim_syn_stack_free_all, (block:*mut SynBlock)->(), syn_stack_free_all(&mut *block));
fn syn_stack_find_entry(lnum: i32) -> Option<usize> {
    let key = with_rt(|rt| block_key(rt.syn_block));
    with_store(key, |store| store.states.find_entry(lnum)).flatten()
}
/// Pure Safe Rust line-shift calculation for a single `SynState` entry after buffer edits.
/// Returns `None` if the entry falls within the invalidated region and should be freed,
/// or `Some((new_lnum, new_change_lnum))` if it survives.
fn syn_stack_apply_changes_entry(
    lnum: i32,
    mut change_lnum: i32,
    sync_linebreaks: i32,
    mod_top: i32,
    mod_bot: i32,
    mod_xlines: i32,
) -> Option<(i32, i32)> {
    if lnum + sync_linebreaks <= mod_top {
        return Some((lnum, change_lnum));
    }
    let n = lnum + mod_xlines;
    if n <= mod_bot {
        return None;
    }
    if change_lnum != 0 && change_lnum > mod_top {
        if change_lnum + mod_xlines > mod_top {
            change_lnum += mod_xlines;
        } else {
            change_lnum = mod_top;
        }
    }
    if change_lnum == 0 || change_lnum < mod_bot {
        change_lnum = mod_bot;
    }
    Some((n, change_lnum))
}
fn syn_stack_apply_changes_block(key: usize, sync_linebreaks: i32, buffer: LiveBuffer<'_>) {
    let mod_top = buffer.read(buf::MOD_TOP);
    let mod_bot = buffer.read(buf::MOD_BOT);
    let mod_xlines = buffer.read(buf::MOD_XLINES);
    let mut freed = Vec::new();
    SYN_STORES.with(|stores| {
        let mut map = stores.borrow_mut();
        let Some(store) = map.get_mut(&key) else {
            return;
        };
        let entries = &mut store.states.entries;
        let mut write = 0usize;
        for read in 0..entries.len() {
            match syn_stack_apply_changes_entry(
                entries[read].lnum,
                entries[read].change_lnum,
                sync_linebreaks,
                mod_top,
                mod_bot,
                mod_xlines,
            ) {
                None => {
                    freed.push(mem::take(&mut entries[read]));
                }
                Some((new_lnum, new_change_lnum)) => {
                    entries[read].lnum = new_lnum;
                    entries[read].change_lnum = new_change_lnum;
                    if write != read {
                        entries.swap(write, read);
                    }
                    write += 1;
                }
            }
        }
        entries.truncate(write);
    });
    for mut entry in freed {
        clear_syn_state(&mut entry);
    }
}
fn syn_stack_apply_changes(buffer: LiveBuffer<'_>) {
    let buf_block = buffer.field_ptr(buf::SYNBLOCK).cast::<SynBlock>();
    let buf_sync_linebreaks = buffer.read(buf::SYN_SYNC_LINEBREAKS);
    syn_stack_apply_changes_block(block_key(buf_block), buf_sync_linebreaks, buffer);
    for window in crate::value::window::host::windows_live_iter() {
        if window.buffer().map_or(ptr::null_mut(), LiveBuffer::as_ptr) == buffer.as_ptr() {
            let win_block = window.read(win::SYNTAX).cast::<SynBlock>();
            if win_block != buf_block && !win_block.is_null() {
                // SAFETY: `win_block` points to a live window-private `SynBlock`.
                let win_sync_linebreaks = unsafe { (*win_block).sync_linebreaks };
                syn_stack_apply_changes_block(block_key(win_block), win_sync_linebreaks, buffer);
            }
        }
    }
}
export!(entry_body "syn_stack_apply_changes", entry_syn_stack_apply_changes, reovim_syn_stack_apply_changes, (buffer:*mut c_void)->(), if let Some(live_buf) = LiveBuffer::from_raw(buffer) { syn_stack_apply_changes(live_buf); });
fn syn_stack_cleanup(key: usize, buf_lines: i32) -> bool {
    let rows = syn_hf::rows();
    let mut freed = Vec::new();
    let removed = SYN_STORES.with(|stores| {
        let mut map = stores.borrow_mut();
        let Some(store) = map.get_mut(&key) else {
            return false;
        };
        let pool = &mut store.states;
        if pool.entries.is_empty() {
            return false;
        }
        let distance = if pool.target_len <= rows {
            999999
        } else {
            buf_lines / (pool.target_len - rows) + 1
        };
        let mut tick = pool.last_tick;
        let mut above = false;
        for pair in pool.entries.windows(2) {
            let (previous, p) = (&pair[0], &pair[1]);
            if previous.lnum + distance > p.lnum {
                if p.tick > pool.last_tick {
                    if !above || p.tick < tick {
                        tick = p.tick;
                    }
                    above = true;
                } else if !above && p.tick < tick {
                    tick = p.tick;
                }
            }
        }
        let mut removed = false;
        let mut write = 1usize;
        for read in 1..pool.entries.len() {
            if pool.entries[read].tick == tick
                && pool.entries[write - 1].lnum + distance > pool.entries[read].lnum
            {
                freed.push(mem::take(&mut pool.entries[read]));
                removed = true;
            } else {
                if write != read {
                    pool.entries.swap(write, read);
                }
                write += 1;
            }
        }
        pool.entries.truncate(write);
        removed
    });
    for mut entry in freed {
        clear_syn_state(&mut entry);
    }
    removed
}
fn syn_stack_alloc(key: usize, buf_lines: i32) {
    let rows = syn_hf::rows();
    let mut len = (buf_lines / 16 + rows * 2).clamp(150, 1000);
    let already_sized = with_store(key, |store| {
        store.states.allocated
            && store.states.target_len <= len * 2
            && store.states.target_len >= len
    })
    .unwrap_or(false);
    if already_sized {
        return;
    }
    len = syn_stack_target_len(buf_lines, rows);
    let allocated = with_store(key, |store| store.states.allocated).unwrap_or(false);
    if allocated {
        while with_store(key, |s| s.states.entries.len() as i32 + 2 > len).unwrap_or(false)
            && syn_stack_cleanup(key, buf_lines)
        {}
        let used = with_store(key, |s| s.states.entries.len() as i32).unwrap_or(0);
        len = len.max(used + 2);
    }
    with_store_mut(key, |store| {
        store.states.target_len = len;
        store.states.allocated = true;
    });
}
fn store_current_state() -> Option<i32> {
    let (lnum, syn_block, syn_buf) = with_rt(|rt| (rt.current_lnum, rt.syn_block, rt.syn_buf));
    let key = block_key(syn_block);
    let mut state_idx = syn_stack_find_entry(lnum);
    let i = with_rt(|rt| {
        let mut idx = rt.current_state.len() as i32 - 1;
        while idx >= 0 {
            let si = &rt.current_state[idx as usize];
            if si.highlight_start.line >= lnum
                || si.match_end.line >= lnum
                || si.highlight_end.line >= lnum
                || (si.end_idx != 0 && si.end_of_end.line >= lnum)
            {
                break;
            }
            idx -= 1;
        }
        idx
    });
    let mut stored_lnum = None;
    if i >= 0 {
        if let Some(idx) = state_idx {
            let mut removed = SYN_STORES.with(|stores| {
                let mut map = stores.borrow_mut();
                map.get_mut(&key)
                    .filter(|s| idx < s.states.entries.len())
                    .map(|s| s.states.entries.remove(idx))
            });
            if let Some(ref mut state) = removed {
                clear_syn_state(state);
            }
        }
    } else {
        let need_insert = with_store(key, |s| {
            state_idx.is_none_or(|idx| s.states.entries[idx].lnum != lnum)
        })
        .unwrap_or(true);
        if need_insert {
            if with_store(key, |s| s.states.free_count() == 0).unwrap_or(true) {
                let buf_lines = syn_buf_line_count(syn_buf);
                syn_stack_cleanup(key, buf_lines);
                state_idx = syn_stack_find_entry(lnum);
            }
            state_idx = with_store_mut(key, |s| {
                if s.states.free_count() == 0 {
                    None
                } else {
                    let insert_pos = state_idx.map_or(0, |idx| idx + 1);
                    let entry = SynState {
                        lnum,
                        ..SynState::default()
                    };
                    s.states.entries.insert(insert_pos, entry);
                    Some(insert_pos)
                }
            });
        }
        if let Some(idx) = state_idx {
            let mut prev_state = with_store_mut(key, |s| mem::take(&mut s.states.entries[idx]));
            clear_syn_state(&mut prev_state);
            let tick = syn_hf::display_tick();
            with_rt(|rt| {
                prev_state
                    .storage
                    .replace_from(&rt.current_state, syn_ref_extmatch);
                prev_state.next_flags = rt.current_next_flags;
                prev_state.next_list = rt.current_next_list.clone();
            });
            prev_state.lnum = lnum;
            prev_state.tick = tick;
            prev_state.change_lnum = 0;
            with_store_mut(key, |s| {
                s.states.entries[idx] = prev_state;
            });
            stored_lnum = Some(lnum);
        }
    }
    with_rt_mut(|rt| rt.current_state_stored = true);
    stored_lnum
}
fn load_current_state_from_store(patterns: &[SynPattern], from: &SynState) {
    clear_current_state();
    validate_current_state();
    let saved_items = from.saved_slice();
    with_rt_mut(|rt| {
        rt.keepend_level = -1;
        if !saved_items.is_empty() {
            rt.current_state
                .resize_with(saved_items.len(), StateItem::default);
            for (i, source) in saved_items.iter().enumerate() {
                let si = &mut rt.current_state[i];
                si.idx = source.idx;
                si.flags = source.flags;
                si.seqnr = source.seqnr;
                si.cchar = source.cchar;
                si.extmatch = syn_ref_extmatch(source.extmatch);
                if rt.keepend_level < 0 && si.flags & HL_KEEPEND != 0 {
                    rt.keepend_level = i as i32;
                }
                si.ends = 0;
                si.match_lnum = 0;
                si.next_list = if si.idx >= 0 {
                    patterns[si.idx as usize].next_list.clone()
                } else {
                    None
                };
                update_si_attr_in(&mut rt.current_state, patterns, i, syn_id_attr);
            }
        }
        rt.current_next_list = from.next_list.clone();
        rt.current_next_flags = from.next_flags;
        rt.current_lnum = from.lnum;
    });
}
fn syn_stack_equal_slices(
    saved_items: &[BufState],
    current_items: &[StateItem],
    saved_next: Option<&IdList>,
    current_next: Option<&IdList>,
    mut extmatch_eq: impl FnMut(i32, *mut ExtMatch, *mut ExtMatch) -> bool,
) -> bool {
    if saved_items.len() != current_items.len() || !id_list_opt_ptr_eq(saved_next, current_next) {
        return false;
    }
    for (source, si) in saved_items.iter().zip(current_items.iter()).rev() {
        if source.idx != si.idx {
            return false;
        }
        if source.extmatch != si.extmatch && !extmatch_eq(si.idx, source.extmatch, si.extmatch) {
            return false;
        }
    }
    true
}
fn syntax_end_parsing(window: LiveWindow<'_>, lnum: i32) {
    let syn_block = with_rt(|rt| rt.syn_block);
    if syn_block != window.read(win::SYNTAX).cast() {
        return;
    }
    let key = block_key(syn_block);
    SYN_STORES.with(|stores| {
        let mut map = stores.borrow_mut();
        let Some(store) = map.get_mut(&key) else {
            return;
        };
        if let Some(idx) = store.states.find_entry(lnum) {
            let target_idx = if store.states.entries[idx].lnum < lnum {
                idx + 1
            } else {
                idx
            };
            if let Some(entry) = store.states.entries.get_mut(target_idx)
                && entry.change_lnum != 0
            {
                entry.change_lnum = lnum;
            }
        }
    });
}
export!(entry_body "syntax_end_parsing", entry_syntax_end_parsing, reovim_syntax_end_parsing, (window:*mut c_void,lnum:i32)->(), if let Some(live_win) = LiveWindow::from_raw(window) { syntax_end_parsing(live_win, lnum); });
fn syntax_check_changed(lnum: i32) -> bool {
    let mut changed = true;
    let (valid, cur_lnum, syn_block) =
        with_rt(|rt| (rt.current_state_valid, rt.current_lnum, rt.syn_block));
    let key = block_key(syn_block);
    if valid && lnum == cur_lnum + 1 {
        let has_exact = syn_stack_find_entry(lnum)
            .and_then(|idx| with_store(key, |s| s.states.entries[idx].lnum == lnum))
            .unwrap_or(false);
        if has_exact {
            syn_finish_line(false);
            let equal = with_store(key, |store| {
                let Some(idx) = store.states.find_entry(lnum) else {
                    return false;
                };
                let state = &store.states.entries[idx];
                if state.lnum != lnum {
                    return false;
                }
                with_rt(|rt| {
                    syn_stack_equal_slices(
                        state.saved_slice(),
                        rt.current_state.as_slice(),
                        state.next_list.as_ref(),
                        rt.current_next_list.as_ref(),
                        |pat_idx, left, right| {
                            syn_extmatch_equal(
                                store.patterns[pat_idx as usize].ic != 0,
                                left,
                                right,
                            )
                        },
                    )
                })
            })
            .unwrap_or(false);
            if equal {
                changed = false;
            }
            with_rt_mut(|rt| rt.current_lnum += 1);
            store_current_state();
        }
    }
    changed
}
export!(safe_entry "syntax_check_changed", entry_syntax_check_changed, reovim_syntax_check_changed, syntax_check_changed,(lnum:i32)->bool);
fn update_si_attr_in(
    items: &mut [StateItem],
    patterns: &[SynPattern],
    index: usize,
    id_to_attr: impl FnOnce(i32) -> i32,
) {
    let idx = items[index].idx;
    if idx < 0 {
        return;
    }
    let pat = &patterns[idx as usize];
    let is_match = items[index].flags & HL_MATCH != 0;
    let id = if is_match {
        i32::from(pat.match_id)
    } else {
        i32::from(pat.syn.id)
    };
    let attr = id_to_attr(id);
    let cont_list = if is_match {
        ContList::None
    } else {
        ContList::from_opt(pat.cont_list.clone())
    };
    items[index].id = id;
    items[index].attr = attr;
    items[index].trans_id = id;
    items[index].cont_list = cont_list;
    if pat.flags & HL_TRANSP != 0 && !is_match {
        if index == 0 {
            items[index].attr = 0;
            items[index].trans_id = 0;
            if items[index].cont_list.is_none() {
                items[index].cont_list = ContList::AllNonContained;
            }
        } else {
            let (outer_attr, outer_trans_id, outer_cont_list) = {
                let outer = &items[index - 1];
                (outer.attr, outer.trans_id, outer.cont_list.clone())
            };
            items[index].attr = outer_attr;
            items[index].trans_id = outer_trans_id;
            if items[index].cont_list.is_none() {
                items[index].flags |= HL_TRANS_CONT;
                items[index].cont_list = outer_cont_list;
            }
        }
    }
}
fn clamp_pos(pos: &mut Pos, limit: Pos) {
    if pos.line > limit.line {
        *pos = limit;
    } else if pos.line == limit.line && pos.col > limit.col {
        pos.col = limit.col;
    }
}
fn clamp_pos_zero(pos: &mut Pos, limit: Pos) {
    if pos.line == 0 {
        *pos = limit;
    } else {
        clamp_pos(pos, limit);
    }
}
fn check_keepend_slice(items: &mut [StateItem], keepend_level: i32) {
    if keepend_level < 0 || items.is_empty() {
        return;
    }
    let level = keepend_level as usize;
    let mut i = items.len() - 1;
    while i > level {
        if items[i].flags & HL_EXTEND != 0 {
            break;
        }
        i -= 1;
    }
    let mut max = Pos { line: 0, col: 0 };
    let mut highlight = Pos { line: 0, col: 0 };
    for si in &mut items[i..] {
        if max.line != 0 {
            clamp_pos_zero(&mut si.match_end, max);
            clamp_pos_zero(&mut si.highlight_end, highlight);
            clamp_pos_zero(&mut si.end_of_end, max);
            si.ends = 1;
        }
        if si.ends != 0 && si.flags & HL_KEEPEND != 0 {
            if max.line == 0 || (max.line, max.col) > (si.match_end.line, si.match_end.col) {
                max = si.match_end;
            }
            if highlight.line == 0
                || (highlight.line, highlight.col) > (si.highlight_end.line, si.highlight_end.col)
            {
                highlight = si.highlight_end;
            }
        }
    }
}
struct EndPosTarget<'a> {
    match_end: &'a mut Pos,
    highlight_end: &'a mut Pos,
    flags: &'a mut i32,
    end_end: &'a mut Pos,
    end_index: &'a mut i32,
}

fn update_si_end(si: &mut StateItem, startcol: i32, force: bool) {
    let (current_lnum, syn_block, syn_buf) =
        with_rt(|rt| (rt.current_lnum, rt.syn_block, rt.syn_buf));
    if si.idx < 0 || (!force && si.match_end.line >= current_lnum) {
        return;
    }
    let mut highlight = Pos { line: 0, col: 0 };
    let mut end_end = Pos { line: 0, col: 0 };
    let mut end_index = 0;
    let start = Pos {
        line: current_lnum,
        col: startcol,
    };
    let mut end = Pos { line: 0, col: 0 };
    find_endpos(
        si.idx,
        &start,
        EndPosTarget {
            match_end: &mut end,
            highlight_end: &mut highlight,
            flags: &mut si.flags,
            end_end: &mut end_end,
            end_index: &mut end_index,
        },
        si.extmatch,
    );
    if end.line == 0 {
        let oneline = with_patterns(block_key(syn_block), |pats| {
            pats[si.idx as usize].flags & HL_ONELINE != 0
        });
        if oneline {
            si.ends = 1;
            si.match_end.line = current_lnum;
            si.match_end.col = syn_line_bytes(syn_buf, current_lnum).len() as i32;
        } else {
            si.ends = 0;
            si.match_end.line = 0;
        }
        si.highlight_end = si.match_end;
    } else {
        si.match_end = end;
        si.highlight_end = highlight;
        si.end_of_end = end_end;
        si.ends = 1;
        si.end_idx = end_index;
    }
}
fn push_current_state(index: i32) {
    with_rt_mut(|rt| {
        rt.current_state.push(StateItem {
            idx: index,
            ..StateItem::default()
        });
    });
}
fn pop_current_state() {
    let popped = with_rt_mut(|rt| {
        let last = rt.current_state.pop();
        rt.pop_state_bookkeeping_after_pop();
        last
    });
    if let Some(last) = popped {
        syn_unref_extmatch(last.extmatch);
    }
}
fn syn_update_ends(start_of_line: bool) {
    if start_of_line {
        let key = with_rt(|rt| block_key(rt.syn_block));
        with_patterns(key, |patterns| {
            with_rt_mut(|rt| {
                let current_lnum = rt.current_lnum;
                for si in &mut rt.current_state {
                    if si.idx >= 0
                        && patterns[si.idx as usize].kind == 1
                        && si.match_end.line < current_lnum
                    {
                        si.flags |= HL_MATCHCONT;
                        si.match_end = Pos { line: 0, col: 0 };
                        si.highlight_end = si.match_end;
                        si.ends = 1;
                    }
                }
            });
        });
    }
    let mut i = with_rt(|rt| {
        let mut idx = rt.current_state.len() as i32 - 1;
        if rt.keepend_level >= 0 {
            while idx > rt.keepend_level {
                if rt.current_state[idx as usize].flags & HL_EXTEND != 0 {
                    break;
                }
                idx -= 1;
            }
        }
        idx
    });
    let mut seen_keepend = false;
    while let Some((len, mut si, current_lnum, current_col)) = with_rt(|rt| {
        if i < 0 || (i as usize) >= rt.current_state.len() {
            return None;
        }
        Some((
            rt.current_state.len() as i32,
            rt.current_state[i as usize].clone(),
            rt.current_lnum,
            rt.current_col,
        ))
    }) {
        if si.flags & HL_KEEPEND != 0
            || (seen_keepend && !start_of_line)
            || (i == len - 1 && start_of_line)
        {
            let si_flags = si.flags;
            si.highlight_start = Pos {
                line: current_lnum,
                col: 0,
            };
            if si_flags & HL_MATCHCONT == 0 {
                update_si_end(&mut si, current_col, !start_of_line);
            }
            with_rt_mut(|rt| {
                if let Some(slot) = rt.current_state.get_mut(i as usize) {
                    *slot = si;
                }
            });
            if !start_of_line && si_flags & HL_KEEPEND != 0 {
                seen_keepend = true;
            }
        }
        i += 1;
    }
    with_rt_mut(|rt| {
        check_keepend_slice(&mut rt.current_state, rt.keepend_level);
    });
}
fn syn_start_line() {
    let has_state = with_rt_mut(|rt| {
        rt.current_finished = false;
        rt.current_col = 0;
        !rt.current_state.is_empty()
    });
    if has_state {
        syn_update_ends(true);
        check_state_ends();
    }
    with_rt_mut(|rt| {
        rt.next_match_idx = -1;
        rt.current_line_id = rt.current_line_id.wrapping_add(1);
        rt.next_seqnr = 1;
    });
}
/// Reads a buffer line as a safe byte slice from the main editor thread.
#[inline]
fn syn_line_bytes<'a>(buf: *mut c_void, lnum: i32) -> &'a [u8] {
    // SAFETY: `buf` is a live `buf_T` on the main editor thread and `reovim_ml_get_buf`
    // returns a valid NUL-terminated buffer line of at least `line_len` bytes.
    unsafe {
        let base = syn_hf::line(buf, lnum);
        let len = syn_hf::line_len(buf, lnum).max(0) as usize;
        if base.is_null() || len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(base, len)
        }
    }
}

/// Returns the byte at `col` on `lnum`, or `0` at or past end-of-line.
#[inline]
fn syn_line_byte_at(buf: *mut c_void, lnum: i32, col: i32) -> u8 {
    usize::try_from(col)
        .ok()
        .and_then(|idx| syn_line_bytes(buf, lnum).get(idx).copied())
        .unwrap_or(0)
}

fn syn_finish_line(syncing: bool) -> bool {
    while !with_rt(|rt| rt.current_finished) {
        syn_current_attr(syncing, false, None, false);
        if syncing && !with_rt(|rt| rt.current_state.is_empty()) {
            let (si_idx, syn_block, syn_buf, lnum, old_col) = with_rt(|rt| {
                (
                    rt.current_state.last().map_or(-1, |si| si.idx),
                    rt.syn_block,
                    rt.syn_buf,
                    rt.current_lnum,
                    rt.current_col,
                )
            });
            if si_idx >= 0
                && with_patterns(block_key(syn_block), |pats| {
                    pats[si_idx as usize].flags & HL_SYNC != 0
                })
            {
                return true;
            }
            if syn_line_byte_at(syn_buf, lnum, old_col) != 0 {
                with_rt_mut(|rt| rt.current_col += 1);
            }
            check_state_ends();
            with_rt_mut(|rt| rt.current_col = old_col);
        }
        with_rt_mut(|rt| rt.current_col += 1);
    }
    false
}
fn get_syntax_attr(column: i32, mut can_spell: Option<&mut bool>, keep_state: bool) -> i32 {
    let (syn_block, syn_buf) = with_rt(|rt| (rt.syn_block, rt.syn_buf));
    let mut attr = 0;
    // SAFETY: `syn_block` and `syn_buf` point to live `SynBlock` / `buf_T` on the main thread.
    unsafe {
        if let Some(spell) = can_spell.as_deref_mut() {
            *spell = (*syn_block).default_can_spell();
        }
        if !with_store(block_key(syn_block), |s| s.states.allocated).unwrap_or(false) {
            return 0;
        }
        let maximum = load::<i64>(syn_buf, syn_hf::buf_smc());
        if maximum > 0 && column >= maximum as i32 {
            clear_current_state();
            with_rt_mut(|rt| {
                rt.current_id = 0;
                rt.current_trans_id = 0;
                rt.current_flags = 0;
                rt.current_seqnr = 0;
            });
            return 0;
        }
    }
    if !with_rt(|rt| rt.current_state_valid) {
        validate_current_state();
    }
    loop {
        let cur_col = with_rt(|rt| rt.current_col);
        if cur_col > column {
            break;
        }
        attr = syn_current_attr(
            false,
            true,
            can_spell.as_deref_mut(),
            cur_col == column && keep_state,
        );
        with_rt_mut(|rt| rt.current_col += 1);
    }
    attr
}
export!(entry_keep_body "get_syntax_attr", entry_get_syntax_attr, reovim_get_syntax_attr, (column:i32,can_spell:*mut bool,keep_state:bool)->i32, get_syntax_attr(column, can_spell.as_mut(), keep_state));
fn did_match_already_in(
    items: &[StateItem],
    current_lnum: i32,
    current_col: i32,
    matched_ids: &[i32],
    index: i32,
) -> bool {
    items
        .iter()
        .rev()
        .any(|si| si.start_col == current_col && si.match_lnum == current_lnum && si.idx == index)
        || matched_ids.iter().rev().any(|&id| id == index)
}
fn syn_get_id(
    window: &mut LiveWindowMut<'_>,
    line: i32,
    column: i32,
    trans: i32,
    spell: Option<&mut bool>,
    keep: i32,
) -> i32 {
    let win_ptr = window.as_ptr();
    let (syn_win, syn_buf, current_lnum, current_col) =
        with_rt(|rt| (rt.syn_win, rt.syn_buf, rt.current_lnum, rt.current_col));
    let win_buf = window
        .as_ref()
        .buffer()
        .map_or(ptr::null_mut(), LiveBuffer::as_ptr);
    if win_ptr != syn_win || win_buf != syn_buf || line != current_lnum || column < current_col {
        syntax_start(window, line);
    } else if column > current_col {
        with_rt_mut(|rt| rt.next_match_idx = -1);
    }
    get_syntax_attr(column, spell, keep != 0);
    with_rt(|rt| {
        if trans != 0 {
            rt.current_trans_id
        } else {
            rt.current_id
        }
    })
}
export!(entry_body "syn_get_id", entry_syn_get_id, reovim_syn_get_id, (window:*mut c_void,line:i32,column:i32,trans:i32,spell:*mut bool,keep:i32)->i32, LiveWindowMut::from_raw(window).map_or(0, |mut w| syn_get_id(&mut w, line, column, trans, spell.as_mut(), keep)));
fn get_syntax_info(sequence: &mut i32) -> i32 {
    with_rt(|rt| {
        *sequence = rt.current_seqnr;
        rt.current_flags
    })
}
export!(entry_keep_body "get_syntax_info", entry_get_syntax_info, reovim_get_syntax_info, (sequence:*mut i32)->i32, get_syntax_info(&mut *sequence));
fn syn_get_concealed_id(window: &mut LiveWindowMut<'_>, line: i32, column: i32) -> i32 {
    syn_get_id(window, line, column, 0, None, 0);
    let mut sequence = 0;
    if get_syntax_info(&mut sequence) & HL_CONCEAL != 0 {
        sequence
    } else {
        0
    }
}
export!(entry_body "syn_get_concealed_id", entry_syn_get_concealed_id, reovim_syn_get_concealed_id, (window:*mut c_void,line:i32,column:i32)->i32, LiveWindowMut::from_raw(window).map_or(0, |mut w| syn_get_concealed_id(&mut w, line, column)));
fn syn_get_stack_item(index: i32) -> i32 {
    let id = with_rt(|rt| {
        (index >= 0)
            .then(|| rt.current_state.get(index as usize).map(|si| si.id))
            .flatten()
    });
    if let Some(id) = id {
        id
    } else {
        invalidate_current_state();
        with_rt_mut(|rt| rt.current_col = i32::MAX);
        -1
    }
}
export!(safe_entry "syn_get_stack_item", entry_syn_get_stack_item, reovim_syn_get_stack_item, syn_get_stack_item,(index:i32)->i32);
fn cur_foldlevel(items: &[StateItem]) -> i32 {
    items.iter().filter(|si| si.flags & HL_FOLD != 0).count() as i32
}
fn syn_get_foldlevel(window: &mut LiveWindowMut<'_>, line: i32) -> i32 {
    // SAFETY: `window`'s `w_s` points to a live `SynBlock` on the main editor thread.
    unsafe {
        let block = window.read(win::SYNTAX).cast::<SynBlock>();
        let mut level = 0;
        if (*block).folditems != 0 && !(*block).error && !(*block).slow {
            syntax_start(window, line);
            level = with_rt(|rt| cur_foldlevel(&rt.current_state));
            if (*window.read(win::SYNTAX).cast::<SynBlock>()).foldlevel == 1 {
                let mut low = level;
                while !with_rt(|rt| rt.current_finished) {
                    syn_current_attr(false, false, None, false);
                    let current = with_rt(|rt| cur_foldlevel(&rt.current_state));
                    if current < low {
                        low = current;
                    } else if current > low {
                        level = low;
                    }
                    with_rt_mut(|rt| rt.current_col += 1);
                }
            }
        }
        let maximum = window.read(win::FOLDNESTMAX);
        if i64::from(level) > maximum {
            level = (maximum as i32).max(0);
        }
        level
    }
}
export!(entry_body "syn_get_foldlevel", entry_syn_get_foldlevel, reovim_syn_get_foldlevel, (window:*mut c_void,line:i32)->i32, LiveWindowMut::from_raw(window).map_or(0, |mut w| syn_get_foldlevel(&mut w, line)));
fn syntax_present(window: LiveWindow<'_>) -> bool {
    let block = window.read(win::SYNTAX).cast::<SynBlock>();
    // SAFETY: `block` is a live `SynBlock` owned by `window` when non-null.
    !block.is_null() && unsafe { (*block).is_present() }
}
export!(entry_body "syntax_present", entry_syntax_present, reovim_syntax_present, (window:*mut c_void)->bool, LiveWindow::from_raw(window).is_some_and(syntax_present));
fn check_state_ends() {
    while let Some((mut si, lnum, col, syn_block, syn_buf)) = with_rt(|rt| {
        rt.current_state.last().cloned().map(|si| {
            (
                si,
                rt.current_lnum,
                rt.current_col,
                rt.syn_block,
                rt.syn_buf,
            )
        })
    }) {
        if si.ends == 0 || (si.match_end.line, si.match_end.col) > (lnum, col) {
            break;
        }
        if si.end_idx != 0 && (si.end_of_end.line, si.end_of_end.col) > (lnum, col) {
            si.idx = si.end_idx;
            si.end_idx = 0;
            si.match_end = si.end_of_end;
            si.highlight_end = si.end_of_end;
            si.flags |= HL_MATCH;
            if si.flags & 0x40000 != 0 {
                si.flags |= HL_CONCEAL;
            }
            with_patterns(block_key(syn_block), |patterns| {
                with_rt_mut(|rt| {
                    si.seqnr = rt.next_seqnr;
                    rt.next_seqnr += 1;
                    let last = rt.current_state.len() - 1;
                    rt.current_state[last] = si;
                    update_si_attr_in(&mut rt.current_state, patterns, last, syn_id_attr);
                    rt.current_next_list = None;
                    rt.next_match_idx = 0;
                    rt.next_match_col = i32::MAX;
                });
            });
            break;
        }
        let at_eol = syn_line_byte_at(syn_buf, lnum, col) == 0;
        with_rt_mut(|rt| {
            rt.current_next_flags = si.flags;
            rt.current_next_list = if rt.current_next_flags & (0x80 | 0x200) == 0 && at_eol {
                None
            } else {
                si.next_list.clone()
            };
        });
        let extend = si.flags & HL_EXTEND != 0;
        pop_current_state();
        if with_rt(|rt| rt.current_state.is_empty()) {
            break;
        }
        if extend && with_rt(|rt| rt.keepend_level >= 0) {
            syn_update_ends(false);
            if with_rt(|rt| rt.current_state.is_empty()) {
                break;
            }
        }
        let Some(mut top) = with_rt(|rt| rt.current_state.last().cloned()) else {
            break;
        };
        if top.idx >= 0
            && with_patterns(block_key(syn_block), |pats| {
                pats[top.idx as usize].kind == 2
            })
            && top.flags & (HL_MATCH | HL_KEEPEND) == 0
        {
            update_si_end(&mut top, col, true);
            let (next_flags, keepend_level) = with_rt_mut(|rt| {
                if let Some(last) = rt.current_state.last_mut() {
                    *last = top;
                }
                check_keepend_slice(&mut rt.current_state, rt.keepend_level);
                (rt.current_next_flags, rt.keepend_level)
            });
            if next_flags & 0x08 != 0
                && keepend_level < 0
                && syn_line_byte_at(syn_buf, lnum, col) == 0
            {
                break;
            }
        }
    }
}
fn push_next_match() {
    let (
        syn_block,
        next_match_idx,
        current_col,
        current_lnum,
        h_startpos,
        m_endpos,
        h_endpos,
        match_flags,
        eos_pos,
        eoe_pos,
        end_idx,
        match_extmatch,
    ) = with_rt(|rt| {
        (
            rt.syn_block,
            rt.next_match_idx,
            rt.current_col,
            rt.current_lnum,
            rt.next_match_h_startpos,
            rt.next_match_m_endpos,
            rt.next_match_h_endpos,
            rt.next_match_flags,
            rt.next_match_eos_pos,
            rt.next_match_eoe_pos,
            rt.next_match_end_idx,
            rt.next_match_extmatch,
        )
    });
    let key = block_key(syn_block);
    let pat = with_patterns(key, |pats| pats[next_match_idx as usize].clone());
    push_current_state(next_match_idx);
    let mut si = with_rt_mut(|rt| {
        let last_idx = rt.current_state.len() - 1;
        let prev_conceal = if rt.current_state.len() > 1 {
            rt.current_state[last_idx - 1].flags & HL_CONCEAL
        } else {
            0
        };
        let seqnr = rt.next_seqnr;
        rt.next_seqnr += 1;
        let si = &mut rt.current_state[last_idx];
        si.highlight_start = h_startpos;
        si.start_col = current_col;
        si.match_lnum = current_lnum;
        si.flags = pat.flags | prev_conceal;
        si.seqnr = seqnr;
        si.cchar = pat.cchar;
        si.next_list = pat.next_list.clone();
        si.extmatch = syn_ref_extmatch(match_extmatch);
        si.clone()
    });
    if pat.kind == 2 && pat.flags & HL_ONELINE == 0 {
        update_si_end(&mut si, m_endpos.col, true);
    } else {
        si.match_end = m_endpos;
        si.highlight_end = h_endpos;
        si.ends = 1;
        si.flags |= match_flags;
        si.end_of_end = eoe_pos;
        si.end_idx = end_idx;
    }
    let saved_flags = with_patterns(key, |patterns| {
        with_rt_mut(|rt| {
            let last = rt.current_state.len() - 1;
            rt.current_state[last] = si;
            if pat.kind == 2 && pat.flags & HL_ONELINE == 0 {
                check_keepend_slice(&mut rt.current_state, rt.keepend_level);
            }
            if rt.keepend_level < 0 && rt.current_state[last].flags & HL_KEEPEND != 0 {
                rt.keepend_level = last as i32;
            }
            check_keepend_slice(&mut rt.current_state, rt.keepend_level);
            update_si_attr_in(&mut rt.current_state, patterns, last, syn_id_attr);
            rt.current_state[last].flags & (HL_CONCEAL | 0x40000)
        })
    });
    if pat.kind == 2 && pat.match_id != 0 {
        push_current_state(next_match_idx);
        with_patterns(key, |patterns| {
            with_rt_mut(|rt| {
                let last = rt.current_state.len() - 1;
                let si = &mut rt.current_state[last];
                si.highlight_start = h_startpos;
                si.start_col = current_col;
                si.match_lnum = current_lnum;
                si.match_end = eos_pos;
                si.highlight_end = eos_pos;
                si.ends = 1;
                si.end_idx = 0;
                si.flags = HL_MATCH | saved_flags;
                si.seqnr = rt.next_seqnr;
                rt.next_seqnr += 1;
                if si.flags & 0x40000 != 0 {
                    si.flags |= HL_CONCEAL;
                }
                si.next_list = None;
                check_keepend_slice(&mut rt.current_state, rt.keepend_level);
                update_si_attr_in(&mut rt.current_state, patterns, last, syn_id_attr);
            });
        });
    }
    with_rt_mut(|rt| rt.next_match_idx = -1);
}
fn syn_regexec(
    m: &mut crate::regex::MultiMatch,
    line: i32,
    column: i32,
    time: &mut SynTime,
) -> bool {
    if m.prog.is_null() {
        return false;
    }
    let (syn_win, syn_buf) = with_rt(|rt| (rt.syn_win, rt.syn_buf));
    // SAFETY: `syn_win`, `syn_buf`, and `m.prog` are live on the main editor thread.
    unsafe {
        let mut timed_out = 0;
        let enabled = syn_hf::syn_time_on();
        let started = if enabled { syn_hf::clock() } else { 0 };
        m.maxcol = load::<i64>(syn_buf, syn_hf::buf_smc()) as i32;
        let matched = crate::regex::reovim_vim_regexec_multi(
            m,
            syn_win,
            syn_buf,
            line,
            column,
            syn_hf::syn_tm(),
            &mut timed_out,
        );
        if enabled {
            let elapsed = syn_hf::clock().wrapping_sub(started);
            time.total = time.total.wrapping_add(elapsed);
            if (time.slowest.wrapping_sub(elapsed) as i64) < 0 {
                time.slowest = elapsed;
            }
            time.count += 1;
            if matched > 0 {
                time.matched += 1;
            }
        }
        let block = LiveWindow::from_raw(syn_win)
            .map_or(ptr::null_mut(), |w| w.read(win::SYNTAX).cast::<SynBlock>());
        if timed_out != 0 && !(*block).slow {
            (*block).slow = true;
            syn_translated_msg(c"'redrawtime' exceeded, syntax highlighting disabled");
        }
        if matched > 0 {
            m.start[0].line += line;
            m.end[0].line += line;
            true
        } else {
            false
        }
    }
}
fn syn_match_linecont(line: i32) -> i32 {
    let syn_block = with_rt(|rt| rt.syn_block);
    // SAFETY: `syn_block` points to a live `SynBlock` on the main editor thread.
    unsafe {
        if (*syn_block).linecont_prog.is_null() {
            return 0;
        }
        let mut m = empty_multi_match();
        let chartab_guard = ChartabGuard::install();
        m.ic = (*syn_block).linecont_ic;
        m.prog = (*syn_block).linecont_prog.cast();
        let result = syn_regexec(&mut m, line, 0, &mut (*syn_block).linecont_time);
        (*syn_block).linecont_prog = m.prog.cast();
        drop(chartab_guard);
        i32::from(result)
    }
}
fn syn_apply_match_offset(
    result: &mut Pos,
    m: &crate::regex::MultiMatch,
    pat: &SynPattern,
    index: i32,
    extra: i32,
    is_start: bool,
) {
    let (line, mut column, offset) = resolve_match_offset_base(m, pat, index, extra, is_start);
    result.line = line;
    let buf = with_rt(|rt| rt.syn_buf);
    let max_lines = syn_buf_line_count(buf);
    if result.line > max_lines {
        if is_start {
            result.line = max_lines;
            column = syn_line_bytes(buf, result.line).len() as i32;
        } else {
            result.col = 0;
            return;
        }
    }
    if offset != 0 {
        let line_bytes = syn_line_bytes(buf, result.line);
        let line_len = line_bytes.len();
        column = step_line_by_chars(
            line_len,
            column.max(0) as usize,
            offset,
            |col| syn_hf::advance_slice(&line_bytes[col..]) as usize,
            |col| crate::value::mbyte::utf_head_off_slice(line_bytes, col - 1) + 1,
        ) as i32;
    }
    result.col = column;
}
fn syntax_start(window: &mut LiveWindowMut<'_>, line: i32) {
    let win_ptr = window.as_ptr();
    // SAFETY: `window` points to a live `win_T` with live `SynBlock`, `buf_T`, and `ExtMatch` pointers.
    unsafe {
        let mut last_valid_lnum = None;
        let mut last_min_valid_lnum = None;
        let mut previous_lnum: Option<i32> = None;
        let win_block = window.read(win::SYNTAX).cast::<SynBlock>();
        let win_buf_live = window.as_ref().buffer();
        let win_buf = win_buf_live.map_or(ptr::null_mut(), LiveBuffer::as_ptr);
        let (cur_block, cur_buf) = with_rt_mut(|rt| {
            rt.current_sub_char = 0;
            (rt.syn_block, rt.syn_buf)
        });
        let tick_changed =
            LiveBuffer::from_raw(cur_buf).is_none_or(|b| syn_hf::changedtick() != b.changedtick());
        if cur_block != win_block || cur_buf != win_buf || tick_changed {
            invalidate_current_state();
            with_rt_mut(|rt| {
                rt.syn_buf = win_buf;
                rt.syn_block = win_block;
            });
        }
        let syn_block = with_rt_mut(|rt| {
            rt.syn_win = win_ptr;
            rt.syn_block
        });
        let key = block_key(syn_block);
        syn_hf::set_changedtick(win_buf_live.map_or(0, LiveBuffer::changedtick));
        let max_lines = win_buf_live.map_or(0, LiveBuffer::line_count);
        syn_stack_alloc(key, max_lines);
        if !with_store(key, |s| s.states.allocated).unwrap_or(false) {
            return;
        }
        let tick = syn_hf::display_tick();
        (*syn_block).last_tick = tick;
        with_store_mut(key, |s| s.states.last_tick = tick);
        let (valid, cur_lnum) = with_rt(|rt| (rt.current_state_valid, rt.current_lnum));
        if valid && cur_lnum < line && cur_lnum < max_lines {
            syn_finish_line(false);
            if !with_rt(|rt| rt.current_state_stored) {
                with_rt_mut(|rt| rt.current_lnum += 1);
                store_current_state();
            }
            if with_rt(|rt| rt.current_lnum) != line {
                invalidate_current_state();
            }
        } else {
            invalidate_current_state();
        }
        if !with_rt(|rt| rt.current_state_valid) {
            let sync_minlines = (*syn_block).sync_minlines;
            with_store(key, |store| {
                if !store.states.allocated {
                    return;
                }
                for entry in &store.states.entries {
                    if entry.lnum > line {
                        break;
                    }
                    if entry.change_lnum == 0 {
                        last_valid_lnum = Some(entry.lnum);
                        if entry.lnum >= line - sync_minlines {
                            last_min_valid_lnum = Some(entry.lnum);
                        }
                    }
                }
                if let Some(min_lnum) = last_min_valid_lnum
                    && let Some(idx) = store.states.find_entry(min_lnum)
                {
                    load_current_state_from_store(&store.patterns, &store.states.entries[idx]);
                }
            });
        }
        let first_stored = if !with_rt(|rt| rt.current_state_valid) {
            syn_sync(window, line, last_valid_lnum);
            let cur_lnum = with_rt(|rt| rt.current_lnum);
            if cur_lnum == 1 {
                1
            } else {
                cur_lnum + (*syn_block).sync_minlines
            }
        } else {
            with_rt(|rt| rt.current_lnum)
        };
        let rows = syn_hf::rows();
        let target_len = with_store(key, |s| s.states.target_len).unwrap_or(0);
        let distance = if target_len <= rows {
            999999
        } else {
            max_lines / (target_len - rows) + 1
        };
        while with_rt(|rt| rt.current_lnum) < line {
            syn_start_line();
            syn_finish_line(false);
            let cur_lnum = with_rt_mut(|rt| {
                rt.current_lnum += 1;
                rt.current_lnum
            });
            if cur_lnum >= first_stored {
                if previous_lnum.is_none() {
                    previous_lnum = syn_stack_find_entry(cur_lnum - 1)
                        .and_then(|idx| with_store(key, |s| s.states.entries[idx].lnum));
                }
                let matched_prev = with_store_mut(key, |store| {
                    let idx = store.states.entries.partition_point(|e| e.lnum < cur_lnum);
                    if idx >= store.states.entries.len()
                        || store.states.entries[idx].lnum != cur_lnum
                    {
                        return None;
                    }
                    let equal = with_rt(|rt| {
                        let state = &store.states.entries[idx];
                        syn_stack_equal_slices(
                            state.saved_slice(),
                            rt.current_state.as_slice(),
                            state.next_list.as_ref(),
                            rt.current_next_list.as_ref(),
                            |pat_idx, left, right| {
                                syn_extmatch_equal(
                                    store.patterns[pat_idx as usize].ic != 0,
                                    left,
                                    right,
                                )
                            },
                        )
                    });
                    if !equal {
                        return None;
                    }
                    let mut prev_idx = idx;
                    let mut s_idx = idx;
                    while s_idx < store.states.entries.len()
                        && store.states.entries[s_idx].change_lnum <= cur_lnum
                    {
                        if store.states.entries[s_idx].lnum <= line {
                            prev_idx = s_idx;
                        } else if store.states.entries[s_idx].change_lnum == 0 {
                            break;
                        }
                        store.states.entries[s_idx].change_lnum = 0;
                        s_idx += 1;
                    }
                    load_current_state_from_store(&store.patterns, &store.states.entries[prev_idx]);
                    Some(store.states.entries[prev_idx].lnum)
                });
                if let Some(new_prev) = matched_prev {
                    previous_lnum = Some(new_prev);
                } else if previous_lnum
                    .is_none_or(|prev| cur_lnum == line || cur_lnum >= prev + distance)
                {
                    previous_lnum = store_current_state();
                }
            }
            syn_hf::poll();
            if syn_hf::got_int() {
                with_rt_mut(|rt| rt.current_lnum = line);
                break;
            }
        }
        syn_start_line();
    }
}
export!(entry_keep_body "syntax_start", entry_syntax_start, reovim_syntax_start, (window:*mut c_void,line:i32)->(), if let Some(mut live_win) = LiveWindowMut::from_raw(window) { syntax_start(&mut live_win, line); });
/// Pure Safe Rust start-line calculation for `syn_sync`.
fn compute_sync_start_line(start_line: i32, sync_minlines: i32, sync_maxlines: i32) -> i32 {
    if sync_minlines > start_line {
        return 1;
    }
    let mut count = if sync_minlines == 1 {
        1
    } else if sync_minlines < 10 {
        sync_minlines * 2
    } else {
        sync_minlines * 3 / 2
    };
    if sync_maxlines != 0 && count > sync_maxlines {
        count = sync_maxlines;
    }
    if count >= start_line {
        1
    } else {
        start_line - count
    }
}
fn syn_sync(window: &mut LiveWindowMut<'_>, mut start_line: i32, last_valid_lnum: Option<i32>) {
    let win_ptr = window.as_ptr();
    let (syn_block, syn_buf) = with_rt(|rt| (rt.syn_block, rt.syn_buf));
    let key = block_key(syn_block);
    // SAFETY: `window`, `syn_block`, and `syn_buf` point to live editor structures.
    unsafe {
        let mut found_flags = 0;
        let mut found_index = 0;
        let mut found_line = 0;
        let mut found_column = 0;
        invalidate_current_state();
        start_line = compute_sync_start_line(
            start_line,
            (*syn_block).sync_minlines,
            (*syn_block).sync_maxlines,
        );
        with_rt_mut(|rt| rt.current_lnum = start_line);
        if (*syn_block).sync_flags & 1 != 0 {
            let saved_window = syn_hf::curwin();
            syn_hf::set_curwin(win_ptr);
            let saved_buffer = syn_hf::curbuf();
            syn_hf::set_curbuf(syn_buf);
            while start_line > 1 {
                if syn_line_bytes(syn_hf::curbuf(), start_line - 1).last() != Some(&b'\\') {
                    break;
                }
                start_line -= 1;
            }
            with_rt_mut(|rt| rt.current_lnum = start_line);
            let cursor = window.read(win::CURSOR);
            window.write(
                win::CURSOR,
                reovim_base::Position {
                    line: start_line,
                    col: 0,
                    ..cursor
                },
            );
            if !reovim_edit::value::cindent::retired::native_find_start_comment(
                (*syn_block).sync_maxlines,
            )
            .is_null()
            {
                let sync_id = (*syn_block).sync_id;
                with_patterns(key, |patterns| {
                    for index in (0..patterns.len() as i32).rev() {
                        let pat = &patterns[index as usize];
                        if pat.syn.id == sync_id && pat.kind == 2 {
                            validate_current_state();
                            push_current_state(index);
                            with_rt_mut(|rt| {
                                let last = rt.current_state.len() - 1;
                                update_si_attr_in(
                                    &mut rt.current_state,
                                    patterns,
                                    last,
                                    syn_id_attr,
                                );
                            });
                            break;
                        }
                    }
                });
            }
            window.write(win::CURSOR, cursor);
            syn_hf::set_curwin(saved_window);
            syn_hf::set_curbuf(saved_buffer);
        } else if (*syn_block).sync_flags & 2 != 0 {
            let break_line =
                if (*syn_block).sync_maxlines != 0 && start_line > (*syn_block).sync_maxlines {
                    start_line - (*syn_block).sync_maxlines
                } else {
                    0
                };
            let mut found_end = Pos { line: 0, col: 0 };
            let mut end_line = start_line;
            let mut line = start_line;
            loop {
                line -= 1;
                if line <= break_line {
                    break;
                }
                syn_hf::poll();
                if syn_hf::got_int() {
                    invalidate_current_state();
                    with_rt_mut(|rt| rt.current_lnum = start_line);
                    break;
                }
                if last_valid_lnum == Some(line) {
                    with_store(key, |store| {
                        if let Some(idx) = store.states.find_entry(line)
                            && store.states.entries[idx].lnum == line
                        {
                            load_current_state_from_store(
                                &store.patterns,
                                &store.states.entries[idx],
                            );
                        }
                    });
                    break;
                }
                if line > 1 && syn_match_linecont(line - 1) != 0 {
                    continue;
                }
                validate_current_state();
                with_rt_mut(|rt| rt.current_lnum = line);
                while with_rt(|rt| rt.current_lnum) < end_line {
                    syn_start_line();
                    loop {
                        if !syn_finish_line(true) {
                            break;
                        }
                        let Some((si, cur_lnum, cur_col)) = with_rt(|rt| {
                            rt.current_state
                                .last()
                                .cloned()
                                .map(|si| (si, rt.current_lnum, rt.current_col))
                        }) else {
                            break;
                        };
                        if si.match_end.line > start_line {
                            with_rt_mut(|rt| rt.current_lnum = end_line);
                            break;
                        }
                        if si.idx < 0 {
                            found_flags = 0;
                            found_index = -1;
                        } else {
                            (found_flags, found_index) = with_patterns(key, |pats| {
                                let pat = &pats[si.idx as usize];
                                (pat.flags, pat.sync_idx)
                            });
                        }
                        found_line = cur_lnum;
                        found_column = cur_col;
                        found_end = si.match_end;
                        with_rt_mut(|rt| {
                            if found_end.line > rt.current_lnum {
                                rt.current_lnum = found_end.line;
                                rt.current_col = found_end.col;
                            } else if found_end.col > rt.current_col {
                                rt.current_col = found_end.col;
                            } else {
                                rt.current_col += 1;
                            }
                        });
                        let (next_lnum, old_col) = with_rt(|rt| (rt.current_lnum, rt.current_col));
                        if next_lnum >= end_line && found_end.line > cur_lnum {
                            break;
                        }
                        if syn_line_byte_at(syn_buf, next_lnum, old_col) != 0 {
                            with_rt_mut(|rt| rt.current_col += 1);
                        }
                        check_state_ends();
                        with_rt_mut(|rt| rt.current_col = old_col);
                    }
                    with_rt_mut(|rt| rt.current_lnum += 1);
                }
                if found_flags != 0 {
                    clear_current_state();
                    if found_index >= 0 {
                        push_current_state(found_index);
                        with_patterns(key, |patterns| {
                            with_rt_mut(|rt| {
                                let last = rt.current_state.len() - 1;
                                update_si_attr_in(
                                    &mut rt.current_state,
                                    patterns,
                                    last,
                                    syn_id_attr,
                                );
                            });
                        });
                    }
                    if found_flags & 0x10 != 0 {
                        let has_top = with_rt_mut(|rt| {
                            rt.current_lnum = found_end.line;
                            rt.current_col = found_end.col;
                            if let Some(si) = rt.current_state.last_mut() {
                                si.highlight_start = Pos {
                                    line: found_line,
                                    col: found_column,
                                };
                                Some(si.clone())
                            } else {
                                None
                            }
                        });
                        if let Some(mut si) = has_top {
                            update_si_end(&mut si, found_end.col, true);
                            with_rt_mut(|rt| {
                                if let Some(last) = rt.current_state.last_mut() {
                                    *last = si;
                                }
                                check_keepend_slice(&mut rt.current_state, rt.keepend_level);
                            });
                        }
                        syn_finish_line(false);
                        with_rt_mut(|rt| rt.current_lnum += 1);
                    } else {
                        with_rt_mut(|rt| rt.current_lnum = start_line);
                    }
                    break;
                }
                end_line = line;
                invalidate_current_state();
            }
            if line <= break_line {
                invalidate_current_state();
                with_rt_mut(|rt| rt.current_lnum = break_line + 1);
            }
        }
        validate_current_state();
    }
}
pub struct SynCluster {
    name: std::ffi::CString,
    upper: Vec<u8>,
    list: Option<IdList>,
}
struct KeywordEntry {
    name: std::ffi::CString,
    syn: SpSyn,
    next_list: Option<IdList>,
    flags: i32,
    cchar: i32,
}
fn window_block() -> *mut SynBlock {
    crate::value::window::host::curwin_live()
        .map_or(ptr::null_mut(), |w| w.read(win::SYNTAX).cast())
}
fn syn_clear_pattern_entry(pat: &SynPattern) {
    // SAFETY: `pat` owns a valid compiled regexp allocation on the main thread.
    unsafe {
        syn_hf::regfree(pat.prog.cast());
    }
}
fn syn_clear_pattern(block: &SynBlock, index: i32) {
    with_patterns(block_key(block), |pats| {
        syn_clear_pattern_entry(&pats[index as usize]);
    });
}
/// Sentinel `SynPattern.sync_idx` value meaning `grouphere NONE` / `groupthere NONE` (no target).
const NONE_IDX: i32 = -2;

/// Maintain `SynPattern.sync_idx` invariants after removing `patterns[removed_index]` and shifting
/// subsequent entries down by 1.
/// Any sync pattern (`HL_SYNC`) targeting `removed_index` is reset to `NONE_IDX`; any target at a
/// higher index is decremented by 1 so it keeps referencing the shifted pattern.
fn adjust_sync_indices_on_remove(patterns: &mut [SynPattern], removed_index: i32) {
    for pat in patterns {
        if pat.flags & HL_SYNC != 0 && pat.sync_idx >= 0 {
            if pat.sync_idx == removed_index {
                pat.sync_idx = NONE_IDX;
            } else if pat.sync_idx > removed_index {
                pat.sync_idx -= 1;
            }
        }
    }
}

fn syn_remove_pattern(block: &mut SynBlock, index: i32) {
    let key = block_key(block);
    let is_fold = with_patterns(key, |pats| pats[index as usize].flags & HL_FOLD != 0);
    if is_fold {
        block.folditems -= 1;
    }
    syn_clear_pattern(block, index);
    let new_len = with_store_mut(key, |store| {
        let new_len = remove_pattern_at_slice(&mut store.patterns, index as usize);
        store.patterns.truncate(new_len);
        new_len
    });
    block.patterns.len = new_len as i32;
}
fn retain_keywords_not_id(
    map: &mut HashMap<Vec<u8>, Vec<KeywordEntry>>,
    id: i32,
    removed: &mut Vec<KeywordEntry>,
) -> usize {
    let mut remaining = 0usize;
    map.retain(|_, entries| {
        if entries.iter().any(|entry| i32::from(entry.syn.id) == id) {
            let old = mem::take(entries);
            for entry in old {
                if i32::from(entry.syn.id) == id {
                    removed.push(entry);
                } else {
                    entries.push(entry);
                }
            }
        }
        remaining += entries.len();
        !entries.is_empty()
    });
    remaining
}

fn syn_clear_keyword(block: &mut SynBlock, id: i32) -> Vec<KeywordEntry> {
    let mut removed = Vec::new();
    let (used, used_ic) = with_store_mut(block_key(block), |store| {
        (
            retain_keywords_not_id(&mut store.keywords, id, &mut removed),
            retain_keywords_not_id(&mut store.keywords_ic, id, &mut removed),
        )
    });
    block.keywords.used = used;
    block.keywords_ic.used = used_ic;
    removed
}

fn clear_keywtab(block: &mut SynBlock) -> Vec<KeywordEntry> {
    let (keywords, keywords_ic) = with_store_mut(block_key(block), |store| {
        (
            mem::take(&mut store.keywords),
            mem::take(&mut store.keywords_ic),
        )
    });
    block.keywords.used = 0;
    block.keywords_ic.used = 0;
    keywords
        .into_values()
        .flatten()
        .chain(keywords_ic.into_values().flatten())
        .collect()
}

fn syntax_clear(block: &mut SynBlock) {
    let key = block_key(block);
    let (patterns, _clusters) = with_store_mut(key, |store| {
        (
            mem::take(&mut store.patterns),
            mem::take(&mut store.clusters),
        )
    });
    let _keywords = clear_keywtab(block);
    block.error = false;
    block.slow = false;
    block.ic = 0;
    block.foldlevel = 0;
    block.spell = 0;
    block.containedin = 0;
    block.conceal = 0;
    for pat in patterns.iter().rev() {
        syn_clear_pattern_entry(pat);
    }
    block.patterns.len = 0;
    block.clusters.len = 0;
    block.spell_cluster = 0;
    block.nospell_cluster = 0;
    block.sync_flags = 0;
    block.sync_minlines = 0;
    block.sync_maxlines = 0;
    block.sync_linebreaks = 0;
    block.folditems = 0;
    let block_ptr: *mut SynBlock = block;
    // SAFETY: `block` owns live `linecont_*` and `b_syn_isk` allocations on the main thread.
    unsafe {
        syn_hf::regfree((*block_ptr).linecont_prog.cast());
        crate::allocation::xfree((*block_ptr).linecont_pattern.cast());
        syn_hf::clear_option(field(block_ptr.cast(), syn_hf::block_isk()));
    }
    block.linecont_prog = ptr::null_mut();
    block.linecont_pattern = ptr::null_mut();
    syn_stack_free_all(block);
    invalidate_current_state();
    syn_hf::set_running_syn_inc_tag(0);
}
export!(entry_body "syntax_clear", entry_syntax_clear, reovim_syntax_clear, (block:*mut SynBlock)->(), syntax_clear(&mut *block));
fn syntax_sync_clear() {
    let block = window_block();
    let syncing_indices: Vec<i32> = with_patterns(block_key(block), |pats| {
        pats.iter()
            .enumerate()
            .rev()
            .filter(|(_, p)| p.syncing)
            .map(|(i, _)| i as i32)
            .collect()
    });
    // SAFETY: `window_block()` is live on the main editor thread.
    unsafe {
        for i in syncing_indices {
            syn_remove_pattern(&mut *block, i);
        }
        (*block).sync_flags = 0;
        (*block).sync_minlines = 0;
        (*block).sync_maxlines = 0;
        (*block).sync_linebreaks = 0;
        syn_hf::regfree((*block).linecont_prog.cast());
        (*block).linecont_prog = ptr::null_mut();
        crate::allocation::xfree((*block).linecont_pattern.cast());
        (*block).linecont_pattern = ptr::null_mut();
        syn_hf::clear_option(field(block.cast(), syn_hf::block_isk()));
        syn_stack_free_all(&mut *block);
    }
}
fn syn_clear_one(block: &mut SynBlock, id: i32, syncing: bool) {
    let matching_indices: Vec<i32> = with_patterns(block_key(block), |pats| {
        pats.iter()
            .enumerate()
            .rev()
            .filter(|(_, p)| i32::from(p.syn.id) == id && p.syncing == syncing)
            .map(|(i, _)| i as i32)
            .collect()
    });
    if !syncing {
        let _ = syn_clear_keyword(block, id);
    }
    for index in matching_indices {
        syn_remove_pattern(block, index);
    }
}
fn reset_synblock(mut window: LiveWindowMut<'_>) {
    let win_block = window.read(win::SYNTAX).cast::<SynBlock>();
    let buf_block = window.as_ref().buffer().map_or(ptr::null_mut(), |b| {
        b.field_ptr(buf::SYNBLOCK).cast::<SynBlock>()
    });
    if win_block != buf_block {
        // SAFETY: `win_block` is a live window-private `SynBlock` when `win_block != buf_block`.
        unsafe {
            syntax_clear(&mut *win_block);
            crate::allocation::xfree(win_block.cast());
        }
        window.write(win::SYNTAX, buf_block.cast());
    }
}
export!(entry_body "reset_synblock", entry_reset_synblock, reovim_reset_synblock, (window:*mut c_void)->(), if let Some(live_win) = LiveWindowMut::from_raw(window) { reset_synblock(live_win); });
fn add_keyword(
    block: &mut SynBlock,
    name: &[u8],
    id: i32,
    flags: i32,
    contained: Option<&IdList>,
    next: Option<&IdList>,
    cchar: i32,
) {
    let ic = block.ic != 0;
    let entry_name = if ic {
        let mut folded = [0u8; 81];
        let folded_slice = syn_foldcase_into(name, &mut folded);
        std::ffi::CString::new(folded_slice).unwrap_or_default()
    } else {
        std::ffi::CString::new(name).unwrap_or_default()
    };
    let key_bytes = entry_name.as_bytes().to_vec();
    let cont_in_list = contained.cloned();
    if contained.is_some() {
        block.containedin = 1;
    }
    let next_list = next.cloned();
    let entry = KeywordEntry {
        name: entry_name,
        syn: SpSyn {
            inc_tag: syn_hf::current_syn_inc_tag(),
            id: id as i16,
            cont_in_list,
        },
        next_list,
        flags,
        cchar,
    };
    with_store_mut(block_key(block), |store| {
        let table = if ic {
            &mut store.keywords_ic
        } else {
            &mut store.keywords
        };
        table.entry(key_bytes).or_default().push(entry);
    });
    if ic {
        block.keywords_ic.used += 1;
    } else {
        block.keywords.used += 1;
    }
}
fn decode_id_list_prefix(first: i16, inc_tag: i32, flags: i32) -> Option<bool> {
    if !(20000..23000).contains(&first) {
        return Some(true);
    }
    let top = flags & 1 == 0 || flags & 0x80000 != 0;
    let matches = if first < 21000 {
        i32::from(first) - 20000 == inc_tag
    } else if first < 22000 {
        i32::from(first) - 21000 == inc_tag && top
    } else {
        i32::from(first) - 22000 == inc_tag && !top
    };
    matches.then_some(false)
}
fn in_id_list_ids(ids: &[i16], syn: &SpSyn, flags: i32) -> i32 {
    let id = syn.id;
    let Some((&first, rest)) = ids.split_first() else {
        return 0;
    };
    let Some(positive) = decode_id_list_prefix(first, syn.inc_tag, flags) else {
        return 0;
    };
    let search = if positive { ids } else { rest };
    for &value in search {
        if value == id {
            return i32::from(positive);
        }
        if value >= 23000 {
            let key = block_key(with_rt(|rt| rt.syn_block));
            let nested = with_clusters(key, |clusters| {
                clusters[(i32::from(value) - 23000) as usize].list.clone()
            });
            if let Some(ref nested_ids) = nested
                && syn_hf::depth() < 30
            {
                syn_hf::set_depth(syn_hf::depth() + 1);
                let found = in_id_list_ids(nested_ids, syn, flags);
                syn_hf::set_depth(syn_hf::depth() - 1);
                if found != 0 {
                    return i32::from(positive);
                }
            }
        }
    }
    i32::from(!positive)
}

fn in_id_list(si_idx: Option<usize>, list: &ContList, syn: &SpSyn, flags: i32) -> i32 {
    if let Some(mut idx) = si_idx
        && let Some(ref cont_in) = syn.cont_in_list
        && with_rt(|rt| rt.current_state[idx].flags & HL_MATCH == 0)
    {
        let (pat_idx, syn_block) = with_rt(|rt| {
            while idx > 0 && rt.current_state[idx].flags & HL_TRANS_CONT != 0 {
                idx -= 1;
            }
            (rt.current_state[idx].idx, rt.syn_block)
        });
        if pat_idx >= 0 {
            let (pat_syn, pat_flags) = with_patterns(block_key(syn_block), |pats| {
                let p = &pats[pat_idx as usize];
                (p.syn.clone(), p.flags)
            });
            if in_id_list_ids(cont_in, &pat_syn, pat_flags) != 0 {
                return 1;
            }
        }
    }
    match list {
        ContList::None => 0,
        ContList::AllNonContained => i32::from(flags & 1 == 0),
        ContList::List(ids) => in_id_list_ids(ids, syn, flags),
    }
}

fn select_keyword(entries: &[KeywordEntry], si_idx: Option<usize>) -> Option<&KeywordEntry> {
    let (next_list, cont_list) = with_rt(|rt| {
        (
            rt.current_next_list.clone(),
            si_idx.map_or(ContList::None, |idx| {
                rt.current_state[idx].cont_list.clone()
            }),
        )
    });
    entries.iter().rev().find(|entry| {
        if let Some(ref nl) = next_list {
            in_id_list_ids(nl, &entry.syn, 0) != 0
        } else if si_idx.is_some() {
            in_id_list(si_idx, &cont_list, &entry.syn, entry.flags) != 0
        } else {
            entry.flags & 1 == 0
        }
    })
}
#[inline]
fn syn_chartab_is_ascii_word(chartab: &[u64; 4], byte: u8) -> bool {
    byte != 0 && byte < 128 && (chartab[usize::from(byte) >> 6] & (1u64 << (byte & 63))) != 0
}
// ASCII keyword classification reads the live buffer table installed by save_chartab.
// Unicode and invalid multibyte input retain the existing host owner.
#[inline]
fn syntax_word_at(line_bytes: &[u8], pos: usize, buffer: *mut c_void) -> bool {
    let Some(&byte) = line_bytes.get(pos) else {
        return false;
    };
    // SAFETY: `buffer` is a live `buf_T` on the main editor thread; `tmp` is NUL-terminated.
    unsafe {
        if byte < 128 {
            let chartab = LiveBuffer::from_raw(buffer)
                .expect("live syntax buffer")
                .read(buf::CHARTAB);
            syn_chartab_is_ascii_word(&chartab, byte)
        } else {
            let tail = &line_bytes[pos..];
            let mut tmp = [0u8; 8];
            let copy_len = tail.len().min(7);
            tmp[..copy_len].copy_from_slice(&tail[..copy_len]);
            syn_hf::word(tmp.as_ptr(), buffer)
        }
    }
}
struct KeywordMatch {
    id: i32,
    end: i32,
    flags: i32,
    next: Option<IdList>,
    cchar: i32,
}

fn keyword_match_from_entry(entry: &KeywordEntry, end: i32) -> KeywordMatch {
    KeywordMatch {
        id: i32::from(entry.syn.id),
        end,
        flags: entry.flags,
        next: entry.next_list.clone(),
        cchar: entry.cchar,
    }
}

fn check_keyword_id(
    line_bytes: &[u8],
    start: usize,
    si_idx: Option<usize>,
) -> Option<KeywordMatch> {
    let (syn_buf, block) = with_rt(|rt| (rt.syn_buf, rt.syn_block));
    let text_bytes = line_bytes.get(start..)?;
    let mut len = 0usize;
    loop {
        let tail = &text_bytes[len..];
        // An ASCII base can still own following combining characters.
        let step = match tail {
            [a, b, ..] if a.is_ascii() && b.is_ascii() => 1,
            _ => syn_hf::advance_slice(tail).max(0) as usize,
        };
        len += step;
        // No syntax keyword can exceed the existing 80-byte key limit.
        if len > 80 {
            return None;
        }
        if !syntax_word_at(text_bytes, len, syn_buf) {
            break;
        }
    }
    let store_key = block_key(block);
    let end = (start + len) as i32;
    let key_slice = &text_bytes[..len];
    let matched = with_store(store_key, |store| {
        if store.keywords.is_empty() {
            return None;
        }
        store
            .keywords
            .get(key_slice)
            .and_then(|entries| select_keyword(entries, si_idx))
            .map(|entry| keyword_match_from_entry(entry, end))
    })
    .flatten();
    if matched.is_some() {
        return matched;
    }
    let has_ic = with_store(store_key, |store| !store.keywords_ic.is_empty()).unwrap_or(false);
    if !has_ic {
        return None;
    }
    let mut storage = [0u8; 81];
    let folded_key = syn_foldcase_into(key_slice, &mut storage);
    with_store(store_key, |store| {
        store
            .keywords_ic
            .get(folded_key)
            .and_then(|entries| select_keyword(entries, si_idx))
            .map(|entry| keyword_match_from_entry(entry, end))
    })
    .flatten()
}
use crate::ffi::libc_ext::strcmp;

/// Pure Safe Rust formatter for a single-`%s` C format template (preserving raw non-UTF-8 bytes).
fn format_single_str_template_into(out: &mut [u8], template: &[u8], arg: &[u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    let limit = out.len() - 1;
    let mut pos = 0usize;
    let mut i = 0usize;
    let mut substituted = false;
    while i < template.len() && pos < limit {
        if template[i] == b'%' && i + 1 < template.len() {
            match template[i + 1] {
                b'%' => {
                    out[pos] = b'%';
                    pos += 1;
                    i += 2;
                    continue;
                }
                b's' if !substituted => {
                    substituted = true;
                    let take = arg.len().min(limit - pos);
                    out[pos..pos + take].copy_from_slice(&arg[..take]);
                    pos += take;
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        out[pos] = template[i];
        pos += 1;
        i += 1;
    }
    out[pos] = 0;
    pos
}
use crate::text_unicode::reovim_utf8proc_decompose_casefold as utf8proc_decompose_char;

use crate::startup::globals_retired;

thread_local! {
    static SYN_TM: Cell<*mut u64> = const { Cell::new(ptr::null_mut()) };
    static CURRENT_SYN_INC_TAG: Cell<i32> = const { Cell::new(0) };
    static RUNNING_SYN_INC_TAG: Cell<i32> = const { Cell::new(0) };
    static SYN_TIME_ON: Cell<bool> = const { Cell::new(false) };
    static DID_SYNTAX_ONOFF: Cell<bool> = const { Cell::new(false) };
    static REOVIM_SYNTAX_CHANGEDTICK: Cell<i64> = const { Cell::new(0) };
    static REOVIM_SYNTAX_DEPTH: Cell<i32> = const { Cell::new(0) };
    static LAST_MATCHGROUP: Cell<i32> = const { Cell::new(0) };
    static SYN_CMDLINEP: Cell<*mut *mut u8> = const { Cell::new(ptr::null_mut()) };
    static EXPAND_WHAT: Cell<i32> = const { Cell::new(0) };
    static REOVIM_SYNTAX_TRY_NEXT_COLUMN: Cell<bool> = const { Cell::new(false) };
    static REOVIM_SYNTAX_STATE: RefCell<SynRuntime> = const {
        RefCell::new(SynRuntime::new())
    };
}

#[inline]
fn with_rt<R>(f: impl FnOnce(&SynRuntime) -> R) -> R {
    REOVIM_SYNTAX_STATE.with(|state| f(&state.borrow()))
}

#[inline]
fn with_rt_mut<R>(f: impl FnOnce(&mut SynRuntime) -> R) -> R {
    REOVIM_SYNTAX_STATE.with(|state| f(&mut state.borrow_mut()))
}

static SYNTAX_SUBCOMMAND_NAMES: [&core::ffi::CStr; 19] = [
    c"case",
    c"clear",
    c"cluster",
    c"conceal",
    c"enable",
    c"foldlevel",
    c"include",
    c"iskeyword",
    c"keyword",
    c"list",
    c"manual",
    c"match",
    c"on",
    c"off",
    c"region",
    c"reset",
    c"spell",
    c"sync",
    c"",
];

fn reovim_syntax_subcommand_count() -> usize {
    SYNTAX_SUBCOMMAND_NAMES.len()
}
fn reovim_syntax_subcommand_name(i: usize) -> *mut u8 {
    SYNTAX_SUBCOMMAND_NAMES[i].as_ptr().cast_mut().cast()
}
fn reovim_syntax_subcommand_call(
    i: usize,
    args: &mut crate::value::abi_types::Exarg,
    syncing: i32,
) {
    match i {
        0 => syn_cmd_toggle(args, SynToggleCmd::Case),
        1 => syn_cmd_clear(args, syncing),
        2 => syn_cmd_cluster(args, syncing),
        3 => syn_cmd_toggle(args, SynToggleCmd::Conceal),
        4 => syn_cmd_onoff(args, c"syntax"),
        5 => syn_cmd_toggle(args, SynToggleCmd::Foldlevel),
        6 => syn_cmd_include(args, syncing),
        7 => syn_cmd_iskeyword(args, syncing),
        8 => syn_cmd_keyword(args, syncing),
        9 => syn_cmd_list(args, syncing),
        10 => syn_cmd_onoff(args, c"manual"),
        11 => syn_cmd_match(args, syncing),
        12 => syn_cmd_onoff(args, c"syntax"),
        13 => syn_cmd_onoff(args, c"nosyntax"),
        14 => syn_cmd_region(args, syncing),
        15 => {
            // SAFETY: `args.arg` is a valid NUL-terminated command argument on the main editor thread.
            let next = unsafe { syn_hf::check_nextcmd(command_argument(args)) };
            command_next(args, next);
            if !command_skipped(args) {
                // SAFETY: `reovim_syntax_init_highlight` runs on the main editor thread.
                unsafe { reovim_syntax_init_highlight(true, true) };
            }
        }
        16 => syn_cmd_toggle(args, SynToggleCmd::Spell),
        17 => syn_cmd_sync(args, syncing),
        _ => syn_cmd_list(args, syncing),
    }
}
use crate::highlight_group::boundary::reovim_group_highlight_group_name as reovim_syntax_group_name;
use crate::highlight_group::boundary::reovim_group_highlight_link_id as reovim_syntax_group_link;
use crate::highlight_group::boundary::reovim_group_highlight_num_groups as reovim_syntax_group_count;
use crate::highlight_group::boundary::syn_id2attr as reovim_syntax_id_attr;
use crate::highlight_group::init_highlight as reovim_syntax_init_highlight;
use crate::highlight_group::reovim_syn_list_header as reovim_syntax_list_header;
use crate::highlight_group::reovim_syn_name2id_len as reovim_syntax_group_id;
use crate::screen::reovim_redraw_curbuf_later as reovim_syntax_redraw_buffer;
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later as reovim_syntax_redraw;
unsafe extern "C" fn reovim_syntax_source_cb(
    num_fnames: i32,
    fnames: *mut *mut u8,
    all: bool,
    _cookie: *mut c_void,
) -> bool {
    // SAFETY: `reovim_syntax_source_cb` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if num_fnames <= 0 {
            return false;
        }
        let count = if all { num_fnames } else { 1 };
        for i in 0..count {
            let _ = reovim_state::upcalls_runtime::reovim_upcall_rt_do_source(
                *fnames.add(i as usize),
                false,
                0,
                ptr::null_mut(),
            );
        }
        true
    }
}
use crate::highlight_group::reovim_syn_check_group as reovim_syntax_check_group;
/// Pure Safe Rust formatter for `"E890: Trailing char after ']': <kw>]<tail>\0"`.
/// Preserves arbitrary raw bytes without lossy UTF-8 conversion.
fn format_keyword_trailing_error_into(out: &mut [u8], kw: &[u8], tail: &[u8]) -> usize {
    const PREFIX: &[u8] = b"E890: Trailing char after ']': ";
    if out.is_empty() {
        return 0;
    }
    let limit = out.len() - 1;
    let mut pos = 0usize;
    for chunk in [PREFIX, kw, b"]", tail] {
        let take = chunk.len().min(limit.saturating_sub(pos));
        out[pos..pos + take].copy_from_slice(&chunk[..take]);
        pos += take;
    }
    out[pos] = 0;
    pos
}

fn report_keyword_trailing_error(kw_bytes: &[u8], tail_bytes: &[u8]) {
    // SAFETY: `error_buffer()` has `io_capacity()` writable bytes on the main editor thread.
    unsafe {
        let out = core::slice::from_raw_parts_mut(
            crate::message::host::error_buffer(),
            crate::message::host::io_capacity(),
        );
        let _ = format_keyword_trailing_error_into(out, kw_bytes, tail_bytes);
        crate::message::reovim_semsg();
    }
}

#[derive(Debug, PartialEq, Eq)]
enum SynKeywordError {
    MissingCloseBracket(Vec<u8>),
    TrailingChars { prefix: Vec<u8>, trailing: Vec<u8> },
}

/// Pure Safe Rust expander for `:syntax keyword` optional-tail syntax (`wh[ile]` -> `wh`, `whi`,
/// `whil`, `while`), replacing raw pointer `ptr::copy` mutation in `syn_cmd_keyword`.
fn expand_syn_keyword_optional(
    raw_kw: &[u8],
    mut advance: impl FnMut(&[u8]) -> usize,
    mut emit: impl FnMut(&[u8]),
) -> Result<(), SynKeywordError> {
    let Some(open_idx) = raw_kw.iter().position(|&b| b == b'[') else {
        emit(raw_kw);
        return Ok(());
    };
    let mut expanded = Vec::with_capacity(raw_kw.len());
    expanded.extend_from_slice(&raw_kw[..open_idx]);
    let mut tail = &raw_kw[open_idx + 1..];
    loop {
        emit(&expanded);
        match tail.first().copied() {
            None => return Err(SynKeywordError::MissingCloseBracket(expanded)),
            Some(b']') => {
                if tail.len() > 1 {
                    return Err(SynKeywordError::TrailingChars {
                        prefix: expanded,
                        trailing: tail[1..].to_vec(),
                    });
                }
                return Ok(());
            }
            Some(_) => {
                let step = advance(tail).max(1).min(tail.len());
                expanded.extend_from_slice(&tail[..step]);
                tail = &tail[step..];
            }
        }
    }
}

/// Pure Safe Rust formatter for `@cluster` completion entries into `xp_buf`.
fn format_cluster_completion_name(name: &[u8], out: &mut [u8]) -> usize {
    if out.len() < 2 {
        if let Some(first) = out.first_mut() {
            *first = 0;
        }
        return 0;
    }
    let copy_len = name.len().min(out.len() - 2);
    out[0] = b'@';
    out[1..1 + copy_len].copy_from_slice(&name[..copy_len]);
    out[1 + copy_len] = 0;
    1 + copy_len
}

#[cfg(test)]
mod syntax_safe_tests {
    use super::format_keyword_trailing_error_into;

    #[test]
    fn formats_e890_preserving_raw_non_utf8_bytes_and_truncating_safely() {
        let mut buf = [0xAAu8; 64];
        let n = format_keyword_trailing_error_into(&mut buf, b"foo\xff", b"bar");
        assert_eq!(&buf[..n], b"E890: Trailing char after ']': foo\xff]bar");
        assert_eq!(buf[n], 0);

        let mut tiny = [0xAAu8; 10];
        let n2 = format_keyword_trailing_error_into(&mut tiny, b"kw", b"tail");
        assert_eq!(n2, 9);
        assert_eq!(&tiny[..10], b"E890: Tra\0");
    }
}

/// Slice up to the first `0` sentinel (or full slice if none).
fn id_list_until_zero(slice: &[i16]) -> &[i16] {
    let end = slice.iter().position(|&v| v == 0).unwrap_or(slice.len());
    &slice[..end]
}

/// Pure safe Rust sorted set union (`add == true`) or difference (`add == false`) of two ID lists.
fn merge_id_lists(first: &[i16], second: &[i16], add: bool) -> Vec<i16> {
    let mut a = first.to_vec();
    let mut b = second.to_vec();
    a.sort_unstable();
    b.sort_unstable();
    let mut out = Vec::with_capacity(if add { a.len() + b.len() } else { a.len() });
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.len() && j < b.len() {
        if a[i] < b[j] {
            out.push(a[i]);
            i += 1;
        } else {
            if add {
                out.push(b[j]);
            }
            if a[i] == b[j] {
                i += 1;
            }
            j += 1;
        }
    }
    out.extend_from_slice(&a[i..]);
    if add {
        out.extend_from_slice(&b[j..]);
    }
    out
}

/// Compare raw bytes against an already ASCII-uppercased candidate slice without allocating.
fn slice_eq_ascii_upper(raw: &[u8], upper: &[u8]) -> bool {
    raw.len() == upper.len()
        && raw
            .iter()
            .zip(upper.iter())
            .all(|(&a, &b)| a.to_ascii_uppercase() == b)
}

fn find_cluster_id_slice(key: usize, name: &[u8]) -> i32 {
    with_clusters(key, |clusters| {
        for (index, entry) in clusters.iter().enumerate().rev() {
            if slice_eq_ascii_upper(name, &entry.upper) {
                return index as i32 + 23000;
            }
        }
        0
    })
}

fn syn_combine_list_slice(first: &mut Option<IdList>, second: &[i16], operation: ClusterOp) {
    match (first.as_deref(), operation) {
        (_, ClusterOp::Contains) | (None, ClusterOp::Add) => {
            *first = (!second.is_empty()).then(|| Arc::from(second));
        }
        (None, ClusterOp::Remove) => {}
        (Some(existing), ClusterOp::Add | ClusterOp::Remove) => {
            let merged = merge_id_lists(existing, second, operation == ClusterOp::Add);
            *first = (!merged.is_empty()).then(|| Arc::from(merged));
        }
    }
}

fn syn_incl_toplevel(block: &SynBlock, id: i32, flags: &mut i32) {
    if *flags & 1 != 0 || block.topgroup == 0 {
        return;
    }
    *flags |= 1 | 0x80000;
    if block.topgroup >= 23000 {
        let index = (block.topgroup - 23000) as usize;
        with_store_mut(block_key(block), |store| {
            syn_combine_list_slice(
                &mut store.clusters[index].list,
                &[id as i16],
                ClusterOp::Add,
            );
        });
    }
}
fn syn_check_cluster(block: &mut SynBlock, bytes: &[u8]) -> i32 {
    let id = find_cluster_id_slice(block_key(block), bytes);
    if id == 0 {
        syn_add_cluster(block, bytes)
    } else {
        id
    }
}
fn syn_add_cluster(block: &mut SynBlock, bytes: &[u8]) -> i32 {
    let key = block_key(block);
    let length = with_clusters(key, |c| c.len() as i32);
    if length >= 32767 - 23000 {
        // SAFETY: `reovim_value_message` takes a static NUL-terminated C string on the main thread.
        unsafe {
            (crate::value::typval_retired::reovim_value_message)(
                c"E848: Too many syntax clusters".as_ptr().cast(),
            );
        }
        return 0;
    }
    let nul_pos = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let trimmed = &bytes[..nul_pos];
    let name = std::ffi::CString::new(trimmed).unwrap_or_default();
    let upper = trimmed.iter().map(u8::to_ascii_uppercase).collect();
    let new_len = with_store_mut(key, |store| {
        store.clusters.push(SynCluster {
            name,
            upper,
            list: None,
        });
        store.clusters.len() as i32
    });
    block.clusters.len = new_len;
    // STRICMP in C: ASCII case only, not the UTF-8 folding of strcmp_ic.
    if trimmed.eq_ignore_ascii_case(b"Spell") {
        block.spell_cluster = length + 23000;
    }
    if trimmed.eq_ignore_ascii_case(b"NoSpell") {
        block.nospell_cluster = length + 23000;
    }
    length + 23000
}
fn get_group_name_bytes(arg: &[u8]) -> (usize, Option<usize>) {
    let end = skiptowhite_offset(arg);
    let next = end + skipwhite_offset(&arg[end..]);
    let first = arg.first().copied().unwrap_or(0);
    if matches!(first, 0 | b'\n' | b'|' | b'"') || next >= arg.len() {
        (end, None)
    } else {
        (end, Some(next))
    }
}

fn syntime_clear() {
    if !crate::value::window::host::curwin_live().is_some_and(syntax_present) {
        syn_translated_msg(c"No Syntax items defined for this buffer");
        return;
    }
    with_store_mut(block_key(window_block()), |store| {
        for pat in &mut store.patterns {
            pat.time.clear();
        }
    });
}
#[repr(C)]
pub struct TimeEntry {
    total: u64,
    count: i32,
    matched: i32,
    slowest: u64,
    average: u64,
    id: i32,
    pattern: Option<std::ffi::CString>,
}
fn compare_syntime_totals(a: u64, b: u64) -> i32 {
    if a == b {
        0
    } else if (b.wrapping_sub(a) as i64) < 0 {
        -1
    } else {
        1
    }
}
fn syntime_arg_name(index: i32) -> Option<&'static core::ffi::CStr> {
    match index {
        0 => Some(c"on"),
        1 => Some(c"off"),
        2 => Some(c"clear"),
        3 => Some(c"report"),
        _ => None,
    }
}
fn get_syntime_arg(_xp: *mut c_void, index: i32) -> *mut u8 {
    syntime_arg_name(index).map_or(ptr::null_mut(), |name| name.as_ptr().cast_mut().cast())
}
export!(safe_entry "get_syntime_arg", entry_get_syntime_arg, reovim_get_syntime_arg, get_syntime_arg,(_xp:*mut c_void,index:i32)->*mut u8);
fn syn_get_sub_char() -> i32 {
    with_rt(|rt| rt.current_sub_char)
}
export!(safe_entry "syn_get_sub_char", entry_syn_get_sub_char, reovim_syn_get_sub_char, syn_get_sub_char,()->i32);
fn skipwhite_offset(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|&byte| byte != b' ' && byte != b'\t')
        .unwrap_or(bytes.len())
}
fn skiptowhite_offset(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|&byte| byte == b' ' || byte == b'\t')
        .unwrap_or(bytes.len())
}
use crate::menu::registry::skipwhite;
fn ends_command(byte: u8) -> bool {
    matches!(byte, 0 | b'|' | b'"' | b'\n')
}
fn command_argument(args: &crate::value::abi_types::Exarg) -> *mut u8 {
    args.arg
}
fn command_skipped(args: &crate::value::abi_types::Exarg) -> bool {
    args.skip != 0
}
fn command_next(args: &mut crate::value::abi_types::Exarg, p: *mut u8) {
    args.nextcmd = p;
}
fn parse_syn_conceal_arg(arg: &[u8]) -> Option<Option<i32>> {
    if arg.is_empty() {
        return Some(None);
    }
    let word = &arg[..skiptowhite_offset(arg)];
    if word.eq_ignore_ascii_case(b"on") {
        Some(Some(1))
    } else if word.eq_ignore_ascii_case(b"off") {
        Some(Some(0))
    } else {
        None
    }
}

fn parse_syn_case_arg(arg: &[u8]) -> Option<Option<i32>> {
    if arg.is_empty() {
        return Some(None);
    }
    let word = &arg[..skiptowhite_offset(arg)];
    if word.eq_ignore_ascii_case(b"match") {
        Some(Some(0))
    } else if word.eq_ignore_ascii_case(b"ignore") {
        Some(Some(1))
    } else {
        None
    }
}

/// Parses `:syntax foldlevel` arguments.
/// Returns `Ok(None)` for empty query, `Ok(Some(0|1))` for `start`/`minimum`,
/// or `Err(offset)` pointing to the invalid or trailing argument.
fn parse_syn_foldlevel_arg(arg: &[u8]) -> Result<Option<i32>, usize> {
    if arg.is_empty() {
        return Ok(None);
    }
    let end = skiptowhite_offset(arg);
    let word = &arg[..end];
    let val = if word.eq_ignore_ascii_case(b"start") {
        0
    } else if word.eq_ignore_ascii_case(b"minimum") {
        1
    } else {
        return Err(0);
    };
    let rest = end + skipwhite_offset(&arg[end..]);
    if rest < arg.len() {
        return Err(rest);
    }
    Ok(Some(val))
}

fn parse_syn_spell_arg(arg: &[u8]) -> Option<Option<i32>> {
    if arg.is_empty() {
        return Some(None);
    }
    let word = &arg[..skiptowhite_offset(arg)];
    if word.eq_ignore_ascii_case(b"toplevel") {
        Some(Some(1))
    } else if word.eq_ignore_ascii_case(b"notoplevel") {
        Some(Some(2))
    } else if word.eq_ignore_ascii_case(b"default") {
        Some(Some(0))
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SynToggleCmd {
    Conceal,
    Case,
    Foldlevel,
    Spell,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SynToggleOutcome {
    Done { redraw: bool },
    Message(&'static core::ffi::CStr, bool),
    IllegalArg(usize),
}

fn apply_syn_toggle_cmd(
    cmd: SynToggleCmd,
    block: &mut SynBlock,
    arg_bytes: &[u8],
) -> SynToggleOutcome {
    match cmd {
        SynToggleCmd::Conceal => match parse_syn_conceal_arg(arg_bytes) {
            Some(None) => SynToggleOutcome::Message(
                if block.conceal != 0 {
                    c"syntax conceal on"
                } else {
                    c"syntax conceal off"
                },
                false,
            ),
            Some(Some(val)) => {
                block.conceal = val;
                SynToggleOutcome::Done { redraw: false }
            }
            None => SynToggleOutcome::IllegalArg(0),
        },
        SynToggleCmd::Case => match parse_syn_case_arg(arg_bytes) {
            Some(None) => SynToggleOutcome::Message(
                if block.ic != 0 {
                    c"syntax case ignore"
                } else {
                    c"syntax case match"
                },
                false,
            ),
            Some(Some(val)) => {
                block.ic = val;
                SynToggleOutcome::Done { redraw: false }
            }
            None => SynToggleOutcome::IllegalArg(0),
        },
        SynToggleCmd::Foldlevel => match parse_syn_foldlevel_arg(arg_bytes) {
            Ok(None) => match block.foldlevel {
                0 => SynToggleOutcome::Message(c"syntax foldlevel start", false),
                1 => SynToggleOutcome::Message(c"syntax foldlevel minimum", false),
                _ => SynToggleOutcome::Done { redraw: false },
            },
            Ok(Some(val)) => {
                block.foldlevel = val;
                SynToggleOutcome::Done { redraw: false }
            }
            Err(0) => SynToggleOutcome::IllegalArg(0),
            Err(rest_off) => {
                let word = &arg_bytes[..skiptowhite_offset(arg_bytes)];
                block.foldlevel = i32::from(word.eq_ignore_ascii_case(b"minimum"));
                SynToggleOutcome::IllegalArg(rest_off)
            }
        },
        SynToggleCmd::Spell => match parse_syn_spell_arg(arg_bytes) {
            Some(None) => SynToggleOutcome::Message(
                match block.spell {
                    1 => c"syntax spell toplevel",
                    2 => c"syntax spell notoplevel",
                    _ => c"syntax spell default",
                },
                true,
            ),
            Some(Some(val)) => {
                block.spell = val;
                SynToggleOutcome::Done { redraw: true }
            }
            None => SynToggleOutcome::IllegalArg(0),
        },
    }
}

fn syn_cmd_toggle(args: &mut crate::value::abi_types::Exarg, cmd: SynToggleCmd) {
    // SAFETY: `args.arg`, `window_block()`, and `curwin()` are live on the main editor thread.
    unsafe {
        let arg = command_argument(args);
        command_next(args, syn_hf::find_nextcmd(arg));
        if command_skipped(args) {
            return;
        }
        let arg_bytes = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        match apply_syn_toggle_cmd(cmd, &mut *window_block(), arg_bytes) {
            SynToggleOutcome::Done { redraw } => {
                if redraw {
                    reovim_syntax_redraw(syn_hf::curwin(), 40);
                }
            }
            SynToggleOutcome::Message(msg, redraw) => {
                syn_hf::error(21, msg.as_ptr().cast());
                if redraw {
                    reovim_syntax_redraw(syn_hf::curwin(), 40);
                }
            }
            SynToggleOutcome::IllegalArg(off) => syn_hf::error(0, arg.add(off)),
        }
    }
}
fn syn_cmd_iskeyword(args: &mut crate::value::abi_types::Exarg, _syncing: i32) {
    // SAFETY: `args.arg`, `curbuf()`, `curwin()`, and `window_block()` are live on the main thread.
    unsafe {
        if command_skipped(args) {
            return;
        }
        let arg = skipwhite(command_argument(args));
        if *arg == 0 {
            syn_hf::puts(c"\n".as_ptr().cast());
            let option = load::<*mut u8>(window_block().cast(), syn_hf::block_isk());
            if option != empty_option() {
                syn_hf::puts(c"syntax iskeyword ".as_ptr().cast());
                syn_hf::msg_outtrans(option, 0, false);
            } else {
                let text = syn_hf::translate(c"syntax iskeyword not set".as_ptr().cast());
                syn_hf::msg_outtrans(text, 0, false);
            }
        } else {
            // Original prefix match accepts any argument beginning with 'clear'.
            let arg_bytes = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
            let mut curbuf_live =
                crate::value::window::host::curbuf_live_mut().expect("live curbuf");
            let curbuf = curbuf_live.as_ptr();
            if arg_bytes.len() >= 5 && arg_bytes[..5].eq_ignore_ascii_case(b"clear") {
                let buf_tab = curbuf_live.read(buf::CHARTAB);
                *field::<[u64; 4]>(window_block().cast(), syn_hf::block_chartab()) = buf_tab;
                syn_hf::clear_option(field(window_block().cast(), syn_hf::block_isk()));
            } else {
                let saved = curbuf_live.read(buf::CHARTAB);
                let option = curbuf_live.read(buf::KEYWORD_OPTION);
                curbuf_live.write(buf::KEYWORD_OPTION, syn_hf::duplicate(arg));
                let _ = syn_hf::init_chartab(curbuf, false);
                let updated = curbuf_live.read(buf::CHARTAB);
                *field::<[u64; 4]>(window_block().cast(), syn_hf::block_chartab()) = updated;
                curbuf_live.write(buf::CHARTAB, saved);
                syn_hf::clear_option(field(window_block().cast(), syn_hf::block_isk()));
                *field::<*mut u8>(window_block().cast(), syn_hf::block_isk()) =
                    curbuf_live.read(buf::KEYWORD_OPTION);
                curbuf_live.write(buf::KEYWORD_OPTION, option);
            }
        }
        reovim_syntax_redraw(syn_hf::curwin(), 40);
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SynItemToken<'a> {
    Cluster(&'a [u8]),
    Group(&'a [u8]),
}

/// Parses the next syntax item token (`@cluster` or `group`) up to ASCII whitespace,
/// returning `(token, next_offset)` or `None` at command end.
fn next_syn_item_token(bytes: &[u8]) -> Option<(SynItemToken<'_>, usize)> {
    let first = *bytes.first()?;
    if ends_command(first) {
        return None;
    }
    let end = skiptowhite_offset(bytes);
    let token = if first == b'@' {
        SynItemToken::Cluster(&bytes[1..end])
    } else {
        SynItemToken::Group(&bytes[..end])
    };
    let next = end + skipwhite_offset(&bytes[end..]);
    Some((token, next))
}

fn syn_cmd_clear(args: &mut crate::value::abi_types::Exarg, syncing: i32) {
    // SAFETY: `args.arg`, `curwin()`, and `window_block()` are live on the main editor thread.
    unsafe {
        let arg = command_argument(args);
        command_next(args, syn_hf::find_nextcmd(arg));
        if command_skipped(args) || (*window_block()).topgroup != 0 {
            return;
        }
        if ends_command(*arg) {
            if syncing != 0 {
                syntax_sync_clear();
            } else {
                syntax_clear(&mut *window_block());
                let is_buf_syn = crate::value::window::host::curwin_live()
                    .and_then(|w| w.buffer())
                    .is_some_and(|b| {
                        window_block() == b.field_ptr(buf::SYNBLOCK).cast::<SynBlock>()
                    });
                if is_buf_syn {
                    syn_hf::unlet(c"b:current_syntax".as_ptr().cast(), 16, true);
                }
                syn_hf::unlet(c"w:current_syntax".as_ptr().cast(), 16, true);
            }
        } else {
            let rest_bytes = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
            let mut pos = 0usize;
            while let Some((token, next_pos)) = next_syn_item_token(&rest_bytes[pos..]) {
                let cur_arg = arg.add(pos);
                match token {
                    SynItemToken::Cluster(cluster_name) => {
                        let id = find_cluster_id_slice(block_key(window_block()), cluster_name);
                        if id == 0 {
                            syn_hf::error(1, cur_arg);
                            break;
                        }
                        let cluster_idx = (id - 23000) as usize;
                        with_store_mut(block_key(window_block()), |store| {
                            store.clusters[cluster_idx].list = None;
                        });
                    }
                    SynItemToken::Group(group_name) => {
                        let id = reovim_syntax_group_id(cur_arg, group_name.len());
                        if id == 0 {
                            syn_hf::error(3, cur_arg);
                            break;
                        }
                        syn_clear_one(&mut *window_block(), id, syncing != 0);
                    }
                }
                pos += next_pos;
            }
        }
        reovim_syntax_redraw_buffer(35);
        syn_stack_free_all(&mut *window_block());
    }
}
fn syn_print_sync_info(block: &SynBlock, include_lines: bool) {
    // SAFETY: `syn_print_sync_info` upholds native syntax message host invariants.
    unsafe {
        if include_lines && (block.sync_maxlines > 0 || block.sync_minlines > 0) {
            syn_hf::puts(c"; ".as_ptr().cast());
            if block.sync_minlines == i32::MAX {
                syn_hf::puts(syn_hf::translate(c"from the first line".as_ptr().cast()));
            } else {
                if block.sync_minlines > 0 {
                    syn_hf::puts(syn_hf::translate(c"minimal ".as_ptr().cast()));
                    syn_hf::outnum(block.sync_minlines);
                    if block.sync_maxlines != 0 {
                        syn_hf::puts(c", ".as_ptr().cast());
                    }
                }
                if block.sync_maxlines > 0 {
                    syn_hf::puts(syn_hf::translate(c"maximal ".as_ptr().cast()));
                    syn_hf::outnum(block.sync_maxlines);
                }
                syn_hf::puts(syn_hf::translate(c" lines before top line".as_ptr().cast()));
            }
        }
        if block.sync_linebreaks > 0 {
            syn_hf::puts(syn_hf::translate(c"; match ".as_ptr().cast()));
            syn_hf::outnum(block.sync_linebreaks);
            syn_hf::puts(syn_hf::translate(c" line breaks".as_ptr().cast()));
        }
    }
}
#[repr(C)]
pub struct KeyValue {
    key: i32,
    value: *mut u8,
    length: usize,
}
/// Decoded entry from a `0`-terminated syntax group/cluster ID list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SyntaxIdEntry {
    All,
    AllBut,
    Top,
    Contained,
    Cluster(i32),
    Group(i32),
}

/// Classify a single non-zero syntax ID list entry into a typed `SyntaxIdEntry`.
pub(crate) fn classify_syntax_id(raw_id: i16, has_next: bool) -> SyntaxIdEntry {
    let id = i32::from(raw_id);
    if (20000..21000).contains(&id) {
        if has_next {
            SyntaxIdEntry::AllBut
        } else {
            SyntaxIdEntry::All
        }
    } else if (21000..22000).contains(&id) {
        SyntaxIdEntry::Top
    } else if (22000..23000).contains(&id) {
        SyntaxIdEntry::Contained
    } else if id >= 23000 {
        SyntaxIdEntry::Cluster(id - 23000)
    } else {
        SyntaxIdEntry::Group(id - 1)
    }
}

fn put_id_list(name: &core::ffi::CStr, ids: &[i16], hl_id: i32) {
    // SAFETY: `put_id_list` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        syn_hf::puts_hl(name.as_ptr().cast(), hl_id, false);
        syn_hf::putchar(i32::from(b'='));
        for (idx, &raw_id) in ids.iter().enumerate() {
            let has_next = idx + 1 < ids.len();
            match classify_syntax_id(raw_id, has_next) {
                SyntaxIdEntry::AllBut => syn_hf::puts(c"ALLBUT".as_ptr().cast()),
                SyntaxIdEntry::All => syn_hf::puts(c"ALL".as_ptr().cast()),
                SyntaxIdEntry::Top => syn_hf::puts(c"TOP".as_ptr().cast()),
                SyntaxIdEntry::Contained => syn_hf::puts(c"CONTAINED".as_ptr().cast()),
                SyntaxIdEntry::Cluster(cluster_idx) => {
                    syn_hf::putchar(i32::from(b'@'));
                    let name = with_clusters(block_key(window_block()), |clusters| {
                        clusters[cluster_idx as usize].name.clone()
                    });
                    syn_hf::msg_outtrans(name.as_ptr().cast(), 0, false);
                }
                SyntaxIdEntry::Group(group_idx) => {
                    syn_hf::msg_outtrans(reovim_syntax_group_name(group_idx), 0, false);
                }
            }
            if has_next {
                syn_hf::putchar(i32::from(b','));
            }
        }
        syn_hf::putchar(i32::from(b' '));
    }
}
fn syn_list_cluster(index: i32) {
    // SAFETY: `window_block().clusters` and message host outputs are live on the main editor thread.
    unsafe {
        let mut end_column = 15;
        syn_hf::putchar(i32::from(b'\n'));
        let (name, list) = with_clusters(block_key(window_block()), |clusters| {
            let entry = &clusters[index as usize];
            (entry.name.clone(), entry.list.clone())
        });
        syn_hf::msg_outtrans(name.as_ptr().cast(), 0, false);
        if reovim_base::editor_globals::msg_col() >= end_column {
            end_column = reovim_base::editor_globals::msg_col() + 1;
        }
        let cols = syn_hf::columns();
        if cols <= end_column {
            end_column = cols - 1;
        }
        syn_hf::advance_col(end_column);
        if let Some(ref list) = list {
            put_id_list(c"cluster", list, syn_hf::directory_highlight());
        } else {
            syn_hf::puts_hl(
                c"cluster".as_ptr().cast(),
                syn_hf::directory_highlight(),
                false,
            );
            syn_hf::puts(c"=NONE".as_ptr().cast());
        }
    }
}
fn put_pattern(name: &core::ffi::CStr, delimiter: i32, pat: &SynPattern, hl_id: i32) {
    // SAFETY: `name` and `pat.pattern` are NUL-terminated C strings; message host is live on the main thread.
    unsafe {
        if syn_hf::last_matchgroup() != i32::from(pat.match_id) {
            syn_hf::set_last_matchgroup(i32::from(pat.match_id));
            syn_hf::puts_hl(c"matchgroup".as_ptr().cast(), hl_id, false);
            syn_hf::putchar(i32::from(b'='));
            syn_hf::msg_outtrans(
                if syn_hf::last_matchgroup() == 0 {
                    c"NONE".as_ptr().cast_mut().cast()
                } else {
                    reovim_syntax_group_name(syn_hf::last_matchgroup() - 1)
                },
                0,
                false,
            );
            syn_hf::putchar(i32::from(b' '));
        }
        syn_hf::puts_hl(name.as_ptr().cast(), hl_id, false);
        syn_hf::putchar(delimiter);
        let pat_bytes = pat.pattern_bytes();
        let sep = b"/+=-#@\"|'^&"
            .iter()
            .copied()
            .find(|b| !pat_bytes.contains(b))
            .unwrap_or(b'/');
        syn_hf::putchar(i32::from(sep));
        syn_hf::msg_outtrans(pat.pattern_cstr_ptr().cast_mut(), 0, false);
        syn_hf::putchar(i32::from(sep));
        let names = [c"ms=", c"me=", c"hs=", c"he=", c"rs=", c"re=", c"lc="];
        let mut first = true;
        for (i, name) in names.iter().enumerate() {
            let mask = 1 << i;
            if i32::from(pat.off_flags) & (mask + (mask << 7)) == 0 {
                continue;
            }
            if !first {
                syn_hf::putchar(i32::from(b','));
            }
            syn_hf::puts(name.as_ptr().cast());
            let n = pat.offsets[i];
            if i != 6 {
                syn_hf::putchar(i32::from(if i32::from(pat.off_flags) & mask != 0 {
                    b's'
                } else {
                    b'e'
                }));
                if n > 0 {
                    syn_hf::putchar(i32::from(b'+'));
                }
            }
            if n != 0 || i == 6 {
                syn_hf::outnum(n);
            }
            first = false;
        }
        syn_hf::putchar(i32::from(b' '));
    }
}
fn find_endpos(mut index: i32, start: &Pos, out: EndPosTarget<'_>, start_ext: *mut ExtMatch) {
    let (syn_block, syn_buf) = with_rt(|rt| (rt.syn_block, rt.syn_buf));
    let key = block_key(syn_block);
    if index < 0 {
        return;
    }
    let initial_kind = with_patterns(key, |pats| pats[index as usize].kind);
    if initial_kind != 2 {
        *out.highlight_end = *start;
        return;
    }
    with_patterns(key, |pats| {
        while pats[index as usize].kind == 2 {
            index += 1;
        }
    });
    let skip_idx = with_patterns(key, |pats| {
        if pats[index as usize].kind == 4 {
            let s = index;
            index += 1;
            Some(s)
        } else {
            None
        }
    });
    syn_set_ext_in(start_ext);
    let mut column = start.col;
    let first_end = index;
    let mut best = empty_multi_match();
    let mut m = empty_multi_match();
    let chartab_guard = ChartabGuard::install();
    let mut had_match = false;
    let pat_len = with_patterns(key, |pats| pats.len() as i32);
    loop {
        let mut best_index = -1;
        index = first_end;
        while index < pat_len {
            let mut pat = with_patterns(key, |pats| pats[index as usize].clone());
            if pat.kind != 3 {
                break;
            }
            let leading = (column - pat.offsets[6]).max(0);
            m.ic = pat.ic;
            m.prog = pat.prog.cast();
            let matched = syn_regexec(&mut m, start.line, leading, &mut pat.time);
            with_store_mut(key, |store| {
                store.patterns[index as usize].prog = m.prog.cast();
                store.patterns[index as usize].time = pat.time;
            });
            if matched && (best_index == -1 || m.start[0].col < best.start[0].col) {
                best_index = index;
                best.start[0] = m.start[0];
                best.end[0] = m.end[0];
            }
            index += 1;
        }
        if best_index == -1 {
            break;
        }
        if let Some(si) = skip_idx {
            let mut skip_pat = with_patterns(key, |pats| pats[si as usize].clone());
            let leading = (column - skip_pat.offsets[6]).max(0);
            m.ic = skip_pat.ic;
            m.prog = skip_pat.prog.cast();
            let matched = syn_regexec(&mut m, start.line, leading, &mut skip_pat.time);
            with_store_mut(key, |store| {
                store.patterns[si as usize].prog = m.prog.cast();
                store.patterns[si as usize].time = skip_pat.time;
            });
            if matched && m.start[0].col <= best.start[0].col {
                let mut pos = Pos { line: 0, col: 0 };
                syn_apply_match_offset(&mut pos, &m, &skip_pat, 1, 1, false);
                if pos.line > start.line {
                    break;
                }
                let len = syn_line_bytes(syn_buf, start.line).len() as i32;
                column = advance_skip_column(column, pos.col, m.end[0].col, len);
                if column >= len {
                    break;
                }
                continue;
            }
        }
        let pat = with_patterns(key, |pats| pats[best_index as usize].clone());
        syn_apply_match_offset(out.match_end, &best, &pat, 1, 1, false);
        if out.match_end.line == start.line && out.match_end.col < start.col {
            out.match_end.col = start.col;
        }
        syn_apply_match_offset(out.end_end, &best, &pat, 3, 1, false);
        if out.end_end.line == start.line && out.end_end.col < start.col {
            out.end_end.col = start.col;
        }
        clamp_pos(out.end_end, *out.match_end);
        if pat.match_id != pat.syn.id && pat.match_id != 0 {
            *out.end_index = best_index;
            *out.highlight_end = if i32::from(pat.off_flags) & (1 << (5 + 7)) != 0 {
                best.end[0]
            } else {
                best.start[0]
            };
            out.highlight_end.col += pat.offsets[5];
            if out.highlight_end.line == start.line && out.highlight_end.col < start.col {
                out.highlight_end.col = start.col;
            }
            clamp_pos(out.highlight_end, *out.match_end);
            *out.match_end = *out.highlight_end;
        } else {
            *out.end_index = 0;
            *out.highlight_end = *out.end_end;
        }
        *out.flags = pat.flags;
        had_match = true;
        break;
    }
    if !had_match {
        out.match_end.line = 0;
    }
    drop(chartab_guard);
    syn_set_ext_in(ptr::null_mut());
}
#[derive(Clone, Debug, PartialEq, Eq, Default)]
struct KeywordListState {
    contained: i32,
    next: Option<IdList>,
    containedin: Option<IdList>,
    skipnl: i32,
    skipwhite: i32,
    skipempty: i32,
}

impl KeywordListState {
    fn needs_newline(&self, flags: i32, cont_in: Option<&IdList>, next: Option<&IdList>) -> bool {
        self.contained != flags & 1
            || self.skipnl != flags & 0x80
            || self.skipwhite != flags & 0x100
            || self.skipempty != flags & 0x200
            || !id_list_opt_ptr_eq(self.containedin.as_ref(), cont_in)
            || !id_list_opt_ptr_eq(self.next.as_ref(), next)
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

fn syn_list_keywords(key: usize, id: i32, ic: bool, mut did_header: bool, hl_id: i32) -> bool {
    with_store(key, |store| {
        let table = if ic {
            &store.keywords_ic
        } else {
            &store.keywords
        };
        if table.is_empty() {
            return did_header;
        }
        let mut prev = KeywordListState::default();
        for entries in table.values() {
            if syn_hf::got_int() {
                break;
            }
            for entry in entries.iter().rev() {
                if syn_hf::got_int() {
                    break;
                }
                if i32::from(entry.syn.id) != id {
                    continue;
                }
                let force_newline = prev.needs_newline(
                    entry.flags,
                    entry.syn.cont_in_list.as_ref(),
                    entry.next_list.as_ref(),
                );
                let outlen = if force_newline {
                    0
                } else {
                    entry.name.as_bytes().len() as i32
                };
                // SAFETY: `syn_list_keywords` upholds native syntax pointer and host message lifetime invariants.
                unsafe {
                    if reovim_syntax_list_header(did_header, outlen, id, force_newline) {
                        prev.reset();
                    }
                    did_header = true;
                    if prev.contained != entry.flags & 1 {
                        syn_hf::puts_hl(c"contained".as_ptr().cast(), hl_id, false);
                        syn_hf::putchar(32);
                        prev.contained = entry.flags & 1;
                    }
                    if !id_list_opt_ptr_eq(
                        entry.syn.cont_in_list.as_ref(),
                        prev.containedin.as_ref(),
                    ) {
                        put_id_list(
                            c"containedin",
                            entry.syn.cont_in_list.as_deref().unwrap_or(&[]),
                            hl_id,
                        );
                        syn_hf::putchar(32);
                        prev.containedin = entry.syn.cont_in_list.clone();
                    }
                    if !id_list_opt_ptr_eq(entry.next_list.as_ref(), prev.next.as_ref()) {
                        put_id_list(
                            c"nextgroup",
                            entry.next_list.as_deref().unwrap_or(&[]),
                            hl_id,
                        );
                        syn_hf::putchar(32);
                        prev.next = entry.next_list.clone();
                        if entry.flags & 0x80 != 0 {
                            syn_hf::puts_hl(c"skipnl".as_ptr().cast(), hl_id, false);
                            syn_hf::putchar(32);
                            prev.skipnl = entry.flags & 0x80;
                        }
                        if entry.flags & 0x100 != 0 {
                            syn_hf::puts_hl(c"skipwhite".as_ptr().cast(), hl_id, false);
                            syn_hf::putchar(32);
                            prev.skipwhite = entry.flags & 0x100;
                        }
                        if entry.flags & 0x200 != 0 {
                            syn_hf::puts_hl(c"skipempty".as_ptr().cast(), hl_id, false);
                            syn_hf::putchar(32);
                            prev.skipempty = entry.flags & 0x200;
                        }
                    }
                    syn_hf::msg_outtrans(entry.name.as_ptr().cast(), 0, false);
                }
            }
        }
        did_header
    })
    .unwrap_or(did_header)
}
fn syn_list_one(id: i32, syncing: bool, link_only: bool) {
    let block = window_block();
    let key = block_key(block);
    // SAFETY: `window_block()` and message host outputs are live on the main editor thread.
    unsafe {
        let mut did_header = false;
        let hl_id = syn_hf::directory_highlight();
        if !syncing {
            did_header = syn_list_keywords(key, id, false, false, hl_id);
            did_header = syn_list_keywords(key, id, true, did_header, hl_id);
        }
        let pat_len = with_patterns(key, |pats| pats.len() as i32);
        let mut index = 0;
        while index < pat_len && !syn_hf::got_int() {
            let pat = with_patterns(key, |pats| pats[index as usize].clone());
            if i32::from(pat.syn.id) != id || pat.syncing != syncing {
                index += 1;
                continue;
            }
            reovim_syntax_list_header(did_header, 0, id, true);
            did_header = true;
            syn_hf::set_last_matchgroup(0);
            if pat.kind == 1 {
                put_pattern(c"match", 32, &pat, hl_id);
                syn_hf::putchar(32);
            } else if pat.kind == 2 {
                while index < pat_len && with_patterns(key, |pats| pats[index as usize].kind == 2) {
                    let p = with_patterns(key, |pats| pats[index as usize].clone());
                    put_pattern(c"start", 61, &p, hl_id);
                    index += 1;
                }
                if index < pat_len && with_patterns(key, |pats| pats[index as usize].kind == 4) {
                    let p = with_patterns(key, |pats| pats[index as usize].clone());
                    put_pattern(c"skip", 61, &p, hl_id);
                    index += 1;
                }
                while index < pat_len && with_patterns(key, |pats| pats[index as usize].kind == 3) {
                    let p = with_patterns(key, |pats| pats[index as usize].clone());
                    put_pattern(c"end", 61, &p, hl_id);
                    index += 1;
                }
                index -= 1;
                syn_hf::putchar(32);
            }
            let names = [
                (0x1000, c"display"),
                (1, c"contained"),
                (4, c"oneline"),
                (HL_KEEPEND, c"keepend"),
                (HL_EXTEND, c"extend"),
                (0x800, c"excludenl"),
                (HL_TRANSP, c"transparent"),
                (HL_FOLD, c"fold"),
                (HL_CONCEAL, c"conceal"),
                (0x40000, c"concealends"),
            ];
            for (flag, name) in names {
                if pat.flags & flag != 0 {
                    syn_hf::puts_hl(name.as_ptr().cast(), hl_id, false);
                    syn_hf::putchar(32);
                }
            }
            if let Some(ref cont_list) = pat.cont_list {
                put_id_list(c"contains", cont_list, hl_id);
            }
            if let Some(ref cont_in_list) = pat.syn.cont_in_list {
                put_id_list(c"containedin", cont_in_list, hl_id);
            }
            if let Some(ref next_list) = pat.next_list {
                put_id_list(c"nextgroup", next_list, hl_id);
                for (flag, name) in [
                    (0x100, c"skipwhite"),
                    (0x80, c"skipnl"),
                    (0x200, c"skipempty"),
                ] {
                    if pat.flags & flag != 0 {
                        syn_hf::puts_hl(name.as_ptr().cast(), hl_id, false);
                        syn_hf::putchar(32);
                    }
                }
            }
            if pat.flags & HL_SYNC != 0 {
                syn_hf::puts_hl(
                    if pat.flags & 0x10 != 0 {
                        c"grouphere".as_ptr().cast()
                    } else {
                        c"groupthere".as_ptr().cast()
                    },
                    hl_id,
                    false,
                );
                syn_hf::putchar(32);
                if pat.sync_idx >= 0 {
                    let target_id =
                        with_patterns(key, |pats| i32::from(pats[pat.sync_idx as usize].syn.id));
                    syn_hf::msg_outtrans(reovim_syntax_group_name(target_id - 1), 0, false);
                } else {
                    syn_hf::puts(c"NONE".as_ptr().cast());
                }
                syn_hf::putchar(32);
            }
            index += 1;
        }
        if reovim_syntax_group_link(id - 1) != 0 && (did_header || link_only) && !syn_hf::got_int()
        {
            reovim_syntax_list_header(did_header, 0, id, true);
            syn_hf::puts_hl(c"links to".as_ptr().cast(), hl_id, false);
            syn_hf::putchar(32);
            syn_hf::msg_outtrans(
                reovim_syntax_group_name(reovim_syntax_group_link(id - 1) - 1),
                0,
                false,
            );
        }
    }
}
fn syn_cmd_list(args: &mut crate::value::abi_types::Exarg, syncing: i32) {
    // SAFETY: Static NUL-terminated literal passed to `msg_ext_set_kind` on the main thread.
    unsafe { crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast()) };
    // SAFETY: `args.arg`, `curwin()`, and `window_block()` are live on the main editor thread.
    unsafe {
        let mut arg = command_argument(args);
        command_next(args, syn_hf::find_nextcmd(arg));
        if command_skipped(args) {
            return;
        }
        if !crate::value::window::host::curwin_live().is_some_and(syntax_present) {
            syn_translated_msg(c"No Syntax items defined for this buffer");
            return;
        }
        if syncing != 0 {
            if (*window_block()).sync_flags & 1 != 0 {
                syn_hf::puts(syn_hf::translate(
                    c"syncing on C-style comments".as_ptr().cast(),
                ));
                syn_print_sync_info(&*window_block(), true);
            } else if (*window_block()).sync_flags & 2 != 0 {
                syn_hf::title(syn_hf::translate(
                    c"\n--- Syntax sync items ---".as_ptr().cast(),
                ));
                if (*window_block()).sync_minlines > 0
                    || (*window_block()).sync_maxlines > 0
                    || (*window_block()).sync_linebreaks > 0
                {
                    syn_hf::puts(syn_hf::translate(c"\nsyncing on items".as_ptr().cast()));
                    syn_print_sync_info(&*window_block(), true);
                }
                let mut id = 1;
                while id <= reovim_syntax_group_count() && !syn_hf::got_int() {
                    syn_list_one(id, true, false);
                    id += 1;
                }
            } else if (*window_block()).sync_minlines == 0 {
                syn_hf::puts(syn_hf::translate(c"no syncing".as_ptr().cast()));
            } else {
                if (*window_block()).sync_minlines == i32::MAX {
                    syn_hf::puts(syn_hf::translate(
                        c"syncing starts at the first line".as_ptr().cast(),
                    ));
                } else {
                    syn_hf::puts(syn_hf::translate(c"syncing starts ".as_ptr().cast()));
                    syn_hf::outnum((*window_block()).sync_minlines);
                    syn_hf::puts(syn_hf::translate(c" lines before top line".as_ptr().cast()));
                }
                syn_print_sync_info(&*window_block(), false);
            }
            return;
        }
        syn_hf::title(syn_hf::translate(c"\n--- Syntax items ---".as_ptr().cast()));
        if ends_command(*arg) {
            let mut id = 1;
            while id <= reovim_syntax_group_count() && !syn_hf::got_int() {
                syn_list_one(id, false, false);
                id += 1;
            }
            let cluster_len = with_clusters(block_key(window_block()), |c| c.len() as i32);
            id = 0;
            while id < cluster_len && !syn_hf::got_int() {
                syn_list_cluster(id);
                id += 1;
            }
        } else {
            let rest_bytes = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
            let mut pos = 0usize;
            while !syn_hf::got_int()
                && let Some((token, next_pos)) = next_syn_item_token(&rest_bytes[pos..])
            {
                let cur_arg = arg.add(pos);
                match token {
                    SynItemToken::Cluster(cluster_name) => {
                        let id = find_cluster_id_slice(block_key(window_block()), cluster_name);
                        if id == 0 {
                            syn_hf::error(2, cur_arg);
                        } else {
                            syn_list_cluster(id - 23000);
                        }
                    }
                    SynItemToken::Group(group_name) => {
                        let id = reovim_syntax_group_id(cur_arg, group_name.len());
                        if id == 0 {
                            syn_hf::error(3, cur_arg);
                        } else {
                            syn_list_one(id, false, true);
                        }
                    }
                }
                pos += next_pos;
            }
            arg = arg.add(pos);
        }
        command_next(args, syn_hf::check_nextcmd(arg));
    }
}
fn zeroed_exarg() -> crate::value::abi_types::Exarg {
    crate::value::abi_types::Exarg {
        arg: ptr::null_mut(),
        args: ptr::null_mut(),
        arglens: ptr::null_mut(),
        argc: 0,
        nextcmd: ptr::null_mut(),
        cmd: ptr::null_mut(),
        cmdlinep: ptr::null_mut(),
        cmdline_tofree: ptr::null_mut(),
        cmdidx: 0,
        argt: 0,
        skip: 0,
        forceit: 0,
        addr_count: 0,
        line1: 0,
        line2: 0,
        addr_type: 0,
        flags: 0,
        do_ecmd_cmd: ptr::null_mut(),
        do_ecmd_lnum: 0,
        append: 0,
        usefilter: 0,
        amount: 0,
        regname: 0,
        force_bin: 0,
        read_edit: 0,
        mkdir_p: 0,
        force_ff: 0,
        force_enc: 0,
        bad_char: 0,
        useridx: 0,
        errmsg: ptr::null_mut(),
        ea_getline: ptr::null(),
        cookie: ptr::null_mut(),
        cstack: ptr::null_mut(),
    }
}

fn syn_cmd_onoff(args: &mut crate::value::abi_types::Exarg, name: &core::ffi::CStr) {
    // SAFETY: `args.arg` and command execution host are live on the main editor thread.
    unsafe {
        command_next(args, syn_hf::check_nextcmd(command_argument(args)));
        if !command_skipped(args) {
            syn_hf::set_did_syntax_onoff(true);
            let mut command = [0u8; 100];
            command[..3].copy_from_slice(b"so ");
            let tmpl = c"$VIMRUNTIME/syntax/%s.vim".to_bytes();
            let _ = format_single_str_template_into(&mut command[3..], tmpl, name.to_bytes());
            syn_hf::command(command.as_mut_ptr());
        }
    }
}
fn syn_maybe_enable() {
    if !syn_hf::did_syntax_onoff() {
        let mut args = zeroed_exarg();
        args.arg = c"".as_ptr().cast_mut().cast();
        syn_cmd_onoff(&mut args, c"syntax");
    }
}
export!(safe_entry "syn_maybe_enable", entry_syn_maybe_enable, reovim_syn_maybe_enable, syn_maybe_enable,()->());
#[inline]
fn to_nul_terminated(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + 1);
    out.extend_from_slice(bytes);
    out.push(0);
    out
}

fn ex_syntax(args: &mut crate::value::abi_types::Exarg) {
    // SAFETY: `args.arg` points to a live NUL-terminated command argument on the main thread.
    unsafe {
        let arg = command_argument(args);
        syn_hf::set_syn_cmdlinep(args.cmdlinep);
        let arg_bytes = std::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        let name = ascii_alpha_prefix(arg_bytes);
        let end = arg.add(name.len());
        if command_skipped(args) {
            reovim_base::editor_globals::add_emsg_skip(1);
        }
        if let Some(i) = SYNTAX_SUBCOMMAND_NAMES
            .iter()
            .position(|subcmd| subcmd.to_bytes() == name)
        {
            args.arg = skipwhite(end);
            reovim_syntax_subcommand_call(i, args, 0);
        } else {
            let err_name = to_nul_terminated(name);
            syn_hf::error(4, err_name.as_ptr());
        }
        if command_skipped(args) {
            reovim_base::editor_globals::add_emsg_skip(-1);
        }
    }
}
export!(entry_body "ex_syntax", entry_ex_syntax, reovim_ex_syntax, (args:*mut c_void)->(), ex_syntax(&mut *args.cast::<crate::value::abi_types::Exarg>()));
fn ex_ownsyntax(args: &mut crate::value::abi_types::Exarg) {
    // SAFETY: `curwin()`, `curbuf()`, and `window_block()` are live on the main editor thread.
    unsafe {
        if let Some(mut curwin_live) = crate::value::window::host::curwin_live_mut() {
            let is_buf_syn = curwin_live
                .as_ref()
                .buffer()
                .is_some_and(|b| window_block() == b.field_ptr(buf::SYNBLOCK).cast::<SynBlock>());
            if is_buf_syn {
                let new_block: *mut SynBlock =
                    crate::allocation::xcalloc(1, syn_hf::block_size()).cast();
                curwin_live.write(win::SYNTAX, new_block.cast());
                crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*window_block()).keywords));
                crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*window_block()).keywords_ic));
                curwin_live.write(win::SPELL, 0);
                for offset in [
                    syn_hf::block_spc(),
                    syn_hf::block_spf(),
                    syn_hf::block_spl(),
                    syn_hf::block_spo(),
                    syn_hf::block_isk(),
                ] {
                    syn_hf::clear_option(field(window_block().cast(), offset));
                }
            }
        }
        let mut old = syn_hf::get_var(c"b:current_syntax".as_ptr().cast());
        if !old.is_null() {
            old = syn_hf::duplicate(old);
        }
        let curbuf_live = crate::value::window::host::curbuf_live().expect("live curbuf");
        let fname = curbuf_live.read(buf::FNAME);
        crate::autocmd::dispatch::reovim_autocmd_apply(
            110,
            command_argument(args),
            fname,
            true,
            curbuf_live.as_ptr(),
        );
        let new = syn_hf::get_var(c"b:current_syntax".as_ptr().cast());
        if !new.is_null() {
            syn_hf::set_var(c"w:current_syntax".as_ptr().cast(), new);
        }
        if old.is_null() {
            syn_hf::unlet(c"b:current_syntax".as_ptr().cast(), 16, true);
        } else {
            syn_hf::set_var(c"b:current_syntax".as_ptr().cast(), old);
            crate::allocation::xfree(old.cast());
        }
    }
}
export!(entry_body "ex_ownsyntax", entry_ex_ownsyntax, reovim_ex_ownsyntax, (args:*mut c_void)->(), ex_ownsyntax(&mut *args.cast::<crate::value::abi_types::Exarg>()));
fn ex_syntime(args: &mut crate::value::abi_types::Exarg) {
    // SAFETY: `ex_syntime` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let arg = command_argument(args);
        match std::ffi::CStr::from_ptr(arg.cast()).to_bytes() {
            b"on" => syn_hf::set_syn_time_on(true),
            b"off" => syn_hf::set_syn_time_on(false),
            b"clear" => syntime_clear(),
            b"report" => syntime_report(),
            _ => syn_hf::error(5, arg),
        }
    }
}
export!(entry_body "ex_syntime", entry_ex_syntime, reovim_ex_syntime, (args:*mut c_void)->(), ex_syntime(&mut *args.cast::<crate::value::abi_types::Exarg>()));
fn cmp_syntime_desc(a: u64, b: u64) -> core::cmp::Ordering {
    if a == b {
        core::cmp::Ordering::Equal
    } else if (b.wrapping_sub(a) as i64) < 0 {
        core::cmp::Ordering::Less
    } else {
        core::cmp::Ordering::Greater
    }
}
fn build_syntime_entries(
    patterns: &[SynPattern],
    mut divide: impl FnMut(u64, i32) -> u64,
) -> (Vec<TimeEntry>, u64, i32) {
    let mut entries = Vec::new();
    let mut total = 0u64;
    let mut total_count = 0i32;
    for pat in patterns {
        if pat.time.count > 0 {
            total = total.wrapping_add(pat.time.total);
            total_count += pat.time.count;
            entries.push(TimeEntry {
                total: pat.time.total,
                count: pat.time.count,
                matched: pat.time.matched,
                slowest: pat.time.slowest,
                average: divide(pat.time.total, pat.time.count),
                id: i32::from(pat.syn.id),
                pattern: pat.pattern.clone(),
            });
        }
    }
    entries.sort_by(|a, b| cmp_syntime_desc(a.total, b.total));
    (entries, total, total_count)
}

fn syntime_report() {
    if !crate::value::window::host::curwin_live().is_some_and(syntax_present) {
        syn_translated_msg(c"No Syntax items defined for this buffer");
        return;
    }
    // SAFETY: `window_block()` and profile/message hosts are live on the main thread.
    unsafe {
        let (entries, total, total_count) = with_patterns(block_key(window_block()), |patterns| {
            build_syntime_entries(patterns, |t, c| syn_hf::profile_divide(t, c))
        });
        let mut profile_buf = [0u8; 32];
        syn_hf::title(syn_hf::translate(
            c"  TOTAL      COUNT  MATCH   SLOWEST     AVERAGE   NAME               PATTERN"
                .as_ptr()
                .cast(),
        ));
        syn_hf::puts(c"\n".as_ptr().cast());
        for entry in &entries {
            if syn_hf::got_int() {
                break;
            }
            syn_hf::puts(reovim_features::profile::reovim_profile_msg(
                entry.total,
                profile_buf.as_mut_ptr(),
                profile_buf.len(),
            ));
            syn_hf::puts(c" ".as_ptr().cast());
            syn_hf::advance_col(13);
            syn_hf::outnum(entry.count);
            syn_hf::puts(c" ".as_ptr().cast());
            syn_hf::advance_col(20);
            syn_hf::outnum(entry.matched);
            syn_hf::puts(c" ".as_ptr().cast());
            syn_hf::advance_col(26);
            syn_hf::puts(reovim_features::profile::reovim_profile_msg(
                entry.slowest,
                profile_buf.as_mut_ptr(),
                profile_buf.len(),
            ));
            syn_hf::puts(c" ".as_ptr().cast());
            syn_hf::advance_col(38);
            syn_hf::puts(reovim_features::profile::reovim_profile_msg(
                entry.average,
                profile_buf.as_mut_ptr(),
                profile_buf.len(),
            ));
            syn_hf::puts(c" ".as_ptr().cast());
            syn_hf::advance_col(50);
            syn_hf::msg_outtrans(reovim_syntax_group_name(entry.id - 1), 0, false);
            syn_hf::puts(c" ".as_ptr().cast());
            syn_hf::advance_col(69);
            let cols = syn_hf::columns();
            let length = if cols < 80 { 20 } else { cols - 70 };
            let (pat_ptr, pat_len) = entry.pattern.as_deref().map_or((ptr::null_mut(), 0), |c| {
                (c.as_ptr().cast_mut().cast(), c.to_bytes().len() as i32)
            });
            let length = length.min(pat_len);
            syn_hf::msg_outtrans_len(pat_ptr, length, 0, false);
            syn_hf::puts(c"\n".as_ptr().cast());
        }
        if !syn_hf::got_int() {
            syn_hf::puts(c"\n".as_ptr().cast());
            syn_hf::puts(reovim_features::profile::reovim_profile_msg(
                total,
                profile_buf.as_mut_ptr(),
                profile_buf.len(),
            ));
            syn_hf::advance_col(13);
            syn_hf::outnum(total_count);
            syn_hf::puts(c"\n".as_ptr().cast());
        }
    }
}

fn reset_expand_highlight() {
    // SAFETY: `reset_expand_highlight` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        reovim_base::editor_globals::set_include_link(0);
        *include_default_ptr() = 0;
        reovim_base::editor_globals::set_include_none(0);
    }
}
export!(safe_entry "reset_expand_highlight", entry_reset_expand_highlight, reovim_reset_expand_highlight, reset_expand_highlight,()->());
unsafe fn set_context_in_echohl_cmd(xp: *mut c_void, arg: *const u8) {
    // SAFETY: `set_context_in_echohl_cmd` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        *field::<i32>(xp, syn_hf::xp_context()) = syn_hf::expand_highlight();
        *field::<*mut u8>(xp, syn_hf::xp_pattern()) = arg.cast_mut();
        reovim_base::editor_globals::set_include_none(1);
    }
}
export!(entry "set_context_in_echohl_cmd", entry_set_context_in_echohl_cmd, reovim_set_context_in_echohl_cmd, set_context_in_echohl_cmd,(xp:*mut c_void,arg:*const u8)->());
fn prefix_case_bytes(slice: &[u8], token: &[u8]) -> bool {
    slice.len() <= token.len() && slice.eq_ignore_ascii_case(&token[..slice.len()])
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SyntaxCmdContext {
    Subcommand,
    ExpandWhat { pattern_offset: usize, what: i32 },
    Highlight { pattern_offset: usize },
    Nothing { pattern_offset: usize },
}
fn classify_syntax_cmd_context(arg: &[u8]) -> SyntaxCmdContext {
    if arg.is_empty() {
        return SyntaxCmdContext::Subcommand;
    }
    let word_end = skiptowhite_offset(arg);
    if word_end == arg.len() {
        return SyntaxCmdContext::Subcommand;
    }
    let pattern_offset = word_end + skipwhite_offset(&arg[word_end..]);
    let after_pattern = pattern_offset + skiptowhite_offset(&arg[pattern_offset..]);
    if after_pattern < arg.len() {
        return SyntaxCmdContext::Nothing { pattern_offset };
    }
    let cmd = &arg[..word_end];
    if prefix_case_bytes(cmd, b"case") {
        SyntaxCmdContext::ExpandWhat {
            pattern_offset,
            what: 1,
        }
    } else if prefix_case_bytes(cmd, b"spell") {
        SyntaxCmdContext::ExpandWhat {
            pattern_offset,
            what: 2,
        }
    } else if prefix_case_bytes(cmd, b"sync") {
        SyntaxCmdContext::ExpandWhat {
            pattern_offset,
            what: 3,
        }
    } else if prefix_case_bytes(cmd, b"list") {
        if arg.get(pattern_offset) == Some(&b'@') {
            SyntaxCmdContext::ExpandWhat {
                pattern_offset,
                what: 4,
            }
        } else {
            SyntaxCmdContext::Highlight { pattern_offset }
        }
    } else if prefix_case_bytes(cmd, b"keyword")
        || prefix_case_bytes(cmd, b"region")
        || prefix_case_bytes(cmd, b"match")
    {
        SyntaxCmdContext::Highlight { pattern_offset }
    } else {
        SyntaxCmdContext::Nothing { pattern_offset }
    }
}
unsafe fn set_context_in_syntax_cmd(xp: *mut c_void, arg: *const u8) {
    // SAFETY: `set_context_in_syntax_cmd` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        *field::<i32>(xp, syn_hf::xp_context()) = syn_hf::expand_syntax();
        syn_hf::set_expand_what(0);
        *field::<*mut u8>(xp, syn_hf::xp_pattern()) = arg.cast_mut();
        reovim_base::editor_globals::set_include_link(0);
        *include_default_ptr() = 0;
        let bytes = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        match classify_syntax_cmd_context(bytes) {
            SyntaxCmdContext::Subcommand => {}
            SyntaxCmdContext::ExpandWhat {
                pattern_offset,
                what,
            } => {
                *field::<*mut u8>(xp, syn_hf::xp_pattern()) = arg.add(pattern_offset).cast_mut();
                syn_hf::set_expand_what(what);
            }
            SyntaxCmdContext::Highlight { pattern_offset } => {
                *field::<*mut u8>(xp, syn_hf::xp_pattern()) = arg.add(pattern_offset).cast_mut();
                *field::<i32>(xp, syn_hf::xp_context()) = syn_hf::expand_highlight();
            }
            SyntaxCmdContext::Nothing { pattern_offset } => {
                *field::<*mut u8>(xp, syn_hf::xp_pattern()) = arg.add(pattern_offset).cast_mut();
                *field::<i32>(xp, syn_hf::xp_context()) = syn_hf::expand_nothing();
            }
        }
    }
}
export!(entry "set_context_in_syntax_cmd", entry_set_context_in_syntax_cmd, reovim_set_context_in_syntax_cmd, set_context_in_syntax_cmd,(xp:*mut c_void,arg:*const u8)->());
unsafe fn get_syntax_name(xp: *mut c_void, index: i32) -> *mut u8 {
    match syn_hf::expand_what() {
        0 => {
            if index < 0 || index >= reovim_syntax_subcommand_count() as i32 {
                ptr::null_mut()
            } else {
                reovim_syntax_subcommand_name(index as usize)
            }
        }
        1 => [c"match".as_ptr(), c"ignore".as_ptr(), ptr::null()]
            .get(index as usize)
            .copied()
            .unwrap_or(ptr::null())
            .cast_mut()
            .cast(),
        2 => [
            c"toplevel".as_ptr(),
            c"notoplevel".as_ptr(),
            c"default".as_ptr(),
            ptr::null(),
        ]
        .get(index as usize)
        .copied()
        .unwrap_or(ptr::null())
        .cast_mut()
        .cast(),
        3 => [
            c"ccomment".as_ptr(),
            c"clear".as_ptr(),
            c"fromstart".as_ptr(),
            c"linebreaks=".as_ptr(),
            c"linecont".as_ptr(),
            c"lines=".as_ptr(),
            c"match".as_ptr(),
            c"maxlines=".as_ptr(),
            c"minlines=".as_ptr(),
            c"region".as_ptr(),
            ptr::null(),
        ]
        .get(index as usize)
        .copied()
        .unwrap_or(ptr::null())
        .cast_mut()
        .cast(),
        4 => {
            let source = with_clusters(block_key(window_block()), |clusters| {
                clusters
                    .get(index as usize)
                    .map(|c| c.name.as_bytes().to_vec())
            });
            if let Some(name) = source {
                // SAFETY: `xp` points to a live `expand_T` whose `xp_buf` holds `xp_buf_len()` bytes.
                unsafe {
                    let output = field::<u8>(xp, syn_hf::xp_buf());
                    let out_slice = core::slice::from_raw_parts_mut(output, syn_hf::xp_buf_len());
                    format_cluster_completion_name(&name, out_slice);
                    output
                }
            } else {
                ptr::null_mut()
            }
        }
        _ => ptr::null_mut(),
    }
}
export!(entry "get_syntax_name", entry_get_syntax_name, reovim_get_syntax_name, get_syntax_name,(xp:*mut c_void,index:i32)->*mut u8);
fn parse_syn_offset_int(bytes: &[u8]) -> (i32, usize) {
    let mut idx = 0;
    while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
        idx += 1;
    }
    let neg = match bytes.get(idx) {
        Some(b'-') => {
            idx += 1;
            true
        }
        Some(b'+') => {
            idx += 1;
            false
        }
        _ => false,
    };
    let digit_start = idx;
    let mut acc: i64 = 0;
    while idx < bytes.len() && bytes[idx].is_ascii_digit() {
        acc = acc
            .saturating_mul(10)
            .saturating_add(i64::from(bytes[idx] - b'0'));
        idx += 1;
    }
    if idx == digit_start {
        return (0, 0);
    }
    let val = if neg { -acc } else { acc };
    (val as i32, idx)
}
fn parse_syn_pattern_offsets(bytes: &[u8], offsets: &mut [i32; 7], off_flags: &mut i16) -> usize {
    const NAMES: [&[u8; 3]; 7] = [b"ms=", b"me=", b"hs=", b"he=", b"rs=", b"re=", b"lc="];
    let mut pos = 0;
    loop {
        let tail = &bytes[pos..];
        let Some(slot) = (0..7).rev().find(|&i| tail.starts_with(NAMES[i])) else {
            break;
        };
        let flag_bit = if slot == 6 {
            6
        } else {
            match tail.get(3) {
                Some(b's' | b'b') => slot,
                Some(b'e') => slot + 7,
                _ => break,
            }
        };
        *off_flags |= (1 << flag_bit) as i16;
        if slot == 6 {
            pos += 3;
            let (val, n) = parse_syn_offset_int(&bytes[pos..]);
            pos += n;
            offsets[6] = val;
            if *off_flags & 1 == 0 {
                *off_flags |= 1;
                offsets[0] = val;
            }
        } else {
            pos += 4;
            if bytes.get(pos) == Some(&b'+') {
                pos += 1;
                let (val, n) = parse_syn_offset_int(&bytes[pos..]);
                pos += n;
                offsets[slot] = val;
            } else if bytes.get(pos) == Some(&b'-') {
                pos += 1;
                let (val, n) = parse_syn_offset_int(&bytes[pos..]);
                pos += n;
                offsets[slot] = -val;
            }
        }
        if bytes.get(pos) != Some(&b',') {
            break;
        }
        pos += 1;
    }
    pos
}
fn get_syn_pattern(arg: *mut u8, pat: &mut SynPattern) -> *mut u8 {
    if arg.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: `arg` points to a live NUL-terminated command argument on the main editor thread.
    unsafe {
        let arg_bytes = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        if arg_bytes.len() < 3 {
            return ptr::null_mut();
        }
        let mut end = crate::regex::reovim_skip_regexp_ex(
            arg.add(1),
            i32::from(*arg as i8),
            1,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
        );
        if *end != *arg {
            syn_hf::error(7, arg);
            return ptr::null_mut();
        }
        let pat_len = end.offset_from(arg) as usize - 1;
        pat.pattern = std::ffi::CString::new(&arg_bytes[1..1 + pat_len]).ok();
        let saved = *syn_hf::cpo();
        *syn_hf::cpo() = empty_option();
        pat.prog = crate::regex::reovim_vim_regcomp(pat.pattern_cstr_ptr().cast_mut(), 1).cast();
        *syn_hf::cpo() = saved;
        if pat.prog.is_null() {
            return ptr::null_mut();
        }
        pat.ic = (*window_block()).ic;
        pat.time.clear();
        end = end.add(1);
        let tail = core::ffi::CStr::from_ptr(end.cast()).to_bytes();
        let consumed = parse_syn_pattern_offsets(tail, &mut pat.offsets, &mut pat.off_flags);
        end = end.add(consumed);
        if !ends_command(*end) && *end != b' ' && *end != b'\t' {
            syn_hf::error(8, arg);
            return ptr::null_mut();
        }
        skipwhite(end)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClusterOp {
    Contains,
    Add,
    Remove,
}

/// Parses a `:syntax cluster` sub-operation prefix (`add`, `remove`, or `contains`)
/// followed by ASCII whitespace or `'='`.
fn parse_cluster_op(bytes: &[u8]) -> Option<(usize, ClusterOp)> {
    const OPS: [(&[u8], ClusterOp); 3] = [
        (b"add", ClusterOp::Add),
        (b"remove", ClusterOp::Remove),
        (b"contains", ClusterOp::Contains),
    ];
    for (kw, op) in OPS {
        if bytes.len() > kw.len()
            && bytes[..kw.len()].eq_ignore_ascii_case(kw)
            && matches!(bytes[kw.len()], b' ' | b'\t' | b'=')
        {
            return Some((kw.len(), op));
        }
    }
    None
}

fn syn_cmd_cluster(args: &mut crate::value::abi_types::Exarg, _syncing: i32) {
    // SAFETY: `syn_cmd_cluster` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let arg = command_argument(args);
        let mut found = false;
        command_next(args, syn_hf::find_nextcmd(arg));
        if command_skipped(args) {
            return;
        }
        let arg_bytes = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        let (end_off, next_off) = get_group_name_bytes(arg_bytes);
        let mut rest = next_off.map_or(ptr::null_mut(), |off| arg.add(off));
        if !rest.is_null() {
            let mut id = syn_check_cluster(&mut *window_block(), &arg_bytes[..end_off]);
            if id == 0 {
                return;
            }
            id -= 23000;
            loop {
                let bytes = std::ffi::CStr::from_ptr(rest.cast()).to_bytes();
                let Some((len, op)) = parse_cluster_op(bytes) else {
                    break;
                };
                let mut list: Option<IdList> = None;
                if get_id_list(&mut rest, len as i32, &mut list, command_skipped(args)) == 0 {
                    syn_hf::error(5, rest);
                    break;
                }
                if id >= 0
                    && let Some(ref list_slice) = list
                {
                    with_store_mut(block_key(window_block()), |store| {
                        syn_combine_list_slice(
                            &mut store.clusters[id as usize].list,
                            list_slice,
                            op,
                        );
                    });
                }
                found = true;
            }
            if found {
                reovim_syntax_redraw_buffer(35);
                syn_stack_free_all(&mut *window_block());
            }
        }
        if !found {
            syn_hf::plain_error(c"E400: No cluster specified".as_ptr().cast());
        }
        if rest.is_null() || !ends_command(*rest) {
            syn_hf::error(5, arg);
        }
    }
}
fn syn_cmd_include(args: &mut crate::value::abi_types::Exarg, _syncing: i32) {
    // SAFETY: `syn_cmd_include` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut arg = command_argument(args);
        let mut group = 1;
        command_next(args, syn_hf::find_nextcmd(arg));
        if command_skipped(args) {
            return;
        }
        if *arg == b'@' {
            arg = arg.add(1);
            let arg_bytes = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
            let (end_off, next_off) = get_group_name_bytes(arg_bytes);
            let rest = next_off.map_or(ptr::null_mut(), |off| arg.add(off));
            if rest.is_null() {
                syn_hf::plain_error(c"E397: Filename required".as_ptr().cast());
                return;
            }
            group = syn_check_cluster(&mut *window_block(), &arg_bytes[..end_off]);
            if group == 0 {
                return;
            }
            args.arg = rest;
        }
        args.argt |= 0x008 | 0x010;
        reovim_command::command::filename::reovim_separate_nextcmd(
            core::ptr::from_mut(args).cast(),
        );
        let arg = command_argument(args);
        let source = *arg == b'<' || *arg == b'$' || syn_hf::path_absolute(arg);
        if source {
            let mut error = ptr::null();
            if crate::upcalls_l4_eval::reovim_upcall_l4e_expand_filename(
                core::ptr::from_mut(args).cast(),
                syn_hf::syn_cmdlinep(),
                &mut error,
            ) == 0
            {
                if !error.is_null() {
                    syn_hf::plain_error(error);
                }
                return;
            }
        }
        if syn_hf::running_syn_inc_tag() >= 999 {
            syn_hf::plain_error(c"E847: Too many syntax includes".as_ptr().cast());
            return;
        }
        let previous_tag = syn_hf::current_syn_inc_tag();
        let next_tag = syn_hf::running_syn_inc_tag() + 1;
        syn_hf::set_running_syn_inc_tag(next_tag);
        syn_hf::set_current_syn_inc_tag(next_tag);
        let previous_group = (*window_block()).topgroup;
        (*window_block()).topgroup = group;
        let status = if source {
            reovim_state::upcalls_runtime::reovim_upcall_rt_do_source(
                command_argument(args),
                false,
                0,
                ptr::null_mut(),
            )
        } else {
            crate::upcalls_l4_eval::reovim_upcall_l4e_do_in_runtimepath(
                command_argument(args),
                1,
                reovim_syntax_source_cb,
                ptr::null_mut(),
            )
        };
        if status == 0 {
            syn_hf::error(6, command_argument(args));
        }
        (*window_block()).topgroup = previous_group;
        syn_hf::set_current_syn_inc_tag(previous_tag);
    }
}

pub struct SynOptions<'a> {
    flags: i32,
    keyword: bool,
    sync_idx: Option<&'a mut i32>,
    has_cont_list: bool,
    cont_list: Option<IdList>,
    cont_in_list: Option<IdList>,
    next_list: Option<IdList>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IdListToken<'a> {
    Special {
        name: &'static core::ffi::CStr,
        base_id: i32,
    },
    Cluster(&'a [u8]),
    Group(&'a [u8]),
    Pattern(&'a [u8]),
}

/// Returns the byte length of the next comma/whitespace-delimited ID list token.
fn next_id_list_token_len(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|&b| matches!(b, b' ' | b'\t' | b','))
        .unwrap_or(bytes.len())
}

/// Classifies a single token in a `:syntax ... contains=...` / `nextgroup=...` list.
fn classify_id_list_token(token: &[u8]) -> IdListToken<'_> {
    match token {
        b"ALLBUT" => IdListToken::Special {
            name: c"ALLBUT",
            base_id: 20000,
        },
        b"ALL" => IdListToken::Special {
            name: c"ALL",
            base_id: 20000,
        },
        b"TOP" => IdListToken::Special {
            name: c"TOP",
            base_id: 21000,
        },
        b"CONTAINED" => IdListToken::Special {
            name: c"CONTAINED",
            base_id: 22000,
        },
        _ if token.first() == Some(&b'@') => IdListToken::Cluster(&token[1..]),
        _ if !token.iter().any(|b| b"\\.*^$~[".contains(b)) => IdListToken::Group(token),
        _ => IdListToken::Pattern(token),
    }
}

fn get_id_list(arg: &mut *mut u8, keylen: i32, list: &mut Option<IdList>, skip: bool) -> i32 {
    // SAFETY: Caller passes valid `*arg` cursor on the main editor thread.
    unsafe {
        let mut p = ptr::null_mut();
        let mut ids: Vec<i16> = Vec::new();
        let mut pattern_buf: Vec<u8> = Vec::new();
        let mut failed = false;
        let mut has_result = false;
        let starts_with_c = (**arg).eq_ignore_ascii_case(&b'C');
        for round in 1..=2 {
            if round == 2 {
                ids.clear();
            }
            p = skipwhite((*arg).add(keylen as usize));
            if *p != b'=' {
                syn_hf::error(12, *arg);
                break;
            }
            p = skipwhite(p.add(1));
            if ends_command(*p) {
                syn_hf::error(13, *arg);
                break;
            }
            let mut count = 0usize;
            loop {
                let tail = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
                let len = next_id_list_token_len(tail);
                let end = p.add(len);
                let bytes = &tail[..len];
                let mut id;
                match classify_id_list_token(bytes) {
                    IdListToken::Special { name, base_id } => {
                        if !starts_with_c || count != 0 {
                            syn_hf::error(
                                if !starts_with_c { 14 } else { 15 },
                                name.as_ptr().cast(),
                            );
                            failed = true;
                            break;
                        }
                        id = base_id + syn_hf::current_syn_inc_tag();
                    }
                    IdListToken::Cluster(cluster_name) => {
                        id = if skip {
                            -1
                        } else {
                            syn_check_cluster(&mut *window_block(), cluster_name)
                        };
                    }
                    IdListToken::Group(group_name) => {
                        id = reovim_syntax_check_group(
                            group_name.as_ptr().cast_mut(),
                            group_name.len(),
                        );
                    }
                    IdListToken::Pattern(pattern) => {
                        pattern_buf.clear();
                        pattern_buf.reserve(pattern.len() + 3);
                        pattern_buf.push(b'^');
                        pattern_buf.extend_from_slice(pattern);
                        pattern_buf.push(b'$');
                        pattern_buf.push(0);
                        let mut m = empty_regex_match();
                        m.prog = crate::regex::reovim_vim_regcomp(pattern_buf.as_mut_ptr(), 1);
                        if m.prog.is_null() {
                            failed = true;
                            break;
                        }
                        m.ic = true;
                        id = 0;
                        for i in (0..reovim_syntax_group_count()).rev() {
                            if crate::regex::reovim_vim_regexec_string(
                                &mut m,
                                reovim_syntax_group_name(i),
                                0,
                                false,
                            ) {
                                if round == 2 {
                                    ids.push((i + 1) as i16);
                                }
                                count += 1;
                                id = -1;
                            }
                        }
                        syn_hf::regfree(m.prog.cast());
                    }
                }
                if id == 0 {
                    syn_hf::error(16, p);
                    failed = true;
                    break;
                }
                if id > 0 {
                    if round == 2 {
                        ids.push(id as i16);
                    }
                    count += 1;
                }
                p = skipwhite(end);
                if *p != b',' {
                    break;
                }
                p = skipwhite(p.add(1));
                if ends_command(*p) {
                    break;
                }
            }
            if failed {
                break;
            }
            if round == 1 {
                ids.reserve(count);
                has_result = true;
            }
        }
        *arg = p;
        if failed || !has_result {
            return 0;
        }
        if list.is_none() {
            *list = Some(Arc::from(ids));
        }
        1
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SynOptionMatch {
    len: usize,
    kind: i32,
    flags: i32,
}

fn match_syn_option(arg: &[u8], is_keyword: bool) -> Option<SynOptionMatch> {
    let first = *arg.first()?;
    if !b"cCoOkKeEtTsSgGdDfFnN".contains(&first) {
        return None;
    }
    const OPTIONS: &[(&[u8], i32, i32)] = &[
        (b"contained", 0, 1),
        (b"oneline", 0, 4),
        (b"keepend", 0, 0x400),
        (b"extend", 0, 0x4000),
        (b"excludenl", 0, 0x800),
        (b"transparent", 0, 2),
        (b"skipnl", 0, 0x80),
        (b"skipwhite", 0, 0x100),
        (b"skipempty", 0, 0x200),
        (b"grouphere", 0, 0x10),
        (b"groupthere", 0, 0x20),
        (b"display", 0, 0x1000),
        (b"fold", 0, 0x2000),
        (b"conceal", 0, 0x20000),
        (b"concealends", 0, 0x40000),
        (b"cchar", 11, 0),
        (b"contains", 1, 0),
        (b"containedin", 2, 0),
        (b"nextgroup", 3, 0),
    ];
    for &(name, kind, flags) in OPTIONS.iter().rev() {
        let Some(prefix) = arg.get(..name.len()) else {
            continue;
        };
        if !prefix.eq_ignore_ascii_case(name) {
            continue;
        }
        let next = arg.get(name.len()).copied().unwrap_or(0);
        let boundary_ok = next == b' '
            || next == b'\t'
            || if kind > 0 {
                next == b'='
            } else {
                ends_command(next)
            };
        if boundary_ok {
            if !is_keyword || !matches!(flags, 0x1000 | 0x2000 | 0x4000) {
                return Some(SynOptionMatch {
                    len: name.len(),
                    kind,
                    flags,
                });
            }
            return None;
        }
    }
    None
}

/// Finds the last region-start pattern (`kind == 2`) in `patterns` matching `group_id`
/// for `:syntax sync ... grouphere`/`groupthere`.
pub(crate) fn find_sync_region_pattern_idx(patterns: &[SynPattern], group_id: i32) -> Option<i32> {
    patterns
        .iter()
        .enumerate()
        .rev()
        .find(|(_, pat)| i32::from(pat.syn.id) == group_id && pat.kind == 2)
        .map(|(idx, _)| idx as i32)
}

/// Parses a `matchgroup=<name>` value token, returning `(byte_len, is_none)`.
pub(crate) fn parse_matchgroup_token(input: &[u8]) -> (usize, bool) {
    let len = skiptowhite_offset(input);
    (len, &input[..len] == b"NONE")
}

/// Typed command argument for `:syntax sync`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SynSyncArg {
    CComment,
    MinLines(i32),
    MaxLines(i32),
    LineBreaks(i32),
    FromStart,
    LineCont,
    Match,
    Region,
    Clear,
}

/// Parses leading ASCII decimal digits matching `getdigits_int(..., strict=false, default=0)`.
/// Returns `None` if `bytes` does not start with an ASCII digit, and `Some(0)` on `i32` overflow.
pub(crate) fn parse_syn_sync_digits(bytes: &[u8]) -> Option<i32> {
    let first = *bytes.first()?;
    if !first.is_ascii_digit() {
        return None;
    }
    let mut acc = 0i32;
    for &b in bytes {
        if !b.is_ascii_digit() {
            break;
        }
        let digit = i32::from(b - b'0');
        match acc.checked_mul(10).and_then(|v| v.checked_add(digit)) {
            Some(next) => acc = next,
            None => return Some(0),
        }
    }
    Some(acc)
}

fn strip_ascii_prefix_ignore_case<'a>(input: &'a [u8], prefix: &[u8]) -> Option<&'a [u8]> {
    if input.len() >= prefix.len() && input[..prefix.len()].eq_ignore_ascii_case(prefix) {
        Some(&input[prefix.len()..])
    } else {
        None
    }
}

/// Zero-alloc Safe parser for a single `:syntax sync` keyword or `key=value` token.
pub(crate) fn parse_syn_sync_arg(token: &[u8]) -> Option<SynSyncArg> {
    if token.eq_ignore_ascii_case(b"CCOMMENT") {
        Some(SynSyncArg::CComment)
    } else if token.eq_ignore_ascii_case(b"FROMSTART") {
        Some(SynSyncArg::FromStart)
    } else if token.eq_ignore_ascii_case(b"LINECONT") {
        Some(SynSyncArg::LineCont)
    } else if token.eq_ignore_ascii_case(b"MATCH") {
        Some(SynSyncArg::Match)
    } else if token.eq_ignore_ascii_case(b"REGION") {
        Some(SynSyncArg::Region)
    } else if token.eq_ignore_ascii_case(b"CLEAR") {
        Some(SynSyncArg::Clear)
    } else if let Some(rest) = strip_ascii_prefix_ignore_case(token, b"LINES=")
        .or_else(|| strip_ascii_prefix_ignore_case(token, b"MINLINES="))
    {
        Some(SynSyncArg::MinLines(parse_syn_sync_digits(rest)?))
    } else if let Some(rest) = strip_ascii_prefix_ignore_case(token, b"MAXLINES=") {
        Some(SynSyncArg::MaxLines(parse_syn_sync_digits(rest)?))
    } else if let Some(rest) = strip_ascii_prefix_ignore_case(token, b"LINEBREAKS=") {
        Some(SynSyncArg::LineBreaks(parse_syn_sync_digits(rest)?))
    } else {
        None
    }
}

fn get_syn_options(
    mut arg: *mut u8,
    opt: &mut SynOptions<'_>,
    conceal_char: &mut i32,
    skip: i32,
) -> *mut u8 {
    if arg.is_null() {
        return arg;
    }
    // SAFETY: `arg` and `window_block()` are live on the main editor thread.
    unsafe {
        if (*window_block()).conceal != 0 {
            opt.flags |= HL_CONCEAL;
        }
        loop {
            let tail = std::ffi::CStr::from_ptr(arg.cast()).to_bytes();
            let Some(SynOptionMatch { len, kind, flags }) = match_syn_option(tail, opt.keyword)
            else {
                break;
            };
            match kind {
                1..=3 => {
                    if kind == 1 && !opt.has_cont_list {
                        syn_hf::error(9, ptr::null());
                        return ptr::null_mut();
                    }
                    let (keylen, list) = match kind {
                        1 => (8, &mut opt.cont_list),
                        2 => (11, &mut opt.cont_in_list),
                        _ => (9, &mut opt.next_list),
                    };
                    if get_id_list(&mut arg, keylen, list, skip != 0) == 0 {
                        return ptr::null_mut();
                    }
                }
                11 if tail.get(5) == Some(&b'=') => {
                    *conceal_char = crate::utf8::reovim_utf_ptr2char(arg.add(6));
                    let advance = syn_hf::advance_slice(&tail[6..]);
                    if !syn_hf::printable(*conceal_char) {
                        syn_hf::error(10, ptr::null());
                        return ptr::null_mut();
                    }
                    arg = skipwhite(arg.offset((advance + 6) as isize));
                }
                _ => {
                    opt.flags |= flags;
                    arg = skipwhite(arg.add(len));
                    if flags == 0x10 || flags == 0x20 {
                        let Some(sync_idx) = opt.sync_idx.as_deref_mut() else {
                            syn_hf::plain_error(
                                c"E393: group[t]here not accepted here".as_ptr().cast(),
                            );
                            return ptr::null_mut();
                        };
                        let start = arg;
                        let name_tail = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
                        let name_len = skiptowhite_offset(name_tail);
                        if name_len == 0 {
                            return ptr::null_mut();
                        }
                        arg = arg.add(name_len);
                        let name_bytes = &name_tail[..name_len];
                        if name_bytes == b"NONE" {
                            *sync_idx = NONE_IDX;
                        } else {
                            let id = reovim_syntax_group_id(start, name_len);
                            let found_idx = with_patterns(block_key(window_block()), |patterns| {
                                find_sync_region_pattern_idx(patterns, id)
                            });
                            if let Some(idx) = found_idx {
                                *sync_idx = idx;
                            } else {
                                let err_name = to_nul_terminated(name_bytes);
                                syn_hf::error(11, err_name.as_ptr());
                                return ptr::null_mut();
                            }
                        }
                        arg = skipwhite(arg);
                    } else if flags == HL_FOLD && syn_hf::fold_syntax(syn_hf::curwin()) {
                        syn_hf::fold_update(syn_hf::curwin());
                    }
                }
            }
        }
        arg
    }
}
fn init_syn_patterns() {
    with_store_mut(block_key(window_block()), |_| {});
}
/// Parse one `:syntax keyword` token up to ASCII whitespace, unescaping `\` + next byte,
/// append the unescaped token followed by a NUL byte into `out`, and return the number
/// of input bytes consumed.
pub(crate) fn push_unescaped_syn_keyword(input: &[u8], out: &mut Vec<u8>) -> usize {
    let mut i = 0usize;
    while i < input.len() && input[i] != b' ' && input[i] != b'\t' {
        if input[i] == b'\\' && i + 1 < input.len() {
            i += 1;
        }
        out.push(input[i]);
        i += 1;
    }
    out.push(0);
    i
}

fn syn_cmd_keyword(args: &mut crate::value::abi_types::Exarg, _syncing: i32) {
    // SAFETY: `syn_cmd_keyword` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let arg = command_argument(args);
        let arg_bytes = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        let (end_off, next_off) = get_group_name_bytes(arg_bytes);
        let mut rest = next_off.map_or(ptr::null_mut(), |off| arg.add(off));
        if !rest.is_null() {
            let id = if command_skipped(args) {
                -1
            } else {
                reovim_syntax_check_group(arg, end_off)
            };
            if id != 0 {
                let mut buffer =
                    Vec::with_capacity(std::ffi::CStr::from_ptr(rest.cast()).count_bytes() + 1);
                let mut opt = SynOptions {
                    flags: 0,
                    keyword: true,
                    sync_idx: None,
                    has_cont_list: false,
                    cont_list: None,
                    cont_in_list: None,
                    next_list: None,
                };
                let mut conceal = 0;
                let mut count = 0;
                while !rest.is_null() && !ends_command(*rest) {
                    rest = get_syn_options(rest, &mut opt, &mut conceal, args.skip);
                    if rest.is_null() || ends_command(*rest) {
                        break;
                    }
                    let consumed = push_unescaped_syn_keyword(
                        core::ffi::CStr::from_ptr(rest.cast()).to_bytes(),
                        &mut buffer,
                    );
                    rest = rest.add(consumed);
                    count += 1;
                    rest = skipwhite(rest);
                }
                if !command_skipped(args) {
                    let block = &mut *window_block();
                    syn_incl_toplevel(block, id, &mut opt.flags);
                    let contained = opt.cont_in_list.as_ref();
                    let next = opt.next_list.as_ref();
                    for raw_kw in buffer.split(|&b| b == 0).take(count) {
                        let res = expand_syn_keyword_optional(
                            raw_kw,
                            |tail| syn_hf::advance_slice(tail) as usize,
                            |kw| {
                                add_keyword(block, kw, id, opt.flags, contained, next, conceal);
                            },
                        );
                        match res {
                            Ok(()) => {}
                            Err(SynKeywordError::MissingCloseBracket(mut kw)) => {
                                kw.push(0);
                                syn_hf::error(17, kw.as_ptr());
                                break;
                            }
                            Err(SynKeywordError::TrailingChars { prefix, trailing }) => {
                                report_keyword_trailing_error(&prefix, &trailing);
                                break;
                            }
                        }
                    }
                }
            }
        }
        if rest.is_null() {
            syn_hf::error(5, arg);
        } else {
            command_next(args, syn_hf::check_nextcmd(rest));
        }
        reovim_syntax_redraw_buffer(35);
        syn_stack_free_all(&mut *window_block());
    }
}
struct SynRuleMeta {
    id: i32,
    inc_tag: i32,
    conceal: i32,
    syncing: bool,
}

fn register_syn_match_pattern(
    block: &mut SynBlock,
    mut pat: SynPattern,
    meta: SynRuleMeta,
    sync_idx: i32,
    opt: SynOptions<'_>,
) {
    let has_containedin = opt.cont_in_list.is_some();
    pat.syncing = meta.syncing;
    pat.kind = 1;
    pat.syn.id = meta.id as i16;
    pat.syn.inc_tag = meta.inc_tag;
    pat.flags = opt.flags;
    pat.sync_idx = sync_idx;
    pat.cont_list = opt.cont_list;
    pat.syn.cont_in_list = opt.cont_in_list;
    pat.cchar = meta.conceal;
    pat.next_list = opt.next_list;
    let new_len = with_store_mut(block_key(block), |store| {
        store.patterns.push(pat);
        store.patterns.len() as i32
    });
    block.patterns.len = new_len;
    if has_containedin {
        block.containedin = 1;
    }
    if opt.flags & HL_SYNC != 0 {
        block.sync_flags |= 2;
    }
    if opt.flags & HL_FOLD != 0 {
        block.folditems += 1;
    }
    reovim_syntax_redraw_buffer(35);
    syn_stack_free_all(block);
}

fn syn_cmd_match(args: &mut crate::value::abi_types::Exarg, syncing: i32) {
    // SAFETY: `syn_cmd_match` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let arg = command_argument(args);
        let (end_off, next_off) =
            get_group_name_bytes(core::ffi::CStr::from_ptr(arg.cast()).to_bytes());
        let mut rest = next_off.map_or(ptr::null_mut(), |off| arg.add(off));
        let mut sync_idx = NONE_IDX;
        let mut conceal = 0;
        let mut opt = SynOptions {
            flags: 0,
            keyword: false,
            sync_idx: (syncing != 0).then_some(&mut sync_idx),
            has_cont_list: true,
            cont_list: None,
            cont_in_list: None,
            next_list: None,
        };
        rest = get_syn_options(rest, &mut opt, &mut conceal, args.skip);
        init_syn_patterns();
        let mut value = SynPattern::default();
        rest = get_syn_pattern(rest, &mut value);
        if *crate::regex::had_eol() != 0 && opt.flags & 0x800 == 0 {
            opt.flags |= 8;
        }
        rest = get_syn_options(rest, &mut opt, &mut conceal, args.skip);
        if !rest.is_null() {
            command_next(args, syn_hf::check_nextcmd(rest));
            if !ends_command(*rest) || command_skipped(args) {
                rest = ptr::null_mut();
            } else {
                let id = reovim_syntax_check_group(arg, end_off);
                if id != 0 {
                    let block = &mut *window_block();
                    syn_incl_toplevel(block, id, &mut opt.flags);
                    let resolved_sync_idx = opt.sync_idx.as_deref().copied().unwrap_or(NONE_IDX);
                    register_syn_match_pattern(
                        block,
                        value,
                        SynRuleMeta {
                            id,
                            inc_tag: syn_hf::current_syn_inc_tag(),
                            conceal,
                            syncing: syncing != 0,
                        },
                        resolved_sync_idx,
                        opt,
                    );
                    return;
                }
            }
        }
        syn_hf::regfree(value.prog.cast());
        if rest.is_null() {
            syn_hf::error(5, arg);
        }
    }
}
/// Typed keyword for `:syntax region` pattern clauses (`start=`, `skip=`, `end=`, `matchgroup=`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SynRegionKey {
    Start,
    Skip,
    End,
    MatchGroup,
}

impl SynRegionKey {
    const fn list_index(self) -> Option<usize> {
        match self {
            Self::Start => Some(0),
            Self::Skip => Some(1),
            Self::End => Some(2),
            Self::MatchGroup => None,
        }
    }
}

/// Zero-alloc Safe parser for a `:syntax region` clause keyword before whitespace or `'='`.
/// Returns the matched `SynRegionKey` and the byte length consumed.
pub(crate) fn parse_syn_region_key(input: &[u8]) -> Option<(SynRegionKey, usize)> {
    let key_len = input
        .iter()
        .position(|&b| b == b' ' || b == b'\t' || b == b'=')
        .unwrap_or(input.len());
    let key = &input[..key_len];
    let kind = if key.eq_ignore_ascii_case(b"MATCHGROUP") {
        SynRegionKey::MatchGroup
    } else if key.eq_ignore_ascii_case(b"START") {
        SynRegionKey::Start
    } else if key.eq_ignore_ascii_case(b"END") {
        SynRegionKey::End
    } else if key.eq_ignore_ascii_case(b"SKIP") {
        SynRegionKey::Skip
    } else {
        return None;
    };
    Some((kind, key_len))
}

fn register_syn_region_patterns(
    block: &mut SynBlock,
    lists: &[Vec<(i32, Box<SynPattern>)>; 3],
    count: usize,
    meta: SynRuleMeta,
    opt: &SynOptions<'_>,
) {
    let mut has_containedin = false;
    let mut added_folditems = 0i32;
    let new_len = with_store_mut(block_key(block), |store| {
        store.patterns.reserve(count);
        // Iterate in reverse to preserve LIFO ordering of the original linked list.
        for (kind, entries) in lists.iter().enumerate() {
            for (entry_group, entry_pattern) in entries.iter().rev() {
                let mut pat = (**entry_pattern).clone();
                pat.syncing = meta.syncing;
                pat.kind = match kind {
                    0 => 2,
                    1 => 4,
                    _ => 3,
                };
                pat.flags |= opt.flags;
                pat.syn.id = meta.id as i16;
                pat.syn.inc_tag = meta.inc_tag;
                pat.match_id = *entry_group as i16;
                pat.cchar = meta.conceal;
                if kind == 0 {
                    pat.cont_list = opt.cont_list.clone();
                    pat.syn.cont_in_list = opt.cont_in_list.clone();
                    if opt.cont_in_list.is_some() {
                        has_containedin = true;
                    }
                    pat.next_list = opt.next_list.clone();
                }
                store.patterns.push(pat);
                if opt.flags & HL_FOLD != 0 {
                    added_folditems += 1;
                }
            }
        }
        store.patterns.len() as i32
    });
    block.patterns.len = new_len;
    if has_containedin {
        block.containedin = 1;
    }
    if added_folditems != 0 {
        block.folditems += added_folditems;
    }
    reovim_syntax_redraw_buffer(35);
    syn_stack_free_all(block);
}

fn syn_cmd_region(args: &mut crate::value::abi_types::Exarg, syncing: i32) {
    // SAFETY: Caller passes a valid `exarg_T` pointer and live `SyntaxHost`.
    unsafe {
        let arg = command_argument(args);
        let (end_off, next_off) =
            get_group_name_bytes(core::ffi::CStr::from_ptr(arg.cast()).to_bytes());
        let mut rest = next_off.map_or(ptr::null_mut(), |off| arg.add(off));
        let mut lists: [Vec<(i32, Box<SynPattern>)>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let mut count = 0;
        let mut group = 0;
        let mut missing = false;
        let mut illegal = false;
        let mut success = false;
        let mut conceal = 0;
        init_syn_patterns();
        let mut opt = SynOptions {
            flags: 0,
            keyword: false,
            sync_idx: None,
            has_cont_list: true,
            cont_list: None,
            cont_in_list: None,
            next_list: None,
        };
        while !rest.is_null() && !ends_command(*rest) {
            rest = get_syn_options(rest, &mut opt, &mut conceal, args.skip);
            if rest.is_null() || ends_command(*rest) {
                break;
            }
            let rest_bytes = core::ffi::CStr::from_ptr(rest.cast()).to_bytes();
            let Some((region_key, key_len)) = parse_syn_region_key(rest_bytes) else {
                break;
            };
            if region_key == SynRegionKey::Skip && !lists[1].is_empty() {
                illegal = true;
                break;
            }
            let key_end = rest.add(key_len);
            rest = skipwhite(key_end);
            if *rest != b'=' {
                rest = ptr::null_mut();
                syn_hf::error(18, arg);
                break;
            }
            rest = skipwhite(rest.add(1));
            if *rest == 0 {
                missing = true;
                break;
            }
            if let Some(list_idx) = region_key.list_index() {
                let mut pattern = Box::new(SynPattern::default());
                *crate::regex::extmatch_flags() = if region_key == SynRegionKey::Start {
                    1
                } else {
                    2
                };
                rest = get_syn_pattern(rest, pattern.as_mut());
                *crate::regex::extmatch_flags() = 0;
                if region_key == SynRegionKey::End
                    && *crate::regex::had_eol() != 0
                    && opt.flags & 0x800 == 0
                {
                    pattern.flags |= 8;
                }
                lists[list_idx].push((group, pattern));
                count += 1;
            } else {
                let (name_len, is_none) =
                    parse_matchgroup_token(core::ffi::CStr::from_ptr(rest.cast()).to_bytes());
                let p = rest.add(name_len);
                let skipped = command_skipped(args);
                group = if is_none || skipped {
                    0
                } else {
                    reovim_syntax_check_group(rest, name_len)
                };
                if group == 0 && !skipped && !is_none {
                    illegal = true;
                    break;
                }
                rest = skipwhite(p);
            }
        }
        if illegal || missing {
            rest = ptr::null_mut();
        }
        if !rest.is_null() && (lists[0].is_empty() || lists[2].is_empty()) {
            missing = true;
            rest = ptr::null_mut();
        }
        if !rest.is_null() {
            command_next(args, syn_hf::check_nextcmd(rest));
            if !ends_command(*rest) || command_skipped(args) {
                rest = ptr::null_mut();
            } else {
                let id = reovim_syntax_check_group(arg, end_off);
                if id != 0 {
                    let block = &mut *window_block();
                    syn_incl_toplevel(block, id, &mut opt.flags);
                    register_syn_region_patterns(
                        block,
                        &lists,
                        count as usize,
                        SynRuleMeta {
                            id,
                            inc_tag: syn_hf::current_syn_inc_tag(),
                            conceal,
                            syncing: syncing != 0,
                        },
                        &opt,
                    );
                    success = true;
                }
            }
        }
        if !success {
            for entries in &lists {
                for (_, entry_pattern) in entries {
                    syn_hf::regfree(entry_pattern.prog.cast());
                }
            }
            if missing {
                syn_hf::error(19, arg);
            } else if illegal || rest.is_null() {
                syn_hf::error(5, arg);
            }
        }
    }
}
fn apply_syn_sync_option(block: &mut SynBlock, arg: SynSyncArg) {
    match arg {
        SynSyncArg::MinLines(n) => block.sync_minlines = n,
        SynSyncArg::MaxLines(n) => block.sync_maxlines = n,
        SynSyncArg::LineBreaks(n) => block.sync_linebreaks = n,
        SynSyncArg::FromStart => {
            block.sync_minlines = i32::MAX;
            block.sync_maxlines = 0;
        }
        _ => {}
    }
}

fn syn_cmd_sync(args: &mut crate::value::abi_types::Exarg, _syncing: i32) {
    // SAFETY: Caller passes a valid `exarg_T` pointer and live `SyntaxHost`.
    unsafe {
        let mut start = command_argument(args);
        let mut illegal = false;
        let mut finished = false;
        if ends_command(*start) {
            syn_cmd_list(args, 1);
            return;
        }
        while !ends_command(*start) {
            let start_bytes = core::ffi::CStr::from_ptr(start.cast()).to_bytes();
            let token_len = skiptowhite_offset(start_bytes);
            let end = start.add(token_len);
            let mut next = skipwhite(end);
            let raw = &start_bytes[..token_len];
            match parse_syn_sync_arg(raw) {
                Some(SynSyncArg::CComment) => {
                    if !command_skipped(args) {
                        (*window_block()).sync_flags |= 1;
                    }
                    if !ends_command(*next) {
                        let group_len =
                            skiptowhite_offset(core::ffi::CStr::from_ptr(next.cast()).to_bytes());
                        if !command_skipped(args) {
                            (*window_block()).sync_id =
                                reovim_syntax_check_group(next, group_len) as i16;
                        }
                        next = skipwhite(next.add(group_len));
                    } else if !command_skipped(args) {
                        (*window_block()).sync_id =
                            reovim_syntax_group_id(c"Comment".as_ptr().cast(), 7) as i16;
                    }
                }
                Some(
                    sync_arg @ (SynSyncArg::MinLines(_)
                    | SynSyncArg::MaxLines(_)
                    | SynSyncArg::LineBreaks(_)
                    | SynSyncArg::FromStart),
                ) => {
                    if !command_skipped(args) {
                        apply_syn_sync_option(&mut *window_block(), sync_arg);
                    }
                }
                Some(SynSyncArg::LineCont) => {
                    if *next == 0 {
                        illegal = true;
                        break;
                    }
                    if !(*window_block()).linecont_pattern.is_null() {
                        syn_hf::plain_error(
                            c"E403: syntax sync: line continuations pattern specified twice"
                                .as_ptr()
                                .cast(),
                        );
                        finished = true;
                        break;
                    }
                    let end = crate::regex::reovim_skip_regexp_ex(
                        next.add(1),
                        i32::from(*next as i8),
                        1,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                    );
                    if *end != *next {
                        illegal = true;
                        break;
                    }
                    if !command_skipped(args) {
                        (*window_block()).linecont_pattern =
                            syn_hf::strndup(next.add(1), end.offset_from(next) as usize - 1);
                        (*window_block()).linecont_ic = (*window_block()).ic;
                        let saved = *syn_hf::cpo();
                        *syn_hf::cpo() = empty_option();
                        (*window_block()).linecont_prog =
                            crate::regex::reovim_vim_regcomp((*window_block()).linecont_pattern, 1)
                                .cast();
                        *syn_hf::cpo() = saved;
                        (*window_block()).linecont_time.clear();
                        if (*window_block()).linecont_prog.is_null() {
                            reovim_base::array_host::free(
                                (*window_block()).linecont_pattern.cast(),
                            );
                            (*window_block()).linecont_pattern = ptr::null_mut();
                            finished = true;
                            break;
                        }
                    }
                    next = skipwhite(end.add(1));
                }
                Some(SynSyncArg::Match) => {
                    args.arg = next;
                    syn_cmd_match(args, 1);
                    finished = true;
                    break;
                }
                Some(SynSyncArg::Region) => {
                    args.arg = next;
                    syn_cmd_region(args, 1);
                    finished = true;
                    break;
                }
                Some(SynSyncArg::Clear) => {
                    args.arg = next;
                    syn_cmd_clear(args, 1);
                    finished = true;
                    break;
                }
                None => {
                    args.arg = next;
                    illegal = true;
                    finished = true;
                    break;
                }
            }
            start = next;
        }
        if illegal {
            syn_hf::error(20, start);
        } else if !finished {
            command_next(args, syn_hf::check_nextcmd(start));
            reovim_syntax_redraw_buffer(35);
            syn_stack_free_all(&mut *window_block());
        }
    }
}
fn resolve_active_can_spell(
    block: &SynBlock,
    cur_trans_id: i32,
    active_match: Option<(usize, &ContList)>,
) -> Option<bool> {
    let mut syn = SpSyn {
        inc_tag: 0,
        id: 0,
        cont_in_list: None,
    };
    if block.spell_cluster == 0 {
        if block.nospell_cluster == 0 || cur_trans_id == 0 {
            Some(block.spell != 2)
        } else if let Some((active_idx, cont_list)) = active_match {
            syn.id = block.nospell_cluster as i16;
            Some(in_id_list(Some(active_idx), cont_list, &syn, 0) == 0)
        } else {
            None
        }
    } else if cur_trans_id == 0 {
        Some(block.spell == 1)
    } else if let Some((active_idx, cont_list)) = active_match {
        syn.id = block.spell_cluster as i16;
        let mut enabled = in_id_list(Some(active_idx), cont_list, &syn, 0) != 0;
        if block.nospell_cluster != 0 {
            syn.id = block.nospell_cluster as i16;
            if in_id_list(Some(active_idx), cont_list, &syn, 0) != 0 {
                enabled = false;
            }
        }
        Some(enabled)
    } else {
        None
    }
}

fn syn_current_attr(
    syncing: bool,
    displaying: bool,
    mut can_spell: Option<&mut bool>,
    keep_state: bool,
) -> i32 {
    let (syn_buf, syn_block, init_lnum, init_col) =
        with_rt(|rt| (rt.syn_buf, rt.syn_block, rt.current_lnum, rt.current_col));
    // SAFETY: `syn_buf` and `syn_block` point to live `buf_T` / `SynBlock` on the main thread.
    unsafe {
        let mut line_bytes = syn_line_bytes(syn_buf, init_lnum);
        let col = init_col as usize;
        if line_bytes.get(col).copied().unwrap_or(0) == 0 && col != 0 {
            let (next_match_idx, next_match_col) =
                with_rt(|rt| (rt.next_match_idx, rt.next_match_col));
            if next_match_idx >= 0 && next_match_col >= init_col && next_match_col != i32::MAX {
                push_next_match();
            }
            with_rt_mut(|rt| {
                rt.current_finished = true;
                rt.current_state_stored = false;
            });
            return 0;
        }
        if line_bytes.get(col).copied().unwrap_or(0) == 0
            || line_bytes.get(col + 1).copied().unwrap_or(0) == 0
        {
            with_rt_mut(|rt| {
                rt.current_finished = true;
                rt.current_state_stored = false;
            });
        }
        if syn_hf::try_next_column() {
            with_rt_mut(|rt| rt.next_match_idx = -1);
            syn_hf::set_try_next_column(false);
        }
        let keywords =
            !syncing && ((*syn_block).keywords.used > 0 || (*syn_block).keywords_ic.used > 0);
        let mut zero: Vec<i32> = Vec::new();
        let chartab_guard = ChartabGuard::install();
        let mut cur_idx: Option<usize>;
        let mut zero_next = false;
        let mut external = ptr::null_mut();
        let mut first_iteration = true;
        let mut m = empty_multi_match();
        loop {
            let use_initial_line = first_iteration;
            first_iteration = false;
            let mut found = false;
            let mut keep_next = false;
            let mut id = 0;
            let cur_cont_list;
            (cur_idx, cur_cont_list) = with_rt(|rt| {
                if let Some(last) = rt.current_state.last() {
                    (Some(rt.current_state.len() - 1), last.cont_list.clone())
                } else {
                    (None, ContList::None)
                }
            });
            if (*syn_block).containedin != 0 || cur_idx.is_none() || !cur_cont_list.is_none() {
                if keywords {
                    // Before this first lookup, only chartab copies and state reads ran.
                    // Subsequent iterations reacquire the line after regexp/callback work.
                    let (cur_lnum, cur_col) = with_rt(|rt| (rt.current_lnum, rt.current_col));
                    if !use_initial_line {
                        line_bytes = syn_line_bytes(syn_buf, cur_lnum);
                    }
                    let col = cur_col as usize;
                    if syntax_word_at(line_bytes, col, syn_buf)
                        && (col == 0
                            || !{
                                let prev = col - 1;
                                // The original utf_head_off returns zero for ASCII.
                                let head = if line_bytes.get(prev).copied().unwrap_or(0).is_ascii()
                                {
                                    prev
                                } else {
                                    prev - crate::value::mbyte::utf_head_off_slice(line_bytes, prev)
                                };
                                syntax_word_at(line_bytes, head, syn_buf)
                            })
                        && let Some(kw) = check_keyword_id(line_bytes, col, cur_idx)
                    {
                        id = kw.id;
                        push_current_state(-1);
                        let new_attr = if kw.flags & HL_TRANSP == 0 {
                            syn_id_attr(id)
                        } else {
                            0
                        };
                        cur_idx = with_rt_mut(|rt| {
                            let last_idx = rt.current_state.len() - 1;
                            let prev_conceal = if last_idx > 0 {
                                rt.current_state[last_idx - 1].flags & HL_CONCEAL
                            } else {
                                0
                            };
                            let (prev_attr, prev_trans_id) = if last_idx > 0 {
                                let prev = &rt.current_state[last_idx - 1];
                                (prev.attr, prev.trans_id)
                            } else {
                                (0, 0)
                            };
                            let cur = &mut rt.current_state[last_idx];
                            cur.start_col = rt.current_col;
                            cur.highlight_start = Pos {
                                line: rt.current_lnum,
                                col: 0,
                            };
                            cur.match_end = Pos {
                                line: rt.current_lnum,
                                col: kw.end,
                            };
                            cur.highlight_end = Pos {
                                line: rt.current_lnum,
                                col: kw.end,
                            };
                            cur.ends = 1;
                            cur.end_idx = 0;
                            cur.flags = kw.flags | prev_conceal;
                            cur.seqnr = rt.next_seqnr;
                            rt.next_seqnr += 1;
                            cur.cchar = kw.cchar;
                            cur.id = id;
                            if kw.flags & HL_TRANSP != 0 {
                                cur.attr = prev_attr;
                                cur.trans_id = prev_trans_id;
                            } else {
                                cur.trans_id = id;
                                cur.attr = new_attr;
                            }
                            cur.cont_list = ContList::None;
                            cur.next_list = kw.next;
                            check_keepend_slice(&mut rt.current_state, rt.keepend_level);
                            Some(last_idx)
                        });
                    }
                }
                let pat_len = with_patterns(block_key(syn_block), |pats| pats.len() as i32);
                if id == 0 && pat_len != 0 {
                    let key = block_key(syn_block);
                    if with_rt(|rt| rt.next_match_idx < 0 || rt.next_match_col < rt.current_col) {
                        with_rt_mut(|rt| {
                            rt.next_match_idx = 0;
                            rt.next_match_col = i32::MAX;
                        });
                        for idx in (0..pat_len).rev() {
                            let mut pat = with_patterns(key, |pats| pats[idx as usize].clone());
                            if pat.syncing != syncing
                                || (!displaying && pat.flags & 0x1000 != 0)
                                || !matches!(pat.kind, 1 | 2)
                            {
                                continue;
                            }
                            let current_next_list = with_rt(|rt| rt.current_next_list.clone());
                            let eligible = if let Some(ref next_ids) = current_next_list {
                                in_id_list_ids(next_ids, &pat.syn, 0) != 0
                            } else if cur_idx.is_none() {
                                pat.flags & 1 == 0
                            } else {
                                in_id_list(cur_idx, &cur_cont_list, &pat.syn, pat.flags) != 0
                            };
                            if !eligible {
                                continue;
                            }
                            let (cur_line_id, next_match_col, cur_lnum, cur_col) = with_rt(|rt| {
                                (
                                    rt.current_line_id,
                                    rt.next_match_col,
                                    rt.current_lnum,
                                    rt.current_col,
                                )
                            });
                            if pat.line_id == cur_line_id && pat.start_col >= next_match_col {
                                continue;
                            }
                            let start_column = (cur_col - pat.offsets[6]).max(0);
                            m.ic = pat.ic;
                            m.prog = pat.prog.cast();
                            let matched =
                                syn_regexec(&mut m, cur_lnum, start_column, &mut pat.time);
                            let mut pos = Pos { line: 0, col: 0 };
                            let start_col = if !matched {
                                i32::MAX
                            } else {
                                syn_apply_match_offset(&mut pos, &m, &pat, 0, -1, true);
                                if pos.line > cur_lnum {
                                    i32::MAX
                                } else {
                                    pos.col
                                }
                            };
                            with_store_mut(key, |store| {
                                let slot = &mut store.patterns[idx as usize];
                                slot.line_id = cur_line_id;
                                slot.prog = m.prog.cast();
                                slot.time = pat.time;
                                slot.start_col = start_col;
                            });
                            if !matched || pos.line > cur_lnum {
                                continue;
                            }
                            let start = start_col;
                            if start >= next_match_col {
                                continue;
                            }
                            if with_rt(|rt| {
                                did_match_already_in(
                                    &rt.current_state,
                                    rt.current_lnum,
                                    rt.current_col,
                                    &zero,
                                    idx,
                                )
                            }) {
                                syn_hf::set_try_next_column(true);
                                continue;
                            }
                            let mut end = m.end[0];
                            let mut hl_start = Pos { line: 0, col: 0 };
                            let mut eos = Pos { line: 0, col: 0 };
                            syn_apply_match_offset(&mut hl_start, &m, &pat, 2, -1, true);
                            syn_apply_match_offset(&mut eos, &m, &pat, 4, 0, false);
                            crate::regex::reovim_unref_extmatch(external);
                            external = *crate::regex::ext_out();
                            *crate::regex::ext_out() = ptr::null_mut();
                            let mut flags = 0;
                            let mut eoe = Pos { line: 0, col: 0 };
                            let mut end_idx = 0;
                            let mut hl_end = Pos { line: 0, col: 0 };
                            if pat.kind == 2 && pat.flags & HL_ONELINE != 0 {
                                let begin = end;
                                find_endpos(
                                    idx,
                                    &begin,
                                    EndPosTarget {
                                        match_end: &mut end,
                                        highlight_end: &mut hl_end,
                                        flags: &mut flags,
                                        end_end: &mut eoe,
                                        end_index: &mut end_idx,
                                    },
                                    external,
                                );
                                if end.line == 0 {
                                    continue;
                                }
                            } else if pat.kind == 1 {
                                syn_apply_match_offset(&mut hl_end, &m, &pat, 3, 0, false);
                                syn_apply_match_offset(&mut end, &m, &pat, 1, 0, false);
                                if end.line == cur_lnum && end.col + i32::from(syncing) < start {
                                    if m.start[0].col == m.end[0].col {
                                        syn_hf::set_try_next_column(true);
                                    }
                                    continue;
                                }
                            }
                            if hl_start.line == cur_lnum && hl_start.col < start {
                                hl_start.col = start;
                            }
                            clamp_pos_zero(&mut hl_end, end);
                            let old_ext = with_rt_mut(|rt| {
                                rt.next_match_idx = idx;
                                rt.next_match_col = start;
                                rt.next_match_m_endpos = end;
                                rt.next_match_h_endpos = hl_end;
                                rt.next_match_h_startpos = hl_start;
                                rt.next_match_flags = flags;
                                rt.next_match_eos_pos = eos;
                                rt.next_match_eoe_pos = eoe;
                                rt.next_match_end_idx = end_idx;
                                mem::replace(&mut rt.next_match_extmatch, external)
                            });
                            crate::regex::reovim_unref_extmatch(old_ext);
                            external = ptr::null_mut();
                        }
                    }
                    let (next_match_idx, next_match_col, m_endpos, cur_lnum, cur_col) =
                        with_rt(|rt| {
                            (
                                rt.next_match_idx,
                                rt.next_match_col,
                                rt.next_match_m_endpos,
                                rt.current_lnum,
                                rt.current_col,
                            )
                        });
                    if next_match_idx >= 0 && next_match_col == cur_col {
                        let pat = with_patterns(key, |pats| pats[next_match_idx as usize].clone());
                        if m_endpos.line == cur_lnum
                            && m_endpos.col == cur_col
                            && pat.next_list.is_some()
                        {
                            with_rt_mut(|rt| {
                                rt.current_next_list = pat.next_list;
                                rt.current_next_flags = pat.flags;
                                rt.next_match_idx = -1;
                            });
                            keep_next = true;
                            zero_next = true;
                            zero.push(next_match_idx);
                        } else {
                            push_next_match();
                            cur_idx = with_rt(|rt| rt.current_state.len().checked_sub(1));
                        }
                        found = true;
                    }
                }
            }
            if with_rt(|rt| rt.current_next_list.is_some()) && !keep_next {
                if !found {
                    let (cur_lnum, cur_col, next_flags) =
                        with_rt(|rt| (rt.current_lnum, rt.current_col, rt.current_next_flags));
                    line_bytes = syn_line_bytes(syn_buf, cur_lnum);
                    if (next_flags & 0x100 != 0
                        && matches!(
                            line_bytes.get(cur_col as usize).copied().unwrap_or(0),
                            b' ' | b'\t'
                        ))
                        || (next_flags & 0x200 != 0 && line_bytes.is_empty())
                    {
                        break;
                    }
                }
                with_rt_mut(|rt| {
                    rt.current_next_list = None;
                    rt.next_match_idx = -1;
                });
                if !zero_next {
                    found = true;
                }
            }
            if !found {
                break;
            }
        }
        drop(chartab_guard);
        with_rt_mut(|rt| {
            rt.current_attr = 0;
            rt.current_id = 0;
            rt.current_trans_id = 0;
            rt.current_flags = 0;
            rt.current_seqnr = 0;
        });
        if cur_idx.is_some() {
            let (cur_trans_id, active_match) = with_rt_mut(|rt| {
                let mut found_active = None;
                for idx in (0..rt.current_state.len()).rev() {
                    let active = &rt.current_state[idx];
                    if (rt.current_lnum > active.highlight_start.line
                        || (rt.current_lnum == active.highlight_start.line
                            && rt.current_col >= active.highlight_start.col))
                        && (active.highlight_end.line == 0
                            || rt.current_lnum < active.highlight_end.line
                            || (rt.current_lnum == active.highlight_end.line
                                && rt.current_col < active.highlight_end.col))
                    {
                        rt.current_attr = active.attr;
                        rt.current_id = active.id;
                        rt.current_trans_id = active.trans_id;
                        rt.current_flags = active.flags;
                        rt.current_seqnr = active.seqnr;
                        rt.current_sub_char = active.cchar;
                        found_active = Some((idx, active.cont_list.clone()));
                        break;
                    }
                }
                (rt.current_trans_id, found_active)
            });
            if let Some(spell) = can_spell.as_deref_mut()
                && let Some(val) = resolve_active_can_spell(
                    &*syn_block,
                    cur_trans_id,
                    active_match.as_ref().map(|(i, cl)| (*i, cl)),
                )
            {
                *spell = val;
            }
            if !syncing && !keep_state {
                check_state_ends();
                let (non_empty, cur_lnum, cur_col) = with_rt(|rt| {
                    (
                        !rt.current_state.is_empty(),
                        rt.current_lnum,
                        rt.current_col,
                    )
                });
                if non_empty && syn_line_byte_at(syn_buf, cur_lnum, cur_col) != 0 {
                    with_rt_mut(|rt| rt.current_col += 1);
                    check_state_ends();
                    with_rt_mut(|rt| rt.current_col -= 1);
                }
            }
        } else if let Some(spell) = can_spell {
            *spell = (*syn_block).default_can_spell();
        }
        let (has_next, cur_lnum, cur_col, next_flags) = with_rt(|rt| {
            (
                rt.current_next_list.is_some(),
                rt.current_lnum,
                rt.current_col,
                rt.current_next_flags,
            )
        });
        if has_next {
            line_bytes = syn_line_bytes(syn_buf, cur_lnum);
            let col = cur_col as usize;
            if line_bytes.get(col).copied().unwrap_or(0) != 0
                && line_bytes.get(col + 1).copied().unwrap_or(0) == 0
                && next_flags & (0x80 | 0x200) == 0
            {
                with_rt_mut(|rt| rt.current_next_list = None);
            }
        }
        crate::regex::reovim_unref_extmatch(*crate::regex::ext_out());
        *crate::regex::ext_out() = ptr::null_mut();
        crate::regex::reovim_unref_extmatch(external);
        with_rt(|rt| rt.current_attr)
    }
}

pub struct SynRuntime {
    pub current_attr: i32,
    pub current_id: i32,
    pub current_trans_id: i32,
    pub current_flags: i32,
    pub current_seqnr: i32,
    pub current_sub_char: i32,
    pub keepend_level: i32,
    pub next_seqnr: i32,
    pub next_match_col: i32,
    pub next_match_m_endpos: Pos,
    pub next_match_h_startpos: Pos,
    pub next_match_h_endpos: Pos,
    pub next_match_idx: i32,
    pub next_match_flags: i32,
    pub next_match_eos_pos: Pos,
    pub next_match_eoe_pos: Pos,
    pub next_match_end_idx: i32,
    pub next_match_extmatch: *mut ExtMatch,
    pub current_lnum: i32,
    pub current_col: i32,
    pub current_state_stored: bool,
    pub current_finished: bool,
    pub current_state: Vec<StateItem>,
    pub current_state_valid: bool,
    pub current_next_list: Option<IdList>,
    pub current_next_flags: i32,
    pub current_line_id: i32,
    pub syn_win: *mut c_void,
    pub syn_buf: *mut c_void,
    pub syn_block: *mut SynBlock,
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn syntax_struct_invariants() {
        assert_eq!(mem::offset_of!(Pos, line), 0);
        assert!(mem::offset_of!(Pos, col) >= mem::size_of::<i32>());
        assert_eq!(mem::offset_of!(SynTime, total), 0);
        assert!(
            mem::size_of::<SynBlock>()
                >= mem::offset_of!(SynBlock, last_tick) + mem::size_of::<u64>()
        );
        assert_eq!(mem::offset_of!(TimeEntry, total), 0);
        assert_eq!(mem::offset_of!(KeyValue, key), 0);
    }
}

pub mod direct {
    pub(crate) use super::reovim_syn_maybe_enable as syn_maybe_enable;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_id_lists_union_and_difference() {
        assert_eq!(
            merge_id_lists(&[5, 1, 3], &[3, 2, 6], true),
            vec![1, 2, 3, 5, 6]
        );
        assert_eq!(merge_id_lists(&[5, 1, 3], &[3, 2, 6], false), vec![1, 5]);
        assert_eq!(merge_id_lists(&[1, 2], &[1, 2], false), Vec::<i16>::new());
    }

    #[test]
    fn slice_eq_ascii_upper_matches_without_alloc() {
        assert!(slice_eq_ascii_upper(b"cComment", b"CCOMMENT"));
        assert!(!slice_eq_ascii_upper(b"cComment", b"COMMENT"));
        assert!(slice_eq_ascii_upper(b"Spell", b"SPELL"));
    }

    #[test]
    fn id_list_slice_handles_null_and_terminated() {
        assert_eq!(id_list_until_zero(&[]), &[]);
        let data = [10i16, 20, 30, 0];
        assert_eq!(id_list_until_zero(&data), &[10, 20, 30]);
    }

    #[test]
    fn skipwhite_and_skiptowhite_offsets() {
        assert_eq!(skipwhite_offset(b""), 0);
        assert_eq!(skipwhite_offset(b" \t  abc"), 4);
        assert_eq!(skipwhite_offset(b"   \t"), 4);
        assert_eq!(skipwhite_offset(b"abc"), 0);

        assert_eq!(skiptowhite_offset(b""), 0);
        assert_eq!(skiptowhite_offset(b"keyword foo"), 7);
        assert_eq!(skiptowhite_offset(b"tab\tsep"), 3);
        assert_eq!(skiptowhite_offset(b"single"), 6);
        assert_eq!(skiptowhite_offset(b" leading"), 0);
    }

    #[test]
    fn classify_syntax_cmd_context_cases() {
        assert_eq!(
            classify_syntax_cmd_context(b""),
            SyntaxCmdContext::Subcommand
        );
        assert_eq!(
            classify_syntax_cmd_context(b"key"),
            SyntaxCmdContext::Subcommand
        );
        assert_eq!(
            classify_syntax_cmd_context(b"CASE ig"),
            SyntaxCmdContext::ExpandWhat {
                pattern_offset: 5,
                what: 1,
            }
        );
        assert_eq!(
            classify_syntax_cmd_context(b"sp top"),
            SyntaxCmdContext::ExpandWhat {
                pattern_offset: 3,
                what: 2,
            }
        );
        assert_eq!(
            classify_syntax_cmd_context(b"sy "),
            SyntaxCmdContext::ExpandWhat {
                pattern_offset: 3,
                what: 3,
            }
        );
        assert_eq!(
            classify_syntax_cmd_context(b"list @Cluster"),
            SyntaxCmdContext::ExpandWhat {
                pattern_offset: 5,
                what: 4,
            }
        );
        assert_eq!(
            classify_syntax_cmd_context(b"list Comment"),
            SyntaxCmdContext::Highlight { pattern_offset: 5 }
        );
        assert_eq!(
            classify_syntax_cmd_context(b"reg String"),
            SyntaxCmdContext::Highlight { pattern_offset: 4 }
        );
        assert_eq!(
            classify_syntax_cmd_context(b"keyword Foo bar"),
            SyntaxCmdContext::Nothing { pattern_offset: 8 }
        );
        assert_eq!(
            classify_syntax_cmd_context(b"unknown arg"),
            SyntaxCmdContext::Nothing { pattern_offset: 8 }
        );
    }

    #[test]
    fn parse_syn_pattern_offsets_specs() {
        let mut offsets = [0i32; 7];
        let mut flags = 0i16;
        let consumed =
            parse_syn_pattern_offsets(b"ms=s+2,me=e-1,hs=b+1,lc=3 rest", &mut offsets, &mut flags);
        assert_eq!(consumed, 25);
        assert_eq!(offsets[0], 2);
        assert_eq!(offsets[1], -1);
        assert_eq!(offsets[2], 1);
        assert_eq!(offsets[6], 3);
        assert_eq!(flags, (1 << 0) | (1 << 8) | (1 << 2) | (1 << 6));

        // Standalone lc= populates ms= (offsets[0]) and sets bit 0 when ms= was not given.
        let mut lc_offsets = [0i32; 7];
        let mut lc_flags = 0i16;
        assert_eq!(
            parse_syn_pattern_offsets(b"lc=4", &mut lc_offsets, &mut lc_flags),
            4
        );
        assert_eq!(lc_offsets[6], 4);
        assert_eq!(lc_offsets[0], 4);
        assert_eq!(lc_flags, (1 << 6) | 1);

        // Invalid anchor stops before consuming the token.
        let mut bad_offsets = [0i32; 7];
        let mut bad_flags = 0i16;
        assert_eq!(
            parse_syn_pattern_offsets(b"ms=x+1", &mut bad_offsets, &mut bad_flags),
            0
        );
        assert_eq!(bad_flags, 0);
    }

    #[test]
    fn get_group_name_bytes_splits_group_and_next_arg() {
        assert_eq!(get_group_name_bytes(b"Comment /foo/"), (7, Some(8)));
        assert_eq!(get_group_name_bytes(b"String\t\trest"), (6, Some(8)));
        assert_eq!(get_group_name_bytes(b"OnlyGroup"), (9, None));
        assert_eq!(get_group_name_bytes(b"OnlyGroup   "), (9, None));
        assert_eq!(get_group_name_bytes(b""), (0, None));
        assert_eq!(get_group_name_bytes(b"|cmd rest"), (4, None));
        assert_eq!(get_group_name_bytes(b"\"comment rest"), (8, None));
    }

    #[test]
    fn parse_syn_subcommand_args_handle_case_and_errors() {
        assert_eq!(parse_syn_conceal_arg(b""), Some(None));
        assert_eq!(parse_syn_conceal_arg(b"ON"), Some(Some(1)));
        assert_eq!(parse_syn_conceal_arg(b"off extra"), Some(Some(0)));
        assert_eq!(parse_syn_conceal_arg(b"invalid"), None);

        assert_eq!(parse_syn_case_arg(b""), Some(None));
        assert_eq!(parse_syn_case_arg(b"Match"), Some(Some(0)));
        assert_eq!(parse_syn_case_arg(b"IGNORE"), Some(Some(1)));
        assert_eq!(parse_syn_case_arg(b"other"), None);

        assert_eq!(parse_syn_foldlevel_arg(b""), Ok(None));
        assert_eq!(parse_syn_foldlevel_arg(b"start"), Ok(Some(0)));
        assert_eq!(parse_syn_foldlevel_arg(b"MINIMUM   "), Ok(Some(1)));
        assert_eq!(parse_syn_foldlevel_arg(b"start extra"), Err(6));
        assert_eq!(parse_syn_foldlevel_arg(b"bad"), Err(0));

        assert_eq!(parse_syn_spell_arg(b""), Some(None));
        assert_eq!(parse_syn_spell_arg(b"toplevel"), Some(Some(1)));
        assert_eq!(parse_syn_spell_arg(b"NoTopLevel"), Some(Some(2)));
        assert_eq!(parse_syn_spell_arg(b"DEFAULT"), Some(Some(0)));
        assert_eq!(parse_syn_spell_arg(b"bogus"), None);
    }

    #[test]
    fn clamp_pos_and_clamp_pos_zero_enforce_bounds() {
        let mut p = Pos { line: 10, col: 5 };
        clamp_pos(&mut p, Pos { line: 8, col: 2 });
        assert_eq!((p.line, p.col), (8, 2));

        let mut same_line = Pos { line: 8, col: 9 };
        clamp_pos(&mut same_line, Pos { line: 8, col: 3 });
        assert_eq!((same_line.line, same_line.col), (8, 3));

        let mut zero = Pos { line: 0, col: 0 };
        clamp_pos_zero(&mut zero, Pos { line: 4, col: 7 });
        assert_eq!((zero.line, zero.col), (4, 7));
    }

    #[test]
    fn decode_id_list_prefix_handles_all_tag_ranges() {
        assert_eq!(decode_id_list_prefix(42, 0, 0), Some(true));
        assert_eq!(decode_id_list_prefix(20003, 3, 0), Some(false));
        assert_eq!(decode_id_list_prefix(20003, 2, 0), None);
        assert_eq!(decode_id_list_prefix(21001, 1, 0), Some(false));
        assert_eq!(decode_id_list_prefix(21001, 1, 1), None);
        assert_eq!(decode_id_list_prefix(22001, 1, 1), Some(false));
        assert_eq!(decode_id_list_prefix(22001, 1, 0), None);
    }

    #[test]
    fn match_syn_option_parses_flags_and_filters_keyword_only_disallowed() {
        assert_eq!(
            match_syn_option(b"CONTAINED rest", false),
            Some(SynOptionMatch {
                len: 9,
                kind: 0,
                flags: 1,
            })
        );
        assert_eq!(
            match_syn_option(b"contains=Foo,Bar", false),
            Some(SynOptionMatch {
                len: 8,
                kind: 1,
                flags: 0,
            })
        );
        assert_eq!(
            match_syn_option(b"cchar=* next", false),
            Some(SynOptionMatch {
                len: 5,
                kind: 11,
                flags: 0,
            })
        );
        assert!(match_syn_option(b"fold ", false).is_some());
        assert_eq!(match_syn_option(b"fold ", true), None);
        assert_eq!(match_syn_option(b"display ", true), None);
        assert_eq!(match_syn_option(b"extend ", true), None);
        assert_eq!(match_syn_option(b"unknown ", false), None);
    }

    #[test]
    fn syntime_comparison_and_arg_names() {
        assert_eq!(compare_syntime_totals(10, 10), 0);
        assert_eq!(compare_syntime_totals(20, 10), -1);
        assert_eq!(compare_syntime_totals(10, 20), 1);
        assert_eq!(syntime_arg_name(0), Some(c"on"));
        assert_eq!(syntime_arg_name(3), Some(c"report"));
        assert_eq!(syntime_arg_name(4), None);
    }

    #[test]
    fn classify_syntax_id_covers_all_ranges() {
        assert_eq!(classify_syntax_id(20000, false), SyntaxIdEntry::All);
        assert_eq!(classify_syntax_id(20000, true), SyntaxIdEntry::AllBut);
        assert_eq!(classify_syntax_id(20999, false), SyntaxIdEntry::All);
        assert_eq!(classify_syntax_id(21000, false), SyntaxIdEntry::Top);
        assert_eq!(classify_syntax_id(22000, true), SyntaxIdEntry::Contained);
        assert_eq!(classify_syntax_id(23000, false), SyntaxIdEntry::Cluster(0));
        assert_eq!(classify_syntax_id(23042, true), SyntaxIdEntry::Cluster(42));
        assert_eq!(classify_syntax_id(1, false), SyntaxIdEntry::Group(0));
        assert_eq!(classify_syntax_id(17, true), SyntaxIdEntry::Group(16));
    }

    #[test]
    fn parse_syn_region_key_recognizes_case_insensitive_clauses() {
        assert_eq!(
            parse_syn_region_key(b"start=/a/"),
            Some((SynRegionKey::Start, 5))
        );
        assert_eq!(
            parse_syn_region_key(b"SKIP = /b/"),
            Some((SynRegionKey::Skip, 4))
        );
        assert_eq!(
            parse_syn_region_key(b"End\t=/c/"),
            Some((SynRegionKey::End, 3))
        );
        assert_eq!(
            parse_syn_region_key(b"MatchGroup=NONE"),
            Some((SynRegionKey::MatchGroup, 10))
        );
        assert_eq!(parse_syn_region_key(b"contains=ALL"), None);
        assert_eq!(parse_syn_region_key(b""), None);
    }

    #[test]
    fn push_unescaped_syn_keyword_unescapes_and_nul_terminates() {
        let mut out = Vec::new();
        let n = push_unescaped_syn_keyword(b"foo\\ bar baz", &mut out);
        assert_eq!(n, 8);
        assert_eq!(out, b"foo bar\0");

        out.clear();
        let n = push_unescaped_syn_keyword(b"end\\", &mut out);
        assert_eq!(n, 4);
        assert_eq!(out, b"end\\\0");
    }

    #[test]
    fn cmp_syntime_desc_orders_largest_first() {
        assert_eq!(cmp_syntime_desc(100, 100), core::cmp::Ordering::Equal);
        assert_eq!(cmp_syntime_desc(200, 100), core::cmp::Ordering::Less);
        assert_eq!(cmp_syntime_desc(50, 100), core::cmp::Ordering::Greater);

        let mut totals = [10u64, 500, 0, 250, 250];
        totals.sort_by(|&a, &b| cmp_syntime_desc(a, b));
        assert_eq!(totals, [500, 250, 250, 10, 0]);
    }

    fn blank_state_item(idx: i32, flags: i32) -> StateItem {
        StateItem {
            idx,
            id: 0,
            trans_id: 0,
            match_lnum: 0,
            start_col: 0,
            match_end: Pos { line: 0, col: 0 },
            highlight_start: Pos { line: 0, col: 0 },
            highlight_end: Pos { line: 0, col: 0 },
            end_of_end: Pos { line: 0, col: 0 },
            end_idx: 0,
            ends: 0,
            attr: 0,
            flags,
            seqnr: 0,
            cchar: 0,
            cont_list: ContList::None,
            next_list: None,
            extmatch: ptr::null_mut(),
        }
    }

    fn blank_syn_pattern(id: i16, match_id: i16, flags: i32) -> SynPattern {
        SynPattern {
            kind: 0,
            syncing: false,
            match_id,
            off_flags: 0,
            offsets: [0; 7],
            flags,
            cchar: 0,
            ic: 0,
            sync_idx: 0,
            line_id: 0,
            start_col: 0,
            cont_list: None,
            next_list: None,
            syn: SpSyn {
                inc_tag: 0,
                id,
                cont_in_list: None,
            },
            pattern: None,
            prog: ptr::null_mut(),
            time: SynTime {
                total: 0,
                slowest: 0,
                count: 0,
                matched: 0,
            },
        }
    }

    #[test]
    fn syn_time_clear_zeroes_all_counters() {
        let mut t = SynTime {
            total: 42,
            slowest: 17,
            count: 9,
            matched: 3,
        };
        t.clear();
        assert_eq!((t.total, t.slowest, t.count, t.matched), (0, 0, 0, 0));
    }

    #[test]
    fn cur_foldlevel_counts_hl_fold_items() {
        let items = [
            blank_state_item(0, HL_FOLD),
            blank_state_item(1, 0),
            blank_state_item(2, HL_FOLD | HL_KEEPEND),
        ];
        assert_eq!(cur_foldlevel(&items), 2);
        assert_eq!(cur_foldlevel(&[]), 0);
    }

    #[test]
    fn did_match_already_in_checks_state_stack_and_matched_ids() {
        let mut s0 = blank_state_item(5, 0);
        s0.match_lnum = 10;
        s0.start_col = 4;
        let items = [s0];
        assert!(did_match_already_in(&items, 10, 4, &[], 5));
        assert!(!did_match_already_in(&items, 10, 5, &[], 5));
        assert!(did_match_already_in(&items, 10, 5, &[3, 7], 7));
        assert!(!did_match_already_in(&items, 10, 5, &[3, 7], 9));
    }

    #[test]
    fn check_keepend_slice_clamps_inner_items_to_outer_keepend() {
        let mut outer = blank_state_item(0, HL_KEEPEND);
        outer.ends = 1;
        outer.match_end = Pos { line: 5, col: 10 };
        outer.highlight_end = Pos { line: 5, col: 8 };

        let mut inner = blank_state_item(1, 0);
        inner.match_end = Pos { line: 7, col: 2 };
        inner.highlight_end = Pos { line: 0, col: 0 };

        let mut items = [outer, inner];
        check_keepend_slice(&mut items, 0);
        assert_eq!(items[1].ends, 1);
        assert_eq!((items[1].match_end.line, items[1].match_end.col), (5, 10));
        assert_eq!(
            (items[1].highlight_end.line, items[1].highlight_end.col),
            (5, 8)
        );
        assert_eq!((items[1].end_of_end.line, items[1].end_of_end.col), (5, 10));
    }

    #[test]
    fn update_si_attr_in_handles_normal_match_and_transparent_inheritance() {
        let patterns = [
            blank_syn_pattern(11, 22, 0),
            blank_syn_pattern(33, 44, HL_TRANSP),
        ];
        let mut items = [blank_state_item(0, 0), blank_state_item(1, 0)];
        update_si_attr_in(&mut items, &patterns, 0, |id| id * 10);
        assert_eq!(
            (items[0].id, items[0].attr, items[0].trans_id),
            (11, 110, 11)
        );

        update_si_attr_in(&mut items, &patterns, 1, |id| id * 10);
        assert_eq!(items[1].id, 33);
        assert_eq!(items[1].attr, 110);
        assert_eq!(items[1].trans_id, 11);
        assert_ne!(items[1].flags & HL_TRANS_CONT, 0);

        let mut match_items = [blank_state_item(0, HL_MATCH)];
        update_si_attr_in(&mut match_items, &patterns, 0, |id| id * 10);
        assert_eq!((match_items[0].id, match_items[0].attr), (22, 220));
    }

    fn blank_syn_block() -> SynBlock {
        SynBlock {
            keywords: HashTable {
                mask: 0,
                used: 0,
                filled: 0,
                locked: 0,
                changed: 0,
                array: ptr::null_mut(),
                smallarray: [crate::hashtab::HashItem {
                    hash: 0,
                    key: ptr::null_mut(),
                }; 16],
            },
            keywords_ic: HashTable {
                mask: 0,
                used: 0,
                filled: 0,
                locked: 0,
                changed: 0,
                array: ptr::null_mut(),
                smallarray: [crate::hashtab::HashItem {
                    hash: 0,
                    key: ptr::null_mut(),
                }; 16],
            },
            error: false,
            slow: false,
            ic: 0,
            foldlevel: 0,
            spell: 0,
            patterns: GArray {
                len: 0,
                maxlen: 0,
                itemsize: 0,
                growsize: 0,
                data: ptr::null_mut(),
            },
            clusters: GArray {
                len: 0,
                maxlen: 0,
                itemsize: 0,
                growsize: 0,
                data: ptr::null_mut(),
            },
            spell_cluster: 0,
            nospell_cluster: 0,
            containedin: 0,
            sync_flags: 0,
            sync_id: 0,
            sync_minlines: 0,
            sync_maxlines: 0,
            sync_linebreaks: 0,
            linecont_pattern: ptr::null_mut(),
            linecont_prog: ptr::null_mut(),
            linecont_time: SynTime {
                total: 0,
                slowest: 0,
                count: 0,
                matched: 0,
            },
            linecont_ic: 0,
            topgroup: 0,
            conceal: 0,
            folditems: 0,
            state_array: ptr::null_mut(),
            state_len: 0,
            first: ptr::null_mut(),
            firstfree: ptr::null_mut(),
            free_count: 0,
            check_lnum: 0,
            last_tick: 0,
        }
    }

    #[test]
    fn syn_block_is_present_checks_patterns_clusters_and_keywords() {
        let mut block = blank_syn_block();
        assert!(!block.is_present());
        block.patterns.len = 1;
        assert!(block.is_present());
        block.patterns.len = 0;
        block.keywords_ic.used = 2;
        assert!(block.is_present());
    }

    #[test]
    fn syn_stack_apply_changes_entry_handles_unaffected_freed_and_shifted_lines() {
        assert_eq!(
            syn_stack_apply_changes_entry(5, 0, 0, 10, 15, 2),
            Some((5, 0))
        );
        assert_eq!(syn_stack_apply_changes_entry(12, 0, 0, 10, 15, 2), None);
        assert_eq!(
            syn_stack_apply_changes_entry(20, 12, 0, 10, 15, 3),
            Some((23, 15))
        );
        assert_eq!(
            syn_stack_apply_changes_entry(20, 0, 0, 10, 15, -2),
            Some((18, 15))
        );
    }

    #[test]
    fn syn_stack_equal_slices_compares_len_next_list_idx_and_extmatch() {
        let saved = [BufState {
            idx: 3,
            flags: 0,
            seqnr: 1,
            cchar: 0,
            extmatch: ptr::null_mut(),
        }];
        let cur = [blank_state_item(3, 0)];
        assert!(syn_stack_equal_slices(
            &saved,
            &cur,
            None,
            None,
            |_, _, _| false
        ));
        let list_a: IdList = Arc::from([1i16, 2]);
        let list_a_clone = Arc::clone(&list_a);
        let list_b: IdList = Arc::from([1i16, 2]);
        assert!(syn_stack_equal_slices(
            &saved,
            &cur,
            Some(&list_a),
            Some(&list_a_clone),
            |_, _, _| false
        ));
        assert!(!syn_stack_equal_slices(
            &saved,
            &cur,
            Some(&list_a),
            Some(&list_b),
            |_, _, _| false
        ));
        assert!(!syn_stack_equal_slices(
            &saved,
            &[],
            None,
            None,
            |_, _, _| true
        ));
        let cur_diff = [blank_state_item(4, 0)];
        assert!(!syn_stack_equal_slices(
            &saved,
            &cur_diff,
            None,
            None,
            |_, _, _| true
        ));
    }

    #[test]
    fn apply_syn_toggle_cmd_covers_conceal_case_foldlevel_and_spell() {
        let mut block = blank_syn_block();
        assert_eq!(
            apply_syn_toggle_cmd(SynToggleCmd::Conceal, &mut block, b"on"),
            SynToggleOutcome::Done { redraw: false }
        );
        assert_eq!(block.conceal, 1);
        assert_eq!(
            apply_syn_toggle_cmd(SynToggleCmd::Conceal, &mut block, b""),
            SynToggleOutcome::Message(c"syntax conceal on", false)
        );
        assert_eq!(
            apply_syn_toggle_cmd(SynToggleCmd::Case, &mut block, b"ignore"),
            SynToggleOutcome::Done { redraw: false }
        );
        assert_eq!(block.ic, 1);
        assert_eq!(
            apply_syn_toggle_cmd(SynToggleCmd::Foldlevel, &mut block, b"minimum extra"),
            SynToggleOutcome::IllegalArg(8)
        );
        assert_eq!(block.foldlevel, 1);
        assert_eq!(
            apply_syn_toggle_cmd(SynToggleCmd::Spell, &mut block, b"toplevel"),
            SynToggleOutcome::Done { redraw: true }
        );
        assert_eq!(block.spell, 1);
        assert_eq!(
            apply_syn_toggle_cmd(SynToggleCmd::Spell, &mut block, b"bogus"),
            SynToggleOutcome::IllegalArg(0)
        );
    }

    #[test]
    fn syn_chartab_is_ascii_word_checks_bitset_bounds_and_nul() {
        let mut chartab = [0u64; 4];
        chartab[usize::from(b'a') >> 6] |= 1u64 << (b'a' & 63);
        chartab[usize::from(b'_') >> 6] |= 1u64 << (b'_' & 63);
        chartab[0] |= 1u64; // NUL bit must still return false
        assert!(syn_chartab_is_ascii_word(&chartab, b'a'));
        assert!(syn_chartab_is_ascii_word(&chartab, b'_'));
        assert!(!syn_chartab_is_ascii_word(&chartab, 0));
        assert!(!syn_chartab_is_ascii_word(&chartab, b' '));
        assert!(!syn_chartab_is_ascii_word(&chartab, 0x80));
    }

    #[test]
    fn syn_runtime_invalidate_and_pop_bookkeeping_update_state_fields() {
        let mut rt = SynRuntime {
            current_attr: 0,
            current_id: 0,
            current_trans_id: 0,
            current_flags: 0,
            current_seqnr: 0,
            current_sub_char: 0,
            keepend_level: 1,
            next_seqnr: 0,
            next_match_col: 0,
            next_match_m_endpos: Pos { line: 0, col: 0 },
            next_match_h_startpos: Pos { line: 0, col: 0 },
            next_match_h_endpos: Pos { line: 0, col: 0 },
            next_match_idx: 5,
            next_match_flags: 0,
            next_match_eos_pos: Pos { line: 0, col: 0 },
            next_match_eoe_pos: Pos { line: 0, col: 0 },
            next_match_end_idx: 0,
            next_match_extmatch: ptr::null_mut(),
            current_lnum: 0,
            current_col: 0,
            current_state_stored: false,
            current_finished: false,
            current_state: vec![StateItem::default(), StateItem::default()],
            current_state_valid: true,
            current_next_list: None,
            current_next_flags: 0,
            current_line_id: 0,
            syn_win: ptr::null_mut(),
            syn_buf: ptr::null_mut(),
            syn_block: ptr::null_mut(),
        };
        rt.pop_state_bookkeeping();
        assert_eq!(rt.current_state.len(), 1);
        assert_eq!(rt.next_match_idx, -1);
        assert_eq!(rt.keepend_level, -1);

        rt.keepend_level = 2;
        rt.next_match_idx = 5;
        rt.next_match_end_idx = 3;
        rt.current_state_stored = true;
        rt.invalidate_fields();
        assert!(!rt.current_state_valid);
        assert_eq!(rt.keepend_level, -1);
        assert_eq!(rt.next_match_idx, -1);
        assert_eq!(rt.next_match_end_idx, 0);
        assert!(!rt.current_state_stored);
        assert!(rt.current_next_list.is_none());
    }

    #[test]
    fn state_storage_handles_inline_heap_and_clear_without_unsafe() {
        let mut storage = StateStorage::default();
        assert!(storage.as_slice().is_empty());

        let small: Vec<StateItem> = (0..3)
            .map(|i| StateItem {
                idx: i,
                flags: i * 2,
                seqnr: i + 10,
                cchar: i + 65,
                ..StateItem::default()
            })
            .collect();
        storage.replace_from(&small, |em| em);
        assert!(matches!(storage, StateStorage::Inline { len: 3, .. }));
        assert_eq!(storage.as_slice().len(), 3);
        assert_eq!(storage.as_slice()[2].idx, 2);
        assert_eq!(storage.as_slice()[2].cchar, 67);

        let large: Vec<StateItem> = (0..10)
            .map(|i| StateItem {
                idx: i + 100,
                flags: 1,
                seqnr: i,
                cchar: 0,
                ..StateItem::default()
            })
            .collect();
        storage.replace_from(&large, |em| em);
        assert!(matches!(storage, StateStorage::Heap(_)));
        assert_eq!(storage.as_slice().len(), 10);
        assert_eq!(storage.as_slice()[9].idx, 109);

        storage.clear();
        assert!(matches!(storage, StateStorage::Inline { len: 0, .. }));
        assert!(storage.as_slice().is_empty());
    }

    #[test]
    fn build_syntime_entries_filters_zero_counts_sums_and_sorts_desc() {
        let mut p0 = blank_syn_pattern(10, 0, 0);
        p0.time = SynTime {
            total: 50,
            slowest: 30,
            count: 2,
            matched: 1,
        };
        let mut p1 = blank_syn_pattern(20, 0, 0);
        p1.time = SynTime {
            total: 0,
            slowest: 0,
            count: 0,
            matched: 0,
        };
        let mut p2 = blank_syn_pattern(30, 0, 0);
        p2.time = SynTime {
            total: 200,
            slowest: 120,
            count: 4,
            matched: 3,
        };

        let (entries, total, total_count) =
            build_syntime_entries(&[p0, p1, p2], |t, c| t / c as u64);
        assert_eq!(total, 250);
        assert_eq!(total_count, 6);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].id, 30);
        assert_eq!(entries[0].average, 50);
        assert_eq!(entries[1].id, 10);
        assert_eq!(entries[1].average, 25);
    }

    #[test]
    fn adjust_sync_indices_on_remove_shifts_and_invalidates_targets() {
        let mut sync_before = blank_syn_pattern(1, 0, HL_SYNC);
        sync_before.sync_idx = 0;

        let mut sync_target = blank_syn_pattern(2, 0, HL_SYNC);
        sync_target.sync_idx = 2;

        let mut sync_after = blank_syn_pattern(3, 0, HL_SYNC);
        sync_after.sync_idx = 4;

        let mut non_sync = blank_syn_pattern(4, 0, 0);
        non_sync.sync_idx = 2;

        let mut pats = [sync_before, sync_target, sync_after, non_sync];
        adjust_sync_indices_on_remove(&mut pats, 2);

        assert_eq!(pats[0].sync_idx, 0);
        assert_eq!(pats[1].sync_idx, NONE_IDX);
        assert_eq!(pats[2].sync_idx, 3);
        assert_eq!(pats[3].sync_idx, 2);

        // Removing index 0 shifts remaining sync_idx > 0 down and invalidates sync_idx == 0.
        adjust_sync_indices_on_remove(&mut pats, 0);
        assert_eq!(pats[0].sync_idx, NONE_IDX);
        assert_eq!(pats[1].sync_idx, NONE_IDX);
        assert_eq!(pats[2].sync_idx, 2);
    }

    #[test]
    fn cluster_op_and_id_list_token_parsers_handle_all_variants() {
        assert_eq!(parse_cluster_op(b"ADD=foo"), Some((3, ClusterOp::Add)));
        assert_eq!(
            parse_cluster_op(b"remove\tbar"),
            Some((6, ClusterOp::Remove))
        );
        assert_eq!(
            parse_cluster_op(b"contains =baz"),
            Some((8, ClusterOp::Contains))
        );
        assert_eq!(parse_cluster_op(b"adding=foo"), None);
        assert_eq!(parse_cluster_op(b"add"), None);

        assert_eq!(next_id_list_token_len(b"@cCluster,cFoo"), 9);
        assert_eq!(next_id_list_token_len(b"cComment nextgroup=x"), 8);
        assert_eq!(next_id_list_token_len(b"ALL"), 3);

        assert_eq!(
            classify_id_list_token(b"ALLBUT"),
            IdListToken::Special {
                name: c"ALLBUT",
                base_id: 20000,
            }
        );
        assert_eq!(
            classify_id_list_token(b"TOP"),
            IdListToken::Special {
                name: c"TOP",
                base_id: 21000,
            }
        );
        assert_eq!(
            classify_id_list_token(b"@cCluster"),
            IdListToken::Cluster(b"cCluster")
        );
        assert_eq!(
            classify_id_list_token(b"cString"),
            IdListToken::Group(b"cString")
        );
        assert_eq!(classify_id_list_token(b"c.*"), IdListToken::Pattern(b"c.*"));
    }

    #[test]
    fn syn_keyword_optional_expander_and_cluster_completion_formatting() {
        let mut emitted = Vec::new();
        assert_eq!(
            expand_syn_keyword_optional(b"for", |_| 1, |kw| emitted.push(kw.to_vec())),
            Ok(())
        );
        assert_eq!(emitted, vec![b"for".to_vec()]);

        emitted.clear();
        assert_eq!(
            expand_syn_keyword_optional(b"wh[ile]", |_| 1, |kw| emitted.push(kw.to_vec())),
            Ok(())
        );
        assert_eq!(
            emitted,
            vec![
                b"wh".to_vec(),
                b"whi".to_vec(),
                b"whil".to_vec(),
                b"while".to_vec()
            ]
        );

        // Missing closing bracket reports accumulated keyword.
        emitted.clear();
        assert_eq!(
            expand_syn_keyword_optional(b"ab[cd", |_| 1, |kw| emitted.push(kw.to_vec())),
            Err(SynKeywordError::MissingCloseBracket(b"abcd".to_vec()))
        );
        assert_eq!(
            emitted,
            vec![b"ab".to_vec(), b"abc".to_vec(), b"abcd".to_vec()]
        );

        // Trailing bytes after `]` report both prefix and trailing slice.
        emitted.clear();
        assert_eq!(
            expand_syn_keyword_optional(b"ab[c]xy", |_| 1, |kw| emitted.push(kw.to_vec())),
            Err(SynKeywordError::TrailingChars {
                prefix: b"abc".to_vec(),
                trailing: b"xy".to_vec(),
            })
        );

        // Multi-byte step in optional tail advances whole UTF-8 character.
        emitted.clear();
        let utf8_kw = "a[é]".as_bytes();
        assert_eq!(
            expand_syn_keyword_optional(
                utf8_kw,
                |s| if s[0] >= 0x80 { 2 } else { 1 },
                |kw| emitted.push(kw.to_vec()),
            ),
            Ok(())
        );
        assert_eq!(emitted, vec![b"a".to_vec(), "aé".as_bytes().to_vec()]);

        let mut buf = [0xAAu8; 6];
        assert_eq!(format_cluster_completion_name(b"cTop", &mut buf), 5);
        assert_eq!(&buf[..6], b"@cTop\0");

        let mut tiny = [0xAAu8; 4];
        assert_eq!(format_cluster_completion_name(b"abcdef", &mut tiny), 3);
        assert_eq!(&tiny[..4], b"@ab\0");
    }

    #[test]
    fn syn_sync_arg_matchgroup_and_region_lookup_parsers() {
        assert_eq!(parse_syn_sync_arg(b"ccomment"), Some(SynSyncArg::CComment));
        assert_eq!(
            parse_syn_sync_arg(b"FROMSTART"),
            Some(SynSyncArg::FromStart)
        );
        assert_eq!(parse_syn_sync_arg(b"LineCont"), Some(SynSyncArg::LineCont));
        assert_eq!(parse_syn_sync_arg(b"match"), Some(SynSyncArg::Match));
        assert_eq!(parse_syn_sync_arg(b"region"), Some(SynSyncArg::Region));
        assert_eq!(parse_syn_sync_arg(b"clear"), Some(SynSyncArg::Clear));

        assert_eq!(
            parse_syn_sync_arg(b"lines=200"),
            Some(SynSyncArg::MinLines(200))
        );
        assert_eq!(
            parse_syn_sync_arg(b"minlines=50"),
            Some(SynSyncArg::MinLines(50))
        );
        assert_eq!(
            parse_syn_sync_arg(b"MAXLINES=100"),
            Some(SynSyncArg::MaxLines(100))
        );
        assert_eq!(
            parse_syn_sync_arg(b"linebreaks=3"),
            Some(SynSyncArg::LineBreaks(3))
        );
        assert_eq!(
            parse_syn_sync_arg(b"lines=42extra"),
            Some(SynSyncArg::MinLines(42))
        );
        // Overflow returns default 0 matching getdigits_int(..., strict=false, default=0).
        assert_eq!(
            parse_syn_sync_arg(b"lines=999999999999999"),
            Some(SynSyncArg::MinLines(0))
        );

        assert_eq!(parse_syn_sync_arg(b"lines"), None);
        assert_eq!(parse_syn_sync_arg(b"lines="), None);
        assert_eq!(parse_syn_sync_arg(b"lines=abc"), None);
        assert_eq!(parse_syn_sync_arg(b"unknown"), None);

        assert_eq!(parse_matchgroup_token(b"NONE start=/a/"), (4, true));
        assert_eq!(parse_matchgroup_token(b"NoneGroup rest"), (9, false));
        assert_eq!(parse_matchgroup_token(b"Comment"), (7, false));

        let mk_pat = |id: i16, kind: u8| SynPattern {
            kind,
            syncing: false,
            match_id: 0,
            off_flags: 0,
            offsets: [0; 7],
            flags: 0,
            cchar: 0,
            ic: 0,
            sync_idx: 0,
            line_id: 0,
            start_col: 0,
            cont_list: None,
            next_list: None,
            syn: SpSyn {
                inc_tag: 0,
                id,
                cont_in_list: None,
            },
            pattern: None,
            prog: core::ptr::null_mut(),
            time: SynTime {
                total: 0,
                slowest: 0,
                count: 0,
                matched: 0,
            },
        };
        let patterns = [mk_pat(12, 2), mk_pat(12, 1), mk_pat(12, 2)];
        assert_eq!(find_sync_region_pattern_idx(&patterns, 12), Some(2));
        assert_eq!(find_sync_region_pattern_idx(&patterns[..2], 12), Some(0));
        assert_eq!(find_sync_region_pattern_idx(&patterns, 99), None);
    }

    #[test]
    fn chartab_swap_pattern_removal_and_match_offset_helpers() {
        let mut buf_tab = [1u8; CHARTAB_LEN];
        let block_tab = [9u8; CHARTAB_LEN];
        let saved = swap_chartab(&mut buf_tab, &block_tab);
        assert_eq!(saved, [1u8; CHARTAB_LEN]);
        assert_eq!(buf_tab, [9u8; CHARTAB_LEN]);

        assert_eq!(syn_stack_target_len(0, 24), 150);
        assert_eq!(syn_stack_target_len(100_000, 50), 1000);
        assert_eq!(syn_stack_target_len(2000, 50), 287);

        let mk_pat = |id: i16, flags: i32, sync_idx: i32| SynPattern {
            kind: 1,
            syncing: false,
            match_id: 0,
            off_flags: 0,
            offsets: [0; 7],
            flags,
            cchar: 0,
            ic: 0,
            sync_idx,
            line_id: 0,
            start_col: 0,
            cont_list: None,
            next_list: None,
            syn: SpSyn {
                inc_tag: 0,
                id,
                cont_in_list: None,
            },
            pattern: None,
            prog: core::ptr::null_mut(),
            time: SynTime {
                total: 0,
                slowest: 0,
                count: 0,
                matched: 0,
            },
        };
        let mut pats = [
            mk_pat(10, 0, -1),
            mk_pat(20, HL_SYNC, 1),
            mk_pat(30, HL_SYNC, 2),
        ];
        let new_len = remove_pattern_at_slice(&mut pats, 1);
        assert_eq!(new_len, 2);
        assert_eq!(pats[0].syn.id, 10);
        assert_eq!(pats[1].syn.id, 30);
        assert_eq!(pats[1].sync_idx, 1);

        // Character-offset stepper handles forward, backward, multibyte steps, and clamping.
        assert_eq!(step_line_by_chars(10, 2, 3, |_| 2, |_| 1), 8);
        assert_eq!(step_line_by_chars(10, 8, 5, |_| 2, |_| 1), 10);
        assert_eq!(step_line_by_chars(10, 6, -2, |_| 1, |_| 2), 2);
        assert_eq!(step_line_by_chars(10, 1, -5, |_| 1, |_| 2), 0);

        // Skip-column advancement handles non-advancing, in-match, and clamped beyond-end positions.
        assert_eq!(advance_skip_column(5, 3, 8, 20), 6);
        assert_eq!(advance_skip_column(5, 7, 8, 20), 7);
        assert_eq!(advance_skip_column(5, 12, 8, 20), 12);
        assert_eq!(advance_skip_column(5, 25, 8, 20), 20);
        assert_eq!(advance_skip_column(5, 25, 22, 20), 22);
    }

    #[test]
    fn syn_defaults_and_ascii_alpha_prefix() {
        let pat = SynPattern::default();
        assert_eq!(pat.kind, 0);
        assert!(!pat.syncing);
        assert!(pat.cont_list.is_none());
        assert!(pat.next_list.is_none());
        assert!(pat.pattern.is_none());
        assert!(pat.pattern_bytes().is_empty());
        assert!(pat.pattern_cstr_ptr().is_null());
        assert!(pat.prog.is_null());
        assert!(pat.syn.cont_in_list.is_none());

        let pat_with_str = SynPattern {
            pattern: std::ffi::CString::new(b"foo\\|bar").ok(),
            ..SynPattern::default()
        };
        assert_eq!(pat_with_str.pattern_bytes(), b"foo\\|bar");
        assert!(!pat_with_str.pattern_cstr_ptr().is_null());

        let m = empty_regex_match();
        assert!(m.prog.is_null());
        assert!(!m.ic);
        assert_eq!(m.col, 0);

        let mm = empty_multi_match();
        assert!(mm.prog.is_null());
        assert_eq!(mm.ic, 0);
        assert_eq!(mm.maxcol, 0);

        assert_eq!(ascii_alpha_prefix(b"keyword foo bar"), b"keyword");
        assert_eq!(ascii_alpha_prefix(b"clear"), b"clear");
        assert_eq!(ascii_alpha_prefix(b"123abc"), b"");
        assert_eq!(ascii_alpha_prefix(b""), b"");
    }

    #[test]
    fn syn_state_pool_and_keyword_list_state_without_unsafe() {
        let mut pool = SynStatePool {
            entries: [5, 10, 20]
                .into_iter()
                .map(|lnum| SynState {
                    lnum,
                    ..SynState::default()
                })
                .collect(),
            target_len: 10,
            allocated: true,
            last_tick: 0,
        };
        assert_eq!(pool.free_count(), 7);
        assert_eq!(pool.find_entry(1), None);
        assert_eq!(pool.find_entry(5), Some(0));
        assert_eq!(pool.find_entry(12), Some(1));
        assert_eq!(pool.find_entry(25), Some(2));
        pool.entries.clear();
        assert_eq!(pool.find_entry(10), None);
        assert_eq!(pool.free_count(), 10);

        let mut st = KeywordListState::default();
        assert!(!st.needs_newline(0, None, None));
        assert!(st.needs_newline(1, None, None));
        assert!(st.needs_newline(0x80, None, None));
        st.contained = 1;
        st.skipwhite = 0x100;
        assert!(!st.needs_newline(0x101, None, None));
        let next_a: IdList = Arc::from([10i16]);
        let next_b: IdList = Arc::from([10i16]);
        st.next = Some(Arc::clone(&next_a));
        assert!(!st.needs_newline(0x101, None, Some(&next_a)));
        assert!(st.needs_newline(0x101, None, Some(&next_b)));
        st.reset();
        assert_eq!(st, KeywordListState::default());
    }

    #[test]
    fn syn_block_store_keyword_insertion_lifo_and_clearing_without_unsafe() {
        let mut block = Box::new(blank_syn_block());
        let key = block_key(&*block);

        add_keyword(&mut block, b"if", 1, 0, None, None, 0);
        add_keyword(&mut block, b"if", 2, 1, None, None, 0);
        add_keyword(&mut block, b"else", 1, 0, None, None, 0);
        assert_eq!(block.keywords.used, 3);
        assert!(block.is_present());

        // LIFO order: newest entry is checked first; top-level (`si_idx = None`) skips
        // `contained` (`flags & 1 != 0`) and selects the earlier non-contained entry (`id = 1`).
        let selected_top = with_store(key, |store| {
            let entries = store.keywords.get(b"if".as_slice()).unwrap();
            assert_eq!(entries.len(), 2);
            assert_eq!(entries[0].syn.id, 1);
            assert_eq!(entries[1].syn.id, 2);
            select_keyword(entries, None).map(|e| e.syn.id)
        })
        .flatten();
        assert_eq!(selected_top, Some(1));

        // Adding another non-contained entry for `"if"` takes priority over `id = 1` via LIFO.
        add_keyword(&mut block, b"if", 3, 0, None, None, 0);
        assert_eq!(block.keywords.used, 4);
        let selected_lifo = with_store(key, |store| {
            select_keyword(store.keywords.get(b"if".as_slice()).unwrap(), None).map(|e| e.syn.id)
        })
        .flatten();
        assert_eq!(selected_lifo, Some(3));

        // `syn_clear_keyword` removes only matching `id` while preserving LIFO order of others.
        let removed_id1 = syn_clear_keyword(&mut block, 1);
        assert_eq!(removed_id1.len(), 2);
        assert_eq!(block.keywords.used, 2);
        with_store(key, |store| {
            assert!(!store.keywords.contains_key(b"else".as_slice()));
            let entries = store.keywords.get(b"if".as_slice()).unwrap();
            let ids: Vec<i16> = entries.iter().map(|e| e.syn.id).collect();
            assert_eq!(ids, vec![2, 3]);
            assert_eq!(select_keyword(entries, None).map(|e| e.syn.id), Some(3));
        });

        // `syn_stack_free_block` must preserve keyword tables even when patterns/clusters are empty.
        syn_stack_free_block(&mut block);
        assert!(
            with_store(key, |store| store.keywords.contains_key(b"if".as_slice())).unwrap_or(false)
        );

        // `clear_keywtab` clears both maps and resets mirrored counts.
        let remaining = clear_keywtab(&mut block);
        assert_eq!(remaining.len(), 2);
        assert_eq!(block.keywords.used, 0);
        assert_eq!(block.keywords_ic.used, 0);
        assert!(!block.is_present());
        syn_stack_free_block(&mut block);
        assert!(with_store(key, |_| ()).is_none());
    }

    #[test]
    fn cont_list_and_syn_combine_list_slice_without_unsafe() {
        assert_eq!(ContList::default(), ContList::None);
        assert!(ContList::None.is_none());
        assert!(!ContList::AllNonContained.is_none());
        let list_a = ContList::from_opt(Some(Arc::from([3i16, 7])));
        assert!(!list_a.is_none());
        assert_eq!(ContList::from_opt(None), ContList::None);

        let mut list: Option<IdList> = None;
        syn_combine_list_slice(&mut list, &[5, 2], ClusterOp::Remove);
        assert!(list.is_none());

        syn_combine_list_slice(&mut list, &[5, 2], ClusterOp::Add);
        assert_eq!(list.as_deref(), Some(&[5i16, 2][..]));

        syn_combine_list_slice(&mut list, &[2, 8], ClusterOp::Add);
        assert_eq!(list.as_deref(), Some(&[2i16, 5, 8][..]));

        syn_combine_list_slice(&mut list, &[5], ClusterOp::Remove);
        assert_eq!(list.as_deref(), Some(&[2i16, 8][..]));

        syn_combine_list_slice(&mut list, &[2, 8], ClusterOp::Remove);
        assert!(list.is_none());

        syn_combine_list_slice(&mut list, &[10, 20], ClusterOp::Contains);
        assert_eq!(list.as_deref(), Some(&[10i16, 20][..]));

        syn_combine_list_slice(&mut list, &[], ClusterOp::Contains);
        assert!(list.is_none());
    }

    #[test]
    fn in_id_list_handles_cont_list_variants_prefixes_and_containedin_without_unsafe() {
        let syn_plain = SpSyn {
            inc_tag: 0,
            id: 5,
            cont_in_list: None,
        };
        assert_eq!(in_id_list(None, &ContList::None, &syn_plain, 0), 0);
        assert_eq!(
            in_id_list(None, &ContList::AllNonContained, &syn_plain, 0),
            1
        );
        assert_eq!(
            in_id_list(None, &ContList::AllNonContained, &syn_plain, 1),
            0
        );

        let exact = ContList::List(Arc::from([3i16, 5, 9]));
        assert_eq!(in_id_list(None, &exact, &syn_plain, 0), 1);
        let miss = ContList::List(Arc::from([3i16, 9]));
        assert_eq!(in_id_list(None, &miss, &syn_plain, 0), 0);

        // ALLBUT (20000 + inc_tag followed by excluded IDs)
        let all_but = ContList::List(Arc::from([20000i16, 5]));
        assert_eq!(in_id_list(None, &all_but, &syn_plain, 0), 0);
        let other = SpSyn {
            inc_tag: 0,
            id: 7,
            cont_in_list: None,
        };
        assert_eq!(in_id_list(None, &all_but, &other, 0), 1);

        // TOP (21000) matches non-contained (`flags & 1 == 0`) or `0x80000`
        let top_only = ContList::List(Arc::from([21000i16]));
        assert_eq!(in_id_list(None, &top_only, &syn_plain, 0), 1);
        assert_eq!(in_id_list(None, &top_only, &syn_plain, 1), 0);

        // CONTAINED (22000) matches contained (`flags & 1 != 0`)
        let contained_only = ContList::List(Arc::from([22000i16]));
        assert_eq!(in_id_list(None, &contained_only, &syn_plain, 1), 1);
        assert_eq!(in_id_list(None, &contained_only, &syn_plain, 0), 0);

        // `cont_in_list` via `si_idx` follows `HL_TRANS_CONT` and skips `HL_MATCH`
        let mut block = Box::new(blank_syn_block());
        let block_ptr: *mut SynBlock = &mut *block;
        let key = block_key(block_ptr);
        with_store_mut(key, |store| {
            store.patterns.push(blank_syn_pattern(42, 0, 0));
            store.patterns.push(blank_syn_pattern(99, 0, HL_TRANSP));
        });
        with_rt_mut(|rt| {
            rt.syn_block = block_ptr;
            rt.current_state = vec![
                blank_state_item(0, 0),
                blank_state_item(1, HL_TRANS_CONT),
                blank_state_item(0, HL_MATCH),
            ];
        });
        let syn_cont_in = SpSyn {
            inc_tag: 0,
            id: 77,
            cont_in_list: Some(Arc::from([42i16])),
        };
        assert_eq!(in_id_list(Some(1), &ContList::None, &syn_cont_in, 0), 1);
        assert_eq!(in_id_list(Some(2), &ContList::None, &syn_cont_in, 0), 0);
        syn_stack_free_block(&mut block);
    }

    #[test]
    fn next_syn_item_token_parses_clusters_groups_and_command_boundaries() {
        assert_eq!(next_syn_item_token(b""), None);
        assert_eq!(next_syn_item_token(b"|foo"), None);
        assert_eq!(next_syn_item_token(b"\"comment"), None);
        assert_eq!(next_syn_item_token(b"\nnext"), None);

        let input = b"@cCluster  cComment\tString|echo";
        let (t1, step1) = next_syn_item_token(input).unwrap();
        assert_eq!(t1, SynItemToken::Cluster(b"cCluster"));
        assert_eq!(step1, 11);

        let (t2, step2) = next_syn_item_token(&input[step1..]).unwrap();
        assert_eq!(t2, SynItemToken::Group(b"cComment"));
        assert_eq!(step2, 9);

        let (t3, step3) = next_syn_item_token(&input[step1 + step2..]).unwrap();
        assert_eq!(t3, SynItemToken::Group(b"String|echo"));
        assert_eq!(step3, 11);
        assert_eq!(next_syn_item_token(&input[step1 + step2 + step3..]), None);

        assert!(!syn_extmatch_equal(false, ptr::null_mut(), ptr::null_mut()));
    }

    #[test]
    fn compute_sync_start_line_and_apply_syn_sync_option_work() {
        assert_eq!(compute_sync_start_line(5, 10, 0), 1);
        assert_eq!(compute_sync_start_line(10, 1, 0), 9);
        assert_eq!(compute_sync_start_line(20, 4, 0), 12);
        assert_eq!(compute_sync_start_line(50, 20, 12), 38);
        assert_eq!(compute_sync_start_line(10, 10, 0), 1);

        let mut block = blank_syn_block();
        apply_syn_sync_option(&mut block, SynSyncArg::MinLines(25));
        apply_syn_sync_option(&mut block, SynSyncArg::MaxLines(100));
        apply_syn_sync_option(&mut block, SynSyncArg::LineBreaks(3));
        assert_eq!(
            (
                block.sync_minlines,
                block.sync_maxlines,
                block.sync_linebreaks
            ),
            (25, 100, 3)
        );
        apply_syn_sync_option(&mut block, SynSyncArg::FromStart);
        assert_eq!((block.sync_minlines, block.sync_maxlines), (i32::MAX, 0));
    }

    #[test]
    fn default_can_spell_and_syn_incl_toplevel_enforce_invariants() {
        let mut block = blank_syn_block();
        assert!(block.default_can_spell());
        block.spell_cluster = 23000;
        assert!(!block.default_can_spell());
        block.spell = 1;
        assert!(block.default_can_spell());
        block.spell = 2;
        assert!(!block.default_can_spell());

        let mut flags = 0;
        syn_incl_toplevel(&block, 7, &mut flags);
        assert_eq!(flags, 0);

        block.topgroup = 23000;
        let key = block_key(&block);
        with_store_mut(key, |store| {
            store.clusters.push(SynCluster {
                name: std::ffi::CString::new("Top").unwrap(),
                upper: b"TOP".to_vec(),
                list: None,
            });
        });
        syn_incl_toplevel(&block, 7, &mut flags);
        assert_eq!(flags, 1 | 0x80000);
        assert_eq!(
            with_clusters(key, |c| c[0].list.as_deref().unwrap().to_vec()),
            vec![7]
        );
        syn_stack_free_block(&mut block);
    }

    #[test]
    fn to_nul_terminated_appends_single_nul() {
        assert_eq!(to_nul_terminated(b""), b"\0");
        assert_eq!(to_nul_terminated(b"Comment"), b"Comment\0");
    }
}
