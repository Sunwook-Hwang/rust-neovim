//! Terminal/UI/filetype triggers retain their independent reentrancy and saved-state rules.
use super::{dispatch, field, retired};
use crate::value::event::EventScope;
use core::{
    ffi::{CStr, c_void},
    sync::atomic::{AtomicBool, AtomicI32, Ordering},
};
use reovim_base::autocmd_event::{AutoEvent, AutoText};
use reovim_base::buffer_store::BufferNumber;
use reovim_base::typed_refs::{LiveBuffer, buf};

/// Safe RAII guard for boolean reentrancy flags (`UI_RECURSIVE`, `FOCUS_RECURSIVE`).
/// Resets the flag on drop even if a callback unwinds.
struct BoolRecursionGuard<'a> {
    flag: &'a AtomicBool,
}

impl<'a> BoolRecursionGuard<'a> {
    fn try_enter(flag: &'a AtomicBool) -> Option<Self> {
        if flag.load(Ordering::Relaxed) {
            return None;
        }
        flag.store(true, Ordering::Relaxed);
        Some(Self { flag })
    }
}

impl Drop for BoolRecursionGuard<'_> {
    fn drop(&mut self) {
        self.flag.store(false, Ordering::Relaxed);
    }
}

/// Safe RAII guard for integer recursion depth counters (`FILETYPE_RECURSIVE`).
struct DepthGuard<'a> {
    counter: &'a AtomicI32,
    depth: i32,
}

impl<'a> DepthGuard<'a> {
    fn enter(counter: &'a AtomicI32) -> Self {
        let depth = counter.fetch_add(1, Ordering::Relaxed) + 1;
        Self { counter, depth }
    }

    fn depth(&self) -> i32 {
        self.depth
    }
}

impl Drop for DepthGuard<'_> {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::Relaxed);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SuspendAction {
    RunSuspend,
    EnqueueResume,
    Noop,
}

fn next_suspend_action(pending: &AtomicI32, suspend: bool) -> SuspendAction {
    let cur = pending.load(Ordering::Relaxed);
    if suspend && cur == 0 {
        pending.store(-1, Ordering::Relaxed);
        SuspendAction::RunSuspend
    } else if !suspend && cur == 1 {
        pending.store(-1, Ordering::Relaxed);
        SuspendAction::EnqueueResume
    } else {
        SuspendAction::Noop
    }
}

fn resume() {
    dispatch::fire(AutoEvent::new(EVENTS[0], BufferNumber::NONE));
    retired::pending_vimresume.store(0, Ordering::Relaxed);
}
pub fn reovim_autocmd_suspend_resume(suspend: bool) {
    match next_suspend_action(&retired::pending_vimresume, suspend) {
        SuspendAction::RunSuspend => {
            dispatch::fire(AutoEvent::new(EVENTS[1], BufferNumber::NONE));
            retired::pending_vimresume.store(1, Ordering::Relaxed);
        }
        SuspendAction::EnqueueResume => {
            crate::event::loop_state::queue(resume);
        }
        SuspendAction::Noop => {}
    }
}
/// Triggers `UIEnter` or `UILeave` for the UI on a channel.
pub fn reovim_autocmd_ui(chanid: u64, attached: bool) {
    if reovim_base::editor_globals::starting() == NO_SCREEN {
        return;
    }
    let Some(_guard) = BoolRecursionGuard::try_enter(&retired::reovim_autocmd_ui_recursive) else {
        return;
    };
    let mut event = EventScope::enter();
    debug_assert!(chanid < i64::MAX as u64);

    event.add_number(b"chan", chanid as i64);
    event.set_keys_readonly();
    dispatch::fire(AutoEvent::current(EVENTS[if attached { 2 } else { 3 }]));
}
pub fn reovim_autocmd_focus(gained: bool) {
    let Some(_guard) = BoolRecursionGuard::try_enter(&retired::reovim_autocmd_focus_recursive)
    else {
        return;
    };
    dispatch::fire(AutoEvent::current(EVENTS[if gained { 4 } else { 5 }]));
    let last_time = retired::reovim_autocmd_focus_last_time.load(Ordering::Relaxed);
    if gained && last_time.wrapping_add(2000) < super::retired::os_now() {
        super::retired::check_timestamps(1);
        retired::reovim_autocmd_focus_last_time.store(super::retired::os_now(), Ordering::Relaxed);
    }
}
/// # Safety
/// `buffer` is a live buffer.
pub unsafe fn reovim_autocmd_filetype(buffer: *mut c_void, force: bool) -> bool {
    if retired::reovim_autocmd_filetype_recursive.load(Ordering::Relaxed) > 0 && !force {
        return false;
    }
    let saved = reovim_base::editor_globals::secure();
    reovim_base::editor_globals::set_secure(0);
    let guard = DepthGuard::enter(&retired::reovim_autocmd_filetype_recursive);
    // SAFETY: As above.
    let target = unsafe {
        *field::<bool>(buffer, crate::autocmd::engine::BUFFER[1]) = true;
        LiveBuffer::from_raw(buffer)
    };
    let filetype = target
        .and_then(|b| b.read_cstr(buf::FILETYPE))
        .map(CStr::to_owned);
    let mut request = AutoEvent::new(EVENTS[6], BufferNumber::of_opt(target))
        .named(filetype.as_deref())
        .file(AutoText::BufferName);
    request.force = force || guard.depth() == 1;
    let ret = dispatch::fire(request);
    drop(guard);
    reovim_base::editor_globals::set_secure(saved);
    ret
}

// Compile-time values that replaced `TriggerHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `{EVENT_VIMRESUME, EVENT_VIMSUSPEND, EVENT_UIENTER, EVENT_UILEAVE, EVENT_FOCUSGAINED, EVENT_FOCUSLOST, EVENT_FILETYPE}`
pub(crate) const EVENTS: [i32; 7] = [136, 137, 129, 130, 66, 67, 58];
/// `NO_SCREEN`
pub(crate) const NO_SCREEN: i32 = 2;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bool_recursion_guard_blocks_reentry_and_resets_on_drop() {
        let flag = AtomicBool::new(false);
        {
            let _g = BoolRecursionGuard::try_enter(&flag).expect("first entry");
            assert!(flag.load(Ordering::Relaxed));
            assert!(BoolRecursionGuard::try_enter(&flag).is_none());
        }
        assert!(!flag.load(Ordering::Relaxed));
        assert!(BoolRecursionGuard::try_enter(&flag).is_some());
    }

    #[test]
    fn depth_guard_tracks_nested_depth_and_restores() {
        let counter = AtomicI32::new(0);
        {
            let g1 = DepthGuard::enter(&counter);
            assert_eq!(g1.depth(), 1);
            {
                let g2 = DepthGuard::enter(&counter);
                assert_eq!(g2.depth(), 2);
                assert_eq!(counter.load(Ordering::Relaxed), 2);
            }
            assert_eq!(counter.load(Ordering::Relaxed), 1);
        }
        assert_eq!(counter.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn suspend_resume_state_machine_transitions() {
        let pending = AtomicI32::new(0);
        assert_eq!(next_suspend_action(&pending, false), SuspendAction::Noop);
        assert_eq!(
            next_suspend_action(&pending, true),
            SuspendAction::RunSuspend
        );
        assert_eq!(pending.load(Ordering::Relaxed), -1);
        // Reentrant suspend/resume while in-progress (-1) is ignored.
        assert_eq!(next_suspend_action(&pending, true), SuspendAction::Noop);
        assert_eq!(next_suspend_action(&pending, false), SuspendAction::Noop);
        // After suspend finishes (1), resume enqueues VimResume.
        pending.store(1, Ordering::Relaxed);
        assert_eq!(
            next_suspend_action(&pending, false),
            SuspendAction::EnqueueResume
        );
        assert_eq!(pending.load(Ordering::Relaxed), -1);
    }
}
