//! Autocommand storage owns reference release and stable deferred compaction.
use crate::value::abi_types::{Command, Commands, Pattern};
use core::{ops::ControlFlow, ptr};
/// Drops one reference to `pat` and frees it with its text and cached name
/// when none remain.
pub(super) fn unref_pattern(pat: *mut crate::value::abi_types::Pattern) {
    if pat.is_null() {
        return;
    }
    // SAFETY: `pat` is a live refcounted `Pattern` allocated by `registration::register`.
    unsafe {
        (*pat).refs -= 1;
        if (*pat).refs == 0 {
            reovim_base::array_host::free((*pat).pattern.cast());
            (*pat).pattern = ptr::null_mut();
            reovim_base::array_host::free((*pat).name.cast());
            (*pat).name = ptr::null_mut();
            // Non-null `(*pat).regex` pointers are refcounted in `registration::INTERNED_REGEX`.
            super::registration::release_interned_regex((*pat).regex);
            (*pat).regex = ptr::null_mut();
            reovim_base::array_host::free(pat.cast());
        }
    }
}

pub(super) fn release(ac: &mut Command) {
    let pat = ac.pattern;
    if !pat.is_null() {
        unref_pattern(pat);
    }
    ac.pattern = ptr::null_mut();
    // SAFETY: `ac` owns either `command` or `callback`, and `desc` if non-null.
    unsafe {
        if !ac.command.is_null() {
            reovim_base::array_host::free(ac.command.cast());
            ac.command = ptr::null_mut();
        } else {
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(&raw mut ac.callback);
        }
        reovim_base::array_host::free(ac.desc.cast());
    }
    ac.desc = ptr::null_mut();
    if ac.id > 0 {
        DEAD_IDS.with_borrow_mut(|ids| ids.insert(ac.id));
    }
    super::retired::set_need_clean(true);
}
thread_local! {
    /// Ids of released commands that upstream would still keep as dead slots until the next
    /// `au_cleanup()`. `nvim_del_autocmd` compacts its dead slots at once, and upstream's
    /// `autocmd_delete_id` still reports success for a dead slot, so the id is remembered
    /// here until `cleanup` runs.
    static DEAD_IDS: core::cell::RefCell<std::collections::HashSet<i64>> =
        core::cell::RefCell::new(std::collections::HashSet::new());
}
fn destroy(commands: &mut Commands) {
    // SAFETY: `commands.items` is null or an allocation owned by `Commands`.
    unsafe {
        reovim_base::array_host::free(commands.items.cast());
    }
    commands.items = ptr::null_mut();
    commands.size = 0;
    commands.capacity = 0;
}
/// Pure Safe Rust stable in-place compaction: moves every element satisfying `is_live`
/// into the prefix `0..kept` preserving relative order, returning `kept`.
pub(crate) fn compact_live_slots<T>(items: &mut [T], is_live: impl Fn(&T) -> bool) -> usize {
    let mut kept = 0;
    for i in 0..items.len() {
        if is_live(&items[i]) {
            if kept != i {
                items.swap(kept, i);
            }
            kept += 1;
        }
    }
    kept
}

/// Pure Safe Rust stable compaction for `nvim_del_autocmd`: preserves live slots in order,
/// and when all slots are dead in a non-empty slice keeps one dead slot at index 0 so
/// upstream's `size == 0` checks still see the event until `au_cleanup()`.
pub(crate) fn compact_keeping_one_dead<T>(items: &mut [T], is_live: impl Fn(&T) -> bool) -> usize {
    let kept = compact_live_slots(items, is_live);
    if kept == 0 && !items.is_empty() {
        1
    } else {
        kept
    }
}

pub(super) fn commands_slice(commands: &Commands) -> &[Command] {
    if commands.size == 0 {
        &[]
    } else {
        // SAFETY: `commands.items` owns `commands.size` initialized `Command` slots.
        unsafe { core::slice::from_raw_parts(commands.items, commands.size) }
    }
}

pub(super) fn commands_slice_mut(commands: &mut Commands) -> &mut [Command] {
    if commands.size == 0 {
        &mut []
    } else {
        // SAFETY: `commands.items` owns `commands.size` initialized `Command` slots.
        unsafe { core::slice::from_raw_parts_mut(commands.items, commands.size) }
    }
}

pub(super) fn with_commands<R>(event: i32, f: impl FnOnce(&mut Commands) -> R) -> R {
    // SAFETY: Main-thread editor call; `COMMANDS` holds `COUNT` initialized `Commands` entries.
    unsafe { f(&mut *COMMANDS.add(event as usize)) }
}

pub(super) fn with_event_commands<R>(event: i32, f: impl FnOnce(&[Command]) -> R) -> R {
    with_commands(event, |commands| f(commands_slice(commands)))
}

pub(super) fn with_event_commands_mut<R>(event: i32, f: impl FnOnce(&mut [Command]) -> R) -> R {
    with_commands(event, |commands| f(commands_slice_mut(commands)))
}

pub(super) fn has_commands(event: i32) -> bool {
    (0..COUNT).contains(&event) && with_commands(event, |commands| commands.size != 0)
}

pub(super) fn event_command_count(event: i32) -> usize {
    with_commands(event, |commands| commands.size)
}

pub(super) fn visit_matching_commands_mut(
    event: i32,
    mut matches: impl FnMut(&Pattern, &[u8]) -> bool,
    mut action: impl FnMut(&mut Command) -> ControlFlow<()>,
) -> bool {
    with_event_commands_mut(event, |slice| {
        for ac in slice {
            if ac.pattern.is_null() {
                continue;
            }
            let matched = {
                // SAFETY: Non-null `ac.pattern` points to a live `Pattern` with `len` valid bytes.
                let (pat, pat_bytes) = unsafe {
                    let pat = &*ac.pattern;
                    (
                        pat,
                        core::slice::from_raw_parts(pat.pattern, pat.len as usize),
                    )
                };
                matches(pat, pat_bytes)
            };
            if matched && action(ac).is_break() {
                return true;
            }
        }
        false
    })
}

pub(super) fn any_live_pattern(
    event: i32,
    matches: impl FnMut(&Pattern, &[u8]) -> bool,
) -> bool {
    visit_matching_commands_mut(event, matches, |_| ControlFlow::Break(()))
}

pub(super) fn handler_string(ac: &mut Command) -> *mut u8 {
    if ac.command.is_null() {
        // SAFETY: `ac.callback` is an initialized `Callback` when `ac.command` is null.
        unsafe {
            reovim_expr::value::expression::reovim_callback_to_string(
                ptr::addr_of_mut!(ac.callback),
                ptr::null_mut(),
            )
        }
    } else {
        let bytes =
            super::groups::opt_cstr(ac.command).map_or(&[][..], core::ffi::CStr::to_bytes);
        super::execution::duplicate_bytes(bytes)
    }
}

pub(super) fn cleanup() {
    if reovim_base::editor_globals::autocmd_busy() != 0 || !super::retired::need_clean() {
        return;
    }
    for event in 0..COUNT {
        with_commands(event, |commands| {
            let slice = commands_slice_mut(commands);
            let size = if slice.is_empty() {
                0
            } else {
                // Dead slots own no remaining values. Only surviving slots enter
                // the stable live prefix; this loop invokes no editor callbacks.
                compact_live_slots(slice, |ac| !ac.pattern.is_null())
            };
            if size == 0 {
                destroy(commands);
            } else {
                commands.size = size;
            }
        });
    }
    DEAD_IDS.with_borrow_mut(std::collections::HashSet::clear);
    super::retired::set_need_clean(false);
}
macro_rules! export {
    ($name:ident, ($($arg:ident:$ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Host and editor-owned storage obey the Native autocommand lifetime contract.
        pub unsafe fn $name($($arg:$ty,)* _h:*const core::ffi::c_void) -> $ret {
            // SAFETY: Caller obeys the Neovim `autocmd` registry C ABI.
            unsafe { ($body)() }
        }
    };
}
export!(reovim_autocmd_release, (ac:*mut Command) -> (),|| release(&mut *ac));
pub fn reovim_autocmd_cleanup(_h: *const core::ffi::c_void) {
    cleanup();
}
pub fn reovim_autocmd_commands(event: i32, _h: *const core::ffi::c_void) -> *mut Commands {
    with_commands(event, |commands| &raw mut *commands)
}
pub fn reovim_autocmd_delete_group_event(event: i32, group: i32, _h: *const core::ffi::c_void) {
    let mut released = false;
    let range = if event < 0 {
        0..COUNT
    } else {
        event..(event + 1)
    };
    for ev in range {
        visit_matching_commands_mut(
            ev,
            |pat, _| pat.group == group,
            |ac| {
                release(ac);
                released = true;
                ControlFlow::Continue(())
            },
        );
    }
    if released {
        cleanup();
    }
    super::registration::maybe_dump_stats();
}
pub fn reovim_autocmd_delete_id(id: i64, _h: *const core::ffi::c_void) -> bool {
    debug_assert!(id > 0);
    let mut success = DEAD_IDS.with_borrow(|ids| ids.contains(&id));
    let compact = reovim_base::editor_globals::autocmd_busy() == 0;
    for event in 0..COUNT {
        with_commands(event, |commands| {
            let slice = commands_slice_mut(commands);
            if slice.is_empty() {
                return;
            }
            for ac in slice.iter_mut() {
                if ac.id == id {
                    release(ac);
                    success = true;
                }
            }
            if compact {
                commands.size = compact_keeping_one_dead(slice, |ac| !ac.pattern.is_null());
            }
        });
    }
    success
}
export!(reovim_autocmd_handler_string, (ac:*mut Command) -> *mut u8,|| handler_string(&mut *ac));
pub fn reovim_autocmd_free_all(_h: *const core::ffi::c_void) {
    for event in 0..COUNT {
        with_commands(event, |commands| {
            for ac in commands_slice_mut(commands) {
                release(ac);
            }
            destroy(commands);
            super::retired::set_need_clean(false);
        });
    }
    DEAD_IDS.with_borrow_mut(std::collections::HashSet::clear);
    super::groups::clear_all();
    super::registration::free_interned_regexes();
}

// Compile-time values that replaced `RegistryHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `&autocmds`
pub(crate) const COMMANDS: *mut Commands = crate::autocmd::retired::autocmds.get().cast();
/// `NUM_EVENTS`
pub(crate) const COUNT: i32 = crate::autocmd::retired::NUM_EVENTS as i32;

#[cfg(test)]
mod tests {
    use super::{compact_keeping_one_dead, compact_live_slots};

    #[test]
    fn compact_live_slots_preserves_order() {
        let mut items = vec![0, 10, 0, 20, 30, 0];
        let kept = compact_live_slots(&mut items, |&x| x != 0);
        assert_eq!(kept, 3);
        assert_eq!(&items[..kept], &[10, 20, 30]);

        let mut empty: Vec<i32> = Vec::new();
        assert_eq!(compact_live_slots(&mut empty, |&x| x != 0), 0);
    }

    #[test]
    fn compact_keeping_one_dead_retains_single_sentinel_when_all_dead() {
        let mut all_dead = vec![0, 0, 0];
        assert_eq!(compact_keeping_one_dead(&mut all_dead, |&x| x != 0), 1);

        let mut mixed = vec![0, 7, 0, 9];
        let kept = compact_keeping_one_dead(&mut mixed, |&x| x != 0);
        assert_eq!(kept, 2);
        assert_eq!(&mixed[..kept], &[7, 9]);

        let mut empty: Vec<i32> = Vec::new();
        assert_eq!(compact_keeping_one_dead(&mut empty, |&x| x != 0), 0);
    }
}
