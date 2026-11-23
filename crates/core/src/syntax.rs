//! Syntax state uses native storage and preserves state transitions across callbacks.
use crate::garray::{self, GArray};
use crate::hashtab::HashTable;
use crate::regex::{ExtMatch, Pos};
use core::ffi::c_void;
use core::mem::{self, ManuallyDrop};
use core::ptr;
#[repr(C)]
pub struct SyntaxHost {
    pub array: *const crate::garray::ArrayHost,
    pub values: *const crate::value::ValueHost,
    pub regex: *const crate::regex::RegexHost,
    pub syn_tm: *mut *mut u64,
    pub current_syn_inc_tag: *mut i32,
    pub running_syn_inc_tag: *mut i32,
    pub syn_time_on: *mut bool,
    pub did_syntax_onoff: *mut bool,
    pub display_tick: *const u64,
    pub rows: *const i32,
    pub empty_option: *mut u8,
    pub changedtick: *mut i64,
    pub block_isk: usize,
    pub block_chartab: usize,
    pub win_s: usize,
    pub win_buffer: usize,
    pub win_next: usize,
    pub win_fdn: usize,
    pub buf_chartab: usize,
    pub buf_lines: usize,
    pub buf_smc: usize,
    pub buf_mod_top: usize,
    pub buf_mod_bot: usize,
    pub buf_mod_xlines: usize,
    pub buf_s: usize,
    pub buf_changedtick: usize,
    pub curwin: *mut *mut c_void,
    pub curbuf: *mut *mut c_void,
    pub curtab: *mut *mut c_void,
    pub tab_firstwin: usize,
    pub first_win: *mut *mut c_void,
    pub id_attr: unsafe extern "C" fn(i32) -> i32,
    pub win_cursor: usize,
    pub got_int: *const bool,
    pub find_comment: unsafe extern "C" fn(i32) -> *mut c_void,
    pub depth: *mut i32,
    pub hash_removed: *const u8,
    pub last_matchgroup: *mut i32,
    pub msg_col: *const i32,
    pub columns: *const i32,
    pub group_name: unsafe extern "C" fn(i32) -> *mut u8,
    pub group_count: unsafe extern "C" fn() -> i32,
    pub group_link: unsafe extern "C" fn(i32) -> i32,
    pub list_header: unsafe extern "C" fn(bool, i32, i32, bool) -> bool,
    pub redraw: unsafe extern "C" fn(*mut c_void, i32),
    pub redraw_buffer: unsafe extern "C" fn(i32),
    pub init_highlight: unsafe extern "C" fn(bool, bool),
    pub group_id: unsafe extern "C" fn(*const u8, usize) -> i32,
    pub ex_arg: usize,
    pub ex_skip: usize,
    pub ex_nextcmd: usize,
    pub buf_isk: usize,
    pub syntax_fname: *const u8,
    pub directory_highlight: i32,
    pub syn_cmdlinep: *mut *mut *mut u8,
    pub emsg_skip: *mut i32,
    pub ex_cmdlinep: usize,
    pub block_size: usize,
    pub win_spell: usize,
    pub block_spc: usize,
    pub block_spf: usize,
    pub block_spl: usize,
    pub block_spo: usize,
    pub subcommand_count: unsafe extern "C" fn() -> usize,
    pub subcommand_name: unsafe extern "C" fn(usize) -> *mut u8,
    pub subcommand_call: unsafe extern "C" fn(usize, *mut c_void, i32),
    pub expand_what: *mut i32,
    pub include_link: *mut i32,
    pub include_default: *mut i32,
    pub include_none: *mut i32,
    pub xp_context: usize,
    pub xp_pattern: usize,
    pub xp_buf: usize,
    pub xp_buf_len: usize,
    pub expand_syntax: i32,
    pub expand_highlight: i32,
    pub expand_nothing: i32,
    pub cpo: *mut *mut u8,
    pub ex_argt: usize,
    pub separate_nextcmd: unsafe extern "C" fn(*mut c_void),
    pub expand_filename: unsafe extern "C" fn(*mut c_void, *mut *mut u8, *mut *const u8) -> i32,
    pub source: unsafe extern "C" fn(*mut u8) -> i32,
    pub runtime: unsafe extern "C" fn(*mut u8) -> i32,
    pub check_group: unsafe extern "C" fn(*const u8, usize) -> i32,
    pub keyword_trailing_error: unsafe extern "C" fn(*const u8, *const u8),
    pub try_next_column: *mut bool,
    pub runtime_state: *mut SynRuntime,
}
macro_rules! export {
 (entry $c_name:literal, $entry:ident, $symbol:ident, $kernel:ident, ($($n:ident:$ty:ty),*)->$ret:ty) => {
 /// # Safety
 /// The caller supplies native layouts and live pointers following the original C contract.
 pub unsafe extern "C" fn $symbol($($n:$ty,)*host:*const SyntaxHost)->$ret {
  unsafe { $kernel(&*host,$($n),*) }
 }
 /// # Safety
 /// Retains Neovim's C syntax.c entry point contract.
 #[unsafe(export_name = $c_name)]
 pub unsafe extern "C" fn $entry($($n:$ty),*)->$ret {
  unsafe { $kernel(&reovim_syntax_host,$($n),*) }
 }
 };
 (entry_keep $c_name:literal, $entry:ident, $symbol:ident, $kernel:ident, ($($n:ident:$ty:ty),*)->$ret:ty) => {
 /// # Safety
 /// The caller supplies native layouts and live pointers following the original C contract.
 #[unsafe(no_mangle)]
 pub unsafe extern "C" fn $symbol($($n:$ty,)*host:*const SyntaxHost)->$ret {
  unsafe { $kernel(&*host,$($n),*) }
 }
 /// # Safety
 /// Retains Neovim's C syntax.c entry point contract.
 #[unsafe(export_name = $c_name)]
 pub unsafe extern "C" fn $entry($($n:$ty),*)->$ret {
  unsafe { $kernel(&reovim_syntax_host,$($n),*) }
 }
 };
 ($symbol:ident,$kernel:ident,($($n:ident:$ty:ty),*)->$ret:ty) => {
 /// # Safety
 /// The caller supplies native layouts and live pointers following the original C contract.
 pub unsafe extern "C" fn $symbol($($n:$ty,)*host:*const SyntaxHost)->$ret {
  unsafe { $kernel(&*host,$($n),*) }
 }
 };
}

#[inline]
unsafe fn empty_option(h: &SyntaxHost) -> *mut u8 {
    unsafe {
        if h.empty_option.is_null() {
            reovim_option_host.empty
        } else {
            h.empty_option
        }
    }
}
#[inline]
unsafe fn include_link_ptr(h: &SyntaxHost) -> *mut i32 {
    unsafe {
        if h.include_link.is_null() {
            reovim_highlight_group_host.include_link.cast_mut()
        } else {
            h.include_link
        }
    }
}
#[inline]
unsafe fn include_default_ptr(h: &SyntaxHost) -> *mut i32 {
    unsafe {
        if h.include_default.is_null() {
            reovim_highlight_group_host.include_default.cast_mut()
        } else {
            h.include_default
        }
    }
}
#[inline]
unsafe fn include_none_ptr(h: &SyntaxHost) -> *mut i32 {
    unsafe {
        if h.include_none.is_null() {
            reovim_highlight_group_host.include_none.cast_mut()
        } else {
            h.include_none
        }
    }
}
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}
unsafe fn load<T: Copy>(p: *mut c_void, offset: usize) -> T {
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
    unsafe {
        ((*h.runtime_state).current_state)
            .data
            .cast::<StateItem>()
            .add(i as usize)
    }
}
unsafe fn pattern(h: &SyntaxHost, i: i32) -> *mut SynPattern {
    unsafe {
        (*(*h.runtime_state).syn_block)
            .patterns
            .data
            .cast::<SynPattern>()
            .add(i as usize)
    }
}
unsafe fn saved(p: *mut SynState) -> *mut BufState {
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
unsafe fn syn_set_timeout(h: &SyntaxHost, tm: *mut u64) {
    unsafe {
        *h.syn_tm = tm;
    }
}
export!(entry "syn_set_timeout", entry_syn_set_timeout, reovim_syn_set_timeout, syn_set_timeout,(tm:*mut u64)->());
unsafe fn clear_syn_state(h: &SyntaxHost, p: *mut SynState) {
    unsafe {
        let data = saved(p);
        let count = if (*p).len > 7 {
            (*ptr::addr_of_mut!((*p).storage.array).cast::<GArray>()).len
        } else {
            (*p).len
        };
        for i in 0..count {
            crate::regex::reovim_unref_extmatch((*data.add(i as usize)).extmatch, h.regex);
        }
        if (*p).len > 7 {
            garray::clear(h.array, ptr::addr_of_mut!((*p).storage.array).cast());
        }
    }
}
export!(reovim_clear_syn_state,clear_syn_state,(p:*mut SynState)->());
unsafe fn clear_current_state(h: &SyntaxHost) {
    unsafe {
        for i in 0..((*h.runtime_state).current_state).len {
            crate::regex::reovim_unref_extmatch((*item(h, i)).extmatch, h.regex);
        }
        garray::clear(h.array, ptr::addr_of_mut!((*h.runtime_state).current_state));
    }
}
export!(reovim_clear_current_state,clear_current_state,()->());
unsafe fn invalidate_current_state(h: &SyntaxHost) {
    unsafe {
        clear_current_state(h);
        ((*h.runtime_state).current_state).itemsize = 0;
        (*h.runtime_state).current_next_list = ptr::null_mut();
        (*h.runtime_state).keepend_level = -1;
    }
}
export!(reovim_invalidate_current_state,invalidate_current_state,()->());
unsafe fn validate_current_state(h: &SyntaxHost) {
    unsafe {
        ((*h.runtime_state).current_state).itemsize = mem::size_of::<StateItem>() as i32;
        garray::reovim_ga_set_growsize(
            h.array,
            ptr::addr_of_mut!((*h.runtime_state).current_state),
            3,
        );
    }
}
export!(reovim_validate_current_state,validate_current_state,()->());
unsafe fn save_chartab(h: &SyntaxHost, table: *mut u8) {
    unsafe {
        if load::<*mut u8>(((*h.runtime_state).syn_block).cast(), h.block_isk) == empty_option(h) {
            return;
        }
        ptr::copy(
            field::<u8>((*h.runtime_state).syn_buf, h.buf_chartab),
            table,
            32,
        );
        let block = load::<*mut SynBlock>((*h.runtime_state).syn_win, h.win_s);
        ptr::copy(
            field::<u8>(block.cast(), h.block_chartab),
            field::<u8>((*h.runtime_state).syn_buf, h.buf_chartab),
            32,
        );
    }
}
unsafe fn restore_chartab(h: &SyntaxHost, table: *mut u8) {
    unsafe {
        let block = load::<*mut SynBlock>((*h.runtime_state).syn_win, h.win_s);
        if load::<*mut u8>(block.cast(), h.block_isk) != empty_option(h) {
            ptr::copy(
                table,
                field::<u8>((*h.runtime_state).syn_buf, h.buf_chartab),
                32,
            );
        }
    }
}
export!(reovim_save_chartab,save_chartab,(table:*mut u8)->());
export!(reovim_restore_chartab,restore_chartab,(table:*mut u8)->());
unsafe fn syn_stack_free_block(h: &SyntaxHost, block: *mut SynBlock) {
    unsafe {
        if (*block).state_array.is_null() {
            return;
        }
        let mut p = (*block).first;
        while !p.is_null() {
            clear_syn_state(h, p);
            p = (*p).next;
        }
        ((*h.values).free)((*block).state_array.cast());
        (*block).state_array = ptr::null_mut();
        (*block).first = ptr::null_mut();
        (*block).state_len = 0;
    }
}
export!(reovim_syn_stack_free_block,syn_stack_free_block,(block:*mut SynBlock)->());
unsafe fn syn_stack_free_all(h: &SyntaxHost, block: *mut SynBlock) {
    unsafe {
        syn_stack_free_block(h, block);
        let mut window = *h.first_win;
        while !window.is_null() {
            if load::<*mut SynBlock>(window, h.win_s) == block && h.fold_syntax(window) {
                h.fold_update(window);
            }
            window = load(window, h.win_next);
        }
    }
}
export!(entry "syn_stack_free_all", entry_syn_stack_free_all, reovim_syn_stack_free_all, syn_stack_free_all,(block:*mut SynBlock)->());
unsafe fn syn_stack_free_entry(h: &SyntaxHost, block: *mut SynBlock, p: *mut SynState) {
    unsafe {
        clear_syn_state(h, p);
        (*p).next = (*block).firstfree;
        (*block).firstfree = p;
        (*block).free_count += 1;
    }
}
export!(reovim_syn_stack_free_entry,syn_stack_free_entry,(block:*mut SynBlock,p:*mut SynState)->());
unsafe fn syn_stack_find_entry(h: &SyntaxHost, lnum: i32) -> *mut SynState {
    unsafe {
        let mut previous = ptr::null_mut();
        let mut p = (*(*h.runtime_state).syn_block).first;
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
    unsafe {
        let mut previous: *mut SynState = ptr::null_mut();
        let mut p = (*block).first;
        while !p.is_null() {
            if (*p).lnum + (*block).sync_linebreaks > load::<i32>(buffer, h.buf_mod_top) {
                let n = (*p).lnum + load::<i32>(buffer, h.buf_mod_xlines);
                if n <= load::<i32>(buffer, h.buf_mod_bot) {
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
                if (*p).change_lnum != 0 && (*p).change_lnum > load::<i32>(buffer, h.buf_mod_top) {
                    if (*p).change_lnum + load::<i32>(buffer, h.buf_mod_xlines)
                        > load::<i32>(buffer, h.buf_mod_top)
                    {
                        (*p).change_lnum += load::<i32>(buffer, h.buf_mod_xlines);
                    } else {
                        (*p).change_lnum = load(buffer, h.buf_mod_top);
                    }
                }
                if (*p).change_lnum == 0 || (*p).change_lnum < load::<i32>(buffer, h.buf_mod_bot) {
                    (*p).change_lnum = load(buffer, h.buf_mod_bot);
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
    unsafe {
        let block = field::<SynBlock>(buffer, h.buf_s);
        syn_stack_apply_changes_block(h, block, buffer);
        let mut window = *h.first_win;
        while !window.is_null() {
            if load::<*mut c_void>(window, h.win_buffer) == buffer
                && load::<*mut SynBlock>(window, h.win_s) != block
            {
                syn_stack_apply_changes_block(h, load(window, h.win_s), buffer);
            }
            window = load(window, h.win_next);
        }
    }
}
export!(entry "syn_stack_apply_changes", entry_syn_stack_apply_changes, reovim_syn_stack_apply_changes, syn_stack_apply_changes,(buffer:*mut c_void)->());
unsafe fn syn_stack_cleanup(h: &SyntaxHost) -> bool {
    unsafe {
        if (*(*h.runtime_state).syn_block).first.is_null() {
            return false;
        }
        let distance = if (*(*h.runtime_state).syn_block).state_len <= *h.rows {
            999999
        } else {
            load::<i32>((*h.runtime_state).syn_buf, h.buf_lines)
                / ((*(*h.runtime_state).syn_block).state_len - *h.rows)
                + 1
        };
        let mut tick = (*(*h.runtime_state).syn_block).last_tick;
        let mut above = false;
        let mut previous = (*(*h.runtime_state).syn_block).first;
        let mut p = (*previous).next;
        while !p.is_null() {
            if (*previous).lnum + distance > (*p).lnum {
                if (*p).tick > (*(*h.runtime_state).syn_block).last_tick {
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
        previous = (*(*h.runtime_state).syn_block).first;
        p = (*previous).next;
        while !p.is_null() {
            if (*p).tick == tick && (*previous).lnum + distance > (*p).lnum {
                (*previous).next = (*p).next;
                syn_stack_free_entry(h, (*h.runtime_state).syn_block, p);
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
    unsafe {
        let mut len = (load::<i32>((*h.runtime_state).syn_buf, h.buf_lines) / 16 + *h.rows * 2)
            .clamp(150, 1000);
        if (*(*h.runtime_state).syn_block).state_len <= len * 2
            && (*(*h.runtime_state).syn_block).state_len >= len
        {
            return;
        }
        len = load::<i32>((*h.runtime_state).syn_buf, h.buf_lines);
        len = ((len + len / 2) / 16 + *h.rows * 2).clamp(150, 1000);
        if !(*(*h.runtime_state).syn_block).state_array.is_null() {
            while (*(*h.runtime_state).syn_block).state_len
                - (*(*h.runtime_state).syn_block).free_count
                + 2
                > len
                && syn_stack_cleanup(h)
            {}
            len = len.max(
                (*(*h.runtime_state).syn_block).state_len
                    - (*(*h.runtime_state).syn_block).free_count
                    + 2,
            );
        }
        let array =
            ((*h.values).calloc)(len as usize, mem::size_of::<SynState>()).cast::<SynState>();
        let mut count = 0usize;
        let mut source = (*(*h.runtime_state).syn_block).first;
        if !(*(*h.runtime_state).syn_block).state_array.is_null() {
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
            (*(*h.runtime_state).syn_block).first = array;
            (*(*h.runtime_state).syn_block).free_count = len - count as i32;
        } else {
            (*(*h.runtime_state).syn_block).first = ptr::null_mut();
            (*(*h.runtime_state).syn_block).free_count = len;
        }
        (*(*h.runtime_state).syn_block).firstfree = array.add(count);
        for i in count..len as usize {
            (*array.add(i)).next = array.add(i + 1);
        }
        (*array.add(len as usize - 1)).next = ptr::null_mut();
        ((*h.values).free)((*(*h.runtime_state).syn_block).state_array.cast());
        (*(*h.runtime_state).syn_block).state_array = array;
        (*(*h.runtime_state).syn_block).state_len = len;
    }
}
export!(reovim_syn_stack_alloc,syn_stack_alloc,()->());
unsafe fn store_current_state(h: &SyntaxHost) -> *mut SynState {
    unsafe {
        let mut state = syn_stack_find_entry(h, (*h.runtime_state).current_lnum);
        let mut i = ((*h.runtime_state).current_state).len - 1;
        while i >= 0 {
            let si = item(h, i);
            if (*si).highlight_start.line >= (*h.runtime_state).current_lnum
                || (*si).match_end.line >= (*h.runtime_state).current_lnum
                || (*si).highlight_end.line >= (*h.runtime_state).current_lnum
                || ((*si).end_idx != 0 && (*si).end_of_end.line >= (*h.runtime_state).current_lnum)
            {
                break;
            }
            i -= 1;
        }
        if i >= 0 {
            if !state.is_null() {
                if (*(*h.runtime_state).syn_block).first == state {
                    (*(*h.runtime_state).syn_block).first = (*state).next;
                } else {
                    let mut previous = (*(*h.runtime_state).syn_block).first;
                    while !previous.is_null() && (*previous).next != state {
                        previous = (*previous).next;
                    }
                    if !previous.is_null() {
                        (*previous).next = (*state).next;
                    }
                }
                syn_stack_free_entry(h, (*h.runtime_state).syn_block, state);
                state = ptr::null_mut();
            }
        } else if state.is_null() || (*state).lnum != (*h.runtime_state).current_lnum {
            if (*(*h.runtime_state).syn_block).free_count == 0 {
                syn_stack_cleanup(h);
                state = syn_stack_find_entry(h, (*h.runtime_state).current_lnum);
            }
            if (*(*h.runtime_state).syn_block).free_count == 0 {
                state = ptr::null_mut();
            } else {
                let entry = (*(*h.runtime_state).syn_block).firstfree;
                (*(*h.runtime_state).syn_block).firstfree = (*entry).next;
                (*(*h.runtime_state).syn_block).free_count -= 1;
                if state.is_null() {
                    (*entry).next = (*(*h.runtime_state).syn_block).first;
                    (*(*h.runtime_state).syn_block).first = entry;
                } else {
                    (*entry).next = (*state).next;
                    (*state).next = entry;
                }
                state = entry;
                (*state).len = 0;
                (*state).lnum = (*h.runtime_state).current_lnum;
            }
        }
        if !state.is_null() {
            clear_syn_state(h, state);
            (*state).len = ((*h.runtime_state).current_state).len;
            if ((*h.runtime_state).current_state).len > 7 {
                let array = ptr::addr_of_mut!((*state).storage.array).cast::<GArray>();
                garray::reovim_ga_init(h.array, array, mem::size_of::<BufState>() as i32, 1);
                garray::grow(h.array, array, ((*h.runtime_state).current_state).len);
                (*array).len = ((*h.runtime_state).current_state).len;
            }
            let data = saved(state);
            for i in 0..(*state).len {
                let si = item(h, i);
                let output = data.add(i as usize);
                (*output).idx = (*si).idx;
                (*output).flags = (*si).flags;
                (*output).seqnr = (*si).seqnr;
                (*output).cchar = (*si).cchar;
                (*output).extmatch = crate::regex::reovim_ref_extmatch((*si).extmatch, h.regex);
            }
            (*state).next_flags = (*h.runtime_state).current_next_flags;
            (*state).next_list = (*h.runtime_state).current_next_list;
            (*state).tick = *h.display_tick;
            (*state).change_lnum = 0;
        }
        (*h.runtime_state).current_state_stored = true;
        state
    }
}
export!(reovim_store_current_state,store_current_state,()->*mut SynState);
unsafe fn load_current_state(h: &SyntaxHost, from: *mut SynState) {
    unsafe {
        clear_current_state(h);
        validate_current_state(h);
        (*h.runtime_state).keepend_level = -1;
        if (*from).len != 0 {
            garray::grow(
                h.array,
                ptr::addr_of_mut!((*h.runtime_state).current_state),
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
                (*si).extmatch = crate::regex::reovim_ref_extmatch((*source).extmatch, h.regex);
                if (*h.runtime_state).keepend_level < 0 && (*si).flags & HL_KEEPEND != 0 {
                    (*h.runtime_state).keepend_level = i;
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
            ((*h.runtime_state).current_state).len = (*from).len;
        }
        (*h.runtime_state).current_next_list = (*from).next_list;
        (*h.runtime_state).current_next_flags = (*from).next_flags;
        (*h.runtime_state).current_lnum = (*from).lnum;
    }
}
export!(reovim_load_current_state,load_current_state,(from:*mut SynState)->());
unsafe fn syn_stack_equal(h: &SyntaxHost, state: *mut SynState) -> bool {
    unsafe {
        if (*state).len != ((*h.runtime_state).current_state).len
            || (*state).next_list != (*h.runtime_state).current_next_list
        {
            return false;
        }
        let data = saved(state);
        let mut i = ((*h.runtime_state).current_state).len;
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
    unsafe {
        if (*h.runtime_state).syn_block != load::<*mut SynBlock>(window, h.win_s) {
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
    unsafe {
        let mut changed = true;
        if ((*h.runtime_state).current_state).itemsize != 0
            && lnum == (*h.runtime_state).current_lnum + 1
        {
            let state = syn_stack_find_entry(h, lnum);
            if !state.is_null() && (*state).lnum == lnum {
                syn_finish_line(h, false);
                if syn_stack_equal(h, state) {
                    changed = false;
                }
                (*h.runtime_state).current_lnum += 1;
                store_current_state(h);
            }
        }
        changed
    }
}
export!(entry "syntax_check_changed", entry_syntax_check_changed, reovim_syntax_check_changed, syntax_check_changed,(lnum:i32)->bool);
unsafe fn update_si_attr(h: &SyntaxHost, index: i32) {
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
        (*si).attr = (h.id_attr)((*si).id);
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
    unsafe {
        if (*h.runtime_state).keepend_level < 0 {
            return;
        }
        let mut i = ((*h.runtime_state).current_state).len - 1;
        while i > (*h.runtime_state).keepend_level {
            if (*item(h, i)).flags & HL_EXTEND != 0 {
                break;
            }
            i -= 1;
        }
        let mut max = Pos { line: 0, col: 0 };
        let mut highlight = Pos { line: 0, col: 0 };
        while i < ((*h.runtime_state).current_state).len {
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
    unsafe {
        if (*si).idx < 0 || (!force && (*si).match_end.line >= (*h.runtime_state).current_lnum) {
            return;
        }
        let mut highlight = mem::MaybeUninit::<Pos>::uninit();
        let mut end_end = mem::MaybeUninit::<Pos>::uninit();
        let mut end_index = 0;
        let mut start = Pos {
            line: (*h.runtime_state).current_lnum,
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
                (*si).match_end.line = (*h.runtime_state).current_lnum;
                (*si).match_end.col =
                    h.line_len((*h.runtime_state).syn_buf, (*h.runtime_state).current_lnum);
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
    unsafe {
        garray::grow(
            h.array,
            ptr::addr_of_mut!((*h.runtime_state).current_state),
            1,
        );
        let si = item(h, ((*h.runtime_state).current_state).len);
        ((*h.runtime_state).current_state).len += 1;
        ptr::write_bytes(si, 0, 1);
        (*si).idx = index;
    }
}
export!(reovim_push_current_state,push_current_state,(index:i32)->());
unsafe fn pop_current_state(h: &SyntaxHost) {
    unsafe {
        if ((*h.runtime_state).current_state).len != 0 {
            crate::regex::reovim_unref_extmatch(
                (*item(h, ((*h.runtime_state).current_state).len - 1)).extmatch,
                h.regex,
            );
            ((*h.runtime_state).current_state).len -= 1;
        }
        (*h.runtime_state).next_match_idx = -1;
        if (*h.runtime_state).keepend_level >= ((*h.runtime_state).current_state).len {
            (*h.runtime_state).keepend_level = -1;
        }
    }
}
export!(reovim_pop_current_state,pop_current_state,()->());
unsafe fn syn_update_ends(h: &SyntaxHost, start_of_line: bool) {
    unsafe {
        if start_of_line {
            for i in 0..((*h.runtime_state).current_state).len {
                let si = item(h, i);
                if (*si).idx >= 0
                    && (*pattern(h, (*si).idx)).kind == 1
                    && (*si).match_end.line < (*h.runtime_state).current_lnum
                {
                    (*si).flags |= HL_MATCHCONT;
                    (*si).match_end = Pos { line: 0, col: 0 };
                    (*si).highlight_end = (*si).match_end;
                    (*si).ends = 1;
                }
            }
        }
        let mut i = ((*h.runtime_state).current_state).len - 1;
        if (*h.runtime_state).keepend_level >= 0 {
            while i > (*h.runtime_state).keepend_level {
                if (*item(h, i)).flags & HL_EXTEND != 0 {
                    break;
                }
                i -= 1;
            }
        }
        let mut seen_keepend = false;
        while i < ((*h.runtime_state).current_state).len {
            let si = item(h, i);
            if (*si).flags & HL_KEEPEND != 0
                || (seen_keepend && !start_of_line)
                || (i == ((*h.runtime_state).current_state).len - 1 && start_of_line)
            {
                (*si).highlight_start = Pos {
                    line: (*h.runtime_state).current_lnum,
                    col: 0,
                };
                if (*si).flags & HL_MATCHCONT == 0 {
                    update_si_end(h, si, (*h.runtime_state).current_col, !start_of_line);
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
    unsafe {
        (*h.runtime_state).current_finished = false;
        (*h.runtime_state).current_col = 0;
        if ((*h.runtime_state).current_state).len != 0 {
            syn_update_ends(h, true);
            check_state_ends(h);
        }
        (*h.runtime_state).next_match_idx = -1;
        (*h.runtime_state).current_line_id = ((*h.runtime_state).current_line_id).wrapping_add(1);
        (*h.runtime_state).next_seqnr = 1;
    }
}
export!(reovim_syn_start_line,syn_start_line,()->());
unsafe fn syn_getcurline(h: &SyntaxHost) -> *mut u8 {
    unsafe { h.line((*h.runtime_state).syn_buf, (*h.runtime_state).current_lnum) }
}
export!(reovim_syn_getcurline,syn_getcurline,()->*mut u8);
unsafe fn syn_getcurline_len(h: &SyntaxHost) -> i32 {
    unsafe { h.line_len((*h.runtime_state).syn_buf, (*h.runtime_state).current_lnum) }
}
export!(reovim_syn_getcurline_len,syn_getcurline_len,()->i32);
unsafe fn syn_finish_line(h: &SyntaxHost, syncing: bool) -> bool {
    unsafe {
        while !(*h.runtime_state).current_finished {
            syn_current_attr(h, syncing, false, ptr::null_mut(), false);
            if syncing && ((*h.runtime_state).current_state).len != 0 {
                let si = item(h, ((*h.runtime_state).current_state).len - 1);
                if (*si).idx >= 0 && (*pattern(h, (*si).idx)).flags & HL_SYNC != 0 {
                    return true;
                }
                let old = (*h.runtime_state).current_col;
                if *syn_getcurline(h).add((*h.runtime_state).current_col as usize) != 0 {
                    (*h.runtime_state).current_col += 1;
                }
                check_state_ends(h);
                (*h.runtime_state).current_col = old;
            }
            (*h.runtime_state).current_col += 1;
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
    unsafe {
        let mut attr = 0;
        if !can_spell.is_null() {
            *can_spell = if (*(*h.runtime_state).syn_block).spell == 0 {
                (*(*h.runtime_state).syn_block).spell_cluster == 0
            } else {
                (*(*h.runtime_state).syn_block).spell == 1
            };
        }
        if (*(*h.runtime_state).syn_block).state_array.is_null() {
            return 0;
        }
        let maximum = load::<i64>((*h.runtime_state).syn_buf, h.buf_smc);
        if maximum > 0 && column >= maximum as i32 {
            clear_current_state(h);
            (*h.runtime_state).current_id = 0;
            (*h.runtime_state).current_trans_id = 0;
            (*h.runtime_state).current_flags = 0;
            (*h.runtime_state).current_seqnr = 0;
            return 0;
        }
        if ((*h.runtime_state).current_state).itemsize == 0 {
            validate_current_state(h);
        }
        while (*h.runtime_state).current_col <= column {
            attr = syn_current_attr(
                h,
                false,
                true,
                can_spell,
                (*h.runtime_state).current_col == column && keep_state,
            );
            (*h.runtime_state).current_col += 1;
        }
        attr
    }
}
export!(entry_keep "get_syntax_attr", entry_get_syntax_attr, reovim_get_syntax_attr, get_syntax_attr,(column:i32,can_spell:*mut bool,keep_state:bool)->i32);
unsafe fn did_match_already(h: &SyntaxHost, index: i32, array: *mut GArray) -> bool {
    unsafe {
        for i in (0..((*h.runtime_state).current_state).len).rev() {
            let si = item(h, i);
            if (*si).start_col == (*h.runtime_state).current_col
                && (*si).match_lnum == (*h.runtime_state).current_lnum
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
    unsafe {
        if window != (*h.runtime_state).syn_win
            || load::<*mut c_void>(window, h.win_buffer) != (*h.runtime_state).syn_buf
            || line != (*h.runtime_state).current_lnum
            || column < (*h.runtime_state).current_col
        {
            syntax_start(h, window, line);
        } else if column > (*h.runtime_state).current_col {
            (*h.runtime_state).next_match_idx = -1;
        }
        get_syntax_attr(h, column, spell, keep != 0);
        if trans != 0 {
            (*h.runtime_state).current_trans_id
        } else {
            (*h.runtime_state).current_id
        }
    }
}
export!(entry "syn_get_id", entry_syn_get_id, reovim_syn_get_id, syn_get_id,(window:*mut c_void,line:i32,column:i32,trans:i32,spell:*mut bool,keep:i32)->i32);
unsafe fn get_syntax_info(h: &SyntaxHost, sequence: *mut i32) -> i32 {
    unsafe {
        *sequence = (*h.runtime_state).current_seqnr;
        (*h.runtime_state).current_flags
    }
}
export!(entry_keep "get_syntax_info", entry_get_syntax_info, reovim_get_syntax_info, get_syntax_info,(sequence:*mut i32)->i32);
unsafe fn syn_get_concealed_id(h: &SyntaxHost, window: *mut c_void, line: i32, column: i32) -> i32 {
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
    unsafe {
        if index >= ((*h.runtime_state).current_state).len {
            invalidate_current_state(h);
            (*h.runtime_state).current_col = i32::MAX;
            return -1;
        }
        (*item(h, index)).id
    }
}
export!(entry "syn_get_stack_item", entry_syn_get_stack_item, reovim_syn_get_stack_item, syn_get_stack_item,(index:i32)->i32);
unsafe fn syn_cur_foldlevel(h: &SyntaxHost) -> i32 {
    unsafe {
        let mut level = 0;
        for i in 0..((*h.runtime_state).current_state).len {
            if (*item(h, i)).flags & HL_FOLD != 0 {
                level += 1;
            }
        }
        level
    }
}
export!(reovim_syn_cur_foldlevel,syn_cur_foldlevel,()->i32);
unsafe fn syn_get_foldlevel(h: &SyntaxHost, window: *mut c_void, line: i32) -> i32 {
    unsafe {
        let block = load::<*mut SynBlock>(window, h.win_s);
        let mut level = 0;
        if (*block).folditems != 0 && !(*block).error && !(*block).slow {
            syntax_start(h, window, line);
            level = syn_cur_foldlevel(h);
            if (*load::<*mut SynBlock>(window, h.win_s)).foldlevel == 1 {
                let mut low = level;
                while !(*h.runtime_state).current_finished {
                    syn_current_attr(h, false, false, ptr::null_mut(), false);
                    let current = syn_cur_foldlevel(h);
                    if current < low {
                        low = current;
                    } else if current > low {
                        level = low;
                    }
                    (*h.runtime_state).current_col += 1;
                }
            }
        }
        let maximum = load::<i64>(window, h.win_fdn);
        if i64::from(level) > maximum {
            level = (maximum as i32).max(0);
        }
        level
    }
}
export!(entry "syn_get_foldlevel", entry_syn_get_foldlevel, reovim_syn_get_foldlevel, syn_get_foldlevel,(window:*mut c_void,line:i32)->i32);
unsafe fn syntax_present(h: &SyntaxHost, window: *mut c_void) -> bool {
    unsafe {
        let block = load::<*mut SynBlock>(window, h.win_s);
        (*block).patterns.len != 0
            || (*block).clusters.len != 0
            || (*block).keywords.used > 0
            || (*block).keywords_ic.used > 0
    }
}
export!(entry "syntax_present", entry_syntax_present, reovim_syntax_present, syntax_present,(window:*mut c_void)->bool);
unsafe fn check_state_ends(h: &SyntaxHost) {
    unsafe {
        let mut si = item(h, ((*h.runtime_state).current_state).len - 1);
        loop {
            if (*si).ends == 0
                || ((*si).match_end.line, (*si).match_end.col)
                    > (
                        (*h.runtime_state).current_lnum,
                        (*h.runtime_state).current_col,
                    )
            {
                break;
            }
            if (*si).end_idx != 0
                && ((*si).end_of_end.line, (*si).end_of_end.col)
                    > (
                        (*h.runtime_state).current_lnum,
                        (*h.runtime_state).current_col,
                    )
            {
                (*si).idx = (*si).end_idx;
                (*si).end_idx = 0;
                (*si).match_end = (*si).end_of_end;
                (*si).highlight_end = (*si).end_of_end;
                (*si).flags |= HL_MATCH;
                (*si).seqnr = (*h.runtime_state).next_seqnr;
                (*h.runtime_state).next_seqnr += 1;
                if (*si).flags & 0x40000 != 0 {
                    (*si).flags |= HL_CONCEAL;
                }
                update_si_attr(h, ((*h.runtime_state).current_state).len - 1);
                (*h.runtime_state).current_next_list = ptr::null_mut();
                (*h.runtime_state).next_match_idx = 0;
                (*h.runtime_state).next_match_col = i32::MAX;
                break;
            }
            (*h.runtime_state).current_next_list = (*si).next_list;
            (*h.runtime_state).current_next_flags = (*si).flags;
            if (*h.runtime_state).current_next_flags & (0x80 | 0x200) == 0
                && *syn_getcurline(h).add((*h.runtime_state).current_col as usize) == 0
            {
                (*h.runtime_state).current_next_list = ptr::null_mut();
            }
            let extend = (*si).flags & HL_EXTEND != 0;
            pop_current_state(h);
            if ((*h.runtime_state).current_state).len == 0 {
                break;
            }
            if extend && (*h.runtime_state).keepend_level >= 0 {
                syn_update_ends(h, false);
                if ((*h.runtime_state).current_state).len == 0 {
                    break;
                }
            }
            si = item(h, ((*h.runtime_state).current_state).len - 1);
            if (*si).idx >= 0
                && (*pattern(h, (*si).idx)).kind == 2
                && (*si).flags & (HL_MATCH | HL_KEEPEND) == 0
            {
                update_si_end(h, si, (*h.runtime_state).current_col, true);
                check_keepend(h);
                if (*h.runtime_state).current_next_flags & 0x08 != 0
                    && (*h.runtime_state).keepend_level < 0
                    && *syn_getcurline(h).add((*h.runtime_state).current_col as usize) == 0
                {
                    break;
                }
            }
        }
    }
}
export!(reovim_check_state_ends,check_state_ends,()->());
unsafe fn push_next_match(h: &SyntaxHost) -> *mut StateItem {
    unsafe {
        let pat = pattern(h, (*h.runtime_state).next_match_idx);
        push_current_state(h, (*h.runtime_state).next_match_idx);
        let mut si = item(h, ((*h.runtime_state).current_state).len - 1);
        (*si).highlight_start = (*h.runtime_state).next_match_h_startpos;
        (*si).start_col = (*h.runtime_state).current_col;
        (*si).match_lnum = (*h.runtime_state).current_lnum;
        (*si).flags = (*pat).flags;
        (*si).seqnr = (*h.runtime_state).next_seqnr;
        (*h.runtime_state).next_seqnr += 1;
        (*si).cchar = (*pat).cchar;
        if ((*h.runtime_state).current_state).len > 1 {
            (*si).flags |=
                (*item(h, ((*h.runtime_state).current_state).len - 2)).flags & HL_CONCEAL;
        }
        (*si).next_list = (*pat).next_list;
        (*si).extmatch =
            crate::regex::reovim_ref_extmatch((*h.runtime_state).next_match_extmatch, h.regex);
        if (*pat).kind == 2 && (*pat).flags & HL_ONELINE == 0 {
            update_si_end(h, si, ((*h.runtime_state).next_match_m_endpos).col, true);
            check_keepend(h);
        } else {
            (*si).match_end = (*h.runtime_state).next_match_m_endpos;
            (*si).highlight_end = (*h.runtime_state).next_match_h_endpos;
            (*si).ends = 1;
            (*si).flags |= (*h.runtime_state).next_match_flags;
            (*si).end_of_end = (*h.runtime_state).next_match_eoe_pos;
            (*si).end_idx = (*h.runtime_state).next_match_end_idx;
        }
        if (*h.runtime_state).keepend_level < 0 && (*si).flags & HL_KEEPEND != 0 {
            (*h.runtime_state).keepend_level = ((*h.runtime_state).current_state).len - 1;
        }
        check_keepend(h);
        update_si_attr(h, ((*h.runtime_state).current_state).len - 1);
        let saved_flags = (*si).flags & (HL_CONCEAL | 0x40000);
        if (*pat).kind == 2 && (*pat).match_id != 0 {
            push_current_state(h, (*h.runtime_state).next_match_idx);
            si = item(h, ((*h.runtime_state).current_state).len - 1);
            (*si).highlight_start = (*h.runtime_state).next_match_h_startpos;
            (*si).start_col = (*h.runtime_state).current_col;
            (*si).match_lnum = (*h.runtime_state).current_lnum;
            (*si).match_end = (*h.runtime_state).next_match_eos_pos;
            (*si).highlight_end = (*h.runtime_state).next_match_eos_pos;
            (*si).ends = 1;
            (*si).end_idx = 0;
            (*si).flags = HL_MATCH;
            (*si).seqnr = (*h.runtime_state).next_seqnr;
            (*h.runtime_state).next_seqnr += 1;
            (*si).flags |= saved_flags;
            if (*si).flags & 0x40000 != 0 {
                (*si).flags |= HL_CONCEAL;
            }
            (*si).next_list = ptr::null_mut();
            check_keepend(h);
            update_si_attr(h, ((*h.runtime_state).current_state).len - 1);
        }
        (*h.runtime_state).next_match_idx = -1;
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
    unsafe {
        let mut timed_out = 0;
        let enabled = *h.syn_time_on;
        let started = if enabled { h.clock() } else { 0 };
        if (*m).prog.is_null() {
            return false;
        }
        (*m).maxcol = load::<i64>((*h.runtime_state).syn_buf, h.buf_smc) as i32;
        let matched = crate::regex::reovim_vim_regexec_multi(
            m,
            (*h.runtime_state).syn_win,
            (*h.runtime_state).syn_buf,
            line,
            column,
            *h.syn_tm,
            &mut timed_out,
            h.regex,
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
        let block = load::<*mut SynBlock>((*h.runtime_state).syn_win, h.win_s);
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
    unsafe {
        if (*(*h.runtime_state).syn_block).linecont_prog.is_null() {
            return 0;
        }
        let mut m = mem::MaybeUninit::<crate::regex::MultiMatch>::uninit();
        let mut table = mem::MaybeUninit::<[u8; 32]>::uninit();
        save_chartab(h, table.as_mut_ptr().cast());
        let match_ptr = m.as_mut_ptr();
        (*match_ptr).ic = (*(*h.runtime_state).syn_block).linecont_ic;
        (*match_ptr).prog = (*(*h.runtime_state).syn_block).linecont_prog.cast();
        let result = syn_regexec(
            h,
            match_ptr,
            line,
            0,
            ptr::addr_of_mut!((*(*h.runtime_state).syn_block).linecont_time),
        );
        (*(*h.runtime_state).syn_block).linecont_prog = (*match_ptr).prog.cast();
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
    unsafe {
        let (mut column, mut offset) = if i32::from((*pat).off_flags) & (1 << index) != 0 {
            (*result).line = (*m).start[0].line;
            ((*m).start[0].col, (*pat).offsets[index as usize] + extra)
        } else {
            (*result).line = (*m).end[0].line;
            ((*m).end[0].col, (*pat).offsets[index as usize])
        };
        if (*result).line > load::<i32>((*h.runtime_state).syn_buf, h.buf_lines) {
            column = 0;
        } else if offset != 0 {
            let base = h.line((*h.runtime_state).syn_buf, (*result).line);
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
    unsafe {
        let (mut column, mut offset) = if i32::from((*pat).off_flags) & (1 << (index + 7)) != 0 {
            (*result).line = (*m).end[0].line;
            ((*m).end[0].col, (*pat).offsets[index as usize] + extra)
        } else {
            (*result).line = (*m).start[0].line;
            ((*m).start[0].col, (*pat).offsets[index as usize])
        };
        if (*result).line > load::<i32>((*h.runtime_state).syn_buf, h.buf_lines) {
            (*result).line = load((*h.runtime_state).syn_buf, h.buf_lines);
            column = h.line_len((*h.runtime_state).syn_buf, (*result).line);
        }
        if offset != 0 {
            let base = h.line((*h.runtime_state).syn_buf, (*result).line);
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
    unsafe {
        let mut last_valid = ptr::null_mut();
        let mut last_min_valid = ptr::null_mut();
        let mut previous: *mut SynState = ptr::null_mut();
        (*h.runtime_state).current_sub_char = 0;
        if (*h.runtime_state).syn_block != load::<*mut SynBlock>(window, h.win_s)
            || (*h.runtime_state).syn_buf != load::<*mut c_void>(window, h.win_buffer)
            || *h.changedtick != load::<i64>((*h.runtime_state).syn_buf, h.buf_changedtick)
        {
            invalidate_current_state(h);
            (*h.runtime_state).syn_buf = load(window, h.win_buffer);
            (*h.runtime_state).syn_block = load(window, h.win_s);
        }
        *h.changedtick = load((*h.runtime_state).syn_buf, h.buf_changedtick);
        (*h.runtime_state).syn_win = window;
        syn_stack_alloc(h);
        if (*(*h.runtime_state).syn_block).state_array.is_null() {
            return;
        }
        (*(*h.runtime_state).syn_block).last_tick = *h.display_tick;
        if ((*h.runtime_state).current_state).itemsize != 0
            && (*h.runtime_state).current_lnum < line
            && (*h.runtime_state).current_lnum
                < load::<i32>((*h.runtime_state).syn_buf, h.buf_lines)
        {
            syn_finish_line(h, false);
            if !(*h.runtime_state).current_state_stored {
                (*h.runtime_state).current_lnum += 1;
                store_current_state(h);
            }
            if (*h.runtime_state).current_lnum != line {
                invalidate_current_state(h);
            }
        } else {
            invalidate_current_state(h);
        }
        if ((*h.runtime_state).current_state).itemsize == 0
            && !(*(*h.runtime_state).syn_block).state_array.is_null()
        {
            let mut p = (*(*h.runtime_state).syn_block).first;
            while !p.is_null() {
                if (*p).lnum > line {
                    break;
                }
                if (*p).change_lnum == 0 {
                    last_valid = p;
                    if (*p).lnum >= line - (*(*h.runtime_state).syn_block).sync_minlines {
                        last_min_valid = p;
                    }
                }
                p = (*p).next;
            }
            if !last_min_valid.is_null() {
                load_current_state(h, last_min_valid);
            }
        }
        let first_stored = if ((*h.runtime_state).current_state).itemsize == 0 {
            syn_sync(h, window, line, last_valid);
            if (*h.runtime_state).current_lnum == 1 {
                1
            } else {
                (*h.runtime_state).current_lnum + (*(*h.runtime_state).syn_block).sync_minlines
            }
        } else {
            (*h.runtime_state).current_lnum
        };
        let distance = if (*(*h.runtime_state).syn_block).state_len <= *h.rows {
            999999
        } else {
            load::<i32>((*h.runtime_state).syn_buf, h.buf_lines)
                / ((*(*h.runtime_state).syn_block).state_len - *h.rows)
                + 1
        };
        while (*h.runtime_state).current_lnum < line {
            syn_start_line(h);
            syn_finish_line(h, false);
            (*h.runtime_state).current_lnum += 1;
            if (*h.runtime_state).current_lnum >= first_stored {
                if previous.is_null() {
                    previous = syn_stack_find_entry(h, (*h.runtime_state).current_lnum - 1);
                }
                let mut state = if previous.is_null() {
                    (*(*h.runtime_state).syn_block).first
                } else {
                    previous
                };
                while !state.is_null() && (*state).lnum < (*h.runtime_state).current_lnum {
                    state = (*state).next;
                }
                if !state.is_null()
                    && (*state).lnum == (*h.runtime_state).current_lnum
                    && syn_stack_equal(h, state)
                {
                    let parsed = (*h.runtime_state).current_lnum;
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
                    || (*h.runtime_state).current_lnum == line
                    || (*h.runtime_state).current_lnum >= (*previous).lnum + distance
                {
                    previous = store_current_state(h);
                }
            }
            h.poll();
            if *h.got_int {
                (*h.runtime_state).current_lnum = line;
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
    unsafe {
        let mut found_flags = 0;
        let mut found_index = 0;
        let mut found_line = 0;
        let mut found_column = 0;
        invalidate_current_state(h);
        if (*(*h.runtime_state).syn_block).sync_minlines > start_line {
            start_line = 1;
        } else {
            let mut count = if (*(*h.runtime_state).syn_block).sync_minlines == 1 {
                1
            } else if (*(*h.runtime_state).syn_block).sync_minlines < 10 {
                (*(*h.runtime_state).syn_block).sync_minlines * 2
            } else {
                (*(*h.runtime_state).syn_block).sync_minlines * 3 / 2
            };
            if (*(*h.runtime_state).syn_block).sync_maxlines != 0
                && count > (*(*h.runtime_state).syn_block).sync_maxlines
            {
                count = (*(*h.runtime_state).syn_block).sync_maxlines;
            }
            if count >= start_line {
                start_line = 1;
            } else {
                start_line -= count;
            }
        }
        (*h.runtime_state).current_lnum = start_line;
        if (*(*h.runtime_state).syn_block).sync_flags & 1 != 0 {
            let saved_window = *h.curwin;
            *h.curwin = window;
            let saved_buffer = *h.curbuf;
            *h.curbuf = (*h.runtime_state).syn_buf;
            while start_line > 1 {
                let text = h.line(*h.curbuf, start_line - 1);
                if *text == 0
                    || *text.add(h.line_len(*h.curbuf, start_line - 1) as usize - 1) != b'\\'
                {
                    break;
                }
                start_line -= 1;
            }
            (*h.runtime_state).current_lnum = start_line;
            let cursor = load::<[i32; 3]>(window, h.win_cursor);
            let position = field::<[i32; 3]>(window, h.win_cursor);
            (*position)[0] = start_line;
            (*position)[1] = 0;
            if !(h.find_comment)((*(*h.runtime_state).syn_block).sync_maxlines).is_null() {
                for index in (0..(*(*h.runtime_state).syn_block).patterns.len).rev() {
                    let pat = pattern(h, index);
                    if (*pat).syn.id == (*(*h.runtime_state).syn_block).sync_id && (*pat).kind == 2
                    {
                        validate_current_state(h);
                        push_current_state(h, index);
                        update_si_attr(h, ((*h.runtime_state).current_state).len - 1);
                        break;
                    }
                }
            }
            *field::<[i32; 3]>(window, h.win_cursor) = cursor;
            *h.curwin = saved_window;
            *h.curbuf = saved_buffer;
        } else if (*(*h.runtime_state).syn_block).sync_flags & 2 != 0 {
            let break_line = if (*(*h.runtime_state).syn_block).sync_maxlines != 0
                && start_line > (*(*h.runtime_state).syn_block).sync_maxlines
            {
                start_line - (*(*h.runtime_state).syn_block).sync_maxlines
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
                if *h.got_int {
                    invalidate_current_state(h);
                    (*h.runtime_state).current_lnum = start_line;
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
                (*h.runtime_state).current_lnum = line;
                while (*h.runtime_state).current_lnum < end_line {
                    syn_start_line(h);
                    loop {
                        if !syn_finish_line(h, true) || ((*h.runtime_state).current_state).len == 0
                        {
                            break;
                        }
                        let si = item(h, ((*h.runtime_state).current_state).len - 1);
                        if (*si).match_end.line > start_line {
                            (*h.runtime_state).current_lnum = end_line;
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
                        found_line = (*h.runtime_state).current_lnum;
                        found_column = (*h.runtime_state).current_col;
                        found_end = (*si).match_end;
                        if found_end.line > (*h.runtime_state).current_lnum {
                            (*h.runtime_state).current_lnum = found_end.line;
                            (*h.runtime_state).current_col = found_end.col;
                            if (*h.runtime_state).current_lnum >= end_line {
                                break;
                            }
                        } else if found_end.col > (*h.runtime_state).current_col {
                            (*h.runtime_state).current_col = found_end.col;
                        } else {
                            (*h.runtime_state).current_col += 1;
                        }
                        let old = (*h.runtime_state).current_col;
                        if *syn_getcurline(h).add((*h.runtime_state).current_col as usize) != 0 {
                            (*h.runtime_state).current_col += 1;
                        }
                        check_state_ends(h);
                        (*h.runtime_state).current_col = old;
                    }
                    (*h.runtime_state).current_lnum += 1;
                }
                if found_flags != 0 {
                    clear_current_state(h);
                    if found_index >= 0 {
                        push_current_state(h, found_index);
                        update_si_attr(h, ((*h.runtime_state).current_state).len - 1);
                    }
                    if found_flags & 0x10 != 0 {
                        (*h.runtime_state).current_lnum = found_end.line;
                        (*h.runtime_state).current_col = found_end.col;
                        if ((*h.runtime_state).current_state).len != 0 {
                            let si = item(h, ((*h.runtime_state).current_state).len - 1);
                            (*si).highlight_start = Pos {
                                line: found_line,
                                col: found_column,
                            };
                            update_si_end(h, si, (*h.runtime_state).current_col, true);
                            check_keepend(h);
                        }
                        syn_finish_line(h, false);
                        (*h.runtime_state).current_lnum += 1;
                    } else {
                        (*h.runtime_state).current_lnum = start_line;
                    }
                    break;
                }
                end_line = line;
                invalidate_current_state(h);
            }
            if line <= break_line {
                invalidate_current_state(h);
                (*h.runtime_state).current_lnum = break_line + 1;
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
    unsafe { load(*h.curwin, h.win_s) }
}
unsafe fn block_pattern(block: *mut SynBlock, index: i32) -> *mut SynPattern {
    unsafe {
        (*block)
            .patterns
            .data
            .cast::<SynPattern>()
            .add(index as usize)
    }
}
unsafe fn cluster(block: *mut SynBlock, index: i32) -> *mut SynCluster {
    unsafe {
        (*block)
            .clusters
            .data
            .cast::<SynCluster>()
            .add(index as usize)
    }
}
unsafe fn keyword(key: *const u8) -> *mut Keyword {
    unsafe { key.sub(mem::offset_of!(Keyword, name)).cast_mut().cast() }
}
unsafe fn empty_hash(h: &SyntaxHost, item: *mut crate::hashtab::HashItem) -> bool {
    unsafe { (*item).key.is_null() || (*item).key == h.hash_removed }
}
unsafe fn syn_clear_pattern(h: &SyntaxHost, block: *mut SynBlock, index: i32) {
    unsafe {
        let pat = block_pattern(block, index);
        ((*h.values).free)((*pat).pattern.cast());
        h.regfree((*pat).prog);
        if index == 0 || (*block_pattern(block, index - 1)).kind != 2 {
            ((*h.values).free)((*pat).cont_list.cast());
            ((*h.values).free)((*pat).next_list.cast());
            ((*h.values).free)((*pat).syn.cont_in_list.cast());
        }
    }
}
export!(reovim_syn_clear_pattern,syn_clear_pattern,(block:*mut SynBlock,index:i32)->());
unsafe fn syn_remove_pattern(h: &SyntaxHost, block: *mut SynBlock, index: i32) {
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
unsafe fn syn_clear_cluster(h: &SyntaxHost, block: *mut SynBlock, index: i32) {
    unsafe {
        let item = cluster(block, index);
        ((*h.values).free)((*item).name.cast());
        ((*h.values).free)((*item).upper.cast());
        ((*h.values).free)((*item).list.cast());
    }
}
export!(reovim_syn_clear_cluster,syn_clear_cluster,(block:*mut SynBlock,index:i32)->());
unsafe fn syn_clear_keyword(h: &SyntaxHost, id: i32, table: *mut HashTable) {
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
                    ((*h.values).free)((*entry).next_list.cast());
                    ((*h.values).free)((*entry).syn.cont_in_list.cast());
                    ((*h.values).free)(entry.cast());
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
    unsafe {
        let mut remaining = (*table).used as i32;
        let mut slot = (*table).array;
        while remaining > 0 {
            if !empty_hash(h, slot) {
                remaining -= 1;
                let mut entry = keyword((*slot).key);
                while !entry.is_null() {
                    let next = (*entry).next;
                    ((*h.values).free)((*entry).next_list.cast());
                    ((*h.values).free)((*entry).syn.cont_in_list.cast());
                    ((*h.values).free)(entry.cast());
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
        garray::clear(h.array, ptr::addr_of_mut!((*block).patterns));
        for index in (0..(*block).clusters.len).rev() {
            syn_clear_cluster(h, block, index);
        }
        garray::clear(h.array, ptr::addr_of_mut!((*block).clusters));
        (*block).spell_cluster = 0;
        (*block).nospell_cluster = 0;
        (*block).sync_flags = 0;
        (*block).sync_minlines = 0;
        (*block).sync_maxlines = 0;
        (*block).sync_linebreaks = 0;
        h.regfree((*block).linecont_prog);
        (*block).linecont_prog = ptr::null_mut();
        ((*h.values).free)((*block).linecont_pattern.cast());
        (*block).linecont_pattern = ptr::null_mut();
        (*block).folditems = 0;
        h.clear_option(field(block.cast(), h.block_isk));
        syn_stack_free_all(h, block);
        invalidate_current_state(h);
        *h.running_syn_inc_tag = 0;
    }
}
export!(entry "syntax_clear", entry_syntax_clear, reovim_syntax_clear, syntax_clear,(block:*mut SynBlock)->());
unsafe fn syntax_sync_clear(h: &SyntaxHost) {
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
        ((*h.values).free)((*window_block(h)).linecont_pattern.cast());
        (*window_block(h)).linecont_pattern = ptr::null_mut();
        h.clear_option(field(window_block(h).cast(), h.block_isk));
        syn_stack_free_all(h, window_block(h));
    }
}
export!(reovim_syntax_sync_clear,syntax_sync_clear,()->());
unsafe fn syn_clear_one(h: &SyntaxHost, id: i32, syncing: bool) {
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
    unsafe {
        if load::<*mut SynBlock>(window, h.win_s)
            != field::<SynBlock>(load(window, h.win_buffer), h.buf_s)
        {
            syntax_clear(h, load(window, h.win_s));
            ((*h.values).free)(load::<*mut c_void>(window, h.win_s));
            *field::<*mut SynBlock>(window, h.win_s) = field(load(window, h.win_buffer), h.buf_s);
        }
    }
}
export!(entry "reset_synblock", entry_reset_synblock, reovim_reset_synblock, reset_synblock,(window:*mut c_void)->());
unsafe fn copy_id_list(h: &SyntaxHost, list: *const i16) -> *mut i16 {
    unsafe {
        if list.is_null() {
            return ptr::null_mut();
        }
        let mut count = 0;
        while *list.add(count) != 0 {
            count += 1;
        }
        let output = ((*h.values).malloc)((count + 1) * mem::size_of::<i16>()).cast::<i16>();
        ptr::copy_nonoverlapping(list, output, count + 1);
        output
    }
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
    unsafe {
        let mut folded = mem::MaybeUninit::<[u8; 81]>::uninit();
        let (text, text_len) = if (*window_block(h)).ic != 0 {
            let p = h.foldcase(name, length as i32, folded.as_mut_ptr().cast(), 81);
            (p, std::ffi::CStr::from_ptr(p.cast()).count_bytes())
        } else {
            (name, length)
        };
        let entry =
            ((*h.values).malloc)(mem::offset_of!(Keyword, name) + text_len + 1).cast::<Keyword>();
        let key = ptr::addr_of_mut!((*entry).name).cast::<u8>();
        // STRCPY uses the complete native string, including its terminator.
        ptr::copy_nonoverlapping(
            text,
            key,
            std::ffi::CStr::from_ptr(text.cast()).count_bytes() + 1,
        );
        (*entry).syn.id = id as i16;
        (*entry).syn.inc_tag = *h.current_syn_inc_tag;
        (*entry).flags = flags;
        (*entry).cchar = cchar;
        (*entry).syn.cont_in_list = copy_id_list(h, contained);
        if !contained.is_null() {
            (*window_block(h)).containedin = 1;
        }
        (*entry).next_list = copy_id_list(h, next);
        let hash = crate::reovim_hash_hash(key.cast());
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
            h.hash_removed,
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
    unsafe {
        let id = (*syn).id;
        if !si.is_null() && !(*syn).cont_in_list.is_null() && (*si).flags & HL_MATCH == 0 {
            while (*si).flags & HL_TRANS_CONT != 0
                && si > ((*h.runtime_state).current_state).data.cast::<StateItem>()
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
                    (*cluster((*h.runtime_state).syn_block, i32::from(value) - 23000)).list;
                if !nested.is_null() && *h.depth < 30 {
                    *h.depth += 1;
                    let found = in_id_list(h, ptr::null_mut(), nested, syn, flags);
                    *h.depth -= 1;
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
    unsafe {
        let slot =
            crate::hashtab::reovim_hash_find((*table).array, (*table).mask, name, h.hash_removed);
        keyword_from_slot(h, slot, si)
    }
}
export!(reovim_match_keyword,match_keyword,(name:*mut u8,table:*mut HashTable,si:*mut StateItem)->*mut Keyword);

unsafe fn keyword_from_slot(
    h: &SyntaxHost,
    slot: *mut crate::hashtab::HashItem,
    si: *mut StateItem,
) -> *mut Keyword {
    unsafe {
        if !empty_hash(h, slot) {
            let mut entry = keyword((*slot).key);
            while !entry.is_null() {
                let found = if !((*h.runtime_state).current_next_list).is_null() {
                    in_id_list(
                        h,
                        ptr::null_mut(),
                        (*h.runtime_state).current_next_list,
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
    unsafe {
        let byte = *text;
        if byte < 128 {
            byte != 0
                && *field::<u64>(buffer, h.buf_chartab).add(usize::from(byte) >> 6)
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
            if !syntax_word(h, text.add(len as usize), (*h.runtime_state).syn_buf) {
                break;
            }
        }
        let block = (*h.runtime_state).syn_block;
        let mut entry = ptr::null_mut();
        if (*block).keywords.used != 0 {
            let table = &(*block).keywords;
            let slot = crate::hashtab::reovim_hash_find_len(
                table.array,
                table.mask,
                text,
                len as usize,
                h.hash_removed,
            );
            entry = keyword_from_slot(h, slot, si);
        }
        if entry.is_null() && (*(*h.runtime_state).syn_block).keywords_ic.used != 0 {
            let mut storage = mem::MaybeUninit::<[u8; 81]>::uninit();
            let key = storage.as_mut_ptr().cast::<u8>();
            h.foldcase(text, len, key, 81);
            entry = match_keyword(
                h,
                key,
                ptr::addr_of_mut!((*(*h.runtime_state).syn_block).keywords_ic),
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
unsafe extern "C" {
    fn strcmp(left: *const u8, right: *const u8) -> i32;
    fn snprintf(output: *mut u8, size: usize, format: *const u8, ...) -> i32;
    fn qsort(
        base: *mut c_void,
        count: usize,
        size: usize,
        compare: unsafe extern "C" fn(*const c_void, *const c_void) -> i32,
    );
    fn utf8proc_decompose_char(
        code: i32,
        dst: *mut i32,
        len: isize,
        options: i32,
        boundclass: *mut i32,
    ) -> isize;
    fn utf8proc_grapheme_break_stateful(a: i32, b: i32, state: *mut i32) -> bool;
    static reovim_memline_host: crate::storage::memline::Host;
    static reovim_fold_host: crate::fold::Host;
    static reovim_fold_mutation_host: crate::fold::MutationHost;
    static reovim_os_input_host: crate::input::os::OsHost;
    static reovim_message_core_host: crate::message::Host;
    static reovim_mbyte_host: crate::value::mbyte::MbyteHost;
    static reovim_regex_boundary_host: crate::regex::boundaries::BoundaryHost;
    static reovim_option_host: crate::options::OptionHost;
    static reovim_text_host: crate::value::expression::text::TextHost;
    static reovim_evaluator_host: crate::value::expression::evaluator::EvaluatorHost;
    static reovim_ex_service_host: crate::command::services::ServiceHost;
    static reovim_autocmd_dispatch_host: crate::autocmd::dispatch::DispatchHost;
    static reovim_window_host: crate::value::window::WindowHost;
    static reovim_var_runtime_host: crate::value::expression::evaluator::vars::VarRuntimeHost;
    static reovim_array_host: crate::garray::ArrayHost;
    static reovim_value_host: crate::value::ValueHost;
    static reovim_regex_host: crate::regex::RegexHost;
    static reovim_highlight_group_host: crate::highlight_group::GroupHost;
    static reovim_highlight_group_boundary_host: crate::highlight_group::boundary::BoundaryHost;
    static reovim_filename_host: crate::command::filename::FilenameHost;
    static reovim_screen_host: crate::screen::ScreenHost;
    static display_tick: u64;
    static Rows: i32;
    static mut curwin: *mut c_void;
    static mut curbuf: *mut c_void;
    static mut curtab: *mut c_void;
    static mut firstwin: *mut c_void;
    static got_int: bool;
    static hash_removed: u8;
    static msg_col: i32;
    static Columns: i32;
    static mut emsg_skip: i32;
    static mut p_cpo: *mut u8;
}

static mut SYN_TM: *mut u64 = ptr::null_mut();
static mut CURRENT_SYN_INC_TAG: i32 = 0;
static mut RUNNING_SYN_INC_TAG: i32 = 0;
static mut SYN_TIME_ON: bool = false;
static mut DID_SYNTAX_ONOFF: bool = false;
static mut REOVIM_SYNTAX_CHANGEDTICK: i64 = 0;
static mut REOVIM_SYNTAX_DEPTH: i32 = 0;
static mut LAST_MATCHGROUP: i32 = 0;
static mut SYN_CMDLINEP: *mut *mut u8 = ptr::null_mut();
static mut EXPAND_WHAT: i32 = 0;
static mut REOVIM_SYNTAX_TRY_NEXT_COLUMN: bool = false;
static mut REOVIM_SYNTAX_STATE: SynRuntime = SynRuntime {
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
};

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
    unsafe { crate::highlight_group::boundary::syn_id2attr(hl_id) }
}
unsafe extern "C" fn reovim_syntax_find_comment(ind_maxcomment: i32) -> *mut c_void {
    unsafe { crate::value::cindent::retired::native_find_start_comment(ind_maxcomment).cast() }
}
unsafe extern "C" fn reovim_syntax_group_name(id: i32) -> *mut u8 {
    unsafe {
        crate::highlight_group::boundary::reovim_group_highlight_group_name(
            id,
            &raw const reovim_highlight_group_boundary_host,
        )
    }
}
unsafe extern "C" fn reovim_syntax_group_count() -> i32 {
    unsafe {
        crate::highlight_group::boundary::reovim_group_highlight_num_groups(
            &raw const reovim_highlight_group_boundary_host,
        )
    }
}
unsafe extern "C" fn reovim_syntax_group_link(id: i32) -> i32 {
    unsafe {
        crate::highlight_group::boundary::reovim_group_highlight_link_id(
            id,
            &raw const reovim_highlight_group_boundary_host,
        )
    }
}
unsafe extern "C" fn reovim_syntax_list_header(
    did_header: bool,
    outlen: i32,
    id: i32,
    force_newline: bool,
) -> bool {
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
    unsafe { crate::screen::reovim_redraw_later(window, kind, &raw const reovim_screen_host) }
}
unsafe extern "C" fn reovim_syntax_redraw_buffer(kind: i32) {
    unsafe { crate::screen::reovim_redraw_curbuf_later(kind, &raw const reovim_screen_host) }
}
unsafe extern "C" fn reovim_syntax_init_highlight(both: bool, reset: bool) {
    unsafe { crate::highlight_group::init_highlight(both, reset) }
}
unsafe extern "C" fn reovim_syntax_group_id(name: *const u8, len: usize) -> i32 {
    unsafe {
        crate::highlight_group::reovim_syn_name2id_len(
            name,
            len,
            &raw const reovim_highlight_group_host,
        )
    }
}
unsafe extern "C" fn reovim_syntax_separate_nextcmd(eap: *mut c_void) {
    unsafe {
        crate::command::filename::reovim_separate_nextcmd(
            eap.cast(),
            &raw const reovim_filename_host,
        )
    }
}
unsafe extern "C" fn reovim_syntax_expand_filename(
    eap: *mut c_void,
    cmdlinep: *mut *mut u8,
    errormsgp: *mut *const u8,
) -> i32 {
    unsafe {
        crate::command::filename::reovim_expand_filename(
            eap.cast(),
            cmdlinep,
            errormsgp,
            &raw const reovim_filename_host,
        )
    }
}
unsafe extern "C" fn reovim_syntax_source(name: *mut u8) -> i32 {
    unsafe { crate::runtime::commands::do_source(name, false, 0, ptr::null_mut()) }
}
unsafe extern "C" fn reovim_syntax_source_cb(
    num_fnames: i32,
    fnames: *mut *mut u8,
    all: bool,
    _cookie: *mut c_void,
) -> bool {
    unsafe {
        if num_fnames <= 0 {
            return false;
        }
        let count = if all { num_fnames } else { 1 };
        for i in 0..count {
            let _ = crate::runtime::commands::do_source(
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
    unsafe {
        crate::runtime::reovim_do_in_runtimepath(name, 1, reovim_syntax_source_cb, ptr::null_mut())
    }
}
unsafe extern "C" fn reovim_syntax_check_group(pp: *const u8, len: usize) -> i32 {
    unsafe {
        crate::highlight_group::reovim_syn_check_group(
            pp,
            len,
            &raw const reovim_highlight_group_host,
        )
    }
}
unsafe extern "C" fn reovim_syntax_keyword_trailing_error(kw: *const u8, tail: *const u8) {
    unsafe {
        snprintf(
            reovim_message_core_host.error_buffer,
            reovim_message_core_host.io_capacity,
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
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_syntax_host: SyntaxHost = SyntaxHost {
    array: &raw const reovim_array_host,
    values: &raw const reovim_value_host,
    regex: &raw const reovim_regex_host,
    syn_tm: &raw mut SYN_TM,
    current_syn_inc_tag: &raw mut CURRENT_SYN_INC_TAG,
    running_syn_inc_tag: &raw mut RUNNING_SYN_INC_TAG,
    syn_time_on: &raw mut SYN_TIME_ON,
    did_syntax_onoff: &raw mut DID_SYNTAX_ONOFF,
    display_tick: &raw const display_tick,
    rows: &raw const Rows,
    empty_option: ptr::null_mut(),
    changedtick: &raw mut REOVIM_SYNTAX_CHANGEDTICK,
    block_isk: 1160,
    block_chartab: 1128,
    win_s: 16,
    win_buffer: 8,
    win_next: 112,
    win_fdn: 912,
    buf_chartab: 5592,
    buf_lines: 8,
    buf_smc: 10680,
    buf_mod_top: 276,
    buf_mod_bot: 280,
    buf_mod_xlines: 284,
    buf_s: 11264,
    buf_changedtick: 224,
    curwin: &raw mut curwin,
    curbuf: &raw mut curbuf,
    curtab: &raw mut curtab,
    tab_firstwin: 40,
    first_win: &raw mut firstwin,
    id_attr: reovim_syntax_id_attr,
    win_cursor: 136,
    got_int: &raw const got_int,
    find_comment: reovim_syntax_find_comment,
    depth: &raw mut REOVIM_SYNTAX_DEPTH,
    hash_removed: &raw const hash_removed,
    last_matchgroup: &raw mut LAST_MATCHGROUP,
    msg_col: &raw const msg_col,
    columns: &raw const Columns,
    group_name: reovim_syntax_group_name,
    group_count: reovim_syntax_group_count,
    group_link: reovim_syntax_group_link,
    list_header: reovim_syntax_list_header,
    redraw: reovim_syntax_redraw,
    redraw_buffer: reovim_syntax_redraw_buffer,
    init_highlight: reovim_syntax_init_highlight,
    group_id: reovim_syntax_group_id,
    ex_arg: 0,
    ex_skip: 72,
    ex_nextcmd: 32,
    buf_isk: 10448,
    syntax_fname: c"$VIMRUNTIME/syntax/%s.vim".as_ptr().cast(),
    directory_highlight: 5,
    syn_cmdlinep: &raw mut SYN_CMDLINEP,
    emsg_skip: &raw mut emsg_skip,
    ex_cmdlinep: 48,
    block_size: 1168,
    win_spell: 1036,
    block_spc: 1080,
    block_spf: 1096,
    block_spl: 1104,
    block_spo: 1112,
    subcommand_count: reovim_syntax_subcommand_count,
    subcommand_name: reovim_syntax_subcommand_name,
    subcommand_call: reovim_syntax_subcommand_call,
    expand_what: &raw mut EXPAND_WHAT,
    include_link: ptr::null_mut(),
    include_default: ptr::null_mut(),
    include_none: ptr::null_mut(),
    xp_context: 8,
    xp_pattern: 0,
    xp_buf: 120,
    xp_buf_len: 256,
    expand_syntax: 12,
    expand_highlight: 13,
    expand_nothing: 0,
    cpo: &raw mut p_cpo,
    ex_argt: 68,
    separate_nextcmd: reovim_syntax_separate_nextcmd,
    expand_filename: reovim_syntax_expand_filename,
    source: reovim_syntax_source,
    runtime: reovim_syntax_runtime,
    check_group: reovim_syntax_check_group,
    keyword_trailing_error: reovim_syntax_keyword_trailing_error,
    try_next_column: &raw mut REOVIM_SYNTAX_TRY_NEXT_COLUMN,
    runtime_state: &raw mut REOVIM_SYNTAX_STATE,
};
unsafe fn syn_combine_list(
    h: &SyntaxHost,
    first: *mut *mut i16,
    second: *mut *mut i16,
    operation: i32,
) {
    unsafe {
        if (*second).is_null() {
            return;
        }
        if (*first).is_null() || operation == 1 {
            if operation == 1 {
                ((*h.values).free)((*first).cast());
            }
            if operation == 1 || operation == 2 {
                *first = *second;
            } else {
                ((*h.values).free)((*second).cast());
            }
            return;
        }
        let mut count_first = 0;
        let mut count_second = 0;
        while *(*first).add(count_first) != 0 {
            count_first += 1;
        }
        while *(*second).add(count_second) != 0 {
            count_second += 1;
        }
        core::slice::from_raw_parts_mut(*first, count_first).sort_unstable();
        core::slice::from_raw_parts_mut(*second, count_second).sort_unstable();
        let mut output: *mut i16 = ptr::null_mut();
        for round in 1..=2 {
            let mut a = *first;
            let mut b = *second;
            let mut count = 0usize;
            while *a != 0 && *b != 0 {
                if *a < *b {
                    if round == 2 {
                        *output.add(count) = *a;
                    }
                    count += 1;
                    a = a.add(1);
                    continue;
                }
                if operation == 2 {
                    if round == 2 {
                        *output.add(count) = *b;
                    }
                    count += 1;
                }
                if *a == *b {
                    a = a.add(1);
                }
                b = b.add(1);
            }
            while *a != 0 {
                if round == 2 {
                    *output.add(count) = *a;
                }
                a = a.add(1);
                count += 1;
            }
            if operation == 2 {
                while *b != 0 {
                    if round == 2 {
                        *output.add(count) = *b;
                    }
                    b = b.add(1);
                    count += 1;
                }
            }
            if round == 1 {
                if count == 0 {
                    output = ptr::null_mut();
                    break;
                }
                output = ((*h.values).malloc)((count + 1) * mem::size_of::<i16>()).cast();
                *output.add(count) = 0;
            }
        }
        ((*h.values).free)((*first).cast());
        ((*h.values).free)((*second).cast());
        *first = output;
    }
}
export!(reovim_syn_combine_list,syn_combine_list,(first:*mut *mut i16,second:*mut *mut i16,operation:i32)->());
unsafe fn syn_incl_toplevel(h: &SyntaxHost, id: i32, flags: *mut i32) {
    unsafe {
        if *flags & 1 != 0 || (*window_block(h)).topgroup == 0 {
            return;
        }
        *flags |= 1 | 0x80000;
        if (*window_block(h)).topgroup >= 23000 {
            let ids = ((*h.values).malloc)(2 * mem::size_of::<i16>()).cast::<i16>();
            let index = (*window_block(h)).topgroup - 23000;
            *ids = id as i16;
            *ids.add(1) = 0;
            let mut list = ids;
            syn_combine_list(
                h,
                ptr::addr_of_mut!((*cluster(window_block(h), index)).list),
                &mut list,
                2,
            );
        }
    }
}
export!(reovim_syn_incl_toplevel,syn_incl_toplevel,(id:i32,flags:*mut i32)->());
unsafe fn syn_scl_name2id(h: &SyntaxHost, name: *mut u8) -> i32 {
    unsafe {
        let upper = h.strdup_up(name);
        let mut index = (*window_block(h)).clusters.len;
        loop {
            index -= 1;
            if index < 0 {
                break;
            }
            let candidate = (*cluster(window_block(h), index)).upper;
            if !candidate.is_null() && strcmp(upper, candidate) == 0 {
                break;
            }
        }
        ((*h.values).free)(upper.cast());
        if index < 0 { 0 } else { index + 23000 }
    }
}
export!(reovim_syn_scl_name2id,syn_scl_name2id,(name:*mut u8)->i32);
unsafe fn syn_scl_namen2id(h: &SyntaxHost, name: *mut u8, length: i32) -> i32 {
    unsafe {
        let owned = h.strndup(name, length as usize);
        let id = syn_scl_name2id(h, owned);
        ((*h.values).free)(owned.cast());
        id
    }
}
export!(reovim_syn_scl_namen2id,syn_scl_namen2id,(name:*mut u8,length:i32)->i32);
unsafe fn syn_check_cluster(h: &SyntaxHost, name: *mut u8, length: i32) -> i32 {
    unsafe {
        let owned = h.strndup(name, length as usize);
        let id = syn_scl_name2id(h, owned);
        if id == 0 {
            syn_add_cluster(h, owned)
        } else {
            ((*h.values).free)(owned.cast());
            id
        }
    }
}
export!(reovim_syn_check_cluster,syn_check_cluster,(name:*mut u8,length:i32)->i32);
unsafe fn syn_add_cluster(h: &SyntaxHost, name: *mut u8) -> i32 {
    unsafe {
        if (*window_block(h)).clusters.data.is_null() {
            (*window_block(h)).clusters.itemsize = mem::size_of::<SynCluster>() as i32;
            garray::reovim_ga_set_growsize(
                h.array,
                ptr::addr_of_mut!((*window_block(h)).clusters),
                10,
            );
        }
        let length = (*window_block(h)).clusters.len;
        if length >= 32767 - 23000 {
            h.message(0);
            ((*h.values).free)(name.cast());
            return 0;
        }
        garray::grow(h.array, ptr::addr_of_mut!((*window_block(h)).clusters), 1);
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
    unsafe {
        (*time).total = 0;
        (*time).slowest = 0;
        (*time).count = 0;
        (*time).matched = 0;
    }
}
export!(reovim_syn_clear_time,syn_clear_time,(time:*mut SynTime)->());
unsafe fn syntime_clear(h: &SyntaxHost) {
    unsafe {
        if !syntax_present(h, *h.curwin) {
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
    unsafe { (*h.runtime_state).current_sub_char }
}
export!(entry "syn_get_sub_char", entry_syn_get_sub_char, reovim_syn_get_sub_char, syn_get_sub_char,()->i32);
unsafe fn skipwhite(mut p: *mut u8) -> *mut u8 {
    unsafe {
        while *p == b' ' || *p == b'\t' {
            p = p.add(1);
        }
        p
    }
}
unsafe fn skiptowhite(mut p: *mut u8) -> *mut u8 {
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
    unsafe { load(args, h.ex_arg) }
}
unsafe fn command_skipped(h: &SyntaxHost, args: *mut c_void) -> bool {
    unsafe { load::<i32>(args, h.ex_skip) != 0 }
}
unsafe fn command_next(h: &SyntaxHost, args: *mut c_void, p: *mut u8) {
    unsafe {
        *field::<*mut u8>(args, h.ex_nextcmd) = p;
    }
}
unsafe fn token_matches(p: *const u8, length: usize, token: &[u8]) -> bool {
    unsafe {
        length == token.len() && core::slice::from_raw_parts(p, length).eq_ignore_ascii_case(token)
    }
}
unsafe fn syn_cmd_conceal(h: &SyntaxHost, args: *mut c_void, _syncing: i32) {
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
        (h.redraw)(*h.curwin, 40);
    }
}
export!(reovim_syn_cmd_spell,syn_cmd_spell,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_cmd_iskeyword(h: &SyntaxHost, args: *mut c_void, _syncing: i32) {
    unsafe {
        if command_skipped(h, args) {
            return;
        }
        let arg = skipwhite(command_argument(h, args));
        if *arg == 0 {
            h.puts(c"\n".as_ptr().cast());
            let option = load::<*mut u8>(window_block(h).cast(), h.block_isk);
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
                    field::<u8>(*h.curbuf, h.buf_chartab),
                    field::<u8>(window_block(h).cast(), h.block_chartab),
                    32,
                );
                h.clear_option(field(window_block(h).cast(), h.block_isk));
            } else {
                let mut saved = mem::MaybeUninit::<[u8; 32]>::uninit();
                ptr::copy(
                    field::<u8>(*h.curbuf, h.buf_chartab),
                    saved.as_mut_ptr().cast(),
                    32,
                );
                let option = load::<*mut u8>(*h.curbuf, h.buf_isk);
                *field::<*mut u8>(*h.curbuf, h.buf_isk) = h.duplicate(arg);
                h.init_chartab(*h.curbuf, false);
                ptr::copy(
                    field::<u8>(*h.curbuf, h.buf_chartab),
                    field::<u8>(window_block(h).cast(), h.block_chartab),
                    32,
                );
                ptr::copy(
                    saved.as_mut_ptr().cast::<u8>(),
                    field::<u8>(*h.curbuf, h.buf_chartab),
                    32,
                );
                h.clear_option(field(window_block(h).cast(), h.block_isk));
                *field::<*mut u8>(window_block(h).cast(), h.block_isk) = load(*h.curbuf, h.buf_isk);
                *field::<*mut u8>(*h.curbuf, h.buf_isk) = option;
            }
        }
        (h.redraw)(*h.curwin, 40);
    }
}
export!(reovim_syn_cmd_iskeyword,syn_cmd_iskeyword,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_cmd_clear(h: &SyntaxHost, args: *mut c_void, syncing: i32) {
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
                if window_block(h) == field::<SynBlock>(load(*h.curwin, h.win_buffer), h.buf_s) {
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
                    ((*h.values).free)((*entry).list.cast());
                    (*entry).list = ptr::null_mut();
                } else {
                    let id = (h.group_id)(arg, end.offset_from(arg) as usize);
                    if id == 0 {
                        h.error(3, arg);
                        break;
                    }
                    syn_clear_one(h, id, syncing != 0);
                }
                arg = skipwhite(end);
            }
        }
        (h.redraw_buffer)(35);
        syn_stack_free_all(h, window_block(h));
    }
}
export!(reovim_syn_cmd_clear,syn_cmd_clear,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_cmd_reset(h: &SyntaxHost, args: *mut c_void, _syncing: i32) {
    unsafe {
        command_next(h, args, h.check_nextcmd(command_argument(h, args)));
        if !command_skipped(h, args) {
            (h.init_highlight)(true, true);
        }
    }
}
export!(reovim_syn_cmd_reset,syn_cmd_reset,(args:*mut c_void,syncing:i32)->());
unsafe fn puts_translated(h: &SyntaxHost, text: *const u8) {
    unsafe {
        h.puts(h.translate(text));
    }
}
unsafe fn syn_lines_msg(h: &SyntaxHost) {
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
                h.outtrans((h.group_name)(id - 1));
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
    unsafe {
        let mut end_column = 15;
        h.putchar(i32::from(b'\n'));
        h.outtrans((*cluster(window_block(h), index)).name);
        if *h.msg_col >= end_column {
            end_column = *h.msg_col + 1;
        }
        if *h.columns <= end_column {
            end_column = *h.columns - 1;
        }
        h.advance_col(end_column);
        let list = (*cluster(window_block(h), index)).list;
        if !list.is_null() {
            put_id_list(h, c"cluster".as_ptr().cast(), list, h.directory_highlight);
        } else {
            h.puts_hl(c"cluster".as_ptr().cast(), h.directory_highlight, false);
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
    unsafe {
        if *h.last_matchgroup != i32::from((*pat).match_id) {
            *h.last_matchgroup = i32::from((*pat).match_id);
            h.puts_hl(c"matchgroup".as_ptr().cast(), hl_id, false);
            h.putchar(i32::from(b'='));
            h.outtrans(if *h.last_matchgroup == 0 {
                c"NONE".as_ptr().cast_mut().cast()
            } else {
                (h.group_name)(*h.last_matchgroup - 1)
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
        crate::regex::reovim_unref_extmatch(*(*h.regex).ext_in, h.regex);
        *(*h.regex).ext_in = crate::regex::reovim_ref_extmatch(start_ext, h.regex);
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
            while index < (*(*h.runtime_state).syn_block).patterns.len {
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
                    let len = h.line_len((*h.runtime_state).syn_buf, (*start).line);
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
        crate::regex::reovim_unref_extmatch(*(*h.regex).ext_in, h.regex);
        *(*h.regex).ext_in = ptr::null_mut();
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
    unsafe {
        let mut previous_contained = 0;
        let mut previous_next: *const i16 = ptr::null();
        let mut previous_containedin: *const i16 = ptr::null();
        let mut previous_skipnl = 0;
        let mut previous_skipwhite = 0;
        let mut previous_skipempty = 0;
        let mut remaining = (*table).used;
        let mut slot = (*table).array;
        while remaining > 0 && !*h.got_int {
            if empty_hash(h, slot) {
                slot = slot.add(1);
                continue;
            }
            remaining -= 1;
            let mut entry = keyword((*slot).key);
            while !entry.is_null() && !*h.got_int {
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
                    if (h.list_header)(did_header, outlen, id, force_newline) {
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
    unsafe {
        let mut did_header = false;
        let hl_id = h.directory_highlight;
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
        while index < (*window_block(h)).patterns.len && !*h.got_int {
            let pat = block_pattern(window_block(h), index);
            if i32::from((*pat).syn.id) != id || (*pat).syncing != syncing {
                index += 1;
                continue;
            }
            (h.list_header)(did_header, 0, id, true);
            did_header = true;
            *h.last_matchgroup = 0;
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
                    h.outtrans((h.group_name)(
                        i32::from((*block_pattern(window_block(h), (*pat).sync_idx)).syn.id) - 1,
                    ));
                } else {
                    h.puts(c"NONE".as_ptr().cast());
                }
                h.putchar(32);
            }
            index += 1;
        }
        if (h.group_link)(id - 1) != 0 && (did_header || link_only) && !*h.got_int {
            (h.list_header)(did_header, 0, id, true);
            h.puts_hl(c"links to".as_ptr().cast(), hl_id, false);
            h.putchar(32);
            h.outtrans((h.group_name)((h.group_link)(id - 1) - 1));
        }
    }
}
export!(reovim_syn_list_one,syn_list_one,(id:i32,syncing:bool,link_only:bool)->());
unsafe fn syn_cmd_list(h: &SyntaxHost, args: *mut c_void, syncing: i32) {
    unsafe {
        let mut arg = command_argument(h, args);
        command_next(h, args, h.find_nextcmd(arg));
        if command_skipped(h, args) {
            return;
        }
        h.list_kind();
        if !syntax_present(h, *h.curwin) {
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
                while id <= (h.group_count)() && !*h.got_int {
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
            while id <= (h.group_count)() && !*h.got_int {
                syn_list_one(h, id, false, false);
                id += 1;
            }
            id = 0;
            while id < (*window_block(h)).clusters.len && !*h.got_int {
                syn_list_cluster(h, id);
                id += 1;
            }
        } else {
            while !ends_command(*arg) && !*h.got_int {
                let end = skiptowhite(arg);
                if *arg == b'@' {
                    let id = syn_scl_namen2id(h, arg.add(1), end.offset_from(arg) as i32 - 1);
                    if id == 0 {
                        h.error(2, arg);
                    } else {
                        syn_list_cluster(h, id - 23000);
                    }
                } else {
                    let id = (h.group_id)(arg, end.offset_from(arg) as usize);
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
    unsafe {
        command_next(h, args, h.check_nextcmd(command_argument(h, args)));
        if !command_skipped(h, args) {
            *h.did_syntax_onoff = true;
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
    unsafe {
        syn_cmd_onoff(h, args, c"syntax".as_ptr().cast_mut().cast());
    }
}
export!(reovim_syn_cmd_on,syn_cmd_on,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_cmd_off(h: &SyntaxHost, args: *mut c_void, _syncing: i32) {
    unsafe {
        syn_cmd_onoff(h, args, c"nosyntax".as_ptr().cast_mut().cast());
    }
}
export!(reovim_syn_cmd_off,syn_cmd_off,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_cmd_manual(h: &SyntaxHost, args: *mut c_void, _syncing: i32) {
    unsafe {
        syn_cmd_onoff(h, args, c"manual".as_ptr().cast_mut().cast());
    }
}
export!(reovim_syn_cmd_manual,syn_cmd_manual,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_maybe_enable(h: &SyntaxHost) {
    unsafe {
        if !*h.did_syntax_onoff {
            let mut storage = mem::MaybeUninit::<[usize; 128]>::uninit();
            let args = storage.as_mut_ptr().cast::<c_void>();
            *field::<*mut u8>(args, h.ex_arg) = c"".as_ptr().cast_mut().cast();
            *field::<i32>(args, h.ex_skip) = 0;
            syn_cmd_on(h, args, 0);
        }
    }
}
export!(entry "syn_maybe_enable", entry_syn_maybe_enable, reovim_syn_maybe_enable, syn_maybe_enable,()->());
unsafe fn ex_syntax(h: &SyntaxHost, args: *mut c_void) {
    unsafe {
        let arg = command_argument(h, args);
        *h.syn_cmdlinep = load(args, h.ex_cmdlinep);
        let mut end = arg;
        while (*end).is_ascii_alphabetic() {
            end = end.add(1);
        }
        let name = h.strndup(arg, end.offset_from(arg) as usize);
        if command_skipped(h, args) {
            *h.emsg_skip += 1;
        }
        let mut i = 0;
        while i < (h.subcommand_count)() {
            if std::ffi::CStr::from_ptr(name.cast()).to_bytes()
                == std::ffi::CStr::from_ptr((h.subcommand_name)(i).cast()).to_bytes()
            {
                *field::<*mut u8>(args, h.ex_arg) = skipwhite(end);
                (h.subcommand_call)(i, args, 0);
                break;
            }
            i += 1;
        }
        if i == (h.subcommand_count)() {
            h.error(4, name);
        }
        ((*h.values).free)(name.cast());
        if command_skipped(h, args) {
            *h.emsg_skip -= 1;
        }
    }
}
export!(entry "ex_syntax", entry_ex_syntax, reovim_ex_syntax, ex_syntax,(args:*mut c_void)->());
unsafe fn ex_ownsyntax(h: &SyntaxHost, args: *mut c_void) {
    unsafe {
        if window_block(h) == field::<SynBlock>(load(*h.curwin, h.win_buffer), h.buf_s) {
            *field::<*mut SynBlock>(*h.curwin, h.win_s) =
                ((*h.values).calloc)(1, h.block_size).cast();
            crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*window_block(h)).keywords));
            crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*window_block(h)).keywords_ic));
            *field::<i32>(*h.curwin, h.win_spell) = 0;
            for offset in [
                h.block_spc,
                h.block_spf,
                h.block_spl,
                h.block_spo,
                h.block_isk,
            ] {
                h.clear_option(field(window_block(h).cast(), offset));
            }
        }
        let mut old = h.get_var(c"b:current_syntax".as_ptr().cast());
        if !old.is_null() {
            old = h.duplicate(old);
        }
        h.syntax_event(command_argument(h, args), *h.curbuf);
        let new = h.get_var(c"b:current_syntax".as_ptr().cast());
        if !new.is_null() {
            h.set_var(c"w:current_syntax".as_ptr().cast(), new);
        }
        if old.is_null() {
            h.unlet(c"b:current_syntax".as_ptr().cast(), 16, true);
        } else {
            h.set_var(c"b:current_syntax".as_ptr().cast(), old);
            ((*h.values).free)(old.cast());
        }
    }
}
export!(entry "ex_ownsyntax", entry_ex_ownsyntax, reovim_ex_ownsyntax, ex_ownsyntax,(args:*mut c_void)->());
unsafe fn ex_syntime(h: &SyntaxHost, args: *mut c_void) {
    unsafe {
        let arg = command_argument(h, args);
        match std::ffi::CStr::from_ptr(arg.cast()).to_bytes() {
            b"on" => *h.syn_time_on = true,
            b"off" => *h.syn_time_on = false,
            b"clear" => syntime_clear(h),
            b"report" => syntime_report(h),
            _ => h.error(5, arg),
        }
    }
}
export!(entry "ex_syntime", entry_ex_syntime, reovim_ex_syntime, ex_syntime,(args:*mut c_void)->());
unsafe extern "C" fn compare_time(a: *const c_void, b: *const c_void) -> i32 {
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
    unsafe {
        if !syntax_present(h, *h.curwin) {
            h.message(1);
            return;
        }
        let mut array = mem::MaybeUninit::<GArray>::uninit();
        let gap = array.as_mut_ptr();
        garray::reovim_ga_init(h.array, gap, mem::size_of::<TimeEntry>() as i32, 50);
        let mut total = 0u64;
        let mut total_count = 0;
        for index in 0..(*window_block(h)).patterns.len {
            let pat = block_pattern(window_block(h), index);
            if (*pat).time.count > 0 {
                garray::grow(h.array, gap, 1);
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
        while index < (*gap).len && !*h.got_int {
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
            h.outtrans((h.group_name)((*entry).id - 1));
            h.puts(c" ".as_ptr().cast());
            h.advance_col(69);
            let length = if *h.columns < 80 { 20 } else { *h.columns - 70 };
            let length =
                length.min(std::ffi::CStr::from_ptr((*entry).pattern.cast()).count_bytes() as i32);
            h.outtrans_len((*entry).pattern, length);
            h.puts(c"\n".as_ptr().cast());
            index += 1;
        }
        garray::clear(h.array, gap);
        if !*h.got_int {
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
    unsafe {
        *include_link_ptr(h) = 0;
        *include_default_ptr(h) = 0;
        *include_none_ptr(h) = 0;
    }
}
export!(entry "reset_expand_highlight", entry_reset_expand_highlight, reovim_reset_expand_highlight, reset_expand_highlight,()->());
unsafe fn set_context_in_echohl_cmd(h: &SyntaxHost, xp: *mut c_void, arg: *const u8) {
    unsafe {
        *field::<i32>(xp, h.xp_context) = h.expand_highlight;
        *field::<*mut u8>(xp, h.xp_pattern) = arg.cast_mut();
        *include_none_ptr(h) = 1;
    }
}
export!(entry "set_context_in_echohl_cmd", entry_set_context_in_echohl_cmd, reovim_set_context_in_echohl_cmd, set_context_in_echohl_cmd,(xp:*mut c_void,arg:*const u8)->());
unsafe fn prefix_case(p: *const u8, length: usize, token: &[u8]) -> bool {
    unsafe {
        length <= token.len()
            && core::slice::from_raw_parts(p, length).eq_ignore_ascii_case(&token[..length])
    }
}
unsafe fn set_context_in_syntax_cmd(h: &SyntaxHost, xp: *mut c_void, arg: *const u8) {
    unsafe {
        *field::<i32>(xp, h.xp_context) = h.expand_syntax;
        *h.expand_what = 0;
        *field::<*mut u8>(xp, h.xp_pattern) = arg.cast_mut();
        *include_link_ptr(h) = 0;
        *include_default_ptr(h) = 0;
        if *arg == 0 {
            return;
        }
        let p = skiptowhite(arg.cast_mut());
        if *p == 0 {
            return;
        }
        *field::<*mut u8>(xp, h.xp_pattern) = skipwhite(p);
        let length = p.offset_from(arg) as usize;
        if *skiptowhite(load(xp, h.xp_pattern)) != 0 {
            *field::<i32>(xp, h.xp_context) = h.expand_nothing;
        } else if prefix_case(arg, length, b"case") {
            *h.expand_what = 1;
        } else if prefix_case(arg, length, b"spell") {
            *h.expand_what = 2;
        } else if prefix_case(arg, length, b"sync") {
            *h.expand_what = 3;
        } else if prefix_case(arg, length, b"list") {
            if *skipwhite(p) == b'@' {
                *h.expand_what = 4;
            } else {
                *field::<i32>(xp, h.xp_context) = h.expand_highlight;
            }
        } else if prefix_case(arg, length, b"keyword")
            || prefix_case(arg, length, b"region")
            || prefix_case(arg, length, b"match")
        {
            *field::<i32>(xp, h.xp_context) = h.expand_highlight;
        } else {
            *field::<i32>(xp, h.xp_context) = h.expand_nothing;
        }
    }
}
export!(entry "set_context_in_syntax_cmd", entry_set_context_in_syntax_cmd, reovim_set_context_in_syntax_cmd, set_context_in_syntax_cmd,(xp:*mut c_void,arg:*const u8)->());
unsafe fn get_syntax_name(h: &SyntaxHost, xp: *mut c_void, index: i32) -> *mut u8 {
    unsafe {
        match *h.expand_what {
            0 => {
                if index < 0 || index >= (h.subcommand_count)() as i32 {
                    ptr::null_mut()
                } else {
                    (h.subcommand_name)(index as usize)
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
                        .min(h.xp_buf_len - 2);
                    let output = field::<u8>(xp, h.xp_buf);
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
            h.regex,
        );
        if *end != *arg {
            h.error(7, arg);
            return ptr::null_mut();
        }
        (*pat).pattern = h.strndup(arg.add(1), end.offset_from(arg) as usize - 1);
        let saved = *h.cpo;
        *h.cpo = empty_option(h);
        (*pat).prog = crate::regex::reovim_vim_regcomp((*pat).pattern, 1, h.regex).cast();
        *h.cpo = saved;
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
                    ((*h.values).free)(list.cast());
                }
                found = true;
            }
            if found {
                (h.redraw_buffer)(35);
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
            *field::<*mut u8>(args, h.ex_arg) = rest;
        }
        *field::<u32>(args, h.ex_argt) |= 0x008 | 0x010;
        (h.separate_nextcmd)(args);
        let arg = command_argument(h, args);
        let source = *arg == b'<' || *arg == b'$' || h.path_absolute(arg);
        if source {
            let mut error = ptr::null();
            if (h.expand_filename)(args, *h.syn_cmdlinep, &mut error) == 0 {
                if !error.is_null() {
                    h.plain_error(error);
                }
                return;
            }
        }
        if *h.running_syn_inc_tag >= 999 {
            h.plain_error(c"E847: Too many syntax includes".as_ptr().cast());
            return;
        }
        let previous_tag = *h.current_syn_inc_tag;
        *h.running_syn_inc_tag += 1;
        *h.current_syn_inc_tag = *h.running_syn_inc_tag;
        let previous_group = (*window_block(h)).topgroup;
        (*window_block(h)).topgroup = group;
        let status = if source {
            (h.source)(command_argument(h, args))
        } else {
            (h.runtime)(command_argument(h, args))
        };
        if status == 0 {
            h.error(6, command_argument(h, args));
        }
        (*window_block(h)).topgroup = previous_group;
        *h.current_syn_inc_tag = previous_tag;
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
    unsafe {
        let mut p = ptr::null_mut();
        let mut total = 0;
        let mut result: *mut i16 = ptr::null_mut();
        let mut failed = false;
        let mut round = 1;
        while round <= 2 {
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
            let mut count = 0;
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
                    } + *h.current_syn_inc_tag;
                } else if bytes.first() == Some(&b'@') {
                    id = if skip {
                        -1
                    } else {
                        syn_check_cluster(h, p.add(1), len as i32 - 1)
                    };
                } else if !bytes.iter().any(|b| b"\\.*^$~[".contains(b)) {
                    id = (h.check_group)(p, len);
                } else {
                    let name = ((*h.values).malloc)(len + 3).cast::<u8>();
                    ptr::copy_nonoverlapping(p, name.add(1), len);
                    *name = b'^';
                    *name.add(len + 1) = b'$';
                    *name.add(len + 2) = 0;
                    let mut m = mem::MaybeUninit::<crate::regex::Match>::uninit();
                    let mp = m.as_mut_ptr();
                    (*mp).prog = crate::regex::reovim_vim_regcomp(name, 1, h.regex);
                    if (*mp).prog.is_null() {
                        failed = true;
                        ((*h.array).free)(name.cast());
                        break;
                    }
                    (*mp).ic = true;
                    id = 0;
                    for i in (0..(h.group_count)()).rev() {
                        if crate::regex::reovim_vim_regexec_string(
                            mp,
                            (h.group_name)(i),
                            0,
                            false,
                            h.regex,
                        ) {
                            if round == 2 {
                                if count >= total {
                                    ((*h.array).free)(result.cast());
                                    round = 1;
                                } else {
                                    *result.add(count as usize) = (i + 1) as i16;
                                }
                            }
                            count += 1;
                            id = -1;
                        }
                    }
                    h.regfree((*mp).prog.cast());
                    ((*h.array).free)(name.cast());
                }
                if id == 0 {
                    h.error(16, p);
                    failed = true;
                    break;
                }
                if id > 0 {
                    if round == 2 {
                        if count >= total {
                            ((*h.array).free)(result.cast());
                            round = 1;
                        } else {
                            *result.add(count as usize) = id as i16;
                        }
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
                result = ((*h.values).malloc)((count as usize + 1) * mem::size_of::<i16>()).cast();
                *result.add(count as usize) = 0;
                total = count;
            }
            round += 1;
        }
        *arg = p;
        if failed || result.is_null() {
            ((*h.array).free)(result.cast());
            return 0;
        }
        if (*list).is_null() {
            *list = result;
        } else {
            ((*h.array).free)(result.cast());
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
                            let id = (h.group_id)(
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
                                ((*h.array).free)(name.cast());
                                return ptr::null_mut();
                            }
                        }
                        ((*h.array).free)(name.cast());
                        arg = skipwhite(arg);
                    } else if flags == HL_FOLD && h.fold_syntax(*h.curwin) {
                        h.fold_update(*h.curwin);
                    }
                }
            }
        }
        arg
    }
}
export!(reovim_get_syn_options,get_syn_options,(arg:*mut u8,opt:*mut SynOptions,conceal_char:*mut i32,skip:i32)->*mut u8);
unsafe fn init_syn_patterns(h: &SyntaxHost) {
    unsafe {
        let a = ptr::addr_of_mut!((*window_block(h)).patterns);
        (*a).itemsize = mem::size_of::<SynPattern>() as i32;
        garray::reovim_ga_set_growsize(h.array, a, 10);
    }
}
export!(reovim_init_syn_patterns,init_syn_patterns,()->());
unsafe fn syn_cmd_keyword(h: &SyntaxHost, args: *mut c_void, _syncing: i32) {
    unsafe {
        let arg = command_argument(h, args);
        let mut end = ptr::null_mut();
        let mut rest = get_group_name(h, arg, &mut end);
        if !rest.is_null() {
            let id = if command_skipped(h, args) {
                -1
            } else {
                (h.check_group)(arg, end.offset_from(arg) as usize)
            };
            if id != 0 {
                let buffer =
                    ((*h.values).malloc)(std::ffi::CStr::from_ptr(rest.cast()).count_bytes() + 1)
                        .cast::<u8>();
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
                let mut out = buffer;
                while !rest.is_null() && !ends_command(*rest) {
                    rest = get_syn_options(h, rest, &mut opt, &mut conceal, load(args, h.ex_skip));
                    if rest.is_null() || ends_command(*rest) {
                        break;
                    }
                    while *rest != 0 && *rest != b' ' && *rest != b'\t' {
                        if *rest == b'\\' && *rest.add(1) != 0 {
                            rest = rest.add(1);
                        }
                        *out = *rest;
                        out = out.add(1);
                        rest = rest.add(1);
                    }
                    *out = 0;
                    out = out.add(1);
                    count += 1;
                    rest = skipwhite(rest);
                }
                if !command_skipped(h, args) {
                    syn_incl_toplevel(h, id, &mut opt.flags);
                    let mut kw = buffer;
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
                                    (h.keyword_trailing_error)(kw, p.add(2));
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
                ((*h.array).free)(buffer.cast());
                ((*h.array).free)(opt.cont_in_list.cast());
                ((*h.array).free)(opt.next_list.cast());
            }
        }
        if rest.is_null() {
            h.error(5, arg);
        } else {
            command_next(h, args, h.check_nextcmd(rest));
        }
        (h.redraw_buffer)(35);
        syn_stack_free_all(h, window_block(h));
    }
}
export!(reovim_syn_cmd_keyword,syn_cmd_keyword,(args:*mut c_void,syncing:i32)->());
unsafe fn syn_cmd_match(h: &SyntaxHost, args: *mut c_void, syncing: i32) {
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
        rest = get_syn_options(h, rest, &mut opt, &mut conceal, load(args, h.ex_skip));
        init_syn_patterns(h);
        let mut value: SynPattern = mem::zeroed();
        rest = get_syn_pattern(h, rest, &mut value);
        if *(*h.regex).had_eol != 0 && opt.flags & 0x800 == 0 {
            opt.flags |= 8;
        }
        rest = get_syn_options(h, rest, &mut opt, &mut conceal, load(args, h.ex_skip));
        if !rest.is_null() {
            command_next(h, args, h.check_nextcmd(rest));
            if !ends_command(*rest) || command_skipped(h, args) {
                rest = ptr::null_mut();
            } else {
                let id = (h.check_group)(arg, end.offset_from(arg) as usize);
                if id != 0 {
                    syn_incl_toplevel(h, id, &mut opt.flags);
                    let a = ptr::addr_of_mut!((*window_block(h)).patterns);
                    garray::grow(h.array, a, 1);
                    let pat = (*a).data.cast::<SynPattern>().add((*a).len as usize);
                    (*a).len += 1;
                    ptr::copy_nonoverlapping(&value, pat, 1);
                    (*pat).syncing = syncing != 0;
                    (*pat).kind = 1;
                    (*pat).syn.id = id as i16;
                    (*pat).syn.inc_tag = *h.current_syn_inc_tag;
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
                    (h.redraw_buffer)(35);
                    syn_stack_free_all(h, window_block(h));
                    return;
                }
            }
        }
        h.regfree(value.prog);
        ((*h.array).free)(value.pattern.cast());
        ((*h.array).free)(opt.cont_list.cast());
        ((*h.array).free)(opt.cont_in_list.cast());
        ((*h.array).free)(opt.next_list.cast());
        if rest.is_null() {
            h.error(5, arg);
        }
    }
}
export!(reovim_syn_cmd_match,syn_cmd_match,(args:*mut c_void,syncing:i32)->());
#[repr(C)]
struct PatternLink {
    pattern: *mut SynPattern,
    group: i32,
    next: *mut PatternLink,
}
unsafe fn syn_cmd_region(h: &SyntaxHost, args: *mut c_void, syncing: i32) {
    unsafe {
        let arg = command_argument(h, args);
        let mut end = ptr::null_mut();
        let mut rest = get_group_name(h, arg, &mut end);
        let mut lists: [*mut PatternLink; 3] = [ptr::null_mut(); 3];
        let mut key: *mut u8 = ptr::null_mut();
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
            rest = get_syn_options(h, rest, &mut opt, &mut conceal, load(args, h.ex_skip));
            if rest.is_null() || ends_command(*rest) {
                break;
            }
            let mut key_end = rest;
            while *key_end != 0 && *key_end != b' ' && *key_end != b'\t' && *key_end != b'=' {
                key_end = key_end.add(1);
            }
            ((*h.array).free)(key.cast());
            key = syntax_key(h, rest, key_end.offset_from(rest) as usize);
            let kind = match std::ffi::CStr::from_ptr(key.cast()).to_bytes() {
                b"MATCHGROUP" => 3,
                b"START" => 0,
                b"END" => 2,
                b"SKIP" => {
                    if !lists[1].is_null() {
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
                    (h.check_group)(rest, p.offset_from(rest) as usize)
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
                let link =
                    ((*h.values).malloc)(mem::size_of::<PatternLink>()).cast::<PatternLink>();
                (*link).next = lists[kind];
                lists[kind] = link;
                (*link).pattern = ((*h.values).calloc)(1, mem::size_of::<SynPattern>()).cast();
                *(*h.regex).extmatch_flags = if kind == 0 { 1 } else { 2 };
                rest = get_syn_pattern(h, rest, (*link).pattern);
                *(*h.regex).extmatch_flags = 0;
                if kind == 2 && *(*h.regex).had_eol != 0 && opt.flags & 0x800 == 0 {
                    (*(*link).pattern).flags |= 8;
                }
                (*link).group = group;
                count += 1;
            }
        }
        ((*h.array).free)(key.cast());
        if illegal || missing {
            rest = ptr::null_mut();
        }
        if !rest.is_null() && (lists[0].is_null() || lists[2].is_null()) {
            missing = true;
            rest = ptr::null_mut();
        }
        if !rest.is_null() {
            command_next(h, args, h.check_nextcmd(rest));
            if !ends_command(*rest) || command_skipped(h, args) {
                rest = ptr::null_mut();
            } else {
                garray::grow(
                    h.array,
                    ptr::addr_of_mut!((*window_block(h)).patterns),
                    count,
                );
                let id = (h.check_group)(arg, end.offset_from(arg) as usize);
                if id != 0 {
                    syn_incl_toplevel(h, id, &mut opt.flags);
                    let mut idx = (*window_block(h)).patterns.len;
                    for (kind, &head) in lists.iter().enumerate() {
                        let mut link = head;
                        while !link.is_null() {
                            let pat = (*window_block(h))
                                .patterns
                                .data
                                .cast::<SynPattern>()
                                .add(idx as usize);
                            ptr::copy_nonoverlapping((*link).pattern, pat, 1);
                            (*pat).syncing = syncing != 0;
                            (*pat).kind = match kind {
                                0 => 2,
                                1 => 4,
                                _ => 3,
                            };
                            (*pat).flags |= opt.flags;
                            (*pat).syn.id = id as i16;
                            (*pat).syn.inc_tag = *h.current_syn_inc_tag;
                            (*pat).match_id = (*link).group as i16;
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
                            link = (*link).next;
                        }
                    }
                    (h.redraw_buffer)(35);
                    syn_stack_free_all(h, window_block(h));
                    success = true;
                }
            }
        }
        for head in lists {
            let mut link = head;
            while !link.is_null() {
                if !success && !(*link).pattern.is_null() {
                    h.regfree((*(*link).pattern).prog);
                    ((*h.array).free)((*(*link).pattern).pattern.cast());
                }
                ((*h.array).free)((*link).pattern.cast());
                let next = (*link).next;
                ((*h.array).free)(link.cast());
                link = next;
            }
        }
        if !success {
            ((*h.array).free)(opt.cont_list.cast());
            ((*h.array).free)(opt.cont_in_list.cast());
            ((*h.array).free)(opt.next_list.cast());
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
    unsafe {
        let mut start = command_argument(h, args);
        let mut key: *mut u8 = ptr::null_mut();
        let mut illegal = false;
        let mut finished = false;
        if ends_command(*start) {
            syn_cmd_list(h, args, 1);
            return;
        }
        while !ends_command(*start) {
            let end = skiptowhite(start);
            let mut next = skipwhite(end);
            ((*h.array).free)(key.cast());
            key = syntax_key(h, start, end.offset_from(start) as usize);
            let bytes = std::ffi::CStr::from_ptr(key.cast()).to_bytes();
            if bytes == b"CCOMMENT" {
                if !command_skipped(h, args) {
                    (*window_block(h)).sync_flags |= 1;
                }
                if !ends_command(*next) {
                    let end = skiptowhite(next);
                    if !command_skipped(h, args) {
                        (*window_block(h)).sync_id =
                            (h.check_group)(next, end.offset_from(next) as usize) as i16;
                    }
                    next = skipwhite(end);
                } else if !command_skipped(h, args) {
                    (*window_block(h)).sync_id = (h.group_id)(c"Comment".as_ptr().cast(), 7) as i16;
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
                let mut digits = key.add(offset);
                let n = h.digits32(&mut digits, false, 0);
                if !command_skipped(h, args) {
                    if bytes[4] == b'B' {
                        (*window_block(h)).sync_linebreaks = n;
                    } else if bytes[1] == b'A' {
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
                    h.regex,
                );
                if *end != *next {
                    illegal = true;
                    break;
                }
                if !command_skipped(h, args) {
                    (*window_block(h)).linecont_pattern =
                        h.strndup(next.add(1), end.offset_from(next) as usize - 1);
                    (*window_block(h)).linecont_ic = (*window_block(h)).ic;
                    let saved = *h.cpo;
                    *h.cpo = empty_option(h);
                    (*window_block(h)).linecont_prog = crate::regex::reovim_vim_regcomp(
                        (*window_block(h)).linecont_pattern,
                        1,
                        h.regex,
                    )
                    .cast();
                    *h.cpo = saved;
                    syn_clear_time(h, ptr::addr_of_mut!((*window_block(h)).linecont_time));
                    if (*window_block(h)).linecont_prog.is_null() {
                        ((*h.array).free)((*window_block(h)).linecont_pattern.cast());
                        (*window_block(h)).linecont_pattern = ptr::null_mut();
                        finished = true;
                        break;
                    }
                }
                next = skipwhite(end.add(1));
            } else {
                *field::<*mut u8>(args, h.ex_arg) = next;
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
        ((*h.array).free)(key.cast());
        if illegal {
            h.error(20, start);
        } else if !finished {
            command_next(h, args, h.check_nextcmd(start));
            (h.redraw_buffer)(35);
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
    unsafe {
        let mut line = h.line((*h.runtime_state).syn_buf, (*h.runtime_state).current_lnum);
        let col = (*h.runtime_state).current_col as usize;
        if *line.add(col) == 0 && col != 0 {
            if (*h.runtime_state).next_match_idx >= 0
                && (*h.runtime_state).next_match_col >= (*h.runtime_state).current_col
                && (*h.runtime_state).next_match_col != i32::MAX
            {
                push_next_match(h);
            }
            (*h.runtime_state).current_finished = true;
            (*h.runtime_state).current_state_stored = false;
            return 0;
        }
        if *line.add(col) == 0 || *line.add(col + 1) == 0 {
            (*h.runtime_state).current_finished = true;
            (*h.runtime_state).current_state_stored = false;
        }
        if *h.try_next_column {
            (*h.runtime_state).next_match_idx = -1;
            *h.try_next_column = false;
        }
        let keywords = !syncing
            && ((*(*h.runtime_state).syn_block).keywords.used > 0
                || (*(*h.runtime_state).syn_block).keywords_ic.used > 0);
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
            cur = if ((*h.runtime_state).current_state).len != 0 {
                item(h, ((*h.runtime_state).current_state).len - 1)
            } else {
                ptr::null_mut()
            };
            if (*(*h.runtime_state).syn_block).containedin != 0
                || cur.is_null()
                || !(*cur).cont_list.is_null()
            {
                if keywords {
                    // Before this first lookup, only chartab copies and state reads ran.
                    // Subsequent iterations reacquire the line after regexp/callback work.
                    if !use_initial_line {
                        line = h.line((*h.runtime_state).syn_buf, (*h.runtime_state).current_lnum);
                    }
                    let at = line.add((*h.runtime_state).current_col as usize);
                    if syntax_word(h, at, (*h.runtime_state).syn_buf)
                        && ((*h.runtime_state).current_col == 0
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
                                (*h.runtime_state).syn_buf,
                            ))
                    {
                        let mut end = 0;
                        let mut flags = 0;
                        let mut next = ptr::null_mut();
                        let mut cchar = 0;
                        id = check_keyword_id(
                            h,
                            line,
                            (*h.runtime_state).current_col,
                            &mut end,
                            &mut flags,
                            &mut next,
                            cur,
                            &mut cchar,
                        );
                        if id != 0 {
                            push_current_state(h, -1);
                            cur = item(h, ((*h.runtime_state).current_state).len - 1);
                            (*cur).start_col = (*h.runtime_state).current_col;
                            (*cur).highlight_start = Pos {
                                line: (*h.runtime_state).current_lnum,
                                col: 0,
                            };
                            (*cur).match_end = Pos {
                                line: (*h.runtime_state).current_lnum,
                                col: end,
                            };
                            (*cur).highlight_end = Pos {
                                line: (*h.runtime_state).current_lnum,
                                col: end,
                            };
                            (*cur).ends = 1;
                            (*cur).end_idx = 0;
                            (*cur).flags = flags;
                            (*cur).seqnr = (*h.runtime_state).next_seqnr;
                            (*h.runtime_state).next_seqnr += 1;
                            (*cur).cchar = cchar;
                            if ((*h.runtime_state).current_state).len > 1 {
                                (*cur).flags |=
                                    (*item(h, ((*h.runtime_state).current_state).len - 2)).flags
                                        & HL_CONCEAL;
                            }
                            (*cur).id = id;
                            (*cur).trans_id = id;
                            if flags & HL_TRANSP != 0 {
                                if ((*h.runtime_state).current_state).len < 2 {
                                    (*cur).attr = 0;
                                    (*cur).trans_id = 0;
                                } else {
                                    let prev = item(h, ((*h.runtime_state).current_state).len - 2);
                                    (*cur).attr = (*prev).attr;
                                    (*cur).trans_id = (*prev).trans_id;
                                }
                            } else {
                                (*cur).attr = (h.id_attr)(id);
                            }
                            (*cur).cont_list = ptr::null_mut();
                            (*cur).next_list = next;
                            check_keepend(h);
                        }
                    }
                }
                if id == 0 && (*(*h.runtime_state).syn_block).patterns.len != 0 {
                    if (*h.runtime_state).next_match_idx < 0
                        || (*h.runtime_state).next_match_col < (*h.runtime_state).current_col
                    {
                        (*h.runtime_state).next_match_idx = 0;
                        (*h.runtime_state).next_match_col = i32::MAX;
                        for idx in (0..(*(*h.runtime_state).syn_block).patterns.len).rev() {
                            let pat = pattern(h, idx);
                            if (*pat).syncing != syncing
                                || (!displaying && (*pat).flags & 0x1000 != 0)
                                || !matches!((*pat).kind, 1 | 2)
                            {
                                continue;
                            }
                            let eligible = if !((*h.runtime_state).current_next_list).is_null() {
                                in_id_list(
                                    h,
                                    ptr::null_mut(),
                                    (*h.runtime_state).current_next_list,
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
                            if (*pat).line_id == (*h.runtime_state).current_line_id
                                && (*pat).start_col >= (*h.runtime_state).next_match_col
                            {
                                continue;
                            }
                            (*pat).line_id = (*h.runtime_state).current_line_id;
                            let start_column =
                                ((*h.runtime_state).current_col - (*pat).offsets[6]).max(0);
                            (*mp).ic = (*pat).ic;
                            (*mp).prog = (*pat).prog.cast();
                            let matched = syn_regexec(
                                h,
                                mp,
                                (*h.runtime_state).current_lnum,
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
                            if pos.line > (*h.runtime_state).current_lnum {
                                (*pat).start_col = i32::MAX;
                                continue;
                            }
                            let start = pos.col;
                            (*pat).start_col = start;
                            if start >= (*h.runtime_state).next_match_col {
                                continue;
                            }
                            if did_match_already(h, idx, &mut zero) {
                                *h.try_next_column = true;
                                continue;
                            }
                            let mut end = (*mp).end[0];
                            let mut hl_start = Pos { line: 0, col: 0 };
                            let mut eos = Pos { line: 0, col: 0 };
                            syn_add_start_off(h, &mut hl_start, mp, pat, 2, -1);
                            syn_add_end_off(h, &mut eos, mp, pat, 4, 0);
                            crate::regex::reovim_unref_extmatch(external, h.regex);
                            external = *(*h.regex).ext_out;
                            *(*h.regex).ext_out = ptr::null_mut();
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
                                if end.line == (*h.runtime_state).current_lnum
                                    && end.col + i32::from(syncing) < start
                                {
                                    if (*mp).start[0].col == (*mp).end[0].col {
                                        *h.try_next_column = true;
                                    }
                                    continue;
                                }
                            }
                            if hl_start.line == (*h.runtime_state).current_lnum
                                && hl_start.col < start
                            {
                                hl_start.col = start;
                            }
                            limit_pos_zero(h, &mut hl_end, &mut end);
                            (*h.runtime_state).next_match_idx = idx;
                            (*h.runtime_state).next_match_col = start;
                            (*h.runtime_state).next_match_m_endpos = end;
                            (*h.runtime_state).next_match_h_endpos = hl_end;
                            (*h.runtime_state).next_match_h_startpos = hl_start;
                            (*h.runtime_state).next_match_flags = flags;
                            (*h.runtime_state).next_match_eos_pos = eos;
                            (*h.runtime_state).next_match_eoe_pos = eoe;
                            (*h.runtime_state).next_match_end_idx = end_idx;
                            crate::regex::reovim_unref_extmatch(
                                (*h.runtime_state).next_match_extmatch,
                                h.regex,
                            );
                            (*h.runtime_state).next_match_extmatch = external;
                            external = ptr::null_mut();
                        }
                    }
                    if (*h.runtime_state).next_match_idx >= 0
                        && (*h.runtime_state).next_match_col == (*h.runtime_state).current_col
                    {
                        let pat = pattern(h, (*h.runtime_state).next_match_idx);
                        if ((*h.runtime_state).next_match_m_endpos).line
                            == (*h.runtime_state).current_lnum
                            && ((*h.runtime_state).next_match_m_endpos).col
                                == (*h.runtime_state).current_col
                            && !(*pat).next_list.is_null()
                        {
                            (*h.runtime_state).current_next_list = (*pat).next_list;
                            (*h.runtime_state).current_next_flags = (*pat).flags;
                            keep_next = true;
                            zero_next = true;
                            garray::grow(h.array, &mut zero, 1);
                            *zero.data.cast::<i32>().add(zero.len as usize) =
                                (*h.runtime_state).next_match_idx;
                            zero.len += 1;
                            (*h.runtime_state).next_match_idx = -1;
                        } else {
                            cur = push_next_match(h);
                        }
                        found = true;
                    }
                }
            }
            if !((*h.runtime_state).current_next_list).is_null() && !keep_next {
                if !found {
                    line = h.line((*h.runtime_state).syn_buf, (*h.runtime_state).current_lnum);
                    if ((*h.runtime_state).current_next_flags & 0x100 != 0
                        && matches!(
                            *line.add((*h.runtime_state).current_col as usize),
                            b' ' | b'\t'
                        ))
                        || ((*h.runtime_state).current_next_flags & 0x200 != 0 && *line == 0)
                    {
                        break;
                    }
                }
                (*h.runtime_state).current_next_list = ptr::null_mut();
                (*h.runtime_state).next_match_idx = -1;
                if !zero_next {
                    found = true;
                }
            }
            if !found {
                break;
            }
        }
        restore_chartab(h, chartab.as_mut_ptr().cast());
        (*h.runtime_state).current_attr = 0;
        (*h.runtime_state).current_id = 0;
        (*h.runtime_state).current_trans_id = 0;
        (*h.runtime_state).current_flags = 0;
        (*h.runtime_state).current_seqnr = 0;
        if !cur.is_null() {
            let mut active = ptr::null_mut();
            for idx in (0..((*h.runtime_state).current_state).len).rev() {
                active = item(h, idx);
                if ((*h.runtime_state).current_lnum > (*active).highlight_start.line
                    || ((*h.runtime_state).current_lnum == (*active).highlight_start.line
                        && (*h.runtime_state).current_col >= (*active).highlight_start.col))
                    && ((*active).highlight_end.line == 0
                        || (*h.runtime_state).current_lnum < (*active).highlight_end.line
                        || ((*h.runtime_state).current_lnum == (*active).highlight_end.line
                            && (*h.runtime_state).current_col < (*active).highlight_end.col))
                {
                    (*h.runtime_state).current_attr = (*active).attr;
                    (*h.runtime_state).current_id = (*active).id;
                    (*h.runtime_state).current_trans_id = (*active).trans_id;
                    (*h.runtime_state).current_flags = (*active).flags;
                    (*h.runtime_state).current_seqnr = (*active).seqnr;
                    (*h.runtime_state).current_sub_char = (*active).cchar;
                    break;
                }
            }
            if !can_spell.is_null() {
                let block = (*h.runtime_state).syn_block;
                let mut syn = SpSyn {
                    inc_tag: 0,
                    id: 0,
                    cont_in_list: ptr::null_mut(),
                };
                if (*block).spell_cluster == 0 {
                    if (*block).nospell_cluster == 0 || (*h.runtime_state).current_trans_id == 0 {
                        *can_spell = (*block).spell != 2;
                    } else {
                        syn.id = (*block).nospell_cluster as i16;
                        *can_spell = in_id_list(h, active, (*active).cont_list, &mut syn, 0) == 0;
                    }
                } else if (*h.runtime_state).current_trans_id == 0 {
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
                if ((*h.runtime_state).current_state).len != 0
                    && *h
                        .line((*h.runtime_state).syn_buf, (*h.runtime_state).current_lnum)
                        .add((*h.runtime_state).current_col as usize)
                        != 0
                {
                    (*h.runtime_state).current_col += 1;
                    check_state_ends(h);
                    (*h.runtime_state).current_col -= 1;
                }
            }
        } else if !can_spell.is_null() {
            *can_spell = if (*(*h.runtime_state).syn_block).spell == 0 {
                (*(*h.runtime_state).syn_block).spell_cluster == 0
            } else {
                (*(*h.runtime_state).syn_block).spell == 1
            };
        }
        if !((*h.runtime_state).current_next_list).is_null() {
            line = h.line((*h.runtime_state).syn_buf, (*h.runtime_state).current_lnum);
            let col = (*h.runtime_state).current_col as usize;
            if *line.add(col) != 0
                && *line.add(col + 1) == 0
                && (*h.runtime_state).current_next_flags & (0x80 | 0x200) == 0
            {
                (*h.runtime_state).current_next_list = ptr::null_mut();
            }
        }
        if zero.len != 0 {
            garray::clear(h.array, &mut zero);
        }
        crate::regex::reovim_unref_extmatch(*(*h.regex).ext_out, h.regex);
        *(*h.regex).ext_out = ptr::null_mut();
        crate::regex::reovim_unref_extmatch(external, h.regex);
        (*h.runtime_state).current_attr
    }
}
export!(reovim_syn_current_attr,syn_current_attr,(syncing:bool,displaying:bool,can_spell:*mut bool,keep_state:bool)->i32);

// These command tokens have a proven byte range. The native allocator retains ownership.
unsafe fn syntax_key(h: &SyntaxHost, source: *const u8, len: usize) -> *mut u8 {
    unsafe {
        let output = ((*h.values).malloc)(len + 1).cast::<u8>();
        for (i, byte) in core::slice::from_raw_parts(source, len).iter().enumerate() {
            *output.add(i) = byte.to_ascii_uppercase();
        }
        *output.add(len) = 0;
        output
    }
}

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

/// Native syntax ABI, including complete private layouts and a borrowed synblock prefix.
/// # Safety
/// `out` has capacity writable usize elements, or is null when capacity is zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_syntax_layout(out: *mut usize, capacity: usize) -> usize {
    let values = [
        mem::size_of::<SynRuntime>(),
        mem::align_of::<SynRuntime>(),
        mem::offset_of!(SynRuntime, current_attr),
        mem::offset_of!(SynRuntime, current_id),
        mem::offset_of!(SynRuntime, current_trans_id),
        mem::offset_of!(SynRuntime, current_flags),
        mem::offset_of!(SynRuntime, current_seqnr),
        mem::offset_of!(SynRuntime, current_sub_char),
        mem::offset_of!(SynRuntime, keepend_level),
        mem::offset_of!(SynRuntime, next_seqnr),
        mem::offset_of!(SynRuntime, next_match_col),
        mem::offset_of!(SynRuntime, next_match_m_endpos),
        mem::offset_of!(SynRuntime, next_match_h_startpos),
        mem::offset_of!(SynRuntime, next_match_h_endpos),
        mem::offset_of!(SynRuntime, next_match_idx),
        mem::offset_of!(SynRuntime, next_match_flags),
        mem::offset_of!(SynRuntime, next_match_eos_pos),
        mem::offset_of!(SynRuntime, next_match_eoe_pos),
        mem::offset_of!(SynRuntime, next_match_end_idx),
        mem::offset_of!(SynRuntime, next_match_extmatch),
        mem::offset_of!(SynRuntime, current_lnum),
        mem::offset_of!(SynRuntime, current_col),
        mem::offset_of!(SynRuntime, current_state_stored),
        mem::offset_of!(SynRuntime, current_finished),
        mem::offset_of!(SynRuntime, current_state),
        mem::offset_of!(SynRuntime, current_next_list),
        mem::offset_of!(SynRuntime, current_next_flags),
        mem::offset_of!(SynRuntime, current_line_id),
        mem::offset_of!(SynRuntime, syn_win),
        mem::offset_of!(SynRuntime, syn_buf),
        mem::offset_of!(SynRuntime, syn_block),
        mem::size_of::<Pos>(),
        mem::align_of::<Pos>(),
        mem::offset_of!(Pos, line),
        mem::offset_of!(Pos, col),
        mem::size_of::<SpSyn>(),
        mem::align_of::<SpSyn>(),
        mem::offset_of!(SpSyn, inc_tag),
        mem::offset_of!(SpSyn, id),
        mem::offset_of!(SpSyn, cont_in_list),
        mem::size_of::<SynTime>(),
        mem::align_of::<SynTime>(),
        mem::offset_of!(SynTime, total),
        mem::offset_of!(SynTime, slowest),
        mem::offset_of!(SynTime, count),
        mem::offset_of!(SynTime, matched),
        mem::size_of::<SynPattern>(),
        mem::align_of::<SynPattern>(),
        mem::offset_of!(SynPattern, kind),
        mem::offset_of!(SynPattern, syncing),
        mem::offset_of!(SynPattern, match_id),
        mem::offset_of!(SynPattern, off_flags),
        mem::offset_of!(SynPattern, offsets),
        mem::offset_of!(SynPattern, flags),
        mem::offset_of!(SynPattern, cchar),
        mem::offset_of!(SynPattern, ic),
        mem::offset_of!(SynPattern, sync_idx),
        mem::offset_of!(SynPattern, line_id),
        mem::offset_of!(SynPattern, start_col),
        mem::offset_of!(SynPattern, cont_list),
        mem::offset_of!(SynPattern, next_list),
        mem::offset_of!(SynPattern, syn),
        mem::offset_of!(SynPattern, pattern),
        mem::offset_of!(SynPattern, prog),
        mem::offset_of!(SynPattern, time),
        mem::size_of::<StateItem>(),
        mem::align_of::<StateItem>(),
        mem::offset_of!(StateItem, idx),
        mem::offset_of!(StateItem, id),
        mem::offset_of!(StateItem, trans_id),
        mem::offset_of!(StateItem, match_lnum),
        mem::offset_of!(StateItem, start_col),
        mem::offset_of!(StateItem, match_end),
        mem::offset_of!(StateItem, highlight_start),
        mem::offset_of!(StateItem, highlight_end),
        mem::offset_of!(StateItem, end_of_end),
        mem::offset_of!(StateItem, end_idx),
        mem::offset_of!(StateItem, ends),
        mem::offset_of!(StateItem, attr),
        mem::offset_of!(StateItem, flags),
        mem::offset_of!(StateItem, seqnr),
        mem::offset_of!(StateItem, cchar),
        mem::offset_of!(StateItem, cont_list),
        mem::offset_of!(StateItem, next_list),
        mem::offset_of!(StateItem, extmatch),
        mem::size_of::<BufState>(),
        mem::align_of::<BufState>(),
        mem::offset_of!(BufState, idx),
        mem::offset_of!(BufState, flags),
        mem::offset_of!(BufState, seqnr),
        mem::offset_of!(BufState, cchar),
        mem::offset_of!(BufState, extmatch),
        mem::size_of::<StateStorage>(),
        mem::align_of::<StateStorage>(),
        mem::offset_of!(StateStorage, fixed),
        mem::offset_of!(StateStorage, array),
        mem::size_of::<SynState>(),
        mem::align_of::<SynState>(),
        mem::offset_of!(SynState, next),
        mem::offset_of!(SynState, lnum),
        mem::offset_of!(SynState, storage),
        mem::offset_of!(SynState, next_flags),
        mem::offset_of!(SynState, len),
        mem::offset_of!(SynState, next_list),
        mem::offset_of!(SynState, tick),
        mem::offset_of!(SynState, change_lnum),
        mem::size_of::<SynBlock>(),
        mem::align_of::<SynBlock>(),
        mem::offset_of!(SynBlock, keywords),
        mem::offset_of!(SynBlock, keywords_ic),
        mem::offset_of!(SynBlock, error),
        mem::offset_of!(SynBlock, slow),
        mem::offset_of!(SynBlock, ic),
        mem::offset_of!(SynBlock, foldlevel),
        mem::offset_of!(SynBlock, spell),
        mem::offset_of!(SynBlock, patterns),
        mem::offset_of!(SynBlock, clusters),
        mem::offset_of!(SynBlock, spell_cluster),
        mem::offset_of!(SynBlock, nospell_cluster),
        mem::offset_of!(SynBlock, containedin),
        mem::offset_of!(SynBlock, sync_flags),
        mem::offset_of!(SynBlock, sync_id),
        mem::offset_of!(SynBlock, sync_minlines),
        mem::offset_of!(SynBlock, sync_maxlines),
        mem::offset_of!(SynBlock, sync_linebreaks),
        mem::offset_of!(SynBlock, linecont_pattern),
        mem::offset_of!(SynBlock, linecont_prog),
        mem::offset_of!(SynBlock, linecont_time),
        mem::offset_of!(SynBlock, linecont_ic),
        mem::offset_of!(SynBlock, topgroup),
        mem::offset_of!(SynBlock, conceal),
        mem::offset_of!(SynBlock, folditems),
        mem::offset_of!(SynBlock, state_array),
        mem::offset_of!(SynBlock, state_len),
        mem::offset_of!(SynBlock, first),
        mem::offset_of!(SynBlock, firstfree),
        mem::offset_of!(SynBlock, free_count),
        mem::offset_of!(SynBlock, check_lnum),
        mem::offset_of!(SynBlock, last_tick),
        mem::size_of::<SynCluster>(),
        mem::align_of::<SynCluster>(),
        mem::offset_of!(SynCluster, name),
        mem::offset_of!(SynCluster, upper),
        mem::offset_of!(SynCluster, list),
        mem::size_of::<Keyword>(),
        mem::align_of::<Keyword>(),
        mem::offset_of!(Keyword, next),
        mem::offset_of!(Keyword, syn),
        mem::offset_of!(Keyword, next_list),
        mem::offset_of!(Keyword, flags),
        mem::offset_of!(Keyword, cchar),
        mem::offset_of!(Keyword, name),
        mem::size_of::<TimeEntry>(),
        mem::align_of::<TimeEntry>(),
        mem::offset_of!(TimeEntry, total),
        mem::offset_of!(TimeEntry, count),
        mem::offset_of!(TimeEntry, matched),
        mem::offset_of!(TimeEntry, slowest),
        mem::offset_of!(TimeEntry, average),
        mem::offset_of!(TimeEntry, id),
        mem::offset_of!(TimeEntry, pattern),
        mem::size_of::<SynOptions>(),
        mem::align_of::<SynOptions>(),
        mem::offset_of!(SynOptions, flags),
        mem::offset_of!(SynOptions, keyword),
        mem::offset_of!(SynOptions, sync_idx),
        mem::offset_of!(SynOptions, has_cont_list),
        mem::offset_of!(SynOptions, cont_list),
        mem::offset_of!(SynOptions, cont_in_list),
        mem::offset_of!(SynOptions, next_list),
        mem::size_of::<KeyValue>(),
        mem::align_of::<KeyValue>(),
        mem::offset_of!(KeyValue, key),
        mem::offset_of!(KeyValue, value),
        mem::offset_of!(KeyValue, length),
        mem::size_of::<SyntaxHost>(),
        mem::align_of::<SyntaxHost>(),
        mem::offset_of!(SyntaxHost, array),
        mem::offset_of!(SyntaxHost, values),
        mem::offset_of!(SyntaxHost, regex),
        mem::offset_of!(SyntaxHost, syn_tm),
        mem::offset_of!(SyntaxHost, current_syn_inc_tag),
        mem::offset_of!(SyntaxHost, running_syn_inc_tag),
        mem::offset_of!(SyntaxHost, syn_time_on),
        mem::offset_of!(SyntaxHost, did_syntax_onoff),
        mem::offset_of!(SyntaxHost, display_tick),
        mem::offset_of!(SyntaxHost, rows),
        mem::offset_of!(SyntaxHost, empty_option),
        mem::offset_of!(SyntaxHost, changedtick),
        mem::offset_of!(SyntaxHost, block_isk),
        mem::offset_of!(SyntaxHost, block_chartab),
        mem::offset_of!(SyntaxHost, win_s),
        mem::offset_of!(SyntaxHost, win_buffer),
        mem::offset_of!(SyntaxHost, win_next),
        mem::offset_of!(SyntaxHost, win_fdn),
        mem::offset_of!(SyntaxHost, buf_chartab),
        mem::offset_of!(SyntaxHost, buf_lines),
        mem::offset_of!(SyntaxHost, buf_smc),
        mem::offset_of!(SyntaxHost, buf_mod_top),
        mem::offset_of!(SyntaxHost, buf_mod_bot),
        mem::offset_of!(SyntaxHost, buf_mod_xlines),
        mem::offset_of!(SyntaxHost, buf_s),
        mem::offset_of!(SyntaxHost, buf_changedtick),
        mem::offset_of!(SyntaxHost, curwin),
        mem::offset_of!(SyntaxHost, curbuf),
        mem::offset_of!(SyntaxHost, curtab),
        mem::offset_of!(SyntaxHost, tab_firstwin),
        mem::offset_of!(SyntaxHost, first_win),
        mem::offset_of!(SyntaxHost, id_attr),
        mem::offset_of!(SyntaxHost, win_cursor),
        mem::offset_of!(SyntaxHost, got_int),
        mem::offset_of!(SyntaxHost, find_comment),
        mem::offset_of!(SyntaxHost, depth),
        mem::offset_of!(SyntaxHost, hash_removed),
        mem::offset_of!(SyntaxHost, last_matchgroup),
        mem::offset_of!(SyntaxHost, msg_col),
        mem::offset_of!(SyntaxHost, columns),
        mem::offset_of!(SyntaxHost, group_name),
        mem::offset_of!(SyntaxHost, group_count),
        mem::offset_of!(SyntaxHost, group_link),
        mem::offset_of!(SyntaxHost, list_header),
        mem::offset_of!(SyntaxHost, redraw),
        mem::offset_of!(SyntaxHost, redraw_buffer),
        mem::offset_of!(SyntaxHost, init_highlight),
        mem::offset_of!(SyntaxHost, group_id),
        mem::offset_of!(SyntaxHost, ex_arg),
        mem::offset_of!(SyntaxHost, ex_skip),
        mem::offset_of!(SyntaxHost, ex_nextcmd),
        mem::offset_of!(SyntaxHost, buf_isk),
        mem::offset_of!(SyntaxHost, syntax_fname),
        mem::offset_of!(SyntaxHost, directory_highlight),
        mem::offset_of!(SyntaxHost, syn_cmdlinep),
        mem::offset_of!(SyntaxHost, emsg_skip),
        mem::offset_of!(SyntaxHost, ex_cmdlinep),
        mem::offset_of!(SyntaxHost, block_size),
        mem::offset_of!(SyntaxHost, win_spell),
        mem::offset_of!(SyntaxHost, block_spc),
        mem::offset_of!(SyntaxHost, block_spf),
        mem::offset_of!(SyntaxHost, block_spl),
        mem::offset_of!(SyntaxHost, block_spo),
        mem::offset_of!(SyntaxHost, subcommand_count),
        mem::offset_of!(SyntaxHost, subcommand_name),
        mem::offset_of!(SyntaxHost, subcommand_call),
        mem::offset_of!(SyntaxHost, expand_what),
        mem::offset_of!(SyntaxHost, include_link),
        mem::offset_of!(SyntaxHost, include_default),
        mem::offset_of!(SyntaxHost, include_none),
        mem::offset_of!(SyntaxHost, xp_context),
        mem::offset_of!(SyntaxHost, xp_pattern),
        mem::offset_of!(SyntaxHost, xp_buf),
        mem::offset_of!(SyntaxHost, xp_buf_len),
        mem::offset_of!(SyntaxHost, expand_syntax),
        mem::offset_of!(SyntaxHost, expand_highlight),
        mem::offset_of!(SyntaxHost, expand_nothing),
        mem::offset_of!(SyntaxHost, cpo),
        mem::offset_of!(SyntaxHost, ex_argt),
        mem::offset_of!(SyntaxHost, separate_nextcmd),
        mem::offset_of!(SyntaxHost, expand_filename),
        mem::offset_of!(SyntaxHost, source),
        mem::offset_of!(SyntaxHost, runtime),
        mem::offset_of!(SyntaxHost, check_group),
        mem::offset_of!(SyntaxHost, keyword_trailing_error),
        mem::offset_of!(SyntaxHost, try_next_column),
        mem::offset_of!(SyntaxHost, runtime_state),
    ];
    if capacity >= values.len() {
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}
// END_SYNTAX_LAYOUT

pub(crate) mod direct {
    use super::reovim_syn_maybe_enable;

    pub(crate) unsafe fn syn_maybe_enable() {
        unsafe { reovim_syn_maybe_enable(crate::host_tables::syntax()) }
    }
}

unsafe extern "C" fn hash_dup_unused(_: *const u8) {}

impl SyntaxHost {
    #[inline]
    unsafe fn hash_host(&self) -> crate::hashtab::HashHost {
        unsafe {
            crate::hashtab::HashHost {
                calloc: (*self.values).calloc,
                free: (*self.values).free,
                duplicate: hash_dup_unused,
                removed: self.hash_removed,
                debug: ptr::null(),
            }
        }
    }
    #[inline]
    unsafe fn line(&self, buf: *mut c_void, lnum: i32) -> *mut u8 {
        unsafe {
            crate::storage::memline::reovim_ml_get_buf(buf, lnum, &raw const reovim_memline_host)
        }
    }
    #[inline]
    unsafe fn line_len(&self, buf: *mut c_void, lnum: i32) -> i32 {
        unsafe {
            crate::storage::memline::reovim_ml_get_length(buf, lnum, &raw const reovim_memline_host)
        }
    }
    #[inline]
    unsafe fn strcmp_ic(&self, ic: bool, a: *const u8, b: *const u8) -> i32 {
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
        unsafe { crate::fold::reovim_fold_method_syntax(win, &raw const reovim_fold_host) }
    }
    #[inline]
    unsafe fn fold_update(&self, win: *mut c_void) {
        unsafe { crate::fold::reovim_fold_update_all(win, &raw const reovim_fold_mutation_host) }
    }
    #[inline]
    unsafe fn poll(&self) {
        unsafe { crate::input::os::reovim_line_breakcheck(&raw const reovim_os_input_host) }
    }
    #[inline]
    unsafe fn clock(&self) -> u64 {
        unsafe { crate::os_time::reovim_os_hrtime() }
    }
    #[inline]
    unsafe fn slow_message(&self) {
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
                *reovim_mbyte_host.arabic != 0 && *reovim_mbyte_host.bidi == 0,
            )
        }
    }
    #[inline]
    unsafe fn head_off(&self, base: *const u8, p: *const u8) -> i32 {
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
        unsafe {
            let host = self.hash_host();
            crate::hashtab::reovim_hash_add_item_full(table, item, key, hash, &host);
        }
    }
    #[inline]
    unsafe fn hash_remove(&self, table: *mut HashTable, item: *mut crate::hashtab::HashItem) {
        unsafe {
            let host = self.hash_host();
            crate::hashtab::reovim_hash_remove_full(table, item, &host);
        }
    }
    #[inline]
    unsafe fn hash_unlock(&self, table: *mut HashTable) {
        unsafe {
            let host = self.hash_host();
            crate::hashtab::reovim_hash_unlock_full(table, &host);
        }
    }
    #[inline]
    unsafe fn hash_clear(&self, table: *mut HashTable) {
        unsafe {
            let host = self.hash_host();
            crate::hashtab::reovim_hash_clear(table, &host);
        }
    }
    #[inline]
    unsafe fn regfree(&self, prog: *mut c_void) {
        unsafe {
            crate::regex::boundaries::reovim_regex_free_program(
                prog.cast(),
                &raw const reovim_regex_boundary_host,
            );
        }
    }
    #[inline]
    unsafe fn clear_option(&self, pp: *mut *mut u8) {
        unsafe { crate::options::reovim_clear_string_option(pp, &raw const reovim_option_host) }
    }
    #[inline]
    unsafe fn strdup_up(&self, s: *const u8) -> *mut u8 {
        unsafe { crate::text::reovim_save_upper(s, 0, false, crate::allocation::host()) }
    }
    #[inline]
    unsafe fn strndup(&self, s: *const u8, len: usize) -> *mut u8 {
        unsafe { crate::allocation::reovim_xstrnsave(s, len, crate::allocation::host()) }
    }
    #[inline]
    unsafe fn foldcase(&self, n: *mut u8, l: i32, b: *mut u8, c: i32) -> *mut u8 {
        unsafe {
            crate::value::expression::text::reovim_str_foldcase(
                &raw const reovim_text_host,
                n,
                l,
                b,
                c,
            )
        }
    }
    #[inline]
    unsafe fn word(&self, p: *mut u8, b: *mut c_void) -> bool {
        unsafe {
            crate::value::expression::text::reovim_vim_iswordp_buf(
                &raw const reovim_text_host,
                p,
                b,
            )
        }
    }
    #[inline]
    unsafe fn message(&self, kind: i32) {
        unsafe {
            if kind == 0 {
                ((*self.values).message)(c"E848: Too many syntax clusters".as_ptr().cast());
            } else {
                let text =
                    self.translate(c"No Syntax items defined for this buffer".as_ptr().cast());
                crate::message::reovim_msg(text, 0, &raw const reovim_message_core_host);
            }
        }
    }
    #[inline]
    unsafe fn puts(&self, s: *const u8) {
        unsafe { crate::message::reovim_msg_puts(s, &raw const reovim_message_core_host) }
    }
    #[inline]
    unsafe fn title(&self, s: *const u8) {
        unsafe { crate::message::reovim_msg_puts_title(s, &raw const reovim_message_core_host) }
    }
    #[inline]
    unsafe fn puts_hl(&self, s: *const u8, hl: i32, hist: bool) {
        unsafe {
            crate::message::reovim_msg_puts_hl(s, hl, hist, &raw const reovim_message_core_host)
        }
    }
    #[inline]
    unsafe fn putchar(&self, c: i32) {
        unsafe { crate::message::reovim_msg_putchar(c, &raw const reovim_message_core_host) }
    }
    #[inline]
    unsafe fn outnum(&self, n: i32) {
        unsafe { crate::message::reovim_msg_outnum(n, &raw const reovim_message_core_host) }
    }
    #[inline]
    unsafe fn advance_col(&self, col: i32) {
        unsafe { crate::message::reovim_msg_advance(col, &raw const reovim_message_core_host) }
    }
    #[inline]
    unsafe fn outtrans(&self, s: *const u8) {
        unsafe {
            crate::message::reovim_msg_outtrans(s, 0, false, &raw const reovim_message_core_host);
        }
    }
    #[inline]
    unsafe fn translate(&self, s: *const u8) -> *const u8 {
        unsafe { ((*self.values).translate_text)(s) }
    }
    #[inline]
    unsafe fn list_kind(&self) {
        unsafe {
            crate::message::reovim_msg_ext_set_kind(
                c"list_cmd".as_ptr().cast(),
                &raw const reovim_message_core_host,
            );
        }
    }
    #[inline]
    unsafe fn error(&self, kind: i32, s: *const u8) {
        unsafe {
            let v = &*self.values;
            match kind {
                0 => (v.string_error)(c"E390: Illegal argument: %s".as_ptr().cast(), s),
                1 => (v.string_error)(c"E391: No such syntax cluster: %s".as_ptr().cast(), s),
                2 => (v.string_error)(c"E392: No such syntax cluster: %s".as_ptr().cast(), s),
                3 => (v.string_error)(c"E28: No such highlight group name: %s".as_ptr().cast(), s),
                4 => (v.string_error)(c"E410: Invalid :syntax subcommand: %s".as_ptr().cast(), s),
                5 => (v.string_error)(c"E475: Invalid argument: %s".as_ptr().cast(), s),
                6 => (v.string_error)(c"E484: Can't open file %s".as_ptr().cast(), s),
                7 => (v.string_error)(c"E401: Pattern delimiter not found: %s".as_ptr().cast(), s),
                8 => (v.string_error)(c"E402: Garbage after pattern: %s".as_ptr().cast(), s),
                9 => (v.message)(c"E395: Contains argument not accepted here".as_ptr().cast()),
                10 => (v.message)(c"E844: Invalid cchar value".as_ptr().cast()),
                11 => (v.string_error)(c"E394: Didn't find region item for %s".as_ptr().cast(), s),
                12 => (v.string_error)(c"E405: Missing equal sign: %s".as_ptr().cast(), s),
                13 => (v.string_error)(c"E406: Empty argument: %s".as_ptr().cast(), s),
                14 => (v.string_error)(c"E407: %s not allowed here".as_ptr().cast(), s),
                15 => (v.string_error)(
                    c"E408: %s must be first in contains list".as_ptr().cast(),
                    s,
                ),
                16 => (v.string_error)(c"E409: Unknown group name: %s".as_ptr().cast(), s),
                17 => (v.string_error)(c"E789: Missing ']': %s".as_ptr().cast(), s),
                18 => (v.string_error)(c"E398: Missing '=': %s".as_ptr().cast(), s),
                19 => (v.string_error)(
                    c"E399: Not enough arguments: syntax region %s"
                        .as_ptr()
                        .cast(),
                    s,
                ),
                20 => (v.string_error)(c"E404: Illegal arguments: %s".as_ptr().cast(), s),
                21 => {
                    crate::message::reovim_msg(s, 0, &raw const reovim_message_core_host);
                }
                _ => {}
            }
        }
    }
    #[inline]
    unsafe fn find_nextcmd(&self, p: *const u8) -> *mut u8 {
        unsafe { crate::command::arguments::reovim_cmd_find_nextcmd(p) }
    }
    #[inline]
    unsafe fn check_nextcmd(&self, p: *mut u8) -> *mut u8 {
        unsafe { crate::command::arguments::reovim_cmd_check_nextcmd(p) }
    }
    #[inline]
    unsafe fn unlet(&self, name: *const u8, len: usize, force: bool) -> i32 {
        unsafe {
            crate::value::expression::evaluator::parser::reovim_do_unlet(
                &raw const reovim_evaluator_host,
                name,
                len,
                force,
            )
        }
    }
    #[inline]
    unsafe fn duplicate(&self, s: *const u8) -> *mut u8 {
        unsafe { crate::allocation::xstrdup(s) }
    }
    #[inline]
    unsafe fn init_chartab(&self, b: *mut c_void, global: bool) -> bool {
        unsafe {
            crate::value::expression::text::reovim_buf_init_chartab(
                &raw const reovim_text_host,
                b,
                global,
            ) != 0
        }
    }
    #[inline]
    unsafe fn keyword_query(&self) {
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
        unsafe {
            crate::command::services::reovim_do_cmdline_cmd(cmd, &raw const reovim_ex_service_host)
        }
    }
    #[inline]
    unsafe fn syntax_event(&self, name: *mut u8, buffer: *mut c_void) {
        unsafe {
            let fname = *buffer
                .cast::<u8>()
                .add(reovim_window_host.buf_fname)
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
        unsafe {
            crate::value::expression::evaluator::vars::reovim_vars_get_var_value(
                name,
                &raw const reovim_var_runtime_host,
            )
        }
    }
    #[inline]
    unsafe fn set_var(&self, name: *const u8, value: *mut u8) {
        unsafe {
            crate::value::expression::evaluator::vars::reovim_vars_internal_string(
                name,
                value,
                &raw const reovim_var_runtime_host,
            );
        }
    }
    #[inline]
    unsafe fn format_source(&self, p: *mut u8, size: usize, name: *const u8) {
        unsafe {
            snprintf(p, size, self.syntax_fname, name);
        }
    }
    #[inline]
    unsafe fn profile_msg(&self, tm: u64) -> *const u8 {
        static mut BUF: [u8; 32] = [0; 32];
        unsafe { crate::profile::reovim_profile_msg(tm, (&raw mut BUF).cast::<u8>(), 32) }
    }
    #[inline]
    unsafe fn profile_divide(&self, tm: u64, count: i32) -> u64 {
        crate::profile::reovim_profile_divide(tm, count)
    }
    #[inline]
    unsafe fn outtrans_len(&self, s: *const u8, n: i32) {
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
    unsafe fn path_absolute(&self, p: *const u8) -> bool {
        unsafe { crate::paths::native_paths().is_absolute(p) }
    }
    #[inline]
    unsafe fn plain_error(&self, error: *const u8) {
        unsafe { ((*self.values).message)(error) }
    }
    #[inline]
    unsafe fn printable(&self, c: i32) -> bool {
        unsafe {
            if c < 0x100 {
                c > 0 && (*reovim_text_host.chartab.add(c as usize) & 0x10) != 0
            } else {
                crate::unicode::reovim_isprint(c, reovim_text_host.chartab)
            }
        }
    }
    #[inline]
    unsafe fn digits32(&self, pp: *mut *mut u8, strict: bool, def: i32) -> i32 {
        unsafe {
            crate::value::expression::text::reovim_getdigits_int32(
                &raw const reovim_text_host,
                pp,
                strict,
                def,
            )
        }
    }
}
