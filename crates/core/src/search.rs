//! Search statistics control; pattern matching and ownership stay with Neovim.
use std::ffi::{c_int, c_void};

#[repr(C)]
#[derive(Default, Debug, PartialEq)]
pub struct SearchCount {
    pub count: c_int,
    pub current: c_int,
    pub incomplete: c_int,
    pub exact: bool,
    pub done: bool,
}

fn count_matches(
    state: &mut SearchCount,
    maxcount: c_int,
    mut next: impl FnMut() -> Option<(bool, bool)>,
    mut expired: impl FnMut() -> bool,
    mut poll: impl FnMut(),
    mut interrupted: impl FnMut() -> bool,
) {
    while !interrupted() {
        let Some((before_cursor, contains_cursor)) = next() else {
            break;
        };
        state.done = true;
        if expired() {
            state.incomplete = 1;
            break;
        }
        state.count += 1;
        if before_cursor {
            state.current = state.count;
            state.exact |= contains_cursor;
        }
        poll();
        if maxcount > 0 && state.count > maxcount {
            state.incomplete = 2;
            break;
        }
    }
    if interrupted() {
        state.current = -1;
    }
}

/// Count matches using the host's matching, clock and input callbacks.
///
/// # Safety
/// `state` must be uniquely writable. All callbacks must be valid for `context`
/// throughout the call and must not unwind or retain the output pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_search_count(
    state: *mut SearchCount,
    maxcount: c_int,
    context: *mut c_void,
    next: unsafe extern "C" fn(*mut c_void, *mut bool, *mut bool) -> bool,
    expired: unsafe extern "C" fn(*mut c_void) -> bool,
    poll: unsafe extern "C" fn(*mut c_void),
    interrupted: unsafe extern "C" fn(*mut c_void) -> bool,
) {
    // SAFETY: the host owns the context and guarantees all callback contracts.
    unsafe {
        count_matches(
            &mut *state,
            maxcount,
            || {
                let (mut before, mut contains) = (false, false);
                next(context, &mut before, &mut contains).then_some((before, contains))
            },
            || expired(context),
            || poll(context),
            || interrupted(context),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn counts_and_preserves_cursor_and_seeded_state() {
        let mut matches = [(true, false), (true, true), (false, false)].into_iter();
        let mut state = SearchCount {
            count: 4,
            ..Default::default()
        };
        count_matches(&mut state, 0, || matches.next(), || false, || {}, || false);
        assert_eq!(
            state,
            SearchCount {
                count: 7,
                current: 6,
                exact: true,
                done: true,
                incomplete: 0
            }
        );
    }

    #[test]
    fn limit_counts_one_extra_and_timeout_does_not_count_match() {
        let mut state = SearchCount::default();
        count_matches(
            &mut state,
            2,
            || Some((true, false)),
            || false,
            || {},
            || false,
        );
        assert_eq!((state.count, state.current, state.incomplete), (3, 3, 2));
        let mut state = SearchCount::default();
        count_matches(
            &mut state,
            0,
            || Some((true, true)),
            || true,
            || panic!("must not poll"),
            || false,
        );
        assert_eq!(
            state,
            SearchCount {
                incomplete: 1,
                done: true,
                ..Default::default()
            }
        );
    }

    #[test]
    fn interruption_after_poll_still_applies_limit_and_abort() {
        let interrupted = Cell::new(false);
        let mut state = SearchCount {
            count: 1,
            ..Default::default()
        };
        count_matches(
            &mut state,
            1,
            || Some((true, true)),
            || false,
            || interrupted.set(true),
            || interrupted.get(),
        );
        assert_eq!((state.count, state.current, state.incomplete), (2, -1, 2));
        let mut state = SearchCount::default();
        count_matches(
            &mut state,
            0,
            || panic!("must not search"),
            || false,
            || {},
            || true,
        );
        assert_eq!(state.current, -1);
        assert!(!state.done);
    }

    #[test]
    fn no_matches_leave_existing_statistics() {
        let mut state = SearchCount {
            count: 5,
            current: 2,
            ..Default::default()
        };
        count_matches(
            &mut state,
            0,
            || None,
            || panic!("must not check time"),
            || {},
            || false,
        );
        assert_eq!(state.count, 5);
        assert!(!state.done);
    }
}

pub mod patterns;
