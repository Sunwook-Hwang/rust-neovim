//! NFA state expansion and capture handling use the same borrowed executor state.
#![allow(dead_code)]
use super::*;
use crate::regex_nfa_op as op;
use op::*;

/// Pure Safe Rust comparison of two NFA multi-line capture lists.
fn multi_pos_equal(a: &[MultiPos], b: &[MultiPos], backref: bool) -> bool {
    let common = a.len().min(b.len());
    for (x, y) in a[..common].iter().zip(&b[..common]) {
        if x.start_line != y.start_line || (x.start_line != -1 && x.start_col != y.start_col) {
            return false;
        }
        if backref && (x.end_line != y.end_line || (x.end_line != -1 && x.end_col != y.end_col)) {
            return false;
        }
    }
    let tail = if a.len() > b.len() {
        &a[common..]
    } else {
        &b[common..]
    };
    tail.iter()
        .all(|x| x.start_line == -1 && (!backref || x.end_line == -1))
}

/// Pure Safe Rust comparison of two NFA single-line capture lists.
fn line_pos_equal(a: &[LinePos], b: &[LinePos], backref: bool) -> bool {
    let common = a.len().min(b.len());
    for (x, y) in a[..common].iter().zip(&b[..common]) {
        if x.start != y.start || (backref && x.end != y.end) {
            return false;
        }
    }
    let tail = if a.len() > b.len() {
        &a[common..]
    } else {
        &b[common..]
    };
    tail.iter()
        .all(|x| x.start.is_null() && (!backref || x.end.is_null()))
}

#[inline]
pub(super) fn sub_equal(a: &Sub, b: &Sub) -> bool {
    // SAFETY: `rex()` is valid on the editor thread and `a`/`b` have `used` initialized capture slots.
    unsafe {
        let a_used = a.used as usize;
        let b_used = b.used as usize;
        let backref = (*rex()).backref != 0;
        if (*rex()).single.is_null() {
            let a_slice =
                core::slice::from_raw_parts((&raw const a.positions).cast::<MultiPos>(), a_used);
            let b_slice =
                core::slice::from_raw_parts((&raw const b.positions).cast::<MultiPos>(), b_used);
            multi_pos_equal(a_slice, b_slice, backref)
        } else {
            let a_slice =
                core::slice::from_raw_parts((&raw const a.positions).cast::<LinePos>(), a_used);
            let b_slice =
                core::slice::from_raw_parts((&raw const b.positions).cast::<LinePos>(), b_used);
            line_pos_equal(a_slice, b_slice, backref)
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MatchFollowsAction {
    Accept,
    Split,
    SkipInvisible,
    Reject,
    FollowOut,
}

#[inline]
const fn classify_match_follows_op(c: i32) -> MatchFollowsAction {
    match c {
        NFA_MATCH | NFA_MCLOSE | NFA_END_INVISIBLE | NFA_END_INVISIBLE_NEG | NFA_END_PATTERN => {
            MatchFollowsAction::Accept
        }
        NFA_SPLIT => MatchFollowsAction::Split,
        NFA_START_INVISIBLE
        | NFA_START_INVISIBLE_FIRST
        | NFA_START_INVISIBLE_BEFORE
        | NFA_START_INVISIBLE_BEFORE_FIRST
        | NFA_START_INVISIBLE_NEG
        | NFA_START_INVISIBLE_NEG_FIRST
        | NFA_START_INVISIBLE_BEFORE_NEG
        | NFA_START_INVISIBLE_BEFORE_NEG_FIRST
        | NFA_COMPOSING => MatchFollowsAction::SkipInvisible,
        NFA_ANY_COMPOSING | NFA_START_COLL | NFA_START_NEG_COLL | NFA_NEWL => {
            MatchFollowsAction::Reject
        }
        NFA_ANY..=NFA_NUPPER_IC => MatchFollowsAction::Reject,
        c if c > 0 => MatchFollowsAction::Reject,
        _ => MatchFollowsAction::FollowOut,
    }
}

fn match_follows(mut state: Option<&State>, depth: i32) -> bool {
    if depth > 10 {
        return false;
    }
    // SAFETY: `State` links (`out`, `out1`) belong to the live `NfaProg`.
    unsafe {
        while let Some(st) = state {
            match classify_match_follows_op(st.c) {
                MatchFollowsAction::Accept => return true,
                MatchFollowsAction::Split => {
                    return match_follows(st.out.as_ref(), depth + 1)
                        || match_follows(st.out1.as_ref(), depth + 1);
                }
                MatchFollowsAction::SkipInvisible => {
                    state = (*st.out1).out.as_ref();
                    continue;
                }
                MatchFollowsAction::Reject => return false,
                MatchFollowsAction::FollowOut => state = st.out.as_ref(),
            }
        }
        false
    }
}

struct Depth;
impl Drop for Depth {
    fn drop(&mut self) {
        add_depth_sub(1);
    }
}

#[cold]
#[inline(never)]
fn grow_state_threads(l: *mut StateList, mut subs: *mut Subs) -> *mut Subs {
    // SAFETY: `l` is a live `StateList` on the main thread; `subs` may alias inside `l.t` and is rebased on realloc.
    unsafe {
        let len = (*l).len * 3 / 2 + 50;
        let bytes = len as usize * size_of::<Thread>();
        if (bytes >> 10) as i64 >= super::maxmem_value() {
            message(
                c"E363: Pattern uses more memory than 'maxmempattern'"
                    .as_ptr()
                    .cast(),
            );
            return ptr::null_mut();
        }
        if subs != add_temp() {
            copy_sub(&mut (*add_temp()).normal, &(*subs).normal);
            if (*rex()).zgroups != 0 {
                copy_sub(&mut (*add_temp()).syntax, &(*subs).syntax);
            }
            subs = add_temp();
        }
        (*l).threads = super::reovim_regex_realloc((*l).threads.cast(), bytes).cast();
        (*l).len = len;
        subs
    }
}

#[inline(always)]
fn register_state_thread(
    l: *mut StateList,
    state: *mut State,
    mut subs: *mut Subs,
    pim: *mut Pim,
    off_arg: i32,
    c: i32,
) -> (*mut Subs, bool) {
    // SAFETY: `l`, `state`, `subs`, and optional `pim` belong to the active NFA execution frame.
    unsafe {
        let here = off_arg <= -10;
        let index = -(off_arg + 10);
        if matches!(c, NFA_BOL | NFA_BOF)
            && (*rex()).input > (*rex()).line
            && *(*rex()).input != 0
            && (end_position_get().is_null()
                || !(*rex()).single.is_null()
                || (*rex()).line_number == (*end_position_get()).location.pos.line)
        {
            return (subs, false);
        }
        if (*state).last[nfa_ll_index_get() as usize] == (*l).id && c != NFA_SKIP {
            if (*rex()).backref == 0 && pim.is_null() && (*l).has_pim == 0 && c != NFA_MATCH {
                let found = here
                    && (0..(*l).n.min(index))
                        .any(|i| (*(*(*l).threads.add(i as usize)).state).id == (*state).id);
                if !here || found {
                    return (subs, false);
                }
            }
            if has_state_with_pos(&*l, &*state, &*subs, pim.as_ref()) {
                return (subs, false);
            }
        }
        if (*l).n == (*l).len {
            subs = grow_state_threads(l, subs);
            if subs.is_null() {
                return (ptr::null_mut(), false);
            }
        }
        (*state).last[nfa_ll_index_get() as usize] = (*l).id;
        let thread = (*l).threads.add((*l).n as usize);
        (*l).n += 1;
        (*thread).state = state;
        if pim.is_null() {
            (*thread).pim.result = 0;
        } else {
            copy_pim(&mut (*thread).pim, &*pim);
            (*l).has_pim = 1;
        }
        copy_sub(&mut (*thread).subs.normal, &(*subs).normal);
        if (*rex()).zgroups != 0 {
            copy_sub(&mut (*thread).subs.syntax, &(*subs).syntax);
        }
        (subs, true)
    }
}

// Sequential epsilon states share this loop; NOPEN still registers its thread.
// Keep logical depth occupied until the following recursive expansion returns.
struct EpsilonDepth(i32);
impl Drop for EpsilonDepth {
    fn drop(&mut self) {
        add_depth_sub(self.0);
    }
}
#[cold]
#[inline(never)]
fn addstate_epsilon(
    l: *mut StateList,
    mut state: *mut State,
    mut subs: *mut Subs,
    pim: *mut Pim,
    off_arg: i32,
) -> *mut Subs {
    // SAFETY: `l`, `state`, `subs`, and optional `pim` belong to the active NFA execution frame.
    unsafe {
        let mut depth = EpsilonDepth(0);
        loop {
            if add_depth_get() >= 4999 || subs.is_null() {
                return ptr::null_mut();
            }
            let c = (*state).c;
            if !matches!(c, NFA_EMPTY | NFA_NCLOSE | NFA_NOPEN) {
                return addstate(l, state, subs, pim, off_arg);
            }
            add_depth_inc();
            depth.0 += 1;
            if c == NFA_NOPEN {
                let (next_subs, expand) = register_state_thread(l, state, subs, pim, off_arg, c);
                subs = next_subs;
                if !expand {
                    return subs;
                }
            }
            state = (*state).out;
        }
    }
}

fn addstate(
    l: *mut StateList,
    state: *mut State,
    mut subs: *mut Subs,
    pim: *mut Pim,
    off_arg: i32,
) -> *mut Subs {
    // SAFETY: `l`, `state`, `subs`, and optional `pim` belong to the active NFA execution frame.
    unsafe {
        let current_depth = add_depth_inc();
        let _depth = Depth;
        if current_depth >= 5000 || subs.is_null() {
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
                && (*rex()).input > (*rex()).line
                && *(*rex()).input != 0
                && (end_position_get().is_null()
                    || !(*rex()).single.is_null()
                    || (*rex()).line_number == (*end_position_get()).location.pos.line)
            {
                return subs;
            }
            if (*state).last[nfa_ll_index_get() as usize] == (*l).id && c != NFA_SKIP {
                if (*rex()).backref == 0 && pim.is_null() && (*l).has_pim == 0 && c != NFA_MATCH {
                    let found = here
                        && (0..(*l).n.min(index))
                            .any(|i| (*(*(*l).threads.add(i as usize)).state).id == (*state).id);
                    if !here || found {
                        return subs;
                    }
                }
                if has_state_with_pos(&*l, &*state, &*subs, pim.as_ref()) {
                    return subs;
                }
            }
            if (*l).n == (*l).len {
                subs = grow_state_threads(l, subs);
                if subs.is_null() {
                    return ptr::null_mut();
                }
            }
            (*state).last[nfa_ll_index_get() as usize] = (*l).id;
            let thread = (*l).threads.add((*l).n as usize);
            (*l).n += 1;
            (*thread).state = state;
            if pim.is_null() {
                (*thread).pim.result = 0;
            } else {
                copy_pim(&mut (*thread).pim, &*pim);
                (*l).has_pim = 1;
            }
            copy_sub(&mut (*thread).subs.normal, &(*subs).normal);
            if (*rex()).zgroups != 0 {
                copy_sub(&mut (*thread).subs.syntax, &(*subs).syntax);
            }
        }
        match c {
            NFA_SPLIT => {
                subs = addstate(l, (*state).out, subs, pim, off_arg);
                subs = addstate(l, (*state).out1, subs, pim, off_arg);
            }
            NFA_EMPTY | NFA_NOPEN | NFA_NCLOSE => {
                let next = (*state).out;
                // Classify by state semantics, never by input or chain length.
                if add_depth_get() < 4999 && matches!((*next).c, NFA_EMPTY | NFA_NCLOSE) {
                    subs = addstate_epsilon(l, next, subs, pim, off_arg);
                } else {
                    subs = addstate(l, next, subs, pim, off_arg);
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
                let mut save_multi = MultiPos::default();
                let mut save_ptr = ptr::null_mut();
                let saved_used = if idx < (*sub).used as usize {
                    -1
                } else {
                    (*sub).used
                };
                if (*rex()).single.is_null() {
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
                    pos.start_line = (*rex()).line_number + i32::from(off == -1);
                    pos.start_col = if off == -1 {
                        0
                    } else {
                        (*rex()).input.offset_from((*rex()).line) as i32 + off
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
                    (*sub).positions.single[idx].start = (*rex()).input.offset(off as isize);
                }
                subs = addstate(l, (*state).out, subs, pim, off_arg);
                if !subs.is_null() {
                    let sub = if syntax {
                        &raw mut (*subs).syntax
                    } else {
                        &raw mut (*subs).normal
                    };
                    if saved_used == -1 {
                        if (*rex()).single.is_null() {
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
                    && (*rex()).zend != 0
                    && if (*rex()).single.is_null() {
                        (*subs).normal.positions.multi[0].end_line >= 0
                    } else {
                        !(*subs).normal.positions.single[0].end.is_null()
                    };
                if preserve {
                    return addstate(l, (*state).out, subs, pim, off_arg);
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
                let mut save_multi = MultiPos::default();
                let mut save_ptr = ptr::null_mut();
                if (*rex()).single.is_null() {
                    save_multi = (*sub).positions.multi[idx];
                    let pos = &mut (*sub).positions.multi[idx];
                    pos.end_line = (*rex()).line_number + i32::from(off == -1);
                    pos.end_col = if off == -1 {
                        0
                    } else {
                        (*rex()).input.offset_from((*rex()).line) as i32 + off
                    };
                } else {
                    save_ptr = (*sub).positions.single[idx].end;
                    (*sub).positions.single[idx].end = (*rex()).input.offset(off as isize);
                }
                subs = addstate(l, (*state).out, subs, pim, off_arg);
                if !subs.is_null() {
                    let sub = if syntax {
                        &raw mut (*subs).syntax
                    } else {
                        &raw mut (*subs).normal
                    };
                    if (*rex()).single.is_null() {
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
fn addstate_here(
    l: *mut StateList,
    state: *mut State,
    subs: *mut Subs,
    pim: *mut Pim,
    ip: *mut i32,
) -> *mut Subs {
    // SAFETY: `l`, `state`, `subs`, optional `pim`, and `ip` belong to the active NFA execution frame.
    unsafe {
        let initial = (*l).n;
        let idx = *ip;
        let r = addstate(l, state, subs, pim, -idx - 10);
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
                if (bytes >> 10) as i64 >= super::maxmem_value() {
                    message(
                        c"E363: Pattern uses more memory than 'maxmempattern'"
                            .as_ptr()
                            .cast(),
                    );
                    return ptr::null_mut();
                }
                let new = alloc(bytes).cast::<Thread>();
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
                free((*l).threads.cast());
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
fn match_backref(sub: &Sub, idx: i32, length: &mut i32) -> i32 {
    // SAFETY: `rex()` and `sub` capture positions refer to live editor-thread buffer lines.
    unsafe {
        if sub.used <= idx {
            *length = 0;
            return 1;
        }
        let idx = idx as usize;
        let mut len;
        let start;
        if (*rex()).single.is_null() {
            let pos = sub.positions.multi[idx];
            if pos.start_line < 0 || pos.end_line < 0 {
                *length = 0;
                return 1;
            }
            if pos.start_line != (*rex()).line_number || pos.end_line != (*rex()).line_number {
                return i32::from(
                    match_with_backref(
                        pos.start_line,
                        pos.start_col,
                        pos.end_line,
                        pos.end_col,
                        length,
                    ) == 4,
                );
            }
            len = pos.end_col - pos.start_col;
            start = (*rex()).line.offset(pos.start_col as isize);
        } else {
            let pos = sub.positions.single[idx];
            if pos.start.is_null() || pos.end.is_null() {
                *length = 0;
                return 1;
            }
            len = pos.end.offset_from(pos.start) as i32;
            start = pos.start;
        }
        if cstrncmp(start, (*rex()).input, &mut len) == 0 {
            *length = len;
            1
        } else {
            0
        }
    }
}
fn match_zref(idx: i32, length: &mut i32) -> i32 {
    cleanup_zsubexpr();
    // SAFETY: `ext_in()` and `rex().input` point to valid C strings for active `\z1`-`\z9` matching.
    unsafe {
        let m = *ext_in();
        if m.is_null() || (*m).matches[idx as usize].is_null() {
            *length = 0;
            return 1;
        }
        let start = (*m).matches[idx as usize];
        let mut len = garray::string_len(start) as i32;
        if cstrncmp(start, (*rex()).input, &mut len) == 0 {
            *length = len;
            1
        } else {
            0
        }
    }
}

pub(super) fn nfa_regtry(prog: *mut NfaProg, col: i32, time: *mut u64, timed_out: *mut i32) -> i32 {
    // SAFETY: `prog` is a live `NfaProg` and `rex()` holds active match state for `col`.
    unsafe {
        (*rex()).input = (*rex()).line.offset(col as isize);
        time_limit_set(time);
        super::timed_out_set(timed_out);
        time_count_reset();
        let mut subs = Subs::default();
        let mut m = Subs::default();
        // Single-line positions and used counts are already zeroed above.
        // Multi-line positions require the distinct -1 sentinel.
        if (*rex()).single.is_null() {
            clear_sub(&mut subs.normal);
            clear_sub(&mut subs.syntax);
            clear_sub(&mut m.normal);
            clear_sub(&mut m.syntax);
        }
        let result = execution::nfa_regmatch(prog, (*prog).start, &mut subs, &mut m);
        if result == 0 || result == -1 {
            return result;
        }
        cleanup_subexpr();
        if (*rex()).single.is_null() {
            let used = subs.normal.used as usize;
            for (i, pos) in subs.normal.positions.multi[..used].iter().enumerate() {
                *(*rex()).startpos.add(i) = Pos {
                    line: pos.start_line,
                    col: pos.start_col,
                };
                *(*rex()).endpos.add(i) = Pos {
                    line: pos.end_line,
                    col: pos.end_col,
                };
            }
            if !(*rex()).multi.is_null() {
                (*(*rex()).multi).col = subs.normal.original_col;
            }
            if (*(*rex()).startpos).line < 0 {
                *(*rex()).startpos = Pos { line: 0, col };
            }
            if (*(*rex()).endpos).line < 0 {
                *(*rex()).endpos = Pos {
                    line: (*rex()).line_number,
                    col: (*rex()).input.offset_from((*rex()).line) as i32,
                };
            } else {
                (*rex()).line_number = (*(*rex()).endpos).line;
            }
        } else {
            let used = subs.normal.used as usize;
            for (i, pos) in subs.normal.positions.single[..used].iter().enumerate() {
                *(*rex()).startp.add(i) = pos.start;
                *(*rex()).endp.add(i) = pos.end;
            }
            if (*(*rex()).startp).is_null() {
                *(*rex()).startp = (*rex()).line.offset(col as isize);
            }
            if (*(*rex()).endp).is_null() {
                *(*rex()).endp = (*rex()).input;
            }
        }
        unref_extmatch(*ext_out());
        *ext_out() = ptr::null_mut();
        if (*prog).zgroups == 1 {
            cleanup_zsubexpr();
            *ext_out() = make_extmatch();
            for i in 1..subs.syntax.used as usize {
                if (*rex()).single.is_null() {
                    let pos = subs.syntax.positions.multi[i];
                    if pos.start_line >= 0
                        && pos.start_line == pos.end_line
                        && pos.end_col >= pos.start_col
                    {
                        let mut line = ptr::null_mut();
                        reg_getline_common(pos.start_line, 1, &mut line, ptr::null_mut());
                        (**ext_out()).matches[i] = duplicate(core::slice::from_raw_parts(
                            line.offset(pos.start_col as isize),
                            (pos.end_col - pos.start_col) as usize,
                        ));
                    }
                } else {
                    let pos = subs.syntax.positions.single[i];
                    if !pos.start.is_null() && !pos.end.is_null() {
                        (**ext_out()).matches[i] = duplicate(core::slice::from_raw_parts(
                            pos.start,
                            pos.end.offset_from(pos.start) as usize,
                        ));
                    }
                }
            }
        }
        1 + (*rex()).line_number
    }
}
#[allow(clippy::too_many_arguments)]
fn recursive_regmatch(
    state: *mut State,
    pim: *mut Pim,
    prog: *mut NfaProg,
    submatch: *mut Subs,
    m: *mut Subs,
    ids: *mut *mut i32,
    ids_len: *mut i32,
) -> i32 {
    // SAFETY: `state`, `pim`, `prog`, `submatch`, `m`, `ids`, and `ids_len` belong to the active NFA match frame.
    unsafe {
        let col = (*rex()).input.offset_from((*rex()).line) as i32;
        let line = (*rex()).line_number;
        let matched = matched_get();
        let listid = (*rex()).listid;
        let saved_end = end_position_get();
        if !pim.is_null() {
            (*rex()).input = if (*rex()).single.is_null() {
                (*rex()).line.offset((*pim).end.pos.col as isize)
            } else {
                (*pim).end.ptr
            };
        }
        let mut end = SaveExpr::default();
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
                if (*rex()).single.is_null() {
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
                }
            } else {
                (*pim).end
            };
            ptr::write(&raw mut end.location, location);
            if (*state).val <= 0 {
                if (*rex()).single.is_null() {
                    (*rex()).line_number -= 1;
                    reg_getline_common(
                        (*rex()).line_number,
                        1,
                        &raw mut (*rex()).line,
                        ptr::null_mut(),
                    );
                    if (*rex()).line.is_null() {
                        (*rex()).line_number += 1;
                        reg_getline_common(
                            (*rex()).line_number,
                            1,
                            &raw mut (*rex()).line,
                            ptr::null_mut(),
                        );
                    }
                }
                (*rex()).input = (*rex()).line;
            } else {
                if (*rex()).single.is_null()
                    && ((*rex()).input.offset_from((*rex()).line) as i32) < (*state).val
                {
                    (*rex()).line_number -= 1;
                    reg_getline_common(
                        (*rex()).line_number,
                        1,
                        &raw mut (*rex()).line,
                        ptr::null_mut(),
                    );
                    if (*rex()).line.is_null() {
                        (*rex()).line_number += 1;
                        reg_getline_common(
                            (*rex()).line_number,
                            1,
                            &raw mut (*rex()).line,
                            ptr::null_mut(),
                        );
                        (*rex()).input = (*rex()).line;
                    } else {
                        let mut len = 0;
                        reg_getline_common((*rex()).line_number, 2, ptr::null_mut(), &mut len);
                        (*rex()).input = (*rex()).line.offset(len as isize);
                    }
                }
                if (*rex()).input.offset_from((*rex()).line) as i32 >= (*state).val {
                    (*rex()).input = (*rex()).input.offset(-((*state).val as isize));
                    (*rex()).input = (*rex()).input.offset(
                        -(super::reovim_regex_head_off((*rex()).line, (*rex()).input) as isize),
                    );
                } else {
                    (*rex()).input = (*rex()).line;
                }
            }
        }
        let restore = nfa_ll_index_get() == 1;
        if restore {
            if (*ids).is_null() || *ids_len < (*prog).states {
                free((*ids).cast());
                *ids = alloc((*prog).states as usize * size_of::<i32>()).cast();
                *ids_len = (*prog).states;
            }
            nfa_save_listids(prog, *ids);
        } else {
            nfa_ll_index_inc();
            (*rex()).listid = (*rex()).listid.max((*rex()).alt_listid);
        }
        end_position_set(endp);
        let result = execution::nfa_regmatch(prog, (*state).out, submatch, m);
        if restore {
            nfa_restore_listids(prog, *ids);
        } else {
            nfa_ll_index_dec();
            (*rex()).alt_listid = (*rex()).listid;
        }
        (*rex()).line_number = line;
        if (*rex()).single.is_null() {
            reg_getline_common(line, 1, &raw mut (*rex()).line, ptr::null_mut());
        }
        (*rex()).input = (*rex()).line.offset(col as isize);
        if result != -1 {
            super::matched_set(matched);
            (*rex()).listid = listid;
        }
        end_position_set(saved_end);
        result
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NfaWidthAction {
    EndInvisible,
    Split,
    Add(i32),
    AddAndSkipCollection(i32),
    SkipInvisible,
    Zero,
    Unknown,
    Literal(i32),
}

#[inline]
const fn classify_nfa_width_op(c: i32) -> NfaWidthAction {
    match c {
        NFA_END_INVISIBLE | NFA_END_INVISIBLE_NEG => NfaWidthAction::EndInvisible,
        NFA_SPLIT => NfaWidthAction::Split,
        NFA_ANY => NfaWidthAction::Add(21),
        NFA_START_COLL | NFA_START_NEG_COLL => NfaWidthAction::AddAndSkipCollection(21),
        NFA_DIGIT | NFA_WHITE | NFA_HEX | NFA_OCTAL => NfaWidthAction::Add(1),
        NFA_IDENT..=NFA_NUPPER_IC | NFA_ANY_COMPOSING => NfaWidthAction::Add(3),
        NFA_START_INVISIBLE
        | NFA_START_INVISIBLE_NEG
        | NFA_START_INVISIBLE_BEFORE
        | NFA_START_INVISIBLE_BEFORE_NEG => NfaWidthAction::SkipInvisible,
        NFA_BACKREF1..=NFA_ZREF9 | NFA_NEWL | NFA_SKIP => NfaWidthAction::Unknown,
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
        | NFA_END_COMPOSING => NfaWidthAction::Zero,
        c if c < 0 => NfaWidthAction::Unknown,
        c => NfaWidthAction::Literal(c),
    }
}

fn nfa_max_width(mut state: Option<&State>, depth: i32) -> i32 {
    if depth > 4 {
        return -1;
    }
    // SAFETY: `State` links (`out`, `out1`) belong to the live `NfaProg`.
    unsafe {
        let mut len = 0i32;
        while let Some(st) = state {
            match classify_nfa_width_op(st.c) {
                NfaWidthAction::EndInvisible => return len,
                NfaWidthAction::Split => {
                    let a = nfa_max_width(st.out.as_ref(), depth + 1);
                    let b = nfa_max_width(st.out1.as_ref(), depth + 1);
                    return if a < 0 || b < 0 {
                        -1
                    } else {
                        len.wrapping_add(a.max(b))
                    };
                }
                NfaWidthAction::Add(delta) => len = len.wrapping_add(delta),
                NfaWidthAction::AddAndSkipCollection(delta) => {
                    len = len.wrapping_add(delta);
                    let Some(out1) = st.out1.as_ref() else {
                        return -1;
                    };
                    if out1.out.is_null() {
                        return -1;
                    }
                    state = out1.out.as_ref();
                    continue;
                }
                NfaWidthAction::SkipInvisible => {
                    state = (*st.out1).out.as_ref();
                    continue;
                }
                NfaWidthAction::Zero => {}
                NfaWidthAction::Unknown => return -1,
                NfaWidthAction::Literal(c) => len = len.wrapping_add(char_bytes(c) as i32),
            }
            state = st.out.as_ref();
        }
        -1
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FailureChanceAction {
    Split,
    FollowOut,
    Score(i32),
}

#[inline]
const fn classify_failure_chance_op(c: i32) -> FailureChanceAction {
    match c {
        NFA_SPLIT => FailureChanceAction::Split,
        NFA_ANY => FailureChanceAction::Score(1),
        NFA_MATCH | NFA_MCLOSE | NFA_ANY_COMPOSING => FailureChanceAction::Score(0),
        NFA_START_INVISIBLE..=NFA_START_PATTERN => FailureChanceAction::Score(5),
        NFA_BOL | NFA_EOL | NFA_BOF | NFA_EOF | NFA_NEWL => FailureChanceAction::Score(99),
        NFA_BOW | NFA_EOW | NFA_LNUM => FailureChanceAction::Score(90),
        NFA_MOPEN..=NFA_ZCLOSE9 | NFA_NOPEN | NFA_NCLOSE => FailureChanceAction::FollowOut,
        NFA_BACKREF1..=NFA_ZREF9 => FailureChanceAction::Score(94),
        NFA_LNUM_GT | NFA_LNUM_LT | NFA_COL_GT | NFA_COL_LT | NFA_VCOL_GT | NFA_VCOL_LT
        | NFA_MARK_GT | NFA_MARK_LT | NFA_VISUAL => FailureChanceAction::Score(85),
        NFA_CURSOR | NFA_COL | NFA_VCOL | NFA_MARK => FailureChanceAction::Score(98),
        NFA_COMPOSING => FailureChanceAction::Score(95),
        c if c > 0 => FailureChanceAction::Score(95),
        _ => FailureChanceAction::Score(50),
    }
}

fn failure_chance(state: Option<&State>, depth: i32) -> i32 {
    let Some(state) = state else {
        return 1;
    };
    if depth > 4 {
        return 1;
    }
    // SAFETY: `State` links (`out`, `out1`) belong to the live `NfaProg`.
    unsafe {
        match classify_failure_chance_op(state.c) {
            FailureChanceAction::Split => {
                if state.out.as_ref().is_some_and(|s| s.c == NFA_SPLIT)
                    || state.out1.as_ref().is_some_and(|s| s.c == NFA_SPLIT)
                {
                    1
                } else {
                    failure_chance(state.out.as_ref(), depth + 1)
                        .min(failure_chance(state.out1.as_ref(), depth + 1))
                }
            }
            FailureChanceAction::FollowOut => failure_chance(state.out.as_ref(), depth + 1),
            FailureChanceAction::Score(score) => score,
        }
    }
}

#[inline]
fn emit(c: i32) {
    postfix_push(c);
}
fn nfa_regconcat() -> i32 {
    let mut first = true;
    loop {
        let c = peekchr();
        match c {
            0 | -132 | -218 | -215 => return 1,
            -166 | -157 | -189 => {
                regflags_or(match c {
                    -166 => 8,
                    -157 => 1,
                    _ => 2,
                });
                skipchr_keepstart();
            }
            -138 | -147 | -179 | -170 => {
                reg_magic_set(match c {
                    -138 => 4,
                    -147 => 3,
                    -179 => 2,
                    _ => 1,
                });
                skipchr_keepstart();
                PARSER_CURSOR.set_curchr(-1);
            }
            _ => {
                if nfa_regpiece() == 0 {
                    return 0;
                }
                if first {
                    first = false;
                } else {
                    emit(NFA_CONCAT);
                }
            }
        }
    }
}
fn nfa_regbranch() -> i32 {
    let mut pos = postfix_len();
    if nfa_regconcat() == 0 {
        return 0;
    }
    while peekchr() == -218 {
        skipchr();
        if pos == postfix_len() {
            emit(NFA_EMPTY);
        }
        emit(NFA_NOPEN);
        emit(NFA_PREV_ATOM_NO_WIDTH);
        pos = postfix_len();
        if nfa_regconcat() == 0 {
            return 0;
        }
        if pos == postfix_len() {
            emit(NFA_EMPTY);
        }
        emit(NFA_CONCAT);
    }
    if pos == postfix_len() {
        emit(NFA_EMPTY);
    }
    1
}
fn compile_error(msg: &core::ffi::CStr) -> i32 {
    // SAFETY: `msg` is a valid CStr and `rc_did_emsg()` is the editor-thread flag.
    unsafe {
        super::message(msg.as_ptr().cast());
        *rc_did_emsg() = true;
    }
    0
}
fn bracket_error(msg: &core::ffi::CStr) -> i32 {
    // SAFETY: `msg` is a valid CStr and `rc_did_emsg()` is the editor-thread flag.
    unsafe {
        crate::spell_affix::semsg_fmt(
            msg.as_ptr().cast(),
            &[crate::spell_affix::FormatArg::Str(
                if reg_magic_get() == 4 { c"" } else { c"\\" }
                    .as_ptr()
                    .cast(),
            )],
        );
        *rc_did_emsg() = true;
    }
    0
}
fn nfa_reg(paren: i32) -> i32 {
    let mut number = 0;
    if paren == 1 {
        if regnpar_get() >= 10 {
            return compile_error(c"E872: (NFA regexp) Too many '('");
        }
        number = regnpar_fetch_inc();
    } else if paren == 2 {
        if regnzpar_get() >= 10 {
            return compile_error(c"E879: (NFA regexp) Too many \\z(");
        }
        number = regnzpar_fetch_inc();
    }
    if nfa_regbranch() == 0 {
        return 0;
    }
    while peekchr() == -132 {
        skipchr();
        if nfa_regbranch() == 0 {
            return 0;
        }
        emit(NFA_OR);
    }
    if paren != 0 && getchr() != -215 {
        return bracket_error(if paren == 3 {
            c"E53: Unmatched %s%%("
        } else {
            c"E54: Unmatched %s("
        });
    } else if paren == 0 && peekchr() != 0 {
        if peekchr() == -215 {
            return bracket_error(c"E55: Unmatched %s)");
        }
        return compile_error(c"E873: (NFA regexp) proper termination error");
    }
    if paren == 1 {
        had_endbrace_set(number as usize);
        emit(NFA_MOPEN + number);
    } else if paren == 2 {
        emit(NFA_ZOPEN + number);
    }
    1
}
fn nfa_postprocess(prog: *mut NfaProg) {
    // SAFETY: `prog` owns `prog.states` initialized trailing `State` nodes.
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
                let directly = if match_follows(next.as_ref(), 0) {
                    true
                } else {
                    let invisible = failure_chance((*state).out.as_ref(), 0);
                    let following = failure_chance(next.as_ref(), 0);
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

/// Pure Safe Rust classifier for ASCII / control NFA character classes.
/// Returns `None` for locale/buffer-dependent classes handled by the editor host.
pub fn check_ascii_nfa_char_class(cls: i32, c: i32) -> Option<bool> {
    Some(match cls {
        NFA_CLASS_ALNUM => (1..128).contains(&c) && (c as u8).is_ascii_alphanumeric(),
        NFA_CLASS_ALPHA => (1..128).contains(&c) && (c as u8).is_ascii_alphabetic(),
        NFA_CLASS_BLANK => matches!(c, 9 | 32),
        NFA_CLASS_CNTRL => (1..=127).contains(&c) && (c < 32 || c == 127),
        NFA_CLASS_DIGIT => (48..=57).contains(&c),
        NFA_CLASS_GRAPH => (33..=126).contains(&c),
        NFA_CLASS_PUNCT => (1..128).contains(&c) && (c as u8).is_ascii_punctuation(),
        NFA_CLASS_SPACE => (9..=13).contains(&c) || c == 32,
        NFA_CLASS_XDIGIT => {
            (48..=57).contains(&c) || (65..=70).contains(&c) || (97..=102).contains(&c)
        }
        NFA_CLASS_TAB => c == 9,
        NFA_CLASS_RETURN => c == 13,
        NFA_CLASS_BACKSPACE => c == 8,
        NFA_CLASS_ESCAPE => c == 27,
        _ => return None,
    })
}

fn check_char_class(cls: i32, c: i32) -> i32 {
    if let Some(ok) = check_ascii_nfa_char_class(cls, c) {
        return i32::from(ok);
    }
    // SAFETY: Locale/buffer-dependent character class queries run on the editor thread.
    unsafe {
        let ok = match cls {
            NFA_CLASS_LOWER => is_lower(c) && c != 170 && c != 186,
            NFA_CLASS_PRINT => is_print(c),
            NFA_CLASS_UPPER => is_upper(c),
            NFA_CLASS_IDENT => is_ident(c),
            NFA_CLASS_KEYWORD => is_word(c),
            NFA_CLASS_FNAME => super::reovim_regex_is_file(c),
            _ => {
                let msg = format!("E877: (NFA regexp) Invalid character class: {}", cls as i64);
                crate::upcalls::reovim_upcall_l0_siemsg_bytes(msg.as_ptr(), msg.len());
                return 0;
            }
        };
        i32::from(ok)
    }
}
mod execution;
/// Pure Safe Rust recognizer for Vim NFA bracket character-class shorthands
/// (e.g., `[0-9]`, `[^0-9]`, `[0-9a-fA-F]`, `[0-9a-zA-Z_]`, with optional `\n`).
pub fn recognize_nfa_char_class_bytes(body: &[u8], extra: i32) -> i32 {
    let mut config = 0u8;
    let mut newline = extra == 1;
    let mut rest = match body {
        [b'^', tail @ ..] => {
            config = 0x80;
            tail
        }
        _ => body,
    };
    while !rest.is_empty() {
        match rest {
            [lo, b'-', hi, tail @ ..] => {
                config |= match (*lo, *hi) {
                    (b'0', b'9') => 2,
                    (b'0', b'7') => 4,
                    (b'a', b'z') => 0x10,
                    (b'a', b'f') => 0x40,
                    (b'A', b'Z') => 8,
                    (b'A', b'F') => 0x20,
                    _ => return 0,
                };
                rest = tail;
            }
            [b'\\', b'n', tail @ ..] => {
                newline = true;
                rest = tail;
            }
            [b'_', tail @ ..] => {
                config |= 1;
                rest = tail;
            }
            [b'\n', tail @ ..] => {
                newline = true;
                rest = tail;
            }
            _ => return 0,
        }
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
fn nfa_regpiece() -> i32 {
    // SAFETY: Error reporting writes to editor-thread message state and `rc_did_emsg()`.
    unsafe {
        let old = save_parse_state();
        let start = postfix_len();
        if nfa_regatom() == 0 {
            return 0;
        }
        let op = peekchr();
        if re_multi_type(op) == 0 {
            return 1;
        }
        skipchr();
        match op + 256 {
            42 => emit(NFA_STAR),
            43 => {
                restore_parse_state(&old);
                PARSER_CURSOR.set_curchr(-1);
                if nfa_regatom() == 0 {
                    return 0;
                }
                emit(NFA_STAR);
                emit(NFA_CONCAT);
                skipchr();
            }
            64 => {
                let count = getdecchrs();
                let mut op = no_Magic(getchr());
                let code = match op {
                    61 => NFA_PREV_ATOM_NO_WIDTH,
                    33 => NFA_PREV_ATOM_NO_WIDTH_NEG,
                    62 => NFA_PREV_ATOM_LIKE_PATTERN,
                    60 => {
                        op = no_Magic(getchr());
                        match op {
                            61 => NFA_PREV_ATOM_JUST_BEFORE,
                            33 => NFA_PREV_ATOM_JUST_BEFORE_NEG,
                            _ => 0,
                        }
                    }
                    _ => 0,
                };
                if code == 0 {
                    let msg = format!("E869: (NFA) Unknown operator '\\@{}'", (op as u8) as char);
                    crate::upcalls::reovim_upcall_l0_semsg_bytes(msg.as_ptr(), msg.len());
                    return 0;
                }
                emit(code);
                if matches!(
                    code,
                    NFA_PREV_ATOM_JUST_BEFORE | NFA_PREV_ATOM_JUST_BEFORE_NEG
                ) {
                    emit(count as i32);
                }
            }
            63 | 61 => emit(NFA_QUEST),
            123 => {
                let minus = peekchr();
                let greedy = minus != 45 && minus != 45 - 256;
                if !greedy {
                    skipchr();
                }
                let mut min = 0;
                let mut max = 0;
                if read_limits(&mut min, &mut max) == 0 {
                    message(
                        c"E870: (NFA regexp) Error reading repetition limits"
                            .as_ptr()
                            .cast(),
                    );
                    *rc_did_emsg() = true;
                    return 0;
                }
                let star = if greedy { NFA_STAR } else { NFA_STAR_NONGREEDY };
                if min == 0 && max == 32767 << 16 {
                    emit(star);
                } else if max == 0 {
                    postfix_truncate(start);
                    emit(NFA_EMPTY);
                    return 1;
                } else {
                    if nfa_flags_get() & 8 != 0
                        && (max > 500 || max > min + 200)
                        && max != 32767 << 16
                        && min < 200
                        && !wants_nfa_get()
                    {
                        return 0;
                    }
                    postfix_truncate(start);
                    let new = save_parse_state();
                    let quest = if greedy {
                        NFA_QUEST
                    } else {
                        NFA_QUEST_NONGREEDY
                    };
                    for i in 0..max {
                        restore_parse_state(&old);
                        let previous = postfix_len();
                        if nfa_regatom() == 0 {
                            return 0;
                        }
                        if i + 1 > min {
                            emit(if max == 32767 << 16 { star } else { quest });
                        }
                        if previous != start {
                            emit(NFA_CONCAT);
                        }
                        if i + 1 > min && max == 32767 << 16 {
                            break;
                        }
                    }
                    restore_parse_state(&new);
                    PARSER_CURSOR.set_curchr(-1);
                }
            }
            _ => {}
        }
        if re_multi_type(peekchr()) != 0 {
            message(
                c"E871: (NFA regexp) Can't have a multi follow a multi"
                    .as_ptr()
                    .cast(),
            );
            *rc_did_emsg() = true;
            return 0;
        }
        1
    }
}

fn nfa_emit_equi_class(c: i32) {
    if let Some(chars) = equivalence::members(c, true) {
        for &code in chars {
            emit(code);
            emit(NFA_CONCAT);
        }
    } else {
        emit(c);
        emit(NFA_CONCAT);
    }
}

#[inline]
pub(super) fn re2post() -> bool {
    if nfa_reg(0) == 0 {
        return false;
    }
    emit(NFA_MOPEN);
    true
}
pub(super) fn nfa_regcomp(expr: *mut u8, flags: i32) -> *mut Prog {
    // SAFETY: Caller passes a valid NUL-terminated pattern `expr` on the main editor thread.
    unsafe {
        if expr.is_null() {
            return ptr::null_mut();
        }
        nfa_flags_set(flags);
        nfa_regcomp_start(expr, flags);
        let mut prog = ptr::null_mut::<NfaProg>();
        let mut postfix = Vec::new();
        'compile: {
            if !re2post() {
                break 'compile;
            }
            postfix = super::postfix_take();
            post2nfa(&postfix, 1);
            let size = offset_of!(NfaProg, state) + size_of::<State>() * nstate_get() as usize;
            prog = alloc(size).cast();
            state_ptr_set(prog.cast::<u8>().add(offset_of!(NfaProg, state)).cast());
            (*prog).in_use = false;
            (*prog).start = post2nfa(&postfix, 0);
            if (*prog).start.is_null() {
                free(prog.cast());
                prog = ptr::null_mut();
                break 'compile;
            }
            (*prog).flags = regflags_get();
            (*prog).engine = nfa_engine().cast_mut();
            (*prog).states = nstate_get();
            (*prog).zend = (*rex()).zend;
            (*prog).backref = (*rex()).backref;
            (*prog).groups = regnpar_get();
            nfa_postprocess(prog);
            (*prog).anchored = nfa_get_reganch((*prog).start.as_ref(), 0);
            (*prog).first = nfa_get_regstart((*prog).start.as_ref(), 0);
            (*prog).first_bytes = if (*prog).first == 0 && (*prog).anchored == 0 {
                let mut mask = 0u128;
                if collect_first_bytes((*prog).start.as_ref(), 0, &mut mask) && mask != 0 {
                    super::FirstByteSet::from_exact_mask(mask)
                } else {
                    super::FirstByteSet::default()
                }
            } else {
                super::FirstByteSet::default()
            };
            (*prog).text = nfa_get_match_text(&*(*prog).start);
            (*prog).zgroups = re_has_z_get();
            let len = garray::string_len(expr);
            (*prog).pattern = alloc(len + 1).cast();
            ptr::copy_nonoverlapping(expr, (*prog).pattern, len + 1);
        }
        super::postfix_return(postfix);
        state_ptr_set(ptr::null_mut());
        prog.cast()
    }
}
/// Collect the exact ASCII first-byte bitmask required by every non-empty path
/// from `start`. Returns `false` if any branch can match empty, newline, non-ASCII,
/// negated/special classes, or exceeds recursion depth.
fn collect_first_bytes(start: Option<&State>, depth: i32, mask: &mut u128) -> bool {
    if depth > 8 {
        return false;
    }
    // SAFETY: `start` and its reachable `out`/`out1` pointers belong to the live `NfaProg`.
    unsafe {
        let mut p = start;
        while let Some(st) = p {
            let c = st.c;
            if super::zero_width(c, false) {
                p = st.out.as_ref();
            } else if c == NFA_SPLIT {
                return collect_first_bytes(st.out.as_ref(), depth + 1, mask)
                    && collect_first_bytes(st.out1.as_ref(), depth + 1, mask);
            } else if c > 0 && c < 128 && c != i32::from(b'\n') {
                *mask |= 1u128 << (c as u32);
                return true;
            } else if c == NFA_START_COLL {
                let mut item = st.out.as_ref();
                let mut any = false;
                while let Some(it) = item {
                    if it.c == NFA_END_COLL {
                        break;
                    }
                    let ic = it.c;
                    if ic == NFA_RANGE_MIN {
                        let low = it.val;
                        item = it.out.as_ref();
                        let Some(hi_item) = item else {
                            return false;
                        };
                        let high = hi_item.val;
                        if !add_ascii_range_to_mask(low, high, mask) {
                            return false;
                        }
                        any = true;
                        item = hi_item.out.as_ref();
                    } else if ic > 0 && ic < 128 && ic != i32::from(b'\n') {
                        *mask |= 1u128 << (ic as u32);
                        any = true;
                        item = it.out.as_ref();
                    } else {
                        return false;
                    }
                }
                return any && item.is_some();
            } else {
                return false;
            }
        }
        false
    }
}

/// Pure Safe Rust helper adding an ASCII range `low..=high` (excluding `\n`) into a 128-bit
/// first-byte bitmask. Returns `false` if the range is invalid or includes `\n` or non-ASCII.
#[inline]
fn add_ascii_range_to_mask(low: i32, high: i32, mask: &mut u128) -> bool {
    if low <= 0 || high >= 128 || low > high || (low..=high).contains(&i32::from(b'\n')) {
        return false;
    }
    for ch in low..=high {
        *mask |= 1u128 << (ch as u32);
    }
    true
}

/// Pure Safe Rust size pass for `post2nfa`: counts the exact number of NFA states needed
/// for a compiled postfix opcode stream (including the terminating match state).
fn count_nfa_states(postfix: &[i32]) -> i32 {
    let mut total = 0i32;
    let mut i = 0usize;
    while i < postfix.len() {
        let op = postfix[i];
        let count = match op {
            NFA_CONCAT | NFA_RANGE => 0,
            NFA_OPT_CHARS => {
                i += 1;
                postfix.get(i).copied().unwrap_or(0)
            }
            NFA_PREV_ATOM_JUST_BEFORE | NFA_PREV_ATOM_JUST_BEFORE_NEG => {
                i += 1;
                2
            }
            NFA_PREV_ATOM_NO_WIDTH | NFA_PREV_ATOM_NO_WIDTH_NEG => 2,
            NFA_PREV_ATOM_LIKE_PATTERN => 4,
            NFA_COMPOSING | NFA_NOPEN => 2,
            NFA_MOPEN..=NFA_MOPEN9 | NFA_ZOPEN..=NFA_ZOPEN9 => 2,
            NFA_BACKREF1..=NFA_BACKREF9 | NFA_ZREF1..=NFA_ZREF9 => 2,
            NFA_LNUM | NFA_LNUM_GT | NFA_LNUM_LT | NFA_VCOL | NFA_VCOL_GT | NFA_VCOL_LT
            | NFA_COL | NFA_COL_GT | NFA_COL_LT | NFA_MARK | NFA_MARK_GT | NFA_MARK_LT => {
                i += 1;
                1
            }
            _ => 1,
        };
        total += count;
        i += 1;
    }
    total + 1
}

fn post2nfa(postfix: &[i32], calculate: i32) -> *mut State {
    // SAFETY: `state_ptr_get()` has capacity for `nstate_get()` states allocated in `nfa_regcomp`.
    unsafe {
        if postfix.is_empty() {
            return ptr::null_mut();
        }
        // The size pass needs no fragment stack or state allocations.
        if calculate != 0 {
            nstate_add(count_nfa_states(postfix));
            return ptr::null_mut();
        }
        let stack_need = nstate_get() as usize + 1;
        let mut stack = super::frag_stack_take(stack_need);
        let result = 'build: {
            macro_rules! pop {
                () => {{
                    match stack.pop() {
                        Some(f) => f,
                        None => {
                            message(c"E874: (NFA) Could not pop the stack!".as_ptr().cast());
                            break 'build ptr::null_mut();
                        }
                    }
                }};
            }
            macro_rules! state {
                ($c:expr,$out:expr,$out1:expr) => {{
                    let s = alloc_state($c, $out, $out1);
                    if s.is_null() {
                        break 'build ptr::null_mut();
                    }
                    s
                }};
            }
            macro_rules! push {
                ($start:expr,$out:expr) => {
                    if stack.len() < stack_need {
                        stack.push(Frag {
                            start: $start,
                            out: $out,
                        });
                    }
                };
            }
            let mut p = postfix.as_ptr();
            let end = p.add(postfix.len());
            while p < end {
                let op = *p;
                match op {
                    NFA_CONCAT => {
                        let e2 = pop!();
                        let e1 = pop!();
                        patch(e1.out, e2.start);
                        push!(e1.start, e2.out);
                    }
                    NFA_OR => {
                        let e2 = pop!();
                        let e1 = pop!();
                        let s = state!(NFA_SPLIT, e1.start, e2.start);
                        push!(s, append(e1.out, e2.out));
                    }
                    NFA_STAR | NFA_STAR_NONGREEDY | NFA_QUEST | NFA_QUEST_NONGREEDY => {
                        let e = pop!();
                        let greedy = op == NFA_STAR || op == NFA_QUEST;
                        let s = state!(
                            NFA_SPLIT,
                            if greedy { e.start } else { ptr::null_mut() },
                            if greedy { ptr::null_mut() } else { e.start }
                        );
                        let out = list1(if greedy {
                            ptr::addr_of_mut!((*s).out1)
                        } else {
                            ptr::addr_of_mut!((*s).out)
                        });
                        if op == NFA_STAR || op == NFA_STAR_NONGREEDY {
                            patch(e.out, s);
                            push!(s, out);
                        } else {
                            push!(s, append(e.out, out));
                        }
                    }
                    NFA_END_COLL | NFA_END_NEG_COLL => {
                        let e = pop!();
                        let s = state!(NFA_END_COLL, ptr::null_mut(), ptr::null_mut());
                        patch(e.out, s);
                        (*e.start).out1 = s;
                        push!(e.start, list1(ptr::addr_of_mut!((*s).out)));
                    }
                    NFA_RANGE => {
                        let e2 = pop!();
                        let e1 = pop!();
                        (*e2.start).val = (*e2.start).c;
                        (*e2.start).c = NFA_RANGE_MAX;
                        (*e1.start).val = (*e1.start).c;
                        (*e1.start).c = NFA_RANGE_MIN;
                        patch(e1.out, e2.start);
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
                            patch(e.out, previous);
                            append(first.out, list1(ptr::addr_of_mut!((*s).out1)));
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
                            patch(e.out, zend);
                            push!(s, list1(ptr::addr_of_mut!((*skip).out)));
                        } else {
                            patch(e.out, end);
                            push!(s, list1(ptr::addr_of_mut!((*end).out)));
                            if before {
                                if count <= 0 {
                                    count = nfa_max_width(e.start.as_ref(), 0);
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
                        if stack.is_empty() {
                            let s = state!(op, ptr::null_mut(), ptr::null_mut());
                            let end = state!(close, ptr::null_mut(), ptr::null_mut());
                            patch(list1(ptr::addr_of_mut!((*s).out)), end);
                            push!(s, list1(ptr::addr_of_mut!((*end).out)));
                        } else {
                            let e = pop!();
                            let s = state!(op, e.start, ptr::null_mut());
                            let end = state!(close, ptr::null_mut(), ptr::null_mut());
                            patch(e.out, end);
                            if op == NFA_COMPOSING {
                                patch(list1(ptr::addr_of_mut!((*s).out1)), end);
                            }
                            push!(s, list1(ptr::addr_of_mut!((*end).out)));
                        }
                    }
                    NFA_BACKREF1..=NFA_BACKREF9 | NFA_ZREF1..=NFA_ZREF9 => {
                        let s = state!(op, ptr::null_mut(), ptr::null_mut());
                        let skip = state!(NFA_SKIP, ptr::null_mut(), ptr::null_mut());
                        patch(list1(ptr::addr_of_mut!((*s).out)), skip);
                        push!(s, list1(ptr::addr_of_mut!((*skip).out)));
                    }
                    NFA_LNUM | NFA_LNUM_GT | NFA_LNUM_LT | NFA_VCOL | NFA_VCOL_GT | NFA_VCOL_LT
                    | NFA_COL | NFA_COL_GT | NFA_COL_LT | NFA_MARK | NFA_MARK_GT | NFA_MARK_LT => {
                        p = p.add(1);
                        let s = state!(op, ptr::null_mut(), ptr::null_mut());
                        (*s).val = *p;
                        push!(s, list1(ptr::addr_of_mut!((*s).out)));
                    }
                    _ => {
                        let s = state!(op, ptr::null_mut(), ptr::null_mut());
                        push!(s, list1(ptr::addr_of_mut!((*s).out)));
                    }
                }
                p = p.add(1);
            }
            let e = pop!();
            if !stack.is_empty() {
                compile_error(c"E875: (NFA regexp) (While converting from postfix to NFA),too many states left on stack");
                break 'build ptr::null_mut();
            }
            if istate_get() >= nstate_get() {
                compile_error(c"E876: (NFA regexp) Not enough space to store the whole NFA ");
                break 'build ptr::null_mut();
            }
            let matched = state_ptr_get().add(istate_fetch_inc() as usize);
            (*matched).c = NFA_MATCH;
            (*matched).out = ptr::null_mut();
            (*matched).out1 = ptr::null_mut();
            (*matched).id = 0;
            patch(e.out, matched);
            e.start
        };
        super::frag_stack_return(stack);
        result
    }
}

fn atom_diagnostic(kind: i32, c: i32, set_error: bool) -> i32 {
    // SAFETY: Diagnostic message bytes are valid UTF-8 and `rc_did_emsg()` is editor-thread state.
    unsafe {
        if let Some((is_internal, msg)) = super::format_regex_bt_error(kind, false, c) {
            if is_internal {
                crate::upcalls::reovim_upcall_l0_siemsg_bytes(msg.as_ptr(), msg.len());
            } else {
                crate::upcalls::reovim_upcall_l0_semsg_bytes(msg.as_ptr(), msg.len());
            }
        }
        if set_error {
            *rc_did_emsg() = true;
        }
        0
    }
}
fn literal_atom(mut c: i32, start: *mut u8) -> i32 {
    // SAFETY: `start` points into the active NUL-terminated NFA parse buffer.
    unsafe {
        let len = cluster(start);
        if char_bytes(c) != len || legacy_composing(c) {
            let mut offset = 0;
            loop {
                emit(c);
                if offset > 0 {
                    emit(NFA_CONCAT);
                }
                offset += char_bytes(c);
                if offset >= len {
                    break;
                }
                c = utf8::reovim_utf_ptr2char(start.add(offset));
            }
            emit(NFA_COMPOSING);
            regparse_set(start.add(len));
        } else {
            emit(no_Magic(c));
        }
        1
    }
}
fn nfa_regatom() -> i32 {
    // SAFETY: `regparse_get()`, `had_eol()`, `extmatch_flags()`, and `rex()` hold editor-thread state.
    unsafe {
        let mut old = regparse_get();
        let saved_start = PARSER_CURSOR.prev_at_start();
        let mut c = getchr();
        let underscore = c == 95 - 256;
        if underscore {
            c = no_Magic(getchr());
            if c == 0 {
                return compile_error(c"E865: (NFA) Regexp end encountered prematurely");
            }
            if c == 94 {
                emit(NFA_BOL);
                return 1;
            }
            if c == 36 {
                emit(NFA_EOL);
                *had_eol() = 1;
                return 1;
            }
            if c == 91 {
                return collection_atom(c, old, 31);
            }
        }
        let chars = b".iIkKfFpPsSdDxXoOwWhHaAlLuU";
        if underscore || (c < 0 && chars.contains(&(no_Magic(c) as u8))) {
            let Some(index) = chars.iter().position(|&v| i32::from(v) == no_Magic(c)) else {
                return atom_diagnostic(13, c, true);
            };
            if c == 46 - 256 && iscomposing(peekchr()) {
                old = regparse_get();
                c = getchr();
                return literal_atom(c, old);
            }
            let codes = [
                NFA_ANY, NFA_IDENT, NFA_SIDENT, NFA_KWORD, NFA_SKWORD, NFA_FNAME, NFA_SFNAME,
                NFA_PRINT, NFA_SPRINT, NFA_WHITE, NFA_NWHITE, NFA_DIGIT, NFA_NDIGIT, NFA_HEX,
                NFA_NHEX, NFA_OCTAL, NFA_NOCTAL, NFA_WORD, NFA_NWORD, NFA_HEAD, NFA_NHEAD,
                NFA_ALPHA, NFA_NALPHA, NFA_LOWER, NFA_NLOWER, NFA_UPPER, NFA_NUPPER,
            ];
            emit(codes[index]);
            if underscore {
                emit(NFA_NEWL);
                emit(NFA_OR);
                regflags_or(4);
            }
            return 1;
        }
        match c {
            0 => {
                return compile_error(c"E865: (NFA) Regexp end encountered prematurely");
            }
            -162 => emit(NFA_BOL),
            -220 => {
                emit(NFA_EOL);
                *had_eol() = 1;
            }
            -196 => emit(NFA_BOW),
            -194 => emit(NFA_EOW),
            -146 => {
                if reg_string_get() != 0 {
                    emit(10);
                } else {
                    emit(NFA_NEWL);
                    regflags_or(4);
                }
            }
            -216 => {
                if nfa_reg(1) == 0 {
                    return 0;
                }
            }
            -132 | -218 | -215 | -195 | -193 | -213 | -192 | -214 | -133 => {
                return atom_diagnostic(14, no_Magic(c), false);
            }
            -130 => {
                uses_prev_sub_set(true);
                let ok = with_previous_sub(|prev| {
                    let Some(bytes) = prev else {
                        return false;
                    };
                    let mut pos = 0usize;
                    while pos < bytes.len() {
                        let (char_len, ch) = utf8::decode_with_length_slice(&bytes[pos..]);
                        emit(ch);
                        if pos != 0 {
                            emit(NFA_CONCAT);
                        }
                        pos += char_len.max(1);
                    }
                    true
                });
                if !ok {
                    message(
                        c"E33: No previous substitute regular expression"
                            .as_ptr()
                            .cast(),
                    );
                    return 0;
                }
                emit(NFA_NOPEN);
            }
            -207..=-199 => {
                let number = no_Magic(c) - 49;
                if seen_endbrace(number + 1) == 0 {
                    return 0;
                }
                emit(NFA_BACKREF1 + number);
                (*rex()).backref = 1;
            }
            -134 => {
                c = no_Magic(getchr());
                match c {
                    115 | 101 => {
                        emit(if c == 115 { NFA_ZSTART } else { NFA_ZEND });
                        if c == 101 {
                            (*rex()).zend = 1;
                        }
                        let name = if c == 115 { c"\\zs" } else { c"\\ze" };
                        if !re_mult_next(name) {
                            return 0;
                        }
                    }
                    49..=57 => {
                        if *extmatch_flags() & 2 == 0 {
                            return compile_error(c"E67: \\z1 - \\z9 not allowed here");
                        }
                        emit(NFA_ZREF1 + c - 49);
                        re_has_z_set(2);
                    }
                    40 => {
                        if *extmatch_flags() != 1 {
                            return compile_error(c"E66: \\z( not allowed here");
                        }
                        if nfa_reg(2) == 0 {
                            return 0;
                        }
                        re_has_z_set(1);
                    }
                    _ => return atom_diagnostic(15, no_Magic(c), false),
                }
            }
            -219 => return percent_atom(saved_start),
            -165 => return collection_atom(c, old, 0),
            _ => return literal_atom(c, old),
        }
        1
    }
}
fn percent_atom(saved_start: i32) -> i32 {
    // SAFETY: `regparse_get()` and window cursor upcalls rely on editor-thread regex state.
    unsafe {
        let mut c = no_Magic(getchr());
        match c {
            40 => {
                if nfa_reg(3) == 0 {
                    return 0;
                }
                emit(NFA_NOPEN);
            }
            100 | 111 | 120 | 117 | 85 => {
                let value = match c {
                    100 => getdecchrs(),
                    111 => getoctchrs(),
                    120 => gethexchrs(2),
                    117 => gethexchrs(4),
                    _ => gethexchrs(8),
                };
                if value < 0 || value > i64::from(i32::MAX) {
                    return bracket_error(c"E678: Invalid character after %s%%[dxouU]");
                }
                emit(if value == 0 { 10 } else { value as i32 });
            }
            94 => emit(NFA_BOF),
            36 => emit(NFA_EOF),
            35 => {
                let p = regparse_get();
                if *p == 61 && (48..=50).contains(&*p.add(1)) {
                    return atom_diagnostic(10, i32::from(*p.add(1)), false);
                }
                emit(NFA_CURSOR);
            }
            86 => emit(NFA_VISUAL),
            67 => emit(NFA_ANY_COMPOSING),
            91 => {
                let mut number = 0;
                while peekchr() != 93 {
                    if peekchr() == 0 {
                        return bracket_error(c"E69: Missing ] after %s%%[");
                    }
                    if nfa_regatom() == 0 {
                        return 0;
                    }
                    number += 1;
                }
                getchr();
                if number == 0 {
                    return bracket_error(c"E70: Empty %s%%[]");
                }
                emit(NFA_OPT_CHARS);
                emit(number);
                emit(NFA_NOPEN);
            }
            _ => {
                let cmp = c;
                let mut number = 0i64;
                let mut current = false;
                let mut digit = false;
                if matches!(c, 60 | 62) {
                    c = getchr();
                }
                if no_Magic(c) == 46 {
                    current = true;
                    c = getchr();
                }
                while (48..=57).contains(&c) {
                    if current {
                        return atom_diagnostic(11, no_Magic(c), false);
                    }
                    if number > (i64::from(i32::MAX) - (i64::from(c) - 48)) / 10 {
                        message(c"E951: \\% value too large".as_ptr().cast());
                        return 0;
                    }
                    number = number * 10 + i64::from(c) - 48;
                    c = getchr();
                    digit = true;
                }
                if matches!(c, 108 | 99 | 118) {
                    if !current && !digit {
                        return atom_diagnostic(16, no_Magic(c), false);
                    }
                    let mut limit = i32::MAX;
                    let w = *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                        .cast::<*mut core::ffi::c_void>();
                    let cursor = w
                        .cast::<u8>()
                        .add(window_cursor())
                        .cast::<super::Position>();
                    let (eq, lt, gt) = match c {
                        108 => {
                            if current {
                                number = i64::from((*cursor).line);
                            }
                            if saved_start != 0 {
                                PARSER_CURSOR.set_at_start(1);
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
                    emit(if cmp == 60 {
                        lt
                    } else if cmp == 62 {
                        gt
                    } else {
                        eq
                    });
                    if number >= i64::from(limit) {
                        message(c"E951: \\% value too large".as_ptr().cast());
                        return 0;
                    }
                    emit(number as i32);
                } else if no_Magic(c) == 39 && number == 0 {
                    emit(if cmp == 60 {
                        NFA_MARK_LT
                    } else if cmp == 62 {
                        NFA_MARK_GT
                    } else {
                        NFA_MARK
                    });
                    let mark = getchr();
                    emit(mark);
                } else {
                    return atom_diagnostic(17, no_Magic(c), false);
                }
            }
        }
        1
    }
}
fn collection_atom(c: i32, old: *mut u8, mut extra: i32) -> i32 {
    // SAFETY: `old` and `regparse_get()` point into the active NUL-terminated NFA parse buffer.
    unsafe {
        let end = skip_anyof(regparse_get());
        if *end != 93 {
            if reg_strict_get() != 0 {
                return compile_error(c"E769: Missing ] after %s[");
            }
            return literal_atom(c, old);
        }
        let start = regparse_get().cast_const();
        let recognized = if start <= end {
            let body = core::slice::from_raw_parts(start, end.offset_from(start) as usize);
            recognize_nfa_char_class_bytes(body, i32::from(extra == 31))
        } else {
            0
        };
        if recognized != 0 {
            if (NFA_ANY + 31..=NFA_NUPPER_IC + 31).contains(&recognized) {
                emit(recognized - 31);
                emit(NFA_NEWL);
                emit(NFA_OR);
            } else {
                emit(recognized);
            }
            regparse_set(end.add(cluster(end)));
            return 1;
        }
        let negated = *regparse_get() == 94;
        if negated {
            let p = regparse_get();
            regparse_set(p.add(cluster(p)));
            emit(NFA_START_NEG_COLL);
        } else {
            emit(NFA_START_COLL);
        }
        let mut start = -1;
        if *regparse_get() == 45 {
            start = 45;
            emit(start);
            emit(NFA_CONCAT);
            let p = regparse_get();
            regparse_set(p.add(cluster(p)));
        }
        let mut range = false;
        while regparse_get() < end {
            let previous = start;
            start = -1;
            let mut endpoint = false;
            let mut collated = false;
            if *regparse_get() == 91 {
                let class = regparse_with_mut(|rp| get_char_class(rp));
                let mut equivalent = 0;
                let mut element = 0;
                if class == 99 {
                    equivalent = regparse_with_mut(|rp| get_equi_class(rp));
                    if equivalent == 0 {
                        element = regparse_with_mut(|rp| get_coll_element(rp));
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
                        wants_nfa_set(true);
                    }
                    emit(codes[class as usize]);
                    emit(NFA_CONCAT);
                    continue;
                }
                if equivalent != 0 {
                    nfa_emit_equi_class(equivalent);
                    continue;
                }
                if element != 0 {
                    start = element;
                }
            }
            if *regparse_get() == 45 && previous != -1 {
                range = true;
                start = previous;
                let p = regparse_get();
                regparse_set(p.add(cluster(p)));
                continue;
            }
            let p = regparse_get();
            if *p == 92
                && p.add(1) <= end
                && (b"]^-n\\".contains(&*p.add(1))
                    || (reg_cpo_lit_get() == 0 && b"nrtebdoxuU".contains(&*p.add(1))))
            {
                regparse_set(p.add(cluster(p)));
                let cur = regparse_get();
                match *cur {
                    110 => {
                        start = if reg_string_get() != 0 || range || *cur.add(1) == 45 {
                            10
                        } else {
                            NFA_NEWL
                        }
                    }
                    100 | 111 | 120 | 117 | 85 => {
                        start = coll_get_char();
                        if start == i32::MAX {
                            return compile_error(
                                c"E1541: Value too large, max Unicode codepoint is U+10FFFF",
                            );
                        }
                        collated = true;
                        let p = regparse_get().sub(1);
                        regparse_set(p.sub(super::reovim_regex_head_off(old, p) as usize));
                    }
                    _ => start = backslash_trans(i32::from(*cur)),
                }
            }
            if start == -1 {
                start = utf8::reovim_utf_ptr2char(regparse_get());
            }
            if range {
                let last = start;
                endpoint = true;
                start = previous;
                if start > last {
                    return compile_error(c"E944: Reverse range in character class");
                }
                if last > start + 2 {
                    if start == 0 {
                        emit(1);
                    } else {
                        postfix_pop();
                    }
                    emit(last);
                    emit(NFA_RANGE);
                    emit(NFA_CONCAT);
                } else {
                    for code in start + 1..=last {
                        emit(code);
                        emit(NFA_CONCAT);
                    }
                }
                range = false;
                start = -1;
            } else if start == NFA_NEWL {
                if !negated {
                    extra = 31;
                }
            } else if collated && start == 0 {
                emit(10);
                emit(NFA_CONCAT);
            } else {
                emit(start);
                let cur = regparse_get();
                if utf8::reovim_utf_ptr2len(cur) as usize == cluster(cur) {
                    emit(NFA_CONCAT);
                }
            }
            let p = regparse_get();
            let base = utf8::reovim_utf_ptr2len(p) as usize;
            let length = cluster(p);
            if !endpoint && base != length {
                let mut offset = base;
                loop {
                    let code = utf8::reovim_utf_ptr2char(p.add(offset));
                    emit(if code == 0 { 1 } else { code });
                    emit(NFA_CONCAT);
                    offset += char_bytes(code);
                    if offset >= length {
                        break;
                    }
                }
                emit(NFA_COMPOSING);
                emit(NFA_CONCAT);
            }
            let p = regparse_get();
            regparse_set(p.add(cluster(p)));
        }
        let p = regparse_get().sub(1);
        regparse_set(p.sub(super::reovim_regex_head_off(old, p) as usize));
        if *regparse_get() == 45 {
            emit(45);
            emit(NFA_CONCAT);
        }
        regparse_set(end.add(cluster(end)));
        emit(if negated {
            NFA_END_NEG_COLL
        } else {
            NFA_END_COLL
        });
        if extra == 31 {
            emit(if reg_string_get() != 0 { 10 } else { NFA_NEWL });
            emit(NFA_OR);
        }
        1
    }
}

#[cfg(test)]
mod nfa_char_class_tests {
    use super::*;

    #[test]
    fn recognize_nfa_char_class_matches_vim_bracket_classes() {
        assert_eq!(recognize_nfa_char_class_bytes(b"0-9", 0), NFA_DIGIT);
        assert_eq!(recognize_nfa_char_class_bytes(b"^0-9", 0), NFA_NDIGIT);
        assert_eq!(recognize_nfa_char_class_bytes(b"0-9a-fA-F", 0), NFA_HEX);
        assert_eq!(recognize_nfa_char_class_bytes(b"^0-9a-fA-F", 0), NFA_NHEX);
        assert_eq!(recognize_nfa_char_class_bytes(b"0-7", 0), NFA_OCTAL);
        assert_eq!(recognize_nfa_char_class_bytes(b"0-9a-zA-Z_", 0), NFA_WORD);
        assert_eq!(recognize_nfa_char_class_bytes(b"a-zA-Z_", 0), NFA_HEAD);
        assert_eq!(recognize_nfa_char_class_bytes(b"a-zA-Z", 0), NFA_ALPHA);
        assert_eq!(recognize_nfa_char_class_bytes(b"a-z", 0), NFA_LOWER_IC);
        assert_eq!(recognize_nfa_char_class_bytes(b"A-Z", 0), NFA_UPPER_IC);
        assert_eq!(recognize_nfa_char_class_bytes(b"0-9\\n", 0), 31 + NFA_DIGIT);
        assert_eq!(recognize_nfa_char_class_bytes(b"0-9", 1), 31 + NFA_DIGIT);
        assert_eq!(recognize_nfa_char_class_bytes(b"a-g", 0), 0);
        assert_eq!(recognize_nfa_char_class_bytes(b"", 0), 0);

        assert_eq!(
            check_ascii_nfa_char_class(NFA_CLASS_ALNUM, i32::from(b'a')),
            Some(true)
        );
        assert_eq!(
            check_ascii_nfa_char_class(NFA_CLASS_ALNUM, i32::from(b'!')),
            Some(false)
        );
        assert_eq!(
            check_ascii_nfa_char_class(NFA_CLASS_XDIGIT, i32::from(b'F')),
            Some(true)
        );
        assert_eq!(
            check_ascii_nfa_char_class(NFA_CLASS_XDIGIT, i32::from(b'G')),
            Some(false)
        );
        assert_eq!(check_ascii_nfa_char_class(NFA_CLASS_BLANK, 9), Some(true));
        assert_eq!(check_ascii_nfa_char_class(NFA_CLASS_CNTRL, 127), Some(true));
        assert_eq!(check_ascii_nfa_char_class(NFA_CLASS_ESCAPE, 27), Some(true));
        assert_eq!(
            check_ascii_nfa_char_class(NFA_CLASS_KEYWORD, i32::from(b'a')),
            None
        );
    }

    #[test]
    fn multi_pos_and_line_pos_equal_handle_sentinels_and_backrefs() {
        let m1 = MultiPos {
            start_line: 1,
            start_col: 2,
            end_line: 1,
            end_col: 5,
        };
        let m1_diff_end = MultiPos {
            start_line: 1,
            start_col: 2,
            end_line: 1,
            end_col: 6,
        };
        let m_unset = MultiPos {
            start_line: -1,
            start_col: 99,
            end_line: -1,
            end_col: 99,
        };
        assert!(multi_pos_equal(&[m1], &[m1, m_unset], true));
        assert!(multi_pos_equal(&[m1], &[m1_diff_end], false));
        assert!(!multi_pos_equal(&[m1], &[m1_diff_end], true));
        assert!(!multi_pos_equal(&[m1], &[m1, m1], false));

        let mut buf = *b"ab";
        let p0 = buf.as_mut_ptr();
        let p1 = p0.wrapping_add(1);
        let l1 = LinePos { start: p0, end: p1 };
        let l1_diff_end = LinePos { start: p0, end: p0 };
        let l_unset = LinePos {
            start: core::ptr::null_mut(),
            end: core::ptr::null_mut(),
        };
        assert!(line_pos_equal(&[l1], &[l1, l_unset], true));
        assert!(line_pos_equal(&[l1], &[l1_diff_end], false));
        assert!(!line_pos_equal(&[l1], &[l1_diff_end], true));
        assert!(!line_pos_equal(&[l1], &[l1, l1], false));
    }

    #[test]
    fn classify_match_follows_and_failure_chance_ops() {
        assert_eq!(
            classify_match_follows_op(NFA_MATCH),
            MatchFollowsAction::Accept
        );
        assert_eq!(
            classify_match_follows_op(NFA_SPLIT),
            MatchFollowsAction::Split
        );
        assert_eq!(
            classify_match_follows_op(NFA_START_INVISIBLE),
            MatchFollowsAction::SkipInvisible
        );
        assert_eq!(
            classify_match_follows_op(i32::from(b'a')),
            MatchFollowsAction::Reject
        );
        assert_eq!(
            classify_match_follows_op(NFA_BOL),
            MatchFollowsAction::FollowOut
        );

        assert_eq!(
            classify_failure_chance_op(NFA_SPLIT),
            FailureChanceAction::Split
        );
        assert_eq!(
            classify_failure_chance_op(NFA_MOPEN),
            FailureChanceAction::FollowOut
        );
        assert_eq!(
            classify_failure_chance_op(NFA_BOL),
            FailureChanceAction::Score(99)
        );
        assert_eq!(
            classify_failure_chance_op(i32::from(b'x')),
            FailureChanceAction::Score(95)
        );
        assert_eq!(
            classify_failure_chance_op(NFA_MATCH),
            FailureChanceAction::Score(0)
        );
    }

    #[test]
    fn count_nfa_states_and_ascii_range_mask_match_post2nfa_contract() {
        assert_eq!(count_nfa_states(&[]), 1);
        assert_eq!(
            count_nfa_states(&[i32::from(b'a'), i32::from(b'b'), NFA_CONCAT]),
            3
        );
        assert_eq!(count_nfa_states(&[NFA_OPT_CHARS, 5]), 6);
        assert_eq!(count_nfa_states(&[NFA_PREV_ATOM_JUST_BEFORE, 12]), 3);
        assert_eq!(count_nfa_states(&[NFA_PREV_ATOM_LIKE_PATTERN]), 5);
        assert_eq!(count_nfa_states(&[NFA_LNUM, 42]), 2);

        let mut mask = 0u128;
        assert!(add_ascii_range_to_mask(
            i32::from(b'a'),
            i32::from(b'c'),
            &mut mask
        ));
        assert_eq!(mask, (1u128 << b'a') | (1u128 << b'b') | (1u128 << b'c'));
        assert!(!add_ascii_range_to_mask(1, 20, &mut mask));
        assert!(!add_ascii_range_to_mask(0, 5, &mut mask));
        assert!(!add_ascii_range_to_mask(
            b'z' as i32,
            b'a' as i32,
            &mut mask
        ));
    }

    #[test]
    fn classify_nfa_width_op_covers_all_categories() {
        assert_eq!(
            classify_nfa_width_op(NFA_END_INVISIBLE),
            NfaWidthAction::EndInvisible
        );
        assert_eq!(classify_nfa_width_op(NFA_SPLIT), NfaWidthAction::Split);
        assert_eq!(classify_nfa_width_op(NFA_ANY), NfaWidthAction::Add(21));
        assert_eq!(
            classify_nfa_width_op(NFA_START_COLL),
            NfaWidthAction::AddAndSkipCollection(21)
        );
        assert_eq!(classify_nfa_width_op(NFA_DIGIT), NfaWidthAction::Add(1));
        assert_eq!(classify_nfa_width_op(NFA_IDENT), NfaWidthAction::Add(3));
        assert_eq!(
            classify_nfa_width_op(NFA_START_INVISIBLE),
            NfaWidthAction::SkipInvisible
        );
        assert_eq!(classify_nfa_width_op(NFA_NEWL), NfaWidthAction::Unknown);
        assert_eq!(classify_nfa_width_op(NFA_BOL), NfaWidthAction::Zero);
        assert_eq!(
            classify_nfa_width_op(i32::from(b'x')),
            NfaWidthAction::Literal(i32::from(b'x'))
        );
    }
}
