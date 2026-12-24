//! Ordered NFA thread execution, including recursive and postponed assertions.
use super::*;
use core::cell::RefCell;

#[inline]
fn negative(state: &State) -> bool {
    matches!(
        state.c,
        NFA_START_INVISIBLE_NEG
            | NFA_START_INVISIBLE_NEG_FIRST
            | NFA_START_INVISIBLE_BEFORE_NEG
            | NFA_START_INVISIBLE_BEFORE_NEG_FIRST
    )
}
fn copy_offsets(to: &mut Subs, from: &Subs) {
    copy_sub_off(&mut to.normal, &from.normal);
    if rex_get().zgroups != 0 {
        copy_sub_off(&mut to.syntax, &from.syntax);
    }
}
fn composing(mut state: Option<&State>, current: i32, cluster_len: i32) -> bool {
    let Some(first) = state else {
        return false;
    };
    // SAFETY: `rex()` and `State` chains belong to the active editor-thread match.
    unsafe {
        let mut len = if legacy_composing(first.c) {
            char_bytes(current) as i32
        } else {
            0
        };
        if (*rex()).icombine && len == 0 {
            return first.c == current;
        }
        if len == 0 {
            if current != first.c {
                return false;
            }
            len += char_bytes(current) as i32;
            state = first.out.as_ref();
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
        while let Some(st) = state {
            if st.c == NFA_END_COMPOSING {
                break;
            }
            if !chars[..count].contains(&st.c) {
                return false;
            }
            state = st.out.as_ref();
        }
        true
    }
}
fn ri(c: i32, flag: i16) -> bool {
    class_tab_has(c, flag)
}
fn character_class(state: i32, c: i32) -> bool {
    // SAFETY: `rex()` and character-classification upcalls require the editor thread.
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
            _ => atom_matches(state, c, (*rex()).ic),
        }
    }
}
/// Whether an atom like `\d` matches `c`.
#[inline]
fn atom_matches(atom: i32, c: i32, ignore_case: bool) -> bool {
    atom_class(atom).is_some_and(|(class, negated)| {
        let either_case = ignore_case && atom >= NFA_LOWER_IC;
        let class = if either_case { 64 | 128 } else { class };
        c != 0 && class_tab_has(c, class) != negated
    })
}
/// Whether a thread in `state` is certain to end at the ASCII character `at`, 0 at the end of the
/// line. Such a thread changes nothing, so it need not be added. False for `at` below 0, a
/// character that is not known yet.
#[inline(always)]
pub(super) fn ends_at(state: &State, at: i32, ignore_case: bool) -> bool {
    let c = state.c;
    if at < 0 {
        false
    } else if c > 0 {
        c != at && (!ignore_case || (c < 128 && !(c as u8).eq_ignore_ascii_case(&(at as u8))))
    } else if c == NFA_ANY {
        at == 0
    } else {
        (NFA_WHITE..=NFA_NUPPER_IC).contains(&c) && !atom_matches(c, at, ignore_case)
    }
}
/// What [`ends_at`] is told about the character that starts with `byte`.
#[inline(always)]
fn ascii_or_unknown(byte: u8) -> i32 {
    if byte < 128 { i32::from(byte) } else { -1 }
}
fn interrupted() -> bool {
    reg_breakcheck();
    if reovim_base::editor_globals::got_int() {
        return true;
    }
    if !time_limit_get().is_null() && time_count_tick() {
        return nfa_did_time_out() != 0;
    }
    false
}

/// Larger buffers (roughly 690+ threads at one position) are freed rather than kept.
const SPARE_MAX_BYTES: usize = 512 * 1024;
const MAX_KEPT_THREAD_BUFS: usize = 6;
const MAX_KEPT_IDS_BUFS: usize = 4;

/// Thread-local scratch pool for NFA execution thread lists and recursive lookaround `ids`
/// snapshots.
struct NfaExecScratch {
    threads: Vec<ThreadList>,
    ids: Vec<Vec<i32>>,
    /// Working copies of a thread's captures and postponed look-around: one list of one slot per
    /// nesting level.
    copies: Vec<ThreadList>,
}

impl NfaExecScratch {
    const fn new() -> Self {
        Self {
            threads: Vec::new(),
            ids: Vec::new(),
            copies: Vec::new(),
        }
    }

    #[inline(always)]
    fn take_threads(&mut self) -> ThreadList {
        let mut threads = self.threads.pop().unwrap_or_default();
        threads.clear();
        threads
    }

    #[inline(always)]
    fn keep_threads(&mut self, mut threads: ThreadList) {
        let cap_bytes = threads.capacity() * size_of::<Thread>();
        threads.clear();
        if cap_bytes <= SPARE_MAX_BYTES && self.threads.len() < MAX_KEPT_THREAD_BUFS {
            self.threads.push(threads);
        }
    }

    #[inline(always)]
    fn take_ids(&mut self) -> Vec<i32> {
        let mut ids = self.ids.pop().unwrap_or_default();
        ids.clear();
        ids
    }

    #[inline(always)]
    fn keep_ids(&mut self, mut ids: Vec<i32>) {
        let cap_bytes = ids.capacity() * size_of::<i32>();
        ids.clear();
        if cap_bytes <= SPARE_MAX_BYTES && self.ids.len() < MAX_KEPT_IDS_BUFS {
            self.ids.push(ids);
        }
    }
}

std::thread_local! {
    static NFA_EXEC_SCRATCH: RefCell<NfaExecScratch> = const { RefCell::new(NfaExecScratch::new()) };
}

pub(super) fn nfa_regmatch(
    prog: *mut NfaProg,
    start: *mut State,
    submatch: *mut Subs,
    m: *mut Subs,
) -> i32 {
    // SAFETY: `prog`, `start`, `submatch`, and `m` belong to the active main-thread NFA execution frame.
    unsafe {
        reg_breakcheck();
        if reovim_base::editor_globals::got_int() || nfa_did_time_out() != 0 {
            return 0;
        }
        matched_set(0);
        let len = (*prog).states + 1;
        let (threads0, threads1, mut ids, mut copies) = NFA_EXEC_SCRATCH.with(|cell| {
            let mut pool = cell.borrow_mut();
            let mut copies = pool.copies.pop().unwrap_or_default();
            copies.clear();
            (
                pool.take_threads(),
                pool.take_threads(),
                pool.take_ids(),
                copies,
            )
        });
        let known_at = |input: *const u8| {
            if (*prog).independent {
                ascii_or_unknown(*input)
            } else {
                -1
            }
        };
        let mut lists = [
            StateList {
                threads: threads0,
                len,
                id: (*rex()).listid + 1,
                has_pim: 0,
                at: known_at((*rex()).input),
                left_out: false,
                current: None,
            },
            StateList {
                threads: threads1,
                len,
                id: 0,
                has_pim: 0,
                at: -1,
                left_out: false,
                current: None,
            },
        ];
        let copy = copies.add(ptr::null_mut());
        let top = (*start).c == NFA_MOPEN;
        let first_bytes =
            Some(&(*prog).first_bytes).filter(|set| top && set.known() && !(*rex()).icombine);
        let mut flag = 0;
        let mut next_line = false;
        'execute: {
            let ok = if top {
                if (*rex()).single.is_null() {
                    (*m).normal.positions.multi[0].start_line = (*rex()).line_number;
                    (*m).normal.positions.multi[0].start_col =
                        (*rex()).input.offset_from((*rex()).line) as i32;
                    (*m).normal.original_col = (*m).normal.positions.multi[0].start_col;
                } else {
                    (*m).normal.positions.single[0].start = (*rex()).input;
                }
                (*m).normal.used = 1;
                addstate(&mut lists[0], (*start).out, &mut *m, None, 0)
            } else {
                addstate(&mut lists[0], start, &mut *m, None, 0)
            };
            if !ok {
                matched_set(-1);
                break 'execute;
            }
            loop {
                let (left, right) = lists.split_at_mut(1);
                let (this, next) = if flag == 0 {
                    (&mut left[0], &mut right[0])
                } else {
                    (&mut right[0], &mut left[0])
                };
                flag ^= 1;
                next.threads.clear();
                next.has_pim = 0;
                next.left_out = false;
                (*rex()).listid += 1;
                if (*prog).engine_number == 0 && (*rex()).listid - (*prog).used_lists >= 100000 {
                    matched_set(-1);
                    break 'execute;
                }
                this.id = (*rex()).listid;
                next.id = (*rex()).listid + 1;
                if this.threads.is_empty() && !this.left_out {
                    break;
                }
                let (char_len, current) = utf8::decode_with_length((*rex()).input);
                let mut clen = if current == 0 {
                    0
                } else {
                    cluster_len((*rex()).input, char_len, current) as i32
                };
                // Where a character with others combined with it ends depends on the state.
                next.at = if clen > 0 && clen as usize == char_len {
                    known_at((*rex()).input.add(char_len))
                } else {
                    -1
                };
                if current == 0 {
                    clen = 0;
                    next_line = false;
                }
                let mut idx = 0;
                let mut finished = false;
                while idx < this.threads.len() as i32 {
                    if interrupted() {
                        break;
                    }
                    let state = this.threads[idx as usize].state;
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
                            matched_set(1);
                            copy_sub(
                                &mut (*submatch).normal,
                                &this.threads[idx as usize].subs.normal,
                            );
                            if (*rex()).zgroups != 0 {
                                copy_sub(
                                    &mut (*submatch).syntax,
                                    &this.threads[idx as usize].subs.syntax,
                                );
                            }
                            if next.threads.is_empty() {
                                clen = 0;
                            }
                            finished = true;
                            break;
                        }
                        NFA_END_INVISIBLE | NFA_END_INVISIBLE_NEG | NFA_END_PATTERN => {
                            let end = end_position_get();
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
                                copy_sub(&mut (*m).normal, &this.threads[idx as usize].subs.normal);
                                if (*rex()).zgroups != 0 {
                                    copy_sub(
                                        &mut (*m).syntax,
                                        &this.threads[idx as usize].subs.syntax,
                                    );
                                }
                            }
                            matched_set(1);
                            if next.threads.is_empty() {
                                clen = 0;
                            }
                            finished = true;
                            break;
                        }
                        NFA_START_INVISIBLE..=NFA_START_INVISIBLE_BEFORE_NEG_FIRST => {
                            if this.threads[idx as usize].pim.result != 0
                                || matches!(
                                    c,
                                    NFA_START_INVISIBLE_FIRST
                                        | NFA_START_INVISIBLE_NEG_FIRST
                                        | NFA_START_INVISIBLE_BEFORE_FIRST
                                        | NFA_START_INVISIBLE_BEFORE_NEG_FIRST
                                )
                            {
                                let used = (*m).normal.used;
                                copy_offsets(&mut *m, &this.threads[idx as usize].subs);
                                let result = recursive_regmatch(
                                    state,
                                    ptr::null_mut(),
                                    prog,
                                    submatch,
                                    m,
                                    &mut ids,
                                );
                                if result == -1 {
                                    matched_set(-1);
                                    break 'execute;
                                }
                                if result != i32::from(negative(&*state)) {
                                    copy_offsets(&mut this.threads[idx as usize].subs, &*m);
                                    copy_ze_off(
                                        &mut this.threads[idx as usize].subs.normal,
                                        &(*m).normal,
                                    );
                                    here = true;
                                    add = (*(*state).out1).out;
                                }
                                (*m).normal.used = used;
                            } else {
                                copy.pim.state = state;
                                copy.pim.result = 1;
                                copy.pim.end = if (*rex()).single.is_null() {
                                    Location {
                                        pos: Pos {
                                            line: (*rex()).line_number,
                                            col: (*rex()).input.offset_from((*rex()).line) as i32,
                                        },
                                    }
                                } else {
                                    Location {
                                        ptr: (*rex()).input,
                                    }
                                };
                                copy.pim.subs.normal.reset();
                                copy.pim.subs.syntax.reset();
                                let local_subs = &mut copy.subs;
                                copy_sub(
                                    &mut local_subs.normal,
                                    &this.threads[idx as usize].subs.normal,
                                );
                                if (*rex()).zgroups != 0 {
                                    copy_sub(
                                        &mut local_subs.syntax,
                                        &this.threads[idx as usize].subs.syntax,
                                    );
                                }
                                if !addstate_here(
                                    this,
                                    (*(*state).out1).out,
                                    local_subs,
                                    Some(&copy.pim),
                                    &mut idx,
                                ) {
                                    matched_set(-1);
                                    break 'execute;
                                }
                            }
                        }
                        NFA_START_PATTERN => {
                            let skip = (*(*state).out1).out;
                            if state_in_list(next, &*skip, &this.threads[idx as usize].subs)
                                || state_in_list(
                                    next,
                                    &*(*skip).out,
                                    &this.threads[idx as usize].subs,
                                )
                                || state_in_list(
                                    this,
                                    &*(*skip).out,
                                    &this.threads[idx as usize].subs,
                                )
                            {
                                idx += 1;
                                continue;
                            }
                            copy_offsets(&mut *m, &this.threads[idx as usize].subs);
                            let result = recursive_regmatch(
                                state,
                                ptr::null_mut(),
                                prog,
                                submatch,
                                m,
                                &mut ids,
                            );
                            if result == -1 {
                                matched_set(-1);
                                break 'execute;
                            }
                            if result != 0 {
                                copy_offsets(&mut this.threads[idx as usize].subs, &*m);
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
                            if composing((*state).out.as_ref(), current, clen) {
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
                                    matched =
                                        composing((*(*state).out).out.as_ref(), current, clen);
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
                                            && literal_fold(current) == literal_fold((*item).c))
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
                                    &this.threads[idx as usize].subs.normal,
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
                            let rem = this.threads[idx as usize].count - clen;
                            if rem <= 0 {
                                add = (*state).out;
                                off = clen;
                            } else {
                                add = state;
                                count = rem;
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
                                reovim_base::live_state::current_window_ptr()
                            } else {
                                (*rex()).win
                            };
                            let buffer =
                                *win.cast::<u8>().add(window_buffer()).cast::<*mut c_void>();
                            let mut found = false;
                            if op == 1 && col - 1 > (*state).val && col > 100 {
                                let ts = (*buffer.cast::<u8>().add(buffer_tabstop()).cast::<i64>())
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
                            let pos = mark_position((*state).val);
                            if (*rex()).single.is_null() {
                                (*rex()).line = line((*rex()).line_number);
                                (*rex()).input = (*rex()).line.offset(col);
                            }
                            if let Some(pos) = pos
                                && pos.line > 0
                            {
                                let line = (*rex()).line_number + (*rex()).first;
                                let col = if pos.line == line && pos.col == i32::MAX {
                                    line_len(pos.line - (*rex()).first)
                                } else {
                                    pos.col
                                };
                                let expected = if pos.line == line {
                                    let current = (*rex()).input.offset_from((*rex()).line) as i32;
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
                                let cursor =
                                    (*rex()).win.cast::<u8>().add(window_cursor()).cast::<Pos>();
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
                                || ((*rex()).ic && literal_fold(c) == literal_fold(current));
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
                        let mut has_pim = this.threads[idx as usize].pim.result != 0;
                        if has_pim && (clen == 0 || match_follows(add.as_ref(), 0)) {
                            let result = if this.threads[idx as usize].pim.result == 1 {
                                let pim_ptr = &raw mut this.threads[idx as usize].pim;
                                let result = recursive_regmatch(
                                    (*pim_ptr).state,
                                    pim_ptr,
                                    prog,
                                    submatch,
                                    m,
                                    &mut ids,
                                );
                                (*pim_ptr).result = if result != 0 { 2 } else { 3 };
                                if result != i32::from(negative(&*(*pim_ptr).state)) {
                                    copy_offsets(&mut (*pim_ptr).subs, &*m);
                                }
                                result
                            } else {
                                i32::from(this.threads[idx as usize].pim.result == 2)
                            };
                            if result != i32::from(negative(&*this.threads[idx as usize].pim.state))
                            {
                                let pim_subs = &mut copy.subs;
                                copy_sub(
                                    &mut pim_subs.normal,
                                    &this.threads[idx as usize].pim.subs.normal,
                                );
                                if (*rex()).zgroups != 0 {
                                    copy_sub(
                                        &mut pim_subs.syntax,
                                        &this.threads[idx as usize].pim.subs.syntax,
                                    );
                                }
                                copy_offsets(&mut this.threads[idx as usize].subs, pim_subs);
                            } else {
                                idx += 1;
                                continue;
                            }
                            has_pim = false;
                        }
                        let pim = if has_pim {
                            copy_pim(&mut copy.pim, &this.threads[idx as usize].pim);
                            Some(&copy.pim)
                        } else {
                            None
                        };
                        let ok = if here {
                            let local_subs = &mut copy.subs;
                            copy_sub(
                                &mut local_subs.normal,
                                &this.threads[idx as usize].subs.normal,
                            );
                            if (*rex()).zgroups != 0 {
                                copy_sub(
                                    &mut local_subs.syntax,
                                    &this.threads[idx as usize].subs.syntax,
                                );
                            }
                            addstate_here(this, add, local_subs, pim, &mut idx)
                        } else {
                            let ok =
                                addstate(next, add, &mut this.threads[idx as usize].subs, pim, off);
                            if ok
                                && count > 0
                                && let Some(last) = next.threads.last_mut()
                            {
                                last.count = count;
                            }
                            ok
                        };
                        if !ok {
                            matched_set(-1);
                            break 'execute;
                        }
                    }
                    idx += 1;
                }
                if !finished {
                    let col = (*rex()).input.offset_from((*rex()).line) as i32;
                    let end = end_position_get();
                    let before_end = !end.is_null()
                        && if (*rex()).single.is_null() {
                            (*rex()).line_number < (*end).location.pos.line
                                || ((*rex()).line_number == (*end).location.pos.line
                                    && col < (*end).location.pos.col)
                        } else {
                            (*rex()).input < (*end).location.ptr
                        };
                    if matched_get() == 0
                        && ((top
                            && (*rex()).line_number == 0
                            && clen != 0
                            && ((*rex()).maxcol == 0 || col < (*rex()).maxcol))
                            || before_end)
                    {
                        if top {
                            let mut add = true;
                            if (*prog).first != 0 && clen != 0 {
                                if next.threads.is_empty() {
                                    let mut col = col + clen;
                                    if skip_to_start((*prog).first, &mut col) == 0 {
                                        break;
                                    }
                                    (*rex()).input = (*rex()).line.offset((col - clen) as isize);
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
                            } else if let Some(set) = first_bytes
                                && clen != 0
                            {
                                if next.threads.is_empty() {
                                    let Some(start) = next_start(set, col + clen) else {
                                        break;
                                    };
                                    (*rex()).input = (*rex()).line.offset((start - clen) as isize);
                                } else if (*prog).independent {
                                    let byte = *(*rex()).input.offset(clen as isize);
                                    add = set.contains(byte, (*rex()).ic);
                                }
                            }
                            if add {
                                if next.left_out && next.threads.is_empty() {
                                    // The start may have moved on: what was marked in this list
                                    // was marked for another character.
                                    (*rex()).listid += 1;
                                    next.id = (*rex()).listid + 1;
                                }
                                if clen != 0 {
                                    next.at = known_at((*rex()).input.offset(clen as isize));
                                }
                                if (*rex()).single.is_null() {
                                    (*m).normal.positions.multi[0].start_col =
                                        (*rex()).input.offset_from((*rex()).line) as i32 + clen;
                                    (*m).normal.original_col =
                                        (*m).normal.positions.multi[0].start_col;
                                } else {
                                    (*m).normal.positions.single[0].start =
                                        (*rex()).input.offset(clen as isize);
                                }
                                if !addstate(next, (*start).out, &mut *m, None, clen) {
                                    matched_set(-1);
                                    break 'execute;
                                }
                            }
                        } else if !addstate(next, start, &mut *m, None, clen) {
                            matched_set(-1);
                            break 'execute;
                        }
                    }
                }
                if clen != 0 {
                    (*rex()).input = (*rex()).input.offset(clen as isize);
                } else if next_line
                    || (!end_position_get().is_null()
                        && (*rex()).single.is_null()
                        && (*rex()).line_number < (*end_position_get()).location.pos.line)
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
        let [list0, list1] = lists;
        NFA_EXEC_SCRATCH.with(|cell| {
            let mut pool = cell.borrow_mut();
            pool.keep_threads(list0.threads);
            pool.keep_threads(list1.threads);
            pool.keep_ids(ids);
            if pool.copies.len() < MAX_KEPT_IDS_BUFS {
                pool.copies.push(copies);
            }
        });
        matched_get()
    }
}

#[cfg(test)]
mod spare_list_tests {
    use super::*;

    #[test]
    fn take_keep_reuses_and_hands_back_buffers() {
        let mut pool = NfaExecScratch::new();
        assert!(pool.take_threads().is_empty());

        let mut outer = ThreadList::new();
        outer.slots.reserve(20);
        outer.add(core::ptr::null_mut()).count = 3;
        let outer_cap = outer.capacity();
        let mut nested = ThreadList::new();
        nested.slots.reserve(10);
        nested.add(core::ptr::null_mut());
        let nested_cap = nested.capacity();

        // Both nested and outer buffers are kept in the TLS stack without freeing.
        pool.keep_threads(nested);
        pool.keep_threads(outer);
        let reused_outer = pool.take_threads();
        assert!(reused_outer.is_empty());
        assert_eq!(reused_outer.capacity(), outer_cap);
        let reused_nested = pool.take_threads();
        assert!(reused_nested.is_empty());
        assert_eq!(reused_nested.capacity(), nested_cap);
        assert_eq!(
            pool.take_threads().capacity(),
            0,
            "a taken buffer is not handed out twice"
        );

        // Buffers above the cap are dropped rather than retained.
        let too_many = SPARE_MAX_BYTES / size_of::<Thread>() + 1;
        let mut oversized = ThreadList::new();
        oversized.slots.reserve(too_many);
        pool.keep_threads(oversized);
        assert_eq!(pool.take_threads().capacity(), 0);

        // `ids` pool reuses and evicts oversized buffers identically.
        assert_eq!(pool.take_ids().capacity(), 0);
        let mut ids_buf = Vec::with_capacity(16);
        ids_buf.push(42);
        let ids_cap = ids_buf.capacity();
        pool.keep_ids(ids_buf);
        let reused_ids = pool.take_ids();
        assert!(reused_ids.is_empty());
        assert_eq!(reused_ids.capacity(), ids_cap);
        let too_many_ids = SPARE_MAX_BYTES / size_of::<i32>() + 1;
        pool.keep_ids(Vec::with_capacity(too_many_ids));
        assert_eq!(pool.take_ids().capacity(), 0);
    }

    #[test]
    fn replaced_thread_makes_room_for_the_last_ones_in_order() {
        let counts = |list: &ThreadList| list.iter().map(|t| t.count).collect::<Vec<_>>();
        for (tail, expected) in [(1, vec![0, 5, 2, 3, 4]), (3, vec![0, 3, 4, 5, 2])] {
            let mut list = ThreadList::new();
            for count in 0..6 {
                list.add(core::ptr::null_mut()).count = count;
            }
            list.replace_with_last(1, tail);
            assert_eq!(counts(&list), expected);
        }

        // A reused slot starts without what the thread before it left there.
        let mut list = ThreadList::new();
        let thread = list.add(core::ptr::null_mut());
        thread.subs.normal.used = 3;
        thread.pim.result = 1;
        list.clear();
        assert!(list.is_empty());
        let thread = list.add(core::ptr::null_mut());
        assert_eq!(
            (thread.count, thread.pim.result, thread.subs.normal.used),
            (0, 0, 0)
        );
    }
}
