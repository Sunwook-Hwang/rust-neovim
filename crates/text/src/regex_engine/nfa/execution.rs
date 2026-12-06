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
unsafe fn copy_offsets(h: &RegexHost, to: *mut Subs, from: *mut Subs) {
    unsafe {
        copy_sub_off(h, &raw mut (*to).normal, &raw mut (*from).normal);
        if (*h.rex()).zgroups != 0 {
            copy_sub_off(h, &raw mut (*to).syntax, &raw mut (*from).syntax);
        }
    }
}
unsafe fn composing(h: &RegexHost, mut state: *mut State, current: i32, cluster_len: i32) -> bool {
    unsafe {
        let mut len = if legacy_composing(h, (*state).c) {
            char_bytes(current) as i32
        } else {
            0
        };
        if (*h.rex()).icombine && len == 0 {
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
            let c = utf8::reovim_utf_ptr2char((*h.rex()).input.offset(len as isize));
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
unsafe fn ri(h: &RegexHost, c: i32, flag: i16) -> bool {
    unsafe { (0..256).contains(&c) && *h.class_tab().add(c as usize) & flag != 0 }
}
unsafe fn character_class(h: &RegexHost, state: i32, c: i32) -> bool {
    unsafe {
        let digit = (48..=57).contains(&c);
        match state {
            NFA_IDENT => h.is_ident(c),
            NFA_SIDENT => !digit && h.is_ident(c),
            NFA_KWORD => h.word_text((*h.rex()).input, (*h.rex()).buf),
            NFA_SKWORD => !digit && h.word_text((*h.rex()).input, (*h.rex()).buf),
            NFA_FNAME => crate::regex_engine::reovim_regex_is_file(c),
            NFA_SFNAME => !digit && crate::regex_engine::reovim_regex_is_file(c),
            NFA_PRINT => h.is_print(c),
            NFA_SPRINT => !digit && h.is_print(c),
            NFA_WHITE => matches!(c, 9 | 32),
            NFA_NWHITE => c != 0 && !matches!(c, 9 | 32),
            NFA_DIGIT => ri(h, c, 1),
            NFA_NDIGIT => c != 0 && !ri(h, c, 1),
            NFA_HEX => ri(h, c, 2),
            NFA_NHEX => c != 0 && !ri(h, c, 2),
            NFA_OCTAL => ri(h, c, 4),
            NFA_NOCTAL => c != 0 && !ri(h, c, 4),
            NFA_WORD => ri(h, c, 8),
            NFA_NWORD => c != 0 && !ri(h, c, 8),
            NFA_HEAD => ri(h, c, 16),
            NFA_NHEAD => c != 0 && !ri(h, c, 16),
            NFA_ALPHA => ri(h, c, 32),
            NFA_NALPHA => c != 0 && !ri(h, c, 32),
            NFA_LOWER => ri(h, c, 64),
            NFA_NLOWER => c != 0 && !ri(h, c, 64),
            NFA_UPPER => ri(h, c, 128),
            NFA_NUPPER => c != 0 && !ri(h, c, 128),
            NFA_LOWER_IC => ri(h, c, 64) || ((*h.rex()).ic && ri(h, c, 128)),
            NFA_NLOWER_IC => c != 0 && !(ri(h, c, 64) || ((*h.rex()).ic && ri(h, c, 128))),
            NFA_UPPER_IC => ri(h, c, 128) || ((*h.rex()).ic && ri(h, c, 64)),
            NFA_NUPPER_IC => c != 0 && !(ri(h, c, 128) || ((*h.rex()).ic && ri(h, c, 64))),
            _ => false,
        }
    }
}
unsafe fn interrupted(h: &RegexHost) -> bool {
    unsafe {
        reg_breakcheck(h);
        if *h.got_int() {
            return true;
        }
        if !(*h.time_limit()).is_null() {
            *h.time_count() += 1;
            if *h.time_count() == 20 {
                *h.time_count() = 0;
                return nfa_did_time_out(h) != 0;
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
                // SAFETY: all pooled pointers were allocated via `reovim_regex_host.alloc`.
                unsafe { crate::regex_engine::reovim_regex_host.free(ptr.cast()) };
            }
        }
        self.threads_len = 0;
        for &(ptr, _) in &self.ids[..self.ids_len] {
            if !ptr.is_null() {
                // SAFETY: all pooled pointers were allocated via `reovim_regex_host.alloc`.
                unsafe { crate::regex_engine::reovim_regex_host.free(ptr.cast()) };
            }
        }
        self.ids_len = 0;
    }
}

std::thread_local! {
    static NFA_EXEC_SCRATCH: RefCell<NfaExecScratch> = const { RefCell::new(NfaExecScratch::new()) };
}

pub(super) unsafe fn nfa_regmatch(
    h: &RegexHost,
    prog: *mut NfaProg,
    start: *mut State,
    submatch: *mut Subs,
    m: *mut Subs,
) -> i32 {
    unsafe {
        reg_breakcheck(h);
        if *h.got_int() || nfa_did_time_out(h) != 0 {
            return 0;
        }
        *h.matched() = 0;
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
                    list.threads = h.alloc(bytes).cast();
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
        lists[0].id = (*h.rex()).listid + 1;
        let top = (*start).c == NFA_MOPEN;
        let mut flag = 0;
        let mut next_line = false;
        'execute: {
            let r = if top {
                if (*h.rex()).single.is_null() {
                    (*m).normal.positions.multi[0].start_line = (*h.rex()).line_number;
                    (*m).normal.positions.multi[0].start_col =
                        (*h.rex()).input.offset_from((*h.rex()).line) as i32;
                    (*m).normal.original_col = (*m).normal.positions.multi[0].start_col;
                } else {
                    (*m).normal.positions.single[0].start = (*h.rex()).input;
                }
                (*m).normal.used = 1;
                addstate(h, &mut lists[0], (*start).out, m, ptr::null_mut(), 0)
            } else {
                addstate(h, &mut lists[0], start, m, ptr::null_mut(), 0)
            };
            if r.is_null() {
                *h.matched() = -1;
                break 'execute;
            }
            loop {
                let this = &raw mut lists[flag];
                flag ^= 1;
                let next = &raw mut lists[flag];
                (*next).n = 0;
                (*next).has_pim = 0;
                (*h.rex()).listid += 1;
                if (*prog).engine_number == 0 && (*h.rex()).listid >= 100000 {
                    *h.matched() = -1;
                    break 'execute;
                }
                (*this).id = (*h.rex()).listid;
                (*next).id = (*h.rex()).listid + 1;
                if (*this).n == 0 {
                    break;
                }
                let (char_len, current) = utf8::decode_with_length((*h.rex()).input);
                let mut clen = if current == 0 {
                    0
                } else if *(*h.rex()).input.add(char_len) < 128 {
                    // No non-ASCII suffix means the decoded character ends this cluster.
                    char_len as i32
                } else {
                    reovim_base::grapheme::decoded_cluster::<false>(
                        (*h.rex()).input,
                        usize::MAX,
                        (char_len, current),
                        crate::regex_engine::utf8proc_grapheme_break_stateful,
                        arabic_enabled(h),
                    ) as i32
                };
                if current == 0 {
                    clen = 0;
                    next_line = false;
                }
                let mut idx = 0;
                let mut finished = false;
                while idx < (*this).n {
                    if interrupted(h) {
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
                            if !(*h.rex()).icombine
                                && (*h.rex()).input != (*h.rex()).line
                                && legacy_composing(h, current)
                            {
                                idx += 1;
                                continue;
                            }
                            *h.matched() = 1;
                            copy_sub(
                                h,
                                &raw mut (*submatch).normal,
                                &raw mut (*thread).subs.normal,
                            );
                            if (*h.rex()).zgroups != 0 {
                                copy_sub(
                                    h,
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
                            let end = *h.end_position();
                            if !end.is_null()
                                && if (*h.rex()).single.is_null() {
                                    (*h.rex()).line_number != (*end).location.pos.line
                                        || (*h.rex()).input.offset_from((*h.rex()).line) as i32
                                            != (*end).location.pos.col
                                } else {
                                    (*h.rex()).input != (*end).location.ptr
                                }
                            {
                                idx += 1;
                                continue;
                            }
                            if c != NFA_END_INVISIBLE_NEG {
                                copy_sub(h, &raw mut (*m).normal, &raw mut (*thread).subs.normal);
                                if (*h.rex()).zgroups != 0 {
                                    copy_sub(
                                        h,
                                        &raw mut (*m).syntax,
                                        &raw mut (*thread).subs.syntax,
                                    );
                                }
                            }
                            *h.matched() = 1;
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
                                copy_offsets(h, m, &raw mut (*thread).subs);
                                let result = recursive_regmatch(
                                    h,
                                    state,
                                    ptr::null_mut(),
                                    prog,
                                    submatch,
                                    m,
                                    &mut ids,
                                    &mut ids_len,
                                );
                                if result == -1 {
                                    *h.matched() = -1;
                                    break 'execute;
                                }
                                if result != i32::from(negative(state)) {
                                    copy_offsets(h, &raw mut (*thread).subs, m);
                                    copy_ze_off(
                                        h,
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
                                pim.end = if (*h.rex()).single.is_null() {
                                    Location {
                                        pos: Pos {
                                            line: (*h.rex()).line_number,
                                            col: (*h.rex()).input.offset_from((*h.rex()).line)
                                                as i32,
                                        },
                                    }
                                } else {
                                    Location {
                                        ptr: (*h.rex()).input,
                                    }
                                };
                                if addstate_here(
                                    h,
                                    this,
                                    (*(*state).out1).out,
                                    &raw mut (*thread).subs,
                                    &mut pim,
                                    &mut idx,
                                )
                                .is_null()
                                {
                                    *h.matched() = -1;
                                    break 'execute;
                                }
                            }
                        }
                        NFA_START_PATTERN => {
                            let skip = (*(*state).out1).out;
                            if state_in_list(h, next, skip, &raw mut (*thread).subs)
                                || state_in_list(h, next, (*skip).out, &raw mut (*thread).subs)
                                || state_in_list(h, this, (*skip).out, &raw mut (*thread).subs)
                            {
                                idx += 1;
                                continue;
                            }
                            copy_offsets(h, m, &raw mut (*thread).subs);
                            let result = recursive_regmatch(
                                h,
                                state,
                                ptr::null_mut(),
                                prog,
                                submatch,
                                m,
                                &mut ids,
                                &mut ids_len,
                            );
                            if result == -1 {
                                *h.matched() = -1;
                                break 'execute;
                            }
                            if result != 0 {
                                copy_offsets(h, &raw mut (*thread).subs, m);
                                let n = if (*h.rex()).single.is_null() {
                                    (*m).normal.positions.multi[0].end_col
                                        - (*h.rex()).input.offset_from((*h.rex()).line) as i32
                                } else {
                                    (*m).normal.positions.single[0]
                                        .end
                                        .offset_from((*h.rex()).input)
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
                            if (*h.rex()).input == (*h.rex()).line {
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
                                    (*h.rex()).input,
                                    (*h.rex()).buf,
                                );
                                if class > 1 && reg_prev_class(h) != class {
                                    here = true;
                                    add = (*state).out;
                                }
                            }
                        }
                        NFA_EOW => {
                            if (*h.rex()).input != (*h.rex()).line {
                                let class = crate::regex_engine::reovim_regex_class(
                                    (*h.rex()).input,
                                    (*h.rex()).buf,
                                );
                                let prev = reg_prev_class(h);
                                if class != prev && prev > 1 {
                                    here = true;
                                    add = (*state).out;
                                }
                            }
                        }
                        NFA_BOF => {
                            if (*h.rex()).line_number == 0
                                && (*h.rex()).input == (*h.rex()).line
                                && (!(*h.rex()).single.is_null() || (*h.rex()).first == 1)
                            {
                                here = true;
                                add = (*state).out;
                            }
                        }
                        NFA_EOF => {
                            if (*h.rex()).line_number == (*h.rex()).maxline && current == 0 {
                                here = true;
                                add = (*state).out;
                            }
                        }
                        NFA_COMPOSING => {
                            if composing(h, (*state).out, current, clen) {
                                add = (*(*state).out1).out;
                                off = clen;
                            }
                        }
                        NFA_NEWL => {
                            if current == 0
                                && !(*h.rex()).linebreak
                                && (*h.rex()).single.is_null()
                                && (*h.rex()).line_number <= (*h.rex()).maxline
                            {
                                next_line = true;
                                add = (*state).out;
                                off = -1;
                            } else if current == 10 && (*h.rex()).linebreak {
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
                                    matched = composing(h, (*(*state).out).out, current, clen);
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
                                    } else if (*h.rex()).ic {
                                        range_contains_folded(h, low, high, current)
                                    } else {
                                        false
                                    }
                                } else if (*item).c < 0 {
                                    check_char_class(h, (*item).c, current) != 0
                                } else {
                                    current == (*item).c
                                        || ((*h.rex()).ic
                                            && literal_fold(h, current)
                                                == literal_fold(h, (*item).c))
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
                            if legacy_composing(h, current) {
                                off = clen;
                            } else {
                                here = true;
                            }
                            add = (*state).out;
                        }
                        NFA_IDENT..=NFA_NUPPER_IC => {
                            if character_class(h, c, current) {
                                add = (*state).out;
                                off = clen;
                            }
                        }
                        NFA_BACKREF1..=NFA_ZREF9 => {
                            let mut n = 0;
                            let result = if c <= NFA_BACKREF9 {
                                match_backref(
                                    h,
                                    &raw mut (*thread).subs.normal,
                                    c - NFA_BACKREF1 + 1,
                                    &mut n,
                                )
                            } else {
                                match_zref(h, c - NFA_ZREF1 + 1, &mut n)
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
                            if (*h.rex()).single.is_null()
                                && nfa_re_num_cmp(
                                    h,
                                    (*state).val as u64,
                                    c - NFA_LNUM,
                                    ((*h.rex()).line_number as u64)
                                        .wrapping_add((*h.rex()).first as u64),
                                )
                            {
                                here = true;
                                add = (*state).out;
                            }
                        }
                        NFA_COL..=NFA_COL_LT => {
                            if nfa_re_num_cmp(
                                h,
                                (*state).val as u64,
                                c - NFA_COL,
                                (*h.rex()).input.offset_from((*h.rex()).line) as u64 + 1,
                            ) {
                                here = true;
                                add = (*state).out;
                            }
                        }
                        NFA_VCOL..=NFA_VCOL_LT => {
                            let op = c - NFA_VCOL;
                            let col = (*h.rex()).input.offset_from((*h.rex()).line) as i32;
                            if op != 1 && col > (*state).val.wrapping_mul(21) {
                                idx += 1;
                                continue;
                            }
                            let win = if (*h.rex()).win.is_null() {
                                *h.current_win()
                            } else {
                                (*h.rex()).win
                            };
                            let buffer = *win
                                .cast::<u8>()
                                .add(h.window_buffer())
                                .cast::<*mut c_void>();
                            let mut found = false;
                            if op == 1 && col - 1 > (*state).val && col > 100 {
                                let ts =
                                    (*buffer.cast::<u8>().add(h.buffer_tabstop()).cast::<i64>())
                                        .max(4);
                                found = col as i64 > (*state).val as i64 * ts;
                            }
                            if !found {
                                let mut line = if (*h.rex()).single.is_null() {
                                    (*h.rex()).first + (*h.rex()).line_number
                                } else {
                                    1
                                };
                                if (*h.rex()).single.is_null()
                                    && (line <= 0
                                        || line
                                            > *buffer
                                                .cast::<u8>()
                                                .add(h.buffer_line_count())
                                                .cast::<i32>())
                                {
                                    line = 1;
                                }
                                let vcol = crate::regex_engine::reovim_regex_virtual_width(
                                    win,
                                    line,
                                    (*h.rex()).line,
                                    col,
                                );
                                found = nfa_re_num_cmp(h, (*state).val as u64, op, vcol as u64 + 1);
                            }
                            if found {
                                here = true;
                                add = (*state).out;
                            }
                        }
                        NFA_MARK..=NFA_MARK_LT => {
                            let col = if (*h.rex()).single.is_null() {
                                (*h.rex()).input.offset_from((*h.rex()).line)
                            } else {
                                0
                            };
                            let mut pos = Pos { line: 0, col: 0 };
                            let exists = h.mark_position((*h.rex()).buf, (*state).val, &mut pos);
                            if (*h.rex()).single.is_null() {
                                (*h.rex()).line = line(h, (*h.rex()).line_number);
                                (*h.rex()).input = (*h.rex()).line.offset(col);
                            }
                            if exists && pos.line > 0 {
                                let line = (*h.rex()).line_number + (*h.rex()).first;
                                let col = if pos.line == line && pos.col == i32::MAX {
                                    line_len(h, pos.line - (*h.rex()).first)
                                } else {
                                    pos.col
                                };
                                let expected = if pos.line == line {
                                    let current =
                                        (*h.rex()).input.offset_from((*h.rex()).line) as i32;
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
                            if !(*h.rex()).win.is_null() {
                                let cursor = (*h.rex())
                                    .win
                                    .cast::<u8>()
                                    .add(h.window_cursor())
                                    .cast::<Pos>();
                                if (*h.rex()).line_number + (*h.rex()).first == (*cursor).line
                                    && (*h.rex()).input.offset_from((*h.rex()).line) as i32
                                        == (*cursor).col
                                {
                                    here = true;
                                    add = (*state).out;
                                }
                            }
                        }
                        NFA_VISUAL => {
                            if reg_match_visual(h) {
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
                                || ((*h.rex()).ic
                                    && literal_fold(h, c) == literal_fold(h, current));
                            if found {
                                if !(*h.rex()).icombine {
                                    clen = if *(*h.rex()).input == 0 {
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
                                    h,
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
                                    copy_offsets(h, &raw mut (*pim).subs, m);
                                }
                                result
                            } else {
                                i32::from((*pim).result == 2)
                            };
                            if result != i32::from(negative((*pim).state)) {
                                copy_offsets(h, &raw mut (*thread).subs, &raw mut (*pim).subs);
                            } else {
                                idx += 1;
                                continue;
                            }
                            pim = ptr::null_mut();
                        }
                        let mut saved_pim: Pim;
                        if pim == &raw mut (*thread).pim {
                            saved_pim = core::mem::zeroed();
                            copy_pim(h, &mut saved_pim, pim);
                            pim = &mut saved_pim;
                        }
                        let r = if here {
                            addstate_here(h, this, add, &raw mut (*thread).subs, pim, &mut idx)
                        } else {
                            let r = addstate(h, next, add, &raw mut (*thread).subs, pim, off);
                            if count > 0 {
                                (*(*next).threads.add((*next).n as usize - 1)).count = count;
                            }
                            r
                        };
                        if r.is_null() {
                            *h.matched() = -1;
                            break 'execute;
                        }
                    }
                    idx += 1;
                }
                if !finished {
                    let col = (*h.rex()).input.offset_from((*h.rex()).line) as i32;
                    let end = *h.end_position();
                    let before_end = !end.is_null()
                        && if (*h.rex()).single.is_null() {
                            (*h.rex()).line_number < (*end).location.pos.line
                                || ((*h.rex()).line_number == (*end).location.pos.line
                                    && col < (*end).location.pos.col)
                        } else {
                            (*h.rex()).input < (*end).location.ptr
                        };
                    if *h.matched() == 0
                        && ((top
                            && (*h.rex()).line_number == 0
                            && clen != 0
                            && ((*h.rex()).maxcol == 0 || col < (*h.rex()).maxcol))
                            || before_end)
                    {
                        if top {
                            let mut add = true;
                            if (*prog).first != 0 && clen != 0 {
                                if (*next).n == 0 {
                                    let mut col = col + clen;
                                    if skip_to_start(h, (*prog).first, &mut col) == 0 {
                                        break;
                                    }
                                    (*h.rex()).input =
                                        (*h.rex()).line.offset((col - clen) as isize);
                                } else {
                                    let c = utf8::reovim_utf_ptr2char(
                                        (*h.rex()).input.offset(clen as isize),
                                    );
                                    if c != (*prog).first
                                        && (!(*h.rex()).ic
                                            || literal_fold(h, c) != literal_fold(h, (*prog).first))
                                    {
                                        add = false;
                                    }
                                }
                            }
                            if add {
                                if (*h.rex()).single.is_null() {
                                    (*m).normal.positions.multi[0].start_col =
                                        (*h.rex()).input.offset_from((*h.rex()).line) as i32 + clen;
                                    (*m).normal.original_col =
                                        (*m).normal.positions.multi[0].start_col;
                                } else {
                                    (*m).normal.positions.single[0].start =
                                        (*h.rex()).input.offset(clen as isize);
                                }
                                if addstate(h, next, (*start).out, m, ptr::null_mut(), clen)
                                    .is_null()
                                {
                                    *h.matched() = -1;
                                    break 'execute;
                                }
                            }
                        } else if addstate(h, next, start, m, ptr::null_mut(), clen).is_null() {
                            *h.matched() = -1;
                            break 'execute;
                        }
                    }
                }
                if clen != 0 {
                    (*h.rex()).input = (*h.rex()).input.offset(clen as isize);
                } else if next_line
                    || (!(*h.end_position()).is_null()
                        && (*h.rex()).single.is_null()
                        && (*h.rex()).line_number < (**h.end_position()).location.pos.line)
                {
                    reg_nextline(h);
                } else {
                    break;
                }
                if interrupted(h) {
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
                    h.free(to_free.cast());
                }
            }
            let ids_to_free = pool.keep_ids(ids, ids_len);
            if !ids_to_free.is_null() {
                h.free(ids_to_free.cast());
            }
        });
        *h.matched()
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
    host: *const RegexHost,
) -> i32 {
    unsafe { nfa_regmatch(&*host, prog, start, submatch, m) }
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
