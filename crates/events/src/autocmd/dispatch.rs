//! Event gates and Ex dispatch preserve actual Native state and reentrant services.
use super::{groups, parse_event, white};
use crate::{garray::string_len, script::api_object::ApiString};
use core::{
    ffi::{CStr, c_void},
    ptr,
    sync::atomic::Ordering,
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
pub(super) fn has_event(event: i32) -> bool {
    if !(0..super::COUNT).contains(&event) {
        return false;
    }
    // SAFETY: `event` is within `0..COUNT` and `COMMANDS` points to the static `[Commands; COUNT]` array.
    unsafe { (*crate::autocmd::registry::COMMANDS.add(event as usize)).size != 0 }
}
#[allow(clippy::too_many_arguments)]
pub(super) fn apply(
    event: i32,
    fname: *mut u8,
    io: *mut u8,
    force: bool,
    buf: *mut c_void,
    eap: *mut c_void,
) -> bool {
    apply_group(event, fname, io, force, -3, buf, eap, ptr::null_mut())
}
#[allow(clippy::too_many_arguments)]
pub(super) fn apply_group(
    event: i32,
    fname: *mut u8,
    io: *mut u8,
    force: bool,
    group: i32,
    buf: *mut c_void,
    eap: *mut c_void,
    data: *mut c_void,
) -> bool {
    super::engine::apply(event, fname, io, force, group, buf, eap, data.cast())
}
fn cursorhold() -> bool {
    // SAFETY: Queries editor real state on the main thread.
    let real_state = unsafe { super::retired::get_real_state() };
    has_event(cursorhold_event_for_state(real_state))
}
pub fn reovim_autocmd_has_event(event: i32) -> bool {
    has_event(event)
}
pub fn reovim_autocmd_has_cursorhold() -> bool {
    cursorhold()
}
pub fn reovim_autocmd_trigger_cursorhold() -> bool {
    // SAFETY: Reads main-thread `did_cursorhold`, `typebuf.tb_len`, completion, and real state globals.
    unsafe {
        if !*DID_HOLD
            && cursorhold()
            && reovim_base::editor_globals::reg_recording() == 0
            && *TYPE_LENGTH == 0
            && !super::retired::ins_compl_active()
        {
            should_trigger_cursorhold(false, true, 0, 0, false, super::retired::get_real_state())
        } else {
            false
        }
    }
}
pub fn reovim_autocmd_apply(
    event: i32,
    fname: *mut u8,
    io: *mut u8,
    force: bool,
    buf: *mut c_void,
) -> bool {
    apply(event, fname, io, force, buf, ptr::null_mut())
}
pub fn reovim_autocmd_apply_exarg(
    event: i32,
    fname: *mut u8,
    io: *mut u8,
    force: bool,
    buf: *mut c_void,
    eap: *mut c_void,
) -> bool {
    apply(event, fname, io, force, buf, eap)
}
fn ex_aborting() -> bool {
    // SAFETY: Queries main-thread ex-mode abort state via the features upcall.
    unsafe { crate::upcalls_features::reovim_upcall_feat_ex_aborting() }
}

pub(super) fn reovim_autocmd_apply_retval(
    event: i32,
    fname: *mut u8,
    io: *mut u8,
    force: bool,
    buf: *mut c_void,
    retval: *mut i32,
) -> bool {
    // SAFETY: Caller provides a valid `retval` pointer on the main thread.
    let abort = unsafe { super::retired::should_abort(*retval) };
    if abort {
        return false;
    }
    let did = apply(event, fname, io, force, buf, ptr::null_mut());
    if did && ex_aborting() {
        // SAFETY: Caller provides a valid writable `retval` pointer on the main thread.
        unsafe {
            *retval = 0;
        }
    }
    did
}
pub fn reovim_autocmd_is_blocked() -> bool {
    super::retired::autocmd_blocked.load(Ordering::Relaxed) != 0
}

pub(crate) fn is_blocked() -> bool {
    reovim_autocmd_is_blocked()
}

pub fn reovim_autocmd_block() {
    if super::retired::autocmd_blocked.fetch_add(1, Ordering::Relaxed) == 0 {
        super::retired::termresponse_changed.store(false, Ordering::Relaxed);
    }
}

pub fn reovim_autocmd_unblock() {
    let prev = super::retired::autocmd_blocked.fetch_sub(1, Ordering::Relaxed);
    if prev == 1
        && super::retired::termresponse_changed.load(Ordering::Relaxed)
        && has_event(EVENTS[2])
    {
        // SAFETY: Reads `v:termresponse` on the main thread and fires `TermResponse`.
        unsafe {
            let text = super::retired::reovim_autocmd_response();
            let length = if text.is_null() { 0 } else { string_len(text) };
            // Native cstr_to_string(NULL) retains a NULL data pointer, including size zero.
            let copy = if text.is_null() {
                ptr::null_mut()
            } else {
                super::execution::duplicate_bytes(core::slice::from_raw_parts(text, length))
            };
            super::retired::do_termresponse_autocmd(ApiString {
                data: copy,
                size: length,
            });
            reovim_base::array_host::free(copy.cast());
        }
    }
}
pub fn reovim_autocmd_disable_event(what: *mut u8) -> *mut u8 {
    // SAFETY: `IGNORED` points to the live main-thread `p_ei` NUL-terminated string global.
    let ignored = unsafe { *super::IGNORED };
    let ignored_bytes = super::opt_cstr(ignored).map_or(&[][..], CStr::to_bytes);
    let what_bytes = super::opt_cstr(what).map_or(&[][..], CStr::to_bytes);
    let saved = super::execution::duplicate_bytes(ignored_bytes);
    let new = build_disabled_eventignore(ignored_bytes, what_bytes);
    super::retired::reovim_autocmd_set_ignore(CStr::from_bytes_with_nul(&new).ok());
    saved
}

pub fn reovim_autocmd_restore_event(old: *mut u8) {
    if let Some(old_cstr) = super::opt_cstr(old) {
        super::retired::reovim_autocmd_set_ignore(Some(old_cstr));
        // SAFETY: `old` was allocated by `reovim_autocmd_disable_event` via `array_host`.
        unsafe {
            reovim_base::array_host::free(old.cast());
        }
    }
}

pub(super) fn reovim_autocmd_do(start: *mut u8, message: bool, did: *mut bool) -> i32 {
    let mut arg = start;
    let mut nothing = true;
    // SAFETY: Caller provides a valid NUL-terminated `start` string and optional `did` out-pointer on the main thread.
    unsafe {
        if !did.is_null() {
            *did = false;
        }
        let group = groups::reovim_autocmd_argument_group(&mut arg, ptr::null());
        if *arg == b'*' {
            super::retired::reovim_autocmd_dispatch_message(0, None);
            return 0;
        }
        let mut fname = groups::reovim_autocmd_event_skip(arg, group != -3, ptr::null());
        if fname.is_null() {
            return 0;
        }
        while white(*fname) {
            fname = fname.add(1);
        }
        while !reovim_base::text::ends_excmd_byte(*arg as i8 as i32) && !white(*arg) {
            let (event, next) = parse_event(CStr::from_ptr(arg.cast()).to_bytes());
            arg = arg.add(next);
            if apply_group(
                event,
                fname,
                ptr::null_mut(),
                true,
                group,
                *super::CURRENT_BUFFER,
                ptr::null_mut(),
                ptr::null_mut(),
            ) {
                nothing = false;
            }
        }
        if nothing && message && !ex_aborting() {
            super::retired::reovim_autocmd_dispatch_message(1, super::opt_cstr(start));
        }
        if !did.is_null() {
            *did = !nothing;
        }
    }
    i32::from(!ex_aborting())
}

pub fn is_autocmd_blocked() -> bool {
    reovim_autocmd_is_blocked()
}

pub mod direct {
    use super::reovim_autocmd_has_event;

    pub fn has_event(event: i32) -> bool {
        reovim_autocmd_has_event(event)
    }
}

// Compile-time values that replaced `DispatchHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `&did_cursorhold`
pub(crate) const DID_HOLD: *const bool = crate::startup::globals_retired::did_cursorhold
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
