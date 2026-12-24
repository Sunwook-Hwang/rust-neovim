//! Command-line storage helpers share existing Rust completion and entry kernels.
use super::ex_getln_retired;
use super::*;
use crate::autocmd::retired::apply_autocmds;
use crate::startup::globals_retired;
use crate::upcalls_l6_ui::{
    reovim_upcall_l6u_c_cmdline_block_hide as ui_call_cmdline_block_hide,
    reovim_upcall_l6u_c_cmdline_hide as ui_call_cmdline_hide,
};
use crate::value::{Value, mbyte::Position};
#[inline]
fn ccline() -> *mut c_void {
    ex_getln_retired::c_reovim_cmdline_current()
}
macro_rules! safe_internal_boundary {
    ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$body:block)=>{
        #[allow(non_snake_case, unused_variables)]
        pub(crate) fn $name($($arg:$typ),*)->$ret {
            #[allow(unused_unsafe)]
            // SAFETY: Editor-thread completion boundary helper operating on active cmdline state.
            unsafe {$body}
        }
    };
}
macro_rules! safe_boundary {
    ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$body:block)=>{
        #[allow(non_snake_case, unused_variables)]
        pub(crate) extern "C" fn $name($($arg:$typ),*)->$ret {
            #[allow(unused_unsafe)]
            // SAFETY: Editor-thread completion boundary helper operating on active cmdline state.
            unsafe {$body}
        }
    };
}
pub(super) fn init_line(first: i32, indent: i32, line: *mut c_void) {
    // SAFETY: `line` is a valid `cmdline_info_T*` on the editor main thread.
    unsafe {
        assert!(indent >= 0);
        *command_field::<bool>(line, 9) = false;
        *command_field::<i32>(line, 5) = if first == b'@' as i32 { 0 } else { first };
        *command_field::<i32>(line, 6) = if first > 0 { indent } else { 0 };
        reovim_alloc_cmdbuff(indent.wrapping_add(50));
        *command_field::<i32>(line, 2) = 0;
        *command_field::<i32>(line, 3) = 0;
        *command_load::<*mut u8>(line, 0) = 0;
        ptr::write_bytes(
            command_field::<u8>(line, 17),
            0,
            *crate::completion::ex_getln_retired::c_reovim_cmdline_enter_layout().add(2),
        );
        crate::message::reovim_sb_text_start_cmdline();
        if first <= 0 {
            let buffer = command_load::<*mut u8>(line, 0);
            ptr::write_bytes(buffer, b' ', indent as usize);
            *buffer.add(indent as usize) = 0;
            *command_field::<i32>(line, 3) = indent;
            *command_field::<i32>(line, 4) = indent;
            *command_field::<i32>(line, 2) = indent;
        }
    }
}
pub(crate) fn reovim_init_ccline(first: i32, indent: i32) {
    init_line(first, indent, ccline());
}
safe_internal_boundary!(reovim_cmd_startcol,()->i32, {command_load::<i32>(ccline(),6)+i32::from(command_load::<i32>(ccline(),5)!=0)});
safe_internal_boundary!(reovim_cmdline_at_end,()->bool, {command_load::<i32>(ccline(),3)>=command_load::<i32>(ccline(),2)});
safe_internal_boundary!(reovim_cmdline_charsize,(index:i32)->i32, {if reovim_base::editor_globals::cmdline_star()>0 {1} else {crate::options::retired::ptr2cells(command_load::<*const u8>(ccline(),0).offset(index as isize))}});
safe_internal_boundary!(reovim_cmdline_overstrike,()->bool, {command_load(ccline(),9)});
safe_internal_boundary!(reovim_cmdline_init,()->(), {ptr::write_bytes(ccline().cast::<u8>(),0,crate::options::CMDLINE_STRUCTURE_SIZE)});
safe_internal_boundary!(reovim_get_cmdline_firstc,()->i32, {command_load(ccline(),5)});
pub fn reovim_get_cmdline_info() -> *mut c_void {
    ccline()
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
safe_internal_boundary!(reovim_is_in_cmdwin,()->bool, {reovim_base::editor_globals::cmdwin_type()!=0 && reovim_get_cmdline_type()==0});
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
safe_internal_boundary!(reovim_getcmdline,(first:i32,count:i32,indent:i32)->*mut u8, {reovim_command_line_enter(first,count,indent,true)});
safe_internal_boundary!(reovim_save_cmdline,(saved:*mut c_void)->(), {ptr::copy_nonoverlapping(ccline().cast::<u8>(),saved.cast::<u8>(),crate::options::CMDLINE_STRUCTURE_SIZE);ptr::write_bytes(ccline().cast::<u8>(),0,crate::options::CMDLINE_STRUCTURE_SIZE);*command_field::<*mut c_void>(ccline(),19)=saved;*command_field::<*mut u8>(ccline(),0)=ptr::null_mut()});
safe_internal_boundary!(reovim_restore_cmdline,(saved:*const c_void)->(), {ptr::copy_nonoverlapping(saved.cast::<u8>(),ccline().cast::<u8>(),crate::options::CMDLINE_STRUCTURE_SIZE)});
pub(super) fn save_view(window: *mut c_void, state: *mut c_void) {
    // SAFETY: Caller passes valid `win_T` and `viewstate_T` pointers on the editor thread.
    unsafe {
        let offsets = crate::completion::ex_getln_retired::c_reovim_search_view_fields();
        for i in 0..7 {
            field::<i32>(state, *offsets.add(i * 2 + 1)).write(load(window, *offsets.add(i * 2)));
        }
    }
}
pub(crate) fn reovim_save_viewstate(window: *mut c_void, state: *mut c_void) {
    save_view(window, state);
}
safe_internal_boundary!(reovim_restore_viewstate,(window:*mut c_void,state:*mut c_void)->(), {let offsets=crate::completion::ex_getln_retired::c_reovim_search_view_fields();for i in 0..7 {field::<i32>(window,*offsets.add(i*2)).write(load(state,*offsets.add(i*2+1)));}});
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
safe_internal_boundary!(reovim_ui_ext_cmdline_hide,(abort:bool)->(), {if crate::upcalls_l6_ui::reovim_upcall_l6u_has(0) {reovim_base::editor_globals::set_cmdline_was_last_drawn(false);*command_field::<i32>(ccline(),22)=0;ui_call_cmdline_hide(command_load::<i32>(ccline(),18) as i64,abort);}});
safe_internal_boundary!(reovim_ui_ext_cmdline_block_leave,()->(), {let slot=ex_getln_retired::c_reovim_cmdline_block();crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_free_array(slot.read());slot.write(crate::decoration::ApiArray{size:0,capacity:0,items:ptr::null_mut()});ui_call_cmdline_block_hide();});
safe_internal_boundary!(reovim_f_getcmdcomplpat,(ret:*mut Value)->(), {(*ret).kind=2;(*ret).data.string=reovim_get_cmdline_completion_pattern()});
safe_internal_boundary!(reovim_f_getcmdcompltype,(ret:*mut Value)->(), {(*ret).kind=2;(*ret).data.string=reovim_get_cmdline_completion()});
safe_internal_boundary!(reovim_f_getcmdline,(ret:*mut Value)->(), {(*ret).kind=2;(*ret).data.string=reovim_get_cmdline_str()});
safe_internal_boundary!(reovim_f_getcmdpos,(ret:*mut Value)->(), {let line=reovim_get_ccline_ptr();(*ret).data.number=if line.is_null() {0} else {command_load::<i32>(line,3).wrapping_add(1) as i64}});
safe_internal_boundary!(reovim_f_getcmdscreenpos,(ret:*mut Value)->(), {let line=reovim_get_ccline_ptr();(*ret).data.number=if line.is_null() {0} else {command_load::<i32>(line,4).wrapping_add(1) as i64}});
safe_internal_boundary!(reovim_f_getcmdtype,(ret:*mut Value)->(), {(*ret).kind=2;let value=crate::options::retired::xmalloc(2);*value=reovim_get_cmdline_type() as u8;*value.add(1)=0;(*ret).data.string=value});
safe_boundary!(reovim_ExpandInit,(xp:*mut c_void)->(), {ptr::write_bytes(xp.cast::<u8>(),0,ex_getln_retired::EXPAND_SIZE);*field::<i32>(xp,crate::options::EXPAND_BACKSLASH)=0;*field::<i32>(xp,crate::options::EXPAND_PREFIX)=0;*field::<i32>(xp,crate::options::EXPAND_FILE_COUNT)= -1;});
safe_boundary!(reovim_clear_cmdline_orig,()->(), {let slot=crate::completion::retired::reovim_completion_original_slot();crate::allocation::xfree((*slot).cast());*slot=ptr::null_mut();});
safe_boundary!(reovim_cmdline_compl_pattern,()->*mut u8, {let xp=command_load::<*mut c_void>(ccline(),10);if xp.is_null() {ptr::null_mut()} else {load(xp,crate::options::EXPAND_ORIGINAL)}});
safe_boundary!(reovim_cmdline_compl_is_fuzzy,()->bool, {let xp=command_load::<*mut c_void>(ccline(),10);!xp.is_null()&&reovim_cmdline_fuzzy_completion_supported(xp)});
safe_boundary!(reovim_cmdline_pum_cleanup,(line:*mut c_void)->(), {reovim_cmdline_pum_remove(false);reovim_wildmenu_cleanup(line)});
safe_boundary!(reovim_cmdline_compl_use_pum,(need_menu:bool)->bool, {(need_menu&&reovim_base::editor_globals::WOP_FLAGS.intersects(ex_getln_retired::K_OPT_WOP_FLAG_PUM)&&!(crate::upcalls_l6_ui::reovim_upcall_l6u_has(0)&&(*globals_retired::cmdline_win.get().cast_const().cast::<*mut c_void>()).is_null()))||crate::upcalls_l6_ui::reovim_upcall_l6u_has(3)||(crate::upcalls_l6_ui::reovim_upcall_l6u_has(0)&&ex_getln_retired::reovim_command_popup_ui())});
pub extern "C-unwind" fn reovim_get_mapclear_arg(_context: *mut c_void, index: i32) -> *mut u8 {
    if index == 0 {
        c"<buffer>".as_ptr().cast_mut().cast()
    } else {
        ptr::null_mut()
    }
}
pub extern "C-unwind" fn reovim_get_messages_arg(_context: *mut c_void, index: i32) -> *mut u8 {
    if index == 0 {
        c"clear".as_ptr().cast_mut().cast()
    } else {
        ptr::null_mut()
    }
}
pub extern "C-unwind" fn reovim_get_retab_arg(_context: *mut c_void, index: i32) -> *mut u8 {
    if index == 0 {
        c"-indentonly".as_ptr().cast_mut().cast()
    } else {
        ptr::null_mut()
    }
}

pub(crate) use reovim_cmdline_init as cmdline_init;
