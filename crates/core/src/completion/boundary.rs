//! Command-line storage helpers share existing Rust completion and entry kernels.
use super::*;
use crate::value::{Value, mbyte::Position};
#[repr(C)]
pub struct BoundaryHost {
    pub base: *const OptionHost,
    pub line: *mut c_void,
    pub prompt_sequence: *const u32,
    pub preview_buffer: *const i32,
    pub preview_namespace: *const i32,
    pub lock_error: *const u8,
    pub window_lock_error: *const u8,
    pub was_drawn: *mut bool,
    pub hide: unsafe extern "C" fn(i64, bool),
    pub block_hide: unsafe extern "C" fn(),
    pub free_array: unsafe extern "C" fn(crate::decoration::ApiArray),
    pub apply_event: unsafe extern "C" fn(i32, *const u8, *const u8, bool, *mut c_void) -> bool,
    pub popup_ui: unsafe extern "C" fn() -> bool,
    pub command_window: *const *mut c_void,
    pub wildmenu_popup: u32,
    pub expansion_size: usize,
}
macro_rules! internal_boundary {
    ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$s:ident,$h:ident,$body:block)=>{
        /// # Safety
        /// Native borrowed line/view/value storage and callbacks retain their contracts.
        pub unsafe extern "C" fn $name($($arg:$typ,)*host:*const BoundaryHost)->$ret {
            unsafe {let $s=&*host;#[allow(unused_variables)] let $h=&*$s.base;$body}
        }
    };
}
macro_rules! boundary {
    ($name:ident,($($arg:ident:$typ:ty),*)->$ret:ty,$s:ident,$h:ident,$body:block)=>{
        /// # Safety
        /// Native borrowed line/view/value storage and callbacks retain their contracts.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg:$typ,)*host:*const BoundaryHost)->$ret {
            unsafe {let $s=&*host;#[allow(unused_variables)] let $h=&*$s.base;$body}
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
internal_boundary!(reovim_init_ccline,(first:i32,indent:i32)->(),s,h,{let _=s;init_line(first,indent,h,s.line)});
internal_boundary!(reovim_cmd_startcol,()->i32,s,h,{command_load::<i32>(h,s.line,6)+i32::from(command_load::<i32>(h,s.line,5)!=0)});
internal_boundary!(reovim_cmdline_at_end,()->bool,s,h,{command_load::<i32>(h,s.line,3)>=command_load::<i32>(h,s.line,2)});
internal_boundary!(reovim_cmdline_charsize,(index:i32)->i32,s,h,{if *h.cmdline_stars>0 {1} else {crate::options::retired::ptr2cells(command_load::<*const u8>(h,s.line,0).offset(index as isize))}});
internal_boundary!(reovim_cmdline_overstrike,()->bool,s,h,{command_load::<i32>(h,s.line,9)!=0});
internal_boundary!(reovim_cmdline_init,()->(),s,h,{ptr::write_bytes(s.line.cast::<u8>(),0,crate::options::CMDLINE_STRUCTURE_SIZE)});
internal_boundary!(reovim_get_cmdline_firstc,()->i32,s,h,{command_load(h,s.line,5)});
internal_boundary!(reovim_get_cmdline_info,()->*mut c_void,s,h,{let _=h;s.line});
internal_boundary!(reovim_get_cmdline_last_prompt_id,()->u32,s,h,{let _=h;*s.prompt_sequence});
internal_boundary!(reovim_cmdpreview_get_bufnr,()->i32,s,h,{let _=h;*s.preview_buffer});
internal_boundary!(reovim_cmdpreview_get_ns,()->i32,s,h,{let _=h;*s.preview_namespace});
internal_boundary!(reovim_get_text_locked_msg,()->*const u8,s,h,{if *h.cmdline_window_type!=0 {s.window_lock_error} else {s.lock_error}});
internal_boundary!(reovim_text_locked_msg,()->(),s,h,{crate::options::retired::error_message(crate::options::retired::translate(reovim_get_text_locked_msg(s)))});
internal_boundary!(reovim_is_in_cmdwin,()->bool,s,h,{let _=s;*h.cmdline_window_type!=0 && reovim_get_cmdline_type(h)==0});
internal_boundary!(reovim_getcmdline,(first:i32,count:i32,indent:i32)->*mut u8,s,h,{let _=s;reovim_command_line_enter(first,count,indent,true,h)});
internal_boundary!(reovim_save_cmdline,(saved:*mut c_void)->(),s,h,{ptr::copy_nonoverlapping(s.line.cast::<u8>(),saved.cast::<u8>(),crate::options::CMDLINE_STRUCTURE_SIZE);ptr::write_bytes(s.line.cast::<u8>(),0,crate::options::CMDLINE_STRUCTURE_SIZE);*command_field::<*mut c_void>(h,s.line,19)=saved;*command_field::<*mut u8>(h,s.line,0)=ptr::null_mut()});
internal_boundary!(reovim_restore_cmdline,(saved:*const c_void)->(),s,h,{ptr::copy_nonoverlapping(saved.cast::<u8>(),s.line.cast::<u8>(),crate::options::CMDLINE_STRUCTURE_SIZE)});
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
    let _=s;let w=&*h.windows;let window=*w.current_win;let offsets=crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();let cursor=load::<Position>(window,w.win_cursor);
    *field::<i32>(state,*offsets.add(9))=load(window,w.win_handle);
    for i in [0,1,6] {field::<Position>(state,*offsets.add(i)).write(cursor);}
    for i in [2,5] {*field::<bool>(state,*offsets.add(i))=false;}
    *field::<i32>(state,*offsets.add(4))= *h.magic_override;
    field::<Position>(state,*offsets.add(7)).write(Position{line:0,col:0,extra:0});
    save_view(window,field::<c_void>(state,*offsets.add(8)),h);save_view(window,field::<c_void>(state,*offsets.add(3)),h);
});
internal_boundary!(reovim_trigger_cmd_autocmd,(character:i32,event:i32)->(),s,h,{let name=[character as u8,0];(s.apply_event)(event,name.as_ptr(),name.as_ptr(),false,*(*h.windows).current_buf);});
internal_boundary!(reovim_ui_ext_cmdline_hide,(abort:bool)->(),s,h,{if crate::options::retired::cmdline_external_ui() {*s.was_drawn=false;*command_field::<i32>(h,s.line,22)=0;(s.hide)(command_load::<i32>(h,s.line,18) as i64,abort);}});
internal_boundary!(reovim_ui_ext_cmdline_block_leave,()->(),s,h,{let slot=crate::completion::ex_getln_retired::c_reovim_cmdline_block();(s.free_array)(slot.read());slot.write(crate::decoration::ApiArray{size:0,capacity:0,items:ptr::null_mut()});(s.block_hide)();});
internal_boundary!(reovim_f_getcmdcomplpat,(ret:*mut Value)->(),s,h,{let _=s;(*ret).kind=2;(*ret).data.string=reovim_get_cmdline_completion_pattern(h)});
internal_boundary!(reovim_f_getcmdcompltype,(ret:*mut Value)->(),s,h,{let _=s;(*ret).kind=2;(*ret).data.string=reovim_get_cmdline_completion(h)});
internal_boundary!(reovim_f_getcmdline,(ret:*mut Value)->(),s,h,{let _=s;(*ret).kind=2;(*ret).data.string=reovim_get_cmdline_str(h)});
internal_boundary!(reovim_f_getcmdpos,(ret:*mut Value)->(),s,h,{let _=s;let line=reovim_get_ccline_ptr(h);(*ret).data.number=if line.is_null() {0} else {command_load::<i32>(h,line,3).wrapping_add(1) as i64}});
internal_boundary!(reovim_f_getcmdscreenpos,(ret:*mut Value)->(),s,h,{let _=s;let line=reovim_get_ccline_ptr(h);(*ret).data.number=if line.is_null() {0} else {command_load::<i32>(h,line,4).wrapping_add(1) as i64}});
internal_boundary!(reovim_f_getcmdtype,(ret:*mut Value)->(),s,h,{let _=s;(*ret).kind=2;let value=crate::options::retired::xmalloc(2);*value=reovim_get_cmdline_type(h) as u8;*value.add(1)=0;(*ret).data.string=value});
boundary!(reovim_ExpandInit,(xp:*mut c_void)->(),s,h,{ptr::write_bytes(xp.cast::<u8>(),0,s.expansion_size);*field::<i32>(xp,crate::options::EXPAND_BACKSLASH)=0;*field::<i32>(xp,crate::options::EXPAND_PREFIX)=0;*field::<i32>(xp,crate::options::EXPAND_FILE_COUNT)= -1;});
boundary!(reovim_clear_cmdline_orig,()->(),s,h,{let _=s;let slot=crate::completion::retired::reovim_completion_original_slot();((*(*h.windows).values).free)((*slot).cast());*slot=ptr::null_mut();});
boundary!(reovim_cmdline_compl_pattern,()->*mut u8,s,h,{let xp=command_load::<*mut c_void>(h,s.line,10);if xp.is_null() {ptr::null_mut()} else {load(xp,crate::options::EXPAND_ORIGINAL)}});
boundary!(reovim_cmdline_compl_is_fuzzy,()->bool,s,h,{let xp=command_load::<*mut c_void>(h,s.line,10);!xp.is_null()&&reovim_cmdline_fuzzy_completion_supported(xp,h)});
boundary!(reovim_cmdline_pum_cleanup,(line:*mut c_void)->(),s,h,{let _=s;reovim_cmdline_pum_remove(false,h);reovim_wildmenu_cleanup(line,h)});
boundary!(reovim_cmdline_compl_use_pum,(need_menu:bool)->bool,s,h,{(need_menu&&*h.wildoption_flags&s.wildmenu_popup!=0&&!(crate::options::retired::cmdline_external_ui()&&(*s.command_window).is_null()))||crate::options::retired::completion_external_wildmenu()||(crate::options::retired::cmdline_external_ui()&&(s.popup_ui)())});
boundary!(reovim_get_mapclear_arg,(context:*mut c_void,index:i32)->*mut u8,s,h,{let _=(context,s,h);if index==0 {c"<buffer>".as_ptr().cast_mut().cast()} else {ptr::null_mut()}});
boundary!(reovim_get_messages_arg,(context:*mut c_void,index:i32)->*mut u8,s,h,{let _=(context,s,h);if index==0 {c"clear".as_ptr().cast_mut().cast()} else {ptr::null_mut()}});
boundary!(reovim_get_retab_arg,(context:*mut c_void,index:i32)->*mut u8,s,h,{let _=(context,s,h);if index==0 {c"-indentonly".as_ptr().cast_mut().cast()} else {ptr::null_mut()}});
crate::foundations::layout!(
    reovim_command_boundary_layout,
    BoundaryHost {
        base,
        line,
        prompt_sequence,
        preview_buffer,
        preview_namespace,
        lock_error,
        window_lock_error,
        was_drawn,
        hide,
        block_hide,
        free_array,
        apply_event,
        popup_ui,
        command_window,
        wildmenu_popup,
        expansion_size
    }
);

pub(crate) unsafe fn cmdline_init() {
    unsafe { reovim_cmdline_init(crate::host_tables::command_boundary()) }
}
