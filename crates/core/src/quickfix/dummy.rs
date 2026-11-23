//! Dummy buffers and Quickfix teardown retain live autocommand and directory state.
use super::{Stack, intake::IntakeHost, open};
use crate::{
    autocmd::{
        context::{self, ContextHost},
        dispatch,
    },
    command::{
        directories::{self, DirectoryHost},
        ranges::Exarg,
        shell_controller::ShellControllerHost,
    },
    ex_eval::cleanup::{self, CleanupHost},
    garray::{self, string_len},
    options::{self, OptionHost},
    storage::memfile::MemFile,
    value::{
        expression::evaluator::{AutoCommandSave, BufferReference},
        window,
    },
};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct DummyHost {
    pub intake: *const IntakeHost,
    pub context: *const ContextHost,
    pub options: *const OptionHost,
    pub directory: *const DirectoryHost,
    pub cleanup: *const CleanupHost,
    pub shell: *const ShellControllerHost,
    pub flags: [i32; 6],
    pub ids: [i32; 2],
    pub swap: unsafe extern "C" fn(bool),
}
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
unsafe fn opens(h: &DummyHost) -> &open::OpenHost {
    unsafe { &*(*(*h.intake).jumps).opens }
}
unsafe fn restore(h: &DummyHost, start: *mut u8) {
    unsafe {
        let o = opens(h);
        let values = &*open::owner(o).values;
        let d = &*h.directory;
        let now = (values.malloc)(d.capacity).cast();
        (d.dirname)(now, d.capacity);
        if !equal(start, now) {
            let w = open::windows(o);
            let mut e: Exarg = mem::zeroed();
            e.arg = start;
            e.cmdidx =
                h.ids[usize::from(!(*field::<*mut u8>(*w.current_win, w.win_localdir)).is_null())];
            directories::reovim_ex_cd(&mut e, d);
        }
        (values.free)(now.cast());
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
pub(super) unsafe fn wipe(h: &DummyHost, b: *mut c_void, start: *mut u8) {
    unsafe {
        let o = opens(h);
        let w = open::windows(o);
        let nw = (*(*h.intake).jumps).buffer_windows;
        while *field::<i32>(b, nw) > 0 {
            let mut did = false;
            if !(*field::<*mut c_void>(*w.first_win, w.win_next)).is_null() {
                let mut p = *w.first_win;
                while !p.is_null() {
                    if *field::<*mut c_void>(p, w.win_buffer) == b {
                        did = window::reovim_win_close(p, false, false, w) == 1;
                        break;
                    }
                    p = *field(p, w.win_next);
                }
            }
            if !did {
                *field::<i32>(b, w.buffer_flags) &= !h.flags[0];
                return;
            }
        }
        if *w.current_buf != b && *field::<i32>(b, nw) == 0 {
            let mut saved = mem::MaybeUninit::<cleanup::Cleanup>::uninit();
            cleanup::reovim_enter_cleanup(saved.as_mut_ptr(), h.cleanup);
            window::reovim_wipe_buffer(b, true, w);
            cleanup::reovim_leave_cleanup(saved.as_mut_ptr(), h.cleanup);
            if !start.is_null() {
                restore(h, start);
            }
            return;
        }
        *field::<i32>(b, w.buffer_flags) &= !h.flags[0];
    }
}
pub(super) unsafe fn unload(h: &DummyHost, b: *mut c_void, start: *mut u8) {
    unsafe {
        let w = open::windows(opens(h));
        if *w.current_buf == b {
            return;
        }
        window::reovim_close_buffer(ptr::null_mut(), b, h.flags[5], false, true, w);
        restore(h, start);
    }
}
pub(super) unsafe fn load(
    h: &DummyHost,
    name: *mut u8,
    start: *mut u8,
    result: *mut u8,
) -> *mut c_void {
    unsafe {
        let o = opens(h);
        let w = open::windows(o);
        let mut b = window::reovim_buflist_new(
            ptr::null_mut(),
            ptr::null_mut(),
            1,
            w.dummy_creation_flags,
            w,
        );
        if b.is_null() {
            return ptr::null_mut();
        }
        let mut failed = true;
        let mut original: BufferReference = mem::zeroed();
        ((*h.context).set_reference)(&mut original, b);
        options::reovim_buf_copy_options(b, h.flags[2], h.options);
        if (w.open_memline)(b) == 1 {
            *field::<i32>(b, w.buffer_locked) += 1;
            let mut saved = mem::MaybeUninit::<AutoCommandSave>::uninit();
            context::reovim_autocmd_prepare(saved.as_mut_ptr(), b, h.context);
            window::reovim_setfname(*w.current_buf, name, ptr::null_mut(), false, w);
            (h.swap)(true);
            *field::<i32>(*w.current_buf, w.buffer_flags) &= !h.flags[0];
            let mut to_wipe: BufferReference = mem::zeroed();
            let read = ((*h.shell).readfile)(
                name,
                ptr::null_mut(),
                0,
                0,
                i32::MAX,
                ptr::null_mut(),
                h.flags[3],
                false,
            );
            *field::<i32>(b, w.buffer_locked) -= 1;
            if read == 1
                && !*open::control(o).interrupted
                && *field::<i32>(*w.current_buf, w.buffer_flags) & h.flags[1] == 0
            {
                failed = false;
                if *w.current_buf != b {
                    ((*h.context).set_reference)(&mut to_wipe, b);
                    b = *w.current_buf;
                }
            }
            context::reovim_autocmd_restore(saved.as_mut_ptr(), h.context);
            if !to_wipe.buffer.is_null()
                && window::reovim_bufref_valid((&mut to_wipe as *mut BufferReference).cast(), w)
            {
                dispatch::reovim_autocmd_block((*h.intake).autocmd);
                wipe(h, to_wipe.buffer, ptr::null_mut());
                dispatch::reovim_autocmd_unblock((*h.intake).autocmd);
            }
            *field::<i32>(b, w.buffer_flags) |= h.flags[0];
        }
        ((*h.directory).dirname)(result, (*h.directory).capacity);
        restore(h, start);
        if !window::reovim_bufref_valid((&mut original as *mut BufferReference).cast(), w) {
            return ptr::null_mut();
        }
        if failed {
            wipe(h, b, start);
            return ptr::null_mut();
        }
        b
    }
}
pub(super) unsafe fn swap(h: &DummyHost, b: *const c_void) -> bool {
    unsafe {
        let w = open::windows(opens(h));
        let m = *field::<*mut MemFile>(b.cast_mut(), w.buffer_memfile);
        if !m.is_null() && !(*m).name.is_null() {
            let name = (*m).name;
            let n = string_len(name);
            return *name.add(n - 1) != b'p' || *name.add(n - 2) != b'w';
        }
        false
    }
}
unsafe fn wipe_stack(h: &DummyHost, s: *mut Stack) {
    unsafe {
        if (*s).buffer == 0 {
            return;
        }
        let w = open::windows(opens(h));
        let b = window::reovim_buflist_findnr((*s).buffer, w);
        if !b.is_null() && *field::<i32>(b, (*(*h.intake).jumps).buffer_windows) == 0 {
            let null = (*field::<*mut c_void>(*w.current_win, w.win_buffer)).is_null();
            if null {
                *field::<*mut c_void>(*w.current_win, w.win_buffer) = *w.current_buf;
            }
            window::reovim_close_buffer(ptr::null_mut(), b, h.flags[4], false, false, w);
            (*s).buffer = 0;
            if null {
                *field::<*mut c_void>(*w.current_win, w.win_buffer) = ptr::null_mut();
            }
        }
    }
}
unsafe fn free_all(h: &DummyHost) {
    unsafe {
        let o = opens(h);
        let owner = open::owner(o);
        let w = open::windows(o);
        super::reovim_qf_free_all(ptr::null_mut(), owner);
        let mut tab = *w.first_tab;
        while !tab.is_null() {
            let mut p: *mut c_void = if tab == *w.current_tab {
                *w.first_win
            } else {
                *field(tab, w.tab_first)
            };
            while !p.is_null() {
                super::reovim_qf_free_all(p, owner);
                p = *field(p, w.win_next);
            }
            tab = *field(tab, w.tab_next);
        }
        garray::reovim_ga_clear(
            (*owner.values).array,
            (*(*(*o.commands).buffer).render).array,
        );
    }
}
macro_rules! export{($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Host fields and borrowed buffers follow Native locking, reference and autocommand contracts.
 #[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const DummyHost)->$ret{unsafe{$inner(&*host,$($arg),*)}}
};}
export!(reovim_qf_dummy_restore,restore,(start:*mut u8)->());
export!(reovim_qf_dummy_load,load,(name:*mut u8,start:*mut u8,result:*mut u8)->*mut c_void);
export!(reovim_qf_dummy_wipe,wipe,(b:*mut c_void,start:*mut u8)->());
export!(reovim_qf_dummy_unload,unload,(b:*mut c_void,start:*mut u8)->());
export!(reovim_qf_dummy_swap,swap,(b:*const c_void)->bool);
export!(reovim_qf_dummy_wipe_stack,wipe_stack,(s:*mut Stack)->());
export!(reovim_qf_dummy_free_all,free_all,()->());
unsafe extern "C" {
    static reovim_quickfix_dummy_host: DummyHost;
}
pub(crate) unsafe fn substitution_host() -> *const crate::command::substitution::SubstitutionHost {
    unsafe { (*reovim_quickfix_dummy_host.shell).substitution }
}

pub(crate) unsafe fn host() -> *const DummyHost {
    &raw const reovim_quickfix_dummy_host
}
/// # Safety
/// Native Quickfix supplies the live stack and canonical host.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_qf_dummy_wipe_stack_native(s: *mut Stack) {
    unsafe { wipe_stack(&reovim_quickfix_dummy_host, s) }
}
/// # Safety
/// Output is writable for capacity native size_t values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_dummy_layout(out: *mut usize, capacity: usize) -> usize {
    let values = [
        mem::size_of::<DummyHost>(),
        mem::align_of::<DummyHost>(),
        mem::offset_of!(DummyHost, intake),
        mem::offset_of!(DummyHost, context),
        mem::offset_of!(DummyHost, options),
        mem::offset_of!(DummyHost, directory),
        mem::offset_of!(DummyHost, cleanup),
        mem::offset_of!(DummyHost, shell),
        mem::offset_of!(DummyHost, flags),
        mem::offset_of!(DummyHost, ids),
        mem::offset_of!(DummyHost, swap),
    ];
    unsafe {
        if capacity >= values.len() {
            ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}
