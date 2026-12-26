//! Temporary window and deferred-event controllers preserve handle and borrowed-buffer lifetimes.
use super::{dispatch, engine, execution, field, groups};
use crate::{
    script::api_object::{ApiError, ApiObject},
    value::{
        Dict, TypedPayload, Value,
        abi_types::{AutoCommandSave, Exarg},
        event::EventScope,
    },
};
use core::{
    ffi::{CStr, c_void},
    mem::size_of,
    ptr,
};
use reovim_base::autocmd_event::AutoEvent;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::live_state;
use reovim_base::{
    arena::TabpageId,
    editor_globals,
    typed_refs::{BufferRef, BufferTypeKind, LiveBuffer, LiveWindow, LiveWindowMut, buf},
};
use std::{cell::RefCell, ffi::CString};
#[repr(C)]
pub struct WindowSlot {
    pub window: *mut c_void,
    pub used: bool,
}
#[repr(C)]
pub struct Windows {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut WindowSlot,
}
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
fn windows_slots() -> &'static [WindowSlot] {
    // SAFETY: `WINDOWS` points to the editor-owned `aucmd_win_vec`; when `size > 0`, `items` holds `size` valid `WindowSlot`s.
    unsafe {
        let vec = &*WINDOWS;
        if vec.size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(vec.items, vec.size)
        }
    }
}

fn is_window(win: *mut c_void) -> bool {
    windows_slots()
        .iter()
        .any(|slot| slot.used && slot.window == win)
}
/// First window in the current tab page that shows `buf`, or null (the `aucmd_prepbuf` search).
fn window_showing(buf: *mut c_void) -> *mut c_void {
    live_state::windows()
        .find(|win| win.buffer().is_some_and(|b| b.as_ptr() == buf))
        .map_or(ptr::null_mut(), |win| win.as_ptr())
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
    let buf = target.as_ptr();
    // SAFETY: Main thread; `buf` is a live `buf_T`.
    unsafe {
        let same = buf == live_state::current_buffer_ptr();
        let mut append = true;
        let mut win = if same {
            live_state::current_window_ptr()
        } else {
            ptr::null_mut()
        };
        if !same {
            win = window_showing(buf);
        }
        let mut temporary = ptr::null_mut();
        let mut index = (*WINDOWS).size;
        if win.is_null() {
            index = windows_slots()
                .iter()
                .position(|slot| !slot.used)
                .unwrap_or((*WINDOWS).size);
            if index == (*WINDOWS).size {
                if (*WINDOWS).size == (*WINDOWS).capacity {
                    let cap = if (*WINDOWS).capacity == 0 {
                        8
                    } else {
                        (*WINDOWS).capacity * 2
                    };
                    (*WINDOWS).items = reovim_base::array_host::realloc(
                        (*WINDOWS).items.cast(),
                        cap * size_of::<WindowSlot>(),
                    )
                    .cast();
                    (*WINDOWS).capacity = cap;
                }
                (*WINDOWS).items.add(index).write(WindowSlot {
                    window: ptr::null_mut(),
                    used: false,
                });
                (*WINDOWS).size += 1;
            }
            if (*(*WINDOWS).items.add(index)).window.is_null() {
                super::retired::win_alloc_aucmd_win(index as i32);
                append = false;
            }
            temporary = (*(*WINDOWS).items.add(index)).window;
            (*(*WINDOWS).items.add(index)).used = true;
        }
        save.window_handle = *field::<i32>(live_state::current_window_ptr(), WINDOW[0]);
        save.previous_window = live_state::previous_window().map_or(0, LiveWindow::handle);
        if let Some(buffer) = live_state::current_buffer()
            && buffer.has_type(BufferTypeKind::Prompt)
        {
            save.prompt = buffer.read(buf::PROMPT_INSERT);
        }
        if !win.is_null() {
            save.window_index = -1;
            live_state::set_current_window(reovim_base::typed_refs::LiveWindow::from_raw(win));
        } else {
            save.window_index = index as i32;
            if let Some(mut window) = LiveWindowMut::from_raw(temporary) {
                window.set_buffer(BufferRef::from_raw(buf));
            }
            *field::<*mut c_void>(temporary, WINDOW[1]) = buf.cast::<u8>().add(BUFFER[1]).cast();
            *field::<i32>(buf, engine::BUFFER[4]) += 1;
            super::retired::win_init_empty(reovim_base::typed_refs::LiveWindowMut::from_raw(
                temporary,
            ));
            let directory = field::<*mut u8>(temporary, WINDOW[2]);
            reovim_base::array_host::free((*directory).cast());
            *directory = ptr::null_mut();
            save.directories = stash_directories();
            dispatch::reovim_autocmd_block();
            if append {
                if let Some(id) = LiveWindow::from_raw(temporary).and_then(LiveWindow::id) {
                    super::retired::win_append(live_state::last_window_id(), id, None);
                }
                let key = *field::<i32>(temporary, WINDOW[0]);
                if let Some(window) = reovim_base::typed_refs::WindowRef::from_raw(temporary) {
                    reovim_base::window_store::list_handle(key, window);
                }
                if let Some(mut window) = LiveWindowMut::from_raw(temporary) {
                    crate::value::window::win_place_float_again(&mut window);
                }
            }
            let acd = reovim_base::option_values::AUTOCHDIR.get();
            reovim_base::option_values::AUTOCHDIR.set(false);
            reovim_base::editor_globals::adjust_redrawing_disabled(1);
            super::retired::win_enter(temporary, false);
            reovim_base::editor_globals::adjust_redrawing_disabled(-1);
            reovim_base::option_values::AUTOCHDIR.set(acd);
            dispatch::reovim_autocmd_unblock();
            live_state::set_current_window(reovim_base::typed_refs::LiveWindow::from_raw(
                temporary,
            ));
        }
        live_state::set_current_buffer(Some(target));
        save.new_window = *field::<i32>(live_state::current_window_ptr(), WINDOW[0]);
        save.buffer = BufferNumber::of(target);
        save.visual = reovim_base::editor_globals::visual_active();
        if !same {
            reovim_base::editor_globals::set_visual_active(false);
        }
    }
}
fn restore(save: &mut AutoCommandSave) {
    // An empty state takes its place, so that going back a second time does nothing.
    let save = core::mem::take(save);
    let temporary_is_used = || {
        let slot = usize::try_from(save.window_index).ok();
        slot.and_then(|slot| windows_slots().get(slot))
            .is_some_and(|slot| slot.used)
    };
    if save.window_handle == 0 || (save.window_index >= 0 && !temporary_is_used()) {
        return;
    }
    // SAFETY: Main thread; `save` names no window, or the temporary one that is in use.
    unsafe {
        if save.window_index >= 0 {
            let temporary = (*(*WINDOWS).items.add(save.window_index as usize)).window;
            dispatch::reovim_autocmd_block();
            if live_state::current_window_ptr() != temporary {
                let owner =
                    TabpageId::all().find(|tab| tab.windows().any(|w| w.as_ptr() == temporary));
                if let Some(tab) = owner {
                    if Some(tab) != live_state::current_tab() {
                        super::retired::goto_tabpage_tp(Some(tab), true, true);
                    }
                    super::retired::win_goto(reovim_base::typed_refs::LiveWindow::from_raw(
                        temporary,
                    ));
                }
                // It does not go there while the text is locked or an exception is pending. The
                // window that is taken out below is the temporary one all the same: nvim takes the
                // current one out then, a window of the user.
                live_state::set_current_window(reovim_base::typed_refs::LiveWindow::from_raw(
                    temporary,
                ));
                live_state::set_current_buffer(reovim_base::typed_refs::LiveBuffer::from_raw(
                    *field::<*mut c_void>(temporary, crate::autocmd::engine::WINDOW[0]),
                ));
            }
            *field::<i32>(live_state::current_buffer_ptr(), engine::BUFFER[4]) -= 1;
            if let Some(id) =
                LiveWindow::from_raw(live_state::current_window_ptr()).and_then(LiveWindow::id)
            {
                super::retired::win_remove(id, None);
            }
            reovim_base::window_store::unlist_handle(*field::<i32>(
                live_state::current_window_ptr(),
                WINDOW[0],
            ));
            if let Some(grid) =
                LiveWindow::from_raw(live_state::current_window_ptr()).map(LiveWindow::grid)
                && grid.has_cells()
            {
                super::retired::ui_comp_remove_grid(grid);
                super::retired::ui_call_win_hide(i64::from(grid.handle.get()));
                grid.free_cells();
            }
            (*(*WINDOWS).items.add(save.window_index as usize)).used = false;
            if let Some(tab) = live_state::current_tab()
                && !super::retired::valid_tabpage_win(tab)
            {
                super::retired::close_tabpage(tab);
            }
            dispatch::reovim_autocmd_unblock();
            let saved = super::retired::win_find_by_handle(save.window_handle);
            live_state::set_current_window(reovim_base::typed_refs::LiveWindow::from_raw(
                if saved.is_null() {
                    live_state::first_window().map_or(ptr::null_mut(), LiveWindow::as_ptr)
                } else {
                    saved
                },
            ));
            live_state::set_current_buffer(reovim_base::typed_refs::LiveBuffer::from_raw(
                *field::<*mut c_void>(
                    live_state::current_window_ptr(),
                    crate::autocmd::engine::WINDOW[0],
                ),
            ));
            super::retired::entering_window(LiveWindow::from_raw(live_state::current_window_ptr()));
            if let Some(mut buffer) = live_state::current_buffer_mut()
                && buffer.as_ref().has_type(BufferTypeKind::Prompt)
            {
                buffer.write(buf::PROMPT_INSERT, save.prompt);
            }
            live_state::set_previous_window(
                LiveWindow::from_raw(super::retired::win_find_by_handle(save.previous_window))
                    .and_then(LiveWindow::id),
            );
            let dict = *field::<*mut Dict>(temporary, WINDOW[3]);
            (*dict).clear_variables(true);
            if !(*field::<*mut u8>(temporary, WINDOW[2])).is_null() {
                super::retired::win_fix_current_dir();
            }
            unstash_directories(save.directories);
            reovim_base::editor_globals::set_visual_active(save.visual);
            super::retired::check_cursor(crate::value::window::host::curwin());
            let lines = *field::<i32>(live_state::current_buffer_ptr(), BUFFER[3]);
            if *field::<i32>(live_state::current_window_ptr(), WINDOW[4]) > lines {
                *field::<i32>(live_state::current_window_ptr(), WINDOW[4]) = lines;
                *field::<i32>(live_state::current_window_ptr(), WINDOW[5]) = 0;
            }
        } else {
            let saved = super::retired::win_find_by_handle(save.window_handle);
            if !saved.is_null() {
                if *field::<i32>(live_state::current_window_ptr(), WINDOW[0]) == save.new_window
                    && !save
                        .buffer
                        .names(LiveBuffer::from_raw(live_state::current_buffer_ptr()))
                    && let Some(prepared) = save.buffer.get().filter(|b| b.is_loaded())
                {
                    let prepared = prepared.as_ptr();
                    let syntax = field::<*mut c_void>(live_state::current_window_ptr(), WINDOW[1]);
                    if *syntax
                        == (live_state::current_buffer_ptr())
                            .cast::<u8>()
                            .add(BUFFER[1])
                            .cast()
                    {
                        *syntax = prepared.cast::<u8>().add(BUFFER[1]).cast();
                    }
                    *field::<i32>(live_state::current_buffer_ptr(), engine::BUFFER[4]) -= 1;
                    live_state::set_current_buffer(reovim_base::typed_refs::LiveBuffer::from_raw(
                        prepared,
                    ));
                    if let Some(mut window) =
                        LiveWindowMut::from_raw(live_state::current_window_ptr())
                    {
                        window.set_buffer(BufferRef::from_raw(prepared));
                    }
                    *field::<i32>(live_state::current_buffer_ptr(), engine::BUFFER[4]) += 1;
                }
                live_state::set_current_window(reovim_base::typed_refs::LiveWindow::from_raw(
                    saved,
                ));
                live_state::set_current_buffer(reovim_base::typed_refs::LiveBuffer::from_raw(
                    *field::<*mut c_void>(
                        live_state::current_window_ptr(),
                        crate::autocmd::engine::WINDOW[0],
                    ),
                ));
                live_state::set_previous_window(
                    LiveWindow::from_raw(super::retired::win_find_by_handle(save.previous_window))
                        .and_then(LiveWindow::id),
                );
                reovim_base::editor_globals::set_visual_active(save.visual);
                super::retired::check_cursor(crate::value::window::host::curwin());
            }
        }
        reovim_base::editor_globals::set_visual_active(save.visual);
        super::retired::check_cursor(crate::value::window::host::curwin());
        if reovim_base::editor_globals::visual_active() {
            let mut visual = reovim_base::editor_globals::VISUAL.get();
            super::retired::check_pos(live_state::current_buffer_ptr(), &mut visual);
            reovim_base::editor_globals::VISUAL.set(visual);
        }
    }
}
fn all(command: &crate::value::abi_types::Exarg) {
    // SAFETY: Main thread; the argument of the command ends in a NUL.
    unsafe {
        let mut arg = command.arg;
        let modelines =
            match reovim_base::text::strip_nomodeline_prefix(CStr::from_ptr(arg.cast()).to_bytes())
            {
                Some(offset) => {
                    arg = arg.add(offset);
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
                result = dispatch::reovim_autocmd_do(arg, false, &mut did);
                if modelines && did {
                    super::retired::do_modelines(if is_window(live_state::current_window_ptr()) {
                        MODELINE_NO_WINDOW
                    } else {
                        0
                    });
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
            dispatch::reovim_autocmd_do(arg, false, &mut did);
            if modelines && did {
                super::retired::do_modelines(0);
            }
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
                    super::retired::object_to_vim(item.value, &mut tv, &mut error);
                    if error.kind != 0 {
                        super::retired::api_clear_error(&mut error);
                        continue;
                    }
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
            super::retired::api_free_object(*(*ev).data);
            reovim_base::array_host::free((*ev).data.cast());
        }
        reovim_base::array_host::free(ev.cast());
    }
}
pub fn reovim_autocmd_is_window(win: *mut c_void) -> bool {
    is_window(win)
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
    Windows {
        size,
        capacity,
        items
    },
    WindowSlot { window, used },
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
/// `&aucmd_win_vec`
pub(crate) const WINDOWS: *mut Windows =
    crate::startup::globals_retired::aucmd_win_vec.get().cast();
/// `{offsetof(buf_T, b_prompt_insert), offsetof(buf_T, b_s), offsetof(buf_T, b_ml.ml_mfp), offsetof(buf_T, b_ml.ml_line_count), offsetof(buf_T, handle)}`
pub(crate) const BUFFER: [usize; 5] = [
    reovim_base::typed_refs::buf::PROMPT_INSERT.offset(),
    11264,
    reovim_base::typed_refs::buf::MEMFILE.offset(),
    reovim_base::typed_refs::buf::LINES.offset(),
    reovim_base::typed_refs::buf::NUMBER.offset(),
];
/// `{offsetof(win_T, handle), offsetof(win_T, w_s), offsetof(win_T, w_localdir), offsetof(win_T, w_vars), offsetof(win_T, w_topline), offsetof(win_T, w_topfill)}`
pub(crate) const WINDOW: [usize; 6] = [
    reovim_base::typed_refs::win::HANDLE.offset(),
    16,
    reovim_base::typed_refs::win::LOCALDIR.offset(),
    reovim_base::typed_refs::win::VARS.offset(),
    reovim_base::typed_refs::win::TOPLINE.offset(),
    reovim_base::typed_refs::win::TOPFILL.offset(),
];
/// `offsetof(tabpage_T, tp_localdir)`
/// `OPT_NOWIN`
pub(crate) const MODELINE_NO_WINDOW: i32 = 16;
