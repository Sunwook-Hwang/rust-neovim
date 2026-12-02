//! Buffer notification membership, argument assembly and callback compaction.
//! Native buffers/arenas own the POD state; no Rust destructors cross Lua calls.
use super::memline::{Host as MemlineHost, Lines, reovim_ml_flush_deleted};
use crate::script::lua_abi::reovim_lua_runtime_host;
use crate::script::{
    BufUpdateEvent, NativeEvent, NativeRef, Object, ScriptEngine, api_object, native,
};
pub use crate::value::abi_types::UpdateCallbacks as Callbacks;
use crate::{
    allocation::{self, AllocationHost, Arena},
    decoration::{ApiArray, ApiData, ApiObject},
    script::lua_abi::RuntimeHost,
    upcalls as executor,
    value::{Value, mbyte::Position, window::WindowHost},
};
use core::{ffi::c_void, mem, ptr};
pub use reovim_base::Vector;
// offsetof(buf_T, update_channels / update_callbacks / handle / update_need_codepoints).
const B_UPDATE_CHANNELS: usize = 12656;
const B_UPDATE_CALLBACKS: usize = 12680;
const B_HANDLE: usize = 0;
const B_UPDATE_NEED_POINTS: usize = 12704;

#[repr(C)]
pub struct UpdateHost(pub u8);

impl UpdateHost {
    #[inline(always)]
    pub(crate) fn memline(&self) -> *const MemlineHost {
        &raw const super::memline::native::REOVIM_MEMLINE_HOST.0
    }
    #[inline(always)]
    pub(crate) fn window(&self) -> *const WindowHost {
        (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST).cast()
    }
    #[inline(always)]
    pub(crate) fn allocation(&self) -> *const AllocationHost {
        &raw const crate::foundations::memory_retired::reovim_allocation_host
    }
    #[inline(always)]
    pub(crate) fn lua(&self) -> *const RuntimeHost {
        &raw const reovim_lua_runtime_host
    }
    #[inline(always)]
    pub(crate) fn preview(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::cmdpreview).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn textlock(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::textlock).cast::<i32>()
    }
}
unsafe fn field<T>(b: *mut c_void, o: usize) -> *mut T {
    unsafe { b.cast::<u8>().add(o).cast() }
}
unsafe fn channels(b: *mut c_void, _h: &UpdateHost) -> *mut Vector<u64> {
    unsafe { field(b, B_UPDATE_CHANNELS) }
}
unsafe fn callbacks(b: *mut c_void, _h: &UpdateHost) -> *mut Vector<Callbacks> {
    unsafe { field(b, B_UPDATE_CALLBACKS) }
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
                h.allocation(),
            )
            .cast();
        }
        (*v).items.add((*v).size).write(value);
        (*v).size += 1;
    }
}
unsafe fn destroy<T>(v: *mut Vector<T>, h: &UpdateHost) {
    unsafe {
        allocation::reovim_xfree((*v).items.cast(), h.allocation());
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
unsafe fn handle(b: *mut c_void, _h: &UpdateHost) -> ApiObject {
    unsafe { number(8, i64::from(*field::<i32>(b, B_HANDLE))) }
}
unsafe fn tick(b: *mut c_void, _h: &UpdateHost) -> ApiObject {
    unsafe {
        number(
            2,
            (*field::<Value>(b, crate::value::window::BUFFER_TICK_VALUE))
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
/// Call one listener ref under textlock, restoring the cursor afterwards. `native`
/// builds the typed event for native listeners. Returns whether the listener asked to
/// detach (a truthy result, or a native panic).
unsafe fn listener_call(
    cb: &Callbacks,
    reference: i32,
    name: &core::ffi::CStr,
    array: ApiArray,
    mode: i32,
    native_event: impl FnOnce() -> BufUpdateEvent,
    h: &UpdateHost,
) -> bool {
    unsafe {
        let w = &*h.window();
        let saved = *field::<Position>(*w.current_win(), w.win_cursor());
        *h.textlock() += 1;
        let detach = match cb.engine {
            ScriptEngine::Lua => {
                let result = executor::reovim_lua_call_ref(
                    reference,
                    name.as_ptr().cast(),
                    array,
                    mode,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    h.lua(),
                );
                result.kind == 1 && result.data.boolean
            }
            ScriptEngine::Native => {
                native::call(NativeRef(reference), &NativeEvent::Buf(&native_event())).detaches()
            }
            ScriptEngine::Steel => {
                // Same positional arguments as Lua: the event name, then the values.
                let mut args = Vec::with_capacity(array.size + 1);
                args.push(Object::Str(name.to_string_lossy().into_owned()));
                args.extend(api_object::api_array(array));
                // The return value is never converted (a pair or box would fail to convert
                // and raise into the edit); only an explicit `#t` detaches.
                let detach;
                #[cfg(feature = "steel")]
                {
                    detach = if mode == 0 {
                        crate::script::steel_hooks::call_ref_discard(reference, &args);
                        false
                    } else {
                        crate::script::steel_hooks::call_ref_detaches(reference, &args)
                    };
                }
                #[cfg(not(feature = "steel"))]
                {
                    let _ = (mode, args);
                    detach = false;
                }
                detach
            }
        };
        *h.textlock() -= 1;
        field::<Position>(*w.current_win(), w.win_cursor()).write(saved);
        detach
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
                h.allocation(),
            )
            .cast();
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_buffer_collect_native(
                b,
                n,
                line,
                0,
                true,
                &mut data,
                ptr::null_mut(),
                arena,
            );
        }
        data
    }
}
unsafe fn free_arena(arena: *mut Arena, h: &UpdateHost) {
    unsafe {
        let memory = allocation::reovim_arena_finish(arena, h.allocation());
        allocation::reovim_arena_mem_free(memory, h.allocation());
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
            match cb.engine {
                ScriptEngine::Lua => executor::reovim_lua_free_ref(reference, h.lua()),
                engine if reference != -2 => crate::script::free_ref(engine, reference),
                _ => {}
            }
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
        rpc_send_event(
            channel,
            c"nvim_buf_detach_event".as_ptr().cast(),
            args(&mut items),
        );
    }
}
/// # Safety
/// Buffer owns update channels; duplicate matches are all removed before detach notification.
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
        rpc_send_event(
            channel,
            c"nvim_buf_changedtick_event".as_ptr().cast(),
            args(&mut items),
        );
    }
}
/// # Safety
/// Live loaded buffer owns callback/channel membership; event callbacks obey Native buffer lifetime contracts.
pub unsafe extern "C-unwind" fn reovim_update_register(
    b: *mut c_void,
    channel: u64,
    cb: Callbacks,
    send: bool,
    host: *const UpdateHost,
) -> bool {
    unsafe {
        let h = &*host;
        let l = field::<Lines>(b, super::memline::LINES_OFFSET);
        if (*l).file.is_null() {
            return false;
        }
        if channel == (1u64 << 63) + 1 {
            push(callbacks(b, h), cb, h);
            if cb.utf_sizes {
                *field::<bool>(b, B_UPDATE_NEED_POINTS) = true;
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
            rpc_send_event(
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
                let buf = *field::<i32>(b, B_HANDLE);
                // Upstream ignores the result of on_reload/on_detach.
                listener_call(
                    &cb,
                    reference,
                    if keep { c"reload" } else { c"detach" },
                    args(&mut items),
                    0,
                    || {
                        if keep {
                            BufUpdateEvent::Reload { buf }
                        } else {
                            BufUpdateEvent::Detach { buf }
                        }
                    },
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
            if reference != -2 && (MODE == 2 || cb.preview || !*h.preview()) {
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
                let buf = *field::<i32>(b, B_HANDLE);
                let tick_value = (*field::<Value>(b, crate::value::window::BUFFER_TICK_VALUE))
                    .data
                    .number;
                let event = || match MODE {
                    0 => BufUpdateEvent::Lines {
                        buf,
                        changedtick: send_tick.then_some(tick_value),
                        first: values[0],
                        last_old: values[1],
                        last_new: values[2],
                        byte_count: values[3],
                        deleted_codepoints: cb.utf_sizes.then(|| values[4]),
                        deleted_codeunits: cb.utf_sizes.then(|| values[5]),
                    },
                    1 => BufUpdateEvent::Bytes {
                        buf,
                        changedtick: tick_value,
                        start_row: values[0],
                        start_col: values[1],
                        start_byte: values[2],
                        old_end_row: values[3],
                        old_end_col: values[4],
                        old_end_byte: values[5],
                        new_end_row: values[6],
                        new_end_col: values[7],
                        new_end_byte: values[8],
                    },
                    _ => BufUpdateEvent::ChangedTick {
                        buf,
                        changedtick: tick_value,
                    },
                };
                let detach = listener_call(
                    &cb,
                    reference,
                    match MODE {
                        0 => c"lines",
                        1 => c"bytes",
                        _ => c"changedtick",
                    },
                    array,
                    1,
                    event,
                    h,
                );
                if detach {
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
        let bytes = reovim_ml_flush_deleted(b, &mut points, &mut units, h.memline());
        if !reovim_updates_active(b, h) {
            return;
        }
        let send_tick = !(*h.preview() && b == *(*h.memline()).current());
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
            if !rpc_send_event(
                channel,
                c"nvim_buf_lines_event".as_ptr().cast(),
                args(&mut items),
            ) {
                bad = channel;
            }
            i += 1;
        }
        if bad != 0 {
            dead_channel(bad);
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
        let t0 = crate::key_trace::enter_stage();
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
        crate::key_trace::record_on_bytes(t0);
    }
}
/// # Safety
/// Callback/channel vectors and changedtick remain live through each event; sizes are reloaded after calls.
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
/// Attach a Steel or native listener to buffer handle `buf`, like
/// `nvim_buf_attach(buf, false, {on_lines = ..})` from Lua. The buffer takes over the
/// refs in `cb` on success; they are released when attaching fails (invalid or
/// unloaded buffer), which returns `false`.
pub(crate) fn attach_listener(buf: i32, cb: Callbacks) -> bool {
    let mut e = crate::decoration::ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: the lookup returns a live buffer or null with `e` set; registration only
    // stores `cb` in that buffer's callback vector.
    unsafe {
        let b = crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_find_buffer_by_handle(
            buf,
            (&raw mut e).cast(),
        );
        if e.kind != -1 {
            crate::upcalls_l6_api::reovim_upcall_l6a_api_clear_error((&raw mut e).cast());
        }
        let attached = !b.is_null() && reovim_update_register(b, (1u64 << 63) + 1, cb, false, H);
        if !attached {
            reovim_update_free_callback(cb, H);
        }
        attached
    }
}

unsafe impl Sync for UpdateHost {}
/// Every value equals the retired C initializer (checked by
/// `tests/storage_retired_memfile_updates_verify.py`).
#[allow(non_upper_case_globals)]
pub static reovim_storage_update_host: UpdateHost = UpdateHost(0);
const H: *const UpdateHost = &raw const reovim_storage_update_host;
/// # Safety
/// Same contract as the retired buffer_updates.c entry points below.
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
pub unsafe extern "C" fn buf_updates_active(b: *mut c_void) -> bool {
    unsafe { reovim_updates_active(b, H) }
}
/// # Safety
/// b is a live buffer.
pub unsafe extern "C-unwind" fn buf_updates_send_end(b: *mut c_void, channel: u64) {
    unsafe { reovim_update_end(b, channel, H) }
}
/// # Safety
/// b is a live buffer.
pub unsafe extern "C-unwind" fn buf_updates_unregister(b: *mut c_void, channel: u64) {
    unsafe { reovim_update_unregister(b, channel, H) }
}
/// # Safety
/// b is a live buffer.
pub unsafe extern "C-unwind" fn buf_free_callbacks(b: *mut c_void) {
    unsafe { reovim_update_free(b, H) }
}
/// # Safety
/// b is a live buffer.
pub unsafe extern "C-unwind" fn buf_updates_unload(b: *mut c_void, reload: bool) {
    unsafe { reovim_update_unload(b, reload, H) }
}
/// # Safety
/// b is a live buffer.
pub unsafe extern "C-unwind" fn buf_updates_send_changes(
    b: *mut c_void,
    line: i32,
    added: i64,
    removed: i64,
) {
    let t0 = crate::key_trace::enter_stage();
    unsafe { reovim_update_changes(b, line, added, removed, H) };
    crate::key_trace::record_on_bytes(t0);
}
/// # Safety
/// b is a live buffer.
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
pub unsafe extern "C-unwind" fn buf_updates_changedtick(b: *mut c_void) {
    unsafe { reovim_update_tick(b, H) }
}
/// # Safety
/// b is a live buffer.
pub unsafe extern "C-unwind" fn buf_updates_changedtick_single(b: *mut c_void, channel: u64) {
    unsafe { reovim_update_single_tick(b, channel, H) }
}
/// # Safety
/// cb holds Lua references owned by the caller.
pub unsafe extern "C-unwind" fn buffer_update_callbacks_free(cb: Callbacks) {
    unsafe { reovim_update_free_callback(cb, H) }
}
