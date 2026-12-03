//! The main autocommand transaction owns event gates, execution, and ordered restoration.
use super::{
    dispatch::DispatchHost,
    execution, field,
    registration::{self, ActiveCommand},
    registry,
};
use crate::{
    script::api_object::ApiObject, value::abi_types::SavedCall, value::abi_types::SavedRedo,
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
pub type Getter = unsafe extern "C-unwind" fn(i32, *mut c_void, i32, bool) -> *mut u8;
/// Address token: every former `EngineHost` field is a constant now (`BUFFER`); the type stays
/// because entry points and C contracts still pass `&reovim_autocmd_engine_host`.
pub type EngineHost = u8;
/// `{offsetof(buf_T, b_changed), b_did_filetype, b_keep_filetype, b_au_did_filetype,
/// b_nwindows, b_ffname, b_sfname, b_p_syn, b_p_ft, b_next}` (the removed `EngineHost.buffer`).
pub(crate) const BUFFER: [usize; 10] = [208, 7742, 7743, 7744, 136, 160, 168, 10688, 10416, 120];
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
    // SAFETY: pure byte-class check via L4 link-time upcall.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_ends_excmd(c as i8 as i32) != 0 }
}
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn apply(
    _h: &EngineHost,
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
        let mut result = false;
        let key = *KEY_TYPED;
        let flags = if event == super::COUNT {
            0
        } else {
            *FLAGS.add(event as usize)
        };
        'run: {
            if event == super::COUNT
                || (*crate::autocmd::registry::COMMANDS.add(event as usize)).size == 0
                || *crate::autocmd::dispatch::BLOCKED != 0
            {
                break 'run;
            }
            if *BUSY && !(force || *crate::autocmd::execution::NESTED) {
                break 'run;
            }
            if crate::upcalls_l4_eval::reovim_upcall_l4e_aborting() {
                break 'run;
            }
            if *SHELL_BUSY && flags & (SHELL | SHELL_POST) != 0 {
                break 'run;
            }
            if super::reovim_autocmd_event_ignored(event, *super::IGNORED, ptr::null()) {
                break 'run;
            }
            let mut win_ignore = false;
            if (*super::NAMES.add(event as usize)).event <= 0 {
                if buf == *super::CURRENT_BUFFER {
                    win_ignore = super::reovim_autocmd_event_ignored(
                        event,
                        *field::<*mut u8>(*crate::autocmd::registration::WINDOW, WINDOW[1]),
                        ptr::null(),
                    );
                } else if !buf.is_null() && *field::<i32>(buf, BUFFER[4]) > 0 {
                    win_ignore = true;
                    let mut tab = *crate::autocmd::registration::FIRST_TAB;
                    while !tab.is_null() {
                        let mut win = if tab == *crate::autocmd::registration::TAB {
                            *FIRST_WINDOW
                        } else {
                            *field::<*mut c_void>(tab, TAB_FIRST)
                        };
                        while !win.is_null() {
                            if *field::<*mut c_void>(win, WINDOW[0]) == buf
                                && !super::reovim_autocmd_event_ignored(
                                    event,
                                    *field::<*mut u8>(win, WINDOW[1]),
                                    ptr::null(),
                                )
                            {
                                win_ignore = false;
                                break;
                            }
                            win = *field::<*mut c_void>(win, WINDOW[2]);
                        }
                        // Native break exits only the inner window loop; visit later tabs too.
                        tab = *field::<*mut c_void>(tab, crate::autocmd::registration::NEXT_TAB);
                    }
                }
            }
            if win_ignore {
                break 'run;
            }
            if *NESTING == 10 {
                super::retired::reovim_autocmd_deep_error();
                break 'run;
            }
            if (*NO_ENTER != 0 && flags & ENTER != 0) || (*NO_LEAVE != 0 && flags & LEAVE != 0) {
                break 'run;
            }
            let target_buf = if buf.is_null() {
                0
            } else {
                *field::<i32>(buf, super::BUFFER_NUMBER)
            };
            let commands = crate::autocmd::registry::COMMANDS.add(event as usize);
            let mut has_candidate = false;
            for i in 0..(*commands).size {
                let pat = (*(*commands).items.add(i)).pattern;
                if pat.is_null() {
                    continue;
                }
                if group != -3 && group != (*pat).group {
                    continue;
                }
                if (*pat).buffer == 0 || (*pat).buffer == target_buf {
                    has_candidate = true;
                    break;
                }
            }
            if !has_candidate {
                // Keep every observable side effect upstream `apply_autocmds_group` performs
                // when `aucmd_next` finds no matching handler:
                *SHELL_BUSY = false;
                if *BUSY {
                    if flags & FILETYPE != 0
                        && **field::<*mut u8>(*super::CURRENT_BUFFER, BUFFER[8]) != 0
                    {
                        *field::<bool>(*super::CURRENT_BUFFER, BUFFER[1]) = true;
                    }
                } else {
                    *field::<bool>(*super::CURRENT_BUFFER, BUFFER[1]) = false;
                    while !(*PENDING_BUFFER).is_null() {
                        let old = *PENDING_BUFFER;
                        let next = *field::<*mut c_void>(old, BUFFER[9]);
                        (*crate::autocmd::registry::ARRAYS).free(old);
                        *PENDING_BUFFER = next;
                    }
                    while !(*PENDING_WINDOW).is_null() {
                        let old = *PENDING_WINDOW;
                        let next = *field::<*mut c_void>(old, WINDOW[2]);
                        (*crate::autocmd::registry::ARRAYS).free(old);
                        *PENDING_WINDOW = next;
                    }
                }
                registry::cleanup();
                break 'run;
            }
            let saved_fname = *FILENAME;
            let saved_full = *FILENAME_FULL;
            let saved_number = *crate::autocmd::execution::NUMBER;
            let saved_match = *crate::autocmd::execution::MATCHED;
            let saved_busy = *BUSY;
            let saved_nested = *crate::autocmd::execution::NESTED;
            let saved_changed = *field::<i32>(*super::CURRENT_BUFFER, BUFFER[0]) != 0;
            let old_buffer = *super::CURRENT_BUFFER;
            *FILENAME = if !io.is_null() {
                io
            } else if flags & AFILE_NULL != 0 {
                ptr::null_mut()
            } else if !fname.is_null() && !end(*fname) {
                fname
            } else if !buf.is_null() {
                *field::<*mut u8>(buf, BUFFER[5])
            } else {
                ptr::null_mut()
            };
            // `<afile>` keeps its own copy: expanding it may replace and free it.
            let original_src = *FILENAME;
            if !(*FILENAME).is_null() {
                *FILENAME = crate::allocation::reovim_xstrnsave(*FILENAME, MAX_PATH, ALLOCATION);
                FIRE_COPIES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            }
            let mut short_src = ptr::null_mut();
            let mut full = ptr::null_mut();
            *FILENAME_FULL = false;
            *crate::autocmd::execution::NUMBER.cast_mut() = if buf.is_null() {
                0
            } else {
                *field::<i32>(buf, super::BUFFER_NUMBER)
            };
            if fname.is_null() || *fname == 0 {
                fname = if buf.is_null() {
                    ptr::null_mut()
                } else if flags & SYNTAX != 0 {
                    *field::<*mut u8>(buf, BUFFER[7])
                } else if flags & FILETYPE != 0 {
                    *field::<*mut u8>(buf, BUFFER[8])
                } else {
                    if !(*field::<*mut u8>(buf, BUFFER[6])).is_null() {
                        short_src = *field::<*mut u8>(buf, BUFFER[6]);
                    }
                    *field::<*mut u8>(buf, BUFFER[5])
                };
                if fname.is_null() {
                    fname = c"".as_ptr().cast_mut().cast();
                }
            } else {
                short_src = fname;
                if flags & NO_EXPAND != 0 {
                    *FILENAME_FULL = true;
                } else {
                    full = super::retired::FullName_save(fname, false);
                    FIRE_COPIES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                    if full.is_null() {
                        break 'run;
                    }
                    fname = full;
                }
            }
            // One allocation holds the names that live exactly as long as this fire.
            let (pack, [original, packed_short, packed_fname]) = execution::pack_names([
                original_src,
                short_src,
                if full.is_null() {
                    fname
                } else {
                    ptr::null_mut()
                },
            ]);
            FIRE_COPIES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            let short = packed_short;
            if full.is_null() {
                fname = packed_fname;
            }
            // BACKSLASH_IN_FILENAME: forward_slash() on the short name and on fname.
            #[cfg(windows)]
            {
                if !short.is_null() {
                    super::retired::forward_slash(short);
                }
                super::retired::forward_slash(fname);
            }
            *crate::autocmd::execution::MATCHED.cast_mut() = fname;
            FIRES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            *REDRAW_DISABLED += 1;
            super::retired::estack_push(STACK_TYPE, ptr::null_mut(), 0);
            let stack_length = (*crate::autocmd::registration::STACK).len;
            let saved_script = *crate::autocmd::execution::SCRIPT;
            let mut wait = MaybeUninit::<u64>::uninit();
            if *PROFILING == 1 {
                super::retired::prof_child_enter(wait.as_mut_ptr());
            }
            let mut call = MaybeUninit::<SavedCall>::uninit();
            super::retired::save_funccal(call.as_mut_ptr().cast());
            let mut redo = MaybeUninit::<SavedRedo>::uninit();
            let mut saved_redo = false;
            if !*BUSY {
                super::retired::save_search_patterns();
                if !super::retired::ins_compl_active() {
                    super::retired::saveRedobuff(redo.as_mut_ptr().cast());
                    saved_redo = true;
                }
                *field::<bool>(*super::CURRENT_BUFFER, BUFFER[1]) =
                    *field::<bool>(*super::CURRENT_BUFFER, BUFFER[2]);
            }
            *BUSY = true;
            *SHELL_BUSY = flags & SHELL != 0;
            *NESTING += 1;
            // FileType counts for did_filetype() / :setf only if 'filetype' is set (Neovim #41711).
            if flags & FILETYPE != 0 && **field::<*mut u8>(*super::CURRENT_BUFFER, BUFFER[8]) != 0 {
                *field::<bool>(*super::CURRENT_BUFFER, BUFFER[1]) = true;
            }
            let mut apc = ActiveCommand {
                last_pattern: ptr::null_mut(),
                index: 0,
                size: (*crate::autocmd::registry::COMMANDS.add(event as usize)).size,
                original_file: original,
                filename: fname,
                shortname: short,
                tail: super::retired::path_tail(fname),
                group,
                event,
                script: core::mem::zeroed(),
                buffer: *crate::autocmd::execution::NUMBER,
                data: ptr::null_mut(),
                next: ptr::null_mut(),
            };
            execution::next(&mut apc);
            if !apc.last_pattern.is_null() {
                let active = crate::autocmd::registration::ACTIVE.cast_mut();
                apc.next = *active;
                *active = &mut apc;
                apc.data = data;
                let saved_bang = super::retired::reovim_autocmd_get_bang();
                let saved_cmdarg = if !eap.is_null() {
                    let s = super::retired::set_cmdarg(eap.cast(), ptr::null_mut());
                    super::retired::reovim_autocmd_set_bang(*field::<i32>(eap, FORCE_OFFSET) as i64);
                    s
                } else {
                    ptr::null_mut()
                };
                result = true;
                if *NESTING == 1 {
                    super::retired::check_lnums(true);
                } else {
                    super::retired::check_lnums_nested(true);
                }
                let errors = *DID_EMSG;
                let pressed = super::retired::get_pressedreturn();
                super::retired::do_cmdline(
                    ptr::null_mut(),
                    Some(crate::autocmd::retired::getnextac),
                    ptr::addr_of_mut!(apc).cast(),
                    CMD_FLAGS,
                );
                *DID_EMSG += errors;
                super::retired::set_pressedreturn(pressed);
                if *NESTING == 1 {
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
            *REDRAW_DISABLED -= 1;
            *BUSY = saved_busy;
            *SHELL_BUSY = false;
            *crate::autocmd::execution::NESTED = saved_nested;
            execution::release_stack_name(&apc);
            super::retired::reovim_autocmd_stack_check(stack_length);
            super::retired::estack_pop();
            (*crate::autocmd::registry::ARRAYS).free((*FILENAME).cast());
            *FILENAME = saved_fname;
            *FILENAME_FULL = saved_full;
            *crate::autocmd::execution::NUMBER.cast_mut() = saved_number;
            *crate::autocmd::execution::MATCHED.cast_mut() = saved_match;
            *crate::autocmd::execution::SCRIPT = saved_script;
            super::retired::restore_funccal();
            if *PROFILING == 1 {
                super::retired::prof_child_exit(wait.as_mut_ptr());
            }
            *KEY_TYPED = key;
            (*crate::autocmd::registry::ARRAYS).free(pack.cast());
            (*crate::autocmd::registry::ARRAYS).free(full.cast());
            *NESTING -= 1;
            if !*BUSY {
                super::retired::restore_search_patterns();
                if saved_redo {
                    super::retired::restoreRedobuff(redo.as_mut_ptr().cast());
                }
                *field::<bool>(*super::CURRENT_BUFFER, BUFFER[1]) = false;
                while !(*PENDING_BUFFER).is_null() {
                    let old = *PENDING_BUFFER;
                    let next = *field::<*mut c_void>(old, BUFFER[9]);
                    (*crate::autocmd::registry::ARRAYS).free(old);
                    *PENDING_BUFFER = next;
                }
                while !(*PENDING_WINDOW).is_null() {
                    let old = *PENDING_WINDOW;
                    let next = *field::<*mut c_void>(old, WINDOW[2]);
                    (*crate::autocmd::registry::ARRAYS).free(old);
                    *PENDING_WINDOW = next;
                }
            }
            if *super::CURRENT_BUFFER == old_buffer && flags & RESTORE_CHANGED != 0 {
                if (*field::<i32>(*super::CURRENT_BUFFER, BUFFER[0]) != 0) != saved_changed {
                    *NEED_TITLE = true;
                }
                *field::<i32>(*super::CURRENT_BUFFER, BUFFER[0]) = i32::from(saved_changed);
            }
            registry::cleanup();
        }
        if flags & WIPE != 0 && !buf.is_null() {
            registration::reovim_autocmd_remove_buffer(buf, ptr::null());
        }
        if result && flags & FILETYPE != 0 {
            *field::<bool>(*super::CURRENT_BUFFER, BUFFER[3]) = true;
        }
        result
    }
}
/// # Safety
/// Arguments and actual editor-owned host state follow the Native autocommand contract.
#[allow(clippy::too_many_arguments)]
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
    // Caller guarantees `host`, `buf`, `fname`, `io`, `eap`, and `data` for this dispatch.
    // SAFETY: the `reovim_autocmd_engine` ABI contract holds for every pointer argument.
    unsafe { apply(&*host, event, fname, io, force, group, buf, eap, data) }
}

/// # Safety
/// Output must have room for the provided capacity.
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

// Compile-time values that replaced `EngineHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `&reovim_autocmd_dispatch_host`
pub(crate) const DISPATCH: *const DispatchHost =
    &raw const crate::autocmd::retired::reovim_autocmd_dispatch_host;
/// `&reovim_allocation_host`
pub(crate) const ALLOCATION: *const crate::allocation::AllocationHost =
    &raw const crate::foundations::memory_retired::reovim_allocation_host;
/// `&reovim_autocmd_nesting`
pub(crate) const NESTING: *mut i32 = &raw mut crate::autocmd::retired::reovim_autocmd_nesting;
/// `&reovim_autocmd_shell_busy`
pub(crate) const SHELL_BUSY: *mut bool =
    &raw mut crate::autocmd::retired::reovim_autocmd_shell_busy;
/// `&autocmd_fname`
pub(crate) const FILENAME: *mut *mut u8 =
    (&raw mut crate::startup::globals_retired::autocmd_fname).cast();
/// `&autocmd_fname_full`
pub(crate) const FILENAME_FULL: *mut bool =
    (&raw mut crate::startup::globals_retired::autocmd_fname_full).cast();
/// `&autocmd_busy`
pub(crate) const BUSY: *mut bool = (&raw mut crate::startup::globals_retired::autocmd_busy).cast();
/// `&autocmd_no_enter`
pub(crate) const NO_ENTER: *const i32 =
    (&raw const crate::startup::globals_retired::autocmd_no_enter).cast();
/// `&autocmd_no_leave`
pub(crate) const NO_LEAVE: *const i32 =
    (&raw const crate::startup::globals_retired::autocmd_no_leave).cast();
/// `&ENGINE_FLAGS`
pub(crate) const FLAGS: *const u16 = (&raw const crate::autocmd::retired::ENGINE_FLAGS).cast();
/// `{offsetof(win_T, w_buffer), offsetof(win_T, w_p_eiw), offsetof(win_T, w_next)}`
pub(crate) const WINDOW: [usize; 3] = [8, 840, 112];
/// `offsetof(tabpage_T, tp_firstwin)`
pub(crate) const TAB_FIRST: usize = 40;
/// `&firstwin`
pub(crate) const FIRST_WINDOW: *const *mut c_void =
    (&raw const crate::startup::globals_retired::firstwin).cast();
/// `&au_pending_free_buf`
pub(crate) const PENDING_BUFFER: *mut *mut c_void =
    (&raw mut crate::startup::globals_retired::au_pending_free_buf).cast();
/// `&au_pending_free_win`
pub(crate) const PENDING_WINDOW: *mut *mut c_void =
    (&raw mut crate::startup::globals_retired::au_pending_free_win).cast();
/// `&RedrawingDisabled`
pub(crate) const REDRAW_DISABLED: *mut i32 =
    (&raw mut crate::startup::globals_retired::RedrawingDisabled).cast();
/// `&do_profiling`
pub(crate) const PROFILING: *const i32 =
    (&raw const crate::startup::globals_retired::do_profiling).cast();
/// `&KeyTyped`
pub(crate) const KEY_TYPED: *mut bool = (&raw mut crate::startup::globals_retired::KeyTyped).cast();
/// `&need_maketitle`
pub(crate) const NEED_TITLE: *mut bool =
    (&raw mut crate::startup::globals_retired::need_maketitle).cast();
/// `&did_emsg`
pub(crate) const DID_EMSG: *mut i32 = (&raw mut crate::startup::globals_retired::did_emsg).cast();
/// `MAXPATHL`
pub(crate) const MAX_PATH: usize = 4096;
/// `ETYPE_AUCMD`
pub(crate) const STACK_TYPE: i32 = 3;
/// `DOCMD_NOWAIT | DOCMD_VERBOSE | DOCMD_REPEAT`
pub(crate) const CMD_FLAGS: i32 = 7;
/// `offsetof(exarg_T, forceit)`
pub(crate) const FORCE_OFFSET: usize = 76;

/// Owned copies of file names made per autocmd fire (RS-127 test hook).
pub(crate) static FIRE_COPIES: core::sync::atomic::AtomicU64 =
    core::sync::atomic::AtomicU64::new(0);
/// Fires of `apply` that reached the command loop (RS-127 test hook).
pub(crate) static FIRES: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Writes the RS-127 counters to `RVI_AUTOCMD_FIRE_STATS` at exit (test hook).
pub fn dump_fire_stats() {
    use core::sync::atomic::Ordering::Relaxed;
    if let Ok(path) = std::env::var("RVI_AUTOCMD_FIRE_STATS")
        && !path.is_empty()
    {
        let _ = std::fs::write(
            &path,
            format!(
                "{{\"fires\":{},\"copies\":{},\"names\":{}}}\n",
                FIRES.load(Relaxed),
                FIRE_COPIES.load(Relaxed),
                super::execution::NAME_BUILDS.load(Relaxed)
            ),
        );
    }
}
