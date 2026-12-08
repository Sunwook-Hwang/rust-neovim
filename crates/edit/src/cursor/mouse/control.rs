//! Normal/Insert scroll and tab/position controllers share canonical Rust window owners.
use super::*;
use crate::input::buffer::OperatorArguments;
#[repr(C)]
pub struct Command {
    pub operator: *mut OperatorArguments,
    pub prefix: i32,
    pub character: i32,
    pub next: i32,
    pub composing: [u8; 32],
    pub composing_length: i32,
    pub extra: i32,
    pub operator_count: i32,
    pub count: i32,
    pub count_one: i32,
    pub argument: i32,
    pub result: i32,
    pub search: *mut u8,
}

impl Command {
    pub(crate) const fn empty() -> Self {
        Self {
            operator: core::ptr::null_mut(),
            prefix: 0,
            character: 0,
            next: 0,
            composing: [0; 32],
            composing_length: 0,
            extra: 0,
            operator_count: 0,
            count: 0,
            count_one: 0,
            argument: 0,
            result: 0,
            search: core::ptr::null_mut(),
        }
    }
}

impl Default for Command {
    fn default() -> Self {
        Self::empty()
    }
}

pub(crate) const fn empty_operator_arguments() -> OperatorArguments {
    let zero_pos = crate::value::mbyte::Position {
        line: 0,
        col: 0,
        extra: 0,
    };
    OperatorArguments {
        operation: 0,
        register: 0,
        motion: 0,
        force: 0,
        use_register_one: false,
        inclusive: false,
        end_adjusted: false,
        start: zero_pos,
        end: zero_pos,
        cursor_start: zero_pos,
        line_count: 0,
        empty: false,
        visual: false,
        start_column: 0,
        end_column: 0,
        previous_operator_count: 0,
        previous_count: 0,
        exclude_whitespace: false,
    }
}
/// Pure Safe Rust mapping from `ins_mousescroll` direction code to mouse keycode.
fn mousescroll_key(dir: i32) -> Option<i32> {
    match dir {
        1 => Some(super::retired::reovim_mouse_keys[13]),
        0 => Some(super::retired::reovim_mouse_keys[12]),
        -1 => Some(super::retired::reovim_mouse_keys[14]),
        -2 => Some(super::retired::reovim_mouse_keys[15]),
        _ => None,
    }
}

/// Pure Safe Rust target index for `reovim_move_tab_to_mouse`.
const fn tab_move_target(tab: i32, current_tab_idx: i32) -> i32 {
    if tab <= 0 {
        9999
    } else if tab < current_tab_idx {
        tab - 1
    } else {
        tab
    }
}

/// Temporarily switches `curwin`/`curbuf` to the window under the mouse pointer.
struct MouseWindowGuard {
    old: *mut c_void,
}

impl MouseWindowGuard {
    fn try_select() -> Option<Self> {
        // SAFETY: Single-threaded editor runtime; `curwin` and `curbuf` are live.
        unsafe {
            let old = *crate::value::window::host::current_win();
            if reovim_base::editor_globals::mouse_row() >= 0
                && reovim_base::editor_globals::mouse_col() >= 0
            {
                let (mut g, mut r, mut c) = (
                    reovim_base::editor_globals::mouse_grid(),
                    reovim_base::editor_globals::mouse_row(),
                    reovim_base::editor_globals::mouse_col(),
                );
                let target = inner(&mut g, &mut r, &mut c);
                if target.is_null() {
                    return None;
                }
                *crate::value::window::host::current_win() = target;
                *crate::value::window::host::current_buf() = buffer(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(target),
                );
            }
            Some(Self { old })
        }
    }

    fn restore(self) {
        // SAFETY: `self.old` was captured from `curwin` in `try_select` and remains live.
        unsafe {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::value::window::host::current_win(),
            )
            .field(reovim_state::typed_refs::win::REDR_STATUS) = true;
            *crate::value::window::host::current_win() = self.old;
            *crate::value::window::host::current_buf() = buffer(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(self.old),
            );
        }
    }
}

/// Perform a mouse scroll command for `cap`.
pub fn scroll(cap: &mut Command) {
    // SAFETY: Single-threaded editor runtime; `curwin` and scroll option globals are live.
    unsafe {
        let cap: *mut Command = core::ptr::from_mut(cap);
        let modifiers = reovim_base::editor_globals::mod_mask();
        let state = crate::startup::globals_retired::State
            .get()
            .cast_const()
            .cast::<i32>();
        let vertical = crate::startup::globals_retired::p_mousescroll_vert
            .get()
            .cast_const()
            .cast::<i64>();
        let horizontal = crate::startup::globals_retired::p_mousescroll_hor
            .get()
            .cast_const()
            .cast::<i64>();
        let shifted = modifiers & 6 != 0;
        if (*cap).argument == 1 || (*cap).argument == 0 {
            if *state & 1 != 0 && shifted {
                let mut op = empty_operator_arguments();
                let mut cmd = Command {
                    operator: &mut op,
                    ..Command::default()
                };
                super::super::viewport::scroll::reovim_pagescroll(
                    if (*cap).argument != 0 { 1 } else { -1 },
                    1,
                    false,
                    core::ptr::addr_of_mut!(op).cast(),
                    core::ptr::addr_of_mut!(cmd).cast(),
                );
            } else {
                let w = *crate::value::window::host::current_win();
                (*cap).count_one = if shifted {
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::BOTLINE)
                        - reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::TOPLINE)
                } else {
                    *vertical as i32
                };
                if (*cap).count_one > 0 {
                    (*cap).count = (*cap).count_one;
                    super::retired::nv_scroll_line(cap.cast());
                }
            }
        } else {
            let w = *crate::value::window::host::current_win();
            let step = if shifted {
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH)
            } else {
                *horizontal as i32
            };
            let left = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::LEFTCOL)
                + if (*cap).argument == -2 { -step } else { step };
            super::horizontal(left.max(0));
        }
    }
}
/// # Safety
/// `cap` must point to a valid `Command` for the duration of the scroll call.
pub unsafe fn reovim_do_mousescroll(cap: *mut Command) {
    // SAFETY: Caller guarantees `cap` is a valid writable `Command` pointer.
    unsafe { scroll(&mut *cap) }
}
/// Handle a Normal/Visual-mode mouse scroll command, restoring the active window/buffer.
pub fn reovim_nv_mousescroll(cap: &mut Command) {
    let Some(guard) = MouseWindowGuard::try_select() else {
        return;
    };
    scroll(cap);
    guard.restore();
}
/// Handle an Insert-mode mouse scroll event.
pub fn reovim_ins_mousescroll(dir: i32) {
    let character = match mousescroll_key(dir) {
        Some(key) => key,
        None => {
            super::retired::reovim_mouse_invalid_direction(dir);
            0
        }
    };
    let mut op = empty_operator_arguments();
    let mut cap = Command {
        operator: &mut op,
        argument: dir,
        character,
        ..Command::default()
    };
    let Some(guard) = MouseWindowGuard::try_select() else {
        return;
    };
    // SAFETY: Single-threaded editor runtime; `curwin`, cursor, and insert arrow state are live.
    unsafe {
        if *crate::value::window::host::current_win() == guard.old {
            if crate::upcalls_l6_grid::reovim_upcall_l6g_pum_visible() {
                return;
            }
            crate::input::edit::ui::reovim_undisplay_dollar();
        }
        let original = *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::current_win(),
        ));
        scroll(&mut cap);
        guard.restore();
        let now = *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::current_win(),
        ));
        if now.line != original.line || now.col != original.col || now.extra != original.extra {
            let mut original = original;
            crate::input::edit::arrow::reovim_start_arrow(&mut original);
            crate::input::edit::reovim_set_can_cindent(true);
        }
    }
}
/// Close the clicked tab page (`999` closes the current tab page).
pub fn reovim_mouse_tab_close(number: i32) {
    // SAFETY: Single-threaded editor runtime; tabpage list and close controllers are live.
    unsafe {
        let tab = if number == 999 {
            *crate::value::window::host::current_tab()
        } else {
            crate::value::window::reovim_find_tabpage(number)
        };
        if tab == *crate::value::window::host::current_tab() {
            if !reovim_state::typed_refs::TabpageRef::from_raw_unchecked(
                *crate::value::window::host::first_tab(),
            )
            .read(reovim_state::typed_refs::tab::NEXT)
            .is_null()
            {
                crate::command::navigation::reovim_ex_close_tab(0);
            }
        } else if !tab.is_null() {
            crate::command::navigation::reovim_ex_close_other_tab(tab, 0);
        }
    }
}
/// Move the current tab page to the clicked tab-line column.
pub fn reovim_move_tab_to_mouse() {
    // SAFETY: Single-threaded editor runtime; `tab_page_click_defs` is indexed by `mouse_col`.
    unsafe {
        let tab_clicks = crate::startup::globals_retired::tab_page_click_defs
            .get()
            .cast_const()
            .cast::<*mut crate::value::abi_types::ClickDefinition>();
        let n = (*(*tab_clicks).add(reovim_base::editor_globals::mouse_col() as usize)).tab;
        let current_idx =
            crate::value::window::reovim_tabpage_index(*crate::value::window::host::current_tab());
        crate::value::window::reovim_tabpage_move(tab_move_target(n, current_idx));
    }
}

pub use reovim_do_mousescroll as do_mousescroll;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_default_and_empty_operator_arguments_are_zeroed() {
        let cmd = Command::default();
        assert!(cmd.operator.is_null());
        assert!(cmd.search.is_null());
        assert_eq!(cmd.composing, [0; 32]);
        assert_eq!(
            (
                cmd.prefix,
                cmd.character,
                cmd.next,
                cmd.composing_length,
                cmd.extra,
                cmd.operator_count,
                cmd.count,
                cmd.count_one,
                cmd.argument,
                cmd.result,
            ),
            (0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
        );

        let oa = empty_operator_arguments();
        assert_eq!(
            (
                oa.operation,
                oa.register,
                oa.motion,
                oa.force,
                oa.line_count,
                oa.start_column,
                oa.end_column,
                oa.previous_operator_count,
                oa.previous_count,
            ),
            (0, 0, 0, 0, 0, 0, 0, 0, 0)
        );
        assert!(
            !oa.use_register_one
                && !oa.inclusive
                && !oa.end_adjusted
                && !oa.empty
                && !oa.visual
                && !oa.exclude_whitespace
        );
    }

    #[test]
    fn mousescroll_key_and_tab_move_target_rules() {
        assert_eq!(
            mousescroll_key(1),
            Some(super::retired::reovim_mouse_keys[13])
        );
        assert_eq!(
            mousescroll_key(0),
            Some(super::retired::reovim_mouse_keys[12])
        );
        assert_eq!(
            mousescroll_key(-1),
            Some(super::retired::reovim_mouse_keys[14])
        );
        assert_eq!(
            mousescroll_key(-2),
            Some(super::retired::reovim_mouse_keys[15])
        );
        assert_eq!(mousescroll_key(99), None);

        assert_eq!(tab_move_target(0, 3), 9999);
        assert_eq!(tab_move_target(-1, 3), 9999);
        assert_eq!(tab_move_target(2, 3), 1);
        assert_eq!(tab_move_target(3, 3), 3);
        assert_eq!(tab_move_target(5, 3), 5);
    }
}
