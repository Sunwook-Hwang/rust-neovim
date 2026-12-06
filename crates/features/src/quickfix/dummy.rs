//! Dummy buffers and Quickfix teardown retain live autocommand and directory state.
use super::{Stack, jump, retired};
use crate::{
    autocmd::{context, dispatch},
    garray::{self, string_len},
    options,
    storage::memfile::MemFile,
    value::abi_types::Exarg,
    value::{
        abi_types::{AutoCommandSave, BufferReference},
        window,
    },
};
use core::{ffi::c_void, mem, ptr};
pub(super) const FLAGS: [i32; 6] = [128, 16, 5, 17, 4, 2];
pub(super) const IDS: [i32; 2] = [61, 225];
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
unsafe fn restore(start: *mut u8) {
    unsafe {
        let now = crate::allocation::xmalloc(4096usize).cast();
        crate::filesystem::operations::reovim_os_dirname(now, 4096usize);
        if !equal(start, now) {
            let mut e: Exarg = mem::zeroed();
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
        crate::allocation::xfree(now.cast());
    }
}
pub(super) unsafe fn equal(mut a: *const u8, mut b: *const u8) -> bool {
    unsafe {
        loop {
            if *a != *b {
                return false;
            }
            if *a == 0 {
                return true;
            }
            a = a.add(1);
            b = b.add(1);
        }
    }
}
pub(super) unsafe fn wipe(b: *mut c_void, start: *mut u8) {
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
            let mut saved = mem::MaybeUninit::<crate::value::abi_types::ExCleanup>::uninit();
            crate::upcalls_l4_eval::reovim_upcall_l4e_enter_cleanup(saved.as_mut_ptr().cast());
            window::reovim_wipe_buffer(b, true);
            crate::upcalls_l4_eval::reovim_upcall_l4e_leave_cleanup(saved.as_mut_ptr().cast());
            if !start.is_null() {
                restore(start);
            }
            return;
        }
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .field(reovim_state::typed_refs::buf::FLAGS) &= !FLAGS[0];
    }
}
pub(super) unsafe fn unload(b: *mut c_void, start: *mut u8) {
    unsafe {
        if *crate::value::window::host::current_buf() == b {
            return;
        }
        window::reovim_close_buffer(ptr::null_mut(), b, FLAGS[5], false, true);
        restore(start);
    }
}
pub unsafe fn load(name: *mut u8, start: *mut u8, result: *mut u8) -> *mut c_void {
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
        let mut original: BufferReference = mem::zeroed();
        crate::storage::buffer_retired::set_bufref((&raw mut original).cast(), b);
        options::reovim_buf_copy_options(b, FLAGS[2]);
        if crate::value::window::eval_retired::reovim_buffer_open_memline(b) == 1 {
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .field(reovim_state::typed_refs::buf::LOCKED) += 1;
            let mut saved = mem::MaybeUninit::<AutoCommandSave>::uninit();
            context::reovim_autocmd_prepare(saved.as_mut_ptr(), b);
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
            let mut to_wipe: BufferReference = mem::zeroed();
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
                && !*retired::got_int_ptr()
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
            context::reovim_autocmd_restore(saved.as_mut_ptr());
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
pub(super) unsafe fn swap(b: *const c_void) -> bool {
    unsafe {
        let m = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b.cast_mut())
            .field(reovim_state::typed_refs::buf::MEMFILE)
            .cast::<*mut MemFile>();
        if !m.is_null() && !(*m).name.is_null() {
            let name = (*m).name;
            let n = string_len(name);
            return *name.add(n - 1) != b'p' || *name.add(n - 2) != b'w';
        }
        false
    }
}
unsafe fn wipe_stack(s: *mut Stack) {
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
unsafe fn free_all() {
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
        garray::reovim_ga_clear((&raw mut retired::qfga).cast());
    }
}
macro_rules! export{($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Borrowed buffers follow Native locking, reference and autocommand contracts.
 pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$inner($($arg),*)}}
};}
export!(reovim_qf_dummy_restore,restore,(start:*mut u8)->());
export!(reovim_qf_dummy_load,load,(name:*mut u8,start:*mut u8,result:*mut u8)->*mut c_void);
export!(reovim_qf_dummy_wipe,wipe,(b:*mut c_void,start:*mut u8)->());
export!(reovim_qf_dummy_unload,unload,(b:*mut c_void,start:*mut u8)->());
export!(reovim_qf_dummy_swap,swap,(b:*const c_void)->bool);
export!(reovim_qf_dummy_wipe_stack,wipe_stack,(s:*mut Stack)->());
export!(reovim_qf_dummy_free_all,free_all,()->());
/// # Safety
/// Native Quickfix supplies the live stack and canonical host.
pub unsafe extern "C-unwind" fn reovim_qf_dummy_wipe_stack_native(s: *mut Stack) {
    unsafe { wipe_stack(s) }
}
