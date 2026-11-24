//! The main autocommand transaction owns event gates, execution, and ordered restoration.
use super::{
    dispatch::DispatchHost,
    execution::{self, ExecutionHost},
    field,
    registration::{self, ActiveCommand},
    registry,
};
use crate::{
    decoration::ApiObject, input::buffer::SavedRedo,
    value::expression::evaluator::userfunc::SavedCall,
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
pub type Getter = unsafe extern "C-unwind" fn(i32, *mut c_void, i32, bool) -> *mut u8;
#[repr(C)]
pub struct EngineHost {
    pub execution: *const ExecutionHost,
    pub dispatch: *const DispatchHost,
    pub allocation: *const crate::allocation::AllocationHost,
    pub nesting: *mut i32,
    pub shell_busy: *mut bool,
    pub filename: *mut *mut u8,
    pub filename_full: *mut bool,
    pub busy: *mut bool,
    pub no_enter: *const i32,
    pub no_leave: *const i32,
    pub flags: *const u16,
    pub buffer: [usize; 10],
    pub window: [usize; 3],
    pub tab_first: usize,
    pub first_window: *const *mut c_void,
    pub pending_buffer: *mut *mut c_void,
    pub pending_window: *mut *mut c_void,
    pub redraw_disabled: *mut i32,
    pub profiling: *const i32,
    pub key_typed: *mut bool,
    pub need_title: *mut bool,
    pub did_emsg: *mut i32,
    pub max_path: usize,
    pub stack_type: i32,
    pub cmd_flags: i32,
    pub force_offset: usize,
    pub getter: Getter,
}
const AFILE_NULL: u16 = 1;
const NO_EXPAND: u16 = 2;
const RESTORE_CHANGED: u16 = 4;
const SHELL: u16 = 8;
const SHELL_POST: u16 = 16;
const FILETYPE: u16 = 32;
const SYNTAX: u16 = 64;
const ENTER: u16 = 128;
const LEAVE: u16 = 256;
const WIPE: u16 = 512;
fn end(c: u8) -> bool {
    crate::completion::user::reovim_ends_excmd(c as i8 as i32) != 0
}
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn apply(
    h: &EngineHost,
    event: i32,
    mut fname: *mut u8,
    io: *mut u8,
    force: bool,
    group: i32,
    buf: *mut c_void,
    eap: *mut c_void,
    data: *mut ApiObject,
) -> bool {
    unsafe {
        let e = &*h.execution;
        let reg = &*e.registration;
        let groups = &*reg.groups;
        let r = &*groups.registry;
        let m = &*groups.metadata;
        let d = &*h.dispatch;
        let mut short = ptr::null_mut();
        let mut result = false;
        let key = *h.key_typed;
        let flags = if event == m.count {
            0
        } else {
            *h.flags.add(event as usize)
        };
        'run: {
            if event == m.count || (*r.commands.add(event as usize)).size == 0 || *d.blocked != 0 {
                break 'run;
            }
            if *h.busy && !(force || *e.nested) {
                break 'run;
            }
            if (d.aborting)() {
                break 'run;
            }
            if *h.shell_busy && flags & (SHELL | SHELL_POST) != 0 {
                break 'run;
            }
            if super::reovim_autocmd_event_ignored(event, *m.ignored, groups.metadata) {
                break 'run;
            }
            let mut win_ignore = false;
            if (*m.names.add(event as usize)).event <= 0 {
                if buf == *m.current_buffer {
                    win_ignore = super::reovim_autocmd_event_ignored(
                        event,
                        *field::<*mut u8>(*reg.window, h.window[1]),
                        groups.metadata,
                    );
                } else if !buf.is_null() && *field::<i32>(buf, h.buffer[4]) > 0 {
                    win_ignore = true;
                    let mut tab = *reg.first_tab;
                    while !tab.is_null() {
                        let mut win = if tab == *reg.tab {
                            *h.first_window
                        } else {
                            *field::<*mut c_void>(tab, h.tab_first)
                        };
                        while !win.is_null() {
                            if *field::<*mut c_void>(win, h.window[0]) == buf
                                && !super::reovim_autocmd_event_ignored(
                                    event,
                                    *field::<*mut u8>(win, h.window[1]),
                                    groups.metadata,
                                )
                            {
                                win_ignore = false;
                                break;
                            }
                            win = *field::<*mut c_void>(win, h.window[2]);
                        }
                        // Native break exits only the inner window loop; visit later tabs too.
                        tab = *field::<*mut c_void>(tab, reg.next_tab);
                    }
                }
            }
            if win_ignore {
                break 'run;
            }
            if *h.nesting == 10 {
                super::retired::reovim_autocmd_deep_error();
                break 'run;
            }
            if (*h.no_enter != 0 && flags & ENTER != 0) || (*h.no_leave != 0 && flags & LEAVE != 0)
            {
                break 'run;
            }
            let saved_fname = *h.filename;
            let saved_full = *h.filename_full;
            let saved_number = *e.number;
            let saved_match = *e.matched;
            let saved_busy = *h.busy;
            let saved_nested = *e.nested;
            let saved_changed = *field::<i32>(*m.current_buffer, h.buffer[0]) != 0;
            let old_buffer = *m.current_buffer;
            *h.filename = if !io.is_null() {
                io
            } else if flags & AFILE_NULL != 0 {
                ptr::null_mut()
            } else if !fname.is_null() && !end(*fname) {
                fname
            } else if !buf.is_null() {
                *field::<*mut u8>(buf, h.buffer[5])
            } else {
                ptr::null_mut()
            };
            let mut original = ptr::null_mut();
            if !(*h.filename).is_null() {
                original = execution::duplicate(e, *h.filename);
                *h.filename =
                    crate::allocation::reovim_xstrnsave(*h.filename, h.max_path, h.allocation);
            }
            *h.filename_full = false;
            *e.number.cast_mut() = if buf.is_null() {
                0
            } else {
                *field::<i32>(buf, m.buffer_number)
            };
            if fname.is_null() || *fname == 0 {
                fname = if buf.is_null() {
                    ptr::null_mut()
                } else if flags & SYNTAX != 0 {
                    *field::<*mut u8>(buf, h.buffer[7])
                } else if flags & FILETYPE != 0 {
                    *field::<*mut u8>(buf, h.buffer[8])
                } else {
                    if !(*field::<*mut u8>(buf, h.buffer[6])).is_null() {
                        short = execution::duplicate(e, *field::<*mut u8>(buf, h.buffer[6]));
                    }
                    *field::<*mut u8>(buf, h.buffer[5])
                };
                if fname.is_null() {
                    fname = c"".as_ptr().cast_mut().cast();
                }
                fname = execution::duplicate(e, fname);
            } else {
                short = execution::duplicate(e, fname);
                if flags & NO_EXPAND != 0 {
                    fname = execution::duplicate(e, fname);
                    *h.filename_full = true;
                } else {
                    fname = super::retired::FullName_save(fname, false);
                }
            }
            if fname.is_null() {
                ((*r.arrays).free)(short.cast());
                break 'run;
            }
            // BACKSLASH_IN_FILENAME: forward_slash() on the short name and on fname.
            #[cfg(windows)]
            {
                if !short.is_null() {
                    super::retired::forward_slash(short);
                }
                super::retired::forward_slash(fname);
            }
            *e.matched.cast_mut() = fname;
            *h.redraw_disabled += 1;
            super::retired::estack_push(h.stack_type, ptr::null_mut(), 0);
            let stack_length = (*reg.stack).len;
            let saved_script = *e.script;
            let mut wait = MaybeUninit::<u64>::uninit();
            if *h.profiling == 1 {
                super::retired::prof_child_enter(wait.as_mut_ptr());
            }
            let mut call = MaybeUninit::<SavedCall>::uninit();
            super::retired::save_funccal(call.as_mut_ptr());
            let mut redo = MaybeUninit::<SavedRedo>::uninit();
            let mut saved_redo = false;
            if !*h.busy {
                super::retired::save_search_patterns();
                if !super::retired::ins_compl_active() {
                    super::retired::saveRedobuff(redo.as_mut_ptr());
                    saved_redo = true;
                }
                *field::<bool>(*m.current_buffer, h.buffer[1]) =
                    *field::<bool>(*m.current_buffer, h.buffer[2]);
            }
            *h.busy = true;
            *h.shell_busy = flags & SHELL != 0;
            *h.nesting += 1;
            if flags & FILETYPE != 0 {
                *field::<bool>(*m.current_buffer, h.buffer[1]) = true;
            }
            let mut apc = ActiveCommand {
                last_pattern: ptr::null_mut(),
                index: 0,
                size: (*r.commands.add(event as usize)).size,
                original_file: original,
                filename: fname,
                shortname: short,
                tail: super::retired::path_tail(fname),
                group,
                event,
                script: core::mem::zeroed(),
                buffer: *e.number,
                data: ptr::null_mut(),
                next: ptr::null_mut(),
            };
            execution::next(e, &mut apc);
            if !apc.last_pattern.is_null() {
                let active = reg.active.cast_mut();
                apc.next = *active;
                *active = &mut apc;
                apc.data = data;
                let saved_bang = super::retired::reovim_autocmd_get_bang();
                let saved_cmdarg = if !eap.is_null() {
                    let s = super::retired::set_cmdarg(eap.cast(), ptr::null_mut());
                    super::retired::reovim_autocmd_set_bang(
                        *field::<i32>(eap, h.force_offset) as i64
                    );
                    s
                } else {
                    ptr::null_mut()
                };
                result = true;
                if *h.nesting == 1 {
                    super::retired::check_lnums(true);
                } else {
                    super::retired::check_lnums_nested(true);
                }
                let errors = *h.did_emsg;
                let pressed = super::retired::get_pressedreturn();
                super::retired::do_cmdline(
                    ptr::null_mut(),
                    Some(h.getter),
                    ptr::addr_of_mut!(apc).cast(),
                    h.cmd_flags,
                );
                *h.did_emsg += errors;
                super::retired::set_pressedreturn(pressed);
                if *h.nesting == 1 {
                    super::retired::reset_lnums();
                }
                if !eap.is_null() {
                    super::retired::set_cmdarg(ptr::null_mut(), saved_cmdarg);
                    super::retired::reovim_autocmd_set_bang(saved_bang);
                }
                if *active == ptr::addr_of_mut!(apc) {
                    *active = apc.next;
                }
            }
            *h.redraw_disabled -= 1;
            *h.busy = saved_busy;
            *h.shell_busy = false;
            *e.nested = saved_nested;
            let entry = execution::stack_entry(e);
            ((*r.arrays).free)((*field::<*mut u8>(entry.cast(), e.stack_name)).cast());
            super::retired::reovim_autocmd_stack_check(stack_length);
            super::retired::estack_pop();
            ((*r.arrays).free)(original.cast());
            ((*r.arrays).free)((*h.filename).cast());
            *h.filename = saved_fname;
            *h.filename_full = saved_full;
            *e.number.cast_mut() = saved_number;
            *e.matched.cast_mut() = saved_match;
            *e.script = saved_script;
            super::retired::restore_funccal();
            if *h.profiling == 1 {
                super::retired::prof_child_exit(wait.as_mut_ptr());
            }
            *h.key_typed = key;
            ((*r.arrays).free)(fname.cast());
            ((*r.arrays).free)(short.cast());
            *h.nesting -= 1;
            if !*h.busy {
                super::retired::restore_search_patterns();
                if saved_redo {
                    super::retired::restoreRedobuff(redo.as_mut_ptr());
                }
                *field::<bool>(*m.current_buffer, h.buffer[1]) = false;
                while !(*h.pending_buffer).is_null() {
                    let old = *h.pending_buffer;
                    let next = *field::<*mut c_void>(old, h.buffer[9]);
                    ((*r.arrays).free)(old);
                    *h.pending_buffer = next;
                }
                while !(*h.pending_window).is_null() {
                    let old = *h.pending_window;
                    let next = *field::<*mut c_void>(old, h.window[2]);
                    ((*r.arrays).free)(old);
                    *h.pending_window = next;
                }
            }
            if *m.current_buffer == old_buffer && flags & RESTORE_CHANGED != 0 {
                if (*field::<i32>(*m.current_buffer, h.buffer[0]) != 0) != saved_changed {
                    *h.need_title = true;
                }
                *field::<i32>(*m.current_buffer, h.buffer[0]) = i32::from(saved_changed);
            }
            registry::cleanup(r);
        }
        if flags & WIPE != 0 && !buf.is_null() {
            registration::reovim_autocmd_remove_buffer(buf, e.registration);
        }
        if result && flags & FILETYPE != 0 {
            *field::<bool>(*m.current_buffer, h.buffer[3]) = true;
        }
        result
    }
}
/// # Safety
/// Arguments and actual editor-owned host state follow the Native autocommand contract.
#[allow(clippy::too_many_arguments)]
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_autocmd_engine(
    event: i32,
    fname: *mut u8,
    io: *mut u8,
    force: bool,
    group: i32,
    buf: *mut c_void,
    eap: *mut c_void,
    data: *mut ApiObject,
    host: *const EngineHost,
) -> bool {
    unsafe { apply(&*host, event, fname, io, force, group, buf, eap, data) }
}
crate::foundations::layout!(
    reovim_autocmd_engine_layout,
    EngineHost {
        execution,
        dispatch,
        allocation,
        nesting,
        shell_busy,
        filename,
        filename_full,
        busy,
        no_enter,
        no_leave,
        flags,
        buffer,
        window,
        tab_first,
        first_window,
        pending_buffer,
        pending_window,
        redraw_disabled,
        profiling,
        key_typed,
        need_title,
        did_emsg,
        max_path,
        stack_type,
        cmd_flags,
        force_offset,
        getter
    }
);

/// # Safety
/// Output must have room for the provided capacity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_autocmd_engine_saved_layout(
    out: *mut usize,
    capacity: usize,
) -> usize {
    let sizes = [
        core::mem::size_of::<SavedCall>(),
        core::mem::align_of::<SavedCall>(),
        core::mem::size_of::<SavedRedo>(),
        core::mem::align_of::<SavedRedo>(),
    ];
    if capacity >= 4 {
        unsafe {
            ptr::copy_nonoverlapping(sizes.as_ptr(), out, 4);
        }
    }
    4
}
