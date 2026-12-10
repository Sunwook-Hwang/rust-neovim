//! Dummy buffers and Quickfix teardown retain live autocommand and directory state.
use super::{Stack, jump, retired};
use crate::{
    autocmd::{context, dispatch},
    options,
    storage::memfile::MemFile,
    value::abi_types::Exarg,
    value::{
        abi_types::{AutoCommandSave, BufferReference},
        window,
    },
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
pub(super) const FLAGS: [i32; 6] = [128, 16, 5, 17, 4, 2];
pub(super) const IDS: [i32; 2] = [61, 225];
use crate::options::field;

/// Pure Safe Rust check: swap files not ending in `wp` (e.g. `.swo`, `.swn`) indicate
/// an existing swap file collision and require unloading the dummy buffer.
#[inline]
fn swap_name_needs_unload(name: &[u8]) -> bool {
    !name.ends_with(b"wp")
}

fn restore(start: *mut u8) {
    // SAFETY: `start` is a valid NUL-terminated path and `curwin` is live on the editor thread.
    unsafe {
        let mut now = vec![0u8; 4096];
        crate::filesystem::operations::reovim_os_dirname(now.as_mut_ptr(), now.len());
        if CStr::from_ptr(start.cast()).to_bytes() != CStr::from_ptr(now.as_ptr().cast()).to_bytes()
        {
            let mut e = retired::empty_exarg();
            e.arg = start;
            e.cmdidx = IDS[usize::from(
                !(*reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .field(reovim_state::typed_refs::win::LOCALDIR))
                .is_null(),
            )];
            crate::upcalls_l4_eval::reovim_upcall_l4e_ex_cd(&raw mut e);
        }
    }
}
pub(super) fn wipe(b: *mut c_void, start: *mut u8) {
    // SAFETY: `b` is a live dummy `buf_T*` and `start` is null or a NUL-terminated path.
    unsafe {
        let nw = jump::BUFFER_WINDOWS;
        while *field::<i32>(b, nw) > 0 {
            let mut did = false;
            if !(*reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::value::window::host::first_win(),
            )
            .field(reovim_state::typed_refs::win::NEXT))
            .is_null()
            {
                let mut p = *crate::value::window::host::first_win();
                while !p.is_null() {
                    if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                        .field(reovim_state::typed_refs::win::BUFFER)
                        == b
                    {
                        did = window::reovim_win_close(p, false, false) == 1;
                        break;
                    }
                    p = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                        .field(reovim_state::typed_refs::win::NEXT)
                        .cast();
                }
            }
            if !did {
                *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                    .field(reovim_state::typed_refs::buf::FLAGS) &= !FLAGS[0];
                return;
            }
        }
        if *crate::value::window::host::current_buf() != b && *field::<i32>(b, nw) == 0 {
            let mut saved = retired::empty_ex_cleanup();
            crate::upcalls_l4_eval::reovim_upcall_l4e_enter_cleanup((&raw mut saved).cast());
            window::reovim_wipe_buffer(b, true);
            crate::upcalls_l4_eval::reovim_upcall_l4e_leave_cleanup((&raw mut saved).cast());
            if !start.is_null() {
                restore(start);
            }
            return;
        }
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .field(reovim_state::typed_refs::buf::FLAGS) &= !FLAGS[0];
    }
}
pub(super) fn unload(b: *mut c_void, start: *mut u8) {
    // SAFETY: `b` is a live dummy `buf_T*` and `start` is a NUL-terminated path.
    unsafe {
        if *crate::value::window::host::current_buf() == b {
            return;
        }
        window::reovim_close_buffer(ptr::null_mut(), b, FLAGS[5], false, true);
        restore(start);
    }
}
pub(crate) fn load(name: *mut u8, start: *mut u8, result: *mut u8) -> *mut c_void {
    // SAFETY: `name`, `start`, and `result` are valid main-thread paths for dummy buffer loading.
    unsafe {
        let mut b = window::reovim_buflist_new(
            ptr::null_mut(),
            ptr::null_mut(),
            1,
            crate::value::window::DUMMY_CREATION_FLAGS,
        );
        if b.is_null() {
            return ptr::null_mut();
        }
        let mut failed = true;
        let mut original = BufferReference {
            buffer: ptr::null_mut(),
            number: 0,
            free_count: 0,
        };
        crate::storage::buffer_retired::set_bufref((&raw mut original).cast(), b);
        options::reovim_buf_copy_options(b, FLAGS[2]);
        if crate::value::window::eval_retired::reovim_buffer_open_memline(b) == 1 {
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .field(reovim_state::typed_refs::buf::LOCKED) += 1;
            let mut saved = retired::empty_autocmd_save();
            context::reovim_autocmd_prepare(&raw mut saved, b);
            window::reovim_setfname(
                *crate::value::window::host::current_buf(),
                name,
                ptr::null_mut(),
                false,
            );
            crate::storage::memline::native::check_need_swap(true);
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::window::host::current_buf(),
            )
            .field(reovim_state::typed_refs::buf::FLAGS) &= !FLAGS[0];
            let mut to_wipe = BufferReference {
                buffer: ptr::null_mut(),
                number: 0,
                free_count: 0,
            };
            let read = crate::fileio::retired::c_readfile(
                name,
                ptr::null_mut(),
                0,
                0,
                i32::MAX,
                ptr::null_mut(),
                FLAGS[3],
                false,
            );
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .field(reovim_state::typed_refs::buf::LOCKED) -= 1;
            if read == 1
                && !reovim_base::editor_globals::got_int()
                && *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    *crate::value::window::host::current_buf(),
                )
                .field(reovim_state::typed_refs::buf::FLAGS)
                    & FLAGS[1]
                    == 0
            {
                failed = false;
                if *crate::value::window::host::current_buf() != b {
                    crate::storage::buffer_retired::set_bufref((&raw mut to_wipe).cast(), b);
                    b = *crate::value::window::host::current_buf();
                }
            }
            context::reovim_autocmd_restore(&raw mut saved);
            if !to_wipe.buffer.is_null()
                && window::reovim_bufref_valid((&mut to_wipe as *mut BufferReference).cast())
            {
                dispatch::reovim_autocmd_block();
                wipe(to_wipe.buffer, ptr::null_mut());
                dispatch::reovim_autocmd_unblock();
            }
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .field(reovim_state::typed_refs::buf::FLAGS) |= FLAGS[0];
        }
        crate::filesystem::operations::reovim_os_dirname(result, 4096usize);
        restore(start);
        if !window::reovim_bufref_valid((&mut original as *mut BufferReference).cast()) {
            return ptr::null_mut();
        }
        if failed {
            wipe(b, start);
            return ptr::null_mut();
        }
        b
    }
}
pub(super) fn swap(b: *const c_void) -> bool {
    // SAFETY: `b` is a valid `buf_T*` on the editor main thread.
    unsafe {
        let m = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b.cast_mut())
            .field(reovim_state::typed_refs::buf::MEMFILE)
            .cast::<*mut MemFile>();
        if !m.is_null() && !(*m).name.is_null() {
            let name = CStr::from_ptr((*m).name.cast()).to_bytes();
            return swap_name_needs_unload(name);
        }
        false
    }
}
pub(crate) fn wipe_stack(s: *mut Stack) {
    // SAFETY: `s` is a valid quickfix/loclist `Stack*` on the editor main thread.
    unsafe {
        if (*s).buffer == 0 {
            return;
        }
        let b = window::reovim_buflist_findnr((*s).buffer);
        if !b.is_null()
            && *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .field(reovim_state::typed_refs::buf::WINDOWS)
                == 0
        {
            let null = (*reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::value::window::host::current_win(),
            )
            .field(reovim_state::typed_refs::win::BUFFER))
            .is_null();
            if null {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .field(reovim_state::typed_refs::win::BUFFER) =
                    *crate::value::window::host::current_buf();
            }
            window::reovim_close_buffer(ptr::null_mut(), b, FLAGS[4], false, false);
            (*s).buffer = 0;
            if null {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .field(reovim_state::typed_refs::win::BUFFER) = ptr::null_mut();
            }
        }
    }
}
/// # Safety
/// Editor shutdown runs on the main thread with live tabpage/window/quickfix globals.
pub unsafe extern "C-unwind" fn reovim_qf_dummy_free_all() {
    // SAFETY: Main-thread teardown iterates valid tabpage/window lists and clears `qfga`.
    unsafe {
        super::reovim_qf_free_all(ptr::null_mut());
        let mut tab = *crate::value::window::host::first_tab();
        while !tab.is_null() {
            let mut p: *mut c_void = if tab == *crate::value::window::host::current_tab() {
                *crate::value::window::host::first_win()
            } else {
                *reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                    .field(reovim_state::typed_refs::tab::FIRST)
                    .cast()
            };
            while !p.is_null() {
                super::reovim_qf_free_all(p);
                p = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                    .field(reovim_state::typed_refs::win::NEXT)
                    .cast();
            }
            tab = *reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                .field(reovim_state::typed_refs::tab::NEXT)
                .cast();
        }
        super::render::scratch_release();
    }
}
/// # Safety
/// Native Quickfix supplies the live stack and canonical host.
pub(crate) use wipe_stack as reovim_qf_dummy_wipe_stack_native;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swap_name_needs_unload_handles_short_and_standard_swap_names() {
        assert!(!swap_name_needs_unload(b".foo.swp"));
        assert!(!swap_name_needs_unload(b"wp"));
        assert!(swap_name_needs_unload(b".foo.swo"));
        assert!(swap_name_needs_unload(b".foo.swn"));
        assert!(swap_name_needs_unload(b""));
        assert!(swap_name_needs_unload(b"p"));
    }
}
