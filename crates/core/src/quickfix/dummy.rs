//! Dummy buffers and Quickfix teardown retain live autocommand and directory state.
use super::{Stack, jump, retired};
use crate::{
    autocmd::{context, dispatch},
    command::{directories, ranges::Exarg, shell_controller::ShellControllerHost},
    ex_eval::cleanup,
    garray::{self, string_len},
    options,
    storage::memfile::MemFile,
    value::{
        expression::evaluator::{AutoCommandSave, BufferReference},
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
        let _values = &retired::reovim_value_host;
        let d = &retired::reovim_directory_host;
        let now = crate::allocation::xmalloc(d.capacity).cast();
        (d.dirname)(now, d.capacity);
        if !equal(start, now) {
            let w = retired::window_host();
            let mut e: Exarg = mem::zeroed();
            e.arg = start;
            e.cmdidx = IDS[usize::from(
                !(*field::<*mut u8>(*w.current_win, crate::value::window::WIN_LOCALDIR)).is_null(),
            )];
            directories::reovim_ex_cd(&mut e, d);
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
        let w = retired::window_host();
        let nw = jump::BUFFER_WINDOWS;
        while *field::<i32>(b, nw) > 0 {
            let mut did = false;
            if !(*field::<*mut c_void>(*w.first_win, crate::value::window::WIN_NEXT)).is_null() {
                let mut p = *w.first_win;
                while !p.is_null() {
                    if *field::<*mut c_void>(p, crate::value::window::WIN_BUFFER) == b {
                        did = window::reovim_win_close(p, false, false, w) == 1;
                        break;
                    }
                    p = *field(p, crate::value::window::WIN_NEXT);
                }
            }
            if !did {
                *field::<i32>(b, crate::value::window::BUFFER_FLAGS) &= !FLAGS[0];
                return;
            }
        }
        if *w.current_buf != b && *field::<i32>(b, nw) == 0 {
            let mut saved = mem::MaybeUninit::<cleanup::Cleanup>::uninit();
            cleanup::reovim_enter_cleanup(
                saved.as_mut_ptr(),
                &raw const retired::reovim_ex_cleanup_host,
            );
            window::reovim_wipe_buffer(b, true, w);
            cleanup::reovim_leave_cleanup(
                saved.as_mut_ptr(),
                &raw const retired::reovim_ex_cleanup_host,
            );
            if !start.is_null() {
                restore(start);
            }
            return;
        }
        *field::<i32>(b, crate::value::window::BUFFER_FLAGS) &= !FLAGS[0];
    }
}
pub(super) unsafe fn unload(b: *mut c_void, start: *mut u8) {
    unsafe {
        let w = retired::window_host();
        if *w.current_buf == b {
            return;
        }
        window::reovim_close_buffer(ptr::null_mut(), b, FLAGS[5], false, true, w);
        restore(start);
    }
}
pub(super) unsafe fn load(name: *mut u8, start: *mut u8, result: *mut u8) -> *mut c_void {
    unsafe {
        let w = retired::window_host();
        let ctx = &raw const retired::reovim_autocmd_context_host;
        let mut b = window::reovim_buflist_new(
            ptr::null_mut(),
            ptr::null_mut(),
            1,
            crate::value::window::DUMMY_CREATION_FLAGS,
            w,
        );
        if b.is_null() {
            return ptr::null_mut();
        }
        let mut failed = true;
        let mut original: BufferReference = mem::zeroed();
        crate::storage::buffer_retired::set_bufref((&raw mut original).cast(), b);
        options::reovim_buf_copy_options(b, FLAGS[2], retired::option_host() as *const _);
        if crate::value::window::eval_retired::reovim_buffer_open_memline(b) == 1 {
            *field::<i32>(b, crate::value::window::BUFFER_LOCKED) += 1;
            let mut saved = mem::MaybeUninit::<AutoCommandSave>::uninit();
            context::reovim_autocmd_prepare(saved.as_mut_ptr(), b, ctx);
            window::reovim_setfname(*w.current_buf, name, ptr::null_mut(), false, w);
            crate::storage::memline::native::check_need_swap(true);
            *field::<i32>(*w.current_buf, crate::value::window::BUFFER_FLAGS) &= !FLAGS[0];
            let mut to_wipe: BufferReference = mem::zeroed();
            let read = crate::command::ex_cmds_retired::readfile(
                name,
                ptr::null_mut(),
                0,
                0,
                i32::MAX,
                ptr::null_mut(),
                FLAGS[3],
                false,
            );
            *field::<i32>(b, crate::value::window::BUFFER_LOCKED) -= 1;
            if read == 1
                && !*retired::got_int_ptr()
                && *field::<i32>(*w.current_buf, crate::value::window::BUFFER_FLAGS) & FLAGS[1] == 0
            {
                failed = false;
                if *w.current_buf != b {
                    crate::storage::buffer_retired::set_bufref((&raw mut to_wipe).cast(), b);
                    b = *w.current_buf;
                }
            }
            context::reovim_autocmd_restore(saved.as_mut_ptr(), ctx);
            if !to_wipe.buffer.is_null()
                && window::reovim_bufref_valid((&mut to_wipe as *mut BufferReference).cast(), w)
            {
                let au = &raw const retired::reovim_autocmd_dispatch_host;
                dispatch::reovim_autocmd_block(au);
                wipe(to_wipe.buffer, ptr::null_mut());
                dispatch::reovim_autocmd_unblock(au);
            }
            *field::<i32>(b, crate::value::window::BUFFER_FLAGS) |= FLAGS[0];
        }
        (retired::reovim_directory_host.dirname)(result, retired::reovim_directory_host.capacity);
        restore(start);
        if !window::reovim_bufref_valid((&mut original as *mut BufferReference).cast(), w) {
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
        let m = *field::<*mut MemFile>(b.cast_mut(), crate::value::window::BUFFER_MEMFILE);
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
        let w = retired::window_host();
        let b = window::reovim_buflist_findnr((*s).buffer, w);
        if !b.is_null() && *field::<i32>(b, jump::BUFFER_WINDOWS) == 0 {
            let null =
                (*field::<*mut c_void>(*w.current_win, crate::value::window::WIN_BUFFER)).is_null();
            if null {
                *field::<*mut c_void>(*w.current_win, crate::value::window::WIN_BUFFER) =
                    *w.current_buf;
            }
            window::reovim_close_buffer(ptr::null_mut(), b, FLAGS[4], false, false, w);
            (*s).buffer = 0;
            if null {
                *field::<*mut c_void>(*w.current_win, crate::value::window::WIN_BUFFER) =
                    ptr::null_mut();
            }
        }
    }
}
unsafe fn free_all() {
    unsafe {
        let owner = &retired::reovim_quickfix_host;
        let w = retired::window_host();
        super::reovim_qf_free_all(ptr::null_mut(), owner);
        let mut tab = *w.first_tab;
        while !tab.is_null() {
            let mut p: *mut c_void = if tab == *w.current_tab {
                *w.first_win
            } else {
                *field(tab, crate::value::window::TAB_FIRST)
            };
            while !p.is_null() {
                super::reovim_qf_free_all(p, owner);
                p = *field(p, crate::value::window::WIN_NEXT);
            }
            tab = *field(tab, crate::value::window::TAB_NEXT);
        }
        garray::reovim_ga_clear(
            retired::reovim_value_host.array,
            (&raw mut retired::qfga).cast(),
        );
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
pub(crate) struct ShellRef {
    pub(crate) shell: *const ShellControllerHost,
}
// SAFETY: `SHELL_REF` holds an immutable process-lifetime pointer to the shell controller host.
unsafe impl Sync for ShellRef {}
static SHELL_REF: ShellRef = ShellRef {
    shell: &raw const retired::reovim_shell_controller_host,
};
pub(crate) unsafe fn substitution_host() -> *const crate::command::substitution::SubstitutionHost {
    retired::reovim_shell_controller_host.substitution
}
pub(crate) unsafe fn host() -> *const ShellRef {
    &raw const SHELL_REF
}
/// # Safety
/// Native Quickfix supplies the live stack and canonical host.
pub unsafe extern "C-unwind" fn reovim_qf_dummy_wipe_stack_native(s: *mut Stack) {
    unsafe { wipe_stack(s) }
}
