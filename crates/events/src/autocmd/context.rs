//! Temporary window and deferred-event controllers preserve handle and borrowed-buffer lifetimes.
use super::{dispatch, engine, execution, field};
use crate::{
    event::multiqueue::{self, Event},
    hashtab,
    maps::{self, Map},
    script::api_object::{ApiError, ApiObject},
    value::{
        self, Dict, Payload, Value,
        abi_types::{AutoCommandSave, BufferReference},
    },
};
use core::{
    ffi::{CStr, c_void},
    mem::{MaybeUninit, size_of},
    ptr,
};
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
/// Address token: the only former field, `set_reference`, is the direct `set_bufref` call
/// now; the type stays because entry points still pass `&reovim_autocmd_context_host`.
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
    use reovim_base::typed_refs::{LiveWindow, WindowIter};
    // SAFETY: Walks the main-thread `firstwin` window list.
    unsafe {
        for win_ref in WindowIter::from_raw(*engine::FIRST_WINDOW) {
            if let Some(win) = LiveWindow::from_raw(win_ref.as_ptr())
                && win.buffer().is_some_and(|b| b.as_ptr() == buf)
            {
                return win.as_ptr();
            }
        }
        ptr::null_mut()
    }
}
/// Whether entering `buf` with `aucmd_prepbuf` would allocate a new autocmd window (which takes
/// a window handle). Option reads that skip the context switch take the switching path in that
/// case, so the window is created exactly when it would have been and handles handed out later
/// stay the same.
pub(crate) fn autocmd_window_needed(buf: *mut c_void) -> bool {
    // SAFETY: Main thread; reads `curbuf` and `aucmd_win_vec`.
    if buf == unsafe { *super::CURRENT_BUFFER.cast_mut() } || !window_showing(buf).is_null() {
        return false;
    }
    windows_slots()
        .iter()
        .find(|slot| !slot.used)
        .is_none_or(|slot| slot.window.is_null())
}
/// `globaldir` values taken while an autocommand window runs, keyed by the
/// id kept in [`AutoCommandSave::global_dir`].
static STASHED_GLOBAL_DIRS: std::sync::Mutex<Vec<(u64, Option<std::ffi::CString>)>> =
    std::sync::Mutex::new(Vec::new());
static NEXT_GLOBAL_DIR_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Take `globaldir` for the autocommand window; returns the id restoring it.
fn stash_global_dir() -> u64 {
    let id = NEXT_GLOBAL_DIR_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = reovim_base::editor_globals::GLOBALDIR.take();
    STASHED_GLOBAL_DIRS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push((id, dir));
    id
}

/// Put back the `globaldir` stashed under `id`, replacing the current one.
fn unstash_global_dir(id: u64) {
    let mut stash = STASHED_GLOBAL_DIRS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(at) = stash.iter().rposition(|&(key, _)| key == id) {
        let (_, dir) = stash.swap_remove(at);
        drop(stash);
        reovim_base::editor_globals::GLOBALDIR.replace(dir);
    }
}

fn prepare(save: &mut AutoCommandSave, buf: *mut c_void) {
    // SAFETY: Main thread; `buf` is a live `buf_T` and `save` is a valid `AutoCommandSave`.
    unsafe {
        let current = crate::autocmd::registration::WINDOW.cast_mut();
        let current_buffer = super::CURRENT_BUFFER.cast_mut();
        let same = buf == *current_buffer;
        let mut append = true;
        let mut win = if same { *current } else { ptr::null_mut() };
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
        save.window_handle = *field::<i32>(*current, WINDOW[0]);
        save.previous_window = if (*PREVIOUS).is_null() {
            0
        } else {
            *field::<i32>(*PREVIOUS, WINDOW[0])
        };
        if super::retired::bt_prompt(*current_buffer) {
            save.prompt = *field::<i32>(*current_buffer, BUFFER[0]);
        }
        if !win.is_null() {
            save.window_index = -1;
            *current = win;
        } else {
            save.window_index = index as i32;
            *field::<*mut c_void>(temporary, crate::autocmd::engine::WINDOW[0]) = buf;
            *field::<*mut c_void>(temporary, WINDOW[1]) = buf.cast::<u8>().add(BUFFER[1]).cast();
            *field::<i32>(buf, engine::BUFFER[4]) += 1;
            super::retired::win_init_empty(temporary);
            let directory = field::<*mut u8>(temporary, WINDOW[2]);
            reovim_base::array_host::free((*directory).cast());
            *directory = ptr::null_mut();
            save.tab_dir = *field::<*mut u8>(*crate::autocmd::registration::TAB, TAB_DIR);
            *field::<*mut u8>(*crate::autocmd::registration::TAB, TAB_DIR) = ptr::null_mut();
            save.global_dir = stash_global_dir();
            dispatch::reovim_autocmd_block();
            if append {
                super::retired::win_append(*LAST_WINDOW, temporary, ptr::null_mut());
                let key = *field::<i32>(temporary, WINDOW[0]);
                let initial = ptr::null_mut::<c_void>();
                *maps::reovim_map_put_ref(
                    HANDLES,
                    ptr::addr_of!(key).cast(),
                    4,
                    0,
                    size_of::<*mut c_void>(),
                    ptr::addr_of!(initial).cast(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
                .cast::<*mut c_void>() = temporary;
                super::retired::reovim_autocmd_configure_window(temporary);
            }
            let acd = *AUTO_DIR;
            *AUTO_DIR = 0;
            reovim_base::editor_globals::adjust_redrawing_disabled(1);
            super::retired::win_enter(temporary, false);
            reovim_base::editor_globals::adjust_redrawing_disabled(-1);
            *AUTO_DIR = acd;
            dispatch::reovim_autocmd_unblock();
            *current = temporary;
        }
        *current_buffer = buf;
        save.new_window = *field::<i32>(*current, WINDOW[0]);
        crate::upcalls_l2_storage::reovim_upcall_l2s_set_bufref(
            (&raw mut save.buffer).cast(),
            *current_buffer,
        );
        save.visual = reovim_base::editor_globals::visual_active();
        if !same {
            reovim_base::editor_globals::set_visual_active(false);
        }
    }
}
fn restore(save: &mut AutoCommandSave) {
    // SAFETY: Main thread; `save` was initialized by a matching `prepare` call.
    unsafe {
        let current = crate::autocmd::registration::WINDOW.cast_mut();
        let buffer = super::CURRENT_BUFFER.cast_mut();
        if save.window_index >= 0 {
            let temporary = (*(*WINDOWS).items.add(save.window_index as usize)).window;
            dispatch::reovim_autocmd_block();
            if *current != temporary {
                let mut tab = *crate::autocmd::registration::FIRST_TAB;
                'found: while !tab.is_null() {
                    let mut win = if tab == *crate::autocmd::registration::TAB {
                        *crate::autocmd::engine::FIRST_WINDOW
                    } else {
                        *field::<*mut c_void>(tab, crate::autocmd::engine::TAB_FIRST)
                    };
                    while !win.is_null() {
                        if win == temporary {
                            if tab != *crate::autocmd::registration::TAB {
                                super::retired::goto_tabpage_tp(tab, true, true);
                            }
                            super::retired::win_goto(temporary);
                            break 'found;
                        }
                        win = *field::<*mut c_void>(win, crate::autocmd::engine::WINDOW[2]);
                    }
                    tab = *field::<*mut c_void>(tab, crate::autocmd::registration::NEXT_TAB);
                }
            }
            *field::<i32>(*buffer, engine::BUFFER[4]) -= 1;
            super::retired::win_remove(*current, ptr::null_mut());
            let mut key = *field::<i32>(*current, WINDOW[0]);
            let mut old = ptr::null_mut::<c_void>();
            maps::reovim_map_del(
                HANDLES,
                ptr::addr_of_mut!(key).cast(),
                4,
                0,
                size_of::<*mut c_void>(),
                ptr::addr_of_mut!(old).cast(),
                ptr::null_mut(),
            );
            let grid = (*current).cast::<u8>().add(WINDOW[3]).cast::<c_void>();
            if !(*field::<*mut c_void>(grid, WINDOW[4])).is_null() {
                super::retired::ui_comp_remove_grid(grid.cast());
                super::retired::ui_call_win_hide(*field::<i32>(
                    (*current).cast::<u8>().add(WINDOW[3]).cast(),
                    WINDOW[5],
                ) as i64);
                super::retired::grid_free((*current).cast::<u8>().add(WINDOW[3]).cast());
            }
            (*(*WINDOWS).items.add(save.window_index as usize)).used = false;
            if super::retired::valid_tabpage_win(*crate::autocmd::registration::TAB) == 0 {
                super::retired::close_tabpage(*crate::autocmd::registration::TAB);
            }
            dispatch::reovim_autocmd_unblock();
            let saved = super::retired::win_find_by_handle(save.window_handle);
            *current = if saved.is_null() {
                *crate::autocmd::engine::FIRST_WINDOW
            } else {
                saved
            };
            *buffer = *field::<*mut c_void>(*current, crate::autocmd::engine::WINDOW[0]);
            super::retired::entering_window(*current);
            if super::retired::bt_prompt(*buffer) {
                *field::<i32>(*buffer, BUFFER[0]) = save.prompt;
            }
            *PREVIOUS = super::retired::win_find_by_handle(save.previous_window);
            let dict = *field::<*mut Dict>(temporary, WINDOW[6]);
            super::retired::vars_clear(ptr::addr_of_mut!((*dict).table));
            let dict = *field::<*mut Dict>(temporary, WINDOW[6]);
            hashtab::reovim_hash_init(ptr::addr_of_mut!((*dict).table));
            if !(*field::<*mut u8>(temporary, WINDOW[2])).is_null() {
                super::retired::win_fix_current_dir();
            }
            let dir = field::<*mut u8>(*crate::autocmd::registration::TAB, TAB_DIR);
            reovim_base::array_host::free((*dir).cast());
            *dir = save.tab_dir;
            unstash_global_dir(save.global_dir);
            reovim_base::editor_globals::set_visual_active(save.visual);
            super::retired::check_cursor(*current);
            let lines = *field::<i32>(*buffer, BUFFER[3]);
            if *field::<i32>(*current, WINDOW[7]) > lines {
                *field::<i32>(*current, WINDOW[7]) = lines;
                *field::<i32>(*current, WINDOW[8]) = 0;
            }
        } else {
            let saved = super::retired::win_find_by_handle(save.window_handle);
            if !saved.is_null() {
                if *field::<i32>(*current, WINDOW[0]) == save.new_window
                    && *buffer != save.buffer.buffer
                    && super::retired::bufref_valid((&raw mut save.buffer).cast())
                    && !(*field::<*mut c_void>(save.buffer.buffer, BUFFER[2])).is_null()
                {
                    let syntax = field::<*mut c_void>(*current, WINDOW[1]);
                    if *syntax == (*buffer).cast::<u8>().add(BUFFER[1]).cast() {
                        *syntax = save.buffer.buffer.cast::<u8>().add(BUFFER[1]).cast();
                    }
                    *field::<i32>(*buffer, engine::BUFFER[4]) -= 1;
                    *buffer = save.buffer.buffer;
                    *field::<*mut c_void>(*current, crate::autocmd::engine::WINDOW[0]) = *buffer;
                    *field::<i32>(*buffer, engine::BUFFER[4]) += 1;
                }
                *current = saved;
                *buffer = *field::<*mut c_void>(*current, crate::autocmd::engine::WINDOW[0]);
                *PREVIOUS = super::retired::win_find_by_handle(save.previous_window);
                reovim_base::editor_globals::set_visual_active(save.visual);
                super::retired::check_cursor(*current);
            }
        }
        reovim_base::editor_globals::set_visual_active(save.visual);
        super::retired::check_cursor(*current);
        if reovim_base::editor_globals::visual_active() {
            let mut visual = reovim_base::editor_globals::VISUAL.get();
            super::retired::check_pos(*buffer, &mut visual);
            reovim_base::editor_globals::VISUAL.set(visual);
        }
    }
}
fn all(eap: *mut c_void) {
    use reovim_base::typed_refs::LiveBuffer;
    // SAFETY: Main thread; `eap` is a valid `exarg_T` for `:doautoall`.
    unsafe {
        let mut arg = *field::<*mut u8>(eap, ARGUMENT);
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
        let mut cur_buf = LiveBuffer::from_raw(*BUFFERS);
        let mut save = MaybeUninit::<AutoCommandSave>::zeroed().assume_init();
        let mut reference = MaybeUninit::<BufferReference>::uninit();
        while let Some(live_buf) = cur_buf {
            let buf = live_buf.as_ptr();
            if live_buf.is_loaded() && buf != *super::CURRENT_BUFFER {
                prepare(&mut save, buf);
                crate::upcalls_l2_storage::reovim_upcall_l2s_set_bufref(
                    reference.as_mut_ptr().cast(),
                    buf,
                );
                result = dispatch::reovim_autocmd_do(arg, false, &mut did);
                if modelines && did {
                    super::retired::do_modelines(
                        if is_window(*crate::autocmd::registration::WINDOW) {
                            MODELINE_NO_WINDOW
                        } else {
                            0
                        },
                    );
                }
                restore(&mut save);
                if result == 0 || !super::retired::bufref_valid(reference.as_mut_ptr().cast()) {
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
                super::retired::copy_object(*data, ptr::null_mut())
            });
            (*ev).data = copied;
        }
        let mut argv = [ptr::null_mut(); 10];
        argv[0] = ev.cast();
        multiqueue::reovim_multiqueue_put_event(
            *crate::autocmd::commands::DEFERRED,
            Event {
                handler: Some(super::retired::deferred_event),
                argv,
            },
        );
    }
}
fn deferred(argv: *mut *mut c_void) {
    // SAFETY: Queued by `defer` with `argv[0]` owning a `Deferred` allocation.
    unsafe {
        let ev = (*argv).cast::<Deferred>();
        let mut error = ApiError {
            kind: 0,
            message: ptr::null_mut(),
        };
        let buf = super::retired::find_buffer_by_handle((*ev).buffer as i32, &mut error);
        if !buf.is_null() {
            let mut saved_event = crate::empty_saved_event();
            let event: *mut crate::value::Dict =
                super::retired::get_v_event(ptr::addr_of_mut!(saved_event).cast()).cast();
            let data = (*ev).data;
            if !data.is_null() && (*data).kind == 6 && (*data).data.dict.size > 0 {
                let items =
                    core::slice::from_raw_parts((*data).data.dict.items, (*data).data.dict.size);
                for &item in items {
                    let mut tv = Value {
                        kind: 0,
                        lock: 0,
                        data: Payload { number: 0 },
                    };
                    super::retired::object_to_vim(item.value, &mut tv, &mut error);
                    if error.kind != 0 {
                        super::retired::api_clear_error(&mut error);
                        continue;
                    }
                    value::reovim_tv_dict_add_tv(event, item.key.data, item.key.size, &tv);
                    super::retired::tv_clear(&mut tv);
                }
            }
            value::reovim_tv_dict_set_keys_readonly(event);
            let mut save = MaybeUninit::<AutoCommandSave>::zeroed().assume_init();
            prepare(&mut save, buf);
            engine::apply(
                (*ev).event,
                (*ev).filename,
                (*ev).io,
                false,
                (*ev).group,
                buf,
                (*ev).command,
                (*ev).data,
            );
            restore(&mut save);
            super::retired::restore_v_event(event.cast(), ptr::addr_of_mut!(saved_event).cast());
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
macro_rules! export{($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Host/editor pointers and saved frames follow Native window/buffer/deferred lifetimes.
 #[allow(clippy::too_many_arguments)]pub unsafe fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
};}
pub fn reovim_autocmd_is_window(win: *mut c_void) -> bool {
    is_window(win)
}
export!(reovim_autocmd_prepare,(save:*mut AutoCommandSave,buf:*mut c_void)->(),h,{prepare(&mut *save,buf)});
export!(reovim_autocmd_restore,(save:*mut AutoCommandSave)->(),h,{restore(&mut *save)});
pub fn reovim_autocmd_all_buffers(eap: *mut c_void) {
    all(eap);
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
pub fn reovim_autocmd_deferred(argv: *mut *mut c_void) {
    deferred(argv);
}
crate::foundations::layout!(
    reovim_autocmd_saved_context_layout,
    AutoCommandSave {
        window_index,
        window_handle,
        new_window,
        previous_window,
        buffer,
        tab_dir,
        global_dir,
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
    },
    BufferReference {
        buffer,
        number,
        free_count
    }
);

pub fn aucmd_prepbuf(save: &mut AutoCommandSave, buf: *mut c_void) {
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
/// `&prevwin`
pub(crate) const PREVIOUS: *mut *mut c_void = crate::startup::globals_retired::prevwin.get().cast();
/// `&p_acd`
pub(crate) const AUTO_DIR: *mut i32 = crate::startup::globals_retired::p_acd.get().cast();
/// `&firstbuf`
pub(crate) const BUFFERS: *const *mut c_void = crate::startup::globals_retired::firstbuf
    .get()
    .cast_const()
    .cast();
/// `&lastwin`
pub(crate) const LAST_WINDOW: *const *mut c_void = crate::startup::globals_retired::lastwin
    .get()
    .cast_const()
    .cast();
/// `&window_handles`
pub(crate) const HANDLES: *mut Map = crate::startup::globals_retired::window_handles.get().cast();
/// `{offsetof(buf_T, b_prompt_insert), offsetof(buf_T, b_s), offsetof(buf_T, b_ml.ml_mfp), offsetof(buf_T, b_ml.ml_line_count), offsetof(buf_T, handle)}`
pub(crate) const BUFFER: [usize; 5] = [
    reovim_base::typed_refs::buf::PROMPT_INSERT.offset(),
    11264,
    reovim_base::typed_refs::buf::MEMFILE.offset(),
    reovim_base::typed_refs::buf::LINES.offset(),
    reovim_base::typed_refs::buf::NUMBER.offset(),
];
/// `{offsetof(win_T, handle), offsetof(win_T, w_s), offsetof(win_T, w_localdir), offsetof(win_T, w_grid_alloc), offsetof(ScreenGrid, chars), offsetof(ScreenGrid, handle), offsetof(win_T, w_vars), offsetof(win_T, w_topline), offsetof(win_T, w_topfill)}`
pub(crate) const WINDOW: [usize; 9] = [
    reovim_base::typed_refs::win::HANDLE.offset(),
    16,
    reovim_base::typed_refs::win::LOCALDIR.offset(),
    10320,
    reovim_base::typed_refs::screen_grid::CHARS.offset(),
    reovim_base::typed_refs::screen_grid::HANDLE.offset(),
    reovim_base::typed_refs::win::VARS.offset(),
    reovim_base::typed_refs::win::TOPLINE.offset(),
    reovim_base::typed_refs::win::TOPFILL.offset(),
];
/// `offsetof(tabpage_T, tp_localdir)`
pub(crate) const TAB_DIR: usize = reovim_base::typed_refs::tab::LOCALDIR.offset();
/// `offsetof(exarg_T, arg)`
pub(crate) const ARGUMENT: usize = reovim_base::typed_refs::exarg::ARGUMENT.offset();
/// `OPT_NOWIN`
pub(crate) const MODELINE_NO_WINDOW: i32 = 16;
