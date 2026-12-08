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
pub unsafe fn scroll(cap: *mut Command) {
    unsafe {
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
unsafe fn select_window(old: *mut c_void) -> bool {
    unsafe {
        if reovim_base::editor_globals::mouse_row() >= 0
            && reovim_base::editor_globals::mouse_col() >= 0
        {
            let (mut g, mut r, mut c) = (
                reovim_base::editor_globals::mouse_grid(),
                reovim_base::editor_globals::mouse_row(),
                reovim_base::editor_globals::mouse_col(),
            );
            *crate::value::window::host::current_win() = inner(&mut g, &mut r, &mut c);
            if (*crate::value::window::host::current_win()).is_null() {
                *crate::value::window::host::current_win() = old;
                return false;
            }
            *crate::value::window::host::current_buf() =
                buffer(*crate::value::window::host::current_win());
        }
        true
    }
}
unsafe fn restore(old: *mut c_void) {
    unsafe {
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::current_win(),
        )
        .field(reovim_state::typed_refs::win::REDR_STATUS) = true;
        *crate::value::window::host::current_win() = old;
        *crate::value::window::host::current_buf() = buffer(old);
    }
}
/// # Safety
/// Command arguments and live mouse/editor globals obey the Native scroll contract.
pub use scroll as reovim_do_mousescroll;
/// Handle a Normal/Visual-mode mouse scroll command, restoring the active window/buffer.
pub fn reovim_nv_mousescroll(cap: &mut Command) {
    // SAFETY: Single-threaded editor runtime; `curwin` and `cap` are live for the scroll call.
    unsafe {
        let old = *crate::value::window::host::current_win();
        if !select_window(old) {
            return;
        }
        scroll(cap);
        restore(old);
    }
}
/// # Safety
/// Insert arrow state and command/operator scratch retain the Native invocation lifetime.
pub unsafe extern "C" fn reovim_ins_mousescroll(dir: i32) {
    unsafe {
        let mut op = empty_operator_arguments();
        let mut cap = Command {
            operator: &mut op,
            argument: dir,
            character: match dir {
                1 => super::retired::reovim_mouse_keys[13],
                0 => super::retired::reovim_mouse_keys[12],
                -1 => super::retired::reovim_mouse_keys[14],
                -2 => super::retired::reovim_mouse_keys[15],
                _ => {
                    super::retired::reovim_mouse_invalid_direction(dir);
                    0
                }
            },
            ..Command::default()
        };
        let old = *crate::value::window::host::current_win();
        if !select_window(old) {
            return;
        }
        if *crate::value::window::host::current_win() == old {
            if crate::upcalls_l6_grid::reovim_upcall_l6g_pum_visible() {
                return;
            }
            crate::input::edit::ui::reovim_undisplay_dollar();
        }
        let original = *position(*crate::value::window::host::current_win());
        scroll(&mut cap);
        restore(old);
        let now = *position(*crate::value::window::host::current_win());
        if now.line != original.line || now.col != original.col || now.extra != original.extra {
            let mut original = original;
            crate::input::edit::arrow::reovim_start_arrow(&mut original);
            crate::input::edit::reovim_set_can_cindent(true);
        }
    }
}
/// # Safety
/// Tab lifetimes may change during Native autocommands and canonical close controllers.
pub unsafe extern "C" fn reovim_mouse_tab_close(number: i32) {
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
/// # Safety
/// Mouse column indexes the live tab-page click definition array.
pub unsafe extern "C" fn reovim_move_tab_to_mouse() {
    unsafe {
        let tab_clicks = crate::startup::globals_retired::tab_page_click_defs
            .get()
            .cast_const()
            .cast::<*mut crate::value::abi_types::ClickDefinition>();
        let n = (*(*tab_clicks).add(reovim_base::editor_globals::mouse_col() as usize)).tab;
        crate::value::window::reovim_tabpage_move(if n <= 0 {
            9999
        } else if n < crate::value::window::reovim_tabpage_index(
            *crate::value::window::host::current_tab(),
        ) {
            n - 1
        } else {
            n
        });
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
}
