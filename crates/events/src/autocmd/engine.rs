//! The main autocommand transaction owns event gates, execution, and ordered restoration.
use super::{
    execution, field,
    registration::{self, ActiveCommand},
    registry,
};
use crate::{script::api_object::ApiObject, value::abi_types::SavedCall};
use core::{
    ffi::{CStr, c_void},
    mem::MaybeUninit,
    ptr,
};
use reovim_base::autocmd_event::{AutoEvent, AutoText};
use reovim_base::buffer_store::BufferNumber;
use reovim_base::editor_globals::SharedCStr;
use reovim_base::typed_refs::{LiveBuffer, buf, win};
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
/// The text itself, or the name `buffer` has now.
fn text_of<'a>(text: AutoText<'a>, buffer: Option<LiveBuffer<'a>>) -> Option<&'a CStr> {
    match text {
        AutoText::None => None,
        AutoText::BufferName => buffer.and_then(|b| b.read_cstr(buf::FNAME)),
        AutoText::Text(text) => Some(text),
    }
}

pub(super) fn apply(
    request: AutoEvent<'_>,
    group: i32,
    command: Option<&crate::value::abi_types::Exarg>,
    data: Option<&ApiObject>,
) -> bool {
    let AutoEvent {
        event,
        name,
        file,
        force,
        buffer: target,
    } = request;
    // `COUNT` names no event, and neither does a number outside the table.
    let flags = usize::try_from(event)
        .ok()
        .and_then(|event| super::retired::ENGINE_FLAGS.get(event).copied())
        .unwrap_or(0);
    // SAFETY: Runs on the main editor thread with the autocommand globals of the editor.
    unsafe {
        let mut result = false;
        let key = reovim_base::editor_globals::key_typed();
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
            if super::is_event_ignored(
                event,
                reovim_base::option_values::EVENTIGNORE.read().to_bytes(),
                true,
            ) {
                break 'run;
            }
            // Nothing below runs user code before the names are copied.
            let buffer = target.get();
            let mut win_ignore = false;
            if super::retired::EVENT_NAMES[event as usize].event <= 0 {
                if target.names(reovim_base::live_state::current_buffer()) {
                    let eiw =
                        *field::<*mut u8>(reovim_base::live_state::current_window_ptr(), WINDOW[1]);
                    win_ignore = super::groups::opt_cstr(eiw)
                        .is_some_and(|s| super::is_event_ignored(event, s.to_bytes(), false));
                } else if let Some(buffer) = buffer.filter(|b| b.read(buf::WINDOWS) > 0) {
                    win_ignore = !buffer.windows().any(|win| {
                        !win.read_cstr(win::P_EIW)
                            .is_some_and(|s| super::is_event_ignored(event, s.to_bytes(), false))
                    });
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
            let target_buf = i32::from(target);
            let has_candidate = registry::any_live_pattern(event, |pat, _| {
                (group == -3 || group == pat.group)
                    && pat.scope.buffer().is_none_or(|number| number == target_buf)
            });
            if !has_candidate {
                // Keep every observable side effect upstream `apply_autocmds_group` performs
                // when `aucmd_next` finds no matching handler:
                super::retired::set_shell_busy(false);
                if reovim_base::editor_globals::autocmd_busy() != 0 {
                    if flags & FILETYPE != 0
                        && **field::<*mut u8>(
                            reovim_base::live_state::current_buffer_ptr(),
                            BUFFER[8],
                        ) != 0
                    {
                        *field::<bool>(reovim_base::live_state::current_buffer_ptr(), BUFFER[1]) =
                            true;
                    }
                } else {
                    *field::<bool>(reovim_base::live_state::current_buffer_ptr(), BUFFER[1]) =
                        false;
                    free_wiped_out();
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
            let saved_changed =
                *field::<i32>(reovim_base::live_state::current_buffer_ptr(), BUFFER[0]) != 0;
            let old_buffer = reovim_base::live_state::current_buffer_ptr();
            let (name, file_text) = (text_of(name, buffer), text_of(file, buffer));
            let original_src = if file_text.is_some() {
                file_text
            } else if flags & AFILE_NULL != 0 {
                None
            } else if name.is_some_and(|n| !n.to_bytes().first().is_none_or(|&c| end(c))) {
                name
            } else {
                buffer.and_then(|b| b.read_cstr(buf::FULL_NAME))
            };
            let mut short_src = None;
            let mut full = None;
            reovim_base::editor_globals::set_autocmd_fname_full(0);
            reovim_base::editor_globals::set_autocmd_bufnr(i32::from(target));
            let match_src = if name.is_none_or(CStr::is_empty) {
                buffer
                    .and_then(|b| {
                        if flags & SYNTAX != 0 {
                            b.read_cstr(buf::SYNTAX_OPTION)
                        } else if flags & FILETYPE != 0 {
                            b.read_cstr(buf::FILETYPE)
                        } else {
                            short_src = b.read_cstr(buf::SFNAME);
                            b.read_cstr(buf::FULL_NAME)
                        }
                    })
                    .or(Some(c""))
            } else {
                let text = name.unwrap_or_default();
                short_src = name;
                if flags & NO_EXPAND != 0 {
                    reovim_base::editor_globals::set_autocmd_fname_full(1);
                    name
                } else {
                    full = Some(crate::paths::native::full_name_text(text, false));
                    FIRE_COPIES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                    full.as_deref()
                }
            };
            // One shared allocation holds the names of this fire; `<afile>` and
            // `<amatch>` share it, and expanding `<afile>` replaces only the global.
            // `<afile>` is the original name cut to MAX_PATH bytes, like `xstrnsave()`.
            let original_bytes = original_src.map(CStr::to_bytes);
            let cut_bytes = original_bytes
                .filter(|n| n.len() > MAX_PATH)
                .map(|n| &n[..MAX_PATH]);
            let [original_name, cut_name, short_name, match_name] = SharedCStr::pack(
                [
                    original_bytes,
                    cut_bytes,
                    short_src.map(CStr::to_bytes),
                    match_src.map(CStr::to_bytes),
                ],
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
            let fname = name_ptr(&match_name);
            reovim_base::editor_globals::AUTOCMD_FNAME
                .replace(cut_name.or_else(|| original_name.clone()));
            reovim_base::editor_globals::AUTOCMD_MATCH.replace(match_name.clone());
            FIRES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            reovim_base::editor_globals::adjust_redrawing_disabled(1);
            super::retired::estack_push(STACK_TYPE, ptr::null_mut(), 0);
            let stack_length = (*crate::autocmd::registration::STACK).len;
            let saved_script = reovim_base::editor_globals::CURRENT_SCRIPT.get();
            let mut wait = 0u64;
            if reovim_base::editor_globals::do_profiling() == 1 {
                super::retired::prof_child_enter(&mut wait);
            }
            let mut call = MaybeUninit::<SavedCall>::uninit();
            super::retired::save_funccal(call.as_mut_ptr().cast());
            let mut redo = None;
            if reovim_base::editor_globals::autocmd_busy() == 0 {
                super::retired::save_search_patterns();
                if !super::retired::ins_compl_active() {
                    redo = Some(reovim_base::key_input::save_redo());
                }
                *field::<bool>(reovim_base::live_state::current_buffer_ptr(), BUFFER[1]) =
                    *field::<bool>(reovim_base::live_state::current_buffer_ptr(), BUFFER[2]);
            }
            reovim_base::editor_globals::set_autocmd_busy(1);
            super::retired::set_shell_busy(flags & SHELL != 0);
            super::retired::inc_nesting();
            // FileType counts for did_filetype() / :setf only if 'filetype' is set (Neovim #41711).
            if flags & FILETYPE != 0
                && **field::<*mut u8>(reovim_base::live_state::current_buffer_ptr(), BUFFER[8]) != 0
            {
                *field::<bool>(reovim_base::live_state::current_buffer_ptr(), BUFFER[1]) = true;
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
                apc.data = data.map_or(ptr::null_mut(), |data| ptr::from_ref(data).cast_mut());
                let saved_bang = super::retired::reovim_autocmd_get_bang();
                let saved_cmdarg = if let Some(command) = command {
                    let s = super::retired::set_cmdarg(command);
                    super::retired::reovim_autocmd_set_bang(i64::from(command.forceit));
                    Some(s)
                } else {
                    None
                };
                result = true;
                if super::retired::nesting() == 1 {
                    super::retired::check_lnums(true);
                } else {
                    super::retired::check_lnums_nested(true);
                }
                let errors = reovim_base::editor_globals::did_emsg();
                let pressed = super::retired::get_pressedreturn();
                let source = execution::HandlerSource::new(ptr::NonNull::from(&mut apc));
                super::retired::run_lines(None, Some(&source), CMD_FLAGS);
                reovim_base::editor_globals::adjust_did_emsg(errors);
                super::retired::set_pressedreturn(pressed);
                if super::retired::nesting() == 1 {
                    super::retired::reset_lnums();
                }
                if let Some(saved_cmdarg) = saved_cmdarg {
                    super::retired::restore_cmdarg(saved_cmdarg);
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
            reovim_base::editor_globals::CURRENT_SCRIPT.set(saved_script);
            super::retired::restore_funccal();
            if reovim_base::editor_globals::do_profiling() == 1 {
                super::retired::prof_child_exit(&mut wait);
            }
            reovim_base::editor_globals::set_key_typed(key);
            drop(full);
            super::retired::dec_nesting();
            if reovim_base::editor_globals::autocmd_busy() == 0 {
                super::retired::restore_search_patterns();
                if let Some(redo) = redo {
                    reovim_base::key_input::restore_redo(redo);
                }
                *field::<bool>(reovim_base::live_state::current_buffer_ptr(), BUFFER[1]) = false;
                free_wiped_out();
            }
            if reovim_base::live_state::current_buffer_ptr() == old_buffer
                && flags & RESTORE_CHANGED != 0
            {
                if (*field::<i32>(reovim_base::live_state::current_buffer_ptr(), BUFFER[0]) != 0)
                    != saved_changed
                {
                    reovim_base::editor_globals::set_need_maketitle(1);
                }
                *field::<i32>(reovim_base::live_state::current_buffer_ptr(), BUFFER[0]) =
                    i32::from(saved_changed);
            }
            registry::cleanup();
        }
        // An autocommand can have wiped the buffer out itself, so its memory may be gone.
        if flags & WIPE != 0 && target != BufferNumber::NONE {
            registration::reovim_autocmd_remove_buffer(target);
        }
        if result && flags & FILETYPE != 0 {
            *field::<bool>(reovim_base::live_state::current_buffer_ptr(), BUFFER[3]) = true;
        }
        result
    }
}
// Compile-time values that replaced `EngineHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `{offsetof(win_T, w_buffer), offsetof(win_T, w_p_eiw)}`
pub(crate) const WINDOW: [usize; 2] = [reovim_base::typed_refs::win::BUFFER.offset(), 840];
/// Frees the buffers and windows that went away while autocommands could still read them.
fn free_wiped_out() {
    reovim_base::buffer_store::free_wiped_out();
    reovim_base::window_store::free_closed();
}
/// `MAXPATHL`
pub(crate) const MAX_PATH: usize = 4096;
/// `ETYPE_AUCMD`
pub(crate) const STACK_TYPE: i32 = 3;
/// `DOCMD_NOWAIT | DOCMD_VERBOSE | DOCMD_REPEAT`
pub(crate) const CMD_FLAGS: i32 = 7;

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
