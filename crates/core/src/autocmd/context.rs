//! Temporary window and deferred-event controllers preserve handle and borrowed-buffer lifetimes.
use super::{
    commands::CommandHost,
    dispatch,
    engine::{self, EngineHost},
    execution, field,
};
use crate::{
    decoration::{ApiError, ApiObject},
    event::multiqueue::{self, Event},
    hashtab,
    maps::{self, Map},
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
#[repr(C)]
pub struct ContextHost {
    pub engine: *const EngineHost,
    pub command_host: *const CommandHost,
    pub windows: *mut Windows,
    pub previous: *mut *mut c_void,
    pub global_dir: *mut *mut u8,
    pub auto_dir: *mut i32,
    pub visual: *mut bool,
    pub visual_position: *mut Position,
    pub buffers: *const *mut c_void,
    pub last_window: *const *mut c_void,
    pub handles: *mut Map,
    pub buffer: [usize; 5],
    pub window: [usize; 9],
    pub tab_dir: usize,
    pub argument: usize,
    pub modeline_no_window: i32,
    pub set_reference: unsafe extern "C-unwind" fn(*mut BufferReference, *mut c_void),
}
unsafe fn is_window(h: &ContextHost, win: *mut c_void) -> bool {
    unsafe {
        let mut i = 0;
        while i < (*h.windows).size {
            let slot = (*h.windows).items.add(i);
            if (*slot).used && (*slot).window == win {
                return true;
            }
            i += 1;
        }
        false
    }
}
unsafe fn prepare(h: &ContextHost, save: *mut AutoCommandSave, buf: *mut c_void) {
    unsafe {
        let engine = &*h.engine;
        let e = &*engine.execution;
        let reg = &*e.registration;
        let metadata = &*(*reg.groups).metadata;
        let arrays = (*(*reg.groups).registry).arrays;
        let current = reg.window.cast_mut();
        let current_buffer = metadata.current_buffer.cast_mut();
        let same = buf == *current_buffer;
        let mut append = true;
        let mut win = if same { *current } else { ptr::null_mut() };
        if !same {
            let mut candidate = *engine.first_window;
            while !candidate.is_null() {
                if *field::<*mut c_void>(candidate, engine.window[0]) == buf {
                    win = candidate;
                    break;
                }
                candidate = *field::<*mut c_void>(candidate, engine.window[2]);
            }
        }
        let mut temporary = ptr::null_mut();
        let mut index = (*h.windows).size;
        if win.is_null() {
            index = 0;
            while index < (*h.windows).size && (*(*h.windows).items.add(index)).used {
                index += 1;
            }
            if index == (*h.windows).size {
                if (*h.windows).size == (*h.windows).capacity {
                    let cap = if (*h.windows).capacity == 0 {
                        8
                    } else {
                        (*h.windows).capacity * 2
                    };
                    (*h.windows).items = ((*arrays).realloc)(
                        (*h.windows).items.cast(),
                        cap * size_of::<WindowSlot>(),
                    )
                    .cast();
                    (*h.windows).capacity = cap;
                }
                (*h.windows).items.add(index).write(WindowSlot {
                    window: ptr::null_mut(),
                    used: false,
                });
                (*h.windows).size += 1;
            }
            if (*(*h.windows).items.add(index)).window.is_null() {
                super::retired::win_alloc_aucmd_win(index as i32);
                append = false;
            }
            temporary = (*(*h.windows).items.add(index)).window;
            (*(*h.windows).items.add(index)).used = true;
        }
        (*save).window_handle = *field::<i32>(*current, h.window[0]);
        (*save).previous_window = if (*h.previous).is_null() {
            0
        } else {
            *field::<i32>(*h.previous, h.window[0])
        };
        if super::retired::bt_prompt(*current_buffer) {
            (*save).prompt = *field::<i32>(*current_buffer, h.buffer[0]);
        }
        if !win.is_null() {
            (*save).window_index = -1;
            *current = win;
        } else {
            (*save).window_index = index as i32;
            *field::<*mut c_void>(temporary, engine.window[0]) = buf;
            *field::<*mut c_void>(temporary, h.window[1]) =
                buf.cast::<u8>().add(h.buffer[1]).cast();
            *field::<i32>(buf, engine.buffer[4]) += 1;
            super::retired::win_init_empty(temporary);
            let directory = field::<*mut u8>(temporary, h.window[2]);
            ((*arrays).free)((*directory).cast());
            *directory = ptr::null_mut();
            (*save).tab_dir = *field::<*mut u8>(*reg.tab, h.tab_dir);
            *field::<*mut u8>(*reg.tab, h.tab_dir) = ptr::null_mut();
            (*save).global_dir = *h.global_dir;
            *h.global_dir = ptr::null_mut();
            dispatch::reovim_autocmd_block(engine.dispatch);
            if append {
                super::retired::win_append(*h.last_window, temporary, ptr::null_mut());
                let key = *field::<i32>(temporary, h.window[0]);
                let initial = ptr::null_mut::<c_void>();
                *maps::reovim_map_put_ref(
                    h.handles,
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
            let acd = *h.auto_dir;
            *h.auto_dir = 0;
            *engine.redraw_disabled += 1;
            super::retired::win_enter(temporary, false);
            *engine.redraw_disabled -= 1;
            *h.auto_dir = acd;
            dispatch::reovim_autocmd_unblock(engine.dispatch);
            *current = temporary;
        }
        *current_buffer = buf;
        (*save).new_window = *field::<i32>(*current, h.window[0]);
        (h.set_reference)(ptr::addr_of_mut!((*save).buffer), *current_buffer);
        (*save).visual = *h.visual;
        if !same {
            *h.visual = false;
        }
    }
}
unsafe fn restore(h: &ContextHost, save: *mut AutoCommandSave) {
    unsafe {
        let engine = &*h.engine;
        let e = &*engine.execution;
        let reg = &*e.registration;
        let metadata = &*(*reg.groups).metadata;
        let arrays = (*(*reg.groups).registry).arrays;
        let current = reg.window.cast_mut();
        let buffer = metadata.current_buffer.cast_mut();
        if (*save).window_index >= 0 {
            let temporary = (*(*h.windows).items.add((*save).window_index as usize)).window;
            dispatch::reovim_autocmd_block(engine.dispatch);
            if *current != temporary {
                let mut tab = *reg.first_tab;
                'found: while !tab.is_null() {
                    let mut win = if tab == *reg.tab {
                        *engine.first_window
                    } else {
                        *field::<*mut c_void>(tab, engine.tab_first)
                    };
                    while !win.is_null() {
                        if win == temporary {
                            if tab != *reg.tab {
                                super::retired::goto_tabpage_tp(tab, true, true);
                            }
                            super::retired::win_goto(temporary);
                            break 'found;
                        }
                        win = *field::<*mut c_void>(win, engine.window[2]);
                    }
                    tab = *field::<*mut c_void>(tab, reg.next_tab);
                }
            }
            *field::<i32>(*buffer, engine.buffer[4]) -= 1;
            super::retired::win_remove(*current, ptr::null_mut());
            let mut key = *field::<i32>(*current, h.window[0]);
            let mut old = ptr::null_mut::<c_void>();
            maps::reovim_map_del(
                h.handles,
                ptr::addr_of_mut!(key).cast(),
                4,
                0,
                size_of::<*mut c_void>(),
                ptr::addr_of_mut!(old).cast(),
                ptr::null_mut(),
                arrays,
            );
            let grid = (*current).cast::<u8>().add(h.window[3]).cast::<c_void>();
            if !(*field::<*mut c_void>(grid, h.window[4])).is_null() {
                super::retired::ui_comp_remove_grid(grid.cast());
                super::retired::ui_call_win_hide(*field::<i32>(
                    (*current).cast::<u8>().add(h.window[3]).cast(),
                    h.window[5],
                ) as i64);
                super::retired::grid_free((*current).cast::<u8>().add(h.window[3]).cast());
            }
            (*(*h.windows).items.add((*save).window_index as usize)).used = false;
            if super::retired::valid_tabpage_win(*reg.tab) == 0 {
                super::retired::close_tabpage(*reg.tab);
            }
            dispatch::reovim_autocmd_unblock(engine.dispatch);
            let saved = super::retired::win_find_by_handle((*save).window_handle);
            *current = if saved.is_null() {
                *engine.first_window
            } else {
                saved
            };
            *buffer = *field::<*mut c_void>(*current, engine.window[0]);
            super::retired::entering_window(*current);
            if super::retired::bt_prompt(*buffer) {
                *field::<i32>(*buffer, h.buffer[0]) = (*save).prompt;
            }
            *h.previous = super::retired::win_find_by_handle((*save).previous_window);
            let dict = *field::<*mut Dict>(temporary, h.window[6]);
            super::retired::vars_clear(ptr::addr_of_mut!((*dict).table));
            let dict = *field::<*mut Dict>(temporary, h.window[6]);
            hashtab::reovim_hash_init(ptr::addr_of_mut!((*dict).table));
            if !(*field::<*mut u8>(temporary, h.window[2])).is_null() {
                super::retired::win_fix_current_dir();
            }
            let dir = field::<*mut u8>(*reg.tab, h.tab_dir);
            ((*arrays).free)((*dir).cast());
            *dir = (*save).tab_dir;
            ((*arrays).free)((*h.global_dir).cast());
            *h.global_dir = (*save).global_dir;
            *h.visual = (*save).visual;
            super::retired::check_cursor(*current);
            let lines = *field::<i32>(*buffer, h.buffer[3]);
            if *field::<i32>(*current, h.window[7]) > lines {
                *field::<i32>(*current, h.window[7]) = lines;
                *field::<i32>(*current, h.window[8]) = 0;
            }
        } else {
            let saved = super::retired::win_find_by_handle((*save).window_handle);
            if !saved.is_null() {
                if *field::<i32>(*current, h.window[0]) == (*save).new_window
                    && *buffer != (*save).buffer.buffer
                    && super::retired::bufref_valid(ptr::addr_of_mut!((*save).buffer).cast())
                    && !(*field::<*mut c_void>((*save).buffer.buffer, h.buffer[2])).is_null()
                {
                    let syntax = field::<*mut c_void>(*current, h.window[1]);
                    if *syntax == (*buffer).cast::<u8>().add(h.buffer[1]).cast() {
                        *syntax = (*save).buffer.buffer.cast::<u8>().add(h.buffer[1]).cast();
                    }
                    *field::<i32>(*buffer, engine.buffer[4]) -= 1;
                    *buffer = (*save).buffer.buffer;
                    *field::<*mut c_void>(*current, engine.window[0]) = *buffer;
                    *field::<i32>(*buffer, engine.buffer[4]) += 1;
                }
                *current = saved;
                *buffer = *field::<*mut c_void>(*current, engine.window[0]);
                *h.previous = super::retired::win_find_by_handle((*save).previous_window);
                *h.visual = (*save).visual;
                super::retired::check_cursor(*current);
            }
        }
        *h.visual = (*save).visual;
        super::retired::check_cursor(*current);
        if *h.visual {
            super::retired::check_pos(*buffer, h.visual_position);
        }
    }
}
unsafe fn all(h: &ContextHost, eap: *mut c_void) {
    unsafe {
        let engine = &*h.engine;
        let reg = &*(*engine.execution).registration;
        let metadata = (*reg.groups).metadata;
        let mut arg = *field::<*mut u8>(eap, h.argument);
        let modelines = super::reovim_autocmd_nomodeline(&mut arg, metadata);
        let mut result = 1;
        let mut did = false;
        let mut buf = *h.buffers;
        let mut save = MaybeUninit::<AutoCommandSave>::uninit();
        let mut reference = MaybeUninit::<BufferReference>::uninit();
        while !buf.is_null() {
            if !(*field::<*mut c_void>(buf, h.buffer[2])).is_null()
                && buf != *(*metadata).current_buffer
            {
                prepare(h, save.as_mut_ptr(), buf);
                (h.set_reference)(reference.as_mut_ptr(), buf);
                result = dispatch::reovim_autocmd_do(arg, false, &mut did, engine.dispatch);
                if modelines && did {
                    super::retired::do_modelines(if is_window(h, *reg.window) {
                        h.modeline_no_window
                    } else {
                        0
                    });
                }
                restore(h, save.as_mut_ptr());
                if result == 0 || !super::retired::bufref_valid(reference.as_mut_ptr().cast()) {
                    result = 0;
                    break;
                }
            }
            buf = *field::<*mut c_void>(buf, engine.buffer[9]);
        }
        if result != 0 {
            dispatch::reovim_autocmd_do(arg, false, &mut did, engine.dispatch);
            if modelines && did {
                super::retired::do_modelines(0);
            }
        }
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn defer(
    h: &ContextHost,
    event: i32,
    fname: *mut u8,
    io: *mut u8,
    group: i32,
    buf: *mut c_void,
    eap: *mut c_void,
    data: *mut ApiObject,
) {
    unsafe {
        let engine = &*h.engine;
        let e = &*engine.execution;
        let r = &*(*(*e.registration).groups).registry;
        let ev = ((*r.arrays).alloc)(size_of::<Deferred>()).cast::<Deferred>();
        let (filename, filename_size) = execution::duplicate_with_size(e, fname);
        let io_copy = if !fname.is_null() && fname == io {
            // The first owned copy already contains the same terminated bytes.
            let size = filename_size;
            let copied = ((*r.arrays).alloc)(size).cast::<u8>();
            ptr::copy_nonoverlapping(filename, copied, size);
            copied
        } else {
            execution::duplicate(e, io)
        };
        ev.write(Deferred {
            event,
            filename,
            io: io_copy,
            buffer: *field::<i32>(buf, h.buffer[4]) as i64,
            group,
            command: eap,
            data: ptr::null_mut(),
        });
        if !data.is_null() {
            let copied = ((*r.arrays).alloc)(size_of::<ApiObject>()).cast::<ApiObject>();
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
            *(*h.command_host).deferred,
            Event {
                handler: Some(super::retired::deferred_event),
                argv,
            },
            engine.allocation,
        );
    }
}
unsafe fn deferred(h: &ContextHost, argv: *mut *mut c_void) {
    unsafe {
        let ev = (*argv).cast::<Deferred>();
        let engine = &*h.engine;
        let reg = &*(*engine.execution).registration;
        let r = &*(*reg.groups).registry;
        let values = (*r.expression).value;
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
                engine,
                (*ev).event,
                (*ev).filename,
                (*ev).io,
                false,
                (*ev).group,
                buf,
                (*ev).command,
                (*ev).data,
            );
            restore(h, save.as_mut_ptr());
            super::retired::restore_v_event(event.cast(), saved_event.as_mut_ptr().cast());
        }
        ((*r.arrays).free)((*ev).filename.cast());
        ((*r.arrays).free)((*ev).io.cast());
        if !(*ev).data.is_null() {
            super::retired::api_free_object(*(*ev).data);
            ((*r.arrays).free)((*ev).data.cast());
        }
        ((*r.arrays).free)(ev.cast());
    }
}
macro_rules! export{($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
 /// # Safety
 /// Host/editor pointers and saved frames follow Native window/buffer/deferred lifetimes.
 #[allow(clippy::too_many_arguments)]#[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const ContextHost)->$ret{unsafe{let $h=&*host;$body}}
};}
export!(reovim_autocmd_is_window,(win:*mut c_void)->bool,h,{is_window(h,win)});
export!(reovim_autocmd_prepare,(save:*mut AutoCommandSave,buf:*mut c_void)->(),h,{prepare(h,save,buf)});
export!(reovim_autocmd_restore,(save:*mut AutoCommandSave)->(),h,{restore(h,save)});
export!(reovim_autocmd_all_buffers,(eap:*mut c_void)->(),h,{all(h,eap)});
export!(reovim_autocmd_defer,(event:i32,fname:*mut u8,io:*mut u8,group:i32,buf:*mut c_void,eap:*mut c_void,data:*mut ApiObject)->(),h,{defer(h,event,fname,io,group,buf,eap,data)});
export!(reovim_autocmd_deferred,(argv:*mut *mut c_void)->(),h,{deferred(h,argv)});
crate::foundations::layout!(
    reovim_autocmd_context_layout,
    ContextHost {
        engine,
        command_host,
        windows,
        previous,
        global_dir,
        auto_dir,
        visual,
        visual_position,
        buffers,
        last_window,
        handles,
        buffer,
        window,
        tab_dir,
        argument,
        modeline_no_window,
        set_reference
    }
);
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

pub(crate) unsafe fn aucmd_prepbuf(save: *mut AutoCommandSave, buf: *mut c_void) {
    unsafe { reovim_autocmd_prepare(save, buf, crate::host_tables::autocmd_context()) }
}

pub(crate) unsafe fn aucmd_restbuf(save: *mut AutoCommandSave) {
    unsafe { reovim_autocmd_restore(save, crate::host_tables::autocmd_context()) }
}

pub(crate) unsafe fn is_aucmd_win(win: *mut c_void) -> bool {
    unsafe { reovim_autocmd_is_window(win, crate::host_tables::autocmd_context()) }
}
