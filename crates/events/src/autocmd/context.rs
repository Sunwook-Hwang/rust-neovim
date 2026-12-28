//! Temporary window and deferred-event controllers preserve handle and borrowed-buffer lifetimes.
use super::{dispatch, engine, execution, field, groups};
use crate::{
    script::api_object::{ApiError, ApiObject},
    value::{
        TypedPayload, Value,
        abi_types::{AutoCommandSave, Exarg},
        event::EventScope,
    },
};
use core::{
    ffi::{CStr, c_void},
    mem::size_of,
    ptr,
};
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
#[repr(C)]
pub struct Deferred {
    pub event: i32,
    pub filename: *mut u8,
    pub io: *mut u8,
    pub buffer: i64,
    pub group: i32,
    pub command: *mut c_void,
    pub data: *mut ApiObject,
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
#[allow(clippy::too_many_arguments)]
fn defer(
    event: i32,
    fname: *mut u8,
    io: *mut u8,
    group: i32,
    buf: *mut c_void,
    eap: *mut c_void,
    data: *mut ApiObject,
) {
    // SAFETY: Main thread; `buf` is a live `buf_T` and optional string/data pointers follow C ABI.
    unsafe {
        let ev = reovim_base::array_host::alloc(size_of::<Deferred>()).cast::<Deferred>();
        let fname_cstr = (!fname.is_null()).then(|| CStr::from_ptr(fname.cast()));
        let (filename, filename_size) = execution::duplicate_with_size(fname_cstr);
        let io_copy = if !fname.is_null() && fname == io {
            // The first owned copy already contains the same terminated bytes.
            let size = filename_size;
            let copied = reovim_base::array_host::alloc(size).cast::<u8>();
            ptr::copy_nonoverlapping(filename, copied, size);
            copied
        } else {
            let io_cstr = (!io.is_null()).then(|| CStr::from_ptr(io.cast()));
            execution::duplicate(io_cstr)
        };
        ev.write(Deferred {
            event,
            filename,
            io: io_copy,
            buffer: *field::<i32>(buf, BUFFER[4]) as i64,
            group,
            command: eap,
            data: ptr::null_mut(),
        });
        if !data.is_null() {
            let copied = reovim_base::array_host::alloc(size_of::<ApiObject>()).cast::<ApiObject>();
            copied.write(if matches!((*data).kind, 0..=3) {
                *data
            } else {
                crate::script::api_own::copy_value(&*data, None)
            });
            (*ev).data = copied;
        }
        if let Some(events) = crate::autocmd::commands::deferred_events() {
            events.put(move || deferred(ev));
        }
    }
}
/// # Safety
/// `ev` was made by `defer` and did not run yet.
unsafe fn deferred(ev: *mut Deferred) {
    // SAFETY: As above.
    unsafe {
        let mut error = ApiError {
            kind: 0,
            message: ptr::null_mut(),
        };
        let buf = super::retired::find_buffer_by_handle((*ev).buffer as i32, &mut error);
        if !buf.is_null() {
            let mut event = EventScope::enter();
            let data = (*ev).data;
            if !data.is_null() && (*data).kind == 6 && (*data).data.dict.size > 0 {
                let items =
                    core::slice::from_raw_parts((*data).data.dict.items, (*data).data.dict.size);
                for &item in items {
                    let mut tv = Value::new(TypedPayload::Unknown);
                    super::retired::object_to_vim(item.value, &mut tv);
                    let key = match item.key.data.is_null() {
                        true => &[],
                        false => core::slice::from_raw_parts(item.key.data.cast(), item.key.size),
                    };
                    event.insert(key, tv);
                }
            }
            event.set_keys_readonly();
            let mut save = AutoCommandSave::default();
            let buffer = LiveBuffer::from_raw(buf).expect("a live buffer");
            let target = BufferNumber::of(buffer);
            prepare(&mut save, buffer);
            let request = AutoEvent::new((*ev).event, target)
                .named(groups::opt_cstr((*ev).filename))
                .file(groups::opt_cstr((*ev).io));
            engine::apply(
                request,
                (*ev).group,
                (*ev).command.cast::<Exarg>().as_ref(),
                (*ev).data.as_ref(),
            );
            restore(&mut save);
        }
        reovim_base::array_host::free((*ev).filename.cast());
        reovim_base::array_host::free((*ev).io.cast());
        if !(*ev).data.is_null() {
            drop(crate::script::api_own::OwnedObject::from_raw(*(*ev).data));
            reovim_base::array_host::free((*ev).data.cast());
        }
        reovim_base::array_host::free(ev.cast());
    }
}
pub fn reovim_autocmd_is_window(win: *mut c_void) -> bool {
    LiveWindow::from_raw(win).is_some_and(reovim_base::aucmd_windows::is_used)
}
pub fn reovim_autocmd_all_buffers(command: &crate::value::abi_types::Exarg) {
    all(command);
}
pub fn reovim_autocmd_defer(
    event: i32,
    fname: *mut u8,
    io: *mut u8,
    group: i32,
    buf: *mut c_void,
    eap: *mut c_void,
    data: *mut ApiObject,
) {
    defer(event, fname, io, group, buf, eap, data);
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
crate::foundations::layout!(
    reovim_autocmd_context_windows_layout,
    Deferred {
        event,
        filename,
        io,
        buffer,
        group,
        command,
        data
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

// Compile-time values that replaced `ContextHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `{offsetof(buf_T, b_prompt_insert), offsetof(buf_T, b_s), offsetof(buf_T, b_ml.ml_mfp), offsetof(buf_T, b_ml.ml_line_count), offsetof(buf_T, handle)}`
pub(crate) const BUFFER: [usize; 5] = [
    reovim_base::typed_refs::buf::PROMPT_INSERT.offset(),
    11264,
    reovim_base::typed_refs::buf::MEMFILE.offset(),
    reovim_base::typed_refs::buf::LINES.offset(),
    reovim_base::typed_refs::buf::NUMBER.offset(),
];
/// `offsetof(tabpage_T, tp_localdir)`
/// `OPT_NOWIN`
pub(crate) const MODELINE_NO_WINDOW: i32 = 16;
