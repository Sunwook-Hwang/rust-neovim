//! Buffer notification membership, argument assembly and callback compaction.
//! Native buffers/arenas own the POD state; no Rust destructors cross Lua calls.
use super::memline::reovim_ml_flush_deleted;
use crate::script::{BufUpdateEvent, NativeEvent, NativeRef, ScriptEngine, native};
pub use crate::value::abi_types::UpdateCallbacks as Callbacks;
use crate::{
    allocation::{self, Arena},
    decoration::{ApiArray, ApiData, ApiObject},
    upcalls as executor,
};
use core::{ffi::c_void, mem, ptr, slice};
pub use reovim_base::Vector;
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, buf, win};

fn next_vector_capacity(current: usize) -> usize {
    if current == 0 { 8 } else { current << 1 }
}

/// Removes all occurrences of `target` from `channels` in place and returns the count removed.
fn compact_channel_slice(channels: &mut [u64], target: u64) -> usize {
    let mut write_idx = 0;
    let mut removed = 0;
    for read_idx in 0..channels.len() {
        if channels[read_idx] == target {
            removed += 1;
        } else {
            if read_idx != write_idx {
                channels[write_idx] = channels[read_idx];
            }
            write_idx += 1;
        }
    }
    removed
}

fn should_fire_callback(mode: u8, reference: i32, cb_preview: bool, in_preview: bool) -> bool {
    reference != -2 && (mode == 2 || cb_preview || !in_preview)
}

#[inline(always)]
pub(crate) fn preview() -> *const bool {
    crate::startup::globals_retired::cmdpreview
        .get()
        .cast_const()
        .cast::<bool>()
}
#[inline(always)]
pub(crate) fn textlock() -> *mut i32 {
    crate::startup::globals_retired::textlock
        .get()
        .cast::<i32>()
}

#[inline(always)]
fn channels_ptr(b: LiveBuffer<'_>) -> *mut Vector<u64> {
    b.field_ptr(buf::UPDATE_CHANNELS_SIZE).cast()
}
#[inline(always)]
fn callbacks_ptr(b: LiveBuffer<'_>) -> *mut Vector<Callbacks> {
    b.field_ptr(buf::UPDATE_CALLBACKS_SIZE).cast()
}
unsafe fn push<T: Copy>(v: *mut Vector<T>, value: T) {
    // SAFETY: Caller passes a live exclusively accessible `Vector<T>` on the main thread.
    unsafe {
        if (*v).size == (*v).capacity {
            (*v).capacity = next_vector_capacity((*v).capacity);
            (*v).items =
                allocation::reovim_xrealloc((*v).items.cast(), mem::size_of::<T>() * (*v).capacity)
                    .cast();
        }
        (*v).items.add((*v).size).write(value);
        (*v).size += 1;
    }
}
unsafe fn destroy<T>(v: *mut Vector<T>) {
    // SAFETY: Caller transfers ownership of `v`'s heap buffer on the main thread.
    unsafe {
        allocation::reovim_xfree((*v).items.cast());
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
#[inline(always)]
fn api_handle(b: LiveBuffer<'_>) -> ApiObject {
    number(8, i64::from(b.number()))
}
#[inline(always)]
fn api_tick(b: LiveBuffer<'_>) -> ApiObject {
    number(2, b.changedtick())
}
fn args(items: &mut [ApiObject]) -> ApiArray {
    ApiArray {
        size: items.len(),
        capacity: items.len(),
        items: items.as_mut_ptr(),
    }
}
/// Builds the typed native [`BufUpdateEvent`] for `notify::<MODE>`.
fn build_notify_event<const MODE: u8>(
    buf: i32,
    tick_value: i64,
    values: &[i64],
    send_tick: bool,
    utf_sizes: bool,
) -> BufUpdateEvent {
    match MODE {
        0 => BufUpdateEvent::Lines {
            buf,
            changedtick: send_tick.then_some(tick_value),
            first: values[0],
            last_old: values[1],
            last_new: values[2],
            byte_count: values[3],
            deleted_codepoints: utf_sizes.then(|| values[4]),
            deleted_codeunits: utf_sizes.then(|| values[5]),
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
) -> bool {
    let saved = crate::value::window::host::curwin_live().map(|w| w.read(win::CURSOR));
    // SAFETY: Called on the main thread with a live current window and valid Lua/native callback ref.
    let detach = unsafe {
        *textlock() += 1;
        let detach = match cb.engine {
            ScriptEngine::Lua => {
                let result = executor::reovim_lua_call_ref(
                    reference,
                    name.as_ptr().cast(),
                    array,
                    mode,
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
                result.kind == 1 && result.data.boolean
            }
            ScriptEngine::Native => {
                native::call(NativeRef(reference), &NativeEvent::Buf(&native_event())).detaches()
            }
        };
        *textlock() -= 1;
        detach
    };
    if let (Some(saved), Some(mut after_win)) =
        (saved, crate::value::window::host::curwin_live_mut())
    {
        after_win.write(win::CURSOR, saved);
    }
    detach
}
unsafe fn collect(b: LiveBuffer<'_>, n: usize, line: i32, arena: *mut Arena) -> ApiArray {
    // SAFETY: `b` is a live `buf_T` and `arena` is a valid initialized `Arena`.
    unsafe {
        let mut data = ApiArray {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        if n != 0 {
            data.capacity = n;
            data.items =
                allocation::reovim_arena_alloc(arena, n * mem::size_of::<ApiObject>(), true).cast();
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_buffer_collect_native(
                b.as_ptr(),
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
unsafe fn free_arena(arena: *mut Arena) {
    // SAFETY: `arena` was initialized for this update call and owns its allocated blocks.
    unsafe {
        let memory = allocation::reovim_arena_finish(arena);
        allocation::reovim_arena_mem_free(memory);
    }
}
/// # Safety
/// Callback references belong to Native's Lua reference table and are released in original field order.
pub unsafe extern "C-unwind" fn reovim_update_free_callback(cb: Callbacks) {
    // SAFETY: `cb` owns live Lua/native callback refs released on the main thread.
    unsafe {
        for reference in [cb.lines, cb.bytes, cb.tick, cb.reload, cb.detach] {
            match cb.engine {
                ScriptEngine::Lua => executor::reovim_lua_free_ref(reference),
                engine if reference != -2 => crate::script::free_ref(engine, reference),
                _ => {}
            }
        }
    }
}
/// Checks whether `b` has any registered update channels or callbacks in pure Safe Rust.
#[inline]
pub fn updates_active_live(b: LiveBuffer<'_>) -> bool {
    b.updates_active()
}
/// # Safety
/// Buffer update vectors are initialized and live.
pub unsafe extern "C" fn reovim_updates_active(b: *mut c_void) -> bool {
    // SAFETY: Caller guarantees `b` is a live non-null `buf_T`.
    unsafe { LiveBuffer::from_raw(b) }.is_some_and(updates_active_live)
}
/// # Safety
/// Buffer handle and RPC channel are live for synchronous argument consumption.
pub unsafe extern "C-unwind" fn reovim_update_end(b: *mut c_void, channel: u64) {
    // SAFETY: Caller guarantees `b` is a live non-null `buf_T`.
    unsafe {
        let Some(buf) = LiveBuffer::from_raw(b) else {
            return;
        };
        let mut items = [api_handle(buf)];
        rpc_send_event(
            channel,
            c"nvim_buf_detach_event".as_ptr().cast(),
            args(&mut items),
        );
    }
}
/// # Safety
/// Buffer owns update channels; duplicate matches are all removed before detach notification.
pub unsafe extern "C-unwind" fn reovim_update_unregister(b: *mut c_void, channel: u64) {
    // SAFETY: Caller guarantees `b` is a live non-null `buf_T` owning its channel vector.
    unsafe {
        let Some(buf) = LiveBuffer::from_raw(b) else {
            return;
        };
        let v = channels_ptr(buf);
        let size = (*v).size;
        if size == 0 {
            return;
        }
        let items = slice::from_raw_parts_mut((*v).items, size);
        let found = compact_channel_slice(items, channel);
        if found != 0 {
            (*v).size -= found;
            reovim_update_end(b, channel);
            if found == size {
                destroy(v);
            }
        }
    }
}
/// # Safety
/// Native buffer owns its vectors and Lua refs; vector sizes are reacquired after each reference release.
pub unsafe extern "C-unwind" fn reovim_update_free(b: *mut c_void) {
    // SAFETY: Caller guarantees `b` is a live non-null `buf_T` being torn down on the main thread.
    unsafe {
        let Some(buf) = LiveBuffer::from_raw(b) else {
            return;
        };
        destroy(channels_ptr(buf));
        let v = callbacks_ptr(buf);
        let mut i = 0;
        while i < (*v).size {
            reovim_update_free_callback(*(*v).items.add(i));
            i += 1;
        }
        destroy(v);
    }
}
/// # Safety
/// RPC event arguments are consumed before returning; no dead-channel compaction occurs in this event.
pub unsafe extern "C-unwind" fn reovim_update_single_tick(b: *mut c_void, channel: u64) {
    // SAFETY: Caller guarantees `b` is a live non-null `buf_T`.
    unsafe {
        let Some(buf) = LiveBuffer::from_raw(b) else {
            return;
        };
        let mut items = [api_handle(buf), api_tick(buf)];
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
) -> bool {
    // SAFETY: Caller guarantees `b` is a live non-null `buf_T` on the main thread.
    unsafe {
        let Some(mut buf) = LiveBufferMut::from_raw(b) else {
            return false;
        };
        if !buf.as_ref().is_loaded() {
            return false;
        }
        if channel == (1u64 << 63) + 1 {
            push(callbacks_ptr(buf.as_ref()), cb);
            if cb.utf_sizes {
                buf.write(buf::UPDATE_NEED_CODEPOINTS, true);
            }
            return true;
        }
        let v = channels_ptr(buf.as_ref());
        let size = (*v).size;
        if size > 0 && slice::from_raw_parts((*v).items, size).contains(&channel) {
            return true;
        }
        push(v, channel);
        if send {
            let mut items = [
                api_handle(buf.as_ref()),
                api_tick(buf.as_ref()),
                number(2, 0),
                number(2, -1),
                nil(),
                ApiObject {
                    kind: 1,
                    data: ApiData { boolean: false },
                },
            ];
            let n = buf.as_ref().line_count() as usize;
            let mut arena = Arena {
                block: ptr::null_mut(),
                position: 0,
                size: 0,
            };
            let data = collect(buf.as_ref(), n, 1, &mut arena);
            items[4] = ApiObject {
                kind: 5,
                data: ApiData { array: data },
            };
            rpc_send_event(
                channel,
                c"nvim_buf_lines_event".as_ptr().cast(),
                args(&mut items),
            );
            free_arena(&mut arena);
        } else {
            reovim_update_single_tick(b, channel);
        }
        true
    }
}
/// # Safety
/// Buffer survives unload callbacks; compacted items are reloaded after Lua, preserving Native reload selection.
pub unsafe extern "C-unwind" fn reovim_update_unload(b: *mut c_void, reload: bool) {
    // SAFETY: Caller guarantees `b` is a live non-null `buf_T` surviving unload callbacks.
    unsafe {
        let Some(buf) = LiveBuffer::from_raw(b) else {
            return;
        };
        let v = channels_ptr(buf);
        let size = (*v).size;
        if size != 0 {
            for i in 0..size {
                reovim_update_end(b, *(*v).items.add(i));
            }
            destroy(v);
        }
        let v = callbacks_ptr(buf);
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
                let mut items = [api_handle(buf)];
                let buf_handle = buf.number();
                // Upstream ignores the result of on_reload/on_detach.
                listener_call(
                    &cb,
                    reference,
                    if keep { c"reload" } else { c"detach" },
                    args(&mut items),
                    0,
                    || {
                        if keep {
                            BufUpdateEvent::Reload { buf: buf_handle }
                        } else {
                            BufUpdateEvent::Detach { buf: buf_handle }
                        }
                    },
                );
            }
            if keep {
                *(*v).items.add(j) = *(*v).items.add(i);
                j += 1;
            } else {
                reovim_update_free_callback(cb);
            }
            i += 1;
        }
        (*v).size = j;
        if j == 0 {
            destroy(v);
        }
    }
}
// Const modes specialize payload assembly while sharing the reentrant compaction contract.
unsafe fn notify<const MODE: u8>(b: LiveBuffer<'_>, values: &[i64], send_tick: bool) {
    // SAFETY: Caller guarantees `b` is a live `buf_T` surviving Lua/native callbacks.
    unsafe {
        let v = callbacks_ptr(b);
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
            if should_fire_callback(MODE, reference, cb.preview, *preview()) {
                let mut items = [nil(); 11];
                items[0] = api_handle(b);
                items[1] = if MODE == 0 && !send_tick {
                    nil()
                } else {
                    api_tick(b)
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
                let buf = b.number();
                let tick_value = b.changedtick();
                let event =
                    || build_notify_event::<MODE>(buf, tick_value, values, send_tick, cb.utf_sizes);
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
                );
                if detach {
                    reovim_update_free_callback(cb);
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
) {
    // SAFETY: Caller guarantees `b` is a live non-null `buf_T` on the main thread.
    unsafe {
        let Some(buf) = LiveBuffer::from_raw(b) else {
            return;
        };
        let mut points = 0usize;
        let mut units = 0usize;
        let bytes = reovim_ml_flush_deleted(b, &mut points, &mut units);
        if !buf.updates_active() {
            return;
        }
        let send_tick = !(*preview() && b == *super::memline::current());
        let mut bad = 0u64;
        let mut arena = Arena {
            block: ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let data = if added > 0 && buf.read(buf::UPDATE_CHANNELS_SIZE) != 0 {
            collect(buf, added as usize, line, &mut arena)
        } else {
            ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            }
        };
        let v = channels_ptr(buf);
        let mut i = 0;
        while i < (*v).size {
            let channel = *(*v).items.add(i);
            let mut items = [
                api_handle(buf),
                if send_tick { api_tick(buf) } else { nil() },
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
            reovim_update_unregister(b, bad);
        }
        free_arena(&mut arena);
        notify::<0>(
            buf,
            &[
                i64::from(line - 1),
                i64::from(line - 1) + removed,
                i64::from(line - 1) + added,
                bytes as i64,
                points as i64,
                units as i64,
            ],
            send_tick,
        );
    }
}
/// Counts splices announced to on_bytes callbacks. Those callbacks see the new text before
/// changedtick is bumped, so caches of buffer text key on this as well as on changedtick.
pub static SPLICE_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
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
) {
    // SAFETY: Caller guarantees `b` is a live non-null `buf_T` surviving callbacks.
    unsafe {
        let Some(buf) = LiveBuffer::from_raw(b) else {
            return;
        };
        // Empty splices do not inspect callbacks or channel state.
        if (old_byte == 0 && new_byte == 0) || !buf.updates_active() {
            return;
        }
        SPLICE_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let t0 = crate::key_trace::enter_stage();
        notify::<1>(
            buf,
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
        );
        crate::key_trace::record_on_bytes(t0);
    }
}
/// # Safety
/// Callback/channel vectors and changedtick remain live through each event; sizes are reloaded after calls.
pub unsafe extern "C-unwind" fn reovim_update_tick(b: *mut c_void) {
    // SAFETY: Caller guarantees `b` is a live non-null `buf_T`.
    unsafe {
        let Some(buf) = LiveBuffer::from_raw(b) else {
            return;
        };
        let v = channels_ptr(buf);
        let mut i = 0;
        while i < (*v).size {
            reovim_update_single_tick(b, *(*v).items.add(i));
            i += 1;
        }
        notify::<2>(buf, &[], true);
    }
}

use crate::event::rpc_channel::retired::rpc_send_event;
unsafe extern "C" fn dead_channel(channel: u64) {
    // SAFETY: Logs static function name and formatted channel ID via main-thread logger.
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
/// Attach a native listener to buffer handle `buf`, like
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
        let attached = !b.is_null() && reovim_update_register(b, (1u64 << 63) + 1, cb, false);
        if !attached {
            reovim_update_free_callback(cb);
        }
        attached
    }
}

pub use reovim_update_end as buf_updates_send_end;
pub use reovim_update_free as buf_free_callbacks;
pub use reovim_update_free_callback as buffer_update_callbacks_free;
pub use reovim_update_register as buf_updates_register;
pub use reovim_update_single_tick as buf_updates_changedtick_single;
pub use reovim_update_splice as buf_updates_send_splice;
pub use reovim_update_tick as buf_updates_changedtick;
pub use reovim_update_unload as buf_updates_unload;
pub use reovim_update_unregister as buf_updates_unregister;
pub use reovim_updates_active as buf_updates_active;

/// # Safety
/// b is a live buffer.
pub unsafe extern "C-unwind" fn buf_updates_send_changes(
    b: *mut c_void,
    line: i32,
    added: i64,
    removed: i64,
) {
    let t0 = crate::key_trace::enter_stage();
    // SAFETY: Caller guarantees `b` is a live `buf_T`.
    unsafe { reovim_update_changes(b, line, added, removed) };
    crate::key_trace::record_on_bytes(t0);
}

#[cfg(test)]
mod tests {
    use super::{
        BufUpdateEvent, build_notify_event, compact_channel_slice, next_vector_capacity,
        should_fire_callback,
    };

    #[test]
    fn build_notify_event_populates_lines_bytes_and_tick_variants() {
        let lines_utf = build_notify_event::<0>(7, 42, &[1, 3, 5, 120, 10, 12], true, true);
        assert!(matches!(
            lines_utf,
            BufUpdateEvent::Lines {
                buf: 7,
                changedtick: Some(42),
                first: 1,
                last_old: 3,
                last_new: 5,
                byte_count: 120,
                deleted_codepoints: Some(10),
                deleted_codeunits: Some(12),
            }
        ));

        let lines_no_tick = build_notify_event::<0>(7, 42, &[1, 3, 5, 120, 10, 12], false, false);
        assert!(matches!(
            lines_no_tick,
            BufUpdateEvent::Lines {
                buf: 7,
                changedtick: None,
                deleted_codepoints: None,
                deleted_codeunits: None,
                ..
            }
        ));

        let bytes = build_notify_event::<1>(3, 9, &[1, 2, 3, 4, 5, 6, 7, 8, 9], true, false);
        assert!(matches!(
            bytes,
            BufUpdateEvent::Bytes {
                buf: 3,
                changedtick: 9,
                start_row: 1,
                start_col: 2,
                start_byte: 3,
                old_end_row: 4,
                old_end_col: 5,
                old_end_byte: 6,
                new_end_row: 7,
                new_end_col: 8,
                new_end_byte: 9,
            }
        ));

        let tick = build_notify_event::<2>(5, 99, &[], true, false);
        assert!(matches!(
            tick,
            BufUpdateEvent::ChangedTick {
                buf: 5,
                changedtick: 99,
            }
        ));
    }

    #[test]
    fn compact_channel_slice_removes_all_matches_preserving_order() {
        let mut items = [10u64, 20, 10, 30, 10];
        let removed = compact_channel_slice(&mut items, 10);
        assert_eq!(removed, 3);
        assert_eq!(&items[..items.len() - removed], &[20, 30]);

        let mut none = [1u64, 2, 3];
        assert_eq!(compact_channel_slice(&mut none, 99), 0);
        assert_eq!(none, [1, 2, 3]);
    }

    #[test]
    fn callback_filter_and_capacity_growth_match_invariants() {
        assert_eq!(next_vector_capacity(0), 8);
        assert_eq!(next_vector_capacity(8), 16);
        assert_eq!(next_vector_capacity(16), 32);

        // Unset reference (-2) never fires
        assert!(!should_fire_callback(0, -2, true, false));
        assert!(!should_fire_callback(2, -2, true, true));
        // Preview suppresses lines/bytes unless cb.preview is set; changedtick (mode 2) always fires
        assert!(!should_fire_callback(0, 5, false, true));
        assert!(should_fire_callback(0, 5, true, true));
        assert!(should_fire_callback(0, 5, false, false));
        assert!(should_fire_callback(2, 5, false, true));
    }
}
