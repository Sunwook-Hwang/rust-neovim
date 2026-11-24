//! Terminal/UI/filetype triggers retain their independent reentrancy and saved-state rules.
use super::{dispatch, field};
use crate::{
    event::multiqueue::{self, Event},
    value::{self, expression::evaluator::parser::SavedEvent},
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
unsafe fn apply(event: i32, buf: *mut c_void) {
    unsafe {
        dispatch::apply(
            &*crate::autocmd::engine::DISPATCH,
            event,
            ptr::null_mut(),
            ptr::null_mut(),
            false,
            buf,
            ptr::null_mut(),
        );
    }
}
unsafe fn current() -> *mut c_void {
    unsafe { *super::CURRENT_BUFFER }
}
macro_rules! export {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Host and inputs follow the canonical Native state and callback lifetime contracts.
 #[unsafe(no_mangle)] pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*_h:*const core::ffi::c_void)->$ret{unsafe{$body}}
 };
}
export!(reovim_autocmd_resume,(_argv:*mut *mut c_void)->(),{
    apply(EVENTS[0],ptr::null_mut());
    *PENDING=0;
});
export!(reovim_autocmd_suspend_resume,(suspend:bool)->(),{
    if suspend && *PENDING==0 {
        *PENDING = -1;
        apply(EVENTS[1],ptr::null_mut());
        *PENDING=1;
    } else if !suspend && *PENDING==1 {
        *PENDING = -1;
        multiqueue::reovim_multiqueue_put_event(*crate::autocmd::commands::PARENT,Event{handler:Some(super::retired::vimresume_event),argv:[ptr::null_mut();10]},crate::autocmd::engine::ALLOCATION);
    }
});
export!(reovim_autocmd_ui,(chanid:u64,attached:bool)->(),{
    if *STARTING==NO_SCREEN || *UI_RECURSIVE {return;}
    *UI_RECURSIVE=true;
    let mut saved=MaybeUninit::<SavedEvent>::uninit();
    let dict:*mut crate::value::Dict=super::retired::get_v_event(saved.as_mut_ptr().cast()).cast();
    debug_assert!(chanid<i64::MAX as u64);
    let values=(*crate::autocmd::registry::EXPRESSION).value;
    value::reovim_tv_dict_add_nr(values,dict,c"chan".as_ptr().cast(),4,chanid as i64);
    value::reovim_tv_dict_set_keys_readonly(values,dict);
    apply(EVENTS[if attached{2}else{3}],current());
    super::retired::restore_v_event(dict.cast(),saved.as_mut_ptr().cast());
    *UI_RECURSIVE=false;
});
export!(reovim_autocmd_focus,(gained:bool)->(),{
    if *FOCUS_RECURSIVE {return;}
    *FOCUS_RECURSIVE=true;
    apply(EVENTS[if gained{4}else{5}],current());
    if gained && (*LAST_TIME).wrapping_add(2000)<super::retired::os_now() {
        super::retired::check_timestamps(1);
        *LAST_TIME=super::retired::os_now();
    }
    *FOCUS_RECURSIVE=false;
});
export!(reovim_autocmd_filetype,(buf:*mut c_void,force:bool)->bool,{
    if *FILETYPE_RECURSIVE>0 && !force {return false;}
    let saved=*SECURE;
    *SECURE=0;
    *FILETYPE_RECURSIVE+=1;
    let engine=&*crate::autocmd::context::ENGINE;
    *field::<bool>(buf,engine.buffer[1])=true;
    let ret=dispatch::apply(&*crate::autocmd::engine::DISPATCH,EVENTS[6],*field::<*mut u8>(buf,engine.buffer[8]),*field::<*mut u8>(buf,FILENAME),force || *FILETYPE_RECURSIVE==1,buf,ptr::null_mut());
    *FILETYPE_RECURSIVE-=1;
    *SECURE=saved;
    ret
});
crate::foundations::layout!(reovim_autocmd_trigger_saved_layout, SavedEvent {});

// Compile-time values that replaced `TriggerHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `&pending_vimresume`
pub(crate) const PENDING: *mut i32 = &raw mut crate::autocmd::retired::pending_vimresume;
/// `&starting`
pub(crate) const STARTING: *const i32 =
    (&raw const crate::startup::globals_retired::starting).cast();
/// `&secure`
pub(crate) const SECURE: *mut i32 = (&raw mut crate::startup::globals_retired::secure).cast();
/// `&reovim_autocmd_ui_recursive`
pub(crate) const UI_RECURSIVE: *mut bool =
    &raw mut crate::autocmd::retired::reovim_autocmd_ui_recursive;
/// `&reovim_autocmd_focus_recursive`
pub(crate) const FOCUS_RECURSIVE: *mut bool =
    &raw mut crate::autocmd::retired::reovim_autocmd_focus_recursive;
/// `&reovim_autocmd_focus_last_time`
pub(crate) const LAST_TIME: *mut u64 =
    &raw mut crate::autocmd::retired::reovim_autocmd_focus_last_time;
/// `&reovim_autocmd_filetype_recursive`
pub(crate) const FILETYPE_RECURSIVE: *mut i32 =
    &raw mut crate::autocmd::retired::reovim_autocmd_filetype_recursive;
/// `{EVENT_VIMRESUME, EVENT_VIMSUSPEND, EVENT_UIENTER, EVENT_UILEAVE, EVENT_FOCUSGAINED, EVENT_FOCUSLOST, EVENT_FILETYPE}`
pub(crate) const EVENTS: [i32; 7] = [136, 137, 129, 130, 66, 67, 58];
/// `NO_SCREEN`
pub(crate) const NO_SCREEN: i32 = 2;
/// `offsetof(buf_T, b_fname)`
pub(crate) const FILENAME: usize = 176;
