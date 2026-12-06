//! Syntax state uses native storage and preserves state transitions across callbacks.
use crate::garray::{self, GArray};
use crate::hashtab::HashTable;
use crate::regex::{ExtMatch, Pos};
use core::cell::{Cell, UnsafeCell};
use core::ffi::c_void;
use core::mem::{self, ManuallyDrop};
use core::ptr;
/// `offsetof(buf_T, b_mod_xlines)`.
pub const BUF_MOD_XLINES: usize = 284;
/// `offsetof(expand_T, xp_buf)`.
pub(crate) const XP_BUF: usize = 120;
/// `sizeof(((expand_T *)0)->xp_buf)`.
pub(crate) const XP_BUF_LEN: usize = 256;

#[repr(C)]
pub struct SyntaxHost(pub u8);
impl SyntaxHost {
    #[inline(always)]
    pub(crate) fn array(&self) -> *const crate::garray::ArrayHost {
        &raw const reovim_array_host
    }
    #[inline(always)]
    pub(crate) fn values(&self) -> *const crate::value::ValueHost {
        &raw const reovim_value_host
    }
    #[inline(always)]
    pub(crate) fn regex(&self) -> *const crate::regex::RegexHost {
        &raw const reovim_regex_host
    }
    #[inline(always)]
    fn syn_tm(&self) -> *mut u64 {
        SYN_TM.with(Cell::get)
    }
    #[inline(always)]
    fn set_syn_tm(&self, value: *mut u64) {
        SYN_TM.with(|c| c.set(value));
    }
    #[inline(always)]
    fn current_syn_inc_tag(&self) -> i32 {
        CURRENT_SYN_INC_TAG.with(Cell::get)
    }
    #[inline(always)]
    fn set_current_syn_inc_tag(&self, value: i32) {
        CURRENT_SYN_INC_TAG.with(|c| c.set(value));
    }
    #[inline(always)]
    fn running_syn_inc_tag(&self) -> i32 {
        RUNNING_SYN_INC_TAG.with(Cell::get)
    }
    #[inline(always)]
    fn set_running_syn_inc_tag(&self, value: i32) {
        RUNNING_SYN_INC_TAG.with(|c| c.set(value));
    }
    #[inline(always)]
    fn syn_time_on(&self) -> bool {
        SYN_TIME_ON.with(Cell::get)
    }
    #[inline(always)]
    fn set_syn_time_on(&self, value: bool) {
        SYN_TIME_ON.with(|c| c.set(value));
    }
    #[inline(always)]
    fn did_syntax_onoff(&self) -> bool {
        DID_SYNTAX_ONOFF.with(Cell::get)
    }
    #[inline(always)]
    fn set_did_syntax_onoff(&self, value: bool) {
        DID_SYNTAX_ONOFF.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn display_tick(&self) -> *const u64 {
        (&raw const globals_retired::display_tick).cast()
    }
    #[inline(always)]
    pub(crate) fn rows(&self) -> *const i32 {
        (&raw const globals_retired::Rows).cast()
    }
    #[inline(always)]
    pub(crate) fn empty_option(&self) -> *mut u8 {
        ptr::null_mut()
    }
    #[inline(always)]
    fn changedtick(&self) -> i64 {
        REOVIM_SYNTAX_CHANGEDTICK.with(Cell::get)
    }
    #[inline(always)]
    fn set_changedtick(&self, value: i64) {
        REOVIM_SYNTAX_CHANGEDTICK.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn curwin(&self) -> *mut *mut c_void {
        (&raw mut globals_retired::curwin).cast()
    }
    #[inline(always)]
    pub(crate) fn curbuf(&self) -> *mut *mut c_void {
        (&raw mut globals_retired::curbuf).cast()
    }
    #[inline(always)]
    pub(crate) fn first_win(&self) -> *mut *mut c_void {
        (&raw mut globals_retired::firstwin).cast()
    }
    #[inline(always)]
    pub(crate) fn got_int(&self) -> *const bool {
        (&raw const globals_retired::got_int).cast()
    }
    #[inline(always)]
    fn depth(&self) -> i32 {
        REOVIM_SYNTAX_DEPTH.with(Cell::get)
    }
    #[inline(always)]
    fn set_depth(&self, value: i32) {
        REOVIM_SYNTAX_DEPTH.with(|c| c.set(value));
    }
    #[inline(always)]
    pub fn hash_removed(&self) -> *const u8 {
        &raw const hash_removed
    }
    #[inline(always)]
    fn last_matchgroup(&self) -> i32 {
        LAST_MATCHGROUP.with(Cell::get)
    }
    #[inline(always)]
    fn set_last_matchgroup(&self, value: i32) {
        LAST_MATCHGROUP.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn msg_col(&self) -> *const i32 {
        (&raw const globals_retired::msg_col).cast()
    }
    #[inline(always)]
    pub(crate) fn columns(&self) -> *const i32 {
        (&raw const globals_retired::Columns).cast()
    }
    #[inline(always)]
    pub(crate) fn syntax_fname(&self) -> *const u8 {
        c"$VIMRUNTIME/syntax/%s.vim".as_ptr().cast()
    }
    #[inline(always)]
    fn syn_cmdlinep(&self) -> *mut *mut u8 {
        SYN_CMDLINEP.with(Cell::get)
    }
    #[inline(always)]
    fn set_syn_cmdlinep(&self, value: *mut *mut u8) {
        SYN_CMDLINEP.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn emsg_skip(&self) -> *mut i32 {
        (&raw mut globals_retired::emsg_skip).cast()
    }
    #[inline(always)]
    fn expand_what(&self) -> i32 {
        EXPAND_WHAT.with(Cell::get)
    }
    #[inline(always)]
    fn set_expand_what(&self, value: i32) {
        EXPAND_WHAT.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) fn include_link(&self) -> *mut i32 {
        ptr::null_mut()
    }
    #[inline(always)]
    pub(crate) fn include_default(&self) -> *mut i32 {
        ptr::null_mut()
    }
    #[inline(always)]
    pub(crate) fn include_none(&self) -> *mut i32 {
        ptr::null_mut()
    }
    #[inline(always)]
    pub(crate) fn cpo(&self) -> *mut *mut u8 {
        (&raw mut globals_retired::p_cpo).cast()
    }
    #[inline(always)]
    fn try_next_column(&self) -> bool {
        REOVIM_SYNTAX_TRY_NEXT_COLUMN.with(Cell::get)
    }
    #[inline(always)]
    fn set_try_next_column(&self, value: bool) {
        REOVIM_SYNTAX_TRY_NEXT_COLUMN.with(|c| c.set(value));
    }
    #[inline(always)]
    pub(crate) const fn buf_mod_xlines(&self) -> usize {
        BUF_MOD_XLINES
    }
    #[inline(always)]
    pub(crate) const fn xp_buf(&self) -> usize {
        XP_BUF
    }
    #[inline(always)]
    pub(crate) const fn xp_buf_len(&self) -> usize {
        XP_BUF_LEN
    }
    #[inline(always)]
    pub(crate) fn runtime_state(&self) -> *mut SynRuntime {
        REOVIM_SYNTAX_STATE.with(UnsafeCell::get)
    }
}
macro_rules! export {
 (safe_entry $c_name:literal, $entry:ident, $symbol:ident, $kernel:ident, ($($n:ident:$ty:ty),*)->$ret:ty) => {
 /// # Safety
 /// The caller supplies a live `SyntaxHost` pointer following the original C contract.
 pub unsafe extern "C" fn $symbol($($n:$ty,)*host:*const SyntaxHost)->$ret {
  // SAFETY: Caller supplies a valid `SyntaxHost` pointer.
  $kernel(unsafe { &*host },$($n),*)
 }
 /// # Safety
 /// Retains Neovim's C syntax.c entry point contract.
 #[unsafe(export_name = $c_name)]
 pub unsafe extern "C" fn $entry($($n:$ty),*)->$ret {
  $kernel(&reovim_syntax_host,$($n),*)
 }
 };
 (entry $c_name:literal, $entry:ident, $symbol:ident, $kernel:ident, ($($n:ident:$ty:ty),*)->$ret:ty) => {
 /// # Safety
 /// The caller supplies native layouts and live pointers following the original C contract.
 pub unsafe extern "C" fn $symbol($($n:$ty,)*host:*const SyntaxHost)->$ret {
  // SAFETY: Caller satisfies the syntax ABI contract for `host` and pointer arguments.
  unsafe { $kernel(&*host,$($n),*) }
 }
 /// # Safety
 /// Retains Neovim's C syntax.c entry point contract.
 #[unsafe(export_name = $c_name)]
 pub unsafe extern "C" fn $entry($($n:$ty),*)->$ret {
  // SAFETY: Caller satisfies Neovim's C `syntax.c` entry point contract.
  unsafe { $kernel(&reovim_syntax_host,$($n),*) }
 }
 };
 (entry_keep $c_name:literal, $entry:ident, $symbol:ident, $kernel:ident, ($($n:ident:$ty:ty),*)->$ret:ty) => {
 /// # Safety
 /// The caller supplies native layouts and live pointers following the original C contract.
 #[unsafe(no_mangle)]
 pub unsafe extern "C" fn $symbol($($n:$ty,)*host:*const SyntaxHost)->$ret {
  // SAFETY: Caller satisfies the syntax ABI contract for `host` and pointer arguments.
  unsafe { $kernel(&*host,$($n),*) }
 }
 /// # Safety
 /// Retains Neovim's C syntax.c entry point contract.
 #[unsafe(export_name = $c_name)]
 pub unsafe extern "C" fn $entry($($n:$ty),*)->$ret {
  // SAFETY: Caller satisfies Neovim's C `syntax.c` entry point contract.
  unsafe { $kernel(&reovim_syntax_host,$($n),*) }
 }
 };
 ($symbol:ident,$kernel:ident,($($n:ident:$ty:ty),*)->$ret:ty) => {
 /// # Safety
 /// The caller supplies native layouts and live pointers following the original C contract.
 pub unsafe extern "C" fn $symbol($($n:$ty,)*host:*const SyntaxHost)->$ret {
  // SAFETY: Caller satisfies the syntax ABI contract for `host` and pointer arguments.
  unsafe { $kernel(&*host,$($n),*) }
 }
 };
}

#[inline]
unsafe fn empty_option(h: &SyntaxHost) -> *mut u8 {
    if h.empty_option().is_null() {
        REOVIM_OPTION_HOST.0.empty()
    } else {
        h.empty_option()
    }
}
#[inline]
unsafe fn include_link_ptr(h: &SyntaxHost) -> *mut i32 {
    if h.include_link().is_null() {
        reovim_highlight_group_host.include_link().cast_mut()
    } else {
        h.include_link()
    }
}
#[inline]
unsafe fn include_default_ptr(h: &SyntaxHost) -> *mut i32 {
    if h.include_default().is_null() {
        reovim_highlight_group_host.include_default().cast_mut()
    } else {
        h.include_default()
    }
}
#[inline]
unsafe fn include_none_ptr(h: &SyntaxHost) -> *mut i32 {
    if h.include_none().is_null() {
        reovim_highlight_group_host.include_none().cast_mut()
    } else {
        h.include_none()
    }
}
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    // SAFETY: `field` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { p.cast::<u8>().add(offset).cast() }
}
unsafe fn load<T: Copy>(p: *mut c_void, offset: usize) -> T {
    // SAFETY: `load` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { *field(p, offset) }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SpSyn {
    inc_tag: i32,
    id: i16,
    cont_in_list: *mut i16,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SynTime {
    total: u64,
    slowest: u64,
    count: i32,
    matched: i32,
}
#[repr(C)]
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
    cont_list: *mut i16,
    next_list: *mut i16,
    syn: SpSyn,
    pattern: *mut u8,
    prog: *mut c_void,
    time: SynTime,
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
#[repr(C)]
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
    cont_list: *mut i16,
    next_list: *mut i16,
    extmatch: *mut ExtMatch,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct BufState {
    idx: i32,
    flags: i32,
    seqnr: i32,
    cchar: i32,
    extmatch: *mut ExtMatch,
}
#[repr(C)]
union StateStorage {
    fixed: [BufState; 7],
    array: ManuallyDrop<GArray>,
}
#[repr(C)]
pub struct SynState {
    next: *mut SynState,
    lnum: i32,
    storage: StateStorage,
    next_flags: i32,
    len: i32,
    next_list: *mut i16,
    tick: u64,
    change_lnum: i32,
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
unsafe fn item(h: &SyntaxHost, i: i32) -> *mut StateItem {
    // SAFETY: `item` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        ((*h.runtime_state()).current_state)
            .data
            .cast::<StateItem>()
            .add(i as usize)
    }
}
unsafe fn pattern(h: &SyntaxHost, i: i32) -> *mut SynPattern {
    // SAFETY: `pattern` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        (*(*h.runtime_state()).syn_block)
            .patterns
            .data
            .cast::<SynPattern>()
            .add(i as usize)
    }
}
unsafe fn saved(p: *mut SynState) -> *mut BufState {
    // SAFETY: `saved` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if (*p).len > 7 {
            (*ptr::addr_of_mut!((*p).storage.array).cast::<GArray>())
                .data
                .cast()
        } else {
            ptr::addr_of_mut!((*p).storage.fixed).cast()
        }
    }
}
fn syn_set_timeout(h: &SyntaxHost, tm: *mut u64) {
    h.set_syn_tm(tm);
}
export!(safe_entry "syn_set_timeout", entry_syn_set_timeout, reovim_syn_set_timeout, syn_set_timeout,(tm:*mut u64)->());
unsafe fn clear_syn_state(h: &SyntaxHost, p: *mut SynState) {
    // SAFETY: `clear_syn_state` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let data = saved(p);
        let count = if (*p).len > 7 {
            (*ptr::addr_of_mut!((*p).storage.array).cast::<GArray>()).len
        } else {
            (*p).len
        };
        for i in 0..count {
            crate::regex::reovim_unref_extmatch((*data.add(i as usize)).extmatch, h.regex());
        }
        if (*p).len > 7 {
            garray::clear(h.array(), ptr::addr_of_mut!((*p).storage.array).cast());
        }
    }
}
export!(reovim_clear_syn_state,clear_syn_state,(p:*mut SynState)->());
unsafe fn clear_current_state(h: &SyntaxHost) {
    // SAFETY: `clear_current_state` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        for i in 0..((*h.runtime_state()).current_state).len {
            crate::regex::reovim_unref_extmatch((*item(h, i)).extmatch, h.regex());
        }
        garray::clear(
            h.array(),
            ptr::addr_of_mut!((*h.runtime_state()).current_state),
        );
    }
}
export!(reovim_clear_current_state,clear_current_state,()->());
unsafe fn invalidate_current_state(h: &SyntaxHost) {
    // SAFETY: `invalidate_current_state` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        clear_current_state(h);
        ((*h.runtime_state()).current_state).itemsize = 0;
        (*h.runtime_state()).current_next_list = ptr::null_mut();
        (*h.runtime_state()).keepend_level = -1;
    }
}
export!(reovim_invalidate_current_state,invalidate_current_state,()->());
unsafe fn validate_current_state(h: &SyntaxHost) {
    // SAFETY: `validate_current_state` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        ((*h.runtime_state()).current_state).itemsize = mem::size_of::<StateItem>() as i32;
        garray::reovim_ga_set_growsize(
            h.array(),
            ptr::addr_of_mut!((*h.runtime_state()).current_state),
            3,
        );
    }
}
export!(reovim_validate_current_state,validate_current_state,()->());
unsafe fn save_chartab(h: &SyntaxHost, table: *mut u8) {
    // SAFETY: `save_chartab` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if load::<*mut u8>(((*h.runtime_state()).syn_block).cast(), h.block_isk())
            == empty_option(h)
        {
            return;
        }
        ptr::copy(
            field::<u8>((*h.runtime_state()).syn_buf, h.buf_chartab()),
            table,
            32,
        );
        let block = load::<*mut SynBlock>((*h.runtime_state()).syn_win, h.win_s());
        ptr::copy(
            field::<u8>(block.cast(), h.block_chartab()),
            field::<u8>((*h.runtime_state()).syn_buf, h.buf_chartab()),
            32,
        );
    }
}
unsafe fn restore_chartab(h: &SyntaxHost, table: *mut u8) {
    // SAFETY: `restore_chartab` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let block = load::<*mut SynBlock>((*h.runtime_state()).syn_win, h.win_s());
        if load::<*mut u8>(block.cast(), h.block_isk()) != empty_option(h) {
            ptr::copy(
                table,
                field::<u8>((*h.runtime_state()).syn_buf, h.buf_chartab()),
                32,
            );
        }
    }
}
export!(reovim_save_chartab,save_chartab,(table:*mut u8)->());
export!(reovim_restore_chartab,restore_chartab,(table:*mut u8)->());
unsafe fn syn_stack_free_block(h: &SyntaxHost, block: *mut SynBlock) {
    // SAFETY: `syn_stack_free_block` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if (*block).state_array.is_null() {
            return;
        }
        let mut p = (*block).first;
        while !p.is_null() {
            clear_syn_state(h, p);
            p = (*p).next;
        }
        crate::allocation::xfree((*block).state_array.cast());
        (*block).state_array = ptr::null_mut();
        (*block).first = ptr::null_mut();
        (*block).state_len = 0;
    }
}
export!(reovim_syn_stack_free_block,syn_stack_free_block,(block:*mut SynBlock)->());
unsafe fn syn_stack_free_all(h: &SyntaxHost, block: *mut SynBlock) {
    // SAFETY: `syn_stack_free_all` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        syn_stack_free_block(h, block);
        let mut window = *h.first_win();
        while !window.is_null() {
            if load::<*mut SynBlock>(window, h.win_s()) == block && h.fold_syntax(window) {
                h.fold_update(window);
            }
            window = load(window, h.win_next());
        }
    }
}
export!(entry "syn_stack_free_all", entry_syn_stack_free_all, reovim_syn_stack_free_all, syn_stack_free_all,(block:*mut SynBlock)->());
unsafe fn syn_stack_free_entry(h: &SyntaxHost, block: *mut SynBlock, p: *mut SynState) {
    // SAFETY: `syn_stack_free_entry` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        clear_syn_state(h, p);
        (*p).next = (*block).firstfree;
        (*block).firstfree = p;
        (*block).free_count += 1;
    }
}
export!(reovim_syn_stack_free_entry,syn_stack_free_entry,(block:*mut SynBlock,p:*mut SynState)->());
unsafe fn syn_stack_find_entry(h: &SyntaxHost, lnum: i32) -> *mut SynState {
    // SAFETY: `syn_stack_find_entry` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut previous = ptr::null_mut();
        let mut p = (*(*h.runtime_state()).syn_block).first;
        while !p.is_null() {
            if (*p).lnum == lnum {
                return p;
            }
            if (*p).lnum > lnum {
                break;
            }
            previous = p;
            p = (*p).next;
        }
        previous
    }
}
export!(reovim_syn_stack_find_entry,syn_stack_find_entry,(lnum:i32)->*mut SynState);
unsafe fn syn_stack_apply_changes_block(h: &SyntaxHost, block: *mut SynBlock, buffer: *mut c_void) {
    // SAFETY: `syn_stack_apply_changes_block` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut previous: *mut SynState = ptr::null_mut();
        let mut p = (*block).first;
        while !p.is_null() {
            if (*p).lnum + (*block).sync_linebreaks > load::<i32>(buffer, h.buf_mod_top()) {
                let n = (*p).lnum + load::<i32>(buffer, h.buf_mod_xlines());
                if n <= load::<i32>(buffer, h.buf_mod_bot()) {
                    let next = (*p).next;
                    if previous.is_null() {
                        (*block).first = next;
                    } else {
                        (*previous).next = next;
                    }
                    syn_stack_free_entry(h, block, p);
                    p = next;
                    continue;
                }
                if (*p).change_lnum != 0 && (*p).change_lnum > load::<i32>(buffer, h.buf_mod_top())
                {
                    if (*p).change_lnum + load::<i32>(buffer, h.buf_mod_xlines())
                        > load::<i32>(buffer, h.buf_mod_top())
                    {
                        (*p).change_lnum += load::<i32>(buffer, h.buf_mod_xlines());
                    } else {
                        (*p).change_lnum = load(buffer, h.buf_mod_top());
                    }
                }
                if (*p).change_lnum == 0 || (*p).change_lnum < load::<i32>(buffer, h.buf_mod_bot())
                {
                    (*p).change_lnum = load(buffer, h.buf_mod_bot());
                }
                (*p).lnum = n;
            }
            previous = p;
            p = (*p).next;
        }
    }
}
export!(reovim_syn_stack_apply_changes_block,syn_stack_apply_changes_block,(block:*mut SynBlock,buffer:*mut c_void)->());
unsafe fn syn_stack_apply_changes(h: &SyntaxHost, buffer: *mut c_void) {
    // SAFETY: `syn_stack_apply_changes` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let block = field::<SynBlock>(buffer, h.buf_s());
        syn_stack_apply_changes_block(h, block, buffer);
        let mut window = *h.first_win();
        while !window.is_null() {
            if load::<*mut c_void>(window, h.win_buffer()) == buffer
                && load::<*mut SynBlock>(window, h.win_s()) != block
            {
                syn_stack_apply_changes_block(h, load(window, h.win_s()), buffer);
            }
            window = load(window, h.win_next());
        }
    }
}
export!(entry "syn_stack_apply_changes", entry_syn_stack_apply_changes, reovim_syn_stack_apply_changes, syn_stack_apply_changes,(buffer:*mut c_void)->());
unsafe fn syn_stack_cleanup(h: &SyntaxHost) -> bool {
    // SAFETY: `syn_stack_cleanup` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if (*(*h.runtime_state()).syn_block).first.is_null() {
            return false;
        }
        let distance = if (*(*h.runtime_state()).syn_block).state_len <= *h.rows() {
            999999
        } else {
            load::<i32>((*h.runtime_state()).syn_buf, h.buf_lines())
                / ((*(*h.runtime_state()).syn_block).state_len - *h.rows())
                + 1
        };
        let mut tick = (*(*h.runtime_state()).syn_block).last_tick;
        let mut above = false;
        let mut previous = (*(*h.runtime_state()).syn_block).first;
        let mut p = (*previous).next;
        while !p.is_null() {
            if (*previous).lnum + distance > (*p).lnum {
                if (*p).tick > (*(*h.runtime_state()).syn_block).last_tick {
                    if !above || (*p).tick < tick {
                        tick = (*p).tick;
                    }
                    above = true;
                } else if !above && (*p).tick < tick {
                    tick = (*p).tick;
                }
            }
            previous = p;
            p = (*p).next;
        }
        let mut removed = false;
        previous = (*(*h.runtime_state()).syn_block).first;
        p = (*previous).next;
        while !p.is_null() {
            if (*p).tick == tick && (*previous).lnum + distance > (*p).lnum {
                (*previous).next = (*p).next;
                syn_stack_free_entry(h, (*h.runtime_state()).syn_block, p);
                p = previous;
                removed = true;
            }
            previous = p;
            p = (*p).next;
        }
        removed
    }
}
export!(reovim_syn_stack_cleanup,syn_stack_cleanup,()->bool);
unsafe fn syn_stack_alloc(h: &SyntaxHost) {
    // SAFETY: `syn_stack_alloc` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut len = (load::<i32>((*h.runtime_state()).syn_buf, h.buf_lines()) / 16
            + *h.rows() * 2)
            .clamp(150, 1000);
        if (*(*h.runtime_state()).syn_block).state_len <= len * 2
            && (*(*h.runtime_state()).syn_block).state_len >= len
        {
            return;
        }
        len = load::<i32>((*h.runtime_state()).syn_buf, h.buf_lines());
        len = ((len + len / 2) / 16 + *h.rows() * 2).clamp(150, 1000);
        if !(*(*h.runtime_state()).syn_block).state_array.is_null() {
            while (*(*h.runtime_state()).syn_block).state_len
                - (*(*h.runtime_state()).syn_block).free_count
                + 2
                > len
                && syn_stack_cleanup(h)
            {}
            len = len.max(
                (*(*h.runtime_state()).syn_block).state_len
                    - (*(*h.runtime_state()).syn_block).free_count
                    + 2,
            );
        }
        let array =
            crate::allocation::xcalloc(len as usize, mem::size_of::<SynState>()).cast::<SynState>();
        let mut count = 0usize;
        let mut source = (*(*h.runtime_state()).syn_block).first;
        if !(*(*h.runtime_state()).syn_block).state_array.is_null() {
            while !source.is_null() {
                let to = array.add(count);
                ptr::copy_nonoverlapping(source, to, 1);
                (*to).next = array.add(count + 1);
                count += 1;
                source = (*source).next;
            }
        }
        if count > 0 {
            (*array.add(count - 1)).next = ptr::null_mut();
            (*(*h.runtime_state()).syn_block).first = array;
            (*(*h.runtime_state()).syn_block).free_count = len - count as i32;
        } else {
            (*(*h.runtime_state()).syn_block).first = ptr::null_mut();
            (*(*h.runtime_state()).syn_block).free_count = len;
        }
        (*(*h.runtime_state()).syn_block).firstfree = array.add(count);
        for i in count..len as usize {
            (*array.add(i)).next = array.add(i + 1);
        }
        (*array.add(len as usize - 1)).next = ptr::null_mut();
        crate::allocation::xfree((*(*h.runtime_state()).syn_block).state_array.cast());
        (*(*h.runtime_state()).syn_block).state_array = array;
        (*(*h.runtime_state()).syn_block).state_len = len;
    }
}
export!(reovim_syn_stack_alloc,syn_stack_alloc,()->());
unsafe fn store_current_state(h: &SyntaxHost) -> *mut SynState {
    // SAFETY: `store_current_state` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut state = syn_stack_find_entry(h, (*h.runtime_state()).current_lnum);
        let mut i = ((*h.runtime_state()).current_state).len - 1;
        while i >= 0 {
            let si = item(h, i);
            if (*si).highlight_start.line >= (*h.runtime_state()).current_lnum
                || (*si).match_end.line >= (*h.runtime_state()).current_lnum
                || (*si).highlight_end.line >= (*h.runtime_state()).current_lnum
                || ((*si).end_idx != 0
                    && (*si).end_of_end.line >= (*h.runtime_state()).current_lnum)
            {
                break;
            }
            i -= 1;
        }
        if i >= 0 {
            if !state.is_null() {
                if (*(*h.runtime_state()).syn_block).first == state {
                    (*(*h.runtime_state()).syn_block).first = (*state).next;
                } else {
                    let mut previous = (*(*h.runtime_state()).syn_block).first;
                    while !previous.is_null() && (*previous).next != state {
                        previous = (*previous).next;
                    }
                    if !previous.is_null() {
                        (*previous).next = (*state).next;
                    }
                }
                syn_stack_free_entry(h, (*h.runtime_state()).syn_block, state);
                state = ptr::null_mut();
            }
        } else if state.is_null() || (*state).lnum != (*h.runtime_state()).current_lnum {
            if (*(*h.runtime_state()).syn_block).free_count == 0 {
                syn_stack_cleanup(h);
                state = syn_stack_find_entry(h, (*h.runtime_state()).current_lnum);
            }
            if (*(*h.runtime_state()).syn_block).free_count == 0 {
                state = ptr::null_mut();
            } else {
                let entry = (*(*h.runtime_state()).syn_block).firstfree;
                (*(*h.runtime_state()).syn_block).firstfree = (*entry).next;
                (*(*h.runtime_state()).syn_block).free_count -= 1;
                if state.is_null() {
                    (*entry).next = (*(*h.runtime_state()).syn_block).first;
                    (*(*h.runtime_state()).syn_block).first = entry;
                } else {
                    (*entry).next = (*state).next;
                    (*state).next = entry;
                }
                state = entry;
                (*state).len = 0;
                (*state).lnum = (*h.runtime_state()).current_lnum;
            }
        }
        if !state.is_null() {
            clear_syn_state(h, state);
            (*state).len = ((*h.runtime_state()).current_state).len;
            if ((*h.runtime_state()).current_state).len > 7 {
                let array = ptr::addr_of_mut!((*state).storage.array).cast::<GArray>();
                garray::reovim_ga_init(h.array(), array, mem::size_of::<BufState>() as i32, 1);
                garray::grow(h.array(), array, ((*h.runtime_state()).current_state).len);
                (*array).len = ((*h.runtime_state()).current_state).len;
            }
            let data = saved(state);
            for i in 0..(*state).len {
                let si = item(h, i);
                let output = data.add(i as usize);
                (*output).idx = (*si).idx;
                (*output).flags = (*si).flags;
                (*output).seqnr = (*si).seqnr;
                (*output).cchar = (*si).cchar;
                (*output).extmatch = crate::regex::reovim_ref_extmatch((*si).extmatch, h.regex());
            }
            (*state).next_flags = (*h.runtime_state()).current_next_flags;
            (*state).next_list = (*h.runtime_state()).current_next_list;
            (*state).tick = *h.display_tick();
            (*state).change_lnum = 0;
        }
        (*h.runtime_state()).current_state_stored = true;
        state
    }
}
export!(reovim_store_current_state,store_current_state,()->*mut SynState);
unsafe fn load_current_state(h: &SyntaxHost, from: *mut SynState) {
    // SAFETY: `load_current_state` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        clear_current_state(h);
        validate_current_state(h);
        (*h.runtime_state()).keepend_level = -1;
        if (*from).len != 0 {
            garray::grow(
                h.array(),
                ptr::addr_of_mut!((*h.runtime_state()).current_state),
                (*from).len,
            );
            let data = saved(from);
            for i in 0..(*from).len {
                let si = item(h, i);
                let source = data.add(i as usize);
                (*si).idx = (*source).idx;
                (*si).flags = (*source).flags;
                (*si).seqnr = (*source).seqnr;
                (*si).cchar = (*source).cchar;
                (*si).extmatch = crate::regex::reovim_ref_extmatch((*source).extmatch, h.regex());
                if (*h.runtime_state()).keepend_level < 0 && (*si).flags & HL_KEEPEND != 0 {
                    (*h.runtime_state()).keepend_level = i;
                }
                (*si).ends = 0;
                (*si).match_lnum = 0;
                (*si).next_list = if (*si).idx >= 0 {
                    (*pattern(h, (*si).idx)).next_list
                } else {
                    ptr::null_mut()
                };
                update_si_attr(h, i);
            }
            ((*h.runtime_state()).current_state).len = (*from).len;
        }
        (*h.runtime_state()).current_next_list = (*from).next_list;
        (*h.runtime_state()).current_next_flags = (*from).next_flags;
        (*h.runtime_state()).current_lnum = (*from).lnum;
    }
}
export!(reovim_load_current_state,load_current_state,(from:*mut SynState)->());
unsafe fn syn_stack_equal(h: &SyntaxHost, state: *mut SynState) -> bool {
    // SAFETY: `syn_stack_equal` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if (*state).len != ((*h.runtime_state()).current_state).len
            || (*state).next_list != (*h.runtime_state()).current_next_list
        {
            return false;
        }
        let data = saved(state);
        let mut i = ((*h.runtime_state()).current_state).len;
        while i > 0 {
            i -= 1;
            let si = item(h, i);
            let source = data.add(i as usize);
            if (*source).idx != (*si).idx {
                return false;
            }
            if (*source).extmatch == (*si).extmatch {
                continue;
            }
            let left = (*source).extmatch;
            let right = (*si).extmatch;
            if left.is_null() || right.is_null() {
                return false;
            }
            for j in 0..10 {
                let a = (*left).matches[j];
                let b = (*right).matches[j];
                if a != b
                    && (a.is_null()
                        || b.is_null()
                        || h.strcmp_ic((*pattern(h, (*si).idx)).ic != 0, a, b) != 0)
                {
                    return false;
                }
            }
        }
        true
    }
}
export!(reovim_syn_stack_equal,syn_stack_equal,(state:*mut SynState)->bool);
unsafe fn syntax_end_parsing(h: &SyntaxHost, window: *mut c_void, lnum: i32) {
    // SAFETY: `syntax_end_parsing` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if (*h.runtime_state()).syn_block != load::<*mut SynBlock>(window, h.win_s()) {
            return;
        }
        let mut state = syn_stack_find_entry(h, lnum);
        if !state.is_null() && (*state).lnum < lnum {
            state = (*state).next;
        }
        if !state.is_null() && (*state).change_lnum != 0 {
            (*state).change_lnum = lnum;
        }
    }
}
export!(entry "syntax_end_parsing", entry_syntax_end_parsing, reovim_syntax_end_parsing, syntax_end_parsing,(window:*mut c_void,lnum:i32)->());
unsafe fn syntax_check_changed(h: &SyntaxHost, lnum: i32) -> bool {
    // SAFETY: `syntax_check_changed` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut changed = true;
        if ((*h.runtime_state()).current_state).itemsize != 0
            && lnum == (*h.runtime_state()).current_lnum + 1
        {
            let state = syn_stack_find_entry(h, lnum);
            if !state.is_null() && (*state).lnum == lnum {
                syn_finish_line(h, false);
                if syn_stack_equal(h, state) {
                    changed = false;
                }
                (*h.runtime_state()).current_lnum += 1;
                store_current_state(h);
            }
        }
        changed
    }
}
export!(entry "syntax_check_changed", entry_syntax_check_changed, reovim_syntax_check_changed, syntax_check_changed,(lnum:i32)->bool);
unsafe fn update_si_attr(h: &SyntaxHost, index: i32) {
    // SAFETY: `update_si_attr` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let si = item(h, index);
        if (*si).idx < 0 {
            return;
        }
        let pat = pattern(h, (*si).idx);
        (*si).id = if (*si).flags & HL_MATCH != 0 {
            i32::from((*pat).match_id)
        } else {
            i32::from((*pat).syn.id)
        };
        (*si).attr = reovim_syntax_id_attr((*si).id);
        (*si).trans_id = (*si).id;
        (*si).cont_list = if (*si).flags & HL_MATCH != 0 {
            ptr::null_mut()
        } else {
            (*pat).cont_list
        };
        if (*pat).flags & HL_TRANSP != 0 && (*si).flags & HL_MATCH == 0 {
            if index == 0 {
                (*si).attr = 0;
                (*si).trans_id = 0;
                if (*si).cont_list.is_null() {
                    (*si).cont_list = usize::MAX as *mut i16;
                }
            } else {
                let outer = item(h, index - 1);
                (*si).attr = (*outer).attr;
                (*si).trans_id = (*outer).trans_id;
                if (*si).cont_list.is_null() {
                    (*si).flags |= HL_TRANS_CONT;
                    (*si).cont_list = (*outer).cont_list;
                }
            }
        }
    }
}
export!(reovim_update_si_attr,update_si_attr,(index:i32)->());
unsafe fn limit_pos(_h: &SyntaxHost, pos: *mut Pos, limit: *mut Pos) {
    // SAFETY: `limit_pos` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if (*pos).line > (*limit).line {
            *pos = *limit;
        } else if (*pos).line == (*limit).line && (*pos).col > (*limit).col {
            (*pos).col = (*limit).col;
        }
    }
}
export!(reovim_limit_pos,limit_pos,(pos:*mut Pos,limit:*mut Pos)->());
unsafe fn limit_pos_zero(h: &SyntaxHost, pos: *mut Pos, limit: *mut Pos) {
    // SAFETY: `limit_pos_zero` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if (*pos).line == 0 {
            *pos = *limit;
        } else {
            limit_pos(h, pos, limit);
        }
    }
}
export!(reovim_limit_pos_zero,limit_pos_zero,(pos:*mut Pos,limit:*mut Pos)->());
unsafe fn check_keepend(h: &SyntaxHost) {
    // SAFETY: `check_keepend` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if (*h.runtime_state()).keepend_level < 0 {
            return;
        }
        let mut i = ((*h.runtime_state()).current_state).len - 1;
        while i > (*h.runtime_state()).keepend_level {
            if (*item(h, i)).flags & HL_EXTEND != 0 {
                break;
            }
            i -= 1;
        }
        let mut max = Pos { line: 0, col: 0 };
        let mut highlight = Pos { line: 0, col: 0 };
        while i < ((*h.runtime_state()).current_state).len {
            let si = item(h, i);
            if max.line != 0 {
                limit_pos_zero(h, ptr::addr_of_mut!((*si).match_end), &mut max);
                limit_pos_zero(h, ptr::addr_of_mut!((*si).highlight_end), &mut highlight);
                limit_pos_zero(h, ptr::addr_of_mut!((*si).end_of_end), &mut max);
                (*si).ends = 1;
            }
            if (*si).ends != 0 && (*si).flags & HL_KEEPEND != 0 {
                if max.line == 0
                    || (max.line, max.col) > ((*si).match_end.line, (*si).match_end.col)
                {
                    max = (*si).match_end;
                }
                if highlight.line == 0
                    || (highlight.line, highlight.col)
                        > ((*si).highlight_end.line, (*si).highlight_end.col)
                {
                    highlight = (*si).highlight_end;
                }
            }
            i += 1;
        }
    }
}
export!(reovim_check_keepend,check_keepend,()->());
unsafe fn update_si_end(h: &SyntaxHost, si: *mut StateItem, startcol: i32, force: bool) {
    // SAFETY: `update_si_end` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if (*si).idx < 0 || (!force && (*si).match_end.line >= (*h.runtime_state()).current_lnum) {
            return;
        }
        let mut highlight = mem::MaybeUninit::<Pos>::uninit();
        let mut end_end = mem::MaybeUninit::<Pos>::uninit();
        let mut end_index = 0;
        let mut start = Pos {
            line: (*h.runtime_state()).current_lnum,
            col: startcol,
        };
        let mut end = Pos { line: 0, col: 0 };
        find_endpos(
            h,
            (*si).idx,
            &mut start,
            &mut end,
            highlight.as_mut_ptr(),
            ptr::addr_of_mut!((*si).flags),
            end_end.as_mut_ptr(),
            &mut end_index,
            (*si).extmatch,
        );
        if end.line == 0 {
            if (*pattern(h, (*si).idx)).flags & HL_ONELINE != 0 {
                (*si).ends = 1;
                (*si).match_end.line = (*h.runtime_state()).current_lnum;
                (*si).match_end.col = h.line_len(
                    (*h.runtime_state()).syn_buf,
                    (*h.runtime_state()).current_lnum,
                );
            } else {
                (*si).ends = 0;
                (*si).match_end.line = 0;
            }
            (*si).highlight_end = (*si).match_end;
        } else {
            (*si).match_end = end;
            (*si).highlight_end = highlight.assume_init();
            (*si).end_of_end = end_end.assume_init();
            (*si).ends = 1;
            (*si).end_idx = end_index;
        }
    }
}
export!(reovim_update_si_end,update_si_end,(si:*mut StateItem,startcol:i32,force:bool)->());
unsafe fn push_current_state(h: &SyntaxHost, index: i32) {
    // SAFETY: `push_current_state` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        garray::grow(
            h.array(),
            ptr::addr_of_mut!((*h.runtime_state()).current_state),
            1,
        );
        let si = item(h, ((*h.runtime_state()).current_state).len);
        ((*h.runtime_state()).current_state).len += 1;
        ptr::write_bytes(si, 0, 1);
        (*si).idx = index;
    }
}
export!(reovim_push_current_state,push_current_state,(index:i32)->());
unsafe fn pop_current_state(h: &SyntaxHost) {
    // SAFETY: `pop_current_state` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if ((*h.runtime_state()).current_state).len != 0 {
            crate::regex::reovim_unref_extmatch(
                (*item(h, ((*h.runtime_state()).current_state).len - 1)).extmatch,
                h.regex(),
            );
            ((*h.runtime_state()).current_state).len -= 1;
        }
        (*h.runtime_state()).next_match_idx = -1;
        if (*h.runtime_state()).keepend_level >= ((*h.runtime_state()).current_state).len {
            (*h.runtime_state()).keepend_level = -1;
        }
    }
}
export!(reovim_pop_current_state,pop_current_state,()->());
unsafe fn syn_update_ends(h: &SyntaxHost, start_of_line: bool) {
    // SAFETY: `syn_update_ends` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if start_of_line {
            for i in 0..((*h.runtime_state()).current_state).len {
                let si = item(h, i);
                if (*si).idx >= 0
                    && (*pattern(h, (*si).idx)).kind == 1
                    && (*si).match_end.line < (*h.runtime_state()).current_lnum
                {
                    (*si).flags |= HL_MATCHCONT;
                    (*si).match_end = Pos { line: 0, col: 0 };
                    (*si).highlight_end = (*si).match_end;
                    (*si).ends = 1;
                }
            }
        }
        let mut i = ((*h.runtime_state()).current_state).len - 1;
        if (*h.runtime_state()).keepend_level >= 0 {
            while i > (*h.runtime_state()).keepend_level {
                if (*item(h, i)).flags & HL_EXTEND != 0 {
                    break;
                }
                i -= 1;
            }
        }
        let mut seen_keepend = false;
        while i < ((*h.runtime_state()).current_state).len {
            let si = item(h, i);
            if (*si).flags & HL_KEEPEND != 0
                || (seen_keepend && !start_of_line)
                || (i == ((*h.runtime_state()).current_state).len - 1 && start_of_line)
            {
                (*si).highlight_start = Pos {
                    line: (*h.runtime_state()).current_lnum,
                    col: 0,
                };
                if (*si).flags & HL_MATCHCONT == 0 {
                    update_si_end(h, si, (*h.runtime_state()).current_col, !start_of_line);
                }
                if !start_of_line && (*si).flags & HL_KEEPEND != 0 {
                    seen_keepend = true;
                }
            }
            i += 1;
        }
        check_keepend(h);
    }
}
export!(reovim_syn_update_ends,syn_update_ends,(start_of_line:bool)->());
unsafe fn syn_start_line(h: &SyntaxHost) {
    // SAFETY: `syn_start_line` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        (*h.runtime_state()).current_finished = false;
        (*h.runtime_state()).current_col = 0;
        if ((*h.runtime_state()).current_state).len != 0 {
            syn_update_ends(h, true);
            check_state_ends(h);
        }
        (*h.runtime_state()).next_match_idx = -1;
        (*h.runtime_state()).current_line_id =
            ((*h.runtime_state()).current_line_id).wrapping_add(1);
        (*h.runtime_state()).next_seqnr = 1;
    }
}
export!(reovim_syn_start_line,syn_start_line,()->());
unsafe fn syn_getcurline(h: &SyntaxHost) -> *mut u8 {
    // SAFETY: `syn_getcurline` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        h.line(
            (*h.runtime_state()).syn_buf,
            (*h.runtime_state()).current_lnum,
        )
    }
}
export!(reovim_syn_getcurline,syn_getcurline,()->*mut u8);
unsafe fn syn_getcurline_len(h: &SyntaxHost) -> i32 {
    // SAFETY: `syn_getcurline_len` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        h.line_len(
            (*h.runtime_state()).syn_buf,
            (*h.runtime_state()).current_lnum,
        )
    }
}
export!(reovim_syn_getcurline_len,syn_getcurline_len,()->i32);
unsafe fn syn_finish_line(h: &SyntaxHost, syncing: bool) -> bool {
    // SAFETY: `syn_finish_line` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        while !(*h.runtime_state()).current_finished {
            syn_current_attr(h, syncing, false, ptr::null_mut(), false);
            if syncing && ((*h.runtime_state()).current_state).len != 0 {
                let si = item(h, ((*h.runtime_state()).current_state).len - 1);
                if (*si).idx >= 0 && (*pattern(h, (*si).idx)).flags & HL_SYNC != 0 {
                    return true;
                }
                let old = (*h.runtime_state()).current_col;
                if *syn_getcurline(h).add((*h.runtime_state()).current_col as usize) != 0 {
                    (*h.runtime_state()).current_col += 1;
                }
                check_state_ends(h);
                (*h.runtime_state()).current_col = old;
            }
            (*h.runtime_state()).current_col += 1;
        }
        false
    }
}
export!(reovim_syn_finish_line,syn_finish_line,(syncing:bool)->bool);
unsafe fn get_syntax_attr(
    h: &SyntaxHost,
    column: i32,
    can_spell: *mut bool,
    keep_state: bool,
) -> i32 {
    // SAFETY: `get_syntax_attr` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut attr = 0;
        if !can_spell.is_null() {
            *can_spell = if (*(*h.runtime_state()).syn_block).spell == 0 {
                (*(*h.runtime_state()).syn_block).spell_cluster == 0
            } else {
                (*(*h.runtime_state()).syn_block).spell == 1
            };
        }
        if (*(*h.runtime_state()).syn_block).state_array.is_null() {
            return 0;
        }
        let maximum = load::<i64>((*h.runtime_state()).syn_buf, h.buf_smc());
        if maximum > 0 && column >= maximum as i32 {
            clear_current_state(h);
            (*h.runtime_state()).current_id = 0;
            (*h.runtime_state()).current_trans_id = 0;
            (*h.runtime_state()).current_flags = 0;
            (*h.runtime_state()).current_seqnr = 0;
            return 0;
        }
        if ((*h.runtime_state()).current_state).itemsize == 0 {
            validate_current_state(h);
        }
        while (*h.runtime_state()).current_col <= column {
            attr = syn_current_attr(
                h,
                false,
                true,
                can_spell,
                (*h.runtime_state()).current_col == column && keep_state,
            );
            (*h.runtime_state()).current_col += 1;
        }
        attr
    }
}
export!(entry_keep "get_syntax_attr", entry_get_syntax_attr, reovim_get_syntax_attr, get_syntax_attr,(column:i32,can_spell:*mut bool,keep_state:bool)->i32);
unsafe fn did_match_already(h: &SyntaxHost, index: i32, array: *mut GArray) -> bool {
    // SAFETY: `did_match_already` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        for i in (0..((*h.runtime_state()).current_state).len).rev() {
            let si = item(h, i);
            if (*si).start_col == (*h.runtime_state()).current_col
                && (*si).match_lnum == (*h.runtime_state()).current_lnum
                && (*si).idx == index
            {
                return true;
            }
        }
        for i in (0..(*array).len).rev() {
            if *(*array).data.cast::<i32>().add(i as usize) == index {
                return true;
            }
        }
        false
    }
}
export!(reovim_did_match_already,did_match_already,(index:i32,array:*mut GArray)->bool);
unsafe fn syn_get_id(
    h: &SyntaxHost,
    window: *mut c_void,
    line: i32,
    column: i32,
    trans: i32,
    spell: *mut bool,
    keep: i32,
) -> i32 {
    // SAFETY: `syn_get_id` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if window != (*h.runtime_state()).syn_win
            || load::<*mut c_void>(window, h.win_buffer()) != (*h.runtime_state()).syn_buf
            || line != (*h.runtime_state()).current_lnum
            || column < (*h.runtime_state()).current_col
        {
            syntax_start(h, window, line);
        } else if column > (*h.runtime_state()).current_col {
            (*h.runtime_state()).next_match_idx = -1;
        }
        get_syntax_attr(h, column, spell, keep != 0);
        if trans != 0 {
            (*h.runtime_state()).current_trans_id
        } else {
            (*h.runtime_state()).current_id
        }
    }
}
export!(entry "syn_get_id", entry_syn_get_id, reovim_syn_get_id, syn_get_id,(window:*mut c_void,line:i32,column:i32,trans:i32,spell:*mut bool,keep:i32)->i32);
unsafe fn get_syntax_info(h: &SyntaxHost, sequence: *mut i32) -> i32 {
    // SAFETY: `get_syntax_info` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        *sequence = (*h.runtime_state()).current_seqnr;
        (*h.runtime_state()).current_flags
    }
}
export!(entry_keep "get_syntax_info", entry_get_syntax_info, reovim_get_syntax_info, get_syntax_info,(sequence:*mut i32)->i32);
unsafe fn syn_get_concealed_id(h: &SyntaxHost, window: *mut c_void, line: i32, column: i32) -> i32 {
    // SAFETY: `syn_get_concealed_id` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        syn_get_id(h, window, line, column, 0, ptr::null_mut(), 0);
        let mut sequence = 0;
        if get_syntax_info(h, &mut sequence) & HL_CONCEAL != 0 {
            sequence
        } else {
            0
        }
    }
}
export!(entry "syn_get_concealed_id", entry_syn_get_concealed_id, reovim_syn_get_concealed_id, syn_get_concealed_id,(window:*mut c_void,line:i32,column:i32)->i32);
unsafe fn syn_get_stack_item(h: &SyntaxHost, index: i32) -> i32 {
    // SAFETY: `syn_get_stack_item` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if index >= ((*h.runtime_state()).current_state).len {
            invalidate_current_state(h);
            (*h.runtime_state()).current_col = i32::MAX;
            return -1;
        }
        (*item(h, index)).id
    }
}
export!(entry "syn_get_stack_item", entry_syn_get_stack_item, reovim_syn_get_stack_item, syn_get_stack_item,(index:i32)->i32);
unsafe fn syn_cur_foldlevel(h: &SyntaxHost) -> i32 {
    // SAFETY: `syn_cur_foldlevel` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut level = 0;
        for i in 0..((*h.runtime_state()).current_state).len {
            if (*item(h, i)).flags & HL_FOLD != 0 {
                level += 1;
            }
        }
        level
    }
}
export!(reovim_syn_cur_foldlevel,syn_cur_foldlevel,()->i32);
unsafe fn syn_get_foldlevel(h: &SyntaxHost, window: *mut c_void, line: i32) -> i32 {
    // SAFETY: `syn_get_foldlevel` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let block = load::<*mut SynBlock>(window, h.win_s());
        let mut level = 0;
        if (*block).folditems != 0 && !(*block).error && !(*block).slow {
            syntax_start(h, window, line);
            level = syn_cur_foldlevel(h);
            if (*load::<*mut SynBlock>(window, h.win_s())).foldlevel == 1 {
                let mut low = level;
                while !(*h.runtime_state()).current_finished {
                    syn_current_attr(h, false, false, ptr::null_mut(), false);
                    let current = syn_cur_foldlevel(h);
                    if current < low {
                        low = current;
                    } else if current > low {
                        level = low;
                    }
                    (*h.runtime_state()).current_col += 1;
                }
            }
        }
        let maximum = load::<i64>(window, h.win_fdn());
        if i64::from(level) > maximum {
            level = (maximum as i32).max(0);
        }
        level
    }
}
export!(entry "syn_get_foldlevel", entry_syn_get_foldlevel, reovim_syn_get_foldlevel, syn_get_foldlevel,(window:*mut c_void,line:i32)->i32);
unsafe fn syntax_present(h: &SyntaxHost, window: *mut c_void) -> bool {
    // SAFETY: `syntax_present` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let block = load::<*mut SynBlock>(window, h.win_s());
        (*block).patterns.len != 0
            || (*block).clusters.len != 0
            || (*block).keywords.used > 0
            || (*block).keywords_ic.used > 0
    }
}
export!(entry "syntax_present", entry_syntax_present, reovim_syntax_present, syntax_present,(window:*mut c_void)->bool);
unsafe fn check_state_ends(h: &SyntaxHost) {
    // SAFETY: `check_state_ends` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut si = item(h, ((*h.runtime_state()).current_state).len - 1);
        loop {
            if (*si).ends == 0
                || ((*si).match_end.line, (*si).match_end.col)
                    > (
                        (*h.runtime_state()).current_lnum,
                        (*h.runtime_state()).current_col,
                    )
            {
                break;
            }
            if (*si).end_idx != 0
                && ((*si).end_of_end.line, (*si).end_of_end.col)
                    > (
                        (*h.runtime_state()).current_lnum,
                        (*h.runtime_state()).current_col,
                    )
            {
                (*si).idx = (*si).end_idx;
                (*si).end_idx = 0;
                (*si).match_end = (*si).end_of_end;
                (*si).highlight_end = (*si).end_of_end;
                (*si).flags |= HL_MATCH;
                (*si).seqnr = (*h.runtime_state()).next_seqnr;
                (*h.runtime_state()).next_seqnr += 1;
                if (*si).flags & 0x40000 != 0 {
                    (*si).flags |= HL_CONCEAL;
                }
                update_si_attr(h, ((*h.runtime_state()).current_state).len - 1);
                (*h.runtime_state()).current_next_list = ptr::null_mut();
                (*h.runtime_state()).next_match_idx = 0;
                (*h.runtime_state()).next_match_col = i32::MAX;
                break;
            }
            (*h.runtime_state()).current_next_list = (*si).next_list;
            (*h.runtime_state()).current_next_flags = (*si).flags;
            if (*h.runtime_state()).current_next_flags & (0x80 | 0x200) == 0
                && *syn_getcurline(h).add((*h.runtime_state()).current_col as usize) == 0
            {
                (*h.runtime_state()).current_next_list = ptr::null_mut();
            }
            let extend = (*si).flags & HL_EXTEND != 0;
            pop_current_state(h);
            if ((*h.runtime_state()).current_state).len == 0 {
                break;
            }
            if extend && (*h.runtime_state()).keepend_level >= 0 {
                syn_update_ends(h, false);
                if ((*h.runtime_state()).current_state).len == 0 {
                    break;
                }
            }
            si = item(h, ((*h.runtime_state()).current_state).len - 1);
            if (*si).idx >= 0
                && (*pattern(h, (*si).idx)).kind == 2
                && (*si).flags & (HL_MATCH | HL_KEEPEND) == 0
            {
                update_si_end(h, si, (*h.runtime_state()).current_col, true);
                check_keepend(h);
                if (*h.runtime_state()).current_next_flags & 0x08 != 0
                    && (*h.runtime_state()).keepend_level < 0
                    && *syn_getcurline(h).add((*h.runtime_state()).current_col as usize) == 0
                {
                    break;
                }
            }
        }
    }
}
export!(reovim_check_state_ends,check_state_ends,()->());
unsafe fn push_next_match(h: &SyntaxHost) -> *mut StateItem {
    // SAFETY: `push_next_match` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let pat = pattern(h, (*h.runtime_state()).next_match_idx);
        push_current_state(h, (*h.runtime_state()).next_match_idx);
        let mut si = item(h, ((*h.runtime_state()).current_state).len - 1);
        (*si).highlight_start = (*h.runtime_state()).next_match_h_startpos;
        (*si).start_col = (*h.runtime_state()).current_col;
        (*si).match_lnum = (*h.runtime_state()).current_lnum;
        (*si).flags = (*pat).flags;
        (*si).seqnr = (*h.runtime_state()).next_seqnr;
        (*h.runtime_state()).next_seqnr += 1;
        (*si).cchar = (*pat).cchar;
        if ((*h.runtime_state()).current_state).len > 1 {
            (*si).flags |=
                (*item(h, ((*h.runtime_state()).current_state).len - 2)).flags & HL_CONCEAL;
        }
        (*si).next_list = (*pat).next_list;
        (*si).extmatch =
            crate::regex::reovim_ref_extmatch((*h.runtime_state()).next_match_extmatch, h.regex());
        if (*pat).kind == 2 && (*pat).flags & HL_ONELINE == 0 {
            update_si_end(h, si, ((*h.runtime_state()).next_match_m_endpos).col, true);
            check_keepend(h);
        } else {
            (*si).match_end = (*h.runtime_state()).next_match_m_endpos;
            (*si).highlight_end = (*h.runtime_state()).next_match_h_endpos;
            (*si).ends = 1;
            (*si).flags |= (*h.runtime_state()).next_match_flags;
            (*si).end_of_end = (*h.runtime_state()).next_match_eoe_pos;
            (*si).end_idx = (*h.runtime_state()).next_match_end_idx;
        }
        if (*h.runtime_state()).keepend_level < 0 && (*si).flags & HL_KEEPEND != 0 {
            (*h.runtime_state()).keepend_level = ((*h.runtime_state()).current_state).len - 1;
        }
        check_keepend(h);
        update_si_attr(h, ((*h.runtime_state()).current_state).len - 1);
        let saved_flags = (*si).flags & (HL_CONCEAL | 0x40000);
        if (*pat).kind == 2 && (*pat).match_id != 0 {
            push_current_state(h, (*h.runtime_state()).next_match_idx);
            si = item(h, ((*h.runtime_state()).current_state).len - 1);
            (*si).highlight_start = (*h.runtime_state()).next_match_h_startpos;
            (*si).start_col = (*h.runtime_state()).current_col;
            (*si).match_lnum = (*h.runtime_state()).current_lnum;
            (*si).match_end = (*h.runtime_state()).next_match_eos_pos;
            (*si).highlight_end = (*h.runtime_state()).next_match_eos_pos;
            (*si).ends = 1;
            (*si).end_idx = 0;
            (*si).flags = HL_MATCH;
            (*si).seqnr = (*h.runtime_state()).next_seqnr;
            (*h.runtime_state()).next_seqnr += 1;
            (*si).flags |= saved_flags;
            if (*si).flags & 0x40000 != 0 {
                (*si).flags |= HL_CONCEAL;
            }
            (*si).next_list = ptr::null_mut();
            check_keepend(h);
            update_si_attr(h, ((*h.runtime_state()).current_state).len - 1);
        }
        (*h.runtime_state()).next_match_idx = -1;
        si
    }
}
export!(reovim_push_next_match,push_next_match,()->*mut StateItem);
unsafe fn syn_regexec(
    h: &SyntaxHost,
    m: *mut crate::regex::MultiMatch,
    line: i32,
    column: i32,
    time: *mut SynTime,
) -> bool {
    // SAFETY: `syn_regexec` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut timed_out = 0;
        let enabled = h.syn_time_on();
        let started = if enabled { h.clock() } else { 0 };
        if (*m).prog.is_null() {
            return false;
        }
        (*m).maxcol = load::<i64>((*h.runtime_state()).syn_buf, h.buf_smc()) as i32;
        let matched = crate::regex::reovim_vim_regexec_multi(
            m,
            (*h.runtime_state()).syn_win,
            (*h.runtime_state()).syn_buf,
            line,
            column,
            h.syn_tm(),
            &mut timed_out,
            h.regex(),
        );
        if enabled {
            let elapsed = h.clock().wrapping_sub(started);
            (*time).total = (*time).total.wrapping_add(elapsed);
            if ((*time).slowest.wrapping_sub(elapsed) as i64) < 0 {
                (*time).slowest = elapsed;
            }
            (*time).count += 1;
            if matched > 0 {
                (*time).matched += 1;
            }
        }
        let block = load::<*mut SynBlock>((*h.runtime_state()).syn_win, h.win_s());
        if timed_out != 0 && !(*block).slow {
            (*block).slow = true;
            h.slow_message();
        }
        if matched > 0 {
            (*m).start[0].line += line;
            (*m).end[0].line += line;
            true
        } else {
            false
        }
    }
}
export!(reovim_syn_regexec,syn_regexec,(m:*mut crate::regex::MultiMatch,line:i32,column:i32,time:*mut SynTime)->bool);
unsafe fn syn_match_linecont(h: &SyntaxHost, line: i32) -> i32 {
    // SAFETY: `syn_match_linecont` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if (*(*h.runtime_state()).syn_block).linecont_prog.is_null() {
            return 0;
        }
        let mut m = mem::MaybeUninit::<crate::regex::MultiMatch>::uninit();
        let mut table = mem::MaybeUninit::<[u8; 32]>::uninit();
        save_chartab(h, table.as_mut_ptr().cast());
        let match_ptr = m.as_mut_ptr();
        (*match_ptr).ic = (*(*h.runtime_state()).syn_block).linecont_ic;
        (*match_ptr).prog = (*(*h.runtime_state()).syn_block).linecont_prog.cast();
        let result = syn_regexec(
            h,
            match_ptr,
            line,
            0,
            ptr::addr_of_mut!((*(*h.runtime_state()).syn_block).linecont_time),
        );
        (*(*h.runtime_state()).syn_block).linecont_prog = (*match_ptr).prog.cast();
        restore_chartab(h, table.as_mut_ptr().cast());
        i32::from(result)
    }
}
export!(reovim_syn_match_linecont,syn_match_linecont,(line:i32)->i32);
unsafe fn syn_add_end_off(
    h: &SyntaxHost,
    result: *mut Pos,
    m: *mut crate::regex::MultiMatch,
    pat: *mut SynPattern,
    index: i32,
    extra: i32,
) {
    // SAFETY: `syn_add_end_off` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let (mut column, mut offset) = if i32::from((*pat).off_flags) & (1 << index) != 0 {
            (*result).line = (*m).start[0].line;
            ((*m).start[0].col, (*pat).offsets[index as usize] + extra)
        } else {
            (*result).line = (*m).end[0].line;
            ((*m).end[0].col, (*pat).offsets[index as usize])
        };
        if (*result).line > load::<i32>((*h.runtime_state()).syn_buf, h.buf_lines()) {
            column = 0;
        } else if offset != 0 {
            let base = h.line((*h.runtime_state()).syn_buf, (*result).line);
            let mut p = base.add(column as usize);
            if offset > 0 {
                while offset > 0 && *p != 0 {
                    offset -= 1;
                    p = p.add(h.advance(p) as usize);
                }
            } else {
                while offset < 0 && base < p {
                    offset += 1;
                    p = p.sub(h.head_off(base, p.sub(1)) as usize + 1);
                }
            }
            column = p.offset_from(base) as i32;
        }
        (*result).col = column;
    }
}
export!(reovim_syn_add_end_off,syn_add_end_off,(result:*mut Pos,m:*mut crate::regex::MultiMatch,pat:*mut SynPattern,index:i32,extra:i32)->());
unsafe fn syn_add_start_off(
    h: &SyntaxHost,
    result: *mut Pos,
    m: *mut crate::regex::MultiMatch,
    pat: *mut SynPattern,
    index: i32,
    extra: i32,
) {
    // SAFETY: `syn_add_start_off` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let (mut column, mut offset) = if i32::from((*pat).off_flags) & (1 << (index + 7)) != 0 {
            (*result).line = (*m).end[0].line;
            ((*m).end[0].col, (*pat).offsets[index as usize] + extra)
        } else {
            (*result).line = (*m).start[0].line;
            ((*m).start[0].col, (*pat).offsets[index as usize])
        };
        if (*result).line > load::<i32>((*h.runtime_state()).syn_buf, h.buf_lines()) {
            (*result).line = load((*h.runtime_state()).syn_buf, h.buf_lines());
            column = h.line_len((*h.runtime_state()).syn_buf, (*result).line);
        }
        if offset != 0 {
            let base = h.line((*h.runtime_state()).syn_buf, (*result).line);
            let mut p = base.add(column as usize);
            if offset > 0 {
                while offset != 0 && *p != 0 {
                    offset -= 1;
                    p = p.add(h.advance(p) as usize);
                }
            } else {
                while offset != 0 && base < p {
                    offset += 1;
                    p = p.sub(h.head_off(base, p.sub(1)) as usize + 1);
                }
            }
            column = p.offset_from(base) as i32;
        }
        (*result).col = column;
    }
}
export!(reovim_syn_add_start_off,syn_add_start_off,(result:*mut Pos,m:*mut crate::regex::MultiMatch,pat:*mut SynPattern,index:i32,extra:i32)->());
unsafe fn syntax_start(h: &SyntaxHost, window: *mut c_void, line: i32) {
    // SAFETY: `syntax_start` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut last_valid = ptr::null_mut();
        let mut last_min_valid = ptr::null_mut();
        let mut previous: *mut SynState = ptr::null_mut();
        (*h.runtime_state()).current_sub_char = 0;
        if (*h.runtime_state()).syn_block != load::<*mut SynBlock>(window, h.win_s())
            || (*h.runtime_state()).syn_buf != load::<*mut c_void>(window, h.win_buffer())
            || h.changedtick() != load::<i64>((*h.runtime_state()).syn_buf, h.buf_changedtick())
        {
            invalidate_current_state(h);
            (*h.runtime_state()).syn_buf = load(window, h.win_buffer());
            (*h.runtime_state()).syn_block = load(window, h.win_s());
        }
        h.set_changedtick(load((*h.runtime_state()).syn_buf, h.buf_changedtick()));
        (*h.runtime_state()).syn_win = window;
        syn_stack_alloc(h);
        if (*(*h.runtime_state()).syn_block).state_array.is_null() {
            return;
        }
        (*(*h.runtime_state()).syn_block).last_tick = *h.display_tick();
        if ((*h.runtime_state()).current_state).itemsize != 0
            && (*h.runtime_state()).current_lnum < line
            && (*h.runtime_state()).current_lnum
                < load::<i32>((*h.runtime_state()).syn_buf, h.buf_lines())
        {
            syn_finish_line(h, false);
            if !(*h.runtime_state()).current_state_stored {
                (*h.runtime_state()).current_lnum += 1;
                store_current_state(h);
            }
            if (*h.runtime_state()).current_lnum != line {
                invalidate_current_state(h);
            }
        } else {
            invalidate_current_state(h);
        }
        if ((*h.runtime_state()).current_state).itemsize == 0
            && !(*(*h.runtime_state()).syn_block).state_array.is_null()
        {
            let mut p = (*(*h.runtime_state()).syn_block).first;
            while !p.is_null() {
                if (*p).lnum > line {
                    break;
                }
                if (*p).change_lnum == 0 {
                    last_valid = p;
                    if (*p).lnum >= line - (*(*h.runtime_state()).syn_block).sync_minlines {
                        last_min_valid = p;
                    }
                }
                p = (*p).next;
            }
            if !last_min_valid.is_null() {
                load_current_state(h, last_min_valid);
            }
        }
        let first_stored = if ((*h.runtime_state()).current_state).itemsize == 0 {
            syn_sync(h, window, line, last_valid);
            if (*h.runtime_state()).current_lnum == 1 {
                1
            } else {
                (*h.runtime_state()).current_lnum + (*(*h.runtime_state()).syn_block).sync_minlines
            }
        } else {
            (*h.runtime_state()).current_lnum
        };
        let distance = if (*(*h.runtime_state()).syn_block).state_len <= *h.rows() {
            999999
        } else {
            load::<i32>((*h.runtime_state()).syn_buf, h.buf_lines())
                / ((*(*h.runtime_state()).syn_block).state_len - *h.rows())
                + 1
        };
        while (*h.runtime_state()).current_lnum < line {
            syn_start_line(h);
            syn_finish_line(h, false);
            (*h.runtime_state()).current_lnum += 1;
            if (*h.runtime_state()).current_lnum >= first_stored {
                if previous.is_null() {
                    previous = syn_stack_find_entry(h, (*h.runtime_state()).current_lnum - 1);
                }
                let mut state = if previous.is_null() {
                    (*(*h.runtime_state()).syn_block).first
                } else {
                    previous
                };
                while !state.is_null() && (*state).lnum < (*h.runtime_state()).current_lnum {
                    state = (*state).next;
                }
                if !state.is_null()
                    && (*state).lnum == (*h.runtime_state()).current_lnum
                    && syn_stack_equal(h, state)
                {
                    let parsed = (*h.runtime_state()).current_lnum;
                    previous = state;
                    while !state.is_null() && (*state).change_lnum <= parsed {
                        if (*state).lnum <= line {
                            previous = state;
                        } else if (*state).change_lnum == 0 {
                            break;
                        }
                        (*state).change_lnum = 0;
                        state = (*state).next;
                    }
                    load_current_state(h, previous);
                } else if previous.is_null()
                    || (*h.runtime_state()).current_lnum == line
                    || (*h.runtime_state()).current_lnum >= (*previous).lnum + distance
                {
                    previous = store_current_state(h);
                }
            }
            h.poll();
            if *h.got_int() {
                (*h.runtime_state()).current_lnum = line;
                break;
            }
        }
        syn_start_line(h);
    }
}
export!(entry_keep "syntax_start", entry_syntax_start, reovim_syntax_start, syntax_start,(window:*mut c_void,line:i32)->());
unsafe fn syn_sync(
    h: &SyntaxHost,
    window: *mut c_void,
    mut start_line: i32,
    last_valid: *mut SynState,
) {
    // SAFETY: `syn_sync` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut found_flags = 0;
        let mut found_index = 0;
        let mut found_line = 0;
        let mut found_column = 0;
        invalidate_current_state(h);
        if (*(*h.runtime_state()).syn_block).sync_minlines > start_line {
            start_line = 1;
        } else {
            let mut count = if (*(*h.runtime_state()).syn_block).sync_minlines == 1 {
                1
            } else if (*(*h.runtime_state()).syn_block).sync_minlines < 10 {
                (*(*h.runtime_state()).syn_block).sync_minlines * 2
            } else {
                (*(*h.runtime_state()).syn_block).sync_minlines * 3 / 2
            };
            if (*(*h.runtime_state()).syn_block).sync_maxlines != 0
                && count > (*(*h.runtime_state()).syn_block).sync_maxlines
            {
                count = (*(*h.runtime_state()).syn_block).sync_maxlines;
            }
            if count >= start_line {
                start_line = 1;
            } else {
                start_line -= count;
            }
        }
        (*h.runtime_state()).current_lnum = start_line;
        if (*(*h.runtime_state()).syn_block).sync_flags & 1 != 0 {
            let saved_window = *h.curwin();
            *h.curwin() = window;
            let saved_buffer = *h.curbuf();
            *h.curbuf() = (*h.runtime_state()).syn_buf;
            while start_line > 1 {
                let text = h.line(*h.curbuf(), start_line - 1);
                if *text == 0
                    || *text.add(h.line_len(*h.curbuf(), start_line - 1) as usize - 1) != b'\\'
                {
                    break;
                }
                start_line -= 1;
            }
            (*h.runtime_state()).current_lnum = start_line;
            let cursor = load::<[i32; 3]>(window, h.win_cursor());
            let position = field::<[i32; 3]>(window, h.win_cursor());
            (*position)[0] = start_line;
            (*position)[1] = 0;
            if !reovim_syntax_find_comment((*(*h.runtime_state()).syn_block).sync_maxlines)
                .is_null()
            {
                for index in (0..(*(*h.runtime_state()).syn_block).patterns.len).rev() {
                    let pat = pattern(h, index);
                    if (*pat).syn.id == (*(*h.runtime_state()).syn_block).sync_id
                        && (*pat).kind == 2
                    {
                        validate_current_state(h);
                        push_current_state(h, index);
                        update_si_attr(h, ((*h.runtime_state()).current_state).len - 1);
                        break;
                    }
                }
            }
            *field::<[i32; 3]>(window, h.win_cursor()) = cursor;
            *h.curwin() = saved_window;
            *h.curbuf() = saved_buffer;
        } else if (*(*h.runtime_state()).syn_block).sync_flags & 2 != 0 {
            let break_line = if (*(*h.runtime_state()).syn_block).sync_maxlines != 0
                && start_line > (*(*h.runtime_state()).syn_block).sync_maxlines
            {
                start_line - (*(*h.runtime_state()).syn_block).sync_maxlines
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
                h.poll();
                if *h.got_int() {
                    invalidate_current_state(h);
                    (*h.runtime_state()).current_lnum = start_line;
                    break;
                }
                if !last_valid.is_null() && line == (*last_valid).lnum {
                    load_current_state(h, last_valid);
                    break;
                }
                if line > 1 && syn_match_linecont(h, line - 1) != 0 {
                    continue;
                }
                validate_current_state(h);
                (*h.runtime_state()).current_lnum = line;
                while (*h.runtime_state()).current_lnum < end_line {
                    syn_start_line(h);
                    loop {
                        if !syn_finish_line(h, true)
                            || ((*h.runtime_state()).current_state).len == 0
                        {
                            break;
                        }
                        let si = item(h, ((*h.runtime_state()).current_state).len - 1);
                        if (*si).match_end.line > start_line {
                            (*h.runtime_state()).current_lnum = end_line;
                            break;
                        }
                        if (*si).idx < 0 {
                            found_flags = 0;
                            found_index = -1;
                        } else {
                            let pat = pattern(h, (*si).idx);
                            found_flags = (*pat).flags;
                            found_index = (*pat).sync_idx;
                        }
                        found_line = (*h.runtime_state()).current_lnum;
                        found_column = (*h.runtime_state()).current_col;
                        found_end = (*si).match_end;
                        if found_end.line > (*h.runtime_state()).current_lnum {
                            (*h.runtime_state()).current_lnum = found_end.line;
                            (*h.runtime_state()).current_col = found_end.col;
                            if (*h.runtime_state()).current_lnum >= end_line {
                                break;
                            }
                        } else if found_end.col > (*h.runtime_state()).current_col {
                            (*h.runtime_state()).current_col = found_end.col;
                        } else {
                            (*h.runtime_state()).current_col += 1;
                        }
                        let old = (*h.runtime_state()).current_col;
                        if *syn_getcurline(h).add((*h.runtime_state()).current_col as usize) != 0 {
                            (*h.runtime_state()).current_col += 1;
                        }
                        check_state_ends(h);
                        (*h.runtime_state()).current_col = old;
                    }
                    (*h.runtime_state()).current_lnum += 1;
                }
                if found_flags != 0 {
                    clear_current_state(h);
                    if found_index >= 0 {
                        push_current_state(h, found_index);
                        update_si_attr(h, ((*h.runtime_state()).current_state).len - 1);
                    }
                    if found_flags & 0x10 != 0 {
                        (*h.runtime_state()).current_lnum = found_end.line;
                        (*h.runtime_state()).current_col = found_end.col;
                        if ((*h.runtime_state()).current_state).len != 0 {
                            let si = item(h, ((*h.runtime_state()).current_state).len - 1);
                            (*si).highlight_start = Pos {
                                line: found_line,
                                col: found_column,
                            };
                            update_si_end(h, si, (*h.runtime_state()).current_col, true);
                            check_keepend(h);
                        }
                        syn_finish_line(h, false);
                        (*h.runtime_state()).current_lnum += 1;
                    } else {
                        (*h.runtime_state()).current_lnum = start_line;
                    }
                    break;
                }
                end_line = line;
                invalidate_current_state(h);
            }
            if line <= break_line {
                invalidate_current_state(h);
                (*h.runtime_state()).current_lnum = break_line + 1;
            }
        }
        validate_current_state(h);
    }
}
export!(reovim_syn_sync,syn_sync,(window:*mut c_void,start_line:i32,last_valid:*mut SynState)->());
#[repr(C)]
pub struct SynCluster {
    name: *mut u8,
    upper: *mut u8,
    list: *mut i16,
}
#[repr(C)]
pub struct Keyword {
    next: *mut Keyword,
    syn: SpSyn,
    next_list: *mut i16,
    flags: i32,
    cchar: i32,
    name: [u8; 0],
}
unsafe fn window_block(h: &SyntaxHost) -> *mut SynBlock {
    // SAFETY: `window_block` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { load(*h.curwin(), h.win_s()) }
}
unsafe fn block_pattern(block: *mut SynBlock, index: i32) -> *mut SynPattern {
    // SAFETY: `block_pattern` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        (*block)
            .patterns
            .data
            .cast::<SynPattern>()
            .add(index as usize)
    }
}
unsafe fn cluster(block: *mut SynBlock, index: i32) -> *mut SynCluster {
    // SAFETY: `cluster` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        (*block)
            .clusters
            .data
            .cast::<SynCluster>()
            .add(index as usize)
    }
}
unsafe fn keyword(key: *const u8) -> *mut Keyword {
    // SAFETY: `keyword` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { key.sub(mem::offset_of!(Keyword, name)).cast_mut().cast() }
}
unsafe fn empty_hash(h: &SyntaxHost, item: *mut crate::hashtab::HashItem) -> bool {
    // SAFETY: `empty_hash` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { (*item).key.is_null() || (*item).key == h.hash_removed() }
}
unsafe fn syn_clear_pattern(h: &SyntaxHost, block: *mut SynBlock, index: i32) {
    // SAFETY: `syn_clear_pattern` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let pat = block_pattern(block, index);
        crate::allocation::xfree((*pat).pattern.cast());
        h.regfree((*pat).prog);
        if index == 0 || (*block_pattern(block, index - 1)).kind != 2 {
            crate::allocation::xfree((*pat).cont_list.cast());
            crate::allocation::xfree((*pat).next_list.cast());
            crate::allocation::xfree((*pat).syn.cont_in_list.cast());
        }
    }
}
export!(reovim_syn_clear_pattern,syn_clear_pattern,(block:*mut SynBlock,index:i32)->());
unsafe fn syn_remove_pattern(h: &SyntaxHost, block: *mut SynBlock, index: i32) {
    // SAFETY: `syn_remove_pattern` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let pat = block_pattern(block, index);
        if (*pat).flags & HL_FOLD != 0 {
            (*block).folditems -= 1;
        }
        syn_clear_pattern(h, block, index);
        ptr::copy(
            pat.add(1),
            pat,
            ((*block).patterns.len - index - 1) as usize,
        );
        (*block).patterns.len -= 1;
    }
}
export!(reovim_syn_remove_pattern,syn_remove_pattern,(block:*mut SynBlock,index:i32)->());
unsafe fn syn_clear_cluster(_h: &SyntaxHost, block: *mut SynBlock, index: i32) {
    // SAFETY: `syn_clear_cluster` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let item = cluster(block, index);
        crate::allocation::xfree((*item).name.cast());
        crate::allocation::xfree((*item).upper.cast());
        crate::allocation::xfree((*item).list.cast());
    }
}
export!(reovim_syn_clear_cluster,syn_clear_cluster,(block:*mut SynBlock,index:i32)->());
unsafe fn syn_clear_keyword(h: &SyntaxHost, id: i32, table: *mut HashTable) {
    // SAFETY: `syn_clear_keyword` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        crate::hashtab::reovim_hash_lock(table);
        let mut remaining = (*table).used as i32;
        let mut slot = (*table).array;
        while remaining > 0 {
            if empty_hash(h, slot) {
                slot = slot.add(1);
                continue;
            }
            remaining -= 1;
            let mut previous: *mut Keyword = ptr::null_mut();
            let mut entry = keyword((*slot).key);
            while !entry.is_null() {
                if i32::from((*entry).syn.id) == id {
                    let next = (*entry).next;
                    if previous.is_null() {
                        if next.is_null() {
                            h.hash_remove(table, slot);
                        } else {
                            (*slot).key = ptr::addr_of!((*next).name).cast();
                        }
                    } else {
                        (*previous).next = next;
                    }
                    crate::allocation::xfree((*entry).next_list.cast());
                    crate::allocation::xfree((*entry).syn.cont_in_list.cast());
                    crate::allocation::xfree(entry.cast());
                    entry = next;
                } else {
                    previous = entry;
                    entry = (*entry).next;
                }
            }
            slot = slot.add(1);
        }
        h.hash_unlock(table);
    }
}
export!(reovim_syn_clear_keyword,syn_clear_keyword,(id:i32,table:*mut HashTable)->());
unsafe fn clear_keywtab(h: &SyntaxHost, table: *mut HashTable) {
    // SAFETY: `clear_keywtab` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut remaining = (*table).used as i32;
        let mut slot = (*table).array;
        while remaining > 0 {
            if !empty_hash(h, slot) {
                remaining -= 1;
                let mut entry = keyword((*slot).key);
                while !entry.is_null() {
                    let next = (*entry).next;
                    crate::allocation::xfree((*entry).next_list.cast());
                    crate::allocation::xfree((*entry).syn.cont_in_list.cast());
                    crate::allocation::xfree(entry.cast());
                    entry = next;
                }
            }
            slot = slot.add(1);
        }
        h.hash_clear(table);
        crate::hashtab::reovim_hash_init(table);
    }
}
export!(reovim_clear_keywtab,clear_keywtab,(table:*mut HashTable)->());
unsafe fn syntax_clear(h: &SyntaxHost, block: *mut SynBlock) {
    // SAFETY: `syntax_clear` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        (*block).error = false;
        (*block).slow = false;
        (*block).ic = 0;
        (*block).foldlevel = 0;
        (*block).spell = 0;
        (*block).containedin = 0;
        (*block).conceal = 0;
        clear_keywtab(h, ptr::addr_of_mut!((*block).keywords));
        clear_keywtab(h, ptr::addr_of_mut!((*block).keywords_ic));
        for index in (0..(*block).patterns.len).rev() {
            syn_clear_pattern(h, block, index);
        }
        garray::clear(h.array(), ptr::addr_of_mut!((*block).patterns));
        for index in (0..(*block).clusters.len).rev() {
            syn_clear_cluster(h, block, index);
        }
        garray::clear(h.array(), ptr::addr_of_mut!((*block).clusters));
        (*block).spell_cluster = 0;
        (*block).nospell_cluster = 0;
        (*block).sync_flags = 0;
        (*block).sync_minlines = 0;
        (*block).sync_maxlines = 0;
        (*block).sync_linebreaks = 0;
        h.regfree((*block).linecont_prog);
        (*block).linecont_prog = ptr::null_mut();
        crate::allocation::xfree((*block).linecont_pattern.cast());
        (*block).linecont_pattern = ptr::null_mut();
        (*block).folditems = 0;
        h.clear_option(field(block.cast(), h.block_isk()));
        syn_stack_free_all(h, block);
        invalidate_current_state(h);
        h.set_running_syn_inc_tag(0);
    }
}
export!(entry "syntax_clear", entry_syntax_clear, reovim_syntax_clear, syntax_clear,(block:*mut SynBlock)->());
unsafe fn syntax_sync_clear(h: &SyntaxHost) {
    // SAFETY: `syntax_sync_clear` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        for i in (0..(*window_block(h)).patterns.len).rev() {
            if (*block_pattern(window_block(h), i)).syncing {
                syn_remove_pattern(h, window_block(h), i);
            }
        }
        (*window_block(h)).sync_flags = 0;
        (*window_block(h)).sync_minlines = 0;
        (*window_block(h)).sync_maxlines = 0;
        (*window_block(h)).sync_linebreaks = 0;
        h.regfree((*window_block(h)).linecont_prog);
        (*window_block(h)).linecont_prog = ptr::null_mut();
        crate::allocation::xfree((*window_block(h)).linecont_pattern.cast());
        (*window_block(h)).linecont_pattern = ptr::null_mut();
        h.clear_option(field(window_block(h).cast(), h.block_isk()));
        syn_stack_free_all(h, window_block(h));
    }
}
export!(reovim_syntax_sync_clear,syntax_sync_clear,()->());
unsafe fn syn_clear_one(h: &SyntaxHost, id: i32, syncing: bool) {
    // SAFETY: `syn_clear_one` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if !syncing {
            syn_clear_keyword(h, id, ptr::addr_of_mut!((*window_block(h)).keywords));
            syn_clear_keyword(h, id, ptr::addr_of_mut!((*window_block(h)).keywords_ic));
        }
        for index in (0..(*window_block(h)).patterns.len).rev() {
            let pat = block_pattern(window_block(h), index);
            if i32::from((*pat).syn.id) != id || (*pat).syncing != syncing {
                continue;
            }
            syn_remove_pattern(h, window_block(h), index);
        }
    }
}
export!(reovim_syn_clear_one,syn_clear_one,(id:i32,syncing:bool)->());
unsafe fn reset_synblock(h: &SyntaxHost, window: *mut c_void) {
    // SAFETY: `reset_synblock` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if load::<*mut SynBlock>(window, h.win_s())
            != field::<SynBlock>(load(window, h.win_buffer()), h.buf_s())
        {
            syntax_clear(h, load(window, h.win_s()));
            crate::allocation::xfree(load::<*mut c_void>(window, h.win_s()));
            *field::<*mut SynBlock>(window, h.win_s()) =
                field(load(window, h.win_buffer()), h.buf_s());
        }
    }
}
export!(entry "reset_synblock", entry_reset_synblock, reovim_reset_synblock, reset_synblock,(window:*mut c_void)->());
unsafe fn copy_id_list(_h: &SyntaxHost, list: *const i16) -> *mut i16 {
    if list.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: `list` is a non-null `0`-terminated `i16` array.
    unsafe { alloc_id_list(id_list_slice(list), true) }
}
export!(reovim_copy_id_list,copy_id_list,(list:*const i16)->*mut i16);
#[allow(clippy::too_many_arguments)]
unsafe fn add_keyword(
    h: &SyntaxHost,
    name: *mut u8,
    length: usize,
    id: i32,
    flags: i32,
    contained: *mut i16,
    next: *mut i16,
    cchar: i32,
) {
    // SAFETY: `add_keyword` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut folded = mem::MaybeUninit::<[u8; 81]>::uninit();
        let (text, text_len) = if (*window_block(h)).ic != 0 {
            let p = h.foldcase(name, length as i32, folded.as_mut_ptr().cast(), 81);
            (p, std::ffi::CStr::from_ptr(p.cast()).count_bytes())
        } else {
            (name, length)
        };
        let entry = crate::allocation::xmalloc(mem::offset_of!(Keyword, name) + text_len + 1)
            .cast::<Keyword>();
        let key = ptr::addr_of_mut!((*entry).name).cast::<u8>();
        // STRCPY uses the complete native string, including its terminator.
        ptr::copy_nonoverlapping(
            text,
            key,
            std::ffi::CStr::from_ptr(text.cast()).count_bytes() + 1,
        );
        (*entry).syn.id = id as i16;
        (*entry).syn.inc_tag = h.current_syn_inc_tag();
        (*entry).flags = flags;
        (*entry).cchar = cchar;
        (*entry).syn.cont_in_list = copy_id_list(h, contained);
        if !contained.is_null() {
            (*window_block(h)).containedin = 1;
        }
        (*entry).next_list = copy_id_list(h, next);
        let hash = reovim_state::reovim_hash_hash(key.cast());
        let block = window_block(h);
        let table = if (*block).ic != 0 {
            ptr::addr_of_mut!((*block).keywords_ic)
        } else {
            ptr::addr_of_mut!((*block).keywords)
        };
        let slot = crate::hashtab::reovim_hash_lookup(
            (*table).array,
            (*table).mask,
            key,
            std::ffi::CStr::from_ptr(key.cast()).count_bytes(),
            hash,
            h.hash_removed(),
        );
        if empty_hash(h, slot) {
            (*entry).next = ptr::null_mut();
            h.hash_add(table, slot, key, hash);
        } else {
            (*entry).next = keyword((*slot).key);
            (*slot).key = key;
        }
    }
}
export!(reovim_add_keyword,add_keyword,(name:*mut u8,length:usize,id:i32,flags:i32,contained:*mut i16,next:*mut i16,cchar:i32)->());
unsafe fn in_id_list(
    h: &SyntaxHost,
    mut si: *mut StateItem,
    mut list: *mut i16,
    syn: *mut SpSyn,
    flags: i32,
) -> i32 {
    // SAFETY: `in_id_list` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let id = (*syn).id;
        if !si.is_null() && !(*syn).cont_in_list.is_null() && (*si).flags & HL_MATCH == 0 {
            while (*si).flags & HL_TRANS_CONT != 0
                && si
                    > ((*h.runtime_state()).current_state)
                        .data
                        .cast::<StateItem>()
            {
                si = si.sub(1);
            }
            if (*si).idx >= 0 {
                let pat = pattern(h, (*si).idx);
                if in_id_list(
                    h,
                    ptr::null_mut(),
                    (*syn).cont_in_list,
                    ptr::addr_of_mut!((*pat).syn),
                    (*pat).flags,
                ) != 0
                {
                    return 1;
                }
            }
        }
        if list.is_null() {
            return 0;
        }
        if list == usize::MAX as *mut i16 {
            return i32::from(flags & 1 == 0);
        }
        let top = flags & 1 == 0 || flags & 0x80000 != 0;
        let mut value = *list;
        let positive = if (20000..23000).contains(&value) {
            if value < 21000 {
                if i32::from(value) - 20000 != (*syn).inc_tag {
                    return 0;
                }
            } else if value < 22000 {
                if i32::from(value) - 21000 != (*syn).inc_tag || !top {
                    return 0;
                }
            } else if i32::from(value) - 22000 != (*syn).inc_tag || top {
                return 0;
            }
            list = list.add(1);
            value = *list;
            false
        } else {
            true
        };
        while value != 0 {
            if value == id {
                return i32::from(positive);
            }
            if value >= 23000 {
                let nested =
                    (*cluster((*h.runtime_state()).syn_block, i32::from(value) - 23000)).list;
                if !nested.is_null() && h.depth() < 30 {
                    h.set_depth(h.depth() + 1);
                    let found = in_id_list(h, ptr::null_mut(), nested, syn, flags);
                    h.set_depth(h.depth() - 1);
                    if found != 0 {
                        return i32::from(positive);
                    }
                }
            }
            list = list.add(1);
            value = *list;
        }
        i32::from(!positive)
    }
}
export!(reovim_in_id_list,in_id_list,(si:*mut StateItem,list:*mut i16,syn:*mut SpSyn,flags:i32)->i32);
unsafe fn match_keyword(
    h: &SyntaxHost,
    name: *mut u8,
    table: *mut HashTable,
    si: *mut StateItem,
) -> *mut Keyword {
    // SAFETY: `match_keyword` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let slot =
            crate::hashtab::reovim_hash_find((*table).array, (*table).mask, name, h.hash_removed());
        keyword_from_slot(h, slot, si)
    }
}
export!(reovim_match_keyword,match_keyword,(name:*mut u8,table:*mut HashTable,si:*mut StateItem)->*mut Keyword);

unsafe fn keyword_from_slot(
    h: &SyntaxHost,
    slot: *mut crate::hashtab::HashItem,
    si: *mut StateItem,
) -> *mut Keyword {
    // SAFETY: `keyword_from_slot` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if !empty_hash(h, slot) {
            let mut entry = keyword((*slot).key);
            while !entry.is_null() {
                let found = if !((*h.runtime_state()).current_next_list).is_null() {
                    in_id_list(
                        h,
                        ptr::null_mut(),
                        (*h.runtime_state()).current_next_list,
                        ptr::addr_of_mut!((*entry).syn),
                        0,
                    ) != 0
                } else if si.is_null() {
                    (*entry).flags & 1 == 0
                } else {
                    in_id_list(
                        h,
                        si,
                        (*si).cont_list,
                        ptr::addr_of_mut!((*entry).syn),
                        (*entry).flags,
                    ) != 0
                };
                if found {
                    return entry;
                }
                entry = (*entry).next;
            }
        }
        ptr::null_mut()
    }
}
// ASCII keyword classification reads the live buffer table installed by save_chartab.
// Unicode and invalid multibyte input retain the existing host owner.
#[inline]
unsafe fn syntax_word(h: &SyntaxHost, text: *const u8, buffer: *mut c_void) -> bool {
    // SAFETY: `syntax_word` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let byte = *text;
        if byte < 128 {
            byte != 0
                && *field::<u64>(buffer, h.buf_chartab()).add(usize::from(byte) >> 6)
                    & (1u64 << (byte & 63))
                    != 0
        } else {
            h.word(text.cast_mut(), buffer)
        }
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn check_keyword_id(
    h: &SyntaxHost,
    line: *mut u8,
    start: i32,
    end: *mut i32,
    flags: *mut i32,
    next: *mut *mut i16,
    si: *mut StateItem,
    cchar: *mut i32,
) -> i32 {
    // SAFETY: `check_keyword_id` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let text = line.add(start as usize);
        let mut len = 0;
        loop {
            let at = text.add(len as usize);
            // An ASCII base can still own following combining characters.
            len += if *at != 0 && (*at).is_ascii() && (*at.add(1)).is_ascii() {
                1
            } else {
                h.advance(at)
            };
            // No syntax keyword can exceed the existing 80-byte key limit.
            if len > 80 {
                return 0;
            }
            if !syntax_word(h, text.add(len as usize), (*h.runtime_state()).syn_buf) {
                break;
            }
        }
        let block = (*h.runtime_state()).syn_block;
        let mut entry = ptr::null_mut();
        if (*block).keywords.used != 0 {
            let table = &(*block).keywords;
            let slot = crate::hashtab::reovim_hash_find_len(
                table.array,
                table.mask,
                text,
                len as usize,
                h.hash_removed(),
            );
            entry = keyword_from_slot(h, slot, si);
        }
        if entry.is_null() && (*(*h.runtime_state()).syn_block).keywords_ic.used != 0 {
            let mut storage = mem::MaybeUninit::<[u8; 81]>::uninit();
            let key = storage.as_mut_ptr().cast::<u8>();
            h.foldcase(text, len, key, 81);
            entry = match_keyword(
                h,
                key,
                ptr::addr_of_mut!((*(*h.runtime_state()).syn_block).keywords_ic),
                si,
            );
        }
        if !entry.is_null() {
            *end = start + len;
            *flags = (*entry).flags;
            *next = (*entry).next_list;
            *cchar = (*entry).cchar;
            i32::from((*entry).syn.id)
        } else {
            0
        }
    }
}
export!(reovim_check_keyword_id,check_keyword_id,(line:*mut u8,start:i32,end:*mut i32,flags:*mut i32,next:*mut *mut i16,si:*mut StateItem,cchar:*mut i32)->i32);
unsafe fn syn_compare_stub(_h: &SyntaxHost, a: *const c_void, b: *const c_void) -> i32 {
    // SAFETY: `syn_compare_stub` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let left = *a.cast::<i16>();
        let right = *b.cast::<i16>();
        if left > right {
            1
        } else if left < right {
            -1
        } else {
            0
        }
    }
}
export!(reovim_syn_compare_stub,syn_compare_stub,(a:*const c_void,b:*const c_void)->i32);
use crate::ffi::libc_ext::{qsort, snprintf, strcmp};
use crate::foundations::garray_retired::reovim_array_host;
use crate::grapheme::utf8proc_grapheme_break_stateful;
use crate::options::retired::REOVIM_OPTION_HOST;
use crate::text_unicode::reovim_utf8proc_decompose_casefold as utf8proc_decompose_char;

use crate::autocmd::retired::reovim_autocmd_dispatch_host;
use crate::decoration_provider::reovim_message_core_host;
use crate::fold::retired::{reovim_fold_host, reovim_fold_mutation_host};
use crate::highlight_group::retired::reovim_highlight_group_host;
use crate::regex::{reovim_regex_boundary_host, reovim_regex_host};
use crate::startup::globals_retired;
use crate::storage::memline::native::REOVIM_MEMLINE_HOST;
use crate::value::{mbyte::retired::reovim_mbyte_host, typval_retired::reovim_value_host};
use reovim_base::hashtab_retired::HASH_REMOVED as hash_removed;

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
    static REOVIM_SYNTAX_STATE: UnsafeCell<SynRuntime> = const {
        UnsafeCell::new(SynRuntime {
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
            current_state: GArray {
                len: 0,
                maxlen: 0,
                itemsize: 0,
                growsize: 0,
                data: ptr::null_mut(),
            },
            current_next_list: ptr::null_mut(),
            current_next_flags: 0,
            current_line_id: 0,
            syn_win: ptr::null_mut(),
            syn_buf: ptr::null_mut(),
            syn_block: ptr::null_mut(),
        })
    };
    static PROFILE_MSG_BUF: UnsafeCell<[u8; 32]> = const { UnsafeCell::new([0; 32]) };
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

unsafe extern "C" fn reovim_syntax_subcommand_count() -> usize {
    SYNTAX_SUBCOMMAND_NAMES.len()
}
unsafe extern "C" fn reovim_syntax_subcommand_name(i: usize) -> *mut u8 {
    SYNTAX_SUBCOMMAND_NAMES[i].as_ptr().cast_mut().cast()
}
unsafe extern "C" fn reovim_syntax_subcommand_call(i: usize, args: *mut c_void, syncing: i32) {
    let h = &reovim_syntax_host;
    // SAFETY: `reovim_syntax_subcommand_call` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        match i {
            0 => syn_cmd_case(h, args, syncing),
            1 => syn_cmd_clear(h, args, syncing),
            2 => syn_cmd_cluster(h, args, syncing),
            3 => syn_cmd_conceal(h, args, syncing),
            4 => syn_cmd_on(h, args, syncing),
            5 => syn_cmd_foldlevel(h, args, syncing),
            6 => syn_cmd_include(h, args, syncing),
            7 => syn_cmd_iskeyword(h, args, syncing),
            8 => syn_cmd_keyword(h, args, syncing),
            9 => syn_cmd_list(h, args, syncing),
            10 => syn_cmd_manual(h, args, syncing),
            11 => syn_cmd_match(h, args, syncing),
            12 => syn_cmd_on(h, args, syncing),
            13 => syn_cmd_off(h, args, syncing),
            14 => syn_cmd_region(h, args, syncing),
            15 => syn_cmd_reset(h, args, syncing),
            16 => syn_cmd_spell(h, args, syncing),
            17 => syn_cmd_sync(h, args, syncing),
            _ => syn_cmd_list(h, args, syncing),
        }
    }
}
unsafe extern "C" fn reovim_syntax_id_attr(hl_id: i32) -> i32 {
    // SAFETY: `reovim_syntax_id_attr` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { crate::highlight_group::boundary::syn_id2attr(hl_id) }
}
unsafe extern "C" fn reovim_syntax_find_comment(ind_maxcomment: i32) -> *mut c_void {
    // SAFETY: `reovim_syntax_find_comment` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        crate::upcalls_l5_edit::reovim_upcall_l5e_ci_find_start_comment(ind_maxcomment).cast()
    }
}
unsafe extern "C" fn reovim_syntax_group_name(id: i32) -> *mut u8 {
    // SAFETY: `reovim_syntax_group_name` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { crate::highlight_group::boundary::reovim_group_highlight_group_name(id) }
}
unsafe extern "C" fn reovim_syntax_group_count() -> i32 {
    // SAFETY: `reovim_syntax_group_count` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { crate::highlight_group::boundary::reovim_group_highlight_num_groups() }
}
unsafe extern "C" fn reovim_syntax_group_link(id: i32) -> i32 {
    // SAFETY: `reovim_syntax_group_link` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { crate::highlight_group::boundary::reovim_group_highlight_link_id(id) }
}
unsafe extern "C" fn reovim_syntax_list_header(
    did_header: bool,
    outlen: i32,
    id: i32,
    force_newline: bool,
) -> bool {
    // SAFETY: `reovim_syntax_list_header` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        crate::highlight_group::reovim_syn_list_header(
            did_header,
            outlen,
            id,
            force_newline,
            &raw const reovim_highlight_group_host,
        )
    }
}
unsafe extern "C" fn reovim_syntax_redraw(window: *mut c_void, kind: i32) {
    // SAFETY: `reovim_syntax_redraw` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(window, kind) }
}
unsafe extern "C" fn reovim_syntax_redraw_buffer(kind: i32) {
    // SAFETY: `reovim_syntax_redraw_buffer` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(kind) }
}
unsafe extern "C" fn reovim_syntax_init_highlight(both: bool, reset: bool) {
    // SAFETY: `reovim_syntax_init_highlight` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { crate::highlight_group::init_highlight(both, reset) }
}
unsafe extern "C" fn reovim_syntax_group_id(name: *const u8, len: usize) -> i32 {
    // SAFETY: `reovim_syntax_group_id` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        crate::highlight_group::reovim_syn_name2id_len(
            name,
            len,
            &raw const reovim_highlight_group_host,
        )
    }
}
unsafe extern "C" fn reovim_syntax_separate_nextcmd(eap: *mut c_void) {
    // SAFETY: `reovim_syntax_separate_nextcmd` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_separate_nextcmd(eap.cast()) }
}
unsafe extern "C" fn reovim_syntax_expand_filename(
    eap: *mut c_void,
    cmdlinep: *mut *mut u8,
    errormsgp: *mut *const u8,
) -> i32 {
    // SAFETY: `reovim_syntax_expand_filename` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_expand_filename(eap.cast(), cmdlinep, errormsgp)
    }
}
unsafe extern "C" fn reovim_syntax_source(name: *mut u8) -> i32 {
    // SAFETY: `reovim_syntax_source` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_do_source(name, false, 0, ptr::null_mut()) }
}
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
            let _ = crate::upcalls_l4_eval::reovim_upcall_l4e_do_source(
                *fnames.add(i as usize),
                false,
                0,
                ptr::null_mut(),
            );
        }
        true
    }
}
unsafe extern "C" fn reovim_syntax_runtime(name: *mut u8) -> i32 {
    // SAFETY: `reovim_syntax_runtime` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_do_in_runtimepath(
            name,
            1,
            reovim_syntax_source_cb,
            ptr::null_mut(),
        )
    }
}
unsafe extern "C" fn reovim_syntax_check_group(pp: *const u8, len: usize) -> i32 {
    // SAFETY: `reovim_syntax_check_group` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        crate::highlight_group::reovim_syn_check_group(
            pp,
            len,
            &raw const reovim_highlight_group_host,
        )
    }
}
unsafe extern "C" fn reovim_syntax_keyword_trailing_error(kw: *const u8, tail: *const u8) {
    // SAFETY: `reovim_syntax_keyword_trailing_error` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        snprintf(
            reovim_message_core_host.error_buffer(),
            reovim_message_core_host.io_capacity(),
            c"E890: Trailing char after ']': %s]%s".as_ptr().cast(),
            kw,
            tail,
        );
        crate::message::reovim_semsg(&raw const reovim_message_core_host);
    }
}

// SAFETY: immutable host table pointing to process-lifetime Native/Rust globals.
unsafe impl Sync for SyntaxHost {}

/// Retired `syntax.c` host table (`reovim_syntax_host`).
#[allow(non_upper_case_globals)]
pub static reovim_syntax_host: SyntaxHost = SyntaxHost(0);
/// Read a NUL-terminated (`0`-terminated) native `i16` ID list as a safe slice.
/// # Safety
/// `list` must be null or point to a valid `0`-terminated `i16` array.
unsafe fn id_list_slice<'a>(list: *const i16) -> &'a [i16] {
    if list.is_null() {
        return &[];
    }
    let mut len = 0usize;
    // SAFETY: Caller guarantees `list` is `0`-terminated.
    unsafe {
        while *list.add(len) != 0 {
            len += 1;
        }
        core::slice::from_raw_parts(list, len)
    }
}

/// Allocate a `0`-terminated native `i16` ID list from a Rust slice.
/// Returns null if `ids` is empty and `allow_empty` is false.
unsafe fn alloc_id_list(ids: &[i16], allow_empty: bool) -> *mut i16 {
    if ids.is_empty() && !allow_empty {
        return ptr::null_mut();
    }
    // SAFETY: Native allocator returns a valid allocation of `(ids.len() + 1) * 2` bytes.
    unsafe {
        let output =
            crate::allocation::xmalloc((ids.len() + 1) * mem::size_of::<i16>()).cast::<i16>();
        if !ids.is_empty() {
            ptr::copy_nonoverlapping(ids.as_ptr(), output, ids.len());
        }
        *output.add(ids.len()) = 0;
        output
    }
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

/// Copy `source` into `buf` as ASCII-uppercase with a trailing NUL terminator,
/// returning the uppercase byte slice (without the trailing NUL).
fn uppercase_into<'a>(buf: &'a mut Vec<u8>, source: &[u8]) -> &'a [u8] {
    buf.clear();
    buf.reserve(source.len() + 1);
    buf.extend(source.iter().map(u8::to_ascii_uppercase));
    buf.push(0);
    &buf[..source.len()]
}

unsafe fn find_cluster_id_slice(block: *mut SynBlock, name: &[u8]) -> i32 {
    // SAFETY: `block` is a live `SynBlock` whose `clusters` GArray holds `SynCluster` entries.
    unsafe {
        let mut index = (*block).clusters.len;
        while index > 0 {
            index -= 1;
            let candidate = (*cluster(block, index)).upper;
            if !candidate.is_null() {
                let candidate_bytes = std::ffi::CStr::from_ptr(candidate.cast()).to_bytes();
                if slice_eq_ascii_upper(name, candidate_bytes) {
                    return index + 23000;
                }
            }
        }
        0
    }
}

unsafe fn syn_combine_list_slice(first: *mut *mut i16, second: &[i16], operation: i32) {
    // SAFETY: `first` points to a nullable `0`-terminated native `i16` list owned by syntax state.
    unsafe {
        if (*first).is_null() || operation == 1 {
            if operation == 1 {
                crate::allocation::xfree((*first).cast());
            }
            if operation == 1 || operation == 2 {
                *first = alloc_id_list(second, false);
            }
            return;
        }
        let merged = merge_id_lists(id_list_slice(*first), second, operation == 2);
        let output = alloc_id_list(&merged, false);
        crate::allocation::xfree((*first).cast());
        *first = output;
    }
}

unsafe fn syn_combine_list(
    _h: &SyntaxHost,
    first: *mut *mut i16,
    second: *mut *mut i16,
    operation: i32,
) {
    // SAFETY: `first` and `second` point to nullable `0`-terminated native `i16` lists.
    unsafe {
        if (*second).is_null() {
            return;
        }
        if (*first).is_null() || operation == 1 {
            if operation == 1 {
                crate::allocation::xfree((*first).cast());
            }
            if operation == 1 || operation == 2 {
                *first = *second;
            } else {
                crate::allocation::xfree((*second).cast());
            }
            return;
        }
        let merged = merge_id_lists(
            id_list_slice(*first),
            id_list_slice(*second),
            operation == 2,
        );
        let output = alloc_id_list(&merged, false);
        crate::allocation::xfree((*first).cast());
        crate::allocation::xfree((*second).cast());
        *first = output;
    }
}
export!(reovim_syn_combine_list,syn_combine_list,(first:*mut *mut i16,second:*mut *mut i16,operation:i32)->());
unsafe fn syn_incl_toplevel(h: &SyntaxHost, id: i32, flags: *mut i32) {
    // SAFETY: `flags` is a valid writable flag slot and `window_block(h)` is live.
    unsafe {
        if *flags & 1 != 0 || (*window_block(h)).topgroup == 0 {
            return;
        }
        *flags |= 1 | 0x80000;
        if (*window_block(h)).topgroup >= 23000 {
            let index = (*window_block(h)).topgroup - 23000;
            syn_combine_list_slice(
                ptr::addr_of_mut!((*cluster(window_block(h), index)).list),
                &[id as i16],
                2,
            );
        }
    }
}
export!(reovim_syn_incl_toplevel,syn_incl_toplevel,(id:i32,flags:*mut i32)->());
unsafe fn syn_scl_name2id(h: &SyntaxHost, name: *mut u8) -> i32 {
    // SAFETY: `name` is a valid NUL-terminated cluster name and `window_block(h)` is live.
    unsafe {
        let bytes = std::ffi::CStr::from_ptr(name.cast()).to_bytes();
        find_cluster_id_slice(window_block(h), bytes)
    }
}
export!(reovim_syn_scl_name2id,syn_scl_name2id,(name:*mut u8)->i32);
unsafe fn syn_scl_namen2id(h: &SyntaxHost, name: *mut u8, length: i32) -> i32 {
    // SAFETY: `name` has at least `length` readable bytes and `window_block(h)` is live.
    unsafe {
        let bytes = core::slice::from_raw_parts(name, length.max(0) as usize);
        find_cluster_id_slice(window_block(h), bytes)
    }
}
export!(reovim_syn_scl_namen2id,syn_scl_namen2id,(name:*mut u8,length:i32)->i32);
unsafe fn syn_check_cluster(h: &SyntaxHost, name: *mut u8, length: i32) -> i32 {
    // SAFETY: `name` has at least `length` readable bytes and `window_block(h)` is live.
    unsafe {
        let len = length.max(0) as usize;
        let bytes = core::slice::from_raw_parts(name, len);
        let id = find_cluster_id_slice(window_block(h), bytes);
        if id == 0 {
            let owned = h.strndup(name, len);
            syn_add_cluster(h, owned)
        } else {
            id
        }
    }
}
export!(reovim_syn_check_cluster,syn_check_cluster,(name:*mut u8,length:i32)->i32);
unsafe fn syn_add_cluster(h: &SyntaxHost, name: *mut u8) -> i32 {
    // SAFETY: `syn_add_cluster` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if (*window_block(h)).clusters.data.is_null() {
            (*window_block(h)).clusters.itemsize = mem::size_of::<SynCluster>() as i32;
            garray::reovim_ga_set_growsize(
                h.array(),
                ptr::addr_of_mut!((*window_block(h)).clusters),
                10,
            );
        }
        let length = (*window_block(h)).clusters.len;
        if length >= 32767 - 23000 {
            h.message(0);
            crate::allocation::xfree(name.cast());
            return 0;
        }
        garray::grow(h.array(), ptr::addr_of_mut!((*window_block(h)).clusters), 1);
        let entry = cluster(window_block(h), (*window_block(h)).clusters.len);
        (*window_block(h)).clusters.len += 1;
        ptr::write_bytes(entry, 0, 1);
        (*entry).name = name;
        (*entry).upper = h.strdup_up(name);
        (*entry).list = ptr::null_mut();
        // STRICMP in C: ASCII case only, not the UTF-8 folding of strcmp_ic.
        let bytes = std::ffi::CStr::from_ptr(name.cast()).to_bytes();
        if bytes.eq_ignore_ascii_case(b"Spell") {
            (*window_block(h)).spell_cluster = length + 23000;
        }
        if bytes.eq_ignore_ascii_case(b"NoSpell") {
            (*window_block(h)).nospell_cluster = length + 23000;
        }
        length + 23000
    }
}
export!(reovim_syn_add_cluster,syn_add_cluster,(name:*mut u8)->i32);
unsafe fn get_group_name(_h: &SyntaxHost, arg: *mut u8, end: *mut *mut u8) -> *mut u8 {
    // SAFETY: `get_group_name` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut p = arg;
        while *p != 0 && *p != b' ' && *p != b'\t' {
            p = p.add(1);
        }
        *end = p;
        while *p == b' ' || *p == b'\t' {
            p = p.add(1);
        }
        if *arg == 0 || *arg == b'\n' || *arg == b'|' || *arg == b'"' || *p == 0 {
            ptr::null_mut()
        } else {
            p
        }
    }
}
export!(reovim_get_group_name,get_group_name,(arg:*mut u8,end:*mut *mut u8)->*mut u8);
unsafe fn syn_clear_time(_h: &SyntaxHost, time: *mut SynTime) {
    // SAFETY: `syn_clear_time` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        (*time).total = 0;
        (*time).slowest = 0;
        (*time).count = 0;
        (*time).matched = 0;
    }
}
export!(reovim_syn_clear_time,syn_clear_time,(time:*mut SynTime)->());
unsafe fn syntime_clear(h: &SyntaxHost) {
    // SAFETY: `syntime_clear` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if !syntax_present(h, *h.curwin()) {
            h.message(1);
            return;
        }
        for i in 0..(*window_block(h)).patterns.len {
            syn_clear_time(
                h,
                ptr::addr_of_mut!((*block_pattern(window_block(h), i)).time),
            );
        }
    }
}
export!(reovim_syntime_clear,syntime_clear,()->());
#[repr(C)]
pub struct TimeEntry {
    total: u64,
    count: i32,
    matched: i32,
    slowest: u64,
    average: u64,
    id: i32,
    pattern: *mut u8,
}
unsafe fn syn_compare_syntime(_h: &SyntaxHost, a: *const c_void, b: *const c_void) -> i32 {
    // SAFETY: `syn_compare_syntime` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let a = (*a.cast::<TimeEntry>()).total;
        let b = (*b.cast::<TimeEntry>()).total;
        if a == b {
            0
        } else if (b.wrapping_sub(a) as i64) < 0 {
            -1
        } else {
            1
        }
    }
}
export!(reovim_syn_compare_syntime,syn_compare_syntime,(a:*const c_void,b:*const c_void)->i32);
unsafe fn get_syntime_arg(_h: &SyntaxHost, _xp: *mut c_void, index: i32) -> *mut u8 {
    match index {
        0 => c"on".as_ptr().cast_mut().cast(),
        1 => c"off".as_ptr().cast_mut().cast(),
        2 => c"clear".as_ptr().cast_mut().cast(),
        3 => c"report".as_ptr().cast_mut().cast(),
        _ => ptr::null_mut(),
    }
}
export!(entry "get_syntime_arg", entry_get_syntime_arg, reovim_get_syntime_arg, get_syntime_arg,(_xp:*mut c_void,index:i32)->*mut u8);
unsafe fn syn_get_sub_char(h: &SyntaxHost) -> i32 {
    // SAFETY: `syn_get_sub_char` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { (*h.runtime_state()).current_sub_char }
}
export!(entry "syn_get_sub_char", entry_syn_get_sub_char, reovim_syn_get_sub_char, syn_get_sub_char,()->i32);
unsafe fn skipwhite(mut p: *mut u8) -> *mut u8 {
    // SAFETY: `skipwhite` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        while *p == b' ' || *p == b'\t' {
            p = p.add(1);
        }
        p
    }
}
unsafe fn skiptowhite(mut p: *mut u8) -> *mut u8 {
    // SAFETY: `skiptowhite` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        while *p != 0 && *p != b' ' && *p != b'\t' {
            p = p.add(1);
        }
        p
    }
}
fn ends_command(byte: u8) -> bool {
    matches!(byte, 0 | b'|' | b'"' | b'\n')
}
unsafe fn command_argument(h: &SyntaxHost, args: *mut c_void) -> *mut u8 {
    // SAFETY: `command_argument` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { load(args, h.ex_arg()) }
}
unsafe fn command_skipped(h: &SyntaxHost, args: *mut c_void) -> bool {
    // SAFETY: `command_skipped` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe { load::<i32>(args, h.ex_skip()) != 0 }
}
unsafe fn command_next(h: &SyntaxHost, args: *mut c_void, p: *mut u8) {
    // SAFETY: `command_next` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        *field::<*mut u8>(args, h.ex_nextcmd()) = p;
    }
}
unsafe fn token_matches(p: *const u8, length: usize, token: &[u8]) -> bool {
    // SAFETY: `token_matches` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        length == token.len() && core::slice::from_raw_parts(p, length).eq_ignore_ascii_case(token)
    }
}
unsafe fn syn_cmd_conceal(h: &SyntaxHost, args: *mut c_void, _syncing: i32) {
    // SAFETY: `syn_cmd_conceal` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let arg = command_argument(h, args);
        command_next(h, args, h.find_nextcmd(arg));
        if command_skipped(h, args) {
            return;
        }
        let end = skiptowhite(arg);
        if *arg == 0 {
            h.error(
                21,
                if (*window_block(h)).conceal != 0 {
                    c"syntax conceal on".as_ptr().cast()
                } else {
                    c"syntax conceal off".as_ptr().cast()
                },
            );
        } else if token_matches(arg, end.offset_from(arg) as usize, b"on") {
            (*window_block(h)).conceal = 1;
        } else if token_matches(arg, end.offset_from(arg) as usize, b"off") {
            (*window_block(h)).conceal = 0;
        } else {
            h.error(0, arg);
        }
    }
}
export!(reovim_syn_cmd_conceal,syn_cmd_conceal,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_cmd_case(h: &SyntaxHost, args: *mut c_void, _syncing: i32) {
    // SAFETY: `syn_cmd_case` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let arg = command_argument(h, args);
        command_next(h, args, h.find_nextcmd(arg));
        if command_skipped(h, args) {
            return;
        }
        let end = skiptowhite(arg);
        if *arg == 0 {
            h.error(
                21,
                if (*window_block(h)).ic != 0 {
                    c"syntax case ignore".as_ptr().cast()
                } else {
                    c"syntax case match".as_ptr().cast()
                },
            );
        } else if token_matches(arg, end.offset_from(arg) as usize, b"match") {
            (*window_block(h)).ic = 0;
        } else if token_matches(arg, end.offset_from(arg) as usize, b"ignore") {
            (*window_block(h)).ic = 1;
        } else {
            h.error(0, arg);
        }
    }
}
export!(reovim_syn_cmd_case,syn_cmd_case,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_cmd_foldlevel(h: &SyntaxHost, args: *mut c_void, _syncing: i32) {
    // SAFETY: `syn_cmd_foldlevel` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let arg = command_argument(h, args);
        command_next(h, args, h.find_nextcmd(arg));
        if command_skipped(h, args) {
            return;
        }
        if *arg == 0 {
            match (*window_block(h)).foldlevel {
                0 => h.error(21, c"syntax foldlevel start".as_ptr().cast()),
                1 => h.error(21, c"syntax foldlevel minimum".as_ptr().cast()),
                _ => {}
            }
            return;
        }
        let end = skiptowhite(arg);
        if token_matches(arg, end.offset_from(arg) as usize, b"start") {
            (*window_block(h)).foldlevel = 0;
        } else if token_matches(arg, end.offset_from(arg) as usize, b"minimum") {
            (*window_block(h)).foldlevel = 1;
        } else {
            h.error(0, arg);
            return;
        }
        let rest = skipwhite(end);
        if *rest != 0 {
            h.error(0, rest);
        }
    }
}
export!(reovim_syn_cmd_foldlevel,syn_cmd_foldlevel,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_cmd_spell(h: &SyntaxHost, args: *mut c_void, _syncing: i32) {
    // SAFETY: `syn_cmd_spell` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let arg = command_argument(h, args);
        command_next(h, args, h.find_nextcmd(arg));
        if command_skipped(h, args) {
            return;
        }
        let end = skiptowhite(arg);
        if *arg == 0 {
            h.error(
                21,
                match (*window_block(h)).spell {
                    1 => c"syntax spell toplevel".as_ptr().cast(),
                    2 => c"syntax spell notoplevel".as_ptr().cast(),
                    _ => c"syntax spell default".as_ptr().cast(),
                },
            );
        } else if token_matches(arg, end.offset_from(arg) as usize, b"toplevel") {
            (*window_block(h)).spell = 1;
        } else if token_matches(arg, end.offset_from(arg) as usize, b"notoplevel") {
            (*window_block(h)).spell = 2;
        } else if token_matches(arg, end.offset_from(arg) as usize, b"default") {
            (*window_block(h)).spell = 0;
        } else {
            h.error(0, arg);
            return;
        }
        reovim_syntax_redraw(*h.curwin(), 40);
    }
}
export!(reovim_syn_cmd_spell,syn_cmd_spell,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_cmd_iskeyword(h: &SyntaxHost, args: *mut c_void, _syncing: i32) {
    // SAFETY: `syn_cmd_iskeyword` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if command_skipped(h, args) {
            return;
        }
        let arg = skipwhite(command_argument(h, args));
        if *arg == 0 {
            h.puts(c"\n".as_ptr().cast());
            let option = load::<*mut u8>(window_block(h).cast(), h.block_isk());
            if option != empty_option(h) {
                h.puts(c"syntax iskeyword ".as_ptr().cast());
                h.outtrans(option);
            } else {
                h.keyword_query();
            }
        } else {
            // Original prefix match accepts any argument beginning with 'clear'.
            let length = std::ffi::CStr::from_ptr(arg.cast()).count_bytes();
            if length >= 5 && token_matches(arg, 5, b"clear") {
                ptr::copy(
                    field::<u8>(*h.curbuf(), h.buf_chartab()),
                    field::<u8>(window_block(h).cast(), h.block_chartab()),
                    32,
                );
                h.clear_option(field(window_block(h).cast(), h.block_isk()));
            } else {
                let mut saved = mem::MaybeUninit::<[u8; 32]>::uninit();
                ptr::copy(
                    field::<u8>(*h.curbuf(), h.buf_chartab()),
                    saved.as_mut_ptr().cast(),
                    32,
                );
                let option = load::<*mut u8>(*h.curbuf(), h.buf_isk());
                *field::<*mut u8>(*h.curbuf(), h.buf_isk()) = h.duplicate(arg);
                h.init_chartab(*h.curbuf(), false);
                ptr::copy(
                    field::<u8>(*h.curbuf(), h.buf_chartab()),
                    field::<u8>(window_block(h).cast(), h.block_chartab()),
                    32,
                );
                ptr::copy(
                    saved.as_mut_ptr().cast::<u8>(),
                    field::<u8>(*h.curbuf(), h.buf_chartab()),
                    32,
                );
                h.clear_option(field(window_block(h).cast(), h.block_isk()));
                *field::<*mut u8>(window_block(h).cast(), h.block_isk()) =
                    load(*h.curbuf(), h.buf_isk());
                *field::<*mut u8>(*h.curbuf(), h.buf_isk()) = option;
            }
        }
        reovim_syntax_redraw(*h.curwin(), 40);
    }
}
export!(reovim_syn_cmd_iskeyword,syn_cmd_iskeyword,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_cmd_clear(h: &SyntaxHost, args: *mut c_void, syncing: i32) {
    // SAFETY: `syn_cmd_clear` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut arg = command_argument(h, args);
        command_next(h, args, h.find_nextcmd(arg));
        if command_skipped(h, args) || (*window_block(h)).topgroup != 0 {
            return;
        }
        if ends_command(*arg) {
            if syncing != 0 {
                syntax_sync_clear(h);
            } else {
                syntax_clear(h, window_block(h));
                if window_block(h)
                    == field::<SynBlock>(load(*h.curwin(), h.win_buffer()), h.buf_s())
                {
                    h.unlet(c"b:current_syntax".as_ptr().cast(), 16, true);
                }
                h.unlet(c"w:current_syntax".as_ptr().cast(), 16, true);
            }
        } else {
            while !ends_command(*arg) {
                let end = skiptowhite(arg);
                if *arg == b'@' {
                    let id = syn_scl_namen2id(h, arg.add(1), end.offset_from(arg) as i32 - 1);
                    if id == 0 {
                        h.error(1, arg);
                        break;
                    }
                    let entry = cluster(window_block(h), id - 23000);
                    crate::allocation::xfree((*entry).list.cast());
                    (*entry).list = ptr::null_mut();
                } else {
                    let id = reovim_syntax_group_id(arg, end.offset_from(arg) as usize);
                    if id == 0 {
                        h.error(3, arg);
                        break;
                    }
                    syn_clear_one(h, id, syncing != 0);
                }
                arg = skipwhite(end);
            }
        }
        reovim_syntax_redraw_buffer(35);
        syn_stack_free_all(h, window_block(h));
    }
}
export!(reovim_syn_cmd_clear,syn_cmd_clear,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_cmd_reset(h: &SyntaxHost, args: *mut c_void, _syncing: i32) {
    // SAFETY: `syn_cmd_reset` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        command_next(h, args, h.check_nextcmd(command_argument(h, args)));
        if !command_skipped(h, args) {
            reovim_syntax_init_highlight(true, true);
        }
    }
}
export!(reovim_syn_cmd_reset,syn_cmd_reset,(args:*mut c_void,syncing:i32)->());
unsafe fn puts_translated(h: &SyntaxHost, text: *const u8) {
    // SAFETY: `puts_translated` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        h.puts(h.translate(text));
    }
}
unsafe fn syn_lines_msg(h: &SyntaxHost) {
    // SAFETY: `syn_lines_msg` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if (*window_block(h)).sync_maxlines > 0 || (*window_block(h)).sync_minlines > 0 {
            h.puts(c"; ".as_ptr().cast());
            if (*window_block(h)).sync_minlines == i32::MAX {
                puts_translated(h, c"from the first line".as_ptr().cast());
            } else {
                if (*window_block(h)).sync_minlines > 0 {
                    puts_translated(h, c"minimal ".as_ptr().cast());
                    h.outnum((*window_block(h)).sync_minlines);
                    if (*window_block(h)).sync_maxlines != 0 {
                        h.puts(c", ".as_ptr().cast());
                    }
                }
                if (*window_block(h)).sync_maxlines > 0 {
                    puts_translated(h, c"maximal ".as_ptr().cast());
                    h.outnum((*window_block(h)).sync_maxlines);
                }
                puts_translated(h, c" lines before top line".as_ptr().cast());
            }
        }
    }
}
export!(reovim_syn_lines_msg,syn_lines_msg,()->());
unsafe fn syn_match_msg(h: &SyntaxHost) {
    // SAFETY: `syn_match_msg` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if (*window_block(h)).sync_linebreaks > 0 {
            puts_translated(h, c"; match ".as_ptr().cast());
            h.outnum((*window_block(h)).sync_linebreaks);
            puts_translated(h, c" line breaks".as_ptr().cast());
        }
    }
}
export!(reovim_syn_match_msg,syn_match_msg,()->());
#[repr(C)]
pub struct KeyValue {
    key: i32,
    value: *mut u8,
    length: usize,
}
unsafe fn syn_list_flags(
    h: &SyntaxHost,
    list: *mut KeyValue,
    count: usize,
    flags: i32,
    hl_id: i32,
) {
    // SAFETY: `syn_list_flags` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        for i in 0..count {
            let entry = list.add(i);
            if flags & (*entry).key != 0 {
                h.puts_hl((*entry).value, hl_id, false);
                h.putchar(i32::from(b' '));
            }
        }
    }
}
export!(reovim_syn_list_flags,syn_list_flags,(list:*mut KeyValue,count:usize,flags:i32,hl_id:i32)->());
unsafe fn put_id_list(h: &SyntaxHost, name: *const u8, mut list: *const i16, hl_id: i32) {
    // SAFETY: `put_id_list` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        h.puts_hl(name, hl_id, false);
        h.putchar(i32::from(b'='));
        while *list != 0 {
            let id = i32::from(*list);
            if (20000..21000).contains(&id) {
                h.puts(if *list.add(1) != 0 {
                    c"ALLBUT".as_ptr().cast()
                } else {
                    c"ALL".as_ptr().cast()
                });
            } else if (21000..22000).contains(&id) {
                h.puts(c"TOP".as_ptr().cast());
            } else if (22000..23000).contains(&id) {
                h.puts(c"CONTAINED".as_ptr().cast());
            } else if id >= 23000 {
                h.putchar(i32::from(b'@'));
                h.outtrans((*cluster(window_block(h), id - 23000)).name);
            } else {
                h.outtrans(reovim_syntax_group_name(id - 1));
            }
            if *list.add(1) != 0 {
                h.putchar(i32::from(b','));
            }
            list = list.add(1);
        }
        h.putchar(i32::from(b' '));
    }
}
export!(reovim_put_id_list,put_id_list,(name:*const u8,list:*const i16,hl_id:i32)->());
unsafe fn syn_list_cluster(h: &SyntaxHost, index: i32) {
    // SAFETY: `syn_list_cluster` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut end_column = 15;
        h.putchar(i32::from(b'\n'));
        h.outtrans((*cluster(window_block(h), index)).name);
        if *h.msg_col() >= end_column {
            end_column = *h.msg_col() + 1;
        }
        if *h.columns() <= end_column {
            end_column = *h.columns() - 1;
        }
        h.advance_col(end_column);
        let list = (*cluster(window_block(h), index)).list;
        if !list.is_null() {
            put_id_list(h, c"cluster".as_ptr().cast(), list, h.directory_highlight());
        } else {
            h.puts_hl(c"cluster".as_ptr().cast(), h.directory_highlight(), false);
            h.puts(c"=NONE".as_ptr().cast());
        }
    }
}
export!(reovim_syn_list_cluster,syn_list_cluster,(index:i32)->());
unsafe fn put_pattern(
    h: &SyntaxHost,
    name: *const u8,
    delimiter: i32,
    pat: *const SynPattern,
    hl_id: i32,
) {
    // SAFETY: `put_pattern` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if h.last_matchgroup() != i32::from((*pat).match_id) {
            h.set_last_matchgroup(i32::from((*pat).match_id));
            h.puts_hl(c"matchgroup".as_ptr().cast(), hl_id, false);
            h.putchar(i32::from(b'='));
            h.outtrans(if h.last_matchgroup() == 0 {
                c"NONE".as_ptr().cast_mut().cast()
            } else {
                reovim_syntax_group_name(h.last_matchgroup() - 1)
            });
            h.putchar(i32::from(b' '));
        }
        h.puts_hl(name, hl_id, false);
        h.putchar(delimiter);
        let separators = b"/+=-#@\"|'^&";
        let mut index = 0;
        while std::ffi::CStr::from_ptr((*pat).pattern.cast())
            .to_bytes()
            .contains(&separators[index])
        {
            index += 1;
            if index == separators.len() {
                index = 0;
                break;
            }
        }
        h.putchar(i32::from(separators[index]));
        h.outtrans((*pat).pattern);
        h.putchar(i32::from(separators[index]));
        let names = [c"ms=", c"me=", c"hs=", c"he=", c"rs=", c"re=", c"lc="];
        let mut first = true;
        for (i, name) in names.iter().enumerate() {
            let mask = 1 << i;
            if i32::from((*pat).off_flags) & (mask + (mask << 7)) == 0 {
                continue;
            }
            if !first {
                h.putchar(i32::from(b','));
            }
            h.puts(name.as_ptr().cast());
            let n = (*pat).offsets[i];
            if i != 6 {
                h.putchar(i32::from(if i32::from((*pat).off_flags) & mask != 0 {
                    b's'
                } else {
                    b'e'
                }));
                if n > 0 {
                    h.putchar(i32::from(b'+'));
                }
            }
            if n != 0 || i == 6 {
                h.outnum(n);
            }
            first = false;
        }
        h.putchar(i32::from(b' '));
    }
}
export!(reovim_put_pattern,put_pattern,(name:*const u8,delimiter:i32,pat:*const SynPattern,hl_id:i32)->());
#[allow(clippy::too_many_arguments)]
unsafe fn find_endpos(
    h: &SyntaxHost,
    mut index: i32,
    start: *mut Pos,
    match_end: *mut Pos,
    highlight_end: *mut Pos,
    flags: *mut i32,
    end_end: *mut Pos,
    end_index: *mut i32,
    start_ext: *mut ExtMatch,
) {
    // SAFETY: `find_endpos` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if index < 0 {
            return;
        }
        if (*pattern(h, index)).kind != 2 {
            *highlight_end = *start;
            return;
        }
        while (*pattern(h, index)).kind == 2 {
            index += 1;
        }
        let skip = if (*pattern(h, index)).kind == 4 {
            let p = pattern(h, index);
            index += 1;
            p
        } else {
            ptr::null_mut()
        };
        crate::regex::reovim_unref_extmatch(*(*h.regex()).ext_in(), h.regex());
        *(*h.regex()).ext_in() = crate::regex::reovim_ref_extmatch(start_ext, h.regex());
        let mut column = (*start).col;
        let first_end = index;
        let mut best_storage = mem::MaybeUninit::<crate::regex::MultiMatch>::uninit();
        let best = best_storage.as_mut_ptr();
        (*best).start[0].col = 0;
        let mut m_storage = mem::MaybeUninit::<crate::regex::MultiMatch>::uninit();
        let m = m_storage.as_mut_ptr();
        let mut table = mem::MaybeUninit::<[u8; 32]>::uninit();
        save_chartab(h, table.as_mut_ptr().cast());
        let mut had_match = false;
        loop {
            let mut best_index = -1;
            index = first_end;
            while index < (*(*h.runtime_state()).syn_block).patterns.len {
                let pat = pattern(h, index);
                if (*pat).kind != 3 {
                    break;
                }
                let leading = (column - (*pat).offsets[6]).max(0);
                (*m).ic = (*pat).ic;
                (*m).prog = (*pat).prog.cast();
                let matched =
                    syn_regexec(h, m, (*start).line, leading, ptr::addr_of_mut!((*pat).time));
                (*pat).prog = (*m).prog.cast();
                if matched && (best_index == -1 || (*m).start[0].col < (*best).start[0].col) {
                    best_index = index;
                    (*best).start[0] = (*m).start[0];
                    (*best).end[0] = (*m).end[0];
                }
                index += 1;
            }
            if best_index == -1 {
                break;
            }
            if !skip.is_null() {
                let leading = (column - (*skip).offsets[6]).max(0);
                (*m).ic = (*skip).ic;
                (*m).prog = (*skip).prog.cast();
                let matched = syn_regexec(
                    h,
                    m,
                    (*start).line,
                    leading,
                    ptr::addr_of_mut!((*skip).time),
                );
                (*skip).prog = (*m).prog.cast();
                if matched && (*m).start[0].col <= (*best).start[0].col {
                    let mut pos = mem::MaybeUninit::<Pos>::uninit();
                    syn_add_end_off(h, pos.as_mut_ptr(), m, skip, 1, 1);
                    let pos = pos.assume_init();
                    if pos.line > (*start).line {
                        break;
                    }
                    let len = h.line_len((*h.runtime_state()).syn_buf, (*start).line);
                    if pos.col <= column {
                        column += 1;
                    } else if pos.col <= (*m).end[0].col {
                        column = pos.col;
                    } else {
                        column = (*m).end[0].col;
                        while column < len && column < pos.col {
                            column += 1;
                        }
                    }
                    if column >= len {
                        break;
                    }
                    continue;
                }
            }
            let pat = pattern(h, best_index);
            syn_add_end_off(h, match_end, best, pat, 1, 1);
            if (*match_end).line == (*start).line && (*match_end).col < (*start).col {
                (*match_end).col = (*start).col;
            }
            syn_add_end_off(h, end_end, best, pat, 3, 1);
            if (*end_end).line == (*start).line && (*end_end).col < (*start).col {
                (*end_end).col = (*start).col;
            }
            limit_pos(h, end_end, match_end);
            if (*pat).match_id != (*pat).syn.id && (*pat).match_id != 0 {
                *end_index = best_index;
                *highlight_end = if i32::from((*pat).off_flags) & (1 << (5 + 7)) != 0 {
                    (*best).end[0]
                } else {
                    (*best).start[0]
                };
                (*highlight_end).col += (*pat).offsets[5];
                if (*highlight_end).line == (*start).line && (*highlight_end).col < (*start).col {
                    (*highlight_end).col = (*start).col;
                }
                limit_pos(h, highlight_end, match_end);
                *match_end = *highlight_end;
            } else {
                *end_index = 0;
                *highlight_end = *end_end;
            }
            *flags = (*pat).flags;
            had_match = true;
            break;
        }
        if !had_match {
            (*match_end).line = 0;
        }
        restore_chartab(h, table.as_mut_ptr().cast());
        crate::regex::reovim_unref_extmatch(*(*h.regex()).ext_in(), h.regex());
        *(*h.regex()).ext_in() = ptr::null_mut();
    }
}
export!(reovim_find_endpos,find_endpos,(index:i32,start:*mut Pos,match_end:*mut Pos,highlight_end:*mut Pos,flags:*mut i32,end_end:*mut Pos,end_index:*mut i32,start_ext:*mut ExtMatch)->());
unsafe fn syn_list_keywords(
    h: &SyntaxHost,
    id: i32,
    table: *const HashTable,
    mut did_header: bool,
    hl_id: i32,
) -> bool {
    // SAFETY: `syn_list_keywords` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut previous_contained = 0;
        let mut previous_next: *const i16 = ptr::null();
        let mut previous_containedin: *const i16 = ptr::null();
        let mut previous_skipnl = 0;
        let mut previous_skipwhite = 0;
        let mut previous_skipempty = 0;
        let mut remaining = (*table).used;
        let mut slot = (*table).array;
        while remaining > 0 && !*h.got_int() {
            if empty_hash(h, slot) {
                slot = slot.add(1);
                continue;
            }
            remaining -= 1;
            let mut entry = keyword((*slot).key);
            while !entry.is_null() && !*h.got_int() {
                if i32::from((*entry).syn.id) == id {
                    let force_newline = previous_contained != (*entry).flags & 1
                        || previous_skipnl != (*entry).flags & 0x80
                        || previous_skipwhite != (*entry).flags & 0x100
                        || previous_skipempty != (*entry).flags & 0x200
                        || previous_containedin != (*entry).syn.cont_in_list
                        || previous_next != (*entry).next_list;
                    let outlen = if force_newline {
                        0
                    } else {
                        std::ffi::CStr::from_ptr(ptr::addr_of!((*entry).name).cast()).count_bytes()
                            as i32
                    };
                    if reovim_syntax_list_header(did_header, outlen, id, force_newline) {
                        previous_contained = 0;
                        previous_next = ptr::null();
                        previous_containedin = ptr::null();
                        previous_skipnl = 0;
                        previous_skipwhite = 0;
                        previous_skipempty = 0;
                    }
                    did_header = true;
                    if previous_contained != (*entry).flags & 1 {
                        h.puts_hl(c"contained".as_ptr().cast(), hl_id, false);
                        h.putchar(32);
                        previous_contained = (*entry).flags & 1;
                    }
                    if (*entry).syn.cont_in_list != previous_containedin.cast_mut() {
                        put_id_list(
                            h,
                            c"containedin".as_ptr().cast(),
                            (*entry).syn.cont_in_list,
                            hl_id,
                        );
                        h.putchar(32);
                        previous_containedin = (*entry).syn.cont_in_list;
                    }
                    if (*entry).next_list != previous_next.cast_mut() {
                        put_id_list(h, c"nextgroup".as_ptr().cast(), (*entry).next_list, hl_id);
                        h.putchar(32);
                        previous_next = (*entry).next_list;
                        if (*entry).flags & 0x80 != 0 {
                            h.puts_hl(c"skipnl".as_ptr().cast(), hl_id, false);
                            h.putchar(32);
                            previous_skipnl = (*entry).flags & 0x80;
                        }
                        if (*entry).flags & 0x100 != 0 {
                            h.puts_hl(c"skipwhite".as_ptr().cast(), hl_id, false);
                            h.putchar(32);
                            previous_skipwhite = (*entry).flags & 0x100;
                        }
                        if (*entry).flags & 0x200 != 0 {
                            h.puts_hl(c"skipempty".as_ptr().cast(), hl_id, false);
                            h.putchar(32);
                            previous_skipempty = (*entry).flags & 0x200;
                        }
                    }
                    h.outtrans(ptr::addr_of!((*entry).name).cast());
                }
                entry = (*entry).next;
            }
            slot = slot.add(1);
        }
        did_header
    }
}
export!(reovim_syn_list_keywords,syn_list_keywords,(id:i32,table:*const HashTable,did_header:bool,hl_id:i32)->bool);
unsafe fn syn_list_one(h: &SyntaxHost, id: i32, syncing: bool, link_only: bool) {
    // SAFETY: `syn_list_one` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut did_header = false;
        let hl_id = h.directory_highlight();
        if !syncing {
            did_header = syn_list_keywords(
                h,
                id,
                ptr::addr_of!((*window_block(h)).keywords),
                false,
                hl_id,
            );
            did_header = syn_list_keywords(
                h,
                id,
                ptr::addr_of!((*window_block(h)).keywords_ic),
                did_header,
                hl_id,
            );
        }
        let mut index = 0;
        while index < (*window_block(h)).patterns.len && !*h.got_int() {
            let pat = block_pattern(window_block(h), index);
            if i32::from((*pat).syn.id) != id || (*pat).syncing != syncing {
                index += 1;
                continue;
            }
            reovim_syntax_list_header(did_header, 0, id, true);
            did_header = true;
            h.set_last_matchgroup(0);
            if (*pat).kind == 1 {
                put_pattern(h, c"match".as_ptr().cast(), 32, pat, hl_id);
                h.putchar(32);
            } else if (*pat).kind == 2 {
                while (*block_pattern(window_block(h), index)).kind == 2 {
                    put_pattern(
                        h,
                        c"start".as_ptr().cast(),
                        61,
                        block_pattern(window_block(h), index),
                        hl_id,
                    );
                    index += 1;
                }
                if (*block_pattern(window_block(h), index)).kind == 4 {
                    put_pattern(
                        h,
                        c"skip".as_ptr().cast(),
                        61,
                        block_pattern(window_block(h), index),
                        hl_id,
                    );
                    index += 1;
                }
                while index < (*window_block(h)).patterns.len
                    && (*block_pattern(window_block(h), index)).kind == 3
                {
                    put_pattern(
                        h,
                        c"end".as_ptr().cast(),
                        61,
                        block_pattern(window_block(h), index),
                        hl_id,
                    );
                    index += 1;
                }
                index -= 1;
                h.putchar(32);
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
                if (*pat).flags & flag != 0 {
                    h.puts_hl(name.as_ptr().cast(), hl_id, false);
                    h.putchar(32);
                }
            }
            if !(*pat).cont_list.is_null() {
                put_id_list(h, c"contains".as_ptr().cast(), (*pat).cont_list, hl_id);
            }
            if !(*pat).syn.cont_in_list.is_null() {
                put_id_list(
                    h,
                    c"containedin".as_ptr().cast(),
                    (*pat).syn.cont_in_list,
                    hl_id,
                );
            }
            if !(*pat).next_list.is_null() {
                put_id_list(h, c"nextgroup".as_ptr().cast(), (*pat).next_list, hl_id);
                for (flag, name) in [
                    (0x100, c"skipwhite"),
                    (0x80, c"skipnl"),
                    (0x200, c"skipempty"),
                ] {
                    if (*pat).flags & flag != 0 {
                        h.puts_hl(name.as_ptr().cast(), hl_id, false);
                        h.putchar(32);
                    }
                }
            }
            if (*pat).flags & HL_SYNC != 0 {
                h.puts_hl(
                    if (*pat).flags & 0x10 != 0 {
                        c"grouphere".as_ptr().cast()
                    } else {
                        c"groupthere".as_ptr().cast()
                    },
                    hl_id,
                    false,
                );
                h.putchar(32);
                if (*pat).sync_idx >= 0 {
                    h.outtrans(reovim_syntax_group_name(
                        i32::from((*block_pattern(window_block(h), (*pat).sync_idx)).syn.id) - 1,
                    ));
                } else {
                    h.puts(c"NONE".as_ptr().cast());
                }
                h.putchar(32);
            }
            index += 1;
        }
        if reovim_syntax_group_link(id - 1) != 0 && (did_header || link_only) && !*h.got_int() {
            reovim_syntax_list_header(did_header, 0, id, true);
            h.puts_hl(c"links to".as_ptr().cast(), hl_id, false);
            h.putchar(32);
            h.outtrans(reovim_syntax_group_name(
                reovim_syntax_group_link(id - 1) - 1,
            ));
        }
    }
}
export!(reovim_syn_list_one,syn_list_one,(id:i32,syncing:bool,link_only:bool)->());
unsafe fn syn_cmd_list(h: &SyntaxHost, args: *mut c_void, syncing: i32) {
    // SAFETY: `syn_cmd_list` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut arg = command_argument(h, args);
        command_next(h, args, h.find_nextcmd(arg));
        if command_skipped(h, args) {
            return;
        }
        h.list_kind();
        if !syntax_present(h, *h.curwin()) {
            h.message(1);
            return;
        }
        if syncing != 0 {
            if (*window_block(h)).sync_flags & 1 != 0 {
                puts_translated(h, c"syncing on C-style comments".as_ptr().cast());
                syn_lines_msg(h);
                syn_match_msg(h);
            } else if (*window_block(h)).sync_flags & 2 != 0 {
                h.title(h.translate(c"\n--- Syntax sync items ---".as_ptr().cast()));
                if (*window_block(h)).sync_minlines > 0
                    || (*window_block(h)).sync_maxlines > 0
                    || (*window_block(h)).sync_linebreaks > 0
                {
                    puts_translated(h, c"\nsyncing on items".as_ptr().cast());
                    syn_lines_msg(h);
                    syn_match_msg(h);
                }
                let mut id = 1;
                while id <= reovim_syntax_group_count() && !*h.got_int() {
                    syn_list_one(h, id, true, false);
                    id += 1;
                }
            } else if (*window_block(h)).sync_minlines == 0 {
                puts_translated(h, c"no syncing".as_ptr().cast());
            } else {
                if (*window_block(h)).sync_minlines == i32::MAX {
                    puts_translated(h, c"syncing starts at the first line".as_ptr().cast());
                } else {
                    puts_translated(h, c"syncing starts ".as_ptr().cast());
                    h.outnum((*window_block(h)).sync_minlines);
                    puts_translated(h, c" lines before top line".as_ptr().cast());
                }
                syn_match_msg(h);
            }
            return;
        }
        h.title(h.translate(c"\n--- Syntax items ---".as_ptr().cast()));
        if ends_command(*arg) {
            let mut id = 1;
            while id <= reovim_syntax_group_count() && !*h.got_int() {
                syn_list_one(h, id, false, false);
                id += 1;
            }
            id = 0;
            while id < (*window_block(h)).clusters.len && !*h.got_int() {
                syn_list_cluster(h, id);
                id += 1;
            }
        } else {
            while !ends_command(*arg) && !*h.got_int() {
                let end = skiptowhite(arg);
                if *arg == b'@' {
                    let id = syn_scl_namen2id(h, arg.add(1), end.offset_from(arg) as i32 - 1);
                    if id == 0 {
                        h.error(2, arg);
                    } else {
                        syn_list_cluster(h, id - 23000);
                    }
                } else {
                    let id = reovim_syntax_group_id(arg, end.offset_from(arg) as usize);
                    if id == 0 {
                        h.error(3, arg);
                    } else {
                        syn_list_one(h, id, false, true);
                    }
                }
                arg = skipwhite(end);
            }
        }
        command_next(h, args, h.check_nextcmd(arg));
    }
}
export!(reovim_syn_cmd_list,syn_cmd_list,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_cmd_onoff(h: &SyntaxHost, args: *mut c_void, name: *mut u8) {
    // SAFETY: `syn_cmd_onoff` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        command_next(h, args, h.check_nextcmd(command_argument(h, args)));
        if !command_skipped(h, args) {
            h.set_did_syntax_onoff(true);
            let mut command = mem::MaybeUninit::<[u8; 100]>::uninit();
            let p = command.as_mut_ptr().cast::<u8>();
            ptr::copy_nonoverlapping(c"so ".as_ptr().cast::<u8>(), p, 4);
            h.format_source(p.add(3), 97, name);
            h.command(p);
        }
    }
}
export!(reovim_syn_cmd_onoff,syn_cmd_onoff,(args:*mut c_void,name:*mut u8)->());
unsafe fn syn_cmd_on(h: &SyntaxHost, args: *mut c_void, _syncing: i32) {
    // SAFETY: `syn_cmd_on` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        syn_cmd_onoff(h, args, c"syntax".as_ptr().cast_mut().cast());
    }
}
export!(reovim_syn_cmd_on,syn_cmd_on,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_cmd_off(h: &SyntaxHost, args: *mut c_void, _syncing: i32) {
    // SAFETY: `syn_cmd_off` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        syn_cmd_onoff(h, args, c"nosyntax".as_ptr().cast_mut().cast());
    }
}
export!(reovim_syn_cmd_off,syn_cmd_off,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_cmd_manual(h: &SyntaxHost, args: *mut c_void, _syncing: i32) {
    // SAFETY: `syn_cmd_manual` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        syn_cmd_onoff(h, args, c"manual".as_ptr().cast_mut().cast());
    }
}
export!(reovim_syn_cmd_manual,syn_cmd_manual,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_maybe_enable(h: &SyntaxHost) {
    // SAFETY: `syn_maybe_enable` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if !h.did_syntax_onoff() {
            let mut storage = mem::MaybeUninit::<[usize; 128]>::uninit();
            let args = storage.as_mut_ptr().cast::<c_void>();
            *field::<*mut u8>(args, h.ex_arg()) = c"".as_ptr().cast_mut().cast();
            *field::<i32>(args, h.ex_skip()) = 0;
            syn_cmd_on(h, args, 0);
        }
    }
}
export!(entry "syn_maybe_enable", entry_syn_maybe_enable, reovim_syn_maybe_enable, syn_maybe_enable,()->());
unsafe fn ex_syntax(h: &SyntaxHost, args: *mut c_void) {
    // SAFETY: `ex_syntax` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let arg = command_argument(h, args);
        h.set_syn_cmdlinep(load(args, h.ex_cmdlinep()));
        let mut end = arg;
        while (*end).is_ascii_alphabetic() {
            end = end.add(1);
        }
        let name = h.strndup(arg, end.offset_from(arg) as usize);
        if command_skipped(h, args) {
            *h.emsg_skip() += 1;
        }
        let mut i = 0;
        while i < reovim_syntax_subcommand_count() {
            if std::ffi::CStr::from_ptr(name.cast()).to_bytes()
                == std::ffi::CStr::from_ptr(reovim_syntax_subcommand_name(i).cast()).to_bytes()
            {
                *field::<*mut u8>(args, h.ex_arg()) = skipwhite(end);
                reovim_syntax_subcommand_call(i, args, 0);
                break;
            }
            i += 1;
        }
        if i == reovim_syntax_subcommand_count() {
            h.error(4, name);
        }
        crate::allocation::xfree(name.cast());
        if command_skipped(h, args) {
            *h.emsg_skip() -= 1;
        }
    }
}
export!(entry "ex_syntax", entry_ex_syntax, reovim_ex_syntax, ex_syntax,(args:*mut c_void)->());
unsafe fn ex_ownsyntax(h: &SyntaxHost, args: *mut c_void) {
    // SAFETY: `ex_ownsyntax` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if window_block(h) == field::<SynBlock>(load(*h.curwin(), h.win_buffer()), h.buf_s()) {
            *field::<*mut SynBlock>(*h.curwin(), h.win_s()) =
                crate::allocation::xcalloc(1, h.block_size()).cast();
            crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*window_block(h)).keywords));
            crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*window_block(h)).keywords_ic));
            *field::<i32>(*h.curwin(), h.win_spell()) = 0;
            for offset in [
                h.block_spc(),
                h.block_spf(),
                h.block_spl(),
                h.block_spo(),
                h.block_isk(),
            ] {
                h.clear_option(field(window_block(h).cast(), offset));
            }
        }
        let mut old = h.get_var(c"b:current_syntax".as_ptr().cast());
        if !old.is_null() {
            old = h.duplicate(old);
        }
        h.syntax_event(command_argument(h, args), *h.curbuf());
        let new = h.get_var(c"b:current_syntax".as_ptr().cast());
        if !new.is_null() {
            h.set_var(c"w:current_syntax".as_ptr().cast(), new);
        }
        if old.is_null() {
            h.unlet(c"b:current_syntax".as_ptr().cast(), 16, true);
        } else {
            h.set_var(c"b:current_syntax".as_ptr().cast(), old);
            crate::allocation::xfree(old.cast());
        }
    }
}
export!(entry "ex_ownsyntax", entry_ex_ownsyntax, reovim_ex_ownsyntax, ex_ownsyntax,(args:*mut c_void)->());
unsafe fn ex_syntime(h: &SyntaxHost, args: *mut c_void) {
    // SAFETY: `ex_syntime` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let arg = command_argument(h, args);
        match std::ffi::CStr::from_ptr(arg.cast()).to_bytes() {
            b"on" => h.set_syn_time_on(true),
            b"off" => h.set_syn_time_on(false),
            b"clear" => syntime_clear(h),
            b"report" => syntime_report(h),
            _ => h.error(5, arg),
        }
    }
}
export!(entry "ex_syntime", entry_ex_syntime, reovim_ex_syntime, ex_syntime,(args:*mut c_void)->());
unsafe extern "C" fn compare_time(a: *const c_void, b: *const c_void) -> i32 {
    // SAFETY: `compare_time` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let a = (*a.cast::<TimeEntry>()).total;
        let b = (*b.cast::<TimeEntry>()).total;
        if a == b {
            0
        } else if (b.wrapping_sub(a) as i64) < 0 {
            -1
        } else {
            1
        }
    }
}
unsafe fn syntime_report(h: &SyntaxHost) {
    // SAFETY: `syntime_report` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if !syntax_present(h, *h.curwin()) {
            h.message(1);
            return;
        }
        let mut array = mem::MaybeUninit::<GArray>::uninit();
        let gap = array.as_mut_ptr();
        garray::reovim_ga_init(h.array(), gap, mem::size_of::<TimeEntry>() as i32, 50);
        let mut total = 0u64;
        let mut total_count = 0;
        for index in 0..(*window_block(h)).patterns.len {
            let pat = block_pattern(window_block(h), index);
            if (*pat).time.count > 0 {
                garray::grow(h.array(), gap, 1);
                let entry = (*gap).data.cast::<TimeEntry>().add((*gap).len as usize);
                (*gap).len += 1;
                (*entry).total = (*pat).time.total;
                total = total.wrapping_add((*pat).time.total);
                (*entry).count = (*pat).time.count;
                (*entry).matched = (*pat).time.matched;
                total_count += (*pat).time.count;
                (*entry).slowest = (*pat).time.slowest;
                (*entry).average = h.profile_divide((*pat).time.total, (*pat).time.count);
                (*entry).id = i32::from((*pat).syn.id);
                (*entry).pattern = (*pat).pattern;
            }
        }
        if (*gap).len > 1 {
            qsort(
                (*gap).data.cast(),
                (*gap).len as usize,
                mem::size_of::<TimeEntry>(),
                compare_time,
            );
        }
        h.title(
            h.translate(
                c"  TOTAL      COUNT  MATCH   SLOWEST     AVERAGE   NAME               PATTERN"
                    .as_ptr()
                    .cast(),
            ),
        );
        h.puts(c"\n".as_ptr().cast());
        let mut index = 0;
        while index < (*gap).len && !*h.got_int() {
            let entry = (*gap).data.cast::<TimeEntry>().add(index as usize);
            h.puts(h.profile_msg((*entry).total));
            h.puts(c" ".as_ptr().cast());
            h.advance_col(13);
            h.outnum((*entry).count);
            h.puts(c" ".as_ptr().cast());
            h.advance_col(20);
            h.outnum((*entry).matched);
            h.puts(c" ".as_ptr().cast());
            h.advance_col(26);
            h.puts(h.profile_msg((*entry).slowest));
            h.puts(c" ".as_ptr().cast());
            h.advance_col(38);
            h.puts(h.profile_msg((*entry).average));
            h.puts(c" ".as_ptr().cast());
            h.advance_col(50);
            h.outtrans(reovim_syntax_group_name((*entry).id - 1));
            h.puts(c" ".as_ptr().cast());
            h.advance_col(69);
            let length = if *h.columns() < 80 {
                20
            } else {
                *h.columns() - 70
            };
            let length =
                length.min(std::ffi::CStr::from_ptr((*entry).pattern.cast()).count_bytes() as i32);
            h.outtrans_len((*entry).pattern, length);
            h.puts(c"\n".as_ptr().cast());
            index += 1;
        }
        garray::clear(h.array(), gap);
        if !*h.got_int() {
            h.puts(c"\n".as_ptr().cast());
            h.puts(h.profile_msg(total));
            h.advance_col(13);
            h.outnum(total_count);
            h.puts(c"\n".as_ptr().cast());
        }
    }
}
export!(reovim_syntime_report,syntime_report,()->());

unsafe fn reset_expand_highlight(h: &SyntaxHost) {
    // SAFETY: `reset_expand_highlight` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        *include_link_ptr(h) = 0;
        *include_default_ptr(h) = 0;
        *include_none_ptr(h) = 0;
    }
}
export!(entry "reset_expand_highlight", entry_reset_expand_highlight, reovim_reset_expand_highlight, reset_expand_highlight,()->());
unsafe fn set_context_in_echohl_cmd(h: &SyntaxHost, xp: *mut c_void, arg: *const u8) {
    // SAFETY: `set_context_in_echohl_cmd` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        *field::<i32>(xp, h.xp_context()) = h.expand_highlight();
        *field::<*mut u8>(xp, h.xp_pattern()) = arg.cast_mut();
        *include_none_ptr(h) = 1;
    }
}
export!(entry "set_context_in_echohl_cmd", entry_set_context_in_echohl_cmd, reovim_set_context_in_echohl_cmd, set_context_in_echohl_cmd,(xp:*mut c_void,arg:*const u8)->());
unsafe fn prefix_case(p: *const u8, length: usize, token: &[u8]) -> bool {
    // SAFETY: `prefix_case` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        length <= token.len()
            && core::slice::from_raw_parts(p, length).eq_ignore_ascii_case(&token[..length])
    }
}
unsafe fn set_context_in_syntax_cmd(h: &SyntaxHost, xp: *mut c_void, arg: *const u8) {
    // SAFETY: `set_context_in_syntax_cmd` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        *field::<i32>(xp, h.xp_context()) = h.expand_syntax();
        h.set_expand_what(0);
        *field::<*mut u8>(xp, h.xp_pattern()) = arg.cast_mut();
        *include_link_ptr(h) = 0;
        *include_default_ptr(h) = 0;
        if *arg == 0 {
            return;
        }
        let p = skiptowhite(arg.cast_mut());
        if *p == 0 {
            return;
        }
        *field::<*mut u8>(xp, h.xp_pattern()) = skipwhite(p);
        let length = p.offset_from(arg) as usize;
        if *skiptowhite(load(xp, h.xp_pattern())) != 0 {
            *field::<i32>(xp, h.xp_context()) = h.expand_nothing();
        } else if prefix_case(arg, length, b"case") {
            h.set_expand_what(1);
        } else if prefix_case(arg, length, b"spell") {
            h.set_expand_what(2);
        } else if prefix_case(arg, length, b"sync") {
            h.set_expand_what(3);
        } else if prefix_case(arg, length, b"list") {
            if *skipwhite(p) == b'@' {
                h.set_expand_what(4);
            } else {
                *field::<i32>(xp, h.xp_context()) = h.expand_highlight();
            }
        } else if prefix_case(arg, length, b"keyword")
            || prefix_case(arg, length, b"region")
            || prefix_case(arg, length, b"match")
        {
            *field::<i32>(xp, h.xp_context()) = h.expand_highlight();
        } else {
            *field::<i32>(xp, h.xp_context()) = h.expand_nothing();
        }
    }
}
export!(entry "set_context_in_syntax_cmd", entry_set_context_in_syntax_cmd, reovim_set_context_in_syntax_cmd, set_context_in_syntax_cmd,(xp:*mut c_void,arg:*const u8)->());
unsafe fn get_syntax_name(h: &SyntaxHost, xp: *mut c_void, index: i32) -> *mut u8 {
    // SAFETY: `get_syntax_name` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        match h.expand_what() {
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
                if index < (*window_block(h)).clusters.len {
                    let source = (*cluster(window_block(h), index)).name;
                    let len = std::ffi::CStr::from_ptr(source.cast())
                        .count_bytes()
                        .min(h.xp_buf_len() - 2);
                    let output = field::<u8>(xp, h.xp_buf());
                    *output = b'@';
                    ptr::copy_nonoverlapping(source, output.add(1), len);
                    *output.add(len + 1) = 0;
                    output
                } else {
                    ptr::null_mut()
                }
            }
            _ => ptr::null_mut(),
        }
    }
}
export!(entry "get_syntax_name", entry_get_syntax_name, reovim_get_syntax_name, get_syntax_name,(xp:*mut c_void,index:i32)->*mut u8);
unsafe fn get_syn_pattern(h: &SyntaxHost, arg: *mut u8, pat: *mut SynPattern) -> *mut u8 {
    // SAFETY: `get_syn_pattern` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if arg.is_null() || *arg == 0 || *arg.add(1) == 0 || *arg.add(2) == 0 {
            return ptr::null_mut();
        }
        let mut end = crate::regex::reovim_skip_regexp_ex(
            arg.add(1),
            i32::from(*arg as i8),
            1,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            h.regex(),
        );
        if *end != *arg {
            h.error(7, arg);
            return ptr::null_mut();
        }
        (*pat).pattern = h.strndup(arg.add(1), end.offset_from(arg) as usize - 1);
        let saved = *h.cpo();
        *h.cpo() = empty_option(h);
        (*pat).prog = crate::regex::reovim_vim_regcomp((*pat).pattern, 1, h.regex()).cast();
        *h.cpo() = saved;
        if (*pat).prog.is_null() {
            return ptr::null_mut();
        }
        (*pat).ic = (*window_block(h)).ic;
        syn_clear_time(h, ptr::addr_of_mut!((*pat).time));
        end = end.add(1);
        let names = [b"ms=", b"me=", b"hs=", b"he=", b"rs=", b"re=", b"lc="];
        loop {
            let mut index = -1;
            let bytes = std::ffi::CStr::from_ptr(end.cast()).to_bytes();
            for i in (0..7).rev() {
                if bytes.starts_with(names[i]) {
                    index = i as i32;
                    break;
                }
            }
            if index < 0 {
                break;
            }
            let offset = ptr::addr_of_mut!((*pat).offsets)
                .cast::<i32>()
                .add(index as usize);
            if index != 6 {
                match *end.add(3) {
                    b's' | b'b' => {}
                    b'e' => index += 7,
                    _ => index = -1,
                }
            }
            if index < 0 {
                break;
            }
            (*pat).off_flags |= (1 << index) as i16;
            if index == 6 {
                end = end.add(3);
                *offset = h.digits(&mut end, true, 0);
                if (*pat).off_flags & 1 == 0 {
                    (*pat).off_flags |= 1;
                    (*pat).offsets[0] = *offset;
                }
            } else {
                end = end.add(4);
                if *end == b'+' {
                    end = end.add(1);
                    *offset = h.digits(&mut end, true, 0);
                } else if *end == b'-' {
                    end = end.add(1);
                    *offset = -h.digits(&mut end, true, 0);
                }
            }
            if *end != b',' {
                break;
            }
            end = end.add(1);
        }
        if !ends_command(*end) && *end != b' ' && *end != b'\t' {
            h.error(8, arg);
            return ptr::null_mut();
        }
        skipwhite(end)
    }
}
export!(reovim_get_syn_pattern,get_syn_pattern,(arg:*mut u8,pat:*mut SynPattern)->*mut u8);
unsafe fn syn_cmd_cluster(h: &SyntaxHost, args: *mut c_void, _syncing: i32) {
    // SAFETY: `syn_cmd_cluster` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let arg = command_argument(h, args);
        let mut end = ptr::null_mut();
        let mut found = false;
        command_next(h, args, h.find_nextcmd(arg));
        if command_skipped(h, args) {
            return;
        }
        let mut rest = get_group_name(h, arg, &mut end);
        if !rest.is_null() {
            let mut id = syn_check_cluster(h, arg, end.offset_from(arg) as i32);
            if id == 0 {
                return;
            }
            id -= 23000;
            loop {
                let bytes = std::ffi::CStr::from_ptr(rest.cast()).to_bytes();
                let (len, op) = if bytes.len() > 3
                    && bytes[..3].eq_ignore_ascii_case(b"add")
                    && matches!(bytes[3], b' ' | b'\t' | b'=')
                {
                    (3, 2)
                } else if bytes.len() > 6
                    && bytes[..6].eq_ignore_ascii_case(b"remove")
                    && matches!(bytes[6], b' ' | b'\t' | b'=')
                {
                    (6, 3)
                } else if bytes.len() > 8
                    && bytes[..8].eq_ignore_ascii_case(b"contains")
                    && matches!(bytes[8], b' ' | b'\t' | b'=')
                {
                    (8, 1)
                } else {
                    break;
                };
                let mut list = ptr::null_mut();
                if get_id_list(h, &mut rest, len, &mut list, command_skipped(h, args)) == 0 {
                    h.error(5, rest);
                    break;
                }
                if id >= 0 {
                    syn_combine_list(
                        h,
                        ptr::addr_of_mut!((*cluster(window_block(h), id)).list),
                        &mut list,
                        op,
                    );
                } else {
                    crate::allocation::xfree(list.cast());
                }
                found = true;
            }
            if found {
                reovim_syntax_redraw_buffer(35);
                syn_stack_free_all(h, window_block(h));
            }
        }
        if !found {
            h.plain_error(c"E400: No cluster specified".as_ptr().cast());
        }
        if rest.is_null() || !ends_command(*rest) {
            h.error(5, arg);
        }
    }
}
export!(reovim_syn_cmd_cluster,syn_cmd_cluster,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_cmd_include(h: &SyntaxHost, args: *mut c_void, _syncing: i32) {
    // SAFETY: `syn_cmd_include` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut arg = command_argument(h, args);
        let mut group = 1;
        command_next(h, args, h.find_nextcmd(arg));
        if command_skipped(h, args) {
            return;
        }
        if *arg == b'@' {
            arg = arg.add(1);
            let mut end = ptr::null_mut();
            let rest = get_group_name(h, arg, &mut end);
            if rest.is_null() {
                h.plain_error(c"E397: Filename required".as_ptr().cast());
                return;
            }
            group = syn_check_cluster(h, arg, end.offset_from(arg) as i32);
            if group == 0 {
                return;
            }
            *field::<*mut u8>(args, h.ex_arg()) = rest;
        }
        *field::<u32>(args, h.ex_argt()) |= 0x008 | 0x010;
        reovim_syntax_separate_nextcmd(args);
        let arg = command_argument(h, args);
        let source = *arg == b'<' || *arg == b'$' || h.path_absolute(arg);
        if source {
            let mut error = ptr::null();
            if reovim_syntax_expand_filename(args, h.syn_cmdlinep(), &mut error) == 0 {
                if !error.is_null() {
                    h.plain_error(error);
                }
                return;
            }
        }
        if h.running_syn_inc_tag() >= 999 {
            h.plain_error(c"E847: Too many syntax includes".as_ptr().cast());
            return;
        }
        let previous_tag = h.current_syn_inc_tag();
        let next_tag = h.running_syn_inc_tag() + 1;
        h.set_running_syn_inc_tag(next_tag);
        h.set_current_syn_inc_tag(next_tag);
        let previous_group = (*window_block(h)).topgroup;
        (*window_block(h)).topgroup = group;
        let status = if source {
            reovim_syntax_source(command_argument(h, args))
        } else {
            reovim_syntax_runtime(command_argument(h, args))
        };
        if status == 0 {
            h.error(6, command_argument(h, args));
        }
        (*window_block(h)).topgroup = previous_group;
        h.set_current_syn_inc_tag(previous_tag);
    }
}
export!(reovim_syn_cmd_include,syn_cmd_include,(args:*mut c_void,syncing:i32)->());

#[repr(C)]
pub struct SynOptions {
    flags: i32,
    keyword: bool,
    sync_idx: *mut i32,
    has_cont_list: bool,
    cont_list: *mut i16,
    cont_in_list: *mut i16,
    next_list: *mut i16,
}
unsafe fn get_id_list(
    h: &SyntaxHost,
    arg: *mut *mut u8,
    keylen: i32,
    list: *mut *mut i16,
    skip: bool,
) -> i32 {
    // SAFETY: Caller passes valid `arg` cursor and `list` output pointer for syntax group ID parsing.
    unsafe {
        let mut p = ptr::null_mut();
        let mut ids: Vec<i16> = Vec::new();
        let mut pattern_buf: Vec<u8> = Vec::new();
        let mut failed = false;
        let mut has_result = false;
        for round in 1..=2 {
            if round == 2 {
                ids.clear();
            }
            p = skipwhite((*arg).add(keylen as usize));
            if *p != b'=' {
                h.error(12, *arg);
                break;
            }
            p = skipwhite(p.add(1));
            if ends_command(*p) {
                h.error(13, *arg);
                break;
            }
            let mut count = 0usize;
            loop {
                let mut end = p;
                while *end != 0 && *end != b' ' && *end != b'\t' && *end != b',' {
                    end = end.add(1);
                }
                let len = end.offset_from(p) as usize;
                let bytes = core::slice::from_raw_parts(p, len);
                let mut id;
                if matches!(bytes, b"ALLBUT" | b"ALL" | b"TOP" | b"CONTAINED") {
                    if !(**arg).eq_ignore_ascii_case(&b'C') || count != 0 {
                        h.error(
                            if !(**arg).eq_ignore_ascii_case(&b'C') {
                                14
                            } else {
                                15
                            },
                            match bytes {
                                b"ALLBUT" => c"ALLBUT",
                                b"ALL" => c"ALL",
                                b"TOP" => c"TOP",
                                _ => c"CONTAINED",
                            }
                            .as_ptr()
                            .cast(),
                        );
                        failed = true;
                        break;
                    }
                    id = match bytes[0] {
                        b'A' => 20000,
                        b'T' => 21000,
                        _ => 22000,
                    } + h.current_syn_inc_tag();
                } else if bytes.first() == Some(&b'@') {
                    id = if skip {
                        -1
                    } else {
                        syn_check_cluster(h, p.add(1), len as i32 - 1)
                    };
                } else if !bytes.iter().any(|b| b"\\.*^$~[".contains(b)) {
                    id = reovim_syntax_check_group(p, len);
                } else {
                    pattern_buf.clear();
                    pattern_buf.reserve(len + 3);
                    pattern_buf.push(b'^');
                    pattern_buf.extend_from_slice(bytes);
                    pattern_buf.push(b'$');
                    pattern_buf.push(0);
                    let mut m = mem::MaybeUninit::<crate::regex::Match>::uninit();
                    let mp = m.as_mut_ptr();
                    (*mp).prog =
                        crate::regex::reovim_vim_regcomp(pattern_buf.as_mut_ptr(), 1, h.regex());
                    if (*mp).prog.is_null() {
                        failed = true;
                        break;
                    }
                    (*mp).ic = true;
                    id = 0;
                    for i in (0..reovim_syntax_group_count()).rev() {
                        if crate::regex::reovim_vim_regexec_string(
                            mp,
                            reovim_syntax_group_name(i),
                            0,
                            false,
                            h.regex(),
                        ) {
                            if round == 2 {
                                ids.push((i + 1) as i16);
                            }
                            count += 1;
                            id = -1;
                        }
                    }
                    h.regfree((*mp).prog.cast());
                }
                if id == 0 {
                    h.error(16, p);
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
        if (*list).is_null() {
            *list = alloc_id_list(&ids, true);
        }
        1
    }
}
export!(reovim_get_id_list,get_id_list,(arg:*mut *mut u8,keylen:i32,list:*mut *mut i16,skip:bool)->i32);
unsafe fn get_syn_options(
    h: &SyntaxHost,
    mut arg: *mut u8,
    opt: *mut SynOptions,
    conceal_char: *mut i32,
    skip: i32,
) -> *mut u8 {
    // SAFETY: `get_syn_options` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        if arg.is_null() {
            return arg;
        }
        if (*window_block(h)).conceal != 0 {
            (*opt).flags |= HL_CONCEAL;
        }
        let options: &[(&[u8], i32, i32)] = &[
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
        loop {
            if !b"cCoOkKeEtTsSgGdDfFnN".contains(&*arg) && *arg != 0 {
                break;
            }
            let mut selected = None;
            for &(name, kind, flags) in options.iter().rev() {
                let mut i = 0;
                while i < name.len() && (*arg.add(i)).eq_ignore_ascii_case(&name[i]) {
                    i += 1;
                }
                if i == name.len()
                    && ((*arg.add(i) == b' ' || *arg.add(i) == b'\t')
                        || if kind > 0 {
                            *arg.add(i) == b'='
                        } else {
                            ends_command(*arg.add(i))
                        })
                {
                    if !(*opt).keyword || !matches!(flags, 0x1000 | 0x2000 | 0x4000) {
                        selected = Some((name.len(), kind, flags));
                    }
                    break;
                }
            }
            let Some((len, kind, flags)) = selected else {
                break;
            };
            match kind {
                1..=3 => {
                    if kind == 1 && !(*opt).has_cont_list {
                        h.error(9, ptr::null());
                        return ptr::null_mut();
                    }
                    let (keylen, list) = match kind {
                        1 => (8, ptr::addr_of_mut!((*opt).cont_list)),
                        2 => (11, ptr::addr_of_mut!((*opt).cont_in_list)),
                        _ => (9, ptr::addr_of_mut!((*opt).next_list)),
                    };
                    if get_id_list(h, &mut arg, keylen, list, skip != 0) == 0 {
                        return ptr::null_mut();
                    }
                }
                11 if *arg.add(5) == b'=' => {
                    *conceal_char = crate::utf8::reovim_utf_ptr2char(arg.add(6));
                    let advance = h.advance(arg.add(6));
                    if !h.printable(*conceal_char) {
                        h.error(10, ptr::null());
                        return ptr::null_mut();
                    }
                    arg = skipwhite(arg.offset((advance + 6) as isize));
                }
                _ => {
                    (*opt).flags |= flags;
                    arg = skipwhite(arg.add(len));
                    if flags == 0x10 || flags == 0x20 {
                        if (*opt).sync_idx.is_null() {
                            h.plain_error(c"E393: group[t]here not accepted here".as_ptr().cast());
                            return ptr::null_mut();
                        }
                        let start = arg;
                        arg = skiptowhite(arg);
                        if start == arg {
                            return ptr::null_mut();
                        }
                        let name = h.strndup(start, arg.offset_from(start) as usize);
                        if std::ffi::CStr::from_ptr(name.cast()).to_bytes() == b"NONE" {
                            *(*opt).sync_idx = -2;
                        } else {
                            let id = reovim_syntax_group_id(
                                name,
                                std::ffi::CStr::from_ptr(name.cast()).count_bytes(),
                            );
                            let mut found = false;
                            for i in (0..(*window_block(h)).patterns.len).rev() {
                                let pat = (*window_block(h))
                                    .patterns
                                    .data
                                    .cast::<SynPattern>()
                                    .add(i as usize);
                                if i32::from((*pat).syn.id) == id && (*pat).kind == 2 {
                                    *(*opt).sync_idx = i;
                                    found = true;
                                    break;
                                }
                            }
                            if !found {
                                h.error(11, name);
                                (*h.array()).free(name.cast());
                                return ptr::null_mut();
                            }
                        }
                        (*h.array()).free(name.cast());
                        arg = skipwhite(arg);
                    } else if flags == HL_FOLD && h.fold_syntax(*h.curwin()) {
                        h.fold_update(*h.curwin());
                    }
                }
            }
        }
        arg
    }
}
export!(reovim_get_syn_options,get_syn_options,(arg:*mut u8,opt:*mut SynOptions,conceal_char:*mut i32,skip:i32)->*mut u8);
unsafe fn init_syn_patterns(h: &SyntaxHost) {
    // SAFETY: `init_syn_patterns` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let a = ptr::addr_of_mut!((*window_block(h)).patterns);
        (*a).itemsize = mem::size_of::<SynPattern>() as i32;
        garray::reovim_ga_set_growsize(h.array(), a, 10);
    }
}
export!(reovim_init_syn_patterns,init_syn_patterns,()->());
unsafe fn syn_cmd_keyword(h: &SyntaxHost, args: *mut c_void, _syncing: i32) {
    // SAFETY: `syn_cmd_keyword` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let arg = command_argument(h, args);
        let mut end = ptr::null_mut();
        let mut rest = get_group_name(h, arg, &mut end);
        if !rest.is_null() {
            let id = if command_skipped(h, args) {
                -1
            } else {
                reovim_syntax_check_group(arg, end.offset_from(arg) as usize)
            };
            if id != 0 {
                let mut buffer =
                    Vec::with_capacity(std::ffi::CStr::from_ptr(rest.cast()).count_bytes() + 1);
                let mut opt = SynOptions {
                    flags: 0,
                    keyword: true,
                    sync_idx: ptr::null_mut(),
                    has_cont_list: false,
                    cont_list: ptr::null_mut(),
                    cont_in_list: ptr::null_mut(),
                    next_list: ptr::null_mut(),
                };
                let mut conceal = 0;
                let mut count = 0;
                while !rest.is_null() && !ends_command(*rest) {
                    rest =
                        get_syn_options(h, rest, &mut opt, &mut conceal, load(args, h.ex_skip()));
                    if rest.is_null() || ends_command(*rest) {
                        break;
                    }
                    while *rest != 0 && *rest != b' ' && *rest != b'\t' {
                        if *rest == b'\\' && *rest.add(1) != 0 {
                            rest = rest.add(1);
                        }
                        buffer.push(*rest);
                        rest = rest.add(1);
                    }
                    buffer.push(0);
                    count += 1;
                    rest = skipwhite(rest);
                }
                if !command_skipped(h, args) {
                    syn_incl_toplevel(h, id, &mut opt.flags);
                    let mut kw = buffer.as_mut_ptr();
                    let mut bad = false;
                    for _ in 0..count {
                        let mut p = kw;
                        while *p != 0 && *p != b'[' {
                            p = p.add(1);
                        }
                        if *p == 0 {
                            p = ptr::null_mut();
                        }
                        let mut kwlen;
                        loop {
                            kwlen = if p.is_null() {
                                std::ffi::CStr::from_ptr(kw.cast()).count_bytes()
                            } else {
                                *p = 0;
                                p.offset_from(kw) as usize
                            };
                            add_keyword(
                                h,
                                kw,
                                kwlen,
                                id,
                                opt.flags,
                                opt.cont_in_list,
                                opt.next_list,
                                conceal,
                            );
                            if p.is_null() {
                                break;
                            }
                            if *p.add(1) == 0 {
                                h.error(17, kw);
                                bad = true;
                                break;
                            }
                            if *p.add(1) == b']' {
                                if *p.add(2) != 0 {
                                    reovim_syntax_keyword_trailing_error(kw, p.add(2));
                                    bad = true;
                                    break;
                                }
                                kw = p.add(1);
                                kwlen = 1;
                                break;
                            }
                            let len = h.advance(p.add(1)) as usize;
                            ptr::copy(p.add(1), p, len);
                            p = p.add(len);
                        }
                        if bad {
                            break;
                        }
                        kw = kw.add(kwlen + 1);
                    }
                }
                (*h.array()).free(opt.cont_in_list.cast());
                (*h.array()).free(opt.next_list.cast());
            }
        }
        if rest.is_null() {
            h.error(5, arg);
        } else {
            command_next(h, args, h.check_nextcmd(rest));
        }
        reovim_syntax_redraw_buffer(35);
        syn_stack_free_all(h, window_block(h));
    }
}
export!(reovim_syn_cmd_keyword,syn_cmd_keyword,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_cmd_match(h: &SyntaxHost, args: *mut c_void, syncing: i32) {
    // SAFETY: `syn_cmd_match` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let arg = command_argument(h, args);
        let mut end = ptr::null_mut();
        let mut rest = get_group_name(h, arg, &mut end);
        let mut sync_idx = 0;
        let mut conceal = 0;
        let mut opt = SynOptions {
            flags: 0,
            keyword: false,
            sync_idx: if syncing != 0 {
                &mut sync_idx
            } else {
                ptr::null_mut()
            },
            has_cont_list: true,
            cont_list: ptr::null_mut(),
            cont_in_list: ptr::null_mut(),
            next_list: ptr::null_mut(),
        };
        rest = get_syn_options(h, rest, &mut opt, &mut conceal, load(args, h.ex_skip()));
        init_syn_patterns(h);
        let mut value: SynPattern = mem::zeroed();
        rest = get_syn_pattern(h, rest, &mut value);
        if *(*h.regex()).had_eol() != 0 && opt.flags & 0x800 == 0 {
            opt.flags |= 8;
        }
        rest = get_syn_options(h, rest, &mut opt, &mut conceal, load(args, h.ex_skip()));
        if !rest.is_null() {
            command_next(h, args, h.check_nextcmd(rest));
            if !ends_command(*rest) || command_skipped(h, args) {
                rest = ptr::null_mut();
            } else {
                let id = reovim_syntax_check_group(arg, end.offset_from(arg) as usize);
                if id != 0 {
                    syn_incl_toplevel(h, id, &mut opt.flags);
                    let a = ptr::addr_of_mut!((*window_block(h)).patterns);
                    garray::grow(h.array(), a, 1);
                    let pat = (*a).data.cast::<SynPattern>().add((*a).len as usize);
                    (*a).len += 1;
                    ptr::copy_nonoverlapping(&value, pat, 1);
                    (*pat).syncing = syncing != 0;
                    (*pat).kind = 1;
                    (*pat).syn.id = id as i16;
                    (*pat).syn.inc_tag = h.current_syn_inc_tag();
                    (*pat).flags = opt.flags;
                    (*pat).sync_idx = sync_idx;
                    (*pat).cont_list = opt.cont_list;
                    (*pat).syn.cont_in_list = opt.cont_in_list;
                    (*pat).cchar = conceal;
                    if !opt.cont_in_list.is_null() {
                        (*window_block(h)).containedin = 1;
                    }
                    (*pat).next_list = opt.next_list;
                    if opt.flags & HL_SYNC != 0 {
                        (*window_block(h)).sync_flags |= 2;
                    }
                    if opt.flags & HL_FOLD != 0 {
                        (*window_block(h)).folditems += 1;
                    }
                    reovim_syntax_redraw_buffer(35);
                    syn_stack_free_all(h, window_block(h));
                    return;
                }
            }
        }
        h.regfree(value.prog);
        (*h.array()).free(value.pattern.cast());
        (*h.array()).free(opt.cont_list.cast());
        (*h.array()).free(opt.cont_in_list.cast());
        (*h.array()).free(opt.next_list.cast());
        if rest.is_null() {
            h.error(5, arg);
        }
    }
}
export!(reovim_syn_cmd_match,syn_cmd_match,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_cmd_region(h: &SyntaxHost, args: *mut c_void, syncing: i32) {
    // SAFETY: Caller passes a valid `exarg_T` pointer and live `SyntaxHost`.
    unsafe {
        let arg = command_argument(h, args);
        let mut end = ptr::null_mut();
        let mut rest = get_group_name(h, arg, &mut end);
        let mut lists: [Vec<(i32, Box<SynPattern>)>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let mut key_buf: Vec<u8> = Vec::new();
        let mut count = 0;
        let mut group = 0;
        let mut missing = false;
        let mut illegal = false;
        let mut success = false;
        let mut conceal = 0;
        init_syn_patterns(h);
        let mut opt = SynOptions {
            flags: 0,
            keyword: false,
            sync_idx: ptr::null_mut(),
            has_cont_list: true,
            cont_list: ptr::null_mut(),
            cont_in_list: ptr::null_mut(),
            next_list: ptr::null_mut(),
        };
        while !rest.is_null() && !ends_command(*rest) {
            rest = get_syn_options(h, rest, &mut opt, &mut conceal, load(args, h.ex_skip()));
            if rest.is_null() || ends_command(*rest) {
                break;
            }
            let mut key_end = rest;
            while *key_end != 0 && *key_end != b' ' && *key_end != b'\t' && *key_end != b'=' {
                key_end = key_end.add(1);
            }
            let key_slice = core::slice::from_raw_parts(rest, key_end.offset_from(rest) as usize);
            let kind = match uppercase_into(&mut key_buf, key_slice) {
                b"MATCHGROUP" => 3,
                b"START" => 0,
                b"END" => 2,
                b"SKIP" => {
                    if !lists[1].is_empty() {
                        illegal = true;
                        break;
                    }
                    1
                }
                _ => break,
            };
            rest = skipwhite(key_end);
            if *rest != b'=' {
                rest = ptr::null_mut();
                h.error(18, arg);
                break;
            }
            rest = skipwhite(rest.add(1));
            if *rest == 0 {
                missing = true;
                break;
            }
            if kind == 3 {
                let p = skiptowhite(rest);
                group = if (p.offset_from(rest) == 4
                    && core::slice::from_raw_parts(rest, 4) == b"NONE")
                    || command_skipped(h, args)
                {
                    0
                } else {
                    reovim_syntax_check_group(rest, p.offset_from(rest) as usize)
                };
                if group == 0
                    && !command_skipped(h, args)
                    && !(p.offset_from(rest) == 4
                        && core::slice::from_raw_parts(rest, 4) == b"NONE")
                {
                    illegal = true;
                    break;
                }
                rest = skipwhite(p);
            } else {
                // SAFETY: `SynPattern` is a `#[repr(C)]` POD struct valid when all-zero.
                let mut pattern = Box::new(mem::zeroed::<SynPattern>());
                *(*h.regex()).extmatch_flags() = if kind == 0 { 1 } else { 2 };
                rest = get_syn_pattern(h, rest, pattern.as_mut());
                *(*h.regex()).extmatch_flags() = 0;
                if kind == 2 && *(*h.regex()).had_eol() != 0 && opt.flags & 0x800 == 0 {
                    pattern.flags |= 8;
                }
                lists[kind].push((group, pattern));
                count += 1;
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
            command_next(h, args, h.check_nextcmd(rest));
            if !ends_command(*rest) || command_skipped(h, args) {
                rest = ptr::null_mut();
            } else {
                garray::grow(
                    h.array(),
                    ptr::addr_of_mut!((*window_block(h)).patterns),
                    count,
                );
                let id = reovim_syntax_check_group(arg, end.offset_from(arg) as usize);
                if id != 0 {
                    syn_incl_toplevel(h, id, &mut opt.flags);
                    let mut idx = (*window_block(h)).patterns.len;
                    // Iterate in reverse to preserve LIFO ordering of the original linked list.
                    for (kind, entries) in lists.iter().enumerate() {
                        for (entry_group, entry_pattern) in entries.iter().rev() {
                            let pat = (*window_block(h))
                                .patterns
                                .data
                                .cast::<SynPattern>()
                                .add(idx as usize);
                            ptr::copy_nonoverlapping(entry_pattern.as_ref(), pat, 1);
                            (*pat).syncing = syncing != 0;
                            (*pat).kind = match kind {
                                0 => 2,
                                1 => 4,
                                _ => 3,
                            };
                            (*pat).flags |= opt.flags;
                            (*pat).syn.id = id as i16;
                            (*pat).syn.inc_tag = h.current_syn_inc_tag();
                            (*pat).match_id = *entry_group as i16;
                            (*pat).cchar = conceal;
                            if kind == 0 {
                                (*pat).cont_list = opt.cont_list;
                                (*pat).syn.cont_in_list = opt.cont_in_list;
                                if !opt.cont_in_list.is_null() {
                                    (*window_block(h)).containedin = 1;
                                }
                                (*pat).next_list = opt.next_list;
                            }
                            (*window_block(h)).patterns.len += 1;
                            idx += 1;
                            if opt.flags & HL_FOLD != 0 {
                                (*window_block(h)).folditems += 1;
                            }
                        }
                    }
                    reovim_syntax_redraw_buffer(35);
                    syn_stack_free_all(h, window_block(h));
                    success = true;
                }
            }
        }
        if !success {
            for entries in &lists {
                for (_, entry_pattern) in entries {
                    h.regfree(entry_pattern.prog);
                    (*h.array()).free(entry_pattern.pattern.cast());
                }
            }
            (*h.array()).free(opt.cont_list.cast());
            (*h.array()).free(opt.cont_in_list.cast());
            (*h.array()).free(opt.next_list.cast());
            if missing {
                h.error(19, arg);
            } else if illegal || rest.is_null() {
                h.error(5, arg);
            }
        }
    }
}
export!(reovim_syn_cmd_region,syn_cmd_region,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_cmd_sync(h: &SyntaxHost, args: *mut c_void, _syncing: i32) {
    // SAFETY: Caller passes a valid `exarg_T` pointer and live `SyntaxHost`.
    unsafe {
        let mut start = command_argument(h, args);
        let mut key_buf: Vec<u8> = Vec::new();
        let mut illegal = false;
        let mut finished = false;
        if ends_command(*start) {
            syn_cmd_list(h, args, 1);
            return;
        }
        while !ends_command(*start) {
            let end = skiptowhite(start);
            let mut next = skipwhite(end);
            let raw = core::slice::from_raw_parts(start, end.offset_from(start) as usize);
            uppercase_into(&mut key_buf, raw);
            let bytes = &key_buf[..raw.len()];
            if bytes == b"CCOMMENT" {
                if !command_skipped(h, args) {
                    (*window_block(h)).sync_flags |= 1;
                }
                if !ends_command(*next) {
                    let end = skiptowhite(next);
                    if !command_skipped(h, args) {
                        (*window_block(h)).sync_id =
                            reovim_syntax_check_group(next, end.offset_from(next) as usize) as i16;
                    }
                    next = skipwhite(end);
                } else if !command_skipped(h, args) {
                    (*window_block(h)).sync_id =
                        reovim_syntax_group_id(c"Comment".as_ptr().cast(), 7) as i16;
                }
            } else if bytes.starts_with(b"LINES")
                || bytes.starts_with(b"MINLINES")
                || bytes.starts_with(b"MAXLINES")
                || bytes.starts_with(b"LINEBREAKS")
            {
                let offset = if bytes[4] == b'S' {
                    6
                } else if bytes[0] == b'L' {
                    11
                } else {
                    9
                };
                // A truncated option cannot supply either '=' or its first digit.
                if bytes.len() <= offset
                    || bytes[offset - 1] != b'='
                    || !bytes[offset].is_ascii_digit()
                {
                    illegal = true;
                    break;
                }
                let is_linebreaks = bytes[4] == b'B';
                let is_maxlines = bytes[1] == b'A';
                let mut digits = key_buf.as_mut_ptr().add(offset);
                let n = h.digits32(&mut digits, false, 0);
                if !command_skipped(h, args) {
                    if is_linebreaks {
                        (*window_block(h)).sync_linebreaks = n;
                    } else if is_maxlines {
                        (*window_block(h)).sync_maxlines = n;
                    } else {
                        (*window_block(h)).sync_minlines = n;
                    }
                }
            } else if bytes == b"FROMSTART" {
                if !command_skipped(h, args) {
                    (*window_block(h)).sync_minlines = i32::MAX;
                    (*window_block(h)).sync_maxlines = 0;
                }
            } else if bytes == b"LINECONT" {
                if *next == 0 {
                    illegal = true;
                    break;
                }
                if !(*window_block(h)).linecont_pattern.is_null() {
                    h.plain_error(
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
                    h.regex(),
                );
                if *end != *next {
                    illegal = true;
                    break;
                }
                if !command_skipped(h, args) {
                    (*window_block(h)).linecont_pattern =
                        h.strndup(next.add(1), end.offset_from(next) as usize - 1);
                    (*window_block(h)).linecont_ic = (*window_block(h)).ic;
                    let saved = *h.cpo();
                    *h.cpo() = empty_option(h);
                    (*window_block(h)).linecont_prog = crate::regex::reovim_vim_regcomp(
                        (*window_block(h)).linecont_pattern,
                        1,
                        h.regex(),
                    )
                    .cast();
                    *h.cpo() = saved;
                    syn_clear_time(h, ptr::addr_of_mut!((*window_block(h)).linecont_time));
                    if (*window_block(h)).linecont_prog.is_null() {
                        (*h.array()).free((*window_block(h)).linecont_pattern.cast());
                        (*window_block(h)).linecont_pattern = ptr::null_mut();
                        finished = true;
                        break;
                    }
                }
                next = skipwhite(end.add(1));
            } else {
                *field::<*mut u8>(args, h.ex_arg()) = next;
                match bytes {
                    b"MATCH" => syn_cmd_match(h, args, 1),
                    b"REGION" => syn_cmd_region(h, args, 1),
                    b"CLEAR" => syn_cmd_clear(h, args, 1),
                    _ => illegal = true,
                };
                finished = true;
                break;
            }
            start = next;
        }
        if illegal {
            h.error(20, start);
        } else if !finished {
            command_next(h, args, h.check_nextcmd(start));
            reovim_syntax_redraw_buffer(35);
            syn_stack_free_all(h, window_block(h));
        }
    }
}
export!(reovim_syn_cmd_sync,syn_cmd_sync,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_current_attr(
    h: &SyntaxHost,
    syncing: bool,
    displaying: bool,
    can_spell: *mut bool,
    keep_state: bool,
) -> i32 {
    // SAFETY: `syn_current_attr` upholds native syntax pointer, GArray, and host lifetime invariants.
    unsafe {
        let mut line = h.line(
            (*h.runtime_state()).syn_buf,
            (*h.runtime_state()).current_lnum,
        );
        let col = (*h.runtime_state()).current_col as usize;
        if *line.add(col) == 0 && col != 0 {
            if (*h.runtime_state()).next_match_idx >= 0
                && (*h.runtime_state()).next_match_col >= (*h.runtime_state()).current_col
                && (*h.runtime_state()).next_match_col != i32::MAX
            {
                push_next_match(h);
            }
            (*h.runtime_state()).current_finished = true;
            (*h.runtime_state()).current_state_stored = false;
            return 0;
        }
        if *line.add(col) == 0 || *line.add(col + 1) == 0 {
            (*h.runtime_state()).current_finished = true;
            (*h.runtime_state()).current_state_stored = false;
        }
        if h.try_next_column() {
            (*h.runtime_state()).next_match_idx = -1;
            h.set_try_next_column(false);
        }
        let keywords = !syncing
            && ((*(*h.runtime_state()).syn_block).keywords.used > 0
                || (*(*h.runtime_state()).syn_block).keywords_ic.used > 0);
        let mut zero = GArray {
            len: 0,
            maxlen: 0,
            itemsize: mem::size_of::<i32>() as i32,
            growsize: 10,
            data: ptr::null_mut(),
        };
        let mut chartab = mem::MaybeUninit::<[u8; 32]>::uninit();
        save_chartab(h, chartab.as_mut_ptr().cast());
        let mut cur;
        let mut zero_next = false;
        let mut external = ptr::null_mut();
        let mut first_iteration = true;
        let mut m = mem::MaybeUninit::<crate::regex::MultiMatch>::uninit();
        let mp = m.as_mut_ptr();
        loop {
            let use_initial_line = first_iteration;
            first_iteration = false;
            let mut found = false;
            let mut keep_next = false;
            let mut id = 0;
            cur = if ((*h.runtime_state()).current_state).len != 0 {
                item(h, ((*h.runtime_state()).current_state).len - 1)
            } else {
                ptr::null_mut()
            };
            if (*(*h.runtime_state()).syn_block).containedin != 0
                || cur.is_null()
                || !(*cur).cont_list.is_null()
            {
                if keywords {
                    // Before this first lookup, only chartab copies and state reads ran.
                    // Subsequent iterations reacquire the line after regexp/callback work.
                    if !use_initial_line {
                        line = h.line(
                            (*h.runtime_state()).syn_buf,
                            (*h.runtime_state()).current_lnum,
                        );
                    }
                    let at = line.add((*h.runtime_state()).current_col as usize);
                    if syntax_word(h, at, (*h.runtime_state()).syn_buf)
                        && ((*h.runtime_state()).current_col == 0
                            || !syntax_word(
                                h,
                                {
                                    let previous = at.sub(1);
                                    // The original utf_head_off returns zero for ASCII.
                                    let offset = if (*previous).is_ascii() {
                                        0
                                    } else {
                                        h.head_off(line, previous) as usize
                                    };
                                    previous.sub(offset)
                                },
                                (*h.runtime_state()).syn_buf,
                            ))
                    {
                        let mut end = 0;
                        let mut flags = 0;
                        let mut next = ptr::null_mut();
                        let mut cchar = 0;
                        id = check_keyword_id(
                            h,
                            line,
                            (*h.runtime_state()).current_col,
                            &mut end,
                            &mut flags,
                            &mut next,
                            cur,
                            &mut cchar,
                        );
                        if id != 0 {
                            push_current_state(h, -1);
                            cur = item(h, ((*h.runtime_state()).current_state).len - 1);
                            (*cur).start_col = (*h.runtime_state()).current_col;
                            (*cur).highlight_start = Pos {
                                line: (*h.runtime_state()).current_lnum,
                                col: 0,
                            };
                            (*cur).match_end = Pos {
                                line: (*h.runtime_state()).current_lnum,
                                col: end,
                            };
                            (*cur).highlight_end = Pos {
                                line: (*h.runtime_state()).current_lnum,
                                col: end,
                            };
                            (*cur).ends = 1;
                            (*cur).end_idx = 0;
                            (*cur).flags = flags;
                            (*cur).seqnr = (*h.runtime_state()).next_seqnr;
                            (*h.runtime_state()).next_seqnr += 1;
                            (*cur).cchar = cchar;
                            if ((*h.runtime_state()).current_state).len > 1 {
                                (*cur).flags |=
                                    (*item(h, ((*h.runtime_state()).current_state).len - 2)).flags
                                        & HL_CONCEAL;
                            }
                            (*cur).id = id;
                            (*cur).trans_id = id;
                            if flags & HL_TRANSP != 0 {
                                if ((*h.runtime_state()).current_state).len < 2 {
                                    (*cur).attr = 0;
                                    (*cur).trans_id = 0;
                                } else {
                                    let prev =
                                        item(h, ((*h.runtime_state()).current_state).len - 2);
                                    (*cur).attr = (*prev).attr;
                                    (*cur).trans_id = (*prev).trans_id;
                                }
                            } else {
                                (*cur).attr = reovim_syntax_id_attr(id);
                            }
                            (*cur).cont_list = ptr::null_mut();
                            (*cur).next_list = next;
                            check_keepend(h);
                        }
                    }
                }
                if id == 0 && (*(*h.runtime_state()).syn_block).patterns.len != 0 {
                    if (*h.runtime_state()).next_match_idx < 0
                        || (*h.runtime_state()).next_match_col < (*h.runtime_state()).current_col
                    {
                        (*h.runtime_state()).next_match_idx = 0;
                        (*h.runtime_state()).next_match_col = i32::MAX;
                        for idx in (0..(*(*h.runtime_state()).syn_block).patterns.len).rev() {
                            let pat = pattern(h, idx);
                            if (*pat).syncing != syncing
                                || (!displaying && (*pat).flags & 0x1000 != 0)
                                || !matches!((*pat).kind, 1 | 2)
                            {
                                continue;
                            }
                            let eligible = if !((*h.runtime_state()).current_next_list).is_null() {
                                in_id_list(
                                    h,
                                    ptr::null_mut(),
                                    (*h.runtime_state()).current_next_list,
                                    ptr::addr_of_mut!((*pat).syn),
                                    0,
                                ) != 0
                            } else if cur.is_null() {
                                (*pat).flags & 1 == 0
                            } else {
                                in_id_list(
                                    h,
                                    cur,
                                    (*cur).cont_list,
                                    ptr::addr_of_mut!((*pat).syn),
                                    (*pat).flags,
                                ) != 0
                            };
                            if !eligible {
                                continue;
                            }
                            if (*pat).line_id == (*h.runtime_state()).current_line_id
                                && (*pat).start_col >= (*h.runtime_state()).next_match_col
                            {
                                continue;
                            }
                            (*pat).line_id = (*h.runtime_state()).current_line_id;
                            let start_column =
                                ((*h.runtime_state()).current_col - (*pat).offsets[6]).max(0);
                            (*mp).ic = (*pat).ic;
                            (*mp).prog = (*pat).prog.cast();
                            let matched = syn_regexec(
                                h,
                                mp,
                                (*h.runtime_state()).current_lnum,
                                start_column,
                                ptr::addr_of_mut!((*pat).time),
                            );
                            (*pat).prog = (*mp).prog.cast();
                            if !matched {
                                (*pat).start_col = i32::MAX;
                                continue;
                            }
                            let mut pos = Pos { line: 0, col: 0 };
                            syn_add_start_off(h, &mut pos, mp, pat, 0, -1);
                            if pos.line > (*h.runtime_state()).current_lnum {
                                (*pat).start_col = i32::MAX;
                                continue;
                            }
                            let start = pos.col;
                            (*pat).start_col = start;
                            if start >= (*h.runtime_state()).next_match_col {
                                continue;
                            }
                            if did_match_already(h, idx, &mut zero) {
                                h.set_try_next_column(true);
                                continue;
                            }
                            let mut end = (*mp).end[0];
                            let mut hl_start = Pos { line: 0, col: 0 };
                            let mut eos = Pos { line: 0, col: 0 };
                            syn_add_start_off(h, &mut hl_start, mp, pat, 2, -1);
                            syn_add_end_off(h, &mut eos, mp, pat, 4, 0);
                            crate::regex::reovim_unref_extmatch(external, h.regex());
                            external = *(*h.regex()).ext_out();
                            *(*h.regex()).ext_out() = ptr::null_mut();
                            let mut flags = 0;
                            let mut eoe = Pos { line: 0, col: 0 };
                            let mut end_idx = 0;
                            let mut hl_end = Pos { line: 0, col: 0 };
                            if (*pat).kind == 2 && (*pat).flags & HL_ONELINE != 0 {
                                let mut begin = end;
                                find_endpos(
                                    h,
                                    idx,
                                    &mut begin,
                                    &mut end,
                                    &mut hl_end,
                                    &mut flags,
                                    &mut eoe,
                                    &mut end_idx,
                                    external,
                                );
                                if end.line == 0 {
                                    continue;
                                }
                            } else if (*pat).kind == 1 {
                                syn_add_end_off(h, &mut hl_end, mp, pat, 3, 0);
                                syn_add_end_off(h, &mut end, mp, pat, 1, 0);
                                if end.line == (*h.runtime_state()).current_lnum
                                    && end.col + i32::from(syncing) < start
                                {
                                    if (*mp).start[0].col == (*mp).end[0].col {
                                        h.set_try_next_column(true);
                                    }
                                    continue;
                                }
                            }
                            if hl_start.line == (*h.runtime_state()).current_lnum
                                && hl_start.col < start
                            {
                                hl_start.col = start;
                            }
                            limit_pos_zero(h, &mut hl_end, &mut end);
                            (*h.runtime_state()).next_match_idx = idx;
                            (*h.runtime_state()).next_match_col = start;
                            (*h.runtime_state()).next_match_m_endpos = end;
                            (*h.runtime_state()).next_match_h_endpos = hl_end;
                            (*h.runtime_state()).next_match_h_startpos = hl_start;
                            (*h.runtime_state()).next_match_flags = flags;
                            (*h.runtime_state()).next_match_eos_pos = eos;
                            (*h.runtime_state()).next_match_eoe_pos = eoe;
                            (*h.runtime_state()).next_match_end_idx = end_idx;
                            crate::regex::reovim_unref_extmatch(
                                (*h.runtime_state()).next_match_extmatch,
                                h.regex(),
                            );
                            (*h.runtime_state()).next_match_extmatch = external;
                            external = ptr::null_mut();
                        }
                    }
                    if (*h.runtime_state()).next_match_idx >= 0
                        && (*h.runtime_state()).next_match_col == (*h.runtime_state()).current_col
                    {
                        let pat = pattern(h, (*h.runtime_state()).next_match_idx);
                        if ((*h.runtime_state()).next_match_m_endpos).line
                            == (*h.runtime_state()).current_lnum
                            && ((*h.runtime_state()).next_match_m_endpos).col
                                == (*h.runtime_state()).current_col
                            && !(*pat).next_list.is_null()
                        {
                            (*h.runtime_state()).current_next_list = (*pat).next_list;
                            (*h.runtime_state()).current_next_flags = (*pat).flags;
                            keep_next = true;
                            zero_next = true;
                            garray::grow(h.array(), &mut zero, 1);
                            *zero.data.cast::<i32>().add(zero.len as usize) =
                                (*h.runtime_state()).next_match_idx;
                            zero.len += 1;
                            (*h.runtime_state()).next_match_idx = -1;
                        } else {
                            cur = push_next_match(h);
                        }
                        found = true;
                    }
                }
            }
            if !((*h.runtime_state()).current_next_list).is_null() && !keep_next {
                if !found {
                    line = h.line(
                        (*h.runtime_state()).syn_buf,
                        (*h.runtime_state()).current_lnum,
                    );
                    if ((*h.runtime_state()).current_next_flags & 0x100 != 0
                        && matches!(
                            *line.add((*h.runtime_state()).current_col as usize),
                            b' ' | b'\t'
                        ))
                        || ((*h.runtime_state()).current_next_flags & 0x200 != 0 && *line == 0)
                    {
                        break;
                    }
                }
                (*h.runtime_state()).current_next_list = ptr::null_mut();
                (*h.runtime_state()).next_match_idx = -1;
                if !zero_next {
                    found = true;
                }
            }
            if !found {
                break;
            }
        }
        restore_chartab(h, chartab.as_mut_ptr().cast());
        (*h.runtime_state()).current_attr = 0;
        (*h.runtime_state()).current_id = 0;
        (*h.runtime_state()).current_trans_id = 0;
        (*h.runtime_state()).current_flags = 0;
        (*h.runtime_state()).current_seqnr = 0;
        if !cur.is_null() {
            let mut active = ptr::null_mut();
            for idx in (0..((*h.runtime_state()).current_state).len).rev() {
                active = item(h, idx);
                if ((*h.runtime_state()).current_lnum > (*active).highlight_start.line
                    || ((*h.runtime_state()).current_lnum == (*active).highlight_start.line
                        && (*h.runtime_state()).current_col >= (*active).highlight_start.col))
                    && ((*active).highlight_end.line == 0
                        || (*h.runtime_state()).current_lnum < (*active).highlight_end.line
                        || ((*h.runtime_state()).current_lnum == (*active).highlight_end.line
                            && (*h.runtime_state()).current_col < (*active).highlight_end.col))
                {
                    (*h.runtime_state()).current_attr = (*active).attr;
                    (*h.runtime_state()).current_id = (*active).id;
                    (*h.runtime_state()).current_trans_id = (*active).trans_id;
                    (*h.runtime_state()).current_flags = (*active).flags;
                    (*h.runtime_state()).current_seqnr = (*active).seqnr;
                    (*h.runtime_state()).current_sub_char = (*active).cchar;
                    break;
                }
            }
            if !can_spell.is_null() {
                let block = (*h.runtime_state()).syn_block;
                let mut syn = SpSyn {
                    inc_tag: 0,
                    id: 0,
                    cont_in_list: ptr::null_mut(),
                };
                if (*block).spell_cluster == 0 {
                    if (*block).nospell_cluster == 0 || (*h.runtime_state()).current_trans_id == 0 {
                        *can_spell = (*block).spell != 2;
                    } else {
                        syn.id = (*block).nospell_cluster as i16;
                        *can_spell = in_id_list(h, active, (*active).cont_list, &mut syn, 0) == 0;
                    }
                } else if (*h.runtime_state()).current_trans_id == 0 {
                    *can_spell = (*block).spell == 1;
                } else {
                    syn.id = (*block).spell_cluster as i16;
                    *can_spell = in_id_list(h, active, (*active).cont_list, &mut syn, 0) != 0;
                    if (*block).nospell_cluster != 0 {
                        syn.id = (*block).nospell_cluster as i16;
                        if in_id_list(h, active, (*active).cont_list, &mut syn, 0) != 0 {
                            *can_spell = false;
                        }
                    }
                }
            }
            if !syncing && !keep_state {
                check_state_ends(h);
                if ((*h.runtime_state()).current_state).len != 0
                    && *h
                        .line(
                            (*h.runtime_state()).syn_buf,
                            (*h.runtime_state()).current_lnum,
                        )
                        .add((*h.runtime_state()).current_col as usize)
                        != 0
                {
                    (*h.runtime_state()).current_col += 1;
                    check_state_ends(h);
                    (*h.runtime_state()).current_col -= 1;
                }
            }
        } else if !can_spell.is_null() {
            *can_spell = if (*(*h.runtime_state()).syn_block).spell == 0 {
                (*(*h.runtime_state()).syn_block).spell_cluster == 0
            } else {
                (*(*h.runtime_state()).syn_block).spell == 1
            };
        }
        if !((*h.runtime_state()).current_next_list).is_null() {
            line = h.line(
                (*h.runtime_state()).syn_buf,
                (*h.runtime_state()).current_lnum,
            );
            let col = (*h.runtime_state()).current_col as usize;
            if *line.add(col) != 0
                && *line.add(col + 1) == 0
                && (*h.runtime_state()).current_next_flags & (0x80 | 0x200) == 0
            {
                (*h.runtime_state()).current_next_list = ptr::null_mut();
            }
        }
        if zero.len != 0 {
            garray::clear(h.array(), &mut zero);
        }
        crate::regex::reovim_unref_extmatch(*(*h.regex()).ext_out(), h.regex());
        *(*h.regex()).ext_out() = ptr::null_mut();
        crate::regex::reovim_unref_extmatch(external, h.regex());
        (*h.runtime_state()).current_attr
    }
}
export!(reovim_syn_current_attr,syn_current_attr,(syncing:bool,displaying:bool,can_spell:*mut bool,keep_state:bool)->i32);

#[repr(C)]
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
    pub current_state: GArray,
    pub current_next_list: *mut i16,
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
        assert_eq!(mem::offset_of!(SpSyn, inc_tag), 0);
        assert!(mem::offset_of!(SpSyn, cont_in_list) >= mem::offset_of!(SpSyn, id));
        assert_eq!(mem::offset_of!(SynTime, total), 0);
        assert!(
            mem::size_of::<SynPattern>()
                >= mem::offset_of!(SynPattern, time) + mem::size_of::<SynTime>()
        );
        assert!(
            mem::size_of::<StateItem>()
                >= mem::offset_of!(StateItem, extmatch) + mem::size_of::<*mut ExtMatch>()
        );
        assert_eq!(mem::offset_of!(BufState, idx), 0);
        assert_eq!(mem::offset_of!(StateStorage, fixed), 0);
        assert_eq!(mem::offset_of!(StateStorage, array), 0);
        assert_eq!(mem::offset_of!(SynState, next), 0);
        assert!(
            mem::size_of::<SynBlock>()
                >= mem::offset_of!(SynBlock, last_tick) + mem::size_of::<u64>()
        );
        assert_eq!(mem::offset_of!(SynCluster, name), 0);
        assert_eq!(mem::offset_of!(Keyword, next), 0);
        assert_eq!(mem::offset_of!(TimeEntry, total), 0);
        assert_eq!(mem::offset_of!(SynOptions, flags), 0);
        assert_eq!(mem::offset_of!(KeyValue, key), 0);
        assert!(
            mem::size_of::<SynRuntime>()
                >= mem::offset_of!(SynRuntime, syn_block) + mem::size_of::<*mut SynBlock>()
        );
    }
}

pub mod direct {
    use super::reovim_syn_maybe_enable;

    pub(crate) unsafe fn syn_maybe_enable() {
        // SAFETY: `syn_maybe_enable` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { reovim_syn_maybe_enable(&raw const crate::syntax::reovim_syntax_host) }
    }
}

impl SyntaxHost {
    #[inline(always)]
    pub(crate) const fn block_isk(&self) -> usize {
        1160
    }
    #[inline(always)]
    pub(crate) const fn block_chartab(&self) -> usize {
        1128
    }
    #[inline(always)]
    pub(crate) const fn win_s(&self) -> usize {
        16
    }
    #[inline(always)]
    pub(crate) const fn win_buffer(&self) -> usize {
        8
    }
    #[inline(always)]
    pub(crate) const fn win_next(&self) -> usize {
        112
    }
    #[inline(always)]
    pub(crate) const fn win_fdn(&self) -> usize {
        912
    }
    #[inline(always)]
    pub(crate) const fn buf_chartab(&self) -> usize {
        5592
    }
    #[inline(always)]
    pub(crate) const fn buf_lines(&self) -> usize {
        8
    }
    #[inline(always)]
    pub(crate) const fn buf_smc(&self) -> usize {
        10680
    }
    #[inline(always)]
    pub(crate) const fn buf_mod_top(&self) -> usize {
        276
    }
    #[inline(always)]
    pub(crate) const fn buf_mod_bot(&self) -> usize {
        280
    }
    #[inline(always)]
    pub(crate) const fn buf_s(&self) -> usize {
        11264
    }
    #[inline(always)]
    pub(crate) const fn buf_changedtick(&self) -> usize {
        224
    }
    #[inline(always)]
    pub(crate) const fn win_cursor(&self) -> usize {
        136
    }
    #[inline(always)]
    pub(crate) const fn ex_arg(&self) -> usize {
        0
    }
    #[inline(always)]
    pub(crate) const fn ex_skip(&self) -> usize {
        72
    }
    #[inline(always)]
    pub(crate) const fn ex_nextcmd(&self) -> usize {
        32
    }
    #[inline(always)]
    pub(crate) const fn buf_isk(&self) -> usize {
        10448
    }
    #[inline(always)]
    pub(crate) const fn directory_highlight(&self) -> i32 {
        5
    }
    #[inline(always)]
    pub(crate) const fn ex_cmdlinep(&self) -> usize {
        48
    }
    #[inline(always)]
    pub(crate) const fn block_size(&self) -> usize {
        1168
    }
    #[inline(always)]
    pub(crate) const fn win_spell(&self) -> usize {
        1036
    }
    #[inline(always)]
    pub(crate) const fn block_spc(&self) -> usize {
        1080
    }
    #[inline(always)]
    pub(crate) const fn block_spf(&self) -> usize {
        1096
    }
    #[inline(always)]
    pub(crate) const fn block_spl(&self) -> usize {
        1104
    }
    #[inline(always)]
    pub(crate) const fn block_spo(&self) -> usize {
        1112
    }
    #[inline(always)]
    pub(crate) const fn xp_context(&self) -> usize {
        8
    }
    #[inline(always)]
    pub(crate) const fn xp_pattern(&self) -> usize {
        0
    }
    #[inline(always)]
    pub(crate) const fn expand_syntax(&self) -> i32 {
        12
    }
    #[inline(always)]
    pub(crate) const fn expand_highlight(&self) -> i32 {
        13
    }
    #[inline(always)]
    pub(crate) const fn expand_nothing(&self) -> i32 {
        0
    }
    #[inline(always)]
    pub(crate) const fn ex_argt(&self) -> usize {
        68
    }
    #[inline]
    unsafe fn hash_host(&self) -> crate::hashtab::HashHost {
        crate::hashtab::HashHost(0)
    }
    #[inline]
    unsafe fn line(&self, buf: *mut c_void, lnum: i32) -> *mut u8 {
        // SAFETY: `line` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            crate::storage::memline::reovim_ml_get_buf(buf, lnum, &raw const REOVIM_MEMLINE_HOST.0)
        }
    }
    #[inline]
    unsafe fn line_len(&self, buf: *mut c_void, lnum: i32) -> i32 {
        // SAFETY: `line_len` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            crate::storage::memline::reovim_ml_get_length(
                buf,
                lnum,
                &raw const REOVIM_MEMLINE_HOST.0,
            )
        }
    }
    #[inline]
    unsafe fn strcmp_ic(&self, ic: bool, a: *const u8, b: *const u8) -> i32 {
        // SAFETY: `strcmp_ic` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            crate::value::mbyte::reovim_mb_strcmp_ic(
                ic,
                a,
                b,
                1 << 10,
                utf8proc_decompose_char,
                strcmp,
            )
        }
    }
    #[inline]
    unsafe fn fold_syntax(&self, win: *mut c_void) -> bool {
        // SAFETY: `fold_syntax` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::fold::reovim_fold_method_syntax(win, &raw const reovim_fold_host) }
    }
    #[inline]
    unsafe fn fold_update(&self, win: *mut c_void) {
        // SAFETY: `fold_update` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::fold::reovim_fold_update_all(win, &raw const reovim_fold_mutation_host) }
    }
    #[inline]
    unsafe fn poll(&self) {
        // SAFETY: `poll` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck() }
    }
    #[inline]
    unsafe fn clock(&self) -> u64 {
        // SAFETY: `clock` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::os_time::reovim_os_hrtime() }
    }
    #[inline]
    unsafe fn slow_message(&self) {
        // SAFETY: `slow_message` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            let text = self.translate(
                c"'redrawtime' exceeded, syntax highlighting disabled"
                    .as_ptr()
                    .cast(),
            );
            crate::message::reovim_msg(text, 0, &raw const reovim_message_core_host);
        }
    }
    #[inline]
    unsafe fn advance(&self, p: *const u8) -> i32 {
        // SAFETY: `advance` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            if *p == 0 {
                return 0;
            }
            if *p < 0x80 && *p.add(1) < 0x80 && !(*p == b'\r' && *p.add(1) == b'\n') {
                return 1;
            }
            crate::grapheme::reovim_cluster_len(
                p,
                0,
                false,
                utf8proc_grapheme_break_stateful,
                crate::value::mbyte::MbyteHost::arabic_shaping(),
            )
        }
    }
    #[inline]
    unsafe fn head_off(&self, base: *const u8, p: *const u8) -> i32 {
        // SAFETY: `head_off` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::value::mbyte::reovim_utf_head_off(base, p, &raw const reovim_mbyte_host) }
    }
    #[inline]
    unsafe fn hash_add(
        &self,
        table: *mut HashTable,
        item: *mut crate::hashtab::HashItem,
        key: *const u8,
        hash: usize,
    ) {
        // SAFETY: `hash_add` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            let host = self.hash_host();
            crate::hashtab::reovim_hash_add_item_full(table, item, key, hash, &host);
        }
    }
    #[inline]
    unsafe fn hash_remove(&self, table: *mut HashTable, item: *mut crate::hashtab::HashItem) {
        // SAFETY: `hash_remove` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            let host = self.hash_host();
            crate::hashtab::reovim_hash_remove_full(table, item, &host);
        }
    }
    #[inline]
    unsafe fn hash_unlock(&self, table: *mut HashTable) {
        // SAFETY: `hash_unlock` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            let host = self.hash_host();
            crate::hashtab::reovim_hash_unlock_full(table, &host);
        }
    }
    #[inline]
    unsafe fn hash_clear(&self, table: *mut HashTable) {
        // SAFETY: `hash_clear` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            let host = self.hash_host();
            crate::hashtab::reovim_hash_clear(table, &host);
        }
    }
    #[inline]
    unsafe fn regfree(&self, prog: *mut c_void) {
        // SAFETY: `regfree` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            crate::regex::boundaries::reovim_regex_free_program(
                prog.cast(),
                &raw const reovim_regex_boundary_host,
            );
        }
    }
    #[inline]
    unsafe fn clear_option(&self, pp: *mut *mut u8) {
        // SAFETY: `clear_option` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::options::reovim_clear_string_option(pp, &raw const REOVIM_OPTION_HOST.0) }
    }
    #[inline]
    unsafe fn strdup_up(&self, s: *const u8) -> *mut u8 {
        // SAFETY: `strdup_up` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::text::reovim_save_upper(s, 0, false, crate::allocation::host()) }
    }
    #[inline]
    unsafe fn strndup(&self, s: *const u8, len: usize) -> *mut u8 {
        // SAFETY: `strndup` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::allocation::reovim_xstrnsave(s, len, crate::allocation::host()) }
    }
    #[inline]
    unsafe fn foldcase(&self, n: *mut u8, l: i32, b: *mut u8, c: i32) -> *mut u8 {
        // SAFETY: link-time L4 eval text upcall; caller satisfies editor invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_t_str_foldcase(n, l, b, c) }
    }
    #[inline]
    unsafe fn word(&self, p: *mut u8, b: *mut c_void) -> bool {
        // SAFETY: `word` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_t_vim_iswordp_buf(p, b) }
    }
    #[inline]
    unsafe fn message(&self, kind: i32) {
        // SAFETY: `message` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            if kind == 0 {
                (crate::value::typval_retired::reovim_value_message)(
                    c"E848: Too many syntax clusters".as_ptr().cast(),
                );
            } else {
                let text =
                    self.translate(c"No Syntax items defined for this buffer".as_ptr().cast());
                crate::message::reovim_msg(text, 0, &raw const reovim_message_core_host);
            }
        }
    }
    #[inline]
    unsafe fn puts(&self, s: *const u8) {
        // SAFETY: `puts` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::message::reovim_msg_puts(s, &raw const reovim_message_core_host) }
    }
    #[inline]
    unsafe fn title(&self, s: *const u8) {
        // SAFETY: `title` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::message::reovim_msg_puts_title(s, &raw const reovim_message_core_host) }
    }
    #[inline]
    unsafe fn puts_hl(&self, s: *const u8, hl: i32, hist: bool) {
        // SAFETY: `puts_hl` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            crate::message::reovim_msg_puts_hl(s, hl, hist, &raw const reovim_message_core_host)
        }
    }
    #[inline]
    unsafe fn putchar(&self, c: i32) {
        // SAFETY: `putchar` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::message::reovim_msg_putchar(c, &raw const reovim_message_core_host) }
    }
    #[inline]
    unsafe fn outnum(&self, n: i32) {
        // SAFETY: `outnum` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::message::reovim_msg_outnum(n, &raw const reovim_message_core_host) }
    }
    #[inline]
    unsafe fn advance_col(&self, col: i32) {
        // SAFETY: `advance_col` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::message::reovim_msg_advance(col, &raw const reovim_message_core_host) }
    }
    #[inline]
    unsafe fn outtrans(&self, s: *const u8) {
        // SAFETY: `outtrans` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            crate::message::reovim_msg_outtrans(s, 0, false, &raw const reovim_message_core_host);
        }
    }
    #[inline]
    unsafe fn translate(&self, s: *const u8) -> *const u8 {
        // SAFETY: `translate` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::value::typval_retired::reovim_value_translate(s) }
    }
    #[inline]
    unsafe fn list_kind(&self) {
        // SAFETY: `list_kind` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            crate::message::reovim_msg_ext_set_kind(
                c"list_cmd".as_ptr().cast(),
                &raw const reovim_message_core_host,
            );
        }
    }
    #[inline]
    unsafe fn error(&self, kind: i32, s: *const u8) {
        // SAFETY: `error` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            let _v = &*self.values();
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
                    crate::message::reovim_msg(s, 0, &raw const reovim_message_core_host);
                }
                _ => {}
            }
        }
    }
    #[inline]
    unsafe fn find_nextcmd(&self, p: *const u8) -> *mut u8 {
        // SAFETY: `find_nextcmd` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_find_nextcmd(p) }
    }
    #[inline]
    unsafe fn check_nextcmd(&self, p: *mut u8) -> *mut u8 {
        // SAFETY: `check_nextcmd` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_check_nextcmd(p) }
    }
    #[inline]
    unsafe fn unlet(&self, name: *const u8, len: usize, force: bool) -> i32 {
        // SAFETY: link-time L4 eval upcall; caller satisfies editor invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_p_do_unlet(name, len, force) }
    }
    #[inline]
    unsafe fn duplicate(&self, s: *const u8) -> *mut u8 {
        // SAFETY: `duplicate` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::allocation::xstrdup(s) }
    }
    #[inline]
    unsafe fn init_chartab(&self, b: *mut c_void, global: bool) -> bool {
        // SAFETY: `init_chartab` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_t_buf_init_chartab(b, global) != 0 }
    }
    #[inline]
    unsafe fn keyword_query(&self) {
        // SAFETY: `keyword_query` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            let text = self.translate(c"syntax iskeyword not set".as_ptr().cast());
            crate::message::reovim_msg_outtrans(
                text,
                0,
                false,
                &raw const reovim_message_core_host,
            );
        }
    }
    #[inline]
    unsafe fn command(&self, cmd: *const u8) -> i32 {
        // SAFETY: `command` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(cmd) }
    }
    #[inline]
    unsafe fn syntax_event(&self, name: *mut u8, buffer: *mut c_void) {
        // SAFETY: `syntax_event` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            let fname = *buffer
                .cast::<u8>()
                .add(crate::value::window::BUF_FNAME)
                .cast::<*mut u8>();
            crate::autocmd::dispatch::reovim_autocmd_apply(
                110,
                name,
                fname,
                true,
                buffer,
                &raw const reovim_autocmd_dispatch_host,
            );
        }
    }
    #[inline]
    unsafe fn get_var(&self, name: *const u8) -> *mut u8 {
        // SAFETY: `get_var` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_var_value(name) }
    }
    #[inline]
    unsafe fn set_var(&self, name: *const u8, value: *mut u8) {
        // SAFETY: `set_var` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_internal_str(name, value);
        }
    }
    #[inline]
    unsafe fn format_source(&self, p: *mut u8, size: usize, name: *const u8) {
        // SAFETY: `format_source` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            snprintf(p, size, self.syntax_fname(), name);
        }
    }
    #[inline]
    unsafe fn profile_msg(&self, tm: u64) -> *const u8 {
        // SAFETY: Thread-local scratch buffer is 32 bytes wide and outlives the immediate formatting call.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_profile_msg(
                tm,
                PROFILE_MSG_BUF.with(|buf| buf.get().cast::<u8>()),
                32,
            )
        }
    }
    #[inline]
    unsafe fn profile_divide(&self, tm: u64, count: i32) -> u64 {
        // SAFETY: pure arithmetic profile division via L4 link-time upcall.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_profile_divide(tm, count) }
    }
    #[inline]
    unsafe fn outtrans_len(&self, s: *const u8, n: i32) {
        // SAFETY: `outtrans_len` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            crate::message::reovim_msg_outtrans_len(
                s,
                n,
                0,
                false,
                &raw const reovim_message_core_host,
            );
        }
    }
    #[inline]
    unsafe fn digits(&self, pp: *mut *mut u8, strict: bool, def: i32) -> i32 {
        // SAFETY: link-time L4 eval text upcall; caller satisfies editor invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_t_getdigits_int(pp, strict, def) }
    }
    #[inline]
    unsafe fn path_absolute(&self, p: *const u8) -> bool {
        // SAFETY: `path_absolute` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { reovim_state::paths::native_paths().is_absolute(p) }
    }
    #[inline]
    unsafe fn plain_error(&self, error: *const u8) {
        // SAFETY: `plain_error` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe { (crate::value::typval_retired::reovim_value_message)(error) }
    }
    #[inline]
    unsafe fn printable(&self, c: i32) -> bool {
        // SAFETY: `printable` upholds native syntax pointer, GArray, and host lifetime invariants.
        unsafe {
            if c < 0x100 {
                c > 0
                    && (*crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab().add(c as usize)
                        & 0x10)
                        != 0
            } else {
                crate::unicode::reovim_isprint(
                    c,
                    crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab(),
                )
            }
        }
    }
    #[inline]
    unsafe fn digits32(&self, pp: *mut *mut u8, strict: bool, def: i32) -> i32 {
        // SAFETY: link-time L4 eval text upcall; caller satisfies editor invariants.
        unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_t_getdigits_int32(pp, strict, def) }
    }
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
    fn uppercase_into_appends_nul_and_reuses_buffer() {
        let mut buf = Vec::new();
        assert_eq!(uppercase_into(&mut buf, b"MatchGroup"), b"MATCHGROUP");
        assert_eq!(buf.last(), Some(&0));
        assert_eq!(uppercase_into(&mut buf, b"start"), b"START");
        assert_eq!(buf, b"START\0");
    }

    #[test]
    fn id_list_slice_handles_null_and_terminated() {
        // SAFETY: Null pointer is explicitly handled by `id_list_slice`.
        assert_eq!(unsafe { id_list_slice(ptr::null()) }, &[]);
        let data = [10i16, 20, 30, 0];
        // SAFETY: `data` is `0`-terminated.
        assert_eq!(unsafe { id_list_slice(data.as_ptr()) }, &[10, 20, 30]);
    }
}
