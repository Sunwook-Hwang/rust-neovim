//! NFA state expansion and capture handling use the same borrowed executor state.
#![allow(dead_code)]
use super::*;
use crate::regex_nfa_op as op;
use op::*;

#[inline]
pub(super) unsafe fn sub_equal(h: &RegexHost, a: *mut Sub, b: *mut Sub) -> bool {
    unsafe {
        let a_used = (*a).used as usize;
        let b_used = (*b).used as usize;
        let common = a_used.min(b_used);
        let count = a_used.max(b_used);
        let tail = if a_used > b_used { a } else { b };
        let backref = (*h.rex()).backref != 0;
        if (*h.rex()).single.is_null() {
            for i in 0..common {
                let x = (&raw const (*a).positions).cast::<MultiPos>().add(i);
                let y = (&raw const (*b).positions).cast::<MultiPos>().add(i);
                if (*x).start_line != (*y).start_line
                    || ((*x).start_line != -1 && (*x).start_col != (*y).start_col)
                {
                    return false;
                }
                if backref
                    && ((*x).end_line != (*y).end_line
                        || ((*x).end_line != -1 && (*x).end_col != (*y).end_col))
                {
                    return false;
                }
            }
            for i in common..count {
                let x = (&raw const (*tail).positions).cast::<MultiPos>().add(i);
                if (*x).start_line != -1 || (backref && (*x).end_line != -1) {
                    return false;
                }
            }
        } else {
            for i in 0..common {
                let x = (&raw const (*a).positions).cast::<LinePos>().add(i);
                let y = (&raw const (*b).positions).cast::<LinePos>().add(i);
                if (*x).start != (*y).start || (backref && (*x).end != (*y).end) {
                    return false;
                }
            }
            for i in common..count {
                let x = (&raw const (*tail).positions).cast::<LinePos>().add(i);
                if !(*x).start.is_null() || (backref && !(*x).end.is_null()) {
                    return false;
                }
            }
        }
        true
    }
}
unsafe fn match_follows(mut state: *const State, depth: i32) -> bool {
    unsafe {
        if depth > 10 {
            return false;
        }
        while !state.is_null() {
            match (*state).c {
                NFA_MATCH
                | NFA_MCLOSE
                | NFA_END_INVISIBLE
                | NFA_END_INVISIBLE_NEG
                | NFA_END_PATTERN => return true,
                NFA_SPLIT => {
                    return match_follows((*state).out, depth + 1)
                        || match_follows((*state).out1, depth + 1);
                }
                NFA_START_INVISIBLE
                | NFA_START_INVISIBLE_FIRST
                | NFA_START_INVISIBLE_BEFORE
                | NFA_START_INVISIBLE_BEFORE_FIRST
                | NFA_START_INVISIBLE_NEG
                | NFA_START_INVISIBLE_NEG_FIRST
                | NFA_START_INVISIBLE_BEFORE_NEG
                | NFA_START_INVISIBLE_BEFORE_NEG_FIRST
                | NFA_COMPOSING => {
                    state = (*(*state).out1).out;
                    continue;
                }
                NFA_ANY_COMPOSING | NFA_START_COLL | NFA_START_NEG_COLL | NFA_NEWL => return false,
                NFA_ANY..=NFA_NUPPER_IC => return false,
                c if c > 0 => return false,
                _ => state = (*state).out,
            }
        }
        false
    }
}

struct Depth(*mut i32);
impl Drop for Depth {
    fn drop(&mut self) {
        unsafe {
            *self.0 -= 1;
        }
    }
}

#[cold]
#[inline(never)]
unsafe fn grow_state_threads(h: &RegexHost, l: *mut StateList, mut subs: *mut Subs) -> *mut Subs {
    unsafe {
        let len = (*l).len * 3 / 2 + 50;
        let bytes = len as usize * size_of::<Thread>();
        if (bytes >> 10) as i64 >= super::maxmem_value(h) {
            h.message(
                c"E363: Pattern uses more memory than 'maxmempattern'"
                    .as_ptr()
                    .cast(),
            );
            return ptr::null_mut();
        }
        if subs != h.add_temp() {
            copy_sub(h, &raw mut (*h.add_temp()).normal, &raw mut (*subs).normal);
            if (*h.rex()).zgroups != 0 {
                copy_sub(h, &raw mut (*h.add_temp()).syntax, &raw mut (*subs).syntax);
            }
            subs = h.add_temp();
        }
        (*l).threads = super::reovim_regex_realloc((*l).threads.cast(), bytes).cast();
        (*l).len = len;
        subs
    }
}

#[inline(always)]
unsafe fn register_state_thread(
    h: &RegexHost,
    l: *mut StateList,
    state: *mut State,
    mut subs: *mut Subs,
    pim: *mut Pim,
    off_arg: i32,
    c: i32,
) -> (*mut Subs, bool) {
    unsafe {
        let here = off_arg <= -10;
        let index = -(off_arg + 10);
        if matches!(c, NFA_BOL | NFA_BOF)
            && (*h.rex()).input > (*h.rex()).line
            && *(*h.rex()).input != 0
            && ((*h.end_position()).is_null()
                || !(*h.rex()).single.is_null()
                || (*h.rex()).line_number == (**h.end_position()).location.pos.line)
        {
            return (subs, false);
        }
        if (*state).last[*h.nfa_ll_index() as usize] == (*l).id && c != NFA_SKIP {
            if (*h.rex()).backref == 0 && pim.is_null() && (*l).has_pim == 0 && c != NFA_MATCH {
                let found = here
                    && (0..(*l).n.min(index))
                        .any(|i| (*(*(*l).threads.add(i as usize)).state).id == (*state).id);
                if !here || found {
                    return (subs, false);
                }
            }
            if has_state_with_pos(h, l, state, subs, pim) {
                return (subs, false);
            }
        }
        if (*l).n == (*l).len {
            subs = grow_state_threads(h, l, subs);
            if subs.is_null() {
                return (ptr::null_mut(), false);
            }
        }
        (*state).last[*h.nfa_ll_index() as usize] = (*l).id;
        let thread = (*l).threads.add((*l).n as usize);
        (*l).n += 1;
        (*thread).state = state;
        if pim.is_null() {
            (*thread).pim.result = 0;
        } else {
            copy_pim(h, &raw mut (*thread).pim, pim);
            (*l).has_pim = 1;
        }
        copy_sub(h, &raw mut (*thread).subs.normal, &raw mut (*subs).normal);
        if (*h.rex()).zgroups != 0 {
            copy_sub(h, &raw mut (*thread).subs.syntax, &raw mut (*subs).syntax);
        }
        (subs, true)
    }
}

// Sequential epsilon states share this loop; NOPEN still registers its thread.
// Keep logical depth occupied until the following recursive expansion returns.
struct EpsilonDepth(*mut i32, i32);
impl Drop for EpsilonDepth {
    fn drop(&mut self) {
        unsafe {
            *self.0 -= self.1;
        }
    }
}
#[cold]
#[inline(never)]
unsafe fn addstate_epsilon(
    h: &RegexHost,
    l: *mut StateList,
    mut state: *mut State,
    mut subs: *mut Subs,
    pim: *mut Pim,
    off_arg: i32,
) -> *mut Subs {
    unsafe {
        let mut depth = EpsilonDepth(h.add_depth(), 0);
        loop {
            if *h.add_depth() >= 4999 || subs.is_null() {
                return ptr::null_mut();
            }
            let c = (*state).c;
            if !matches!(c, NFA_EMPTY | NFA_NCLOSE | NFA_NOPEN) {
                return addstate(h, l, state, subs, pim, off_arg);
            }
            *h.add_depth() += 1;
            depth.1 += 1;
            if c == NFA_NOPEN {
                let (next_subs, expand) = register_state_thread(h, l, state, subs, pim, off_arg, c);
                subs = next_subs;
                if !expand {
                    return subs;
                }
            }
            state = (*state).out;
        }
    }
}

unsafe fn addstate(
    h: &RegexHost,
    l: *mut StateList,
    state: *mut State,
    mut subs: *mut Subs,
    pim: *mut Pim,
    off_arg: i32,
) -> *mut Subs {
    unsafe {
        *h.add_depth() += 1;
        let _depth = Depth(h.add_depth());
        if *h.add_depth() >= 5000 || subs.is_null() {
            return ptr::null_mut();
        }
        let here = off_arg <= -10;
        let off = if here { 0 } else { off_arg };
        let index = -(off_arg + 10);
        let c = (*state).c;
        let hidden = matches!(c, NFA_NCLOSE | NFA_MOPEN | NFA_ZEND | NFA_SPLIT | NFA_EMPTY)
            || (NFA_MCLOSE..=NFA_MCLOSE9).contains(&c)
            || (NFA_ZCLOSE..=NFA_ZCLOSE9).contains(&c);
        if !hidden {
            if matches!(c, NFA_BOL | NFA_BOF)
                && (*h.rex()).input > (*h.rex()).line
                && *(*h.rex()).input != 0
                && ((*h.end_position()).is_null()
                    || !(*h.rex()).single.is_null()
                    || (*h.rex()).line_number == (**h.end_position()).location.pos.line)
            {
                return subs;
            }
            if (*state).last[*h.nfa_ll_index() as usize] == (*l).id && c != NFA_SKIP {
                if (*h.rex()).backref == 0 && pim.is_null() && (*l).has_pim == 0 && c != NFA_MATCH {
                    let found = here
                        && (0..(*l).n.min(index))
                            .any(|i| (*(*(*l).threads.add(i as usize)).state).id == (*state).id);
                    if !here || found {
                        return subs;
                    }
                }
                if has_state_with_pos(h, l, state, subs, pim) {
                    return subs;
                }
            }
            if (*l).n == (*l).len {
                subs = grow_state_threads(h, l, subs);
                if subs.is_null() {
                    return ptr::null_mut();
                }
            }
            (*state).last[*h.nfa_ll_index() as usize] = (*l).id;
            let thread = (*l).threads.add((*l).n as usize);
            (*l).n += 1;
            (*thread).state = state;
            if pim.is_null() {
                (*thread).pim.result = 0;
            } else {
                copy_pim(h, &raw mut (*thread).pim, pim);
                (*l).has_pim = 1;
            }
            copy_sub(h, &raw mut (*thread).subs.normal, &raw mut (*subs).normal);
            if (*h.rex()).zgroups != 0 {
                copy_sub(h, &raw mut (*thread).subs.syntax, &raw mut (*subs).syntax);
            }
        }
        match c {
            NFA_SPLIT => {
                subs = addstate(h, l, (*state).out, subs, pim, off_arg);
                subs = addstate(h, l, (*state).out1, subs, pim, off_arg);
            }
            NFA_EMPTY | NFA_NOPEN | NFA_NCLOSE => {
                let next = (*state).out;
                // Classify by state semantics, never by input or chain length.
                if *h.add_depth() < 4999 && matches!((*next).c, NFA_EMPTY | NFA_NCLOSE) {
                    subs = addstate_epsilon(h, l, next, subs, pim, off_arg);
                } else {
                    subs = addstate(h, l, next, subs, pim, off_arg);
                }
            }
            c if c == NFA_ZSTART
                || (NFA_MOPEN..=NFA_MOPEN9).contains(&c)
                || (NFA_ZOPEN..=NFA_ZOPEN9).contains(&c) =>
            {
                let syntax = (NFA_ZOPEN..=NFA_ZOPEN9).contains(&c);
                let idx = if c == NFA_ZSTART {
                    0
                } else if syntax {
                    c - NFA_ZOPEN
                } else {
                    c - NFA_MOPEN
                } as usize;
                let sub = if syntax {
                    &raw mut (*subs).syntax
                } else {
                    &raw mut (*subs).normal
                };
                let mut save_multi: MultiPos = core::mem::zeroed();
                let mut save_ptr = ptr::null_mut();
                let saved_used = if idx < (*sub).used as usize {
                    -1
                } else {
                    (*sub).used
                };
                if (*h.rex()).single.is_null() {
                    if saved_used == -1 {
                        save_multi = (*sub).positions.multi[idx];
                    } else {
                        for i in (*sub).used as usize..idx {
                            (*sub).positions.multi[i].start_line = -1;
                            (*sub).positions.multi[i].end_line = -1;
                        }
                        (*sub).used = idx as i32 + 1;
                    }
                    let pos = &mut (*sub).positions.multi[idx];
                    pos.start_line = (*h.rex()).line_number + i32::from(off == -1);
                    pos.start_col = if off == -1 {
                        0
                    } else {
                        (*h.rex()).input.offset_from((*h.rex()).line) as i32 + off
                    };
                    pos.end_line = -1;
                } else {
                    if saved_used == -1 {
                        save_ptr = (*sub).positions.single[idx].start;
                    } else {
                        for i in (*sub).used as usize..idx {
                            (*sub).positions.single[i].start = ptr::null_mut();
                            (*sub).positions.single[i].end = ptr::null_mut();
                        }
                        (*sub).used = idx as i32 + 1;
                    }
                    (*sub).positions.single[idx].start = (*h.rex()).input.offset(off as isize);
                }
                subs = addstate(h, l, (*state).out, subs, pim, off_arg);
                if !subs.is_null() {
                    let sub = if syntax {
                        &raw mut (*subs).syntax
                    } else {
                        &raw mut (*subs).normal
                    };
                    if saved_used == -1 {
                        if (*h.rex()).single.is_null() {
                            (*sub).positions.multi[idx] = save_multi;
                        } else {
                            (*sub).positions.single[idx].start = save_ptr;
                        }
                    } else {
                        (*sub).used = saved_used;
                    }
                }
            }
            c if c == NFA_ZEND
                || (NFA_MCLOSE..=NFA_MCLOSE9).contains(&c)
                || (NFA_ZCLOSE..=NFA_ZCLOSE9).contains(&c) =>
            {
                let preserve = c == NFA_MCLOSE
                    && (*h.rex()).zend != 0
                    && if (*h.rex()).single.is_null() {
                        (*subs).normal.positions.multi[0].end_line >= 0
                    } else {
                        !(*subs).normal.positions.single[0].end.is_null()
                    };
                if preserve {
                    return addstate(h, l, (*state).out, subs, pim, off_arg);
                }
                let syntax = (NFA_ZCLOSE..=NFA_ZCLOSE9).contains(&c);
                let idx = if c == NFA_ZEND {
                    0
                } else if syntax {
                    c - NFA_ZCLOSE
                } else {
                    c - NFA_MCLOSE
                } as usize;
                let sub = if syntax {
                    &raw mut (*subs).syntax
                } else {
                    &raw mut (*subs).normal
                };
                let saved_used = (*sub).used;
                (*sub).used = (*sub).used.max(idx as i32 + 1);
                let mut save_multi: MultiPos = core::mem::zeroed();
                let mut save_ptr = ptr::null_mut();
                if (*h.rex()).single.is_null() {
                    save_multi = (*sub).positions.multi[idx];
                    let pos = &mut (*sub).positions.multi[idx];
                    pos.end_line = (*h.rex()).line_number + i32::from(off == -1);
                    pos.end_col = if off == -1 {
                        0
                    } else {
                        (*h.rex()).input.offset_from((*h.rex()).line) as i32 + off
                    };
                } else {
                    save_ptr = (*sub).positions.single[idx].end;
                    (*sub).positions.single[idx].end = (*h.rex()).input.offset(off as isize);
                }
                subs = addstate(h, l, (*state).out, subs, pim, off_arg);
                if !subs.is_null() {
                    let sub = if syntax {
                        &raw mut (*subs).syntax
                    } else {
                        &raw mut (*subs).normal
                    };
                    if (*h.rex()).single.is_null() {
                        (*sub).positions.multi[idx] = save_multi;
                    } else {
                        (*sub).positions.single[idx].end = save_ptr;
                    }
                    (*sub).used = saved_used;
                }
            }
            _ => {}
        }
        subs
    }
}
unsafe fn addstate_here(
    h: &RegexHost,
    l: *mut StateList,
    state: *mut State,
    subs: *mut Subs,
    pim: *mut Pim,
    ip: *mut i32,
) -> *mut Subs {
    unsafe {
        let initial = (*l).n;
        let idx = *ip;
        let r = addstate(h, l, state, subs, pim, -idx - 10);
        if r.is_null() || idx + 1 == initial {
            return r;
        }
        let count = (*l).n - initial;
        if count == 0 {
            return r;
        }
        if count == 1 {
            ptr::copy(
                (*l).threads.add((*l).n as usize - 1),
                (*l).threads.add(idx as usize),
                1,
            );
        } else if count > 1 {
            if (*l).n + count > (*l).len {
                let len = (*l).len * 3 / 2 + 50;
                let bytes = len as usize * size_of::<Thread>();
                if (bytes >> 10) as i64 >= super::maxmem_value(h) {
                    h.message(
                        c"E363: Pattern uses more memory than 'maxmempattern'"
                            .as_ptr()
                            .cast(),
                    );
                    return ptr::null_mut();
                }
                let new = h.alloc(bytes).cast::<Thread>();
                (*l).len = len;
                ptr::copy_nonoverlapping((*l).threads, new, idx as usize);
                ptr::copy_nonoverlapping(
                    (*l).threads.add(((*l).n - count) as usize),
                    new.add(idx as usize),
                    count as usize,
                );
                ptr::copy_nonoverlapping(
                    (*l).threads.add(idx as usize + 1),
                    new.add((idx + count) as usize),
                    ((*l).n - count - idx - 1) as usize,
                );
                h.free((*l).threads.cast());
                (*l).threads = new;
            } else {
                ptr::copy(
                    (*l).threads.add(idx as usize + 1),
                    (*l).threads.add((idx + count) as usize),
                    ((*l).n - idx - 1) as usize,
                );
                ptr::copy(
                    (*l).threads.add((*l).n as usize - 1),
                    (*l).threads.add(idx as usize),
                    count as usize,
                );
            }
        }
        (*l).n -= 1;
        *ip = idx - 1;
        r
    }
}
unsafe fn match_backref(h: &RegexHost, sub: *mut Sub, idx: i32, length: *mut i32) -> i32 {
    unsafe {
        if (*sub).used <= idx {
            *length = 0;
            return 1;
        }
        let idx = idx as usize;
        let mut len;
        let start;
        if (*h.rex()).single.is_null() {
            let pos = (*sub).positions.multi[idx];
            if pos.start_line < 0 || pos.end_line < 0 {
                *length = 0;
                return 1;
            }
            if pos.start_line != (*h.rex()).line_number || pos.end_line != (*h.rex()).line_number {
                return i32::from(
                    match_with_backref(
                        h,
                        pos.start_line,
                        pos.start_col,
                        pos.end_line,
                        pos.end_col,
                        length,
                    ) == 4,
                );
            }
            len = pos.end_col - pos.start_col;
            start = (*h.rex()).line.offset(pos.start_col as isize);
        } else {
            let pos = (*sub).positions.single[idx];
            if pos.start.is_null() || pos.end.is_null() {
                *length = 0;
                return 1;
            }
            len = pos.end.offset_from(pos.start) as i32;
            start = pos.start;
        }
        if cstrncmp(h, start, (*h.rex()).input, &mut len) == 0 {
            *length = len;
            1
        } else {
            0
        }
    }
}
unsafe fn match_zref(h: &RegexHost, idx: i32, length: *mut i32) -> i32 {
    unsafe {
        cleanup_zsubexpr(h);
        let m = *h.ext_in();
        if m.is_null() || (*m).matches[idx as usize].is_null() {
            *length = 0;
            return 1;
        }
        let start = (*m).matches[idx as usize];
        let mut len = garray::string_len(start) as i32;
        if cstrncmp(h, start, (*h.rex()).input, &mut len) == 0 {
            *length = len;
            1
        } else {
            0
        }
    }
}

pub(super) unsafe fn nfa_regtry(
    h: &RegexHost,
    prog: *mut NfaProg,
    col: i32,
    time: *mut u64,
    timed_out: *mut i32,
) -> i32 {
    unsafe {
        (*h.rex()).input = (*h.rex()).line.offset(col as isize);
        *h.time_limit() = time;
        *h.timed_out() = timed_out;
        *h.time_count() = 0;
        let mut subs: Subs = core::mem::zeroed();
        let mut m: Subs = core::mem::zeroed();
        // Single-line positions and used counts are already zeroed above.
        // Multi-line positions require the distinct -1 sentinel.
        if (*h.rex()).single.is_null() {
            clear_sub(h, &raw mut subs.normal);
            clear_sub(h, &raw mut subs.syntax);
            clear_sub(h, &raw mut m.normal);
            clear_sub(h, &raw mut m.syntax);
        }
        let result = execution::nfa_regmatch(h, prog, (*prog).start, &mut subs, &mut m);
        if result == 0 || result == -1 {
            return result;
        }
        cleanup_subexpr(h);
        if (*h.rex()).single.is_null() {
            let used = subs.normal.used as usize;
            for (i, pos) in subs.normal.positions.multi[..used].iter().enumerate() {
                *(*h.rex()).startpos.add(i) = Pos {
                    line: pos.start_line,
                    col: pos.start_col,
                };
                *(*h.rex()).endpos.add(i) = Pos {
                    line: pos.end_line,
                    col: pos.end_col,
                };
            }
            if !(*h.rex()).multi.is_null() {
                (*(*h.rex()).multi).col = subs.normal.original_col;
            }
            if (*(*h.rex()).startpos).line < 0 {
                *(*h.rex()).startpos = Pos { line: 0, col };
            }
            if (*(*h.rex()).endpos).line < 0 {
                *(*h.rex()).endpos = Pos {
                    line: (*h.rex()).line_number,
                    col: (*h.rex()).input.offset_from((*h.rex()).line) as i32,
                };
            } else {
                (*h.rex()).line_number = (*(*h.rex()).endpos).line;
            }
        } else {
            let used = subs.normal.used as usize;
            for (i, pos) in subs.normal.positions.single[..used].iter().enumerate() {
                *(*h.rex()).startp.add(i) = pos.start;
                *(*h.rex()).endp.add(i) = pos.end;
            }
            if (*(*h.rex()).startp).is_null() {
                *(*h.rex()).startp = (*h.rex()).line.offset(col as isize);
            }
            if (*(*h.rex()).endp).is_null() {
                *(*h.rex()).endp = (*h.rex()).input;
            }
        }
        unref_extmatch(h, *h.ext_out());
        *h.ext_out() = ptr::null_mut();
        if (*prog).zgroups == 1 {
            cleanup_zsubexpr(h);
            *h.ext_out() = make_extmatch(h);
            for i in 1..subs.syntax.used as usize {
                if (*h.rex()).single.is_null() {
                    let pos = subs.syntax.positions.multi[i];
                    if pos.start_line >= 0
                        && pos.start_line == pos.end_line
                        && pos.end_col >= pos.start_col
                    {
                        let mut line = ptr::null_mut();
                        reg_getline_common(h, pos.start_line, 1, &mut line, ptr::null_mut());
                        (**h.ext_out()).matches[i] = duplicate(
                            h,
                            line.offset(pos.start_col as isize),
                            (pos.end_col - pos.start_col) as usize,
                        );
                    }
                } else {
                    let pos = subs.syntax.positions.single[i];
                    if !pos.start.is_null() && !pos.end.is_null() {
                        (**h.ext_out()).matches[i] =
                            duplicate(h, pos.start, pos.end.offset_from(pos.start) as usize);
                    }
                }
            }
        }
        1 + (*h.rex()).line_number
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn recursive_regmatch(
    h: &RegexHost,
    state: *mut State,
    pim: *mut Pim,
    prog: *mut NfaProg,
    submatch: *mut Subs,
    m: *mut Subs,
    ids: *mut *mut i32,
    ids_len: *mut i32,
) -> i32 {
    unsafe {
        let col = (*h.rex()).input.offset_from((*h.rex()).line) as i32;
        let line = (*h.rex()).line_number;
        let matched = *h.matched();
        let listid = (*h.rex()).listid;
        let saved_end = *h.end_position();
        if !pim.is_null() {
            (*h.rex()).input = if (*h.rex()).single.is_null() {
                (*h.rex()).line.offset((*pim).end.pos.col as isize)
            } else {
                (*pim).end.ptr
            };
        }
        let mut end: SaveExpr = core::mem::zeroed();
        let mut endp = ptr::null_mut();
        if matches!(
            (*state).c,
            NFA_START_INVISIBLE_BEFORE
                | NFA_START_INVISIBLE_BEFORE_FIRST
                | NFA_START_INVISIBLE_BEFORE_NEG
                | NFA_START_INVISIBLE_BEFORE_NEG_FIRST
        ) {
            endp = &mut end;
            let location = if pim.is_null() {
                if (*h.rex()).single.is_null() {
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
                }
            } else {
                (*pim).end
            };
            ptr::write(&raw mut end.location, location);
            if (*state).val <= 0 {
                if (*h.rex()).single.is_null() {
                    (*h.rex()).line_number -= 1;
                    reg_getline_common(
                        h,
                        (*h.rex()).line_number,
                        1,
                        &raw mut (*h.rex()).line,
                        ptr::null_mut(),
                    );
                    if (*h.rex()).line.is_null() {
                        (*h.rex()).line_number += 1;
                        reg_getline_common(
                            h,
                            (*h.rex()).line_number,
                            1,
                            &raw mut (*h.rex()).line,
                            ptr::null_mut(),
                        );
                    }
                }
                (*h.rex()).input = (*h.rex()).line;
            } else {
                if (*h.rex()).single.is_null()
                    && ((*h.rex()).input.offset_from((*h.rex()).line) as i32) < (*state).val
                {
                    (*h.rex()).line_number -= 1;
                    reg_getline_common(
                        h,
                        (*h.rex()).line_number,
                        1,
                        &raw mut (*h.rex()).line,
                        ptr::null_mut(),
                    );
                    if (*h.rex()).line.is_null() {
                        (*h.rex()).line_number += 1;
                        reg_getline_common(
                            h,
                            (*h.rex()).line_number,
                            1,
                            &raw mut (*h.rex()).line,
                            ptr::null_mut(),
                        );
                        (*h.rex()).input = (*h.rex()).line;
                    } else {
                        let mut len = 0;
                        reg_getline_common(h, (*h.rex()).line_number, 2, ptr::null_mut(), &mut len);
                        (*h.rex()).input = (*h.rex()).line.offset(len as isize);
                    }
                }
                if (*h.rex()).input.offset_from((*h.rex()).line) as i32 >= (*state).val {
                    (*h.rex()).input = (*h.rex()).input.offset(-((*state).val as isize));
                    (*h.rex()).input = (*h.rex()).input.offset(
                        -(super::reovim_regex_head_off((*h.rex()).line, (*h.rex()).input) as isize),
                    );
                } else {
                    (*h.rex()).input = (*h.rex()).line;
                }
            }
        }
        let restore = *h.nfa_ll_index() == 1;
        if restore {
            if (*ids).is_null() || *ids_len < (*prog).states {
                h.free((*ids).cast());
                *ids = h.alloc((*prog).states as usize * size_of::<i32>()).cast();
                *ids_len = (*prog).states;
            }
            nfa_save_listids(h, prog, *ids);
        } else {
            *h.nfa_ll_index() += 1;
            (*h.rex()).listid = (*h.rex()).listid.max((*h.rex()).alt_listid);
        }
        *h.end_position() = endp;
        let result = execution::nfa_regmatch(h, prog, (*state).out, submatch, m);
        if restore {
            nfa_restore_listids(h, prog, *ids);
        } else {
            *h.nfa_ll_index() -= 1;
            (*h.rex()).alt_listid = (*h.rex()).listid;
        }
        (*h.rex()).line_number = line;
        if (*h.rex()).single.is_null() {
            reg_getline_common(h, line, 1, &raw mut (*h.rex()).line, ptr::null_mut());
        }
        (*h.rex()).input = (*h.rex()).line.offset(col as isize);
        if result != -1 {
            *h.matched() = matched;
            (*h.rex()).listid = listid;
        }
        *h.end_position() = saved_end;
        result
    }
}

macro_rules! export {
    ($symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Arguments and borrowed host state obey the original C function contract.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $symbol($($arg: $ty,)* host: *const RegexHost) -> $ret {
            unsafe { $kernel(&*host, $($arg),*) }
        }
    };
}
export!(reovim_sub_equal, sub_equal, (a: *mut Sub, b: *mut Sub) -> bool);
export!(reovim_addstate, addstate, (l: *mut StateList, state: *mut State, subs: *mut Subs, pim: *mut Pim, off: i32) -> *mut Subs);
export!(reovim_addstate_here, addstate_here, (l: *mut StateList, state: *mut State, subs: *mut Subs, pim: *mut Pim, ip: *mut i32) -> *mut Subs);
export!(reovim_match_backref, match_backref, (sub: *mut Sub, idx: i32, length: *mut i32) -> i32);
export!(reovim_match_zref, match_zref, (idx: i32, length: *mut i32) -> i32);
export!(reovim_nfa_regtry, nfa_regtry, (prog: *mut NfaProg, col: i32, time: *mut u64, timed: *mut i32) -> i32);
export!(reovim_recursive_regmatch, recursive_regmatch, (state: *mut State, pim: *mut Pim, prog: *mut NfaProg, submatch: *mut Subs, m: *mut Subs, ids: *mut *mut i32, ids_len: *mut i32) -> i32);
/// # Safety
/// The state graph remains valid throughout traversal.
#[allow(dead_code)]
pub unsafe extern "C" fn reovim_match_follows(
    state: *const State,
    depth: i32,
    _host: *const RegexHost,
) -> bool {
    unsafe { match_follows(state, depth) }
}

unsafe fn nfa_max_width(mut state: *mut State, depth: i32) -> i32 {
    unsafe {
        if depth > 4 {
            return -1;
        }
        let mut len = 0i32;
        while !state.is_null() {
            match (*state).c {
                NFA_END_INVISIBLE | NFA_END_INVISIBLE_NEG => return len,
                NFA_SPLIT => {
                    let a = nfa_max_width((*state).out, depth + 1);
                    let b = nfa_max_width((*state).out1, depth + 1);
                    return if a < 0 || b < 0 {
                        -1
                    } else {
                        len.wrapping_add(a.max(b))
                    };
                }
                NFA_ANY | NFA_START_COLL | NFA_START_NEG_COLL => {
                    len = len.wrapping_add(21);
                    if (*state).c != NFA_ANY {
                        if (*state).out1.is_null() || (*(*state).out1).out.is_null() {
                            return -1;
                        }
                        state = (*(*state).out1).out;
                        continue;
                    }
                }
                NFA_DIGIT | NFA_WHITE | NFA_HEX | NFA_OCTAL => len = len.wrapping_add(1),
                NFA_IDENT..=NFA_NUPPER_IC | NFA_ANY_COMPOSING => len = len.wrapping_add(3),
                NFA_START_INVISIBLE
                | NFA_START_INVISIBLE_NEG
                | NFA_START_INVISIBLE_BEFORE
                | NFA_START_INVISIBLE_BEFORE_NEG => {
                    state = (*(*state).out1).out;
                    continue;
                }
                NFA_BACKREF1..=NFA_ZREF9 | NFA_NEWL | NFA_SKIP => return -1,
                NFA_BOL..=NFA_EOF
                | NFA_MOPEN..=NFA_ZCLOSE9
                | NFA_LNUM..=NFA_VISUAL
                | NFA_CURSOR
                | NFA_ZSTART
                | NFA_ZEND
                | NFA_NOPEN
                | NFA_NCLOSE
                | NFA_OPT_CHARS
                | NFA_EMPTY
                | NFA_START_PATTERN
                | NFA_END_PATTERN
                | NFA_COMPOSING
                | NFA_END_COMPOSING => {}
                c if c < 0 => return -1,
                c => len = len.wrapping_add(char_bytes(c) as i32),
            }
            state = (*state).out;
        }
        -1
    }
}
unsafe fn failure_chance(state: *mut State, depth: i32) -> i32 {
    unsafe {
        if depth > 4 {
            return 1;
        }
        match (*state).c {
            NFA_SPLIT => {
                if (*(*state).out).c == NFA_SPLIT || (*(*state).out1).c == NFA_SPLIT {
                    1
                } else {
                    failure_chance((*state).out, depth + 1)
                        .min(failure_chance((*state).out1, depth + 1))
                }
            }
            NFA_ANY => 1,
            NFA_MATCH | NFA_MCLOSE | NFA_ANY_COMPOSING => 0,
            NFA_START_INVISIBLE..=NFA_START_PATTERN => 5,
            NFA_BOL | NFA_EOL | NFA_BOF | NFA_EOF | NFA_NEWL => 99,
            NFA_BOW | NFA_EOW | NFA_LNUM => 90,
            NFA_MOPEN..=NFA_ZCLOSE9 | NFA_NOPEN | NFA_NCLOSE => {
                failure_chance((*state).out, depth + 1)
            }
            NFA_BACKREF1..=NFA_ZREF9 => 94,
            NFA_LNUM_GT | NFA_LNUM_LT | NFA_COL_GT | NFA_COL_LT | NFA_VCOL_GT | NFA_VCOL_LT
            | NFA_MARK_GT | NFA_MARK_LT | NFA_VISUAL => 85,
            NFA_CURSOR | NFA_COL | NFA_VCOL | NFA_MARK => 98,
            NFA_COMPOSING => 95,
            c if c > 0 => 95,
            _ => 50,
        }
    }
}
/// # Safety
/// The state graph obeys the original compiler's traversal contract.
#[allow(dead_code)]
pub unsafe extern "C" fn reovim_nfa_max_width(
    state: *mut State,
    depth: i32,
    _host: *const RegexHost,
) -> i32 {
    unsafe { nfa_max_width(state, depth) }
}
/// # Safety
/// The state graph obeys the original executor's traversal contract.
#[allow(dead_code)]
pub unsafe extern "C" fn reovim_failure_chance(
    state: *mut State,
    depth: i32,
    _host: *const RegexHost,
) -> i32 {
    unsafe { failure_chance(state, depth) }
}

unsafe fn emit(h: &RegexHost, c: i32) {
    unsafe {
        if *h.post_ptr() >= *h.post_end() {
            realloc_post_list(h);
        }
        **h.post_ptr() = c;
        *h.post_ptr() = (*h.post_ptr()).add(1);
    }
}
unsafe fn nfa_regconcat(h: &RegexHost) -> i32 {
    unsafe {
        let mut first = true;
        loop {
            let c = peekchr(h);
            match c {
                0 | -132 | -218 | -215 => return 1,
                -166 | -157 | -189 => {
                    *h.regflags() |= match c {
                        -166 => 8,
                        -157 => 1,
                        _ => 2,
                    };
                    skipchr_keepstart(h);
                }
                -138 | -147 | -179 | -170 => {
                    *h.reg_magic() = match c {
                        -138 => 4,
                        -147 => 3,
                        -179 => 2,
                        _ => 1,
                    };
                    skipchr_keepstart(h);
                    *h.curchr() = -1;
                }
                _ => {
                    if nfa_regpiece(h) == 0 {
                        return 0;
                    }
                    if first {
                        first = false;
                    } else {
                        emit(h, NFA_CONCAT);
                    }
                }
            }
        }
    }
}
unsafe fn nfa_regbranch(h: &RegexHost) -> i32 {
    unsafe {
        let mut pos = (*h.post_ptr()).offset_from(*h.post_start());
        if nfa_regconcat(h) == 0 {
            return 0;
        }
        while peekchr(h) == -218 {
            skipchr(h);
            if pos == (*h.post_ptr()).offset_from(*h.post_start()) {
                emit(h, NFA_EMPTY);
            }
            emit(h, NFA_NOPEN);
            emit(h, NFA_PREV_ATOM_NO_WIDTH);
            pos = (*h.post_ptr()).offset_from(*h.post_start());
            if nfa_regconcat(h) == 0 {
                return 0;
            }
            if pos == (*h.post_ptr()).offset_from(*h.post_start()) {
                emit(h, NFA_EMPTY);
            }
            emit(h, NFA_CONCAT);
        }
        if pos == (*h.post_ptr()).offset_from(*h.post_start()) {
            emit(h, NFA_EMPTY);
        }
        1
    }
}
unsafe fn compile_error(h: &RegexHost, message: *const u8) -> i32 {
    unsafe {
        h.message(message);
        *h.rc_did_emsg() = true;
    }
    0
}
unsafe fn bracket_error(h: &RegexHost, message: *const u8) -> i32 {
    unsafe {
        h.message_arg(
            message,
            if *h.reg_magic() == 4 { c"" } else { c"\\" }
                .as_ptr()
                .cast(),
        );
        *h.rc_did_emsg() = true;
    }
    0
}
unsafe fn nfa_reg(h: &RegexHost, paren: i32) -> i32 {
    unsafe {
        let mut number = 0;
        if paren == 1 {
            if *h.regnpar() >= 10 {
                return compile_error(h, c"E872: (NFA regexp) Too many '('".as_ptr().cast());
            }
            number = *h.regnpar();
            *h.regnpar() += 1;
        } else if paren == 2 {
            if *h.regnzpar() >= 10 {
                return compile_error(h, c"E879: (NFA regexp) Too many \\z(".as_ptr().cast());
            }
            number = *h.regnzpar();
            *h.regnzpar() += 1;
        }
        if nfa_regbranch(h) == 0 {
            return 0;
        }
        while peekchr(h) == -132 {
            skipchr(h);
            if nfa_regbranch(h) == 0 {
                return 0;
            }
            emit(h, NFA_OR);
        }
        if paren != 0 && getchr(h) != -215 {
            return bracket_error(
                h,
                if paren == 3 {
                    c"E53: Unmatched %s%%("
                } else {
                    c"E54: Unmatched %s("
                }
                .as_ptr()
                .cast(),
            );
        } else if paren == 0 && peekchr(h) != 0 {
            if peekchr(h) == -215 {
                return bracket_error(h, c"E55: Unmatched %s)".as_ptr().cast());
            }
            return compile_error(
                h,
                c"E873: (NFA regexp) proper termination error"
                    .as_ptr()
                    .cast(),
            );
        }
        if paren == 1 {
            *h.had_endbrace().add(number as usize) = 1;
            emit(h, NFA_MOPEN + number);
        } else if paren == 2 {
            emit(h, NFA_ZOPEN + number);
        }
        1
    }
}
unsafe fn nfa_postprocess(prog: *mut NfaProg) {
    unsafe {
        let states = (&raw mut (*prog).state).cast::<State>();
        for i in 0..(*prog).states as usize {
            let state = states.add(i);
            let c = (*state).c;
            if matches!(
                c,
                NFA_START_INVISIBLE
                    | NFA_START_INVISIBLE_NEG
                    | NFA_START_INVISIBLE_BEFORE
                    | NFA_START_INVISIBLE_BEFORE_NEG
            ) {
                let next = (*(*state).out1).out;
                let directly = if match_follows(next, 0) {
                    true
                } else {
                    let invisible = failure_chance((*state).out, 0);
                    let following = failure_chance(next, 0);
                    if matches!(
                        c,
                        NFA_START_INVISIBLE_BEFORE | NFA_START_INVISIBLE_BEFORE_NEG
                    ) {
                        if (*state).val <= 0 && following > 0 {
                            false
                        } else {
                            following * 10 < invisible
                        }
                    } else {
                        following < invisible
                    }
                };
                if directly {
                    (*state).c += 1;
                }
            }
        }
    }
}
export!(reovim_nfa_regconcat, nfa_regconcat, () -> i32);
export!(reovim_nfa_regbranch, nfa_regbranch, () -> i32);
export!(reovim_nfa_reg, nfa_reg, (paren: i32) -> i32);
/// # Safety
/// prog owns a valid state array and graph for the pinned NFA compiler.
#[allow(dead_code)]
pub unsafe extern "C" fn reovim_nfa_postprocess(prog: *mut NfaProg, _host: *const RegexHost) {
    unsafe { nfa_postprocess(prog) }
}

unsafe fn check_char_class(h: &RegexHost, cls: i32, c: i32) -> i32 {
    unsafe {
        let ok = match cls {
            NFA_CLASS_ALNUM => (1..128).contains(&c) && (c as u8).is_ascii_alphanumeric(),
            NFA_CLASS_ALPHA => (1..128).contains(&c) && (c as u8).is_ascii_alphabetic(),
            NFA_CLASS_BLANK => matches!(c, 9 | 32),
            NFA_CLASS_CNTRL => (1..=127).contains(&c) && (c < 32 || c == 127),
            NFA_CLASS_DIGIT => (48..=57).contains(&c),
            NFA_CLASS_GRAPH => (33..=126).contains(&c),
            NFA_CLASS_LOWER => h.is_lower(c) && c != 170 && c != 186,
            NFA_CLASS_PRINT => h.is_print(c),
            NFA_CLASS_PUNCT => (1..128).contains(&c) && (c as u8).is_ascii_punctuation(),
            NFA_CLASS_SPACE => (9..=13).contains(&c) || c == 32,
            NFA_CLASS_UPPER => h.is_upper(c),
            NFA_CLASS_XDIGIT => {
                (48..=57).contains(&c) || (65..=70).contains(&c) || (97..=102).contains(&c)
            }
            NFA_CLASS_TAB => c == 9,
            NFA_CLASS_RETURN => c == 13,
            NFA_CLASS_BACKSPACE => c == 8,
            NFA_CLASS_ESCAPE => c == 27,
            NFA_CLASS_IDENT => h.is_ident(c),
            NFA_CLASS_KEYWORD => h.is_word(c),
            NFA_CLASS_FNAME => super::reovim_regex_is_file(c),
            _ => {
                super::reovim_regex_class_error(cls as i64);
                return 0;
            }
        };
        i32::from(ok)
    }
}
export!(reovim_check_char_class, check_char_class, (cls: i32, c: i32) -> i32);
mod execution;
unsafe fn nfa_recognize_char_class(
    _h: &RegexHost,
    start: *mut u8,
    end: *const u8,
    extra: i32,
) -> i32 {
    unsafe {
        if *end != b']' {
            return 0;
        }
        let mut p = start;
        let mut config = 0;
        let mut newline = extra == 1;
        if *p == b'^' {
            config = 0x80;
            p = p.add(1);
        }
        while p.cast_const() < end {
            if end.offset_from(p) > 2 && *p.add(1) == b'-' {
                config |= match (*p, *p.add(2)) {
                    (b'0', b'9') => 2,
                    (b'0', b'7') => 4,
                    (b'a', b'z') => 0x10,
                    (b'a', b'f') => 0x40,
                    (b'A', b'Z') => 8,
                    (b'A', b'F') => 0x20,
                    _ => return 0,
                };
                p = p.add(3);
            } else if end.offset_from(p) > 1 && *p == b'\\' && *p.add(1) == b'n' {
                newline = true;
                p = p.add(2);
            } else if *p == b'_' {
                config |= 1;
                p = p.add(1);
            } else if *p == b'\n' {
                newline = true;
                p = p.add(1);
            } else {
                return 0;
            }
        }
        if p.cast_const() != end {
            return 0;
        }
        let extra = if newline { 31 } else { extra };
        let class = match config {
            2 => NFA_DIGIT,
            0x82 => NFA_NDIGIT,
            0x62 => NFA_HEX,
            0xe2 => NFA_NHEX,
            4 => NFA_OCTAL,
            0x84 => NFA_NOCTAL,
            0x1b => NFA_WORD,
            0x9b => NFA_NWORD,
            0x19 => NFA_HEAD,
            0x99 => NFA_NHEAD,
            0x18 => NFA_ALPHA,
            0x98 => NFA_NALPHA,
            0x10 => NFA_LOWER_IC,
            0x90 => NFA_NLOWER_IC,
            8 => NFA_UPPER_IC,
            0x88 => NFA_NUPPER_IC,
            _ => return 0,
        };
        extra + class
    }
}
export!(reovim_nfa_recognize_char_class,nfa_recognize_char_class,(start:*mut u8,end:*const u8,extra:i32) -> i32);
unsafe fn nfa_regpiece(h: &RegexHost) -> i32 {
    unsafe {
        let mut old = core::mem::MaybeUninit::<ParseState>::uninit();
        save_parse_state(h, old.as_mut_ptr());
        let old = old.assume_init();
        let start = (*h.post_ptr()).offset_from(*h.post_start());
        if nfa_regatom(h) == 0 {
            return 0;
        }
        let op = peekchr(h);
        if re_multi_type(h, op) == 0 {
            return 1;
        }
        skipchr(h);
        match op + 256 {
            42 => emit(h, NFA_STAR),
            43 => {
                restore_parse_state(h, &old as *const ParseState as *mut ParseState);
                *h.curchr() = -1;
                if nfa_regatom(h) == 0 {
                    return 0;
                }
                emit(h, NFA_STAR);
                emit(h, NFA_CONCAT);
                skipchr(h);
            }
            64 => {
                let count = getdecchrs(h);
                let mut op = no_Magic(h, getchr(h));
                let code = match op {
                    61 => NFA_PREV_ATOM_NO_WIDTH,
                    33 => NFA_PREV_ATOM_NO_WIDTH_NEG,
                    62 => NFA_PREV_ATOM_LIKE_PATTERN,
                    60 => {
                        op = no_Magic(h, getchr(h));
                        match op {
                            61 => NFA_PREV_ATOM_JUST_BEFORE,
                            33 => NFA_PREV_ATOM_JUST_BEFORE_NEG,
                            _ => 0,
                        }
                    }
                    _ => 0,
                };
                if code == 0 {
                    super::reovim_regex_bt_error(9, false, op);
                    return 0;
                }
                emit(h, code);
                if matches!(
                    code,
                    NFA_PREV_ATOM_JUST_BEFORE | NFA_PREV_ATOM_JUST_BEFORE_NEG
                ) {
                    emit(h, count as i32);
                }
            }
            63 | 61 => emit(h, NFA_QUEST),
            123 => {
                let minus = peekchr(h);
                let greedy = minus != 45 && minus != 45 - 256;
                if !greedy {
                    skipchr(h);
                }
                let mut min = 0;
                let mut max = 0;
                if read_limits(h, &mut min, &mut max) == 0 {
                    h.message(
                        c"E870: (NFA regexp) Error reading repetition limits"
                            .as_ptr()
                            .cast(),
                    );
                    *h.rc_did_emsg() = true;
                    return 0;
                }
                let star = if greedy { NFA_STAR } else { NFA_STAR_NONGREEDY };
                if min == 0 && max == 32767 << 16 {
                    emit(h, star);
                } else if max == 0 {
                    *h.post_ptr() = (*h.post_start()).offset(start);
                    emit(h, NFA_EMPTY);
                    return 1;
                } else {
                    if *h.nfa_flags() & 8 != 0
                        && (max > 500 || max > min + 200)
                        && max != 32767 << 16
                        && min < 200
                        && !*h.wants_nfa()
                    {
                        return 0;
                    }
                    *h.post_ptr() = (*h.post_start()).offset(start);
                    let mut new = core::mem::MaybeUninit::<ParseState>::uninit();
                    save_parse_state(h, new.as_mut_ptr());
                    let new = new.assume_init();
                    let quest = if greedy {
                        NFA_QUEST
                    } else {
                        NFA_QUEST_NONGREEDY
                    };
                    for i in 0..max {
                        restore_parse_state(h, &old as *const ParseState as *mut ParseState);
                        let previous = (*h.post_ptr()).offset_from(*h.post_start());
                        if nfa_regatom(h) == 0 {
                            return 0;
                        }
                        if i + 1 > min {
                            emit(h, if max == 32767 << 16 { star } else { quest });
                        }
                        if previous != start {
                            emit(h, NFA_CONCAT);
                        }
                        if i + 1 > min && max == 32767 << 16 {
                            break;
                        }
                    }
                    restore_parse_state(h, &new as *const ParseState as *mut ParseState);
                    *h.curchr() = -1;
                }
            }
            _ => {}
        }
        if re_multi_type(h, peekchr(h)) != 0 {
            h.message(
                c"E871: (NFA regexp) Can't have a multi follow a multi"
                    .as_ptr()
                    .cast(),
            );
            *h.rc_did_emsg() = true;
            return 0;
        }
        1
    }
}
export!(reovim_nfa_regpiece,nfa_regpiece,() -> i32);

unsafe fn nfa_emit_equi_class(h: &RegexHost, c: i32) {
    unsafe {
        if let Some(chars) = equivalence::members(c, true) {
            for &code in chars {
                emit(h, code);
                emit(h, NFA_CONCAT);
            }
        } else {
            emit(h, c);
            emit(h, NFA_CONCAT);
        }
    }
}
export!(reovim_nfa_emit_equi_class,nfa_emit_equi_class,(c:i32) -> ());

#[inline]
pub(super) unsafe fn re2post(h: &RegexHost) -> *mut i32 {
    unsafe {
        if nfa_reg(h, 0) == 0 {
            return ptr::null_mut();
        }
        emit(h, NFA_MOPEN);
        *h.post_start()
    }
}
/// # Safety
/// Host contains live canonical parser/postfix slots with original allocation ownership.
pub unsafe extern "C" fn reovim_regex_re2post(host: *const RegexHost) -> *mut i32 {
    unsafe { re2post(&*host) }
}
pub(super) unsafe fn nfa_regcomp(h: &RegexHost, expr: *mut u8, flags: i32) -> *mut Prog {
    unsafe {
        if expr.is_null() {
            return ptr::null_mut();
        }
        *h.nfa_flags().cast_mut() = flags;
        init_class_tab(h);
        nfa_regcomp_start(h, expr, flags);
        let mut prog = ptr::null_mut::<NfaProg>();
        'compile: {
            let postfix = re2post(h);
            if postfix.is_null() {
                break 'compile;
            }
            post2nfa(h, postfix, *h.post_ptr(), 1);
            let size = offset_of!(NfaProg, state) + size_of::<State>() * *h.nstate() as usize;
            prog = h.alloc(size).cast();
            *h.state_ptr() = prog.cast::<u8>().add(offset_of!(NfaProg, state)).cast();
            (*prog).in_use = false;
            (*prog).start = post2nfa(h, postfix, *h.post_ptr(), 0);
            if (*prog).start.is_null() {
                h.free(prog.cast());
                prog = ptr::null_mut();
                break 'compile;
            }
            (*prog).flags = *h.regflags();
            (*prog).engine = h.nfa_engine().cast_mut();
            (*prog).states = *h.nstate();
            (*prog).zend = (*h.rex()).zend;
            (*prog).backref = (*h.rex()).backref;
            (*prog).groups = *h.regnpar();
            nfa_postprocess(prog);
            (*prog).anchored = nfa_get_reganch(h, (*prog).start, 0);
            (*prog).first = nfa_get_regstart(h, (*prog).start, 0);
            (*prog).first_bytes = if (*prog).first == 0 && (*prog).anchored == 0 {
                let mut mask = 0u128;
                if collect_first_bytes(h, (*prog).start, 0, &mut mask) && mask != 0 {
                    super::FirstByteSet::from_exact_mask(mask)
                } else {
                    super::FirstByteSet::default()
                }
            } else {
                super::FirstByteSet::default()
            };
            (*prog).text = nfa_get_match_text(h, (*prog).start);
            (*prog).zgroups = *h.re_has_z();
            let len = garray::string_len(expr);
            (*prog).pattern = h.alloc(len + 1).cast();
            ptr::copy_nonoverlapping(expr, (*prog).pattern, len + 1);
        }
        let post_start = *h.post_start();
        let post_cap = if post_start.is_null() {
            0
        } else {
            (*h.post_end()).offset_from(post_start) as usize
        };
        super::return_post_buf(h, post_start, post_cap);
        *h.post_start() = ptr::null_mut();
        *h.post_ptr() = ptr::null_mut();
        *h.post_end() = ptr::null_mut();
        *h.state_ptr() = ptr::null_mut();
        prog.cast()
    }
}
/// Collect the exact ASCII first-byte bitmask required by every non-empty path
/// from `start`. Returns `false` if any branch can match empty, newline, non-ASCII,
/// negated/special classes, or exceeds recursion depth.
unsafe fn collect_first_bytes(
    h: &RegexHost,
    start: *mut State,
    depth: i32,
    mask: &mut u128,
) -> bool {
    if depth > 8 {
        return false;
    }
    // SAFETY: `start` and its reachable `out`/`out1` pointers belong to the live `NfaProg`.
    unsafe {
        let mut p = start;
        while !p.is_null() {
            let c = (*p).c;
            if super::zero_width(h, c, false) {
                p = (*p).out;
            } else if c == NFA_SPLIT {
                return collect_first_bytes(h, (*p).out, depth + 1, mask)
                    && collect_first_bytes(h, (*p).out1, depth + 1, mask);
            } else if c > 0 && c < 128 && c != i32::from(b'\n') {
                *mask |= 1u128 << (c as u32);
                return true;
            } else if c == NFA_START_COLL {
                let mut item = (*p).out;
                let mut any = false;
                while !item.is_null() && (*item).c != NFA_END_COLL {
                    let ic = (*item).c;
                    if ic == NFA_RANGE_MIN {
                        let low = (*item).val;
                        item = (*item).out;
                        if item.is_null() {
                            return false;
                        }
                        let high = (*item).val;
                        if low <= 0 || high >= 128 || low > high {
                            return false;
                        }
                        if (low..=high).contains(&i32::from(b'\n')) {
                            return false;
                        }
                        for ch in low..=high {
                            *mask |= 1u128 << (ch as u32);
                        }
                        any = true;
                    } else if ic > 0 && ic < 128 && ic != i32::from(b'\n') {
                        *mask |= 1u128 << (ic as u32);
                        any = true;
                    } else {
                        return false;
                    }
                    item = (*item).out;
                }
                return any && !item.is_null();
            } else {
                return false;
            }
        }
        false
    }
}

export!(reovim_nfa_regcomp,nfa_regcomp,(expr:*mut u8,flags:i32)->*mut Prog);

unsafe fn post2nfa(h: &RegexHost, postfix: *mut i32, end: *mut i32, calculate: i32) -> *mut State {
    unsafe {
        if postfix.is_null() {
            return ptr::null_mut();
        }
        // The size pass needs no fragment stack or state allocations.
        if calculate != 0 {
            let mut p = postfix;
            while p < end {
                let op = *p;
                let count = match op {
                    NFA_CONCAT | NFA_RANGE => 0,
                    NFA_OPT_CHARS => {
                        p = p.add(1);
                        *p
                    }
                    NFA_PREV_ATOM_JUST_BEFORE | NFA_PREV_ATOM_JUST_BEFORE_NEG => {
                        p = p.add(1);
                        2
                    }
                    NFA_PREV_ATOM_NO_WIDTH | NFA_PREV_ATOM_NO_WIDTH_NEG => 2,
                    NFA_PREV_ATOM_LIKE_PATTERN => 4,
                    NFA_COMPOSING | NFA_NOPEN => 2,
                    NFA_MOPEN..=NFA_MOPEN9 | NFA_ZOPEN..=NFA_ZOPEN9 => 2,
                    NFA_BACKREF1..=NFA_BACKREF9 | NFA_ZREF1..=NFA_ZREF9 => 2,
                    NFA_LNUM | NFA_LNUM_GT | NFA_LNUM_LT | NFA_VCOL | NFA_VCOL_GT | NFA_VCOL_LT
                    | NFA_COL | NFA_COL_GT | NFA_COL_LT | NFA_MARK | NFA_MARK_GT | NFA_MARK_LT => {
                        p = p.add(1);
                        1
                    }
                    _ => 1,
                };
                *h.nstate() += count;
                p = p.add(1);
            }
            *h.nstate() += 1;
            return ptr::null_mut();
        }
        let stack_need = *h.nstate() as usize + 1;
        let (stack, stack_cap) = super::take_frag_stack(h, stack_need);
        let mut stackp = stack;
        let stack_end = stack.add(stack_need);
        let result = 'build: {
            macro_rules! pop {
                () => {{
                    let f = st_pop(h, &mut stackp, stack);
                    if stackp < stack {
                        h.message(c"E874: (NFA) Could not pop the stack!".as_ptr().cast());
                        break 'build ptr::null_mut();
                    }
                    f
                }};
            }
            macro_rules! state {
                ($c:expr,$out:expr,$out1:expr) => {{
                    let s = alloc_state(h, $c, $out, $out1);
                    if s.is_null() {
                        break 'build ptr::null_mut();
                    }
                    s
                }};
            }
            macro_rules! push {
                ($start:expr,$out:expr) => {
                    st_push(
                        h,
                        Frag {
                            start: $start,
                            out: $out,
                        },
                        &mut stackp,
                        stack_end,
                    )
                };
            }
            let mut p = postfix;
            while p < end {
                let op = *p;
                match op {
                    NFA_CONCAT => {
                        let e2 = pop!();
                        let e1 = pop!();
                        patch(h, e1.out, e2.start);
                        push!(e1.start, e2.out);
                    }
                    NFA_OR => {
                        let e2 = pop!();
                        let e1 = pop!();
                        let s = state!(NFA_SPLIT, e1.start, e2.start);
                        push!(s, append(h, e1.out, e2.out));
                    }
                    NFA_STAR | NFA_STAR_NONGREEDY | NFA_QUEST | NFA_QUEST_NONGREEDY => {
                        let e = pop!();
                        let greedy = op == NFA_STAR || op == NFA_QUEST;
                        let s = state!(
                            NFA_SPLIT,
                            if greedy { e.start } else { ptr::null_mut() },
                            if greedy { ptr::null_mut() } else { e.start }
                        );
                        let out = list1(
                            h,
                            if greedy {
                                ptr::addr_of_mut!((*s).out1)
                            } else {
                                ptr::addr_of_mut!((*s).out)
                            },
                        );
                        if op == NFA_STAR || op == NFA_STAR_NONGREEDY {
                            patch(h, e.out, s);
                            push!(s, out);
                        } else {
                            push!(s, append(h, e.out, out));
                        }
                    }
                    NFA_END_COLL | NFA_END_NEG_COLL => {
                        let e = pop!();
                        let s = state!(NFA_END_COLL, ptr::null_mut(), ptr::null_mut());
                        patch(h, e.out, s);
                        (*e.start).out1 = s;
                        push!(e.start, list1(h, ptr::addr_of_mut!((*s).out)));
                    }
                    NFA_RANGE => {
                        let e2 = pop!();
                        let e1 = pop!();
                        (*e2.start).val = (*e2.start).c;
                        (*e2.start).c = NFA_RANGE_MAX;
                        (*e1.start).val = (*e1.start).c;
                        (*e1.start).c = NFA_RANGE_MIN;
                        patch(h, e1.out, e2.start);
                        push!(e1.start, e2.out);
                    }
                    NFA_OPT_CHARS => {
                        p = p.add(1);
                        let mut n = *p;
                        let mut first = Frag {
                            start: ptr::null_mut(),
                            out: ptr::null_mut(),
                        };
                        let mut previous = ptr::null_mut();
                        let mut s = ptr::null_mut();
                        while n > 0 {
                            n -= 1;
                            let e = pop!();
                            s = state!(NFA_SPLIT, e.start, ptr::null_mut());
                            if first.out.is_null() {
                                first = e;
                            }
                            patch(h, e.out, previous);
                            append(h, first.out, list1(h, ptr::addr_of_mut!((*s).out1)));
                            previous = s;
                        }
                        push!(s, first.out);
                    }
                    NFA_PREV_ATOM_NO_WIDTH
                    | NFA_PREV_ATOM_NO_WIDTH_NEG
                    | NFA_PREV_ATOM_JUST_BEFORE
                    | NFA_PREV_ATOM_JUST_BEFORE_NEG
                    | NFA_PREV_ATOM_LIKE_PATTERN => {
                        let before =
                            op == NFA_PREV_ATOM_JUST_BEFORE || op == NFA_PREV_ATOM_JUST_BEFORE_NEG;
                        let pattern = op == NFA_PREV_ATOM_LIKE_PATTERN;
                        let (start, end) = match op {
                            NFA_PREV_ATOM_NO_WIDTH => (NFA_START_INVISIBLE, NFA_END_INVISIBLE),
                            NFA_PREV_ATOM_NO_WIDTH_NEG => {
                                (NFA_START_INVISIBLE_NEG, NFA_END_INVISIBLE_NEG)
                            }
                            NFA_PREV_ATOM_JUST_BEFORE => {
                                (NFA_START_INVISIBLE_BEFORE, NFA_END_INVISIBLE)
                            }
                            NFA_PREV_ATOM_JUST_BEFORE_NEG => {
                                (NFA_START_INVISIBLE_BEFORE_NEG, NFA_END_INVISIBLE_NEG)
                            }
                            _ => (NFA_START_PATTERN, NFA_END_PATTERN),
                        };
                        let mut count = 0;
                        if before {
                            p = p.add(1);
                            count = *p;
                        }
                        let e = pop!();
                        let end = state!(end, ptr::null_mut(), ptr::null_mut());
                        let s = state!(start, e.start, end);
                        if pattern {
                            let skip = state!(NFA_SKIP, ptr::null_mut(), ptr::null_mut());
                            let zend = state!(NFA_ZEND, end, ptr::null_mut());
                            (*end).out = skip;
                            patch(h, e.out, zend);
                            push!(s, list1(h, ptr::addr_of_mut!((*skip).out)));
                        } else {
                            patch(h, e.out, end);
                            push!(s, list1(h, ptr::addr_of_mut!((*end).out)));
                            if before {
                                if count <= 0 {
                                    count = nfa_max_width(e.start, 0);
                                }
                                (*s).val = count;
                            }
                        }
                    }
                    NFA_COMPOSING | NFA_NOPEN | NFA_MOPEN..=NFA_MOPEN9 | NFA_ZOPEN..=NFA_ZOPEN9 => {
                        let close = match op {
                            NFA_NOPEN => NFA_NCLOSE,
                            NFA_COMPOSING => NFA_END_COMPOSING,
                            NFA_ZOPEN..=NFA_ZOPEN9 => op + 10,
                            _ => op + 10,
                        };
                        if stackp == stack {
                            let s = state!(op, ptr::null_mut(), ptr::null_mut());
                            let end = state!(close, ptr::null_mut(), ptr::null_mut());
                            patch(h, list1(h, ptr::addr_of_mut!((*s).out)), end);
                            push!(s, list1(h, ptr::addr_of_mut!((*end).out)));
                        } else {
                            let e = pop!();
                            let s = state!(op, e.start, ptr::null_mut());
                            let end = state!(close, ptr::null_mut(), ptr::null_mut());
                            patch(h, e.out, end);
                            if op == NFA_COMPOSING {
                                patch(h, list1(h, ptr::addr_of_mut!((*s).out1)), end);
                            }
                            push!(s, list1(h, ptr::addr_of_mut!((*end).out)));
                        }
                    }
                    NFA_BACKREF1..=NFA_BACKREF9 | NFA_ZREF1..=NFA_ZREF9 => {
                        let s = state!(op, ptr::null_mut(), ptr::null_mut());
                        let skip = state!(NFA_SKIP, ptr::null_mut(), ptr::null_mut());
                        patch(h, list1(h, ptr::addr_of_mut!((*s).out)), skip);
                        push!(s, list1(h, ptr::addr_of_mut!((*skip).out)));
                    }
                    NFA_LNUM | NFA_LNUM_GT | NFA_LNUM_LT | NFA_VCOL | NFA_VCOL_GT | NFA_VCOL_LT
                    | NFA_COL | NFA_COL_GT | NFA_COL_LT | NFA_MARK | NFA_MARK_GT | NFA_MARK_LT => {
                        p = p.add(1);
                        let s = state!(op, ptr::null_mut(), ptr::null_mut());
                        (*s).val = *p;
                        push!(s, list1(h, ptr::addr_of_mut!((*s).out)));
                    }
                    _ => {
                        let s = state!(op, ptr::null_mut(), ptr::null_mut());
                        push!(s, list1(h, ptr::addr_of_mut!((*s).out)));
                    }
                }
                p = p.add(1);
            }
            let e = pop!();
            if stackp != stack {
                compile_error(h,c"E875: (NFA regexp) (While converting from postfix to NFA),too many states left on stack".as_ptr().cast());
                break 'build ptr::null_mut();
            }
            if *h.istate() >= *h.nstate() {
                compile_error(
                    h,
                    c"E876: (NFA regexp) Not enough space to store the whole NFA "
                        .as_ptr()
                        .cast(),
                );
                break 'build ptr::null_mut();
            }
            let matched = (*h.state_ptr()).add(*h.istate() as usize);
            *h.istate() += 1;
            (*matched).c = NFA_MATCH;
            (*matched).out = ptr::null_mut();
            (*matched).out1 = ptr::null_mut();
            (*matched).id = 0;
            patch(h, e.out, matched);
            e.start
        };
        super::return_frag_stack(h, stack, stack_cap);
        result
    }
}
export!(reovim_post2nfa,post2nfa,(postfix:*mut i32,end:*mut i32,calculate:i32)->*mut State);

unsafe fn atom_diagnostic(h: &RegexHost, kind: i32, c: i32, set_error: bool) -> i32 {
    unsafe {
        super::reovim_regex_bt_error(kind, false, c);
        if set_error {
            *h.rc_did_emsg() = true;
        }
        0
    }
}
unsafe fn literal_atom(h: &RegexHost, mut c: i32, start: *mut u8) -> i32 {
    unsafe {
        let len = cluster(h, start);
        if char_bytes(c) != len || legacy_composing(h, c) {
            let mut offset = 0;
            loop {
                emit(h, c);
                if offset > 0 {
                    emit(h, NFA_CONCAT);
                }
                offset += char_bytes(c);
                if offset >= len {
                    break;
                }
                c = utf8::reovim_utf_ptr2char(start.add(offset));
            }
            emit(h, NFA_COMPOSING);
            *h.regparse() = start.add(len);
        } else {
            emit(h, no_Magic(h, c));
        }
        1
    }
}
unsafe fn nfa_regatom(h: &RegexHost) -> i32 {
    unsafe {
        let mut old = *h.regparse();
        let saved_start = *h.prev_at_start();
        let mut c = getchr(h);
        let underscore = c == 95 - 256;
        if underscore {
            c = no_Magic(h, getchr(h));
            if c == 0 {
                return compile_error(
                    h,
                    c"E865: (NFA) Regexp end encountered prematurely"
                        .as_ptr()
                        .cast(),
                );
            }
            if c == 94 {
                emit(h, NFA_BOL);
                return 1;
            }
            if c == 36 {
                emit(h, NFA_EOL);
                *h.had_eol() = 1;
                return 1;
            }
            if c == 91 {
                return collection_atom(h, c, old, 31);
            }
        }
        let chars = b".iIkKfFpPsSdDxXoOwWhHaAlLuU";
        if underscore || (c < 0 && chars.contains(&(no_Magic(h, c) as u8))) {
            let Some(index) = chars.iter().position(|&v| i32::from(v) == no_Magic(h, c)) else {
                return atom_diagnostic(h, 13, c, true);
            };
            if c == 46 - 256 && h.iscomposing(peekchr(h)) {
                old = *h.regparse();
                c = getchr(h);
                return literal_atom(h, c, old);
            }
            let codes = [
                NFA_ANY, NFA_IDENT, NFA_SIDENT, NFA_KWORD, NFA_SKWORD, NFA_FNAME, NFA_SFNAME,
                NFA_PRINT, NFA_SPRINT, NFA_WHITE, NFA_NWHITE, NFA_DIGIT, NFA_NDIGIT, NFA_HEX,
                NFA_NHEX, NFA_OCTAL, NFA_NOCTAL, NFA_WORD, NFA_NWORD, NFA_HEAD, NFA_NHEAD,
                NFA_ALPHA, NFA_NALPHA, NFA_LOWER, NFA_NLOWER, NFA_UPPER, NFA_NUPPER,
            ];
            emit(h, codes[index]);
            if underscore {
                emit(h, NFA_NEWL);
                emit(h, NFA_OR);
                *h.regflags() |= 4;
            }
            return 1;
        }
        match c {
            0 => {
                return compile_error(
                    h,
                    c"E865: (NFA) Regexp end encountered prematurely"
                        .as_ptr()
                        .cast(),
                );
            }
            -162 => emit(h, NFA_BOL),
            -220 => {
                emit(h, NFA_EOL);
                *h.had_eol() = 1;
            }
            -196 => emit(h, NFA_BOW),
            -194 => emit(h, NFA_EOW),
            -146 => {
                if *h.reg_string() != 0 {
                    emit(h, 10);
                } else {
                    emit(h, NFA_NEWL);
                    *h.regflags() |= 4;
                }
            }
            -216 => {
                if nfa_reg(h, 1) == 0 {
                    return 0;
                }
            }
            -132 | -218 | -215 | -195 | -193 | -213 | -192 | -214 | -133 => {
                return atom_diagnostic(h, 14, no_Magic(h, c), false);
            }
            -130 => {
                *h.uses_prev_sub() = true;
                let mut p = *h.previous_sub();
                if p.is_null() {
                    h.message(
                        c"E33: No previous substitute regular expression"
                            .as_ptr()
                            .cast(),
                    );
                    return 0;
                }
                let first = p;
                while *p != 0 {
                    emit(h, utf8::reovim_utf_ptr2char(p));
                    if p != first {
                        emit(h, NFA_CONCAT);
                    }
                    p = p.add(utf8::reovim_utf_ptr2len(p) as usize);
                }
                emit(h, NFA_NOPEN);
            }
            -207..=-199 => {
                let number = no_Magic(h, c) - 49;
                if seen_endbrace(h, number + 1) == 0 {
                    return 0;
                }
                emit(h, NFA_BACKREF1 + number);
                (*h.rex()).backref = 1;
            }
            -134 => {
                c = no_Magic(h, getchr(h));
                match c {
                    115 | 101 => {
                        emit(h, if c == 115 { NFA_ZSTART } else { NFA_ZEND });
                        if c == 101 {
                            (*h.rex()).zend = 1;
                        }
                        let name = if c == 115 { c"\\zs" } else { c"\\ze" };
                        if !re_mult_next(h, name.as_ptr().cast_mut().cast()) {
                            return 0;
                        }
                    }
                    49..=57 => {
                        if *h.extmatch_flags() & 2 == 0 {
                            return compile_error(
                                h,
                                c"E67: \\z1 - \\z9 not allowed here".as_ptr().cast(),
                            );
                        }
                        emit(h, NFA_ZREF1 + c - 49);
                        *h.re_has_z() = 2;
                    }
                    40 => {
                        if *h.extmatch_flags() != 1 {
                            return compile_error(h, c"E66: \\z( not allowed here".as_ptr().cast());
                        }
                        if nfa_reg(h, 2) == 0 {
                            return 0;
                        }
                        *h.re_has_z() = 1;
                    }
                    _ => return atom_diagnostic(h, 15, no_Magic(h, c), false),
                }
            }
            -219 => return percent_atom(h, saved_start),
            -165 => return collection_atom(h, c, old, 0),
            _ => return literal_atom(h, c, old),
        }
        1
    }
}
unsafe fn percent_atom(h: &RegexHost, saved_start: i32) -> i32 {
    unsafe {
        let mut c = no_Magic(h, getchr(h));
        match c {
            40 => {
                if nfa_reg(h, 3) == 0 {
                    return 0;
                }
                emit(h, NFA_NOPEN);
            }
            100 | 111 | 120 | 117 | 85 => {
                let value = match c {
                    100 => getdecchrs(h),
                    111 => getoctchrs(h),
                    120 => gethexchrs(h, 2),
                    117 => gethexchrs(h, 4),
                    _ => gethexchrs(h, 8),
                };
                if value < 0 || value > i64::from(i32::MAX) {
                    return bracket_error(
                        h,
                        c"E678: Invalid character after %s%%[dxouU]".as_ptr().cast(),
                    );
                }
                emit(h, if value == 0 { 10 } else { value as i32 });
            }
            94 => emit(h, NFA_BOF),
            36 => emit(h, NFA_EOF),
            35 => {
                let p = *h.regparse();
                if *p == 61 && (48..=50).contains(&*p.add(1)) {
                    return atom_diagnostic(h, 10, i32::from(*p.add(1)), false);
                }
                emit(h, NFA_CURSOR);
            }
            86 => emit(h, NFA_VISUAL),
            67 => emit(h, NFA_ANY_COMPOSING),
            91 => {
                let mut number = 0;
                while peekchr(h) != 93 {
                    if peekchr(h) == 0 {
                        return bracket_error(h, c"E69: Missing ] after %s%%[".as_ptr().cast());
                    }
                    if nfa_regatom(h) == 0 {
                        return 0;
                    }
                    number += 1;
                }
                getchr(h);
                if number == 0 {
                    return bracket_error(h, c"E70: Empty %s%%[]".as_ptr().cast());
                }
                emit(h, NFA_OPT_CHARS);
                emit(h, number);
                emit(h, NFA_NOPEN);
            }
            _ => {
                let cmp = c;
                let mut number = 0i64;
                let mut current = false;
                let mut digit = false;
                if matches!(c, 60 | 62) {
                    c = getchr(h);
                }
                if no_Magic(h, c) == 46 {
                    current = true;
                    c = getchr(h);
                }
                while (48..=57).contains(&c) {
                    if current {
                        return atom_diagnostic(h, 11, no_Magic(h, c), false);
                    }
                    if number > (i64::from(i32::MAX) - (i64::from(c) - 48)) / 10 {
                        h.message(c"E951: \\% value too large".as_ptr().cast());
                        return 0;
                    }
                    number = number * 10 + i64::from(c) - 48;
                    c = getchr(h);
                    digit = true;
                }
                if matches!(c, 108 | 99 | 118) {
                    if !current && !digit {
                        return atom_diagnostic(h, 16, no_Magic(h, c), false);
                    }
                    let mut limit = i32::MAX;
                    let w = *h.current_win();
                    let cursor = w
                        .cast::<u8>()
                        .add(h.window_cursor())
                        .cast::<super::Position>();
                    let (eq, lt, gt) = match c {
                        108 => {
                            if current {
                                number = i64::from((*cursor).line);
                            }
                            if saved_start != 0 {
                                *h.at_start() = 1;
                            }
                            (NFA_LNUM, NFA_LNUM_LT, NFA_LNUM_GT)
                        }
                        99 => {
                            if current {
                                number = i64::from((*cursor).col) + 1;
                            }
                            (NFA_COL, NFA_COL_LT, NFA_COL_GT)
                        }
                        _ => {
                            if current {
                                let mut col = 0;
                                crate::upcalls::reovim_upcall_l5c_getvvcol(
                                    w,
                                    cursor.cast(),
                                    ptr::null_mut(),
                                    ptr::null_mut(),
                                    &mut col,
                                );
                                number = i64::from(col) + 1;
                            }
                            limit = i32::MAX / 21;
                            (NFA_VCOL, NFA_VCOL_LT, NFA_VCOL_GT)
                        }
                    };
                    emit(
                        h,
                        if cmp == 60 {
                            lt
                        } else if cmp == 62 {
                            gt
                        } else {
                            eq
                        },
                    );
                    if number >= i64::from(limit) {
                        h.message(c"E951: \\% value too large".as_ptr().cast());
                        return 0;
                    }
                    emit(h, number as i32);
                } else if no_Magic(h, c) == 39 && number == 0 {
                    emit(
                        h,
                        if cmp == 60 {
                            NFA_MARK_LT
                        } else if cmp == 62 {
                            NFA_MARK_GT
                        } else {
                            NFA_MARK
                        },
                    );
                    let mark = getchr(h);
                    emit(h, mark);
                } else {
                    return atom_diagnostic(h, 17, no_Magic(h, c), false);
                }
            }
        }
        1
    }
}
unsafe fn collection_atom(h: &RegexHost, c: i32, old: *mut u8, mut extra: i32) -> i32 {
    unsafe {
        let end = skip_anyof(h, *h.regparse());
        if *end != 93 {
            if *h.reg_strict() != 0 {
                return compile_error(h, c"E769: Missing ] after %s[".as_ptr().cast());
            }
            return literal_atom(h, c, old);
        }
        let recognized = nfa_recognize_char_class(h, *h.regparse(), end, i32::from(extra == 31));
        if recognized != 0 {
            if (NFA_ANY + 31..=NFA_NUPPER_IC + 31).contains(&recognized) {
                emit(h, recognized - 31);
                emit(h, NFA_NEWL);
                emit(h, NFA_OR);
            } else {
                emit(h, recognized);
            }
            *h.regparse() = end.add(cluster(h, end));
            return 1;
        }
        let negated = **h.regparse() == 94;
        if negated {
            *h.regparse() = (*h.regparse()).add(cluster(h, *h.regparse()));
            emit(h, NFA_START_NEG_COLL);
        } else {
            emit(h, NFA_START_COLL);
        }
        let mut start = -1;
        if **h.regparse() == 45 {
            start = 45;
            emit(h, start);
            emit(h, NFA_CONCAT);
            *h.regparse() = (*h.regparse()).add(cluster(h, *h.regparse()));
        }
        let mut range = false;
        while *h.regparse() < end {
            let previous = start;
            start = -1;
            let mut endpoint = false;
            let mut collated = false;
            if **h.regparse() == 91 {
                let class = get_char_class(h, h.regparse());
                let mut equivalent = 0;
                let mut element = 0;
                if class == 99 {
                    equivalent = get_equi_class(h, h.regparse());
                    if equivalent == 0 {
                        element = get_coll_element(h, h.regparse());
                    }
                }
                if class != 99 {
                    let codes = [
                        NFA_CLASS_ALNUM,
                        NFA_CLASS_ALPHA,
                        NFA_CLASS_BLANK,
                        NFA_CLASS_CNTRL,
                        NFA_CLASS_DIGIT,
                        NFA_CLASS_GRAPH,
                        NFA_CLASS_LOWER,
                        NFA_CLASS_PRINT,
                        NFA_CLASS_PUNCT,
                        NFA_CLASS_SPACE,
                        NFA_CLASS_UPPER,
                        NFA_CLASS_XDIGIT,
                        NFA_CLASS_TAB,
                        NFA_CLASS_RETURN,
                        NFA_CLASS_BACKSPACE,
                        NFA_CLASS_ESCAPE,
                        NFA_CLASS_IDENT,
                        NFA_CLASS_KEYWORD,
                        NFA_CLASS_FNAME,
                    ];
                    if class == 6 || class == 10 {
                        *h.wants_nfa() = true;
                    }
                    emit(h, codes[class as usize]);
                    emit(h, NFA_CONCAT);
                    continue;
                }
                if equivalent != 0 {
                    nfa_emit_equi_class(h, equivalent);
                    continue;
                }
                if element != 0 {
                    start = element;
                }
            }
            if **h.regparse() == 45 && previous != -1 {
                range = true;
                start = previous;
                *h.regparse() = (*h.regparse()).add(cluster(h, *h.regparse()));
                continue;
            }
            let p = *h.regparse();
            if *p == 92
                && p.add(1) <= end
                && (b"]^-n\\".contains(&*p.add(1))
                    || (*h.reg_cpo_lit() == 0 && b"nrtebdoxuU".contains(&*p.add(1))))
            {
                *h.regparse() = p.add(cluster(h, p));
                match **h.regparse() {
                    110 => {
                        start = if *h.reg_string() != 0 || range || *(*h.regparse()).add(1) == 45 {
                            10
                        } else {
                            NFA_NEWL
                        }
                    }
                    100 | 111 | 120 | 117 | 85 => {
                        start = coll_get_char(h);
                        if start == i32::MAX {
                            return compile_error(
                                h,
                                c"E1541: Value too large, max Unicode codepoint is U+10FFFF"
                                    .as_ptr()
                                    .cast(),
                            );
                        }
                        collated = true;
                        let p = (*h.regparse()).sub(1);
                        *h.regparse() = p.sub(super::reovim_regex_head_off(old, p) as usize);
                    }
                    _ => start = backslash_trans(h, i32::from(**h.regparse())),
                }
            }
            if start == -1 {
                start = utf8::reovim_utf_ptr2char(*h.regparse());
            }
            if range {
                let last = start;
                endpoint = true;
                start = previous;
                if start > last {
                    return compile_error(
                        h,
                        c"E944: Reverse range in character class".as_ptr().cast(),
                    );
                }
                if last > start + 2 {
                    if start == 0 {
                        emit(h, 1);
                    } else {
                        *h.post_ptr() = (*h.post_ptr()).sub(1);
                    }
                    emit(h, last);
                    emit(h, NFA_RANGE);
                    emit(h, NFA_CONCAT);
                } else {
                    for code in start + 1..=last {
                        emit(h, code);
                        emit(h, NFA_CONCAT);
                    }
                }
                range = false;
                start = -1;
            } else if start == NFA_NEWL {
                if !negated {
                    extra = 31;
                }
            } else if collated && start == 0 {
                emit(h, 10);
                emit(h, NFA_CONCAT);
            } else {
                emit(h, start);
                if utf8::reovim_utf_ptr2len(*h.regparse()) as usize == cluster(h, *h.regparse()) {
                    emit(h, NFA_CONCAT);
                }
            }
            let p = *h.regparse();
            let base = utf8::reovim_utf_ptr2len(p) as usize;
            let length = cluster(h, p);
            if !endpoint && base != length {
                let mut offset = base;
                loop {
                    let code = utf8::reovim_utf_ptr2char(p.add(offset));
                    emit(h, if code == 0 { 1 } else { code });
                    emit(h, NFA_CONCAT);
                    offset += char_bytes(code);
                    if offset >= length {
                        break;
                    }
                }
                emit(h, NFA_COMPOSING);
                emit(h, NFA_CONCAT);
            }
            *h.regparse() = (*h.regparse()).add(cluster(h, *h.regparse()));
        }
        let p = (*h.regparse()).sub(1);
        *h.regparse() = p.sub(super::reovim_regex_head_off(old, p) as usize);
        if **h.regparse() == 45 {
            emit(h, 45);
            emit(h, NFA_CONCAT);
        }
        *h.regparse() = end.add(cluster(h, end));
        emit(
            h,
            if negated {
                NFA_END_NEG_COLL
            } else {
                NFA_END_COLL
            },
        );
        if extra == 31 {
            emit(h, if *h.reg_string() != 0 { 10 } else { NFA_NEWL });
            emit(h, NFA_OR);
        }
        1
    }
}
export!(reovim_nfa_regatom,nfa_regatom,()->i32);
