//! Buffer notification membership, argument assembly and callback compaction.
//! Native buffers/arenas own the POD state; no Rust destructors cross Lua calls.
use super::memline::{Host as MemlineHost, Lines, reovim_ml_flush_deleted};
use crate::{
    allocation::{self, AllocationHost, Arena},
    decoration::{ApiArray, ApiData, ApiObject},
    lua::converter::executor::{self, RuntimeHost},
    value::{Value, mbyte::Position, window::WindowHost},
};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Callbacks {
    pub lines: i32,
    pub bytes: i32,
    pub tick: i32,
    pub detach: i32,
    pub reload: i32,
    pub utf_sizes: bool,
    pub preview: bool,
}
#[repr(C)]
pub struct Vector<T> {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut T,
}
#[repr(C)]
pub struct UpdateHost {
    pub memline: *const MemlineHost,
    pub window: *const WindowHost,
    pub allocation: *const AllocationHost,
    pub lua: *const RuntimeHost,
    pub channels: usize,
    pub callbacks: usize,
    pub handle: usize,
    pub need_points: usize,
    pub preview: *const bool,
    pub textlock: *mut i32,
    pub event: unsafe extern "C-unwind" fn(u64, *const u8, ApiArray) -> bool,
    pub collect: unsafe extern "C-unwind" fn(
        *mut c_void,
        usize,
        i32,
        i32,
        bool,
        *mut ApiArray,
        *mut c_void,
        *mut Arena,
    ),
    pub dead_channel: unsafe extern "C" fn(u64),
}
unsafe fn field<T>(b: *mut c_void, o: usize) -> *mut T {
    unsafe { b.cast::<u8>().add(o).cast() }
}
unsafe fn channels(b: *mut c_void, h: &UpdateHost) -> *mut Vector<u64> {
    unsafe { field(b, h.channels) }
}
unsafe fn callbacks(b: *mut c_void, h: &UpdateHost) -> *mut Vector<Callbacks> {
    unsafe { field(b, h.callbacks) }
}
unsafe fn push<T: Copy>(v: *mut Vector<T>, value: T, h: &UpdateHost) {
    unsafe {
        if (*v).size == (*v).capacity {
            (*v).capacity = if (*v).capacity == 0 {
                8
            } else {
                (*v).capacity << 1
            };
            (*v).items = allocation::reovim_xrealloc(
                (*v).items.cast(),
                mem::size_of::<T>() * (*v).capacity,
                h.allocation,
            )
            .cast();
        }
        (*v).items.add((*v).size).write(value);
        (*v).size += 1;
    }
}
unsafe fn destroy<T>(v: *mut Vector<T>, h: &UpdateHost) {
    unsafe {
        allocation::reovim_xfree((*v).items.cast(), h.allocation);
        v.write(Vector {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        });
    }
}
fn number(kind: i32, n: i64) -> ApiObject {
    ApiObject {
        kind,
        data: ApiData { integer: n },
    }
}
fn nil() -> ApiObject {
    number(0, 0)
}
unsafe fn handle(b: *mut c_void, h: &UpdateHost) -> ApiObject {
    unsafe { number(8, i64::from(*field::<i32>(b, h.handle))) }
}
unsafe fn tick(b: *mut c_void, h: &UpdateHost) -> ApiObject {
    unsafe {
        number(
            2,
            (*field::<Value>(b, (*h.window).buffer_tick_value))
                .data
                .number,
        )
    }
}
fn args(items: &mut [ApiObject]) -> ApiArray {
    ApiArray {
        size: items.len(),
        capacity: items.len(),
        items: items.as_mut_ptr(),
    }
}
unsafe fn lua_call(
    reference: i32,
    name: *const u8,
    array: ApiArray,
    mode: i32,
    h: &UpdateHost,
) -> ApiObject {
    unsafe {
        let w = &*h.window;
        let saved = *field::<Position>(*w.current_win, w.win_cursor);
        *h.textlock += 1;
        let result = executor::reovim_lua_call_ref(
            reference,
            name,
            array,
            mode,
            ptr::null_mut(),
            ptr::null_mut(),
            h.lua,
        );
        *h.textlock -= 1;
        field::<Position>(*w.current_win, w.win_cursor).write(saved);
        result
    }
}
unsafe fn collect(
    b: *mut c_void,
    n: usize,
    line: i32,
    arena: *mut Arena,
    h: &UpdateHost,
) -> ApiArray {
    unsafe {
        let mut data = ApiArray {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        if n != 0 {
            data.capacity = n;
            data.items = allocation::reovim_arena_alloc(
                arena,
                n * mem::size_of::<ApiObject>(),
                true,
                h.allocation,
            )
            .cast();
            (h.collect)(b, n, line, 0, true, &mut data, ptr::null_mut(), arena);
        }
        data
    }
}
unsafe fn free_arena(arena: *mut Arena, h: &UpdateHost) {
    unsafe {
        let memory = allocation::reovim_arena_finish(arena, h.allocation);
        allocation::reovim_arena_mem_free(memory, h.allocation);
    }
}
/// # Safety
/// Callback references belong to Native's Lua reference table and are released in original field order.
pub unsafe extern "C-unwind" fn reovim_update_free_callback(
    cb: Callbacks,
    host: *const UpdateHost,
) {
    unsafe {
        let h = &*host;
        for reference in [cb.lines, cb.bytes, cb.tick, cb.reload, cb.detach] {
            executor::reovim_lua_free_ref(reference, h.lua);
        }
    }
}
/// # Safety
/// Buffer update vectors are initialized and live.
pub unsafe extern "C" fn reovim_updates_active(b: *mut c_void, host: *const UpdateHost) -> bool {
    unsafe {
        let h = &*host;
        (*channels(b, h)).size != 0 || (*callbacks(b, h)).size != 0
    }
}
/// # Safety
/// Buffer handle and RPC channel are live for synchronous argument consumption.
pub unsafe extern "C-unwind" fn reovim_update_end(
    b: *mut c_void,
    channel: u64,
    host: *const UpdateHost,
) {
    unsafe {
        let h = &*host;
        let mut items = [handle(b, h)];
        (h.event)(
            channel,
            c"nvim_buf_detach_event".as_ptr().cast(),
            args(&mut items),
        );
    }
}
/// # Safety
/// Buffer owns update channels; duplicate matches are all removed before detach notification.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_update_unregister(
    b: *mut c_void,
    channel: u64,
    host: *const UpdateHost,
) {
    unsafe {
        let h = &*host;
        let v = channels(b, h);
        let size = (*v).size;
        if size == 0 {
            return;
        }
        let mut j = 0;
        let mut found = 0;
        for i in 0..size {
            if *(*v).items.add(i) == channel {
                found += 1;
            } else {
                if i != j {
                    *(*v).items.add(j) = *(*v).items.add(i);
                }
                j += 1;
            }
        }
        if found != 0 {
            (*v).size -= found;
            reovim_update_end(b, channel, h);
            if found == size {
                destroy(v, h);
            }
        }
    }
}
/// # Safety
/// Native buffer owns its vectors and Lua refs; vector sizes are reacquired after each reference release.
pub unsafe extern "C-unwind" fn reovim_update_free(b: *mut c_void, host: *const UpdateHost) {
    unsafe {
        let h = &*host;
        destroy(channels(b, h), h);
        let v = callbacks(b, h);
        let mut i = 0;
        while i < (*v).size {
            reovim_update_free_callback(*(*v).items.add(i), h);
            i += 1;
        }
        destroy(v, h);
    }
}
/// # Safety
/// RPC event arguments are consumed before returning; no dead-channel compaction occurs in this event.
pub unsafe extern "C-unwind" fn reovim_update_single_tick(
    b: *mut c_void,
    channel: u64,
    host: *const UpdateHost,
) {
    unsafe {
        let h = &*host;
        let mut items = [handle(b, h), tick(b, h)];
        (h.event)(
            channel,
            c"nvim_buf_changedtick_event".as_ptr().cast(),
            args(&mut items),
        );
    }
}
/// # Safety
/// Live loaded buffer owns callback/channel membership; event callbacks obey Native buffer lifetime contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_update_register(
    b: *mut c_void,
    channel: u64,
    cb: Callbacks,
    send: bool,
    host: *const UpdateHost,
) -> bool {
    unsafe {
        let h = &*host;
        let l = field::<Lines>(b, (*h.memline).lines_offset);
        if (*l).file.is_null() {
            return false;
        }
        if channel == (1u64 << 63) + 1 {
            push(callbacks(b, h), cb, h);
            if cb.utf_sizes {
                *field::<bool>(b, h.need_points) = true;
            }
            return true;
        }
        let v = channels(b, h);
        let size = (*v).size;
        for i in 0..size {
            if *(*v).items.add(i) == channel {
                return true;
            }
        }
        push(v, channel, h);
        if send {
            let mut items = [
                handle(b, h),
                tick(b, h),
                number(2, 0),
                number(2, -1),
                nil(),
                ApiObject {
                    kind: 1,
                    data: ApiData { boolean: false },
                },
            ];
            let n = (*l).count as usize;
            let mut arena = Arena {
                block: ptr::null_mut(),
                position: 0,
                size: 0,
            };
            let data = collect(b, n, 1, &mut arena, h);
            items[4] = ApiObject {
                kind: 5,
                data: ApiData { array: data },
            };
            (h.event)(
                channel,
                c"nvim_buf_lines_event".as_ptr().cast(),
                args(&mut items),
            );
            free_arena(&mut arena, h);
        } else {
            reovim_update_single_tick(b, channel, h);
        }
        true
    }
}
/// # Safety
/// Buffer survives unload callbacks; compacted items are reloaded after Lua, preserving Native reload selection.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_update_unload(
    b: *mut c_void,
    reload: bool,
    host: *const UpdateHost,
) {
    unsafe {
        let h = &*host;
        let v = channels(b, h);
        let size = (*v).size;
        if size != 0 {
            for i in 0..size {
                reovim_update_end(b, *(*v).items.add(i), h);
            }
            destroy(v, h);
        }
        let v = callbacks(b, h);
        let mut j = 0;
        let mut i = 0;
        while i < (*v).size {
            let cb = *(*v).items.add(i);
            let mut reference = -2;
            let mut keep = false;
            if reload && cb.reload != -2 {
                keep = true;
                reference = cb.reload;
            } else if cb.detach != -2 {
                reference = cb.detach;
            }
            if reference != -2 {
                let mut items = [handle(b, h)];
                lua_call(
                    reference,
                    if keep {
                        c"reload".as_ptr().cast()
                    } else {
                        c"detach".as_ptr().cast()
                    },
                    args(&mut items),
                    0,
                    h,
                );
            }
            if keep {
                *(*v).items.add(j) = *(*v).items.add(i);
                j += 1;
            } else {
                reovim_update_free_callback(cb, h);
            }
            i += 1;
        }
        (*v).size = j;
        if j == 0 {
            destroy(v, h);
        }
    }
}
// Const modes specialize payload assembly while sharing the reentrant compaction contract.
unsafe fn notify<const MODE: u8>(b: *mut c_void, values: &[i64], send_tick: bool, h: &UpdateHost) {
    unsafe {
        let v = callbacks(b, h);
        let mut j = 0;
        let mut i = 0;
        while i < (*v).size {
            let cb = *(*v).items.add(i);
            let reference = match MODE {
                0 => cb.lines,
                1 => cb.bytes,
                _ => cb.tick,
            };
            let mut keep = true;
            if reference != -2 && (MODE == 2 || cb.preview || !*h.preview) {
                let mut items = [nil(); 11];
                items[0] = handle(b, h);
                items[1] = if MODE == 0 && !send_tick {
                    nil()
                } else {
                    tick(b, h)
                };
                let size = if MODE == 0 {
                    for k in 0..4 {
                        items[k + 2] = number(2, values[k]);
                    }
                    if cb.utf_sizes {
                        items[6] = number(2, values[4]);
                        items[7] = number(2, values[5]);
                        8
                    } else {
                        6
                    }
                } else if MODE == 1 {
                    for k in 0..9 {
                        items[k + 2] = number(2, values[k]);
                    }
                    11
                } else {
                    2
                };
                let mut array = args(&mut items);
                array.size = size;
                array.capacity = if MODE == 0 { 8 } else { size };
                let result = lua_call(
                    reference,
                    match MODE {
                        0 => c"lines".as_ptr().cast(),
                        1 => c"bytes".as_ptr().cast(),
                        _ => c"changedtick".as_ptr().cast(),
                    },
                    array,
                    1,
                    h,
                );
                if result.kind == 1 && result.data.boolean {
                    reovim_update_free_callback(cb, h);
                    keep = false;
                }
            }
            if keep {
                if i != j {
                    *(*v).items.add(j) = *(*v).items.add(i);
                }
                j += 1;
            }
            i += 1;
        }
        (*v).size = j;
    }
}
/// # Safety
/// Buffer update/deletion counters and channel/arena lifetimes obey Native's ordered event contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_update_changes(
    b: *mut c_void,
    line: i32,
    added: i64,
    removed: i64,
    host: *const UpdateHost,
) {
    unsafe {
        let h = &*host;
        let mut points = 0usize;
        let mut units = 0usize;
        let bytes = reovim_ml_flush_deleted(b, &mut points, &mut units, h.memline);
        if !reovim_updates_active(b, h) {
            return;
        }
        let send_tick = !(*h.preview && b == *(*h.memline).current);
        let mut bad = 0u64;
        let mut arena = Arena {
            block: ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let data = if added > 0 && (*channels(b, h)).size != 0 {
            collect(b, added as usize, line, &mut arena, h)
        } else {
            ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            }
        };
        let v = channels(b, h);
        let mut i = 0;
        while i < (*v).size {
            let channel = *(*v).items.add(i);
            let mut items = [
                handle(b, h),
                if send_tick { tick(b, h) } else { nil() },
                number(2, i64::from(line - 1)),
                number(2, i64::from(line - 1) + removed),
                ApiObject {
                    kind: 5,
                    data: ApiData { array: data },
                },
                ApiObject {
                    kind: 1,
                    data: ApiData { boolean: false },
                },
            ];
            if !(h.event)(
                channel,
                c"nvim_buf_lines_event".as_ptr().cast(),
                args(&mut items),
            ) {
                bad = channel;
            }
            i += 1;
        }
        if bad != 0 {
            (h.dead_channel)(bad);
            reovim_update_unregister(b, bad, h);
        }
        free_arena(&mut arena, h);
        notify::<0>(
            b,
            &[
                i64::from(line - 1),
                i64::from(line - 1) + removed,
                i64::from(line - 1) + added,
                bytes as i64,
                points as i64,
                units as i64,
            ],
            send_tick,
            h,
        );
    }
}
/// # Safety
/// Splice row/column/byte coordinates are Native bcount_t values and buffer survives Lua callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_update_splice(
    b: *mut c_void,
    row: i32,
    col: i32,
    byte: isize,
    old_row: i32,
    old_col: i32,
    old_byte: isize,
    new_row: i32,
    new_col: i32,
    new_byte: isize,
    host: *const UpdateHost,
) {
    unsafe {
        let h = &*host;
        // Empty splices do not inspect callbacks or channel state.
        if (old_byte == 0 && new_byte == 0) || !reovim_updates_active(b, h) {
            return;
        }
        notify::<1>(
            b,
            &[
                i64::from(row),
                i64::from(col),
                byte as i64,
                i64::from(old_row),
                i64::from(old_col),
                old_byte as i64,
                i64::from(new_row),
                i64::from(new_col),
                new_byte as i64,
            ],
            true,
            h,
        );
    }
}
/// # Safety
/// Callback/channel vectors and changedtick remain live through each event; sizes are reloaded after calls.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_update_tick(b: *mut c_void, host: *const UpdateHost) {
    unsafe {
        let h = &*host;
        let v = channels(b, h);
        let mut i = 0;
        while i < (*v).size {
            reovim_update_single_tick(b, *(*v).items.add(i), h);
            i += 1;
        }
        notify::<2>(b, &[], true, h);
    }
}

// The retired buffer_updates.c: its host table and C entry points now live here.
unsafe extern "C-unwind" {
    static reovim_memline_host: MemlineHost;
    static reovim_window_host: WindowHost;
    static reovim_allocation_host: AllocationHost;
    static reovim_lua_runtime_host: RuntimeHost;
    static cmdpreview: bool;
    static mut textlock: i32;
}
use crate::event::rpc_channel::retired::rpc_send_event;
unsafe extern "C" fn dead_channel(channel: u64) {
    // ELOG(...) of the retired reovim_update_dead_channel (LOGLVL_ERR == 4).
    unsafe {
        crate::logging::log_fmt(
            4,
            ptr::null(),
            c"reovim_update_dead_channel",
            495,
            true,
            format_args!("Disabling buffer updates for dead channel {channel}"),
        );
    }
}
unsafe impl Sync for UpdateHost {}
/// Every value equals the retired C initializer (checked by
/// `tests/storage_retired_memfile_updates_verify.py`).
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_storage_update_host: UpdateHost = UpdateHost {
    memline: &raw const reovim_memline_host,
    window: &raw const reovim_window_host,
    allocation: &raw const reovim_allocation_host,
    lua: &raw const reovim_lua_runtime_host,
    // offsetof(buf_T, update_channels / update_callbacks / handle / update_need_codepoints).
    channels: 12656,
    callbacks: 12680,
    handle: 0,
    need_points: 12704,
    preview: &raw const cmdpreview,
    textlock: &raw mut textlock,
    event: unsafe {
        mem::transmute::<
            unsafe extern "C" fn(u64, *const u8, ApiArray) -> bool,
            unsafe extern "C-unwind" fn(u64, *const u8, ApiArray) -> bool,
        >(rpc_send_event)
    },
    collect: crate::api::buffer::reovim_api_buffer_collect_native,
    dead_channel,
};
const H: *const UpdateHost = &raw const reovim_storage_update_host;
/// # Safety
/// Same contract as the retired buffer_updates.c entry points below.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn buf_updates_register(
    b: *mut c_void,
    channel: u64,
    cb: Callbacks,
    send: bool,
) -> bool {
    unsafe { reovim_update_register(b, channel, cb, send, H) }
}
/// # Safety
/// b is a live buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn buf_updates_active(b: *mut c_void) -> bool {
    unsafe { reovim_updates_active(b, H) }
}
/// # Safety
/// b is a live buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn buf_updates_send_end(b: *mut c_void, channel: u64) {
    unsafe { reovim_update_end(b, channel, H) }
}
/// # Safety
/// b is a live buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn buf_updates_unregister(b: *mut c_void, channel: u64) {
    unsafe { reovim_update_unregister(b, channel, H) }
}
/// # Safety
/// b is a live buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn buf_free_callbacks(b: *mut c_void) {
    unsafe { reovim_update_free(b, H) }
}
/// # Safety
/// b is a live buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn buf_updates_unload(b: *mut c_void, reload: bool) {
    unsafe { reovim_update_unload(b, reload, H) }
}
/// # Safety
/// b is a live buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn buf_updates_send_changes(
    b: *mut c_void,
    line: i32,
    added: i64,
    removed: i64,
) {
    unsafe { reovim_update_changes(b, line, added, removed, H) }
}
/// # Safety
/// b is a live buffer.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn buf_updates_send_splice(
    b: *mut c_void,
    row: i32,
    col: i32,
    byte: isize,
    old_row: i32,
    old_col: i32,
    old_byte: isize,
    new_row: i32,
    new_col: i32,
    new_byte: isize,
) {
    unsafe {
        reovim_update_splice(
            b, row, col, byte, old_row, old_col, old_byte, new_row, new_col, new_byte, H,
        )
    }
}
/// # Safety
/// b is a live buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn buf_updates_changedtick(b: *mut c_void) {
    unsafe { reovim_update_tick(b, H) }
}
/// # Safety
/// b is a live buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn buf_updates_changedtick_single(b: *mut c_void, channel: u64) {
    unsafe { reovim_update_single_tick(b, channel, H) }
}
/// # Safety
/// cb holds Lua references owned by the caller.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn buffer_update_callbacks_free(cb: Callbacks) {
    unsafe { reovim_update_free_callback(cb, H) }
}
