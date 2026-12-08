//! Terminal/UI/filetype triggers retain their independent reentrancy and saved-state rules.
use super::{dispatch, field, retired};
use crate::{
    event::multiqueue::{self, Event},
    value::{self, abi_types::SavedEvent},
};
use core::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicBool, AtomicI32, Ordering},
};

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

fn apply(event: i32, buf: *mut c_void) {
    dispatch::apply(
        event,
        ptr::null_mut(),
        ptr::null_mut(),
        false,
        buf,
        ptr::null_mut(),
    );
}
fn current() -> *mut c_void {
    // SAFETY: `CURRENT_BUFFER` is the live main-thread `curbuf` global.
    unsafe { *super::CURRENT_BUFFER }
}
pub fn reovim_autocmd_resume(_argv: *mut *mut c_void, _h: *const core::ffi::c_void) {
    apply(EVENTS[0], ptr::null_mut());
    retired::pending_vimresume.store(0, Ordering::Relaxed);
}
pub fn reovim_autocmd_suspend_resume(suspend: bool, _h: *const core::ffi::c_void) {
    match next_suspend_action(&retired::pending_vimresume, suspend) {
        SuspendAction::RunSuspend => {
            apply(EVENTS[1], ptr::null_mut());
            retired::pending_vimresume.store(1, Ordering::Relaxed);
        }
        SuspendAction::EnqueueResume => {
            // SAFETY: `PARENT` is the live main-loop multiqueue initialized at startup.
            unsafe {
                multiqueue::reovim_multiqueue_put_event(
                    *crate::autocmd::commands::PARENT,
                    Event {
                        handler: Some(super::retired::vimresume_event),
                        argv: [ptr::null_mut(); 10],
                    },
                );
            }
        }
        SuspendAction::Noop => {}
    }
}
pub fn reovim_autocmd_ui(chanid: u64, attached: bool, _h: *const core::ffi::c_void) {
    // SAFETY: `STARTING` is the live main-thread `starting` global.
    if unsafe { *STARTING } == NO_SCREEN {
        return;
    }
    let Some(_guard) = BoolRecursionGuard::try_enter(&retired::reovim_autocmd_ui_recursive) else {
        return;
    };
    let mut saved = crate::empty_saved_event();
    debug_assert!(chanid < i64::MAX as u64);
    // SAFETY: `saved` is a stack-local `SavedEvent` frame used for `get_v_event`/`restore_v_event` on the main thread.
    unsafe {
        let dict: *mut crate::value::Dict =
            super::retired::get_v_event(ptr::addr_of_mut!(saved).cast()).cast();
        value::reovim_tv_dict_add_nr(dict, c"chan".as_ptr().cast(), 4, chanid as i64);
        value::reovim_tv_dict_set_keys_readonly(dict);
        apply(EVENTS[if attached { 2 } else { 3 }], current());
        super::retired::restore_v_event(dict.cast(), ptr::addr_of_mut!(saved).cast());
    }
}
pub fn reovim_autocmd_focus(gained: bool, _h: *const core::ffi::c_void) {
    let Some(_guard) = BoolRecursionGuard::try_enter(&retired::reovim_autocmd_focus_recursive)
    else {
        return;
    };
    apply(EVENTS[if gained { 4 } else { 5 }], current());
    let last_time = retired::reovim_autocmd_focus_last_time.load(Ordering::Relaxed);
    // SAFETY: `os_now` and `check_timestamps` are main-thread editor services.
    unsafe {
        if gained && last_time.wrapping_add(2000) < super::retired::os_now() {
            super::retired::check_timestamps(1);
            retired::reovim_autocmd_focus_last_time
                .store(super::retired::os_now(), Ordering::Relaxed);
        }
    }
}
pub fn reovim_autocmd_filetype(
    buf: *mut c_void,
    force: bool,
    _h: *const core::ffi::c_void,
) -> bool {
    if retired::reovim_autocmd_filetype_recursive.load(Ordering::Relaxed) > 0 && !force {
        return false;
    }
    let guard = DepthGuard::enter(&retired::reovim_autocmd_filetype_recursive);
    // SAFETY: `SECURE` is a live main-thread global and `buf` is a valid `buf_T` pointer.
    let ret = unsafe {
        let saved = *SECURE;
        *SECURE = 0;
        *field::<bool>(buf, crate::autocmd::engine::BUFFER[1]) = true;
        let ret = dispatch::apply(
            EVENTS[6],
            *field::<*mut u8>(buf, crate::autocmd::engine::BUFFER[8]),
            *field::<*mut u8>(buf, FILENAME),
            force || guard.depth() == 1,
            buf,
            ptr::null_mut(),
        );
        *SECURE = saved;
        ret
    };
    drop(guard);
    ret
}
crate::foundations::layout!(reovim_autocmd_trigger_saved_layout, SavedEvent {});

// Compile-time values that replaced `TriggerHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `&starting`
pub(crate) const STARTING: *const i32 = crate::startup::globals_retired::starting
    .get()
    .cast_const()
    .cast();
/// `&secure`
pub(crate) const SECURE: *mut i32 = crate::startup::globals_retired::secure.get().cast();
/// `{EVENT_VIMRESUME, EVENT_VIMSUSPEND, EVENT_UIENTER, EVENT_UILEAVE, EVENT_FOCUSGAINED, EVENT_FOCUSLOST, EVENT_FILETYPE}`
pub(crate) const EVENTS: [i32; 7] = [136, 137, 129, 130, 66, 67, 58];
/// `NO_SCREEN`
pub(crate) const NO_SCREEN: i32 = 2;
/// `offsetof(buf_T, b_fname)`
pub(crate) const FILENAME: usize = 176;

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
