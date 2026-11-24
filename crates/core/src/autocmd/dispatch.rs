//! Event gates and Ex dispatch preserve actual Native state and reentrant services.
use super::{
    groups::{self, GroupHost},
    parse,
    registry::RegistryHost,
    white,
};
use crate::{decoration::ApiString, garray::string_len};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct DispatchHost {
    pub groups: *const GroupHost,
    pub blocked: *mut i32,
    pub response_changed: *mut bool,
    pub did_hold: *const bool,
    pub recording: *const i32,
    pub type_length: *const i32,
    pub events: [i32; 3],
    pub normal: i32,
    pub insert: i32,
    pub apply: unsafe extern "C-unwind" fn(
        i32,
        *mut u8,
        *mut u8,
        bool,
        i32,
        *mut c_void,
        *mut c_void,
        *mut c_void,
    ) -> bool,
    pub should_abort: unsafe extern "C-unwind" fn(i32) -> bool,
    pub aborting: unsafe extern "C-unwind" fn() -> bool,
    pub state: unsafe extern "C-unwind" fn() -> i32,
    pub completing: unsafe extern "C-unwind" fn() -> bool,
    pub response: unsafe extern "C-unwind" fn() -> *mut u8,
    pub termresponse: unsafe extern "C-unwind" fn(ApiString),
    pub set_ignore: unsafe extern "C-unwind" fn(*mut u8),
    pub message: unsafe extern "C-unwind" fn(i32, *const u8),
    pub engine: *const super::engine::EngineHost,
}
unsafe fn registry(h: &DispatchHost) -> &RegistryHost {
    unsafe { &*(*h.groups).registry }
}
pub(super) unsafe fn has_event(h: &DispatchHost, event: i32) -> bool {
    unsafe { (*registry(h).commands.add(event as usize)).size != 0 }
}
unsafe fn duplicate(h: &DispatchHost, text: *const u8, length: usize) -> *mut u8 {
    unsafe {
        let p = ((*registry(h).arrays).alloc)(length + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text, p, length);
        *p.add(length) = 0;
        p
    }
}
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn apply(
    h: &DispatchHost,
    event: i32,
    fname: *mut u8,
    io: *mut u8,
    force: bool,
    buf: *mut c_void,
    eap: *mut c_void,
) -> bool {
    unsafe { apply_group(h, event, fname, io, force, -3, buf, eap, ptr::null_mut()) }
}
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn apply_group(
    h: &DispatchHost,
    event: i32,
    fname: *mut u8,
    io: *mut u8,
    force: bool,
    group: i32,
    buf: *mut c_void,
    eap: *mut c_void,
    data: *mut c_void,
) -> bool {
    unsafe {
        if h.engine.is_null() {
            (h.apply)(event, fname, io, force, group, buf, eap, data)
        } else {
            super::engine::apply(
                &*h.engine,
                event,
                fname,
                io,
                force,
                group,
                buf,
                eap,
                data.cast(),
            )
        }
    }
}
unsafe fn cursorhold(h: &DispatchHost) -> bool {
    unsafe { has_event(h, h.events[if (h.state)() == h.normal { 0 } else { 1 }]) }
}
macro_rules! export {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Host points to actual editor state; input pointers follow the Native lifetime contract.
 #[unsafe(no_mangle)] pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const DispatchHost)->$ret{unsafe{let $h=&*host;$body}}
 };
}
export!(reovim_autocmd_has_event,(event:i32)->bool,h,{has_event(h,event)});
export!(reovim_autocmd_has_cursorhold,()->bool,h,{cursorhold(h)});
export!(reovim_autocmd_trigger_cursorhold,()->bool,h,{
 if !*h.did_hold && cursorhold(h) && *h.recording==0 && *h.type_length==0 && !(h.completing)(){let state=(h.state)();state==h.normal || state & h.insert!=0}else{false}
});
export!(reovim_autocmd_apply,(event:i32,fname:*mut u8,io:*mut u8,force:bool,buf:*mut c_void)->bool,h,{apply(h,event,fname,io,force,buf,ptr::null_mut())});
export!(reovim_autocmd_apply_exarg,(event:i32,fname:*mut u8,io:*mut u8,force:bool,buf:*mut c_void,eap:*mut c_void)->bool,h,{apply(h,event,fname,io,force,buf,eap)});
export!(reovim_autocmd_apply_retval,(event:i32,fname:*mut u8,io:*mut u8,force:bool,buf:*mut c_void,retval:*mut i32)->bool,h,{
 if (h.should_abort)(*retval){return false;}let did=apply(h,event,fname,io,force,buf,ptr::null_mut());if did && (h.aborting)(){*retval=0;}did
});
export!(reovim_autocmd_is_blocked,()->bool,h,{*h.blocked!=0});

pub(crate) unsafe fn is_blocked() -> bool {
    unsafe { reovim_autocmd_is_blocked((*crate::spell::language::host()).events) }
}
export!(reovim_autocmd_block,()->(),h,{if *h.blocked==0{*h.response_changed=false;}*h.blocked+=1;});
export!(reovim_autocmd_unblock,()->(),h,{
 *h.blocked-=1;
 if *h.blocked==0 && *h.response_changed && has_event(h,h.events[2]){
  let text=(h.response)();let length=if text.is_null(){0}else{string_len(text)};
  // Native cstr_to_string(NULL) retains a NULL data pointer, including size zero.
  let copy=if text.is_null(){ptr::null_mut()}else{duplicate(h,text,length)};
  (h.termresponse)(ApiString{data:copy,size:length});((*registry(h).arrays).free)(copy.cast());
 }
});
export!(reovim_autocmd_disable_event,(what:*mut u8)->*mut u8,h,{
 let ignored=*(*(*h.groups).metadata).ignored;let length=string_len(ignored);let size=string_len(what);
 let saved=duplicate(h,ignored,length);let new=((*registry(h).arrays).alloc)(length+size+1).cast::<u8>();
 ptr::copy_nonoverlapping(ignored,new,length);
 if *what==b',' && *ignored==0{ptr::copy_nonoverlapping(what.add(1),new,size);}else{ptr::copy_nonoverlapping(what,new.add(length),size+1);}
 (h.set_ignore)(new);((*registry(h).arrays).free)(new.cast());saved
});
export!(reovim_autocmd_restore_event,(old:*mut u8)->(),h,{if !old.is_null(){(h.set_ignore)(old);((*registry(h).arrays).free)(old.cast());}});
export!(reovim_autocmd_do,(start:*mut u8,message:bool,did:*mut bool)->i32,h,{
 let groups=&*h.groups;let metadata=&*groups.metadata;let mut arg=start;let mut nothing=true;
 if !did.is_null(){*did=false;}let group=groups::argument_group(groups,&mut arg);
 if *arg==b'*'{(h.message)(0,ptr::null());return 0;}
 let mut fname=groups::event_skip(groups,arg,group!=-3);if fname.is_null(){return 0;}
 while white(*fname){fname=fname.add(1);}
 while crate::completion::user::reovim_ends_excmd(*arg as i8 as i32)==0 && !white(*arg){
  let event=parse(metadata,arg,&mut arg);
  if apply_group(h,event,fname,ptr::null_mut(),true,group,*metadata.current_buffer,ptr::null_mut(),ptr::null_mut()){nothing=false;}
 }
 if nothing && message && !(h.aborting)(){(h.message)(1,start);}
 if !did.is_null(){*did = !nothing;}
 if (h.aborting)(){0}else{1}
});
/// # Safety
/// Output must hold `capacity` size entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_autocmd_dispatch_layout(out: *mut usize, capacity: usize) -> usize {
    use core::mem::{align_of, offset_of, size_of};
    let layout = [
        size_of::<DispatchHost>(),
        align_of::<DispatchHost>(),
        offset_of!(DispatchHost, groups),
        offset_of!(DispatchHost, blocked),
        offset_of!(DispatchHost, response_changed),
        offset_of!(DispatchHost, did_hold),
        offset_of!(DispatchHost, recording),
        offset_of!(DispatchHost, type_length),
        offset_of!(DispatchHost, events),
        offset_of!(DispatchHost, normal),
        offset_of!(DispatchHost, insert),
        offset_of!(DispatchHost, apply),
        offset_of!(DispatchHost, should_abort),
        offset_of!(DispatchHost, aborting),
        offset_of!(DispatchHost, state),
        offset_of!(DispatchHost, completing),
        offset_of!(DispatchHost, response),
        offset_of!(DispatchHost, termresponse),
        offset_of!(DispatchHost, set_ignore),
        offset_of!(DispatchHost, message),
        offset_of!(DispatchHost, engine),
    ];
    if capacity >= layout.len() {
        unsafe {
            ptr::copy_nonoverlapping(layout.as_ptr(), out, layout.len());
        }
    }
    layout.len()
}

pub(crate) unsafe fn is_autocmd_blocked() -> bool {
    unsafe { reovim_autocmd_is_blocked(crate::host_tables::autocmd_dispatch()) }
}

pub(crate) mod direct {
    use super::reovim_autocmd_has_event;

    pub(crate) unsafe fn has_event(event: i32) -> bool {
        unsafe { reovim_autocmd_has_event(event, crate::host_tables::autocmd_dispatch()) }
    }
}
