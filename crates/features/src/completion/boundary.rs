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
pub type BoundaryHost = u8;
#[inline]
fn ccline() -> *mut c_void {
    (&raw mut ex_getln_retired::CCLINE).cast()
}
macro_rules! internal_boundary {
    ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$s:ident,$h:ident,$body:block)=>{
        /// # Safety
        /// Native borrowed line/view/value storage and callbacks retain their contracts.
        #[allow(unused_variables)]
        pub unsafe extern "C" fn $name($($arg:$typ,)*$s:*const BoundaryHost)->$ret {
            #[allow(unused_unsafe)]
            unsafe {let $h=&*crate::host_tables::option().cast::<crate::options::OptionHost>();$body}
        }
    };
}
macro_rules! boundary {
    ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$s:ident,$h:ident,$body:block)=>{
        /// # Safety
        /// Native borrowed line/view/value storage and callbacks retain their contracts.
        #[unsafe(no_mangle)]
        #[allow(unused_variables)]
        pub unsafe extern "C" fn $name($($arg:$typ,)*$s:*const BoundaryHost)->$ret {
            #[allow(unused_unsafe)]
            unsafe {let $h=&*crate::host_tables::option().cast::<crate::options::OptionHost>();$body}
        }
    };
}
pub(super) unsafe fn init_line(first: i32, indent: i32, h: &OptionHost, line: *mut c_void) {
    unsafe {
        assert!(indent >= 0);
        *command_field::<i32>(h, line, 9) = 0;
        *command_field::<i32>(h, line, 5) = if first == b'@' as i32 { 0 } else { first };
        *command_field::<i32>(h, line, 6) = if first > 0 { indent } else { 0 };
        reovim_alloc_cmdbuff(indent.wrapping_add(50), h);
        *command_field::<i32>(h, line, 2) = 0;
        *command_field::<i32>(h, line, 3) = 0;
        *command_load::<*mut u8>(h, line, 0) = 0;
        ptr::write_bytes(
            command_field::<u8>(h, line, 17),
            0,
            *crate::completion::ex_getln_retired::c_reovim_cmdline_enter_layout().add(2),
        );
        crate::options::retired::sb_text_start_cmdline();
        if first <= 0 {
            let buffer = command_load::<*mut u8>(h, line, 0);
            ptr::write_bytes(buffer, b' ', indent as usize);
            *buffer.add(indent as usize) = 0;
            *command_field::<i32>(h, line, 3) = indent;
            *command_field::<i32>(h, line, 4) = indent;
            *command_field::<i32>(h, line, 2) = indent;
        }
    }
}
internal_boundary!(reovim_init_ccline,(first:i32,indent:i32)->(),s,h,{let _=s;init_line(first,indent,h,ccline())});
internal_boundary!(reovim_cmd_startcol,()->i32,s,h,{command_load::<i32>(h,ccline(),6)+i32::from(command_load::<i32>(h,ccline(),5)!=0)});
internal_boundary!(reovim_cmdline_at_end,()->bool,s,h,{command_load::<i32>(h,ccline(),3)>=command_load::<i32>(h,ccline(),2)});
internal_boundary!(reovim_cmdline_charsize,(index:i32)->i32,s,h,{if *h.cmdline_stars()>0 {1} else {crate::options::retired::ptr2cells(command_load::<*const u8>(h,ccline(),0).offset(index as isize))}});
internal_boundary!(reovim_cmdline_overstrike,()->bool,s,h,{command_load::<i32>(h,ccline(),9)!=0});
internal_boundary!(reovim_cmdline_init,()->(),s,h,{ptr::write_bytes(ccline().cast::<u8>(),0,crate::options::CMDLINE_STRUCTURE_SIZE)});
internal_boundary!(reovim_get_cmdline_firstc,()->i32,s,h,{command_load(h,ccline(),5)});
internal_boundary!(reovim_get_cmdline_info,()->*mut c_void,s,h,{let _=h;ccline()});
internal_boundary!(reovim_get_cmdline_last_prompt_id,()->u32,s,h,{let _=h;ex_getln_retired::LAST_PROMPT_ID});
internal_boundary!(reovim_cmdpreview_get_bufnr,()->i32,s,h,{let _=h;ex_getln_retired::CMDPREVIEW_BUFNR});
internal_boundary!(reovim_cmdpreview_get_ns,()->i32,s,h,{let _=h;ex_getln_retired::CMDPREVIEW_NS});
internal_boundary!(reovim_get_text_locked_msg,()->*const u8,s,h,{if *h.cmdline_window_type()!=0 {(&raw const globals_retired::e_cmdwin).cast()} else {(&raw const globals_retired::e_textlock).cast()}});
internal_boundary!(reovim_text_locked_msg,()->(),s,h,{crate::options::retired::error_message(crate::options::retired::translate(reovim_get_text_locked_msg(s)))});
internal_boundary!(reovim_is_in_cmdwin,()->bool,s,h,{let _=s;*h.cmdline_window_type()!=0 && reovim_get_cmdline_type(h)==0});
internal_boundary!(reovim_getcmdline,(first:i32,count:i32,indent:i32)->*mut u8,s,h,{let _=s;reovim_command_line_enter(first,count,indent,true,h)});
internal_boundary!(reovim_save_cmdline,(saved:*mut c_void)->(),s,h,{ptr::copy_nonoverlapping(ccline().cast::<u8>(),saved.cast::<u8>(),crate::options::CMDLINE_STRUCTURE_SIZE);ptr::write_bytes(ccline().cast::<u8>(),0,crate::options::CMDLINE_STRUCTURE_SIZE);*command_field::<*mut c_void>(h,ccline(),19)=saved;*command_field::<*mut u8>(h,ccline(),0)=ptr::null_mut()});
internal_boundary!(reovim_restore_cmdline,(saved:*const c_void)->(),s,h,{ptr::copy_nonoverlapping(saved.cast::<u8>(),ccline().cast::<u8>(),crate::options::CMDLINE_STRUCTURE_SIZE)});
pub(super) unsafe fn save_view(window: *mut c_void, state: *mut c_void, _h: &OptionHost) {
    unsafe {
        let offsets = crate::completion::ex_getln_retired::c_reovim_search_view_fields();
        for i in 0..7 {
            field::<i32>(state, *offsets.add(i * 2 + 1)).write(load(window, *offsets.add(i * 2)));
        }
    }
}
internal_boundary!(reovim_save_viewstate,(window:*mut c_void,state:*mut c_void)->(),s,h,{let _=s;save_view(window,state,h)});
internal_boundary!(reovim_restore_viewstate,(window:*mut c_void,state:*mut c_void)->(),s,h,{let _=s;let offsets=crate::completion::ex_getln_retired::c_reovim_search_view_fields();for i in 0..7 {field::<i32>(window,*offsets.add(i*2)).write(load(state,*offsets.add(i*2+1)));}});
internal_boundary!(reovim_init_incsearch_state,(state:*mut c_void)->(),s,h,{
    let _=s;let w=&*h.windows();let window=*w.current_win();let offsets=crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();let cursor=load::<Position>(window,w.win_cursor());
    *field::<i32>(state,*offsets.add(9))=load(window,crate::value::window::WIN_HANDLE);
    for i in [0,1,6] {field::<Position>(state,*offsets.add(i)).write(cursor);}
    for i in [2,5] {*field::<bool>(state,*offsets.add(i))=false;}
    *field::<i32>(state,*offsets.add(4))= *h.magic_override();
    field::<Position>(state,*offsets.add(7)).write(Position{line:0,col:0,extra:0});
    save_view(window,field::<c_void>(state,*offsets.add(8)),h);save_view(window,field::<c_void>(state,*offsets.add(3)),h);
});
internal_boundary!(reovim_trigger_cmd_autocmd,(character:i32,event:i32)->(),s,h,{let mut name=[character as u8,0];apply_autocmds(event,name.as_mut_ptr(),name.as_mut_ptr(),false,*(*h.windows()).current_buf());});
internal_boundary!(reovim_ui_ext_cmdline_hide,(abort:bool)->(),s,h,{if crate::options::retired::cmdline_external_ui() {*(&raw mut globals_retired::cmdline_was_last_drawn).cast::<bool>()=false;*command_field::<i32>(h,ccline(),22)=0;ui_call_cmdline_hide(command_load::<i32>(h,ccline(),18) as i64,abort);}});
internal_boundary!(reovim_ui_ext_cmdline_block_leave,()->(),s,h,{let slot=ex_getln_retired::c_reovim_cmdline_block();crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_free_array(slot.read());slot.write(crate::decoration::ApiArray{size:0,capacity:0,items:ptr::null_mut()});ui_call_cmdline_block_hide();});
internal_boundary!(reovim_f_getcmdcomplpat,(ret:*mut Value)->(),s,h,{let _=s;(*ret).kind=2;(*ret).data.string=reovim_get_cmdline_completion_pattern(h)});
internal_boundary!(reovim_f_getcmdcompltype,(ret:*mut Value)->(),s,h,{let _=s;(*ret).kind=2;(*ret).data.string=reovim_get_cmdline_completion(h)});
internal_boundary!(reovim_f_getcmdline,(ret:*mut Value)->(),s,h,{let _=s;(*ret).kind=2;(*ret).data.string=reovim_get_cmdline_str(h)});
internal_boundary!(reovim_f_getcmdpos,(ret:*mut Value)->(),s,h,{let _=s;let line=reovim_get_ccline_ptr(h);(*ret).data.number=if line.is_null() {0} else {command_load::<i32>(h,line,3).wrapping_add(1) as i64}});
internal_boundary!(reovim_f_getcmdscreenpos,(ret:*mut Value)->(),s,h,{let _=s;let line=reovim_get_ccline_ptr(h);(*ret).data.number=if line.is_null() {0} else {command_load::<i32>(h,line,4).wrapping_add(1) as i64}});
internal_boundary!(reovim_f_getcmdtype,(ret:*mut Value)->(),s,h,{let _=s;(*ret).kind=2;let value=crate::options::retired::xmalloc(2);*value=reovim_get_cmdline_type(h) as u8;*value.add(1)=0;(*ret).data.string=value});
boundary!(reovim_ExpandInit,(xp:*mut c_void)->(),s,h,{ptr::write_bytes(xp.cast::<u8>(),0,ex_getln_retired::EXPAND_SIZE);*field::<i32>(xp,crate::options::EXPAND_BACKSLASH)=0;*field::<i32>(xp,crate::options::EXPAND_PREFIX)=0;*field::<i32>(xp,crate::options::EXPAND_FILE_COUNT)= -1;});
boundary!(reovim_clear_cmdline_orig,()->(),s,h,{let _=s;let slot=crate::completion::retired::reovim_completion_original_slot();crate::allocation::xfree((*slot).cast());*slot=ptr::null_mut();});
boundary!(reovim_cmdline_compl_pattern,()->*mut u8,s,h,{let xp=command_load::<*mut c_void>(h,ccline(),10);if xp.is_null() {ptr::null_mut()} else {load(xp,crate::options::EXPAND_ORIGINAL)}});
boundary!(reovim_cmdline_compl_is_fuzzy,()->bool,s,h,{let xp=command_load::<*mut c_void>(h,ccline(),10);!xp.is_null()&&reovim_cmdline_fuzzy_completion_supported(xp,h)});
boundary!(reovim_cmdline_pum_cleanup,(line:*mut c_void)->(),s,h,{let _=s;reovim_cmdline_pum_remove(false,h);reovim_wildmenu_cleanup(line,h)});
boundary!(reovim_cmdline_compl_use_pum,(need_menu:bool)->bool,s,h,{(need_menu&&*h.wildoption_flags()&ex_getln_retired::K_OPT_WOP_FLAG_PUM!=0&&!(crate::options::retired::cmdline_external_ui()&&(*(&raw const globals_retired::cmdline_win).cast::<*mut c_void>()).is_null()))||crate::options::retired::completion_external_wildmenu()||(crate::options::retired::cmdline_external_ui()&&ex_getln_retired::reovim_command_popup_ui())});
boundary!(reovim_get_mapclear_arg,(context:*mut c_void,index:i32)->*mut u8,s,h,{let _=(context,s,h);if index==0 {c"<buffer>".as_ptr().cast_mut().cast()} else {ptr::null_mut()}});
boundary!(reovim_get_messages_arg,(context:*mut c_void,index:i32)->*mut u8,s,h,{let _=(context,s,h);if index==0 {c"clear".as_ptr().cast_mut().cast()} else {ptr::null_mut()}});
boundary!(reovim_get_retab_arg,(context:*mut c_void,index:i32)->*mut u8,s,h,{let _=(context,s,h);if index==0 {c"-indentonly".as_ptr().cast_mut().cast()} else {ptr::null_mut()}});

pub unsafe fn cmdline_init() {
    unsafe { reovim_cmdline_init(crate::host_tables::command_boundary()) }
}
