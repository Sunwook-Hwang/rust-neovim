//! Event gates and Ex dispatch preserve actual Native state and reentrant services.
use super::{groups, parse, white};
use crate::{garray::string_len, script::api_object::ApiString};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

/// Selects `EVENT_CURSORHOLD` in `MODE_NORMAL_BUSY`, otherwise `EVENT_CURSORHOLDI`.
#[inline]
pub(crate) fn cursorhold_event_for_state(real_state: i32) -> i32 {
    EVENTS[usize::from(real_state != NORMAL)]
}

/// Pure Safe Rust predicate for `trigger_cursorhold`.
#[inline]
pub(crate) fn should_trigger_cursorhold(
    did_hold: bool,
    has_hold: bool,
    recording: i32,
    type_length: i32,
    compl_active: bool,
    real_state: i32,
) -> bool {
    !did_hold
        && has_hold
        && recording == 0
        && type_length == 0
        && !compl_active
        && (real_state == NORMAL || real_state & INSERT != 0)
}

/// Pure Safe Rust builder for temporarily appending `what` to `'eventignore'`.
/// Returns a NUL-terminated byte vector, stripping a leading `,` when `ignored` is empty.
pub(crate) fn build_disabled_eventignore(ignored: &[u8], what: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(ignored.len() + what.len() + 1);
    if ignored.is_empty() && what.starts_with(b",") {
        out.extend_from_slice(&what[1..]);
    } else {
        out.extend_from_slice(ignored);
        out.extend_from_slice(what);
    }
    out.push(0);
    out
}
/// Address token: `aborting` is the direct `aborting()` call and `engine` the constant
/// `context::ENGINE` now; the type stays because entry points and other hosts still pass
/// `&reovim_autocmd_dispatch_host`.
pub(super) unsafe fn has_event(event: i32) -> bool {
    unsafe { (*crate::autocmd::registry::COMMANDS.add(event as usize)).size != 0 }
}
unsafe fn duplicate(text: *const u8, length: usize) -> *mut u8 {
    unsafe {
        let p = reovim_base::array_host::alloc(length + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text, p, length);
        *p.add(length) = 0;
        p
    }
}
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn apply(
    event: i32,
    fname: *mut u8,
    io: *mut u8,
    force: bool,
    buf: *mut c_void,
    eap: *mut c_void,
) -> bool {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { apply_group(event, fname, io, force, -3, buf, eap, ptr::null_mut()) }
}
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn apply_group(
    event: i32,
    fname: *mut u8,
    io: *mut u8,
    force: bool,
    group: i32,
    buf: *mut c_void,
    eap: *mut c_void,
    data: *mut c_void,
) -> bool {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { super::engine::apply(event, fname, io, force, group, buf, eap, data.cast()) }
}
unsafe fn cursorhold() -> bool {
    // SAFETY: Queries editor real state and autocmd registry on the main thread.
    unsafe { has_event(cursorhold_event_for_state(super::retired::get_real_state())) }
}
macro_rules! export {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Host points to actual editor state; input pointers follow the Native lifetime contract.
pub unsafe fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
 };
}
export!(reovim_autocmd_has_event,(event:i32)->bool,h,{has_event(event)});
export!(reovim_autocmd_has_cursorhold,()->bool,h,{cursorhold()});
export!(reovim_autocmd_trigger_cursorhold,()->bool,h,{
 if !*DID_HOLD && cursorhold() && *RECORDING==0 && *TYPE_LENGTH==0 && !super::retired::ins_compl_active(){
  should_trigger_cursorhold(false, true, 0, 0, false, super::retired::get_real_state())
 }else{false}
});
export!(reovim_autocmd_apply,(event:i32,fname:*mut u8,io:*mut u8,force:bool,buf:*mut c_void)->bool,h,{apply(event,fname,io,force,buf,ptr::null_mut())});
export!(reovim_autocmd_apply_exarg,(event:i32,fname:*mut u8,io:*mut u8,force:bool,buf:*mut c_void,eap:*mut c_void)->bool,h,{apply(event,fname,io,force,buf,eap)});
export!(reovim_autocmd_apply_retval,(event:i32,fname:*mut u8,io:*mut u8,force:bool,buf:*mut c_void,retval:*mut i32)->bool,h,{
 if super::retired::should_abort(*retval){return false;}let did=apply(event,fname,io,force,buf,ptr::null_mut());if did && crate::upcalls_l4_eval::reovim_upcall_l4e_aborting(){*retval=0;}did
});
export!(reovim_autocmd_is_blocked,()->bool,h,{*BLOCKED!=0});

pub(crate) unsafe fn is_blocked() -> bool {
    unsafe { reovim_autocmd_is_blocked() }
}
export!(reovim_autocmd_block,()->(),h,{if *BLOCKED==0{*RESPONSE_CHANGED=false;}*BLOCKED+=1;});
export!(reovim_autocmd_unblock,()->(),h,{
 *BLOCKED-=1;
 if *BLOCKED==0 && *RESPONSE_CHANGED && has_event(EVENTS[2]){
  let text=super::retired::reovim_autocmd_response();let length=if text.is_null(){0}else{string_len(text)};
  // Native cstr_to_string(NULL) retains a NULL data pointer, including size zero.
  let copy=if text.is_null(){ptr::null_mut()}else{duplicate(text,length)};
  super::retired::do_termresponse_autocmd(ApiString{data:copy,size:length});reovim_base::array_host::free(copy.cast());
 }
});
export!(reovim_autocmd_disable_event,(what:*mut u8)->*mut u8,h,{
 let ignored=*super::IGNORED;
 let ignored_bytes=CStr::from_ptr(ignored.cast()).to_bytes();
 let what_bytes=CStr::from_ptr(what.cast()).to_bytes();
 let saved=duplicate(ignored,ignored_bytes.len());
 let mut new=build_disabled_eventignore(ignored_bytes,what_bytes);
 super::retired::reovim_autocmd_set_ignore(new.as_mut_ptr());
 saved
});
export!(reovim_autocmd_restore_event,(old:*mut u8)->(),h,{if !old.is_null(){super::retired::reovim_autocmd_set_ignore(old);reovim_base::array_host::free(old.cast());}});
export!(reovim_autocmd_do,(start:*mut u8,message:bool,did:*mut bool)->i32,h,{
 let mut arg=start;let mut nothing=true;
 if !did.is_null(){*did=false;}let group=groups::argument_group(&mut arg);
 if *arg==b'*'{super::retired::reovim_autocmd_dispatch_message(0,ptr::null());return 0;}
 let mut fname=groups::event_skip(arg,group!=-3);if fname.is_null(){return 0;}
 while white(*fname){fname=fname.add(1);}
 while crate::upcalls_l4_eval::reovim_upcall_l4e_ends_excmd(*arg as i8 as i32)==0 && !white(*arg){
  let event=parse(arg,&mut arg);
  if apply_group(event,fname,ptr::null_mut(),true,group,*super::CURRENT_BUFFER,ptr::null_mut(),ptr::null_mut()){nothing=false;}
 }
 if nothing && message && !crate::upcalls_l4_eval::reovim_upcall_l4e_aborting(){super::retired::reovim_autocmd_dispatch_message(1,start);}
 if !did.is_null(){*did = !nothing;}
 if crate::upcalls_l4_eval::reovim_upcall_l4e_aborting(){0}else{1}
});

pub unsafe fn is_autocmd_blocked() -> bool {
    unsafe { reovim_autocmd_is_blocked() }
}

pub mod direct {
    use super::reovim_autocmd_has_event;

    pub unsafe fn has_event(event: i32) -> bool {
        unsafe { reovim_autocmd_has_event(event) }
    }
}

// Compile-time values that replaced `DispatchHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `&autocmd_blocked`
pub(crate) const BLOCKED: *mut i32 = crate::autocmd::retired::autocmd_blocked.get();
/// `&termresponse_changed`
pub(crate) const RESPONSE_CHANGED: *mut bool = crate::autocmd::retired::termresponse_changed.get();
/// `&did_cursorhold`
pub(crate) const DID_HOLD: *const bool = crate::startup::globals_retired::did_cursorhold
    .get()
    .cast_const()
    .cast();
/// `&reg_recording`
pub(crate) const RECORDING: *const i32 = crate::startup::globals_retired::reg_recording
    .get()
    .cast_const()
    .cast();
/// `&typebuf.tb_len`
pub(crate) const TYPE_LENGTH: *const i32 = crate::startup::globals_retired::typebuf
    .get()
    .cast_const()
    .wrapping_byte_add(crate::autocmd::retired::TYPEBUF_LEN)
    .cast();
/// `{EVENT_CURSORHOLD, EVENT_CURSORHOLDI, EVENT_TERMRESPONSE}`
pub(crate) const EVENTS: [i32; 3] = [37, 38, 123];
/// `MODE_NORMAL_BUSY`
pub(crate) const NORMAL: i32 = 4097;
/// `MODE_INSERT`
pub(crate) const INSERT: i32 = 16;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursorhold_event_and_trigger_predicates() {
        assert_eq!(cursorhold_event_for_state(NORMAL), EVENTS[0]);
        assert_eq!(cursorhold_event_for_state(INSERT), EVENTS[1]);
        assert_eq!(cursorhold_event_for_state(0), EVENTS[1]);

        assert!(should_trigger_cursorhold(false, true, 0, 0, false, NORMAL));
        assert!(should_trigger_cursorhold(
            false,
            true,
            0,
            0,
            false,
            INSERT | 1
        ));
        assert!(!should_trigger_cursorhold(true, true, 0, 0, false, NORMAL));
        assert!(!should_trigger_cursorhold(
            false, false, 0, 0, false, NORMAL
        ));
        assert!(!should_trigger_cursorhold(false, true, 1, 0, false, NORMAL));
        assert!(!should_trigger_cursorhold(false, true, 0, 2, false, NORMAL));
        assert!(!should_trigger_cursorhold(false, true, 0, 0, true, NORMAL));
        assert!(!should_trigger_cursorhold(false, true, 0, 0, false, 0));
    }

    #[test]
    fn build_disabled_eventignore_strips_leading_comma_when_empty() {
        assert_eq!(
            build_disabled_eventignore(b"", b",BufRead"),
            b"BufRead\0".to_vec()
        );
        assert_eq!(
            build_disabled_eventignore(b"BufEnter", b",BufRead"),
            b"BufEnter,BufRead\0".to_vec()
        );
        assert_eq!(
            build_disabled_eventignore(b"", b"BufRead"),
            b"BufRead\0".to_vec()
        );
        assert_eq!(build_disabled_eventignore(b"", b""), b"\0".to_vec());
    }
}
