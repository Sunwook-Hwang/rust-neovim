//! Temporary window and deferred-event controllers preserve handle and borrowed-buffer lifetimes.
use super::{
    dispatch,
    engine::{self, EngineHost},
    execution, field,
};
use crate::{
    event::multiqueue::{self, Event},
    hashtab,
    maps::{self, Map},
    script::api_object::{ApiError, ApiObject},
    value::{
        self, Dict, Value,
        expression::evaluator::{AutoCommandSave, BufferReference, parser::SavedEvent},
        mbyte::Position,
    },
};
use core::{
    ffi::c_void,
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
pub type ContextHost = u8;
unsafe fn is_window(win: *mut c_void) -> bool {
    unsafe {
        let mut i = 0;
        while i < (*WINDOWS).size {
            let slot = (*WINDOWS).items.add(i);
            if (*slot).used && (*slot).window == win {
                return true;
            }
            i += 1;
        }
        false
    }
}
/// First window in the current tab page that shows `buf`, or null (the `aucmd_prepbuf` search).
unsafe fn window_showing(buf: *mut c_void) -> *mut c_void {
    unsafe {
        let mut candidate = *crate::autocmd::engine::FIRST_WINDOW;
        while !candidate.is_null() {
            if *field::<*mut c_void>(candidate, crate::autocmd::engine::WINDOW[0]) == buf {
                return candidate;
            }
            candidate = *field::<*mut c_void>(candidate, crate::autocmd::engine::WINDOW[2]);
        }
        ptr::null_mut()
    }
}
/// Whether entering `buf` with `aucmd_prepbuf` would allocate a new autocmd window (which takes
/// a window handle). Option reads that skip the context switch take the switching path in that
/// case, so the window is created exactly when it would have been and handles handed out later
/// stay the same.
pub(crate) unsafe fn autocmd_window_needed(buf: *mut c_void) -> bool {
    unsafe {
        if buf == *super::CURRENT_BUFFER.cast_mut() || !window_showing(buf).is_null() {
            return false;
        }
        let mut index = 0;
        while index < (*WINDOWS).size && (*(*WINDOWS).items.add(index)).used {
            index += 1;
        }
        index == (*WINDOWS).size || (*(*WINDOWS).items.add(index)).window.is_null()
    }
}
unsafe fn prepare(_h: &ContextHost, save: *mut AutoCommandSave, buf: *mut c_void) {
    unsafe {
        let arrays = crate::autocmd::registry::ARRAYS;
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
            index = 0;
            while index < (*WINDOWS).size && (*(*WINDOWS).items.add(index)).used {
                index += 1;
            }
            if index == (*WINDOWS).size {
                if (*WINDOWS).size == (*WINDOWS).capacity {
                    let cap = if (*WINDOWS).capacity == 0 {
                        8
                    } else {
                        (*WINDOWS).capacity * 2
                    };
                    (*WINDOWS).items = (*arrays)
                        .realloc((*WINDOWS).items.cast(), cap * size_of::<WindowSlot>())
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
        (*save).window_handle = *field::<i32>(*current, WINDOW[0]);
        (*save).previous_window = if (*PREVIOUS).is_null() {
            0
        } else {
            *field::<i32>(*PREVIOUS, WINDOW[0])
        };
        if super::retired::bt_prompt(*current_buffer) {
            (*save).prompt = *field::<i32>(*current_buffer, BUFFER[0]);
        }
        if !win.is_null() {
            (*save).window_index = -1;
            *current = win;
        } else {
            (*save).window_index = index as i32;
            *field::<*mut c_void>(temporary, crate::autocmd::engine::WINDOW[0]) = buf;
            *field::<*mut c_void>(temporary, WINDOW[1]) = buf.cast::<u8>().add(BUFFER[1]).cast();
            *field::<i32>(buf, engine::BUFFER[4]) += 1;
            super::retired::win_init_empty(temporary);
            let directory = field::<*mut u8>(temporary, WINDOW[2]);
            (*arrays).free((*directory).cast());
            *directory = ptr::null_mut();
            (*save).tab_dir = *field::<*mut u8>(*crate::autocmd::registration::TAB, TAB_DIR);
            *field::<*mut u8>(*crate::autocmd::registration::TAB, TAB_DIR) = ptr::null_mut();
            (*save).global_dir = *GLOBAL_DIR;
            *GLOBAL_DIR = ptr::null_mut();
            dispatch::reovim_autocmd_block(crate::autocmd::engine::DISPATCH);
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
                    arrays,
                )
                .cast::<*mut c_void>() = temporary;
                super::retired::reovim_autocmd_configure_window(temporary);
            }
            let acd = *AUTO_DIR;
            *AUTO_DIR = 0;
            *crate::autocmd::engine::REDRAW_DISABLED += 1;
            super::retired::win_enter(temporary, false);
            *crate::autocmd::engine::REDRAW_DISABLED -= 1;
            *AUTO_DIR = acd;
            dispatch::reovim_autocmd_unblock(crate::autocmd::engine::DISPATCH);
            *current = temporary;
        }
        *current_buffer = buf;
        (*save).new_window = *field::<i32>(*current, WINDOW[0]);
        crate::upcalls_l2_storage::reovim_upcall_l2s_set_bufref(
            ptr::addr_of_mut!((*save).buffer).cast(),
            *current_buffer,
        );
        (*save).visual = *VISUAL;
        if !same {
            *VISUAL = false;
        }
    }
}
unsafe fn restore(save: *mut AutoCommandSave) {
    unsafe {
        let arrays = crate::autocmd::registry::ARRAYS;
        let current = crate::autocmd::registration::WINDOW.cast_mut();
        let buffer = super::CURRENT_BUFFER.cast_mut();
        if (*save).window_index >= 0 {
            let temporary = (*(*WINDOWS).items.add((*save).window_index as usize)).window;
            dispatch::reovim_autocmd_block(crate::autocmd::engine::DISPATCH);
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
                arrays,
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
            (*(*WINDOWS).items.add((*save).window_index as usize)).used = false;
            if super::retired::valid_tabpage_win(*crate::autocmd::registration::TAB) == 0 {
                super::retired::close_tabpage(*crate::autocmd::registration::TAB);
            }
            dispatch::reovim_autocmd_unblock(crate::autocmd::engine::DISPATCH);
            let saved = super::retired::win_find_by_handle((*save).window_handle);
            *current = if saved.is_null() {
                *crate::autocmd::engine::FIRST_WINDOW
            } else {
                saved
            };
            *buffer = *field::<*mut c_void>(*current, crate::autocmd::engine::WINDOW[0]);
            super::retired::entering_window(*current);
            if super::retired::bt_prompt(*buffer) {
                *field::<i32>(*buffer, BUFFER[0]) = (*save).prompt;
            }
            *PREVIOUS = super::retired::win_find_by_handle((*save).previous_window);
            let dict = *field::<*mut Dict>(temporary, WINDOW[6]);
            super::retired::vars_clear(ptr::addr_of_mut!((*dict).table));
            let dict = *field::<*mut Dict>(temporary, WINDOW[6]);
            hashtab::reovim_hash_init(ptr::addr_of_mut!((*dict).table));
            if !(*field::<*mut u8>(temporary, WINDOW[2])).is_null() {
                super::retired::win_fix_current_dir();
            }
            let dir = field::<*mut u8>(*crate::autocmd::registration::TAB, TAB_DIR);
            (*arrays).free((*dir).cast());
            *dir = (*save).tab_dir;
            (*arrays).free((*GLOBAL_DIR).cast());
            *GLOBAL_DIR = (*save).global_dir;
            *VISUAL = (*save).visual;
            super::retired::check_cursor(*current);
            let lines = *field::<i32>(*buffer, BUFFER[3]);
            if *field::<i32>(*current, WINDOW[7]) > lines {
                *field::<i32>(*current, WINDOW[7]) = lines;
                *field::<i32>(*current, WINDOW[8]) = 0;
            }
        } else {
            let saved = super::retired::win_find_by_handle((*save).window_handle);
            if !saved.is_null() {
                if *field::<i32>(*current, WINDOW[0]) == (*save).new_window
                    && *buffer != (*save).buffer.buffer
                    && super::retired::bufref_valid(ptr::addr_of_mut!((*save).buffer).cast())
                    && !(*field::<*mut c_void>((*save).buffer.buffer, BUFFER[2])).is_null()
                {
                    let syntax = field::<*mut c_void>(*current, WINDOW[1]);
                    if *syntax == (*buffer).cast::<u8>().add(BUFFER[1]).cast() {
                        *syntax = (*save).buffer.buffer.cast::<u8>().add(BUFFER[1]).cast();
                    }
                    *field::<i32>(*buffer, engine::BUFFER[4]) -= 1;
                    *buffer = (*save).buffer.buffer;
                    *field::<*mut c_void>(*current, crate::autocmd::engine::WINDOW[0]) = *buffer;
                    *field::<i32>(*buffer, engine::BUFFER[4]) += 1;
                }
                *current = saved;
                *buffer = *field::<*mut c_void>(*current, crate::autocmd::engine::WINDOW[0]);
                *PREVIOUS = super::retired::win_find_by_handle((*save).previous_window);
                *VISUAL = (*save).visual;
                super::retired::check_cursor(*current);
            }
        }
        *VISUAL = (*save).visual;
        super::retired::check_cursor(*current);
        if *VISUAL {
            super::retired::check_pos(*buffer, VISUAL_POSITION);
        }
    }
}
unsafe fn all(h: &ContextHost, eap: *mut c_void) {
    unsafe {
        let mut arg = *field::<*mut u8>(eap, ARGUMENT);
        let modelines = super::reovim_autocmd_nomodeline(&mut arg, ptr::null());
        let mut result = 1;
        let mut did = false;
        let mut buf = *BUFFERS;
        let mut save = MaybeUninit::<AutoCommandSave>::uninit();
        let mut reference = MaybeUninit::<BufferReference>::uninit();
        while !buf.is_null() {
            if !(*field::<*mut c_void>(buf, BUFFER[2])).is_null() && buf != *super::CURRENT_BUFFER {
                prepare(h, save.as_mut_ptr(), buf);
                crate::upcalls_l2_storage::reovim_upcall_l2s_set_bufref(
                    reference.as_mut_ptr().cast(),
                    buf,
                );
                result = dispatch::reovim_autocmd_do(
                    arg,
                    false,
                    &mut did,
                    crate::autocmd::engine::DISPATCH,
                );
                if modelines && did {
                    super::retired::do_modelines(
                        if is_window(*crate::autocmd::registration::WINDOW) {
                            MODELINE_NO_WINDOW
                        } else {
                            0
                        },
                    );
                }
                restore(save.as_mut_ptr());
                if result == 0 || !super::retired::bufref_valid(reference.as_mut_ptr().cast()) {
                    result = 0;
                    break;
                }
            }
            buf = *field::<*mut c_void>(buf, engine::BUFFER[9]);
        }
        if result != 0 {
            dispatch::reovim_autocmd_do(arg, false, &mut did, crate::autocmd::engine::DISPATCH);
            if modelines && did {
                super::retired::do_modelines(0);
            }
        }
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn defer(
    event: i32,
    fname: *mut u8,
    io: *mut u8,
    group: i32,
    buf: *mut c_void,
    eap: *mut c_void,
    data: *mut ApiObject,
) {
    unsafe {
        let ev = (*crate::autocmd::registry::ARRAYS)
            .alloc(size_of::<Deferred>())
            .cast::<Deferred>();
        let (filename, filename_size) = execution::duplicate_with_size(fname);
        let io_copy = if !fname.is_null() && fname == io {
            // The first owned copy already contains the same terminated bytes.
            let size = filename_size;
            let copied = (*crate::autocmd::registry::ARRAYS).alloc(size).cast::<u8>();
            ptr::copy_nonoverlapping(filename, copied, size);
            copied
        } else {
            execution::duplicate(io)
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
            let copied = (*crate::autocmd::registry::ARRAYS)
                .alloc(size_of::<ApiObject>())
                .cast::<ApiObject>();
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
            crate::autocmd::engine::ALLOCATION,
        );
    }
}
unsafe fn deferred(h: &ContextHost, argv: *mut *mut c_void) {
    unsafe {
        let ev = (*argv).cast::<Deferred>();
        let values = (&raw const crate::value::typval_retired::reovim_value_host);
        let mut error = ApiError {
            kind: 0,
            message: ptr::null_mut(),
        };
        let buf = super::retired::find_buffer_by_handle((*ev).buffer as i32, &mut error);
        if !buf.is_null() {
            let mut saved_event = MaybeUninit::<SavedEvent>::uninit();
            let event: *mut crate::value::Dict =
                super::retired::get_v_event(saved_event.as_mut_ptr().cast()).cast();
            let data = (*ev).data;
            if !data.is_null() && (*data).kind == 6 {
                let mut i = 0;
                while i < (*data).data.dict.size {
                    let item = *(*data).data.dict.items.add(i);
                    let mut tv = MaybeUninit::<Value>::uninit();
                    super::retired::object_to_vim(item.value, tv.as_mut_ptr(), &mut error);
                    if error.kind != 0 {
                        super::retired::api_clear_error(&mut error);
                        i += 1;
                        continue;
                    }
                    value::reovim_tv_dict_add_tv(
                        values,
                        event,
                        item.key.data,
                        item.key.size,
                        tv.as_ptr(),
                    );
                    super::retired::tv_clear(tv.as_mut_ptr());
                    i += 1;
                }
            }
            value::reovim_tv_dict_set_keys_readonly(values, event);
            let mut save = MaybeUninit::<AutoCommandSave>::uninit();
            prepare(h, save.as_mut_ptr(), buf);
            engine::apply(
                &*ENGINE,
                (*ev).event,
                (*ev).filename,
                (*ev).io,
                false,
                (*ev).group,
                buf,
                (*ev).command,
                (*ev).data,
            );
            restore(save.as_mut_ptr());
            super::retired::restore_v_event(event.cast(), saved_event.as_mut_ptr().cast());
        }
        (*crate::autocmd::registry::ARRAYS).free((*ev).filename.cast());
        (*crate::autocmd::registry::ARRAYS).free((*ev).io.cast());
        if !(*ev).data.is_null() {
            super::retired::api_free_object(*(*ev).data);
            (*crate::autocmd::registry::ARRAYS).free((*ev).data.cast());
        }
        (*crate::autocmd::registry::ARRAYS).free(ev.cast());
    }
}
macro_rules! export{($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Host/editor pointers and saved frames follow Native window/buffer/deferred lifetimes.
 #[allow(clippy::too_many_arguments)]#[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const ContextHost)->$ret{unsafe{#[allow(unused_variables)] let $h=&*host;$body}}
};}
export!(reovim_autocmd_is_window,(win:*mut c_void)->bool,h,{is_window(win)});
export!(reovim_autocmd_prepare,(save:*mut AutoCommandSave,buf:*mut c_void)->(),h,{prepare(h,save,buf)});
export!(reovim_autocmd_restore,(save:*mut AutoCommandSave)->(),h,{restore(save)});
export!(reovim_autocmd_all_buffers,(eap:*mut c_void)->(),h,{all(h,eap)});
export!(reovim_autocmd_defer,(event:i32,fname:*mut u8,io:*mut u8,group:i32,buf:*mut c_void,eap:*mut c_void,data:*mut ApiObject)->(),h,{defer(event,fname,io,group,buf,eap,data)});
export!(reovim_autocmd_deferred,(argv:*mut *mut c_void)->(),h,{deferred(h,argv)});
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

pub unsafe fn aucmd_prepbuf(save: *mut AutoCommandSave, buf: *mut c_void) {
    unsafe { reovim_autocmd_prepare(save, buf, crate::host_tables::autocmd_context()) }
}

pub unsafe fn aucmd_restbuf(save: *mut AutoCommandSave) {
    unsafe { reovim_autocmd_restore(save, crate::host_tables::autocmd_context()) }
}

pub(crate) unsafe fn is_aucmd_win(win: *mut c_void) -> bool {
    unsafe { reovim_autocmd_is_window(win, crate::host_tables::autocmd_context()) }
}

// Compile-time values that replaced `ContextHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `&reovim_autocmd_engine_host`
pub(crate) const ENGINE: *const EngineHost =
    &raw const crate::autocmd::retired::reovim_autocmd_engine_host;
/// `&aucmd_win_vec`
pub(crate) const WINDOWS: *mut Windows =
    (&raw mut crate::startup::globals_retired::aucmd_win_vec).cast();
/// `&prevwin`
pub(crate) const PREVIOUS: *mut *mut c_void =
    (&raw mut crate::startup::globals_retired::prevwin).cast();
/// `&globaldir`
pub(crate) const GLOBAL_DIR: *mut *mut u8 =
    (&raw mut crate::startup::globals_retired::globaldir).cast();
/// `&p_acd`
pub(crate) const AUTO_DIR: *mut i32 = (&raw mut crate::startup::globals_retired::p_acd).cast();
/// `&VIsual_active`
pub(crate) const VISUAL: *mut bool =
    (&raw mut crate::startup::globals_retired::VIsual_active).cast();
/// `&VIsual`
pub(crate) const VISUAL_POSITION: *mut Position =
    (&raw mut crate::startup::globals_retired::VIsual).cast();
/// `&firstbuf`
pub(crate) const BUFFERS: *const *mut c_void =
    (&raw const crate::startup::globals_retired::firstbuf).cast();
/// `&lastwin`
pub(crate) const LAST_WINDOW: *const *mut c_void =
    (&raw const crate::startup::globals_retired::lastwin).cast();
/// `&window_handles`
pub(crate) const HANDLES: *mut Map =
    (&raw mut crate::startup::globals_retired::window_handles).cast();
/// `{offsetof(buf_T, b_prompt_insert), offsetof(buf_T, b_s), offsetof(buf_T, b_ml.ml_mfp), offsetof(buf_T, b_ml.ml_line_count), offsetof(buf_T, handle)}`
pub(crate) const BUFFER: [usize; 5] = [11220, 11264, 16, 8, 0];
/// `{offsetof(win_T, handle), offsetof(win_T, w_s), offsetof(win_T, w_localdir), offsetof(win_T, w_grid_alloc), offsetof(ScreenGrid, chars), offsetof(ScreenGrid, handle), offsetof(win_T, w_vars), offsetof(win_T, w_topline), offsetof(win_T, w_topfill)}`
pub(crate) const WINDOW: [usize; 9] = [0, 16, 792, 10320, 8, 0, 4152, 364, 372];
/// `offsetof(tabpage_T, tp_localdir)`
pub(crate) const TAB_DIR: usize = 224;
/// `offsetof(exarg_T, arg)`
pub(crate) const ARGUMENT: usize = 0;
/// `OPT_NOWIN`
pub(crate) const MODELINE_NO_WINDOW: i32 = 16;
