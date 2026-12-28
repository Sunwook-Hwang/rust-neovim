//! Temporary window and deferred-event controllers preserve handle and borrowed-buffer lifetimes.
use super::{dispatch, engine};
use crate::{
    script::{
        api_own::OwnedObject,
        api_value::{ApiValue, dict_pairs, string_bytes},
    },
    value::{TypedPayload, Value, abi_types::AutoCommandSave, event::EventScope},
};
use core::ffi::c_void;
use reovim_base::aucmd_windows::AucmdSlot;
use reovim_base::autocmd_event::AutoEvent;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::live_state;
use reovim_base::{
    arena::TabpageId,
    editor_globals,
    typed_refs::{BufferTypeKind, LiveBuffer, LiveBufferMut, LiveWindow, buf, win},
};
use std::{cell::RefCell, ffi::CString};
/// An event that waits in the queue. It owns what it was given.
pub(crate) struct Deferred {
    pub(crate) event: i32,
    pub(crate) name: Option<CString>,
    pub(crate) file: Option<CString>,
    pub(crate) group: i32,
    pub(crate) buffer: BufferNumber,
    pub(crate) data: Option<OwnedObject>,
}
/// Directories taken while an autocommand window runs, so that its commands see neither the
/// `:cd` nor the `:tcd` directory.
struct StashedDirs {
    /// Kept in [`AutoCommandSave::directories`].
    id: u64,
    global: Option<CString>,
    tab: Option<CString>,
}

std::thread_local! {
    /// Autocommand windows nest, so the last entry is the innermost one.
    static STASHED_DIRS: RefCell<Vec<StashedDirs>> = const { RefCell::new(Vec::new()) };
}

/// Takes the global directory and the one of the current tab page; returns the id restoring them.
fn stash_directories() -> u64 {
    let global = editor_globals::GLOBALDIR.take();
    let tab = live_state::current_tab().and_then(|tab| tab.replace_local_dir(None));
    STASHED_DIRS.with_borrow_mut(|stash| {
        let id = stash.last().map_or(1, |last| last.id + 1);
        stash.push(StashedDirs { id, global, tab });
        id
    })
}

/// Puts back the directories stashed under `id`. The tab page's directory goes to the tab page
/// that is current now, as in nvim.
fn unstash_directories(id: u64) {
    let stashed = STASHED_DIRS.with_borrow_mut(|stash| {
        let at = stash.iter().rposition(|dirs| dirs.id == id)?;
        Some(stash.remove(at))
    });
    if let Some(StashedDirs { global, tab, .. }) = stashed {
        if let Some(current) = live_state::current_tab() {
            current.replace_local_dir(tab);
        }
        editor_globals::GLOBALDIR.replace(global);
    }
}

fn prepare(save: &mut AutoCommandSave, target: LiveBuffer<'_>) {
    let same = live_state::current_buffer() == Some(target);
    let shown = if same {
        live_state::current_window()
    } else {
        // The first window of the current tab page that shows the buffer.
        live_state::windows().find(|window| window.buffer() == Some(target))
    };
    let mut append = true;
    let temporary = if shown.is_some() {
        None
    } else {
        let slot = AucmdSlot::unused();
        if slot.window().is_none() {
            super::retired::win_alloc_aucmd_win(slot);
            append = false;
        }
        slot.set_used(true);
        Some(slot)
    };
    save.window_handle = live_state::current_window().map_or(0, LiveWindow::handle);
    save.previous_window = live_state::previous_window().map_or(0, LiveWindow::handle);
    if let Some(buffer) = live_state::current_buffer()
        && buffer.has_type(BufferTypeKind::Prompt)
    {
        save.prompt = buffer.read(buf::PROMPT_INSERT);
    }
    save.window_index = temporary;
    if let Some(slot) = temporary {
        enter_temporary(save, slot, target, append);
    } else {
        live_state::set_current_window(shown);
    }
    live_state::set_current_buffer(Some(target));
    save.new_window = live_state::current_window().map_or(0, LiveWindow::handle);
    save.buffer = BufferNumber::of(target);
    save.visual = reovim_base::editor_globals::visual_active();
    if !same {
        reovim_base::editor_globals::set_visual_active(false);
    }
}

/// Makes the window of `slot` the current one, showing `target`. `append`: it is not in the window
/// list of the tab page.
fn enter_temporary(
    save: &mut AutoCommandSave,
    slot: AucmdSlot,
    target: LiveBuffer<'_>,
    append: bool,
) {
    if let Some(mut window) = slot.window().map(LiveWindow::to_mut) {
        window.set_buffer(Some(target.raw()));
        window.share_syntax();
        count_windows(Some(target.to_mut()), 1);
    }
    super::retired::win_init_empty(slot.window().map(LiveWindow::to_mut));
    if let Some(mut window) = slot.window().map(LiveWindow::to_mut) {
        window.set_text(win::LOCALDIR, None);
    }
    save.directories = stash_directories();
    dispatch::reovim_autocmd_block();
    if append && let Some(window) = slot.window() {
        if let Some(id) = window.id() {
            super::retired::win_append(live_state::last_window_id(), id, None);
        }
        reovim_base::window_store::list_handle(window.handle(), window.raw());
        crate::value::window::win_place_float_again(&mut window.to_mut());
    }
    let acd = reovim_base::option_values::AUTOCHDIR.get();
    reovim_base::option_values::AUTOCHDIR.set(false);
    reovim_base::editor_globals::adjust_redrawing_disabled(1);
    crate::value::window::control::enter_unsynced(slot.window());
    reovim_base::editor_globals::adjust_redrawing_disabled(-1);
    reovim_base::option_values::AUTOCHDIR.set(acd);
    dispatch::reovim_autocmd_unblock();
    live_state::set_current_window(slot.window());
}

/// Counts `by` more windows that show the buffer (`b_nwindows`).
fn count_windows(buffer: Option<LiveBufferMut<'_>>, by: i32) {
    if let Some(mut buffer) = buffer {
        buffer.update(buf::WINDOWS, |windows| *windows += by);
    }
}

/// Makes the buffer of the current window the current one.
fn enter_shown_buffer() {
    live_state::set_current_buffer(live_state::current_window().and_then(LiveWindow::buffer));
}

/// The window with this handle, `None` when it was closed.
fn window_of_handle(handle: i32) -> Option<LiveWindow<'static>> {
    LiveWindow::from_raw(super::retired::win_find_by_handle(handle))
}

fn restore(save: &mut AutoCommandSave) {
    // An empty state takes its place, so that going back a second time does nothing.
    let save = core::mem::take(save);
    if save.window_handle == 0 || save.window_index.is_some_and(|slot| !slot.is_used()) {
        return;
    }
    if let Some(slot) = save.window_index {
        leave_temporary(&save, slot);
    } else if let Some(saved) = window_of_handle(save.window_handle) {
        let current = live_state::current_window();
        let buffer = live_state::current_buffer();
        if current.map_or(0, LiveWindow::handle) == save.new_window
            && !save.buffer.names(buffer)
            && let Some(prepared) = save.buffer.get().filter(|b| b.is_loaded())
        {
            let shares_syntax = current.zip(buffer).is_some_and(|(window, buffer)| {
                window.read_linked(win::SYNTAX) == Some(buffer.sub_ref(buf::SYNBLOCK))
            });
            count_windows(live_state::current_buffer_mut(), -1);
            live_state::set_current_buffer(Some(prepared));
            if let Some(mut window) = live_state::current_window_mut() {
                window.set_buffer(Some(prepared.raw()));
                if shares_syntax {
                    window.share_syntax();
                }
            }
            count_windows(live_state::current_buffer_mut(), 1);
        }
        live_state::set_current_window(Some(saved));
        enter_shown_buffer();
        live_state::set_previous_window(
            window_of_handle(save.previous_window).and_then(LiveWindow::id),
        );
        reovim_base::editor_globals::set_visual_active(save.visual);
        super::retired::check_cursor(crate::value::window::host::curwin());
    }
    reovim_base::editor_globals::set_visual_active(save.visual);
    super::retired::check_cursor(crate::value::window::host::curwin());
    if reovim_base::editor_globals::visual_active() {
        let mut visual = reovim_base::editor_globals::VISUAL.get();
        if let Some(buffer) = live_state::current_buffer() {
            super::retired::check_pos(buffer, &mut visual);
        }
        reovim_base::editor_globals::VISUAL.set(visual);
    }
}

/// Takes the window of `slot` out of the window list and goes back to the window before it.
fn leave_temporary(save: &AutoCommandSave, slot: AucmdSlot) {
    dispatch::reovim_autocmd_block();
    if live_state::current_window() != slot.window() {
        let id = slot.window().and_then(LiveWindow::id);
        let owner = TabpageId::all().find(|tab| tab.windows().any(|w| w.id() == id));
        if let Some(tab) = owner {
            if Some(tab) != live_state::current_tab() {
                super::retired::goto_tabpage_tp(Some(tab), true, true);
            }
            super::retired::win_goto(slot.window());
        }
        // It does not go there while the text is locked or an exception is pending. The
        // window that is taken out below is the temporary one all the same: nvim takes the
        // current one out then, a window of the user.
        live_state::set_current_window(slot.window());
        enter_shown_buffer();
    }
    count_windows(live_state::current_buffer_mut(), -1);
    if let Some(id) = live_state::current_window().and_then(LiveWindow::id) {
        super::retired::win_remove(id, None);
    }
    reovim_base::window_store::unlist_handle(
        live_state::current_window().map_or(0, LiveWindow::handle),
    );
    if let Some(grid) = live_state::current_window().map(LiveWindow::grid)
        && grid.has_cells()
    {
        super::retired::ui_comp_remove_grid(grid);
        super::retired::ui_call_win_hide(i64::from(grid.handle.get()));
        grid.free_cells();
    }
    slot.set_used(false);
    if let Some(tab) = live_state::current_tab()
        && !super::retired::valid_tabpage_win(tab)
    {
        super::retired::close_tabpage(tab);
    }
    dispatch::reovim_autocmd_unblock();
    live_state::set_current_window(
        window_of_handle(save.window_handle).or_else(live_state::first_window),
    );
    enter_shown_buffer();
    super::retired::entering_window(live_state::current_window());
    if let Some(mut buffer) = live_state::current_buffer_mut()
        && buffer.as_ref().has_type(BufferTypeKind::Prompt)
    {
        buffer.write(buf::PROMPT_INSERT, save.prompt);
    }
    live_state::set_previous_window(
        window_of_handle(save.previous_window).and_then(LiveWindow::id),
    );
    if let Some(mut variables) = slot
        .window()
        .and_then(crate::value::window::scope_vars::of_window)
    {
        variables.clear_variables(true);
    }
    if slot
        .window()
        .is_some_and(|window| window.has_text(win::LOCALDIR))
    {
        super::retired::win_fix_current_dir();
    }
    unstash_directories(save.directories);
    reovim_base::editor_globals::set_visual_active(save.visual);
    super::retired::check_cursor(crate::value::window::host::curwin());
    if let Some(mut window) = live_state::current_window_mut()
        && let Some(buffer) = live_state::current_buffer()
        && window.read(win::TOPLINE) > buffer.line_count()
    {
        window.write(win::TOPLINE, buffer.line_count());
        window.write(win::TOPFILL, 0);
    }
}
fn all(command: &crate::value::abi_types::Exarg) {
    let mut arg = command.argument();
    let modelines = match reovim_base::text::strip_nomodeline_prefix(arg.to_bytes()) {
        Some(offset) => {
            arg = &arg[offset..];
            false
        }
        None => true,
    };
    let mut result = 1;
    let mut did = false;
    let mut cur_buf = LiveBuffer::from_raw(live_state::first_buffer_ptr());
    let mut save = AutoCommandSave::default();
    while let Some(live_buf) = cur_buf {
        let buf = live_buf.as_ptr();
        if live_buf.is_loaded() && buf != live_state::current_buffer_ptr() {
            prepare(&mut save, live_buf);
            let id = BufferNumber::of(live_buf);
            result = dispatch::reovim_autocmd_do(arg, false, Some(&mut did));
            if modelines && did {
                super::retired::do_modelines(
                    if live_state::current_window().is_some_and(reovim_base::aucmd_windows::is_used)
                    {
                        MODELINE_NO_WINDOW
                    } else {
                        0
                    },
                );
            }
            restore(&mut save);
            if result == 0 || !id.is_live() {
                result = 0;
                break;
            }
        }
        cur_buf = live_buf.next();
    }
    if result != 0 {
        dispatch::reovim_autocmd_do(arg, false, Some(&mut did));
        if modelines && did {
            super::retired::do_modelines(0);
        }
    }
}
/// Runs the autocommands of an event when the queue is worked off, if its buffer is still there.
pub(crate) fn defer(event: Deferred) {
    if let Some(events) = crate::autocmd::commands::deferred_events() {
        events.put(move || run_deferred(&event));
    }
}
fn run_deferred(deferred: &Deferred) {
    let Some(buffer) = deferred.buffer.get() else {
        return;
    };
    let mut event = EventScope::enter();
    let data = deferred.data.as_ref().map(OwnedObject::get);
    if let Some(ApiValue::Dict(dict)) = data.and_then(ApiValue::decode) {
        for item in dict_pairs(dict) {
            let mut tv = Value::new(TypedPayload::Unknown);
            super::retired::object_to_vim(item.value, &mut tv);
            event.insert(string_bytes(&item.key), tv);
        }
    }
    event.set_keys_readonly();
    let mut save = AutoCommandSave::default();
    prepare(&mut save, buffer);
    let request = AutoEvent::new(deferred.event, deferred.buffer)
        .named(deferred.name.as_deref())
        .file(deferred.file.as_deref());
    engine::apply(request, deferred.group, None, data);
    restore(&mut save);
}
pub fn reovim_autocmd_is_window(win: *mut c_void) -> bool {
    LiveWindow::from_raw(win).is_some_and(reovim_base::aucmd_windows::is_used)
}
pub fn reovim_autocmd_all_buffers(command: &crate::value::abi_types::Exarg) {
    all(command);
}
crate::foundations::layout!(
    reovim_autocmd_saved_context_layout,
    AutoCommandSave {
        window_index,
        window_handle,
        new_window,
        previous_window,
        buffer,
        directories,
        visual,
        prompt
    }
);

pub fn aucmd_prepbuf(save: &mut AutoCommandSave, buf: LiveBuffer<'_>) {
    prepare(save, buf);
}

pub fn aucmd_restbuf(save: &mut AutoCommandSave) {
    restore(save);
}

pub fn is_aucmd_win(win: *mut c_void) -> bool {
    reovim_autocmd_is_window(win)
}

/// `offsetof(tabpage_T, tp_localdir)`
/// `OPT_NOWIN`
pub(crate) const MODELINE_NO_WINDOW: i32 = 16;
