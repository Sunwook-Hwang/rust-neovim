//! Command-line storage helpers share existing Rust completion and entry kernels.
use super::command_line::{self, CommandLine};
use super::ex_getln_retired;
use super::*;
use crate::autocmd::retired::apply_autocmds;
use crate::upcalls_l6_ui::{
    reovim_upcall_l6u_c_cmdline_block_hide as ui_call_cmdline_block_hide,
    reovim_upcall_l6u_c_cmdline_hide as ui_call_cmdline_hide,
};
use crate::value::{Value, mbyte::Position};
#[inline]
fn ccline() -> std::rc::Rc<CommandLine> {
    command_line::current()
}
macro_rules! safe_internal_boundary {
    ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$body:block)=>{
        #[allow(non_snake_case, unused_variables)]
        pub(crate) fn $name($($arg:$typ),*)->$ret {
            // SAFETY: Editor-thread completion boundary helper operating on active cmdline state.
            unsafe {$body}
        }
    };
}
pub(super) fn init_line(first: i32, indent: i32, line: &CommandLine) {
    // SAFETY: `line` is a valid `cmdline_info_T*` on the editor main thread.
    unsafe {
        assert!(indent >= 0);
        line.overstrike.set(false);
        line.first.set(if first == b'@' as i32 { 0 } else { first });
        line.indent.set(if first > 0 { indent } else { 0 });
        line.allocate(indent.wrapping_add(50));
        line.length.set(0);
        line.position.set(0);
        *line.text_ptr() = 0;
        line.colored.take();
        crate::message::reovim_sb_text_start_cmdline();
        if first <= 0 {
            let buffer = line.text_ptr();
            ptr::write_bytes(buffer, b' ', indent as usize);
            *buffer.add(indent as usize) = 0;
            line.position.set(indent);
            line.screen_column.set(indent);
            line.length.set(indent);
        }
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
pub fn reovim_get_text_locked_msg() -> *const u8 {
    if reovim_base::editor_globals::cmdwin_type() != 0 {
        reovim_base::errors::E_CMDWIN.as_ptr().cast()
    } else {
        reovim_base::errors::E_TEXTLOCK.as_ptr().cast()
    }
}
safe_internal_boundary!(reovim_text_locked_msg,()->(), {crate::options::retired::error_message(crate::options::retired::translate(reovim_get_text_locked_msg()))});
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
pub(super) fn save_view(window: *mut c_void, state: *mut c_void) {
    // SAFETY: Caller passes valid `win_T` and `viewstate_T` pointers on the editor thread.
    unsafe {
        let offsets = crate::completion::ex_getln_retired::c_reovim_search_view_fields();
        for i in 0..7 {
            field::<i32>(state, *offsets.add(i * 2 + 1)).write(load(window, *offsets.add(i * 2)));
        }
    }
}
safe_internal_boundary!(reovim_init_incsearch_state,(state:*mut c_void)->(), {
    let window=*crate::value::window::host::current_win();let offsets=crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();let cursor=load::<Position>(window,crate::value::window::host::win_cursor());
    *field::<i32>(state,*offsets.add(9))=reovim_state::typed_refs::WindowRef::from_raw_unchecked(window).read(reovim_state::typed_refs::win::HANDLE);
    for i in [0,1,6] {field::<Position>(state,*offsets.add(i)).write(cursor);}
    for i in [2,5] {*field::<bool>(state,*offsets.add(i))=false;}
    *field::<i32>(state,*offsets.add(4))= reovim_base::editor_globals::magic_overruled();
    field::<Position>(state,*offsets.add(7)).write(Position{line:0,col:0,extra:0});
    save_view(window,field::<c_void>(state,*offsets.add(8)));save_view(window,field::<c_void>(state,*offsets.add(3)));
});
safe_internal_boundary!(reovim_trigger_cmd_autocmd,(character:i32,event:i32)->(), {let mut name=[character as u8,0];apply_autocmds(event,name.as_mut_ptr(),name.as_mut_ptr(),false,*crate::value::window::host::current_buf());});
pub(crate) fn reovim_ui_ext_cmdline_hide(abort: bool) {
    if crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) {
        reovim_base::editor_globals::set_cmdline_was_last_drawn(false);
        let line = ccline();
        line.redraw_state.set(0);
        ui_call_cmdline_hide(line.level.get() as i64, abort);
    }
}
safe_internal_boundary!(reovim_ui_ext_cmdline_block_leave,()->(), {let slot=ex_getln_retired::c_reovim_cmdline_block();crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_free_array(slot.read());slot.write(crate::decoration::ApiArray{size:0,capacity:0,items:ptr::null_mut()});ui_call_cmdline_block_hide();});
safe_internal_boundary!(reovim_f_getcmdcomplpat,(ret:*mut Value)->(), {(*ret).set_owned_string(reovim_get_cmdline_completion_pattern())});
safe_internal_boundary!(reovim_f_getcmdcompltype,(ret:*mut Value)->(), {(*ret).set_owned_string(reovim_get_cmdline_completion())});
safe_internal_boundary!(reovim_f_getcmdline,(ret:*mut Value)->(), {(*ret).set_owned_string(command_line_c_string())});
safe_internal_boundary!(reovim_f_getcmdpos,(ret:*mut Value)->(), {(*ret).set_number(with_active_line(|line| i64::from(line.position.get().wrapping_add(1))).unwrap_or(0))});
safe_internal_boundary!(reovim_f_getcmdscreenpos,(ret:*mut Value)->(), {(*ret).set_number(with_active_line(|line| i64::from(line.screen_column.get().wrapping_add(1))).unwrap_or(0))});
safe_internal_boundary!(reovim_f_getcmdtype,(ret:*mut Value)->(), {(*ret).set_bytes(&[reovim_get_cmdline_type() as u8])});
pub(crate) fn reovim_cmdline_compl_pattern() -> *mut u8 {
    command_line::with_current(published_expansion)
        .flatten()
        .map_or(ptr::null_mut(), |xp| xp.original.get())
}
pub(crate) fn reovim_cmdline_compl_is_fuzzy() -> bool {
    command_line::with_current(published_expansion)
        .flatten()
        .is_some_and(reovim_cmdline_fuzzy_completion_supported)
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
pub extern "C-unwind" fn reovim_get_mapclear_arg(
    _context: &reovim_base::expand::Expand,
    index: i32,
) -> *mut u8 {
    if index == 0 {
        c"<buffer>".as_ptr().cast_mut().cast()
    } else {
        ptr::null_mut()
    }
}
pub extern "C-unwind" fn reovim_get_messages_arg(
    _context: &reovim_base::expand::Expand,
    index: i32,
) -> *mut u8 {
    if index == 0 {
        c"clear".as_ptr().cast_mut().cast()
    } else {
        ptr::null_mut()
    }
}
pub extern "C-unwind" fn reovim_get_retab_arg(
    _context: &reovim_base::expand::Expand,
    index: i32,
) -> *mut u8 {
    if index == 0 {
        c"-indentonly".as_ptr().cast_mut().cast()
    } else {
        ptr::null_mut()
    }
}
