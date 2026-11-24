//! Event gates and Ex dispatch preserve actual Native state and reentrant services.
use super::{groups, parse, white};
use crate::{decoration::ApiString, garray::string_len};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct DispatchHost {
    pub aborting: unsafe extern "C-unwind" fn() -> bool,
    pub engine: *const super::engine::EngineHost,
}
pub(super) unsafe fn has_event(event: i32) -> bool {
    unsafe { (*crate::autocmd::registry::COMMANDS.add(event as usize)).size != 0 }
}
unsafe fn duplicate(text: *const u8, length: usize) -> *mut u8 {
    unsafe {
        let p = ((*crate::autocmd::registry::ARRAYS).alloc)(length + 1).cast::<u8>();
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
            super::retired::apply_autocmds_group(
                event,
                fname,
                io,
                force,
                group,
                buf,
                eap,
                data.cast(),
            )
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
unsafe fn cursorhold() -> bool {
    unsafe {
        has_event(
            EVENTS[if super::retired::get_real_state() == NORMAL {
                0
            } else {
                1
            }],
        )
    }
}
macro_rules! export {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Host points to actual editor state; input pointers follow the Native lifetime contract.
 #[unsafe(no_mangle)] pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const DispatchHost)->$ret{unsafe{#[allow(unused_variables)] let $h=&*host;$body}}
 };
}
export!(reovim_autocmd_has_event,(event:i32)->bool,h,{has_event(event)});
export!(reovim_autocmd_has_cursorhold,()->bool,h,{cursorhold()});
export!(reovim_autocmd_trigger_cursorhold,()->bool,h,{
 if !*DID_HOLD && cursorhold() && *RECORDING==0 && *TYPE_LENGTH==0 && !super::retired::ins_compl_active(){let state=super::retired::get_real_state();state==NORMAL || state & INSERT!=0}else{false}
});
export!(reovim_autocmd_apply,(event:i32,fname:*mut u8,io:*mut u8,force:bool,buf:*mut c_void)->bool,h,{apply(h,event,fname,io,force,buf,ptr::null_mut())});
export!(reovim_autocmd_apply_exarg,(event:i32,fname:*mut u8,io:*mut u8,force:bool,buf:*mut c_void,eap:*mut c_void)->bool,h,{apply(h,event,fname,io,force,buf,eap)});
export!(reovim_autocmd_apply_retval,(event:i32,fname:*mut u8,io:*mut u8,force:bool,buf:*mut c_void,retval:*mut i32)->bool,h,{
 if super::retired::should_abort(*retval){return false;}let did=apply(h,event,fname,io,force,buf,ptr::null_mut());if did && (h.aborting)(){*retval=0;}did
});
export!(reovim_autocmd_is_blocked,()->bool,h,{*BLOCKED!=0});

pub(crate) unsafe fn is_blocked() -> bool {
    unsafe { reovim_autocmd_is_blocked((*crate::spell::language::host()).events) }
}
export!(reovim_autocmd_block,()->(),h,{if *BLOCKED==0{*RESPONSE_CHANGED=false;}*BLOCKED+=1;});
export!(reovim_autocmd_unblock,()->(),h,{
 *BLOCKED-=1;
 if *BLOCKED==0 && *RESPONSE_CHANGED && has_event(EVENTS[2]){
  let text=super::retired::reovim_autocmd_response();let length=if text.is_null(){0}else{string_len(text)};
  // Native cstr_to_string(NULL) retains a NULL data pointer, including size zero.
  let copy=if text.is_null(){ptr::null_mut()}else{duplicate(text,length)};
  super::retired::do_termresponse_autocmd(ApiString{data:copy,size:length});((*crate::autocmd::registry::ARRAYS).free)(copy.cast());
 }
});
export!(reovim_autocmd_disable_event,(what:*mut u8)->*mut u8,h,{
 let ignored=*super::IGNORED;let length=string_len(ignored);let size=string_len(what);
 let saved=duplicate(ignored,length);let new=((*crate::autocmd::registry::ARRAYS).alloc)(length+size+1).cast::<u8>();
 ptr::copy_nonoverlapping(ignored,new,length);
 if *what==b',' && *ignored==0{ptr::copy_nonoverlapping(what.add(1),new,size);}else{ptr::copy_nonoverlapping(what,new.add(length),size+1);}
 super::retired::reovim_autocmd_set_ignore(new);((*crate::autocmd::registry::ARRAYS).free)(new.cast());saved
});
export!(reovim_autocmd_restore_event,(old:*mut u8)->(),h,{if !old.is_null(){super::retired::reovim_autocmd_set_ignore(old);((*crate::autocmd::registry::ARRAYS).free)(old.cast());}});
export!(reovim_autocmd_do,(start:*mut u8,message:bool,did:*mut bool)->i32,h,{
 let mut arg=start;let mut nothing=true;
 if !did.is_null(){*did=false;}let group=groups::argument_group(&mut arg);
 if *arg==b'*'{super::retired::reovim_autocmd_dispatch_message(0,ptr::null());return 0;}
 let mut fname=groups::event_skip(arg,group!=-3);if fname.is_null(){return 0;}
 while white(*fname){fname=fname.add(1);}
 while crate::completion::user::reovim_ends_excmd(*arg as i8 as i32)==0 && !white(*arg){
  let event=parse(arg,&mut arg);
  if apply_group(h,event,fname,ptr::null_mut(),true,group,*super::CURRENT_BUFFER,ptr::null_mut(),ptr::null_mut()){nothing=false;}
 }
 if nothing && message && !(h.aborting)(){super::retired::reovim_autocmd_dispatch_message(1,start);}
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
        offset_of!(DispatchHost, aborting),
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

// Compile-time values that replaced `DispatchHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `&autocmd_blocked`
pub(crate) const BLOCKED: *mut i32 = &raw mut crate::autocmd::retired::autocmd_blocked;
/// `&termresponse_changed`
pub(crate) const RESPONSE_CHANGED: *mut bool =
    &raw mut crate::autocmd::retired::termresponse_changed;
/// `&did_cursorhold`
pub(crate) const DID_HOLD: *const bool =
    (&raw const crate::startup::globals_retired::did_cursorhold).cast();
/// `&reg_recording`
pub(crate) const RECORDING: *const i32 =
    (&raw const crate::startup::globals_retired::reg_recording).cast();
/// `&typebuf.tb_len`
pub(crate) const TYPE_LENGTH: *const i32 = (&raw const crate::startup::globals_retired::typebuf)
    .wrapping_byte_add(crate::autocmd::retired::TYPEBUF_LEN)
    .cast();
/// `{EVENT_CURSORHOLD, EVENT_CURSORHOLDI, EVENT_TERMRESPONSE}`
pub(crate) const EVENTS: [i32; 3] = [37, 38, 123];
/// `MODE_NORMAL_BUSY`
pub(crate) const NORMAL: i32 = 4097;
/// `MODE_INSERT`
pub(crate) const INSERT: i32 = 16;
