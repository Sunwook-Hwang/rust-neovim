//! The main autocommand transaction owns event gates, execution, and ordered restoration.
use super::{
    execution, field,
    registration::{self, ActiveCommand},
    registry,
};
use crate::{
    script::api_object::ApiObject, value::abi_types::SavedCall, value::abi_types::SavedRedo,
};
use core::{
    ffi::{CStr, c_void},
    mem::MaybeUninit,
    ptr,
};
use reovim_base::editor_globals::SharedCStr;
pub type Getter = unsafe extern "C-unwind" fn(i32, *mut c_void, i32, bool) -> *mut u8;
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
    reovim_base::text::ends_excmd_byte(c as i8 as i32)
}
#[allow(clippy::too_many_arguments)]
pub(super) fn apply(
    event: i32,
    mut fname: *mut u8,
    io: *mut u8,
    force: bool,
    group: i32,
    buf: *mut c_void,
    eap: *mut c_void,
    data: *mut ApiObject,
) -> bool {
    // SAFETY: Runs on the main editor thread with valid Neovim autocmd globals and inputs.
    unsafe {
        let mut result = false;
        let key = reovim_base::editor_globals::key_typed();
        let flags = if event == super::COUNT {
            0
        } else {
            *FLAGS.add(event as usize)
        };
        'run: {
            if event == super::COUNT
                || !registry::has_commands(event)
                || crate::autocmd::dispatch::is_blocked()
            {
                break 'run;
            }
            if reovim_base::editor_globals::autocmd_busy() != 0
                && !(force || super::retired::nested())
            {
                break 'run;
            }
            if crate::upcalls_features::reovim_upcall_feat_ex_aborting() {
                break 'run;
            }
            if super::retired::shell_busy() && flags & (SHELL | SHELL_POST) != 0 {
                break 'run;
            }
            if super::reovim_autocmd_event_ignored(event, *super::IGNORED, ptr::null()) {
                break 'run;
            }
            let mut win_ignore = false;
            if super::retired::EVENT_NAMES[event as usize].event <= 0 {
                if buf == *super::CURRENT_BUFFER {
                    win_ignore = super::reovim_autocmd_event_ignored(
                        event,
                        *field::<*mut u8>(*crate::autocmd::registration::WINDOW, WINDOW[1]),
                        ptr::null(),
                    );
                } else if !buf.is_null() && *field::<i32>(buf, BUFFER[4]) > 0 {
                    use reovim_base::typed_refs::{LiveTabpage, LiveWindow, WindowIter};
                    win_ignore = true;
                    let mut tab_cur =
                        LiveTabpage::from_raw(*crate::autocmd::registration::FIRST_TAB);
                    while let Some(tab) = tab_cur {
                        let first_win = if tab.as_ptr() == *crate::autocmd::registration::TAB {
                            *FIRST_WINDOW
                        } else {
                            tab.first_win().map_or(ptr::null_mut(), |w| w.as_ptr())
                        };
                        for win_ref in WindowIter::from_raw(first_win) {
                            if let Some(win) = LiveWindow::from_raw(win_ref.as_ptr())
                                && win.buffer().is_some_and(|b| b.as_ptr() == buf)
                                && !super::reovim_autocmd_event_ignored(
                                    event,
                                    *field::<*mut u8>(win.as_ptr(), WINDOW[1]),
                                    ptr::null(),
                                )
                            {
                                win_ignore = false;
                                break;
                            }
                        }
                        // Native break exits only the inner window loop; visit later tabs too.
                        tab_cur = tab.next();
                    }
                }
            }
            if win_ignore {
                break 'run;
            }
            if super::retired::nesting() == 10 {
                super::retired::reovim_autocmd_deep_error();
                break 'run;
            }
            if (reovim_base::editor_globals::autocmd_no_enter() != 0 && flags & ENTER != 0)
                || (reovim_base::editor_globals::autocmd_no_leave() != 0 && flags & LEAVE != 0)
            {
                break 'run;
            }
            let target_buf = if buf.is_null() {
                0
            } else {
                *field::<i32>(buf, super::BUFFER_NUMBER)
            };
            let has_candidate = registry::any_live_pattern(event, |pat, _| {
                (group == -3 || group == pat.group) && (pat.buffer == 0 || pat.buffer == target_buf)
            });
            if !has_candidate {
                // Keep every observable side effect upstream `apply_autocmds_group` performs
                // when `aucmd_next` finds no matching handler:
                super::retired::set_shell_busy(false);
                if reovim_base::editor_globals::autocmd_busy() != 0 {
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
                        reovim_base::array_host::free(old);
                        *PENDING_BUFFER = next;
                    }
                    while !(*PENDING_WINDOW).is_null() {
                        let old = *PENDING_WINDOW;
                        let next = *field::<*mut c_void>(old, WINDOW[2]);
                        reovim_base::array_host::free(old);
                        *PENDING_WINDOW = next;
                    }
                }
                registry::cleanup();
                break 'run;
            }
            let saved_fname = reovim_base::editor_globals::AUTOCMD_FNAME.get();
            let saved_full = reovim_base::editor_globals::autocmd_fname_full() != 0;
            let saved_number = reovim_base::editor_globals::autocmd_bufnr();
            let saved_match = reovim_base::editor_globals::AUTOCMD_MATCH.get();
            let saved_busy = reovim_base::editor_globals::autocmd_busy();
            let saved_nested = super::retired::nested();
            let saved_changed = *field::<i32>(*super::CURRENT_BUFFER, BUFFER[0]) != 0;
            let old_buffer = *super::CURRENT_BUFFER;
            let original_src = if !io.is_null() {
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
            let mut short_src = ptr::null_mut();
            let mut full = ptr::null_mut();
            reovim_base::editor_globals::set_autocmd_fname_full(0);
            reovim_base::editor_globals::set_autocmd_bufnr(if buf.is_null() {
                0
            } else {
                *field::<i32>(buf, super::BUFFER_NUMBER)
            });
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
                    reovim_base::editor_globals::set_autocmd_fname_full(1);
                } else {
                    full = super::retired::FullName_save(fname, false);
                    FIRE_COPIES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                    if full.is_null() {
                        break 'run;
                    }
                    fname = full;
                }
            }
            // One shared allocation holds the names of this fire; `<afile>` and
            // `<amatch>` share it, and expanding `<afile>` replaces only the global.
            let bytes = |name: *mut u8| super::groups::opt_cstr(name).map(CStr::to_bytes);
            // `<afile>` is the original name cut to MAX_PATH bytes, like `xstrnsave()`.
            let original_bytes = bytes(original_src);
            let cut_bytes = original_bytes
                .filter(|n| n.len() > MAX_PATH)
                .map(|n| &n[..MAX_PATH]);
            let [original_name, cut_name, short_name, match_name] = SharedCStr::pack(
                [original_bytes, cut_bytes, bytes(short_src), bytes(fname)],
                // BACKSLASH_IN_FILENAME: forward_slash() on the short name and on fname.
                |i, name| {
                    if cfg!(windows) && i > 1 {
                        reovim_base::paths::forward_slash_bytes(name);
                    }
                },
            );
            FIRE_COPIES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            let name_ptr = |name: &Option<SharedCStr>| {
                name.as_ref().map_or(ptr::null_mut(), |n| {
                    n.as_c_str().as_ptr().cast_mut().cast::<u8>()
                })
            };
            let original = name_ptr(&original_name);
            let short = name_ptr(&short_name);
            fname = name_ptr(&match_name);
            reovim_base::editor_globals::AUTOCMD_FNAME
                .replace(cut_name.or_else(|| original_name.clone()));
            reovim_base::editor_globals::AUTOCMD_MATCH.replace(match_name.clone());
            FIRES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            reovim_base::editor_globals::adjust_redrawing_disabled(1);
            super::retired::estack_push(STACK_TYPE, ptr::null_mut(), 0);
            let stack_length = (*crate::autocmd::registration::STACK).len;
            let saved_script = *crate::autocmd::execution::SCRIPT;
            let mut wait = 0u64;
            if reovim_base::editor_globals::do_profiling() == 1 {
                super::retired::prof_child_enter(&mut wait);
            }
            let mut call = MaybeUninit::<SavedCall>::uninit();
            super::retired::save_funccal(call.as_mut_ptr().cast());
            let mut redo = MaybeUninit::<SavedRedo>::uninit();
            let mut saved_redo = false;
            if reovim_base::editor_globals::autocmd_busy() == 0 {
                super::retired::save_search_patterns();
                if !super::retired::ins_compl_active() {
                    super::retired::saveRedobuff(redo.as_mut_ptr().cast());
                    saved_redo = true;
                }
                *field::<bool>(*super::CURRENT_BUFFER, BUFFER[1]) =
                    *field::<bool>(*super::CURRENT_BUFFER, BUFFER[2]);
            }
            reovim_base::editor_globals::set_autocmd_busy(1);
            super::retired::set_shell_busy(flags & SHELL != 0);
            super::retired::inc_nesting();
            // FileType counts for did_filetype() / :setf only if 'filetype' is set (Neovim #41711).
            if flags & FILETYPE != 0 && **field::<*mut u8>(*super::CURRENT_BUFFER, BUFFER[8]) != 0 {
                *field::<bool>(*super::CURRENT_BUFFER, BUFFER[1]) = true;
            }
            let mut apc = ActiveCommand {
                last_pattern: ptr::null_mut(),
                index: 0,
                size: registry::event_command_count(event),
                original_file: original,
                filename: fname,
                shortname: short,
                tail: super::retired::path_tail(fname),
                group,
                event,
                script: crate::value::abi_types::ScriptContext {
                    id: 0,
                    sequence: 0,
                    line: 0,
                    channel: 0,
                },
                buffer: reovim_base::editor_globals::autocmd_bufnr(),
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
                if super::retired::nesting() == 1 {
                    super::retired::check_lnums(true);
                } else {
                    super::retired::check_lnums_nested(true);
                }
                let errors = reovim_base::editor_globals::did_emsg();
                let pressed = super::retired::get_pressedreturn();
                super::retired::do_cmdline(
                    ptr::null_mut(),
                    Some(crate::autocmd::retired::getnextac),
                    ptr::addr_of_mut!(apc).cast(),
                    CMD_FLAGS,
                );
                reovim_base::editor_globals::adjust_did_emsg(errors);
                super::retired::set_pressedreturn(pressed);
                if super::retired::nesting() == 1 {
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
            reovim_base::editor_globals::adjust_redrawing_disabled(-1);
            reovim_base::editor_globals::set_autocmd_busy(saved_busy);
            super::retired::set_shell_busy(false);
            super::retired::set_nested(saved_nested);
            execution::release_stack_name(&apc);
            super::retired::reovim_autocmd_stack_check(stack_length);
            super::retired::estack_pop();
            reovim_base::editor_globals::AUTOCMD_FNAME.replace(saved_fname);
            reovim_base::editor_globals::set_autocmd_fname_full(i32::from(saved_full));
            reovim_base::editor_globals::set_autocmd_bufnr(saved_number);
            reovim_base::editor_globals::AUTOCMD_MATCH.replace(saved_match);
            *crate::autocmd::execution::SCRIPT = saved_script;
            super::retired::restore_funccal();
            if reovim_base::editor_globals::do_profiling() == 1 {
                super::retired::prof_child_exit(&mut wait);
            }
            reovim_base::editor_globals::set_key_typed(key);
            reovim_base::array_host::free(full.cast());
            super::retired::dec_nesting();
            if reovim_base::editor_globals::autocmd_busy() == 0 {
                super::retired::restore_search_patterns();
                if saved_redo {
                    super::retired::restoreRedobuff(redo.as_mut_ptr().cast());
                }
                *field::<bool>(*super::CURRENT_BUFFER, BUFFER[1]) = false;
                while !(*PENDING_BUFFER).is_null() {
                    let old = *PENDING_BUFFER;
                    let next = *field::<*mut c_void>(old, BUFFER[9]);
                    reovim_base::array_host::free(old);
                    *PENDING_BUFFER = next;
                }
                while !(*PENDING_WINDOW).is_null() {
                    let old = *PENDING_WINDOW;
                    let next = *field::<*mut c_void>(old, WINDOW[2]);
                    reovim_base::array_host::free(old);
                    *PENDING_WINDOW = next;
                }
            }
            if *super::CURRENT_BUFFER == old_buffer && flags & RESTORE_CHANGED != 0 {
                if (*field::<i32>(*super::CURRENT_BUFFER, BUFFER[0]) != 0) != saved_changed {
                    reovim_base::editor_globals::set_need_maketitle(1);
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
) -> bool {
    apply(event, fname, io, force, group, buf, eap, data)
}

// Compile-time values that replaced `EngineHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `&ENGINE_FLAGS`
pub(crate) const FLAGS: *const u16 = (&raw const crate::autocmd::retired::ENGINE_FLAGS).cast();
/// `{offsetof(win_T, w_buffer), offsetof(win_T, w_p_eiw), offsetof(win_T, w_next)}`
pub(crate) const WINDOW: [usize; 3] = [
    reovim_base::typed_refs::win::BUFFER.offset(),
    840,
    reovim_base::typed_refs::win::NEXT.offset(),
];
/// `offsetof(tabpage_T, tp_firstwin)`
pub(crate) const TAB_FIRST: usize = reovim_base::typed_refs::tab::FIRST.offset();
/// `&firstwin`
pub(crate) const FIRST_WINDOW: *const *mut c_void = crate::startup::globals_retired::firstwin
    .get()
    .cast_const()
    .cast();
/// `&au_pending_free_buf`
pub(crate) const PENDING_BUFFER: *mut *mut c_void =
    crate::startup::globals_retired::au_pending_free_buf
        .get()
        .cast();
/// `&au_pending_free_win`
pub(crate) const PENDING_WINDOW: *mut *mut c_void =
    crate::startup::globals_retired::au_pending_free_win
        .get()
        .cast();
/// `MAXPATHL`
pub(crate) const MAX_PATH: usize = 4096;
/// `ETYPE_AUCMD`
pub(crate) const STACK_TYPE: i32 = 3;
/// `DOCMD_NOWAIT | DOCMD_VERBOSE | DOCMD_REPEAT`
pub(crate) const CMD_FLAGS: i32 = 7;
/// `offsetof(exarg_T, forceit)`
pub(crate) const FORCE_OFFSET: usize = reovim_base::typed_refs::exarg::COMMAND_FORCE.offset();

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
