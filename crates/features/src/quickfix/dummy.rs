//! Dummy buffers and Quickfix teardown retain live autocommand and directory state.
use super::{Stack, jump, retired};
use crate::{
    autocmd::{context, dispatch},
    options,
    storage::memfile::MemFile,
    value::abi_types::Exarg,
    value::{abi_types::AutoCommandSave, window},
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
use reovim_base::buffer_store::BufferNumber;
use reovim_base::typed_refs::LiveBuffer;
pub(super) const FLAGS: [i32; 6] = [128, 16, 5, 17, 4, 2];
pub(super) const IDS: [i32; 2] = [61, 225];
use crate::options::field;

/// Pure Safe Rust check: swap files not ending in `wp` (e.g. `.swo`, `.swn`) indicate
/// an existing swap file collision and require unloading the dummy buffer.
#[inline]
fn swap_name_needs_unload(name: &[u8]) -> bool {
    !name.ends_with(b"wp")
}

/// Writes the current directory to `buf`, or why there is none: `:cd` then reports that text.
pub(super) fn current_directory(buf: &mut [u8]) {
    if let Err(why) = crate::runtime_rs::uv::os::current_dir(buf) {
        reovim_base::text::strlcpy_bytes(buf, why.text().to_bytes());
    }
}

fn restore(start: *mut u8) {
    // SAFETY: `start` is a valid NUL-terminated path and `curwin` is live on the editor thread.
    unsafe {
        let mut now = vec![0u8; 4096];
        current_directory(&mut now);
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
pub(crate) fn load(name: *mut u8, start: *mut u8, now: &mut [u8]) -> *mut c_void {
    // SAFETY: `name` and `start` are valid main-thread paths for dummy buffer loading.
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
        let original = BufferNumber::of_opt(LiveBuffer::from_raw(b));
        options::reovim_buf_copy_options(b, FLAGS[2]);
        if crate::value::window::eval_retired::reovim_buffer_open_memline(b) == 1 {
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .field(reovim_state::typed_refs::buf::LOCKED) += 1;
            let mut saved = AutoCommandSave::default();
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
            let mut to_wipe = BufferNumber::NONE;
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
                    to_wipe = original;
                    b = *crate::value::window::host::current_buf();
                }
            }
            context::reovim_autocmd_restore(&raw mut saved);
            if let Some(to_wipe) = to_wipe.get() {
                dispatch::reovim_autocmd_block();
                wipe(to_wipe.as_ptr(), ptr::null_mut());
                dispatch::reovim_autocmd_unblock();
            }
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .field(reovim_state::typed_refs::buf::FLAGS) |= FLAGS[0];
        }
        current_directory(now);
        restore(start);
        if !original.is_live() {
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
    super::reovim_qf_free_all(ptr::null_mut());
    for w in super::retired::all_tab_windows() {
        super::reovim_qf_free_all(w.as_ptr());
    }
    super::render::scratch_release();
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
