//! Ordered NFA thread execution, including recursive and postponed assertions.
use super::*;
use core::cell::RefCell;

#[inline]
unsafe fn negative(state: *const State) -> bool {
    unsafe {
        matches!(
            (*state).c,
            NFA_START_INVISIBLE_NEG
                | NFA_START_INVISIBLE_NEG_FIRST
                | NFA_START_INVISIBLE_BEFORE_NEG
                | NFA_START_INVISIBLE_BEFORE_NEG_FIRST
        )
    }
}
unsafe fn copy_offsets(to: *mut Subs, from: *mut Subs) {
    unsafe {
        copy_sub_off(&raw mut (*to).normal, &raw mut (*from).normal);
        if (*rex()).zgroups != 0 {
            copy_sub_off(&raw mut (*to).syntax, &raw mut (*from).syntax);
        }
    }
}
unsafe fn composing(mut state: *mut State, current: i32, cluster_len: i32) -> bool {
    unsafe {
        let mut len = if legacy_composing((*state).c) {
            char_bytes(current) as i32
        } else {
            0
        };
        if (*rex()).icombine && len == 0 {
            return (*state).c == current;
        }
        if len == 0 {
            if current != (*state).c {
                return false;
            }
            len += char_bytes(current) as i32;
            state = (*state).out;
        }
        let mut chars = [0i32; 6];
        let mut count = 0;
        while len < cluster_len {
            let c = utf8::reovim_utf_ptr2char((*rex()).input.offset(len as isize));
            chars[count] = c;
            count += 1;
            len += char_bytes(c) as i32;
            if count == chars.len() {
                break;
            }
        }
        while (*state).c != NFA_END_COMPOSING {
            if !chars[..count].contains(&(*state).c) {
                return false;
            }
            state = (*state).out;
        }
        true
    }
}
unsafe fn ri(c: i32, flag: i16) -> bool {
    unsafe { (0..256).contains(&c) && *class_tab().add(c as usize) & flag != 0 }
}
unsafe fn character_class(state: i32, c: i32) -> bool {
    unsafe {
        let digit = (48..=57).contains(&c);
        match state {
            NFA_IDENT => is_ident(c),
            NFA_SIDENT => !digit && is_ident(c),
            NFA_KWORD => word_text((*rex()).input, (*rex()).buf),
            NFA_SKWORD => !digit && word_text((*rex()).input, (*rex()).buf),
            NFA_FNAME => crate::regex_engine::reovim_regex_is_file(c),
            NFA_SFNAME => !digit && crate::regex_engine::reovim_regex_is_file(c),
            NFA_PRINT => is_print(c),
            NFA_SPRINT => !digit && is_print(c),
            NFA_WHITE => matches!(c, 9 | 32),
            NFA_NWHITE => c != 0 && !matches!(c, 9 | 32),
            NFA_DIGIT => ri(c, 1),
            NFA_NDIGIT => c != 0 && !ri(c, 1),
            NFA_HEX => ri(c, 2),
            NFA_NHEX => c != 0 && !ri(c, 2),
            NFA_OCTAL => ri(c, 4),
            NFA_NOCTAL => c != 0 && !ri(c, 4),
            NFA_WORD => ri(c, 8),
            NFA_NWORD => c != 0 && !ri(c, 8),
            NFA_HEAD => ri(c, 16),
            NFA_NHEAD => c != 0 && !ri(c, 16),
            NFA_ALPHA => ri(c, 32),
            NFA_NALPHA => c != 0 && !ri(c, 32),
            NFA_LOWER => ri(c, 64),
            NFA_NLOWER => c != 0 && !ri(c, 64),
            NFA_UPPER => ri(c, 128),
            NFA_NUPPER => c != 0 && !ri(c, 128),
            NFA_LOWER_IC => ri(c, 64) || ((*rex()).ic && ri(c, 128)),
            NFA_NLOWER_IC => c != 0 && !(ri(c, 64) || ((*rex()).ic && ri(c, 128))),
            NFA_UPPER_IC => ri(c, 128) || ((*rex()).ic && ri(c, 64)),
            NFA_NUPPER_IC => c != 0 && !(ri(c, 128) || ((*rex()).ic && ri(c, 64))),
            _ => false,
        }
    }
}
unsafe fn interrupted() -> bool {
    unsafe {
        reg_breakcheck();
        if *got_int() {
            return true;
        }
        if !(*time_limit()).is_null() {
            *time_count() += 1;
            if *time_count() == 20 {
                *time_count() = 0;
                return nfa_did_time_out() != 0;
            }
        }
        false
    }
}

/// Larger buffers (patterns of roughly 690+ states) are freed rather than kept.
const SPARE_MAX_BYTES: usize = 512 * 1024;
const MAX_KEPT_THREAD_BUFS: usize = 6;
const MAX_KEPT_IDS_BUFS: usize = 4;

/// Thread-local scratch pool for NFA execution thread lists and recursive lookaround `ids`
/// snapshots. Uses inline fixed arrays to avoid heap indirection and atomic overhead.
struct NfaExecScratch {
    threads: [(*mut Thread, i32); MAX_KEPT_THREAD_BUFS],
    threads_len: usize,
    ids: [(*mut i32, i32); MAX_KEPT_IDS_BUFS],
    ids_len: usize,
}

impl NfaExecScratch {
    const fn new() -> Self {
        Self {
            threads: [(ptr::null_mut(), 0); MAX_KEPT_THREAD_BUFS],
            threads_len: 0,
            ids: [(ptr::null_mut(), 0); MAX_KEPT_IDS_BUFS],
            ids_len: 0,
        }
    }

    #[inline(always)]
    fn take_threads(&mut self) -> (*mut Thread, i32) {
        if self.threads_len == 0 {
            return (ptr::null_mut(), 0);
        }
        self.threads_len -= 1;
        let out = self.threads[self.threads_len];
        self.threads[self.threads_len] = (ptr::null_mut(), 0);
        out
    }

    #[inline(always)]
    fn keep_threads(&mut self, threads: *mut Thread, len: i32) -> *mut Thread {
        if threads.is_null() {
            return ptr::null_mut();
        }
        if len as usize * size_of::<Thread>() > SPARE_MAX_BYTES
            || self.threads_len >= MAX_KEPT_THREAD_BUFS
        {
            return threads;
        }
        self.threads[self.threads_len] = (threads, len);
        self.threads_len += 1;
        ptr::null_mut()
    }

    #[inline(always)]
    fn take_ids(&mut self) -> (*mut i32, i32) {
        if self.ids_len == 0 {
            return (ptr::null_mut(), 0);
        }
        self.ids_len -= 1;
        let out = self.ids[self.ids_len];
        self.ids[self.ids_len] = (ptr::null_mut(), 0);
        out
    }

    #[inline(always)]
    fn keep_ids(&mut self, ids: *mut i32, len: i32) -> *mut i32 {
        if ids.is_null() {
            return ptr::null_mut();
        }
        if len as usize * size_of::<i32>() > SPARE_MAX_BYTES || self.ids_len >= MAX_KEPT_IDS_BUFS {
            return ids;
        }
        self.ids[self.ids_len] = (ids, len);
        self.ids_len += 1;
        ptr::null_mut()
    }
}

impl Drop for NfaExecScratch {
    fn drop(&mut self) {
        for &(ptr, _) in &self.threads[..self.threads_len] {
            if !ptr.is_null() {
                // SAFETY: all pooled pointers were allocated via `alloc`.
                unsafe { crate::regex_engine::free(ptr.cast()) };
            }
        }
        self.threads_len = 0;
        for &(ptr, _) in &self.ids[..self.ids_len] {
            if !ptr.is_null() {
                // SAFETY: all pooled pointers were allocated via `alloc`.
                unsafe { crate::regex_engine::free(ptr.cast()) };
            }
        }
        self.ids_len = 0;
    }
}

std::thread_local! {
    static NFA_EXEC_SCRATCH: RefCell<NfaExecScratch> = const { RefCell::new(NfaExecScratch::new()) };
}

pub(super) unsafe fn nfa_regmatch(
    prog: *mut NfaProg,
    start: *mut State,
    submatch: *mut Subs,
    m: *mut Subs,
) -> i32 {
    unsafe {
        reg_breakcheck();
        if *got_int() || nfa_did_time_out() != 0 {
            return 0;
        }
        *matched() = 0;
        let len = (*prog).states + 1;
        let mut lists: [StateList; 2] = core::mem::zeroed();
        let mut caps = [0i32; 2];
        let (mut ids, mut ids_len) = NFA_EXEC_SCRATCH.with(|cell| {
            let mut pool = cell.borrow_mut();
            let bytes = len as usize * size_of::<Thread>();
            for (list, cap) in lists.iter_mut().zip(&mut caps) {
                let (threads, capacity) = pool.take_threads();
                // `list.len` stays upstream's `nstate + 1` so growth and 'maxmempattern' (E363)
                // behave identically to C, while a larger spare buffer is reused without realloc.
                if threads.is_null() {
                    list.threads = alloc(bytes).cast();
                    *cap = len;
                } else if capacity >= len {
                    list.threads = threads;
                    *cap = capacity;
                } else {
                    list.threads =
                        crate::regex_engine::reovim_regex_realloc(threads.cast(), bytes).cast();
                    *cap = len;
                }
                list.len = len;
            }
            pool.take_ids()
        });
        lists[0].id = (*rex()).listid + 1;
        let top = (*start).c == NFA_MOPEN;
        let mut flag = 0;
        let mut next_line = false;
        'execute: {
            let r = if top {
                if (*rex()).single.is_null() {
                    (*m).normal.positions.multi[0].start_line = (*rex()).line_number;
                    (*m).normal.positions.multi[0].start_col =
                        (*rex()).input.offset_from((*rex()).line) as i32;
                    (*m).normal.original_col = (*m).normal.positions.multi[0].start_col;
                } else {
                    (*m).normal.positions.single[0].start = (*rex()).input;
                }
                (*m).normal.used = 1;
                addstate(&mut lists[0], (*start).out, m, ptr::null_mut(), 0)
            } else {
                addstate(&mut lists[0], start, m, ptr::null_mut(), 0)
            };
            if r.is_null() {
                *matched() = -1;
                break 'execute;
            }
            loop {
                let this = &raw mut lists[flag];
                flag ^= 1;
                let next = &raw mut lists[flag];
                (*next).n = 0;
                (*next).has_pim = 0;
                (*rex()).listid += 1;
                if (*prog).engine_number == 0 && (*rex()).listid >= 100000 {
                    *matched() = -1;
                    break 'execute;
                }
                (*this).id = (*rex()).listid;
                (*next).id = (*rex()).listid + 1;
                if (*this).n == 0 {
                    break;
                }
                let (char_len, current) = utf8::decode_with_length((*rex()).input);
                let mut clen = if current == 0 {
                    0
                } else if *(*rex()).input.add(char_len) < 128 {
                    // No non-ASCII suffix means the decoded character ends this cluster.
                    char_len as i32
                } else {
                    reovim_base::grapheme::decoded_cluster::<false>(
                        (*rex()).input,
                        usize::MAX,
                        (char_len, current),
                        crate::regex_engine::utf8proc_grapheme_break_stateful,
                        arabic_enabled(),
                    ) as i32
                };
                if current == 0 {
                    clen = 0;
                    next_line = false;
                }
                let mut idx = 0;
                let mut finished = false;
                while idx < (*this).n {
                    if interrupted() {
                        break;
                    }
                    let thread = (*this).threads.add(idx as usize);
                    let state = (*thread).state;
                    let c = (*state).c;
                    let mut add = ptr::null_mut();
                    let mut here = false;
                    let mut count = 0;
                    let mut off = 0;
                    match c {
                        NFA_MATCH => {
                            if !(*rex()).icombine
                                && (*rex()).input != (*rex()).line
                                && legacy_composing(current)
                            {
                                idx += 1;
                                continue;
                            }
                            *matched() = 1;
                            copy_sub(
                                &raw mut (*submatch).normal,
                                &raw mut (*thread).subs.normal,
                            );
                            if (*rex()).zgroups != 0 {
                                copy_sub(
                                    &raw mut (*submatch).syntax,
                                    &raw mut (*thread).subs.syntax,
                                );
                            }
                            if (*next).n == 0 {
                                clen = 0;
                            }
                            finished = true;
                            break;
                        }
                        NFA_END_INVISIBLE | NFA_END_INVISIBLE_NEG | NFA_END_PATTERN => {
                            let end = *end_position();
                            if !end.is_null()
                                && if (*rex()).single.is_null() {
                                    (*rex()).line_number != (*end).location.pos.line
                                        || (*rex()).input.offset_from((*rex()).line) as i32
                                            != (*end).location.pos.col
                                } else {
                                    (*rex()).input != (*end).location.ptr
                                }
                            {
                                idx += 1;
                                continue;
                            }
                            if c != NFA_END_INVISIBLE_NEG {
                                copy_sub(&raw mut (*m).normal, &raw mut (*thread).subs.normal);
                                if (*rex()).zgroups != 0 {
                                    copy_sub(
                                        &raw mut (*m).syntax,
                                        &raw mut (*thread).subs.syntax,
                                    );
                                }
                            }
                            *matched() = 1;
                            if (*next).n == 0 {
                                clen = 0;
                            }
                            finished = true;
                            break;
                        }
                        NFA_START_INVISIBLE..=NFA_START_INVISIBLE_BEFORE_NEG_FIRST => {
                            if (*thread).pim.result != 0
                                || matches!(
                                    c,
                                    NFA_START_INVISIBLE_FIRST
                                        | NFA_START_INVISIBLE_NEG_FIRST
                                        | NFA_START_INVISIBLE_BEFORE_FIRST
                                        | NFA_START_INVISIBLE_BEFORE_NEG_FIRST
                                )
                            {
                                let used = (*m).normal.used;
                                copy_offsets(m, &raw mut (*thread).subs);
                                let result = recursive_regmatch(
                                    state,
                                    ptr::null_mut(),
                                    prog,
                                    submatch,
                                    m,
                                    &mut ids,
                                    &mut ids_len,
                                );
                                if result == -1 {
                                    *matched() = -1;
                                    break 'execute;
                                }
                                if result != i32::from(negative(state)) {
                                    copy_offsets(&raw mut (*thread).subs, m);
                                    copy_ze_off(
                                        &raw mut (*thread).subs.normal,
                                        &raw mut (*m).normal,
                                    );
                                    here = true;
                                    add = (*(*state).out1).out;
                                }
                                (*m).normal.used = used;
                            } else {
                                let mut pim: Pim = core::mem::zeroed();
                                pim.state = state;
                                pim.result = 1;
                                pim.end = if (*rex()).single.is_null() {
                                    Location {
                                        pos: Pos {
                                            line: (*rex()).line_number,
                                            col: (*rex()).input.offset_from((*rex()).line)
                                                as i32,
                                        },
                                    }
                                } else {
                                    Location {
                                        ptr: (*rex()).input,
                                    }
                                };
                                if addstate_here(
                                    this,
                                    (*(*state).out1).out,
                                    &raw mut (*thread).subs,
                                    &mut pim,
                                    &mut idx,
                                )
                                .is_null()
                                {
                                    *matched() = -1;
                                    break 'execute;
                                }
                            }
                        }
                        NFA_START_PATTERN => {
                            let skip = (*(*state).out1).out;
                            if state_in_list(next, skip, &raw mut (*thread).subs)
                                || state_in_list(next, (*skip).out, &raw mut (*thread).subs)
                                || state_in_list(this, (*skip).out, &raw mut (*thread).subs)
                            {
                                idx += 1;
                                continue;
                            }
                            copy_offsets(m, &raw mut (*thread).subs);
                            let result = recursive_regmatch(
                                state,
                                ptr::null_mut(),
                                prog,
                                submatch,
                                m,
                                &mut ids,
                                &mut ids_len,
                            );
                            if result == -1 {
                                *matched() = -1;
                                break 'execute;
                            }
                            if result != 0 {
                                copy_offsets(&raw mut (*thread).subs, m);
                                let n = if (*rex()).single.is_null() {
                                    (*m).normal.positions.multi[0].end_col
                                        - (*rex()).input.offset_from((*rex()).line) as i32
                                } else {
                                    (*m).normal.positions.single[0]
                                        .end
                                        .offset_from((*rex()).input)
                                        as i32
                                };
                                if n == 0 {
                                    here = true;
                                    add = (*skip).out;
                                } else if n <= clen {
                                    add = (*skip).out;
                                    off = clen;
                                } else {
                                    add = skip;
                                    off = n;
                                    count = n - clen;
                                }
                            }
                        }
                        NFA_BOL => {
                            if (*rex()).input == (*rex()).line {
                                here = true;
                                add = (*state).out;
                            }
                        }
                        NFA_EOL => {
                            if current == 0 {
                                here = true;
                                add = (*state).out;
                            }
                        }
                        NFA_BOW => {
                            if current != 0 {
                                let class = crate::regex_engine::reovim_regex_class(
                                    (*rex()).input,
                                    (*rex()).buf,
                                );
                                if class > 1 && reg_prev_class() != class {
                                    here = true;
                                    add = (*state).out;
                                }
                            }
                        }
                        NFA_EOW => {
                            if (*rex()).input != (*rex()).line {
                                let class = crate::regex_engine::reovim_regex_class(
                                    (*rex()).input,
                                    (*rex()).buf,
                                );
                                let prev = reg_prev_class();
                                if class != prev && prev > 1 {
                                    here = true;
                                    add = (*state).out;
                                }
                            }
                        }
                        NFA_BOF => {
                            if (*rex()).line_number == 0
                                && (*rex()).input == (*rex()).line
                                && (!(*rex()).single.is_null() || (*rex()).first == 1)
                            {
                                here = true;
                                add = (*state).out;
                            }
                        }
                        NFA_EOF => {
                            if (*rex()).line_number == (*rex()).maxline && current == 0 {
                                here = true;
                                add = (*state).out;
                            }
                        }
                        NFA_COMPOSING => {
                            if composing((*state).out, current, clen) {
                                add = (*(*state).out1).out;
                                off = clen;
                            }
                        }
                        NFA_NEWL => {
                            if current == 0
                                && !(*rex()).linebreak
                                && (*rex()).single.is_null()
                                && (*rex()).line_number <= (*rex()).maxline
                            {
                                next_line = true;
                                add = (*state).out;
                                off = -1;
                            } else if current == 10 && (*rex()).linebreak {
                                add = (*state).out;
                                off = 1;
                            }
                        }
                        NFA_START_COLL | NFA_START_NEG_COLL => {
                            if current == 0 {
                                idx += 1;
                                continue;
                            }
                            let mut item = (*state).out;
                            let positive = c == NFA_START_COLL;
                            let matched;
                            loop {
                                if (*item).c == NFA_COMPOSING {
                                    matched = composing((*(*state).out).out, current, clen);
                                    break;
                                }
                                if (*item).c == NFA_END_COLL {
                                    matched = !positive;
                                    break;
                                }
                                let found = if (*item).c == NFA_RANGE_MIN {
                                    let low = (*item).val;
                                    item = (*item).out;
                                    let high = (*item).val;
                                    if (low..=high).contains(&current) {
                                        true
                                    } else if (*rex()).ic {
                                        range_contains_folded(low, high, current)
                                    } else {
                                        false
                                    }
                                } else if (*item).c < 0 {
                                    check_char_class((*item).c, current) != 0
                                } else {
                                    current == (*item).c
                                        || ((*rex()).ic
                                            && literal_fold(current)
                                                == literal_fold((*item).c))
                                };
                                if found {
                                    matched = positive;
                                    break;
                                }
                                item = (*item).out;
                            }
                            if matched {
                                add = (*(*state).out1).out;
                                off = clen;
                            }
                        }
                        NFA_ANY => {
                            if current > 0 {
                                add = (*state).out;
                                off = clen;
                            }
                        }
                        NFA_ANY_COMPOSING => {
                            if legacy_composing(current) {
                                off = clen;
                            } else {
                                here = true;
                            }
                            add = (*state).out;
                        }
                        NFA_IDENT..=NFA_NUPPER_IC => {
                            if character_class(c, current) {
                                add = (*state).out;
                                off = clen;
                            }
                        }
                        NFA_BACKREF1..=NFA_ZREF9 => {
                            let mut n = 0;
                            let result = if c <= NFA_BACKREF9 {
                                match_backref(
                                    &raw mut (*thread).subs.normal,
                                    c - NFA_BACKREF1 + 1,
                                    &mut n,
                                )
                            } else {
                                match_zref(c - NFA_ZREF1 + 1, &mut n)
                            };
                            if result != 0 {
                                if n == 0 {
                                    here = true;
                                    add = (*(*state).out).out;
                                } else if n <= clen {
                                    add = (*(*state).out).out;
                                    off = clen;
                                } else {
                                    add = (*state).out;
                                    off = n;
                                    count = n - clen;
                                }
                            }
                        }
                        NFA_SKIP => {
                            if (*thread).count - clen <= 0 {
                                add = (*state).out;
                                off = clen;
                            } else {
                                add = state;
                                count = (*thread).count - clen;
                            }
                        }
                        NFA_LNUM..=NFA_LNUM_LT => {
                            if (*rex()).single.is_null()
                                && nfa_re_num_cmp(
                                    (*state).val as u64,
                                    c - NFA_LNUM,
                                    ((*rex()).line_number as u64)
                                        .wrapping_add((*rex()).first as u64),
                                )
                            {
                                here = true;
                                add = (*state).out;
                            }
                        }
                        NFA_COL..=NFA_COL_LT => {
                            if nfa_re_num_cmp(
                                (*state).val as u64,
                                c - NFA_COL,
                                (*rex()).input.offset_from((*rex()).line) as u64 + 1,
                            ) {
                                here = true;
                                add = (*state).out;
                            }
                        }
                        NFA_VCOL..=NFA_VCOL_LT => {
                            let op = c - NFA_VCOL;
                            let col = (*rex()).input.offset_from((*rex()).line) as i32;
                            if op != 1 && col > (*state).val.wrapping_mul(21) {
                                idx += 1;
                                continue;
                            }
                            let win = if (*rex()).win.is_null() {
                                *current_win()
                            } else {
                                (*rex()).win
                            };
                            let buffer = *win
                                .cast::<u8>()
                                .add(window_buffer())
                                .cast::<*mut c_void>();
                            let mut found = false;
                            if op == 1 && col - 1 > (*state).val && col > 100 {
                                let ts =
                                    (*buffer.cast::<u8>().add(buffer_tabstop()).cast::<i64>())
                                        .max(4);
                                found = col as i64 > (*state).val as i64 * ts;
                            }
                            if !found {
                                let mut line = if (*rex()).single.is_null() {
                                    (*rex()).first + (*rex()).line_number
                                } else {
                                    1
                                };
                                if (*rex()).single.is_null()
                                    && (line <= 0
                                        || line
                                            > *buffer
                                                .cast::<u8>()
                                                .add(buffer_line_count())
                                                .cast::<i32>())
                                {
                                    line = 1;
                                }
                                let vcol = crate::regex_engine::reovim_regex_virtual_width(
                                    win,
                                    line,
                                    (*rex()).line,
                                    col,
                                );
                                found = nfa_re_num_cmp((*state).val as u64, op, vcol as u64 + 1);
                            }
                            if found {
                                here = true;
                                add = (*state).out;
                            }
                        }
                        NFA_MARK..=NFA_MARK_LT => {
                            let col = if (*rex()).single.is_null() {
                                (*rex()).input.offset_from((*rex()).line)
                            } else {
                                0
                            };
                            let mut pos = Pos { line: 0, col: 0 };
                            let exists = mark_position((*rex()).buf, (*state).val, &mut pos);
                            if (*rex()).single.is_null() {
                                (*rex()).line = line((*rex()).line_number);
                                (*rex()).input = (*rex()).line.offset(col);
                            }
                            if exists && pos.line > 0 {
                                let line = (*rex()).line_number + (*rex()).first;
                                let col = if pos.line == line && pos.col == i32::MAX {
                                    line_len(pos.line - (*rex()).first)
                                } else {
                                    pos.col
                                };
                                let expected = if pos.line == line {
                                    let current =
                                        (*rex()).input.offset_from((*rex()).line) as i32;
                                    if col == current {
                                        NFA_MARK
                                    } else if col < current {
                                        NFA_MARK_GT
                                    } else {
                                        NFA_MARK_LT
                                    }
                                } else if pos.line < line {
                                    NFA_MARK_GT
                                } else {
                                    NFA_MARK_LT
                                };
                                if c == expected {
                                    here = true;
                                    add = (*state).out;
                                }
                            }
                        }
                        NFA_CURSOR => {
                            if !(*rex()).win.is_null() {
                                let cursor = (*rex())
                                    .win
                                    .cast::<u8>()
                                    .add(window_cursor())
                                    .cast::<Pos>();
                                if (*rex()).line_number + (*rex()).first == (*cursor).line
                                    && (*rex()).input.offset_from((*rex()).line) as i32
                                        == (*cursor).col
                                {
                                    here = true;
                                    add = (*state).out;
                                }
                            }
                        }
                        NFA_VISUAL => {
                            if reg_match_visual() {
                                here = true;
                                add = (*state).out;
                            }
                        }
                        NFA_MOPEN1..=NFA_MOPEN9
                        | NFA_ZOPEN..=NFA_ZOPEN9
                        | NFA_NOPEN
                        | NFA_ZSTART => {}
                        _ => {
                            let found = c == current
                                || ((*rex()).ic
                                    && literal_fold(c) == literal_fold(current));
                            if found {
                                if !(*rex()).icombine {
                                    clen = if *(*rex()).input == 0 {
                                        0
                                    } else {
                                        char_len as i32
                                    };
                                }
                                add = (*state).out;
                                off = clen;
                            }
                        }
                    }
                    if !add.is_null() {
                        let mut pim = if (*thread).pim.result == 0 {
                            ptr::null_mut()
                        } else {
                            &raw mut (*thread).pim
                        };
                        if !pim.is_null() && (clen == 0 || match_follows(add, 0)) {
                            let result = if (*pim).result == 1 {
                                let result = recursive_regmatch(
                                    (*pim).state,
                                    pim,
                                    prog,
                                    submatch,
                                    m,
                                    &mut ids,
                                    &mut ids_len,
                                );
                                (*pim).result = if result != 0 { 2 } else { 3 };
                                if result != i32::from(negative((*pim).state)) {
                                    copy_offsets(&raw mut (*pim).subs, m);
                                }
                                result
                            } else {
                                i32::from((*pim).result == 2)
                            };
                            if result != i32::from(negative((*pim).state)) {
                                copy_offsets(&raw mut (*thread).subs, &raw mut (*pim).subs);
                            } else {
                                idx += 1;
                                continue;
                            }
                            pim = ptr::null_mut();
                        }
                        let mut saved_pim: Pim;
                        if pim == &raw mut (*thread).pim {
                            saved_pim = core::mem::zeroed();
                            copy_pim(&mut saved_pim, pim);
                            pim = &mut saved_pim;
                        }
                        let r = if here {
                            addstate_here(this, add, &raw mut (*thread).subs, pim, &mut idx)
                        } else {
                            let r = addstate(next, add, &raw mut (*thread).subs, pim, off);
                            if count > 0 {
                                (*(*next).threads.add((*next).n as usize - 1)).count = count;
                            }
                            r
                        };
                        if r.is_null() {
                            *matched() = -1;
                            break 'execute;
                        }
                    }
                    idx += 1;
                }
                if !finished {
                    let col = (*rex()).input.offset_from((*rex()).line) as i32;
                    let end = *end_position();
                    let before_end = !end.is_null()
                        && if (*rex()).single.is_null() {
                            (*rex()).line_number < (*end).location.pos.line
                                || ((*rex()).line_number == (*end).location.pos.line
                                    && col < (*end).location.pos.col)
                        } else {
                            (*rex()).input < (*end).location.ptr
                        };
                    if *matched() == 0
                        && ((top
                            && (*rex()).line_number == 0
                            && clen != 0
                            && ((*rex()).maxcol == 0 || col < (*rex()).maxcol))
                            || before_end)
                    {
                        if top {
                            let mut add = true;
                            if (*prog).first != 0 && clen != 0 {
                                if (*next).n == 0 {
                                    let mut col = col + clen;
                                    if skip_to_start((*prog).first, &mut col) == 0 {
                                        break;
                                    }
                                    (*rex()).input =
                                        (*rex()).line.offset((col - clen) as isize);
                                } else {
                                    let c = utf8::reovim_utf_ptr2char(
                                        (*rex()).input.offset(clen as isize),
                                    );
                                    if c != (*prog).first
                                        && (!(*rex()).ic
                                            || literal_fold(c) != literal_fold((*prog).first))
                                    {
                                        add = false;
                                    }
                                }
                            }
                            if add {
                                if (*rex()).single.is_null() {
                                    (*m).normal.positions.multi[0].start_col =
                                        (*rex()).input.offset_from((*rex()).line) as i32 + clen;
                                    (*m).normal.original_col =
                                        (*m).normal.positions.multi[0].start_col;
                                } else {
                                    (*m).normal.positions.single[0].start =
                                        (*rex()).input.offset(clen as isize);
                                }
                                if addstate(next, (*start).out, m, ptr::null_mut(), clen)
                                    .is_null()
                                {
                                    *matched() = -1;
                                    break 'execute;
                                }
                            }
                        } else if addstate(next, start, m, ptr::null_mut(), clen).is_null() {
                            *matched() = -1;
                            break 'execute;
                        }
                    }
                }
                if clen != 0 {
                    (*rex()).input = (*rex()).input.offset(clen as isize);
                } else if next_line
                    || (!(*end_position()).is_null()
                        && (*rex()).single.is_null()
                        && (*rex()).line_number < (**end_position()).location.pos.line)
                {
                    reg_nextline();
                } else {
                    break;
                }
                if interrupted() {
                    break;
                }
            }
        }
        NFA_EXEC_SCRATCH.with(|cell| {
            let mut pool = cell.borrow_mut();
            for (list, cap) in lists.iter().zip(caps) {
                // If `list.len != len`, `addstate` reallocated `list.threads` to `list.len`.
                let actual_cap = if list.len != len { list.len } else { cap };
                let to_free = pool.keep_threads(list.threads, actual_cap);
                if !to_free.is_null() {
                    free(to_free.cast());
                }
            }
            let ids_to_free = pool.keep_ids(ids, ids_len);
            if !ids_to_free.is_null() {
                free(ids_to_free.cast());
            }
        });
        *matched()
    }
}
/// # Safety
/// The borrowed executor state and graph satisfy the original NFA contracts.
#[allow(dead_code)]
pub unsafe extern "C" fn reovim_nfa_regmatch(
    prog: *mut NfaProg,
    start: *mut State,
    submatch: *mut Subs,
    m: *mut Subs,
) -> i32 {
    unsafe { nfa_regmatch(prog, start, submatch, m) }
}

#[cfg(test)]
mod spare_list_tests {
    use super::*;

    #[test]
    fn take_keep_reuses_and_hands_back_buffers() {
        let mut pool = NfaExecScratch::new();
        let mut storage = [0u64; 4];
        let outer = storage.as_mut_ptr().cast::<Thread>();
        let nested = storage[2..].as_mut_ptr().cast::<Thread>();
        assert!(pool.take_threads().0.is_null());
        // Both nested and outer buffers are kept in the TLS stack without freeing.
        assert!(pool.keep_threads(nested, 10).is_null());
        assert!(pool.keep_threads(outer, 20).is_null());
        assert_eq!(pool.take_threads(), (outer, 20));
        assert_eq!(pool.take_threads(), (nested, 10));
        assert!(
            pool.take_threads().0.is_null(),
            "a taken buffer is not handed out twice"
        );
        // Buffers above the cap are returned to be freed, not kept.
        let too_many = (SPARE_MAX_BYTES / size_of::<Thread>() + 1) as i32;
        assert_eq!(pool.keep_threads(outer, too_many), outer);
        assert!(pool.take_threads().0.is_null());

        // `ids` pool reuses and evicts oversized buffers identically.
        let mut id_storage = [0i32; 4];
        let id_ptr = id_storage.as_mut_ptr();
        assert!(pool.take_ids().0.is_null());
        assert!(pool.keep_ids(id_ptr, 4).is_null());
        assert_eq!(pool.take_ids(), (id_ptr, 4));
        let too_many_ids = (SPARE_MAX_BYTES / size_of::<i32>() + 1) as i32;
        assert_eq!(pool.keep_ids(id_ptr, too_many_ids), id_ptr);
        assert!(pool.take_ids().0.is_null());
    }
}
