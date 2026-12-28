//! Command-line storage helpers share existing Rust completion and entry kernels.
use super::command_line::{self, CommandLine};
use super::ex_getln_retired;
use super::*;
use crate::upcalls_l6_ui::{
    reovim_upcall_l6u_c_cmdline_block_hide as ui_call_cmdline_block_hide,
    reovim_upcall_l6u_c_cmdline_hide as ui_call_cmdline_hide,
};
#[inline]
fn ccline() -> std::rc::Rc<CommandLine> {
    command_line::current()
}
pub(super) fn init_line(first: i32, indent: i32, line: &CommandLine) {
    assert!(indent >= 0);
    line.overstrike.set(false);
    line.first.set(if first == b'@' as i32 { 0 } else { first });
    line.indent.set(if first > 0 { indent } else { 0 });
    line.allocate(indent.wrapping_add(50));
    line.position.set(0);
    line.colored.take();
    crate::message::reovim_sb_text_start_cmdline();
    if first <= 0 {
        line.replace_range(0..0, &vec![b' '; indent.max(0) as usize]);
        line.position.set(indent);
        line.screen_column.set(indent);
    }
}
pub(crate) fn reovim_cmdline_at_end() -> bool {
    command_line::with_current(|line| line.position.get() >= line.length.get()).unwrap_or(true)
}
pub(crate) fn reovim_cmdline_overstrike() -> bool {
    command_line::with_current(|line| line.overstrike.get()).unwrap_or(false)
}
pub(crate) fn reovim_get_cmdline_firstc() -> i32 {
    command_line::with_current(|line| line.first.get()).unwrap_or(0)
}
/// Whether a command line is being entered.
pub fn reovim_cmdline_is_active() -> bool {
    command_line::with_current(CommandLine::is_active).unwrap_or(false)
}
/// Whether the prompt that is shown takes a single key.
pub fn reovim_cmdline_one_key() -> bool {
    command_line::with_current(|line| line.one_key.get()).unwrap_or(false)
}
/// Whether the prompt that is shown asked for mouse clicks.
pub fn reovim_cmdline_wants_mouse() -> bool {
    command_line::with_current(|line| line.mouse_used.get().is_some()).unwrap_or(false)
}
pub fn reovim_get_cmdline_last_prompt_id() -> u32 {
    ex_getln_retired::last_prompt_id()
}
pub fn reovim_cmdpreview_get_bufnr() -> i32 {
    ex_getln_retired::cmdpreview_bufnr()
}
pub fn reovim_cmdpreview_get_ns() -> i32 {
    ex_getln_retired::cmdpreview_ns()
}
pub(crate) fn text_locked_message() -> &'static core::ffi::CStr {
    if reovim_base::editor_globals::cmdwin_type() != 0 {
        reovim_base::errors::E_CMDWIN
    } else {
        reovim_base::errors::E_TEXTLOCK
    }
}
pub fn reovim_get_text_locked_msg() -> *const u8 {
    text_locked_message().as_ptr().cast()
}
pub(crate) fn reovim_text_locked_msg() {
    crate::message::emsg_cstr(text_locked_message());
}
pub(crate) fn reovim_is_in_cmdwin() -> bool {
    reovim_base::editor_globals::cmdwin_type() != 0 && reovim_get_cmdline_type() == 0
}
/// The window whose buffer-local user commands and `w:`/`b:` variables an Ex command line names
/// (nvim's `prevwin_curwin()`): the window the cmdline window was opened from while the cmdline
/// window itself is being edited, otherwise the current window — a command line typed inside
/// the cmdline window included.
pub fn command_context_window<'a>() -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
    let host = || crate::value::window::host::curwin_live();
    if reovim_is_in_cmdwin() {
        crate::value::window::host::prevwin_live().or_else(host)
    } else {
        host()
    }
}
pub(crate) fn reovim_getcmdline(first: i32, count: i32, indent: i32) -> *mut u8 {
    entered_c_string(reovim_command_line_enter(first, count, indent, true))
}
pub(super) fn reovim_trigger_cmd_autocmd(character: i32, event: i32) {
    let name = [character as u8, 0];
    let name = core::ffi::CStr::from_bytes_until_nul(&name).ok();
    crate::autocmd::fire(
        crate::autocmd::AutoEvent::current(event)
            .named(name)
            .file(name),
    );
}
pub(crate) fn reovim_ui_ext_cmdline_hide(abort: bool) {
    if crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) {
        reovim_base::editor_globals::set_cmdline_was_last_drawn(false);
        let line = ccline();
        line.redraw_state.set(0);
        ui_call_cmdline_hide(line.level.get() as i64, abort);
    }
}
pub(crate) fn reovim_ui_ext_cmdline_block_leave() {
    ex_getln_retired::clear_cmdline_block();
    ui_call_cmdline_block_hide();
}
/// The text that the completion of the command line replaced.
pub(crate) fn reovim_cmdline_compl_pattern() -> Option<Rc<CString>> {
    command_line::with_current(published_expansion)
        .flatten()
        .and_then(|xp| xp.original())
}
pub(crate) fn reovim_cmdline_compl_is_fuzzy() -> bool {
    command_line::with_current(published_expansion)
        .flatten()
        .is_some_and(|xp| reovim_cmdline_fuzzy_completion_supported(&xp))
}
pub(crate) fn reovim_cmdline_compl_use_pum(need_menu: bool) -> bool {
    (need_menu
        && reovim_base::editor_globals::WOP_FLAGS.intersects(ex_getln_retired::K_OPT_WOP_FLAG_PUM)
        && !(crate::upcalls_l6_ui::reovim_upcall_l6u_has(0)
            && crate::value::window::host::cmdline_win_ptr().is_null()))
        || crate::upcalls_l6_ui::reovim_upcall_l6u_has(3)
        || (crate::upcalls_l6_ui::reovim_upcall_l6u_has(0)
            && ex_getln_retired::reovim_command_popup_ui())
}
pub fn reovim_get_mapclear_arg(_context: &reovim_base::expand::Expand, index: i32) -> *mut u8 {
    if index == 0 {
        c"<buffer>".as_ptr().cast_mut().cast()
    } else {
        ptr::null_mut()
    }
}
pub fn reovim_get_messages_arg(_context: &reovim_base::expand::Expand, index: i32) -> *mut u8 {
    if index == 0 {
        c"clear".as_ptr().cast_mut().cast()
    } else {
        ptr::null_mut()
    }
}
pub fn reovim_get_retab_arg(_context: &reovim_base::expand::Expand, index: i32) -> *mut u8 {
    if index == 0 {
        c"-indentonly".as_ptr().cast_mut().cast()
    } else {
        ptr::null_mut()
    }
}
