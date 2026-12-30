//! The main autocommand transaction owns event gates, execution, and ordered restoration.
use super::{
    execution::{self, ActiveCommand},
    registration::{self, ActiveBuffer},
    registry,
};
use crate::script::api_object::ApiObject;
use crate::value::execution_stack;
use core::{
    cell::{Cell, RefCell},
    ffi::CStr,
};
use reovim_base::autocmd_event::{AutoEvent, AutoText};
use reovim_base::buffer_store::BufferNumber;
use reovim_base::editor_globals::SharedCStr;
use reovim_base::live_state::{current_buffer, current_buffer_mut};
use reovim_base::option_text::LentText;
use reovim_base::typed_refs::{BufferTag, LiveBuffer, LiveWindow, WritableField, buf, win};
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
    reovim_base::text::ends_excmd_byte(c as i8 as i32)
}
/// Changes a field of the current buffer.
fn set_current<F: WritableField<BufferTag>>(field: F, value: F::Value) {
    if let Some(mut buffer) = current_buffer_mut() {
        buffer.write(field, value);
    }
}

/// Whether the current buffer is changed.
fn is_changed() -> bool {
    current_buffer().is_some_and(|buffer| buffer.read(buf::CHANGED) != 0)
}

/// Whether 'filetype' of the current buffer is set.
fn has_filetype() -> bool {
    current_buffer().is_some_and(|buffer| buffer.first_byte(buf::FILETYPE) != 0)
}

/// The text itself, or the name `buffer` has now.
fn text_of<'a>(text: AutoText<'a>, buffer: Option<LiveBuffer<'_>>) -> Option<LentText<'a>> {
    match text {
        AutoText::None => None,
        AutoText::BufferName => buffer
            .and_then(|b| b.read_cstr(buf::FNAME))
            .map(LentText::Kept),
        AutoText::Text(text) => Some(LentText::Given(text)),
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
    let mut result = false;
    let key = reovim_base::editor_globals::key_typed();
    'run: {
        if event == super::COUNT
            || !registry::has_commands(event)
            || crate::autocmd::dispatch::is_blocked()
        {
            break 'run;
        }
        if reovim_base::editor_globals::autocmd_busy() != 0 && !(force || super::retired::nested())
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
        let is_ignored = |win: LiveWindow<'_>| {
            super::is_event_ignored(event, &win.read_cstr_bytes(win::P_EIW), false)
        };
        if super::retired::EVENT_NUMBERS[event as usize] <= 0 {
            if target.names(reovim_base::live_state::current_buffer()) {
                win_ignore = reovim_base::live_state::current_window().is_some_and(is_ignored);
            } else if let Some(buffer) = buffer.filter(|b| b.read(buf::WINDOWS) > 0) {
                win_ignore = buffer.windows().all(is_ignored);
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
        let has_candidate = registry::any_live_pattern(event, |pat| {
            (group == -3 || group == pat.group)
                && pat.scope.buffer().is_none_or(|number| number == target_buf)
        });
        if !has_candidate {
            // Keep every observable side effect upstream `apply_autocmds_group` performs
            // when `aucmd_next` finds no matching handler:
            super::retired::set_shell_busy(false);
            if reovim_base::editor_globals::autocmd_busy() != 0 {
                if flags & FILETYPE != 0 && has_filetype() {
                    set_current(buf::DID_FILETYPE, true);
                }
            } else {
                set_current(buf::DID_FILETYPE, false);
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
        let saved_changed = is_changed();
        let old_buffer = reovim_base::live_state::current_buffer_ptr();
        let (name, file_text) = (text_of(name, buffer), text_of(file, buffer));
        let (name, file_text) = (name.as_deref(), file_text.as_deref());
        let own_file;
        let original_src = if file_text.is_some() {
            file_text
        } else if flags & AFILE_NULL != 0 {
            None
        } else if name.is_some_and(|n| !n.to_bytes().first().is_none_or(|&c| end(c))) {
            name
        } else {
            own_file = buffer.and_then(|b| b.read_cstr(buf::FULL_NAME));
            own_file.as_deref()
        };
        let mut own_short = None;
        let own_match;
        let mut full = None;
        reovim_base::editor_globals::set_autocmd_fname_full(0);
        reovim_base::editor_globals::set_autocmd_bufnr(i32::from(target));
        let match_src = if name.is_none_or(CStr::is_empty) {
            own_match = buffer.and_then(|b| {
                if flags & SYNTAX != 0 {
                    b.read_cstr(buf::SYNTAX_OPTION)
                } else if flags & FILETYPE != 0 {
                    b.read_cstr(buf::FILETYPE)
                } else {
                    own_short = b.read_cstr(buf::SFNAME);
                    b.read_cstr(buf::FULL_NAME)
                }
            });
            own_match.as_deref().or(Some(c""))
        } else {
            let text = name.unwrap_or_default();
            if flags & NO_EXPAND != 0 {
                reovim_base::editor_globals::set_autocmd_fname_full(1);
                name
            } else {
                full = Some(crate::paths::native::full_name_text(text, false));
                FIRE_COPIES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                full.as_deref()
            }
        };
        let short_src = name
            .filter(|name| !name.is_empty())
            .or(own_short.as_deref());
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
        reovim_base::editor_globals::AUTOCMD_FNAME
            .replace(cut_name.or_else(|| original_name.clone()));
        reovim_base::editor_globals::AUTOCMD_MATCH.replace(match_name.clone());
        FIRES.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        reovim_base::editor_globals::adjust_redrawing_disabled(1);
        execution_stack::push(execution_stack::Kind::Autocmd, None, 0);
        let saved_script = reovim_base::editor_globals::CURRENT_SCRIPT.get();
        let mut wait = 0u64;
        if reovim_base::editor_globals::do_profiling() == 1 {
            wait = super::retired::prof_child_enter();
        }
        super::retired::save_funccal();
        let mut redo = None;
        if reovim_base::editor_globals::autocmd_busy() == 0 {
            super::retired::save_search_patterns();
            if !super::retired::ins_compl_active() {
                redo = Some(reovim_base::key_input::save_redo());
            }
            set_current(
                buf::DID_FILETYPE,
                current_buffer().is_some_and(|buffer| buffer.read(buf::KEEP_FILETYPE)),
            );
        }
        reovim_base::editor_globals::set_autocmd_busy(1);
        super::retired::set_shell_busy(flags & SHELL != 0);
        super::retired::inc_nesting();
        // FileType counts for did_filetype() / :setf only if 'filetype' is set (Neovim #41711).
        if flags & FILETYPE != 0 && has_filetype() {
            set_current(buf::DID_FILETYPE, true);
        }
        let filename = match_name.unwrap_or_else(|| SharedCStr::new(c""));
        let apc = ActiveCommand {
            last_pattern: RefCell::new(None),
            index: Cell::new(0),
            size: registry::event_command_count(event),
            original_file: original_name,
            tail: tail_start(&filename),
            filename,
            shortname: short_name,
            group,
            event,
            buffer: ActiveBuffer::enter(reovim_base::editor_globals::autocmd_bufnr()),
            data,
        };
        execution::next(&apc);
        if apc.last_pattern.borrow().is_some() {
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
            struct AutocmdGenGuard;
            impl Drop for AutocmdGenGuard {
                fn drop(&mut self) {
                    reovim_base::autocmd_event::bump_generation();
                }
            }
            reovim_base::autocmd_event::bump_generation();
            let _gen_guard = AutocmdGenGuard;
            super::retired::run_lines(None, Some(&apc), CMD_FLAGS);
            drop(_gen_guard);
            reovim_base::editor_globals::adjust_did_emsg(errors);
            super::retired::set_pressedreturn(pressed);
            if super::retired::nesting() == 1 {
                super::retired::reset_lnums();
            }
            if let Some(saved_cmdarg) = saved_cmdarg {
                super::retired::restore_cmdarg(saved_cmdarg);
                super::retired::reovim_autocmd_set_bang(saved_bang);
            }
        }
        reovim_base::editor_globals::adjust_redrawing_disabled(-1);
        reovim_base::editor_globals::set_autocmd_busy(saved_busy);
        super::retired::set_shell_busy(false);
        super::retired::set_nested(saved_nested);
        execution_stack::replace_name(None);
        drop(apc);
        execution_stack::pop();
        reovim_base::editor_globals::AUTOCMD_FNAME.replace(saved_fname);
        reovim_base::editor_globals::set_autocmd_fname_full(i32::from(saved_full));
        reovim_base::editor_globals::set_autocmd_bufnr(saved_number);
        reovim_base::editor_globals::AUTOCMD_MATCH.replace(saved_match);
        reovim_base::editor_globals::CURRENT_SCRIPT.set(saved_script);
        super::retired::restore_funccal();
        if reovim_base::editor_globals::do_profiling() == 1 {
            super::retired::prof_child_exit(wait);
        }
        reovim_base::editor_globals::set_key_typed(key);
        drop(full);
        super::retired::dec_nesting();
        if reovim_base::editor_globals::autocmd_busy() == 0 {
            super::retired::restore_search_patterns();
            if let Some(redo) = redo {
                reovim_base::key_input::restore_redo(redo);
            }
            set_current(buf::DID_FILETYPE, false);
            free_wiped_out();
        }
        if reovim_base::live_state::current_buffer_ptr() == old_buffer
            && flags & RESTORE_CHANGED != 0
        {
            if (is_changed()) != saved_changed {
                reovim_base::editor_globals::set_need_maketitle(1);
            }
            set_current(buf::CHANGED, i32::from(saved_changed));
        }
        registry::cleanup();
    }
    // An autocommand can have wiped the buffer out itself, so its memory may be gone.
    if flags & WIPE != 0 && target != BufferNumber::NONE {
        registration::reovim_autocmd_remove_buffer(target);
    }
    if result && flags & FILETYPE != 0 {
        set_current(buf::AU_DID_FILETYPE, true);
    }
    result
}
/// Where the last part of the path `name` begins.
fn tail_start(name: &SharedCStr) -> usize {
    let name = name.as_c_str().to_bytes();
    reovim_base::paths::tail_start_offset(name, reovim_base::paths::HOST_PATH_FLAGS, |b| {
        b.is_ascii_alphabetic()
    })
}
/// Frees the buffers and windows that went away while autocommands could still read them.
fn free_wiped_out() {
    reovim_base::buffer_store::free_wiped_out();
    reovim_base::window_store::free_closed();
}
/// `MAXPATHL`
pub(crate) const MAX_PATH: usize = 4096;
/// `ETYPE_AUCMD`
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
