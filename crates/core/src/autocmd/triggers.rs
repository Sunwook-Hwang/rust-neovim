//! Terminal/UI/filetype triggers retain their independent reentrancy and saved-state rules.
use super::{context::ContextHost, dispatch, field};
use crate::{
    event::multiqueue::{self, Event},
    value::{self, expression::evaluator::parser::SavedEvent},
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
#[repr(C)]
pub struct TriggerHost {
    pub context: *const ContextHost,
    pub pending: *mut i32,
    pub starting: *const i32,
    pub secure: *mut i32,
    pub ui_recursive: *mut bool,
    pub focus_recursive: *mut bool,
    pub last_time: *mut u64,
    pub filetype_recursive: *mut i32,
    pub events: [i32; 7],
    pub no_screen: i32,
    pub filename: usize,
    pub now: unsafe extern "C-unwind" fn() -> u64,
    pub check_timestamps: unsafe extern "C-unwind" fn(i32) -> i32,
    pub resume_handler: unsafe extern "C" fn(*mut *mut c_void),
}
unsafe fn apply(h: &TriggerHost, event: i32, buf: *mut c_void) {
    unsafe {
        dispatch::apply(
            &*(*(*h.context).engine).dispatch,
            event,
            ptr::null_mut(),
            ptr::null_mut(),
            false,
            buf,
            ptr::null_mut(),
        );
    }
}
unsafe fn current(h: &TriggerHost) -> *mut c_void {
    unsafe {
        *(*(*(*(*(*(*h.context).engine).execution).registration).groups).metadata).current_buffer
    }
}
macro_rules! export {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Host and inputs follow the canonical Native state and callback lifetime contracts.
 #[unsafe(no_mangle)] pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const TriggerHost)->$ret{unsafe{let $h=&*host;$body}}
 };
}
export!(reovim_autocmd_resume,(_argv:*mut *mut c_void)->(),h,{
    apply(h,h.events[0],ptr::null_mut());
    *h.pending=0;
});
export!(reovim_autocmd_suspend_resume,(suspend:bool)->(),h,{
    if suspend && *h.pending==0 {
        *h.pending = -1;
        apply(h,h.events[1],ptr::null_mut());
        *h.pending=1;
    } else if !suspend && *h.pending==1 {
        *h.pending = -1;
        let context=&*h.context;
        multiqueue::reovim_multiqueue_put_event(*(*context.command_host).parent,Event{handler:Some(h.resume_handler),argv:[ptr::null_mut();10]},(*context.engine).allocation);
    }
});
export!(reovim_autocmd_ui,(chanid:u64,attached:bool)->(),h,{
    if *h.starting==h.no_screen || *h.ui_recursive {return;}
    *h.ui_recursive=true;
    let context=&*h.context;
    let mut saved=MaybeUninit::<SavedEvent>::uninit();
    let dict=(context.get_event)(saved.as_mut_ptr());
    debug_assert!(chanid<i64::MAX as u64);
    let registry=&*(*(*(*context.engine).execution).registration).groups;
    let values=(*(*registry.registry).expression).value;
    value::reovim_tv_dict_add_nr(values,dict,c"chan".as_ptr().cast(),4,chanid as i64);
    value::reovim_tv_dict_set_keys_readonly(values,dict);
    apply(h,h.events[if attached{2}else{3}],current(h));
    (context.restore_event)(dict,saved.as_mut_ptr());
    *h.ui_recursive=false;
});
export!(reovim_autocmd_focus,(gained:bool)->(),h,{
    if *h.focus_recursive {return;}
    *h.focus_recursive=true;
    apply(h,h.events[if gained{4}else{5}],current(h));
    if gained && (*h.last_time).wrapping_add(2000)<(h.now)() {
        (h.check_timestamps)(1);
        *h.last_time=(h.now)();
    }
    *h.focus_recursive=false;
});
export!(reovim_autocmd_filetype,(buf:*mut c_void,force:bool)->bool,h,{
    if *h.filetype_recursive>0 && !force {return false;}
    let saved=*h.secure;
    *h.secure=0;
    *h.filetype_recursive+=1;
    let engine=&*(*h.context).engine;
    *field::<bool>(buf,engine.buffer[1])=true;
    let ret=dispatch::apply(&*engine.dispatch,h.events[6],*field::<*mut u8>(buf,engine.buffer[8]),*field::<*mut u8>(buf,h.filename),force || *h.filetype_recursive==1,buf,ptr::null_mut());
    *h.filetype_recursive-=1;
    *h.secure=saved;
    ret
});
crate::foundations::layout!(
    reovim_autocmd_trigger_layout,
    TriggerHost {
        context,
        pending,
        starting,
        secure,
        ui_recursive,
        focus_recursive,
        last_time,
        filetype_recursive,
        events,
        no_screen,
        filename,
        now,
        check_timestamps,
        resume_handler
    }
);
crate::foundations::layout!(reovim_autocmd_trigger_saved_layout, SavedEvent {});
