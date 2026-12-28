//! Retired `ex_getln.c` (REOVIM_RUST_CORE): all global C entry points, layout/state
//! accessors, file-scope statics, static callbacks, and `reovim_command_boundary_host`
//! now live here.
#![allow(non_upper_case_globals, non_snake_case)]

pub(crate) use super::boundary::{
    reovim_cmdpreview_get_bufnr as c_cmdpreview_get_bufnr,
    reovim_cmdpreview_get_ns as c_cmdpreview_get_ns,
    reovim_get_text_locked_msg as c_get_text_locked_msg,
    reovim_text_locked_msg as c_text_locked_msg,
    reovim_ui_ext_cmdline_block_leave as c_ui_ext_cmdline_block_leave,
};
use super::{
    CommandLineState,
    boundary::{reovim_getcmdline, reovim_trigger_cmd_autocmd},
    reovim_command_line_check, reovim_command_line_execute,
};
pub(crate) use super::{
    reovim_allbuf_locked as c_allbuf_locked, reovim_curbuf_locked as c_curbuf_locked,
    reovim_get_user_input as c_get_user_input, reovim_getcmdline_prompt as c_getcmdline_prompt,
    reovim_gotocmdline as c_gotocmdline, reovim_text_locked as c_text_locked,
    reovim_text_or_buf_locked as c_text_or_buf_locked,
    reovim_ui_ext_cmdline_block_append as c_ui_ext_cmdline_block_append,
};
use crate::decoration::ApiString;
use core::cell::{Cell, RefCell};

use crate::upcalls_l4_eval::reovim_upcall_l4e_x_set_vim_var_char as set_vim_var_char;
use crate::upcalls_l5_input::reovim_upcall_l5i_st_enter as state_enter;
use crate::upcalls_l6_ui::{
    reovim_upcall_l6u_c_cmdline_special_char as ui_call_cmdline_special_char,
    reovim_upcall_l6u_has as ui_has,
};

pub(super) const ADDR_LINES: i32 = 0;
const DOCMD_NOWAIT: i32 = 2;
const EVENT_CMDLINELEAVEPRE: i32 = 28;
const EVENT_CMDWINENTER: i32 = 30;
const EVENT_CMDWINLEAVE: i32 = 31;
const K_UI_POPUPMENU: i32 = 1;
pub(super) const K_OPT_WOP_FLAG_PUM: u32 = 4;

/// The command line that the key loop runs: a live `CommandLineState`.
struct CommandLineMode<'a>(&'a mut CommandLineState);

impl reovim_base::input_mode::InputMode for CommandLineMode<'_> {
    fn check(&mut self) -> i32 {
        reovim_command_line_check(self.0)
    }

    fn execute(&mut self, key: i32) -> i32 {
        reovim_command_line_execute(self.0, key)
    }
}

// Editor-thread statics of retired `ex_getln.c`.
struct ExGetlnState {
    last_prompt_id: Cell<u32>,
    new_cmdpos: Cell<i32>,
    cmdline_block: RefCell<Vec<Vec<u8>>>,
    getln_interrupted_highlight: Cell<bool>,
    cmdpreview_bufnr: Cell<i32>,
    cmdpreview_ns: Cell<i32>,
}

thread_local! {
    static EX_GETLN_STATE: ExGetlnState = const {
        ExGetlnState {
            last_prompt_id: Cell::new(0),
            new_cmdpos: Cell::new(0),
            cmdline_block: RefCell::new(Vec::new()),
            getln_interrupted_highlight: Cell::new(false),
            cmdpreview_bufnr: Cell::new(0),
            cmdpreview_ns: Cell::new(0),
        }
    };
}

#[inline]
pub(super) fn last_prompt_id() -> u32 {
    EX_GETLN_STATE.with(|s| s.last_prompt_id.get())
}

#[inline]
pub(super) fn next_prompt_id() -> u32 {
    EX_GETLN_STATE.with(|s| {
        let id = s.last_prompt_id.get();
        s.last_prompt_id.set(id.wrapping_add(1));
        id
    })
}

#[inline]
pub(super) fn cmdpreview_bufnr() -> i32 {
    EX_GETLN_STATE.with(|s| s.cmdpreview_bufnr.get())
}

#[inline]
pub(super) fn set_cmdpreview_bufnr(bufnr: i32) {
    EX_GETLN_STATE.with(|s| s.cmdpreview_bufnr.set(bufnr));
}

#[inline]
pub(super) fn cmdpreview_ns() -> i32 {
    EX_GETLN_STATE.with(|s| s.cmdpreview_ns.get())
}

#[inline]
pub(super) fn set_cmdpreview_ns(ns: i32) {
    EX_GETLN_STATE.with(|s| s.cmdpreview_ns.set(ns));
}

#[inline]
pub(super) fn new_position() -> i32 {
    EX_GETLN_STATE.with(|s| s.new_cmdpos.get())
}

/// Where the command line puts the cursor when the function that is called returns.
#[inline]
pub(super) fn set_new_position(position: i32) {
    EX_GETLN_STATE.with(|s| s.new_cmdpos.set(position));
}

#[inline]
pub(super) fn color_interrupted() -> bool {
    EX_GETLN_STATE.with(|s| s.getln_interrupted_highlight.get())
}

#[inline]
pub(super) fn set_color_interrupted(interrupted: bool) {
    EX_GETLN_STATE.with(|s| s.getln_interrupted_highlight.set(interrupted));
}

/// Appends one indented line to the Ex-mode cmdline block and returns the new block length.
pub(super) fn append_cmdline_block(line: Vec<u8>) -> usize {
    EX_GETLN_STATE.with(|s| {
        let mut block = s.cmdline_block.borrow_mut();
        block.push(line);
        block.len()
    })
}

/// Clones the currently queued Ex-mode cmdline block lines so callers can emit UI events without
/// holding a `RefCell` borrow.
pub(super) fn cmdline_block_lines() -> Vec<Vec<u8>> {
    EX_GETLN_STATE.with(|s| s.cmdline_block.borrow().clone())
}

pub(super) fn clear_cmdline_block() {
    EX_GETLN_STATE.with(|s| s.cmdline_block.borrow_mut().clear());
}

// Static callbacks of retired `ex_getln.c`.
pub(super) fn reovim_command_popup_ui() -> bool {
    ui_has(K_UI_POPUPMENU)
}

// Public C entry points of retired `ex_getln.c`.

pub extern "C" fn c_getcmdline(firstc: i32, count: i32, indent: i32, _do_concat: bool) -> *mut u8 {
    reovim_getcmdline(firstc, count, indent)
}

/// Emits a `cmdline_special_char` UI event.
pub fn c_reovim_cmdline_special_ui(character: i32, shift: bool, level: i32) {
    let mut text = [character as u8, 0u8];
    let s = ApiString {
        data: text.as_mut_ptr(),
        size: usize::from(text[0] != 0),
    };
    // SAFETY: `text` is a stack buffer valid for the duration of the UI call.
    unsafe { ui_call_cmdline_special_char(s, shift, i64::from(level)) }
}

/// Runs the command after `<Cmd>` in the typeahead.
pub fn c_reovim_cmdline_execute_command() {
    crate::upcalls_l4_eval::reovim_upcall_l4e_run_lines(
        None,
        Some(&reovim_state::key_lines::CommandKeys),
        DOCMD_NOWAIT,
    );
}

/// Sets `v:char` to `key` and triggers `EVENT_CMDLINELEAVEPRE`.
pub fn c_reovim_cmdline_leave_pre(key: i32, kind: i32) {
    set_vim_var_char(key);
    reovim_trigger_cmd_autocmd(kind, EVENT_CMDLINELEAVEPRE);
}

/// Whether `key` makes no event for the event loop, unless it runs a script: a character, <BS>, and the keys that end the
/// command line. The other keys, as those of a completion that reads files, are taken for work of any kind.
pub(super) fn only_edits(key: i32) -> bool {
    const BACKSPACE: i32 = -25195;
    matches!(key, 3 | 8 | 13 | 27 | BACKSPACE) || (key >= 32 && key != 127)
}

pub(super) fn enter_command_line_mode(state: &mut CommandLineState) {
    let _keys = reovim_base::own_work::Keys::are_read();
    state_enter(&mut CommandLineMode(state));
}

/// Triggers `EVENT_CMDWINENTER` or `EVENT_CMDWINLEAVE`.
pub fn c_reovim_cmdwin_trigger_event(kind: i32, enter: bool) {
    reovim_trigger_cmd_autocmd(
        kind,
        if enter {
            EVENT_CMDWINENTER
        } else {
            EVENT_CMDWINLEAVE
        },
    );
}

#[cfg(test)]
mod state_tests {
    use super::*;

    #[test]
    fn ex_getln_thread_local_defaults_are_valid() {
        assert_eq!(last_prompt_id(), 0);
        assert_eq!(cmdpreview_bufnr(), 0);
        assert_eq!(cmdpreview_ns(), 0);
        assert!(cmdline_block_lines().is_empty());
    }
}
