//! Buffer notification membership, argument assembly and callback compaction.
//! Native buffers/arenas own the POD state; no Rust destructors cross Lua calls.
use crate::script::{
    BufUpdateEvent, NativeEvent, NativeRef, ScriptEngine,
    api_object::{ApiArena, boolean, integer},
    native,
};
pub use crate::value::abi_types::UpdateCallbacks as Callbacks;
use crate::{
    allocation,
    decoration::{ApiArray, ApiData, ApiObject},
    upcalls as executor,
};
use core::{cell::RefCell, ffi::c_void, mem, ptr};
pub use reovim_base::Vector;
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, buf, win};
use std::collections::HashMap;

const NATIVE_LISTENER_CHANNEL: u64 = (1u64 << 63) + 1;

#[derive(Clone, Copy, PartialEq, Eq)]
enum NotifyMode {
    Lines,
    Bytes,
    ChangedTick,
}

#[derive(Default)]
struct BufferUpdates {
    channels: Vec<u64>,
    callbacks: Vec<Callbacks>,
}

std::thread_local! {
    static BUFFER_UPDATES: RefCell<HashMap<usize, BufferUpdates>> = RefCell::new(HashMap::new());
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

fn should_fire_callback(
    mode: NotifyMode,
    reference: i32,
    cb_preview: bool,
    in_preview: bool,
) -> bool {
    reference != -2 && (mode == NotifyMode::ChangedTick || cb_preview || !in_preview)
}

#[inline(always)]
fn textlock() -> *mut i32 {
    crate::startup::globals_retired::textlock
        .get()
        .cast::<i32>()
}

#[inline(always)]
fn is_preview() -> bool {
    let preview = crate::startup::globals_retired::cmdpreview
        .get()
        .cast_const()
        .cast::<bool>();
    // SAFETY: `cmdpreview` is an initialized main-thread global boolean.
    unsafe { *preview }
}

fn mutate_updates<R>(
    buf: &mut LiveBufferMut<'_>,
    create: bool,
    f: impl FnOnce(&mut BufferUpdates) -> R,
) -> Option<R> {
    let key = buf.as_ptr() as usize;
    let ch_zero = buf.read(buf::UPDATE_CHANNELS_SIZE) == 0;
    let cb_zero = buf.read(buf::UPDATE_CALLBACKS_SIZE) == 0;
    let out = BUFFER_UPDATES.with_borrow_mut(|map| {
        let entry = if create {
            map.entry(key).or_default()
        } else {
            map.get_mut(&key)?
        };
        // Discard stale entries if the native `buf_T` vector sizes were externally reset to zero.
        if ch_zero && !entry.channels.is_empty() {
            entry.channels.clear();
        }
        if cb_zero && !entry.callbacks.is_empty() {
            entry.callbacks.clear();
        }
        let res = f(entry);
        let counts = (entry.channels.len(), entry.callbacks.len());
        if counts == (0, 0) {
            map.remove(&key);
        }
        Some((res, counts))
    });
    let (res, (ch_len, cb_len)) = out?;
    buf.write(buf::UPDATE_CHANNELS_SIZE, ch_len);
    buf.write(buf::UPDATE_CALLBACKS_SIZE, cb_len);
    Some(res)
}

fn get_channel(buf: LiveBuffer<'_>, idx: usize) -> Option<u64> {
    if buf.read(buf::UPDATE_CHANNELS_SIZE) == 0 {
        return None;
    }
    let key = buf.as_ptr() as usize;
    BUFFER_UPDATES.with_borrow(|map| map.get(&key).and_then(|e| e.channels.get(idx).copied()))
}

fn get_callback(buf: LiveBuffer<'_>, idx: usize) -> Option<Callbacks> {
    if buf.read(buf::UPDATE_CALLBACKS_SIZE) == 0 {
        return None;
    }
    let key = buf.as_ptr() as usize;
    BUFFER_UPDATES.with_borrow(|map| map.get(&key).and_then(|e| e.callbacks.get(idx).copied()))
}

fn nil() -> ApiObject {
    ApiObject {
        kind: 0,
        data: ApiData { integer: 0 },
    }
}
#[inline(always)]
fn api_handle(b: LiveBuffer<'_>) -> ApiObject {
    ApiObject {
        kind: 8,
        data: ApiData {
            integer: i64::from(b.number()),
        },
    }
}
#[inline(always)]
fn api_tick(b: LiveBuffer<'_>) -> ApiObject {
    integer(b.changedtick())
}
fn args(items: &mut [ApiObject]) -> ApiArray {
    ApiArray {
        size: items.len(),
        capacity: items.len(),
        items: items.as_mut_ptr(),
    }
}
/// Builds the typed native [`BufUpdateEvent`] for `notify`.
fn build_notify_event(
    mode: NotifyMode,
    buf: i32,
    tick_value: i64,
    values: &[i64],
    send_tick: bool,
    utf_sizes: bool,
) -> BufUpdateEvent {
    match mode {
        NotifyMode::Lines => BufUpdateEvent::Lines {
            buf,
            changedtick: send_tick.then_some(tick_value),
            first: values[0],
            last_old: values[1],
            last_new: values[2],
            byte_count: values[3],
            deleted_codepoints: utf_sizes.then(|| values[4]),
            deleted_codeunits: utf_sizes.then(|| values[5]),
        },
        NotifyMode::Bytes => BufUpdateEvent::Bytes {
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
        NotifyMode::ChangedTick => BufUpdateEvent::ChangedTick {
            buf,
            changedtick: tick_value,
        },
    }
}

struct CursorGuard(Option<reovim_base::Position>);

impl CursorGuard {
    fn save() -> Self {
        Self(crate::value::window::host::curwin_live().map(|w| w.read(win::CURSOR)))
    }
}

impl Drop for CursorGuard {
    fn drop(&mut self) {
        if let (Some(saved), Some(mut after_win)) =
            (self.0, crate::value::window::host::curwin_live_mut())
        {
            after_win.write(win::CURSOR, saved);
        }
    }
}

struct TextlockGuard;

impl TextlockGuard {
    fn enter() -> Self {
        // SAFETY: `textlock` is an initialized main-thread counter.
        unsafe { *textlock() += 1 };
        Self
    }
}

impl Drop for TextlockGuard {
    fn drop(&mut self) {
        // SAFETY: Balances `TextlockGuard::enter` on the main thread.
        unsafe { *textlock() -= 1 };
    }
}

/// Call one listener ref under textlock, restoring the cursor afterwards. `native_event`
/// builds the typed event for native listeners. Returns whether the listener asked to
/// detach (a truthy result, or a native panic).
fn listener_call(
    cb: &Callbacks,
    reference: i32,
    name: &core::ffi::CStr,
    array: ApiArray,
    mode: i32,
    native_event: impl FnOnce() -> BufUpdateEvent,
) -> bool {
    let _cursor_guard = CursorGuard::save();
    let _textlock_guard = TextlockGuard::enter();
    match cb.engine {
        ScriptEngine::Lua => {
            // SAFETY: Called on the main thread under textlock with a valid Lua callback ref and C string name; `data.boolean` is active when `kind == 1`.
            unsafe {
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
        }
        ScriptEngine::Native => {
            native::call(NativeRef(reference), &NativeEvent::Buf(&native_event())).detaches()
        }
    }
}
fn send_rpc_event(channel: u64, name: &core::ffi::CStr, items: &mut [ApiObject]) -> bool {
    // SAFETY: `name` is a static NUL-terminated C string and `items` outlives the synchronous call.
    unsafe { rpc_send_event(channel, name.as_ptr().cast(), args(items)) }
}

fn collect(b: LiveBuffer<'_>, n: usize, line: i32, arena: &mut ApiArena) -> ApiArray {
    let mut data = ApiArray {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    };
    if n != 0 {
        data.capacity = n;
        let arena_ptr = arena.as_mut_ptr();
        // SAFETY: `b` is a live `buf_T` and `arena_ptr` points to an exclusively borrowed `Arena`.
        unsafe {
            data.items =
                allocation::reovim_arena_alloc(arena_ptr, n * mem::size_of::<ApiObject>(), true)
                    .cast();
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_buffer_collect_native(
                b.as_ptr(),
                n,
                line,
                0,
                true,
                &mut data,
                ptr::null_mut(),
                arena_ptr,
            );
        }
    }
    data
}

fn free_callback(cb: Callbacks) {
    for reference in [cb.lines, cb.bytes, cb.tick, cb.reload, cb.detach] {
        if cb.engine == ScriptEngine::Lua || reference != -2 {
            crate::script::free_ref(cb.engine, reference);
        }
    }
}

/// # Safety
/// Callback references belong to Native's Lua reference table and are released in original field order.
pub unsafe extern "C-unwind" fn reovim_update_free_callback(cb: Callbacks) {
    free_callback(cb);
}
/// Checks whether `b` has any registered update channels or callbacks in pure Safe Rust.
#[inline]
pub fn updates_active_live(b: LiveBuffer<'_>) -> bool {
    b.updates_active()
}
/// # Safety
/// Buffer update vectors are initialized and live.
pub unsafe extern "C" fn reovim_updates_active(b: *mut c_void) -> bool {
    // SAFETY: Caller guarantees `b` is null or a live `buf_T`.
    unsafe { LiveBuffer::from_raw(b) }.is_some_and(updates_active_live)
}

fn send_end_live(buf: LiveBuffer<'_>, channel: u64) {
    let mut items = [api_handle(buf)];
    send_rpc_event(channel, c"nvim_buf_detach_event", &mut items);
}

/// # Safety
/// Buffer handle and RPC channel are live for synchronous argument consumption.
pub unsafe extern "C-unwind" fn reovim_update_end(b: *mut c_void, channel: u64) {
    // SAFETY: Caller guarantees `b` is null or a live `buf_T`.
    if let Some(buf) = unsafe { LiveBuffer::from_raw(b) } {
        send_end_live(buf, channel);
    }
}

fn unregister_live(buf: &mut LiveBufferMut<'_>, channel: u64) {
    if buf.read(buf::UPDATE_CHANNELS_SIZE) == 0 {
        return;
    }
    let found = mutate_updates(buf, false, |entry| {
        let found = compact_channel_slice(&mut entry.channels, channel);
        entry.channels.truncate(entry.channels.len() - found);
        found
    })
    .unwrap_or(0);
    if found != 0 {
        send_end_live(buf.as_ref(), channel);
    }
}

/// # Safety
/// Buffer owns update channels; duplicate matches are all removed before detach notification.
pub unsafe extern "C-unwind" fn reovim_update_unregister(b: *mut c_void, channel: u64) {
    // SAFETY: Caller guarantees `b` is null or a live writable `buf_T` owning its channel vector.
    if let Some(mut buf) = unsafe { LiveBufferMut::from_raw(b) } {
        unregister_live(&mut buf, channel);
    }
}

fn free_live(buf: &mut LiveBufferMut<'_>) {
    let key = buf.as_ptr() as usize;
    let removed = BUFFER_UPDATES.with_borrow_mut(|map| map.remove(&key));
    buf.write(buf::UPDATE_CHANNELS_SIZE, 0);
    buf.write(buf::UPDATE_CALLBACKS_SIZE, 0);
    if let Some(updates) = removed {
        for cb in updates.callbacks {
            free_callback(cb);
        }
    }
}

/// # Safety
/// Native buffer owns its vectors and Lua refs; vector sizes are reacquired after each reference release.
pub unsafe extern "C-unwind" fn reovim_update_free(b: *mut c_void) {
    // SAFETY: Caller guarantees `b` is null or a live writable `buf_T` being torn down on the main thread.
    if let Some(mut buf) = unsafe { LiveBufferMut::from_raw(b) } {
        free_live(&mut buf);
    }
}

fn single_tick_live(buf: LiveBuffer<'_>, channel: u64) {
    let mut items = [api_handle(buf), api_tick(buf)];
    send_rpc_event(channel, c"nvim_buf_changedtick_event", &mut items);
}

/// # Safety
/// RPC event arguments are consumed before returning; no dead-channel compaction occurs in this event.
pub unsafe extern "C-unwind" fn reovim_update_single_tick(b: *mut c_void, channel: u64) {
    // SAFETY: Caller guarantees `b` is null or a live `buf_T`.
    if let Some(buf) = unsafe { LiveBuffer::from_raw(b) } {
        single_tick_live(buf, channel);
    }
}

fn register_live(buf: &mut LiveBufferMut<'_>, channel: u64, cb: Callbacks, send: bool) -> bool {
    if !buf.as_ref().is_loaded() {
        return false;
    }
    if channel == NATIVE_LISTENER_CHANNEL {
        mutate_updates(buf, true, |entry| entry.callbacks.push(cb));
        if cb.utf_sizes {
            buf.write(buf::UPDATE_NEED_CODEPOINTS, true);
        }
        return true;
    }
    let already_registered = mutate_updates(buf, true, |entry| {
        if entry.channels.contains(&channel) {
            true
        } else {
            entry.channels.push(channel);
            false
        }
    })
    .unwrap_or(false);
    if already_registered {
        return true;
    }
    if send {
        let mut arena = ApiArena::new();
        let n = usize::try_from(buf.as_ref().line_count()).unwrap_or(0);
        let data = collect(buf.as_ref(), n, 1, &mut arena);
        let mut items = [
            api_handle(buf.as_ref()),
            api_tick(buf.as_ref()),
            integer(0),
            integer(-1),
            ApiObject {
                kind: 5,
                data: ApiData { array: data },
            },
            boolean(false),
        ];
        send_rpc_event(channel, c"nvim_buf_lines_event", &mut items);
    } else {
        single_tick_live(buf.as_ref(), channel);
    }
    true
}

/// # Safety
/// Live loaded buffer owns callback/channel membership; event callbacks obey Native buffer lifetime contracts.
pub unsafe extern "C-unwind" fn reovim_update_register(
    b: *mut c_void,
    channel: u64,
    cb: Callbacks,
    send: bool,
) -> bool {
    // SAFETY: Caller guarantees `b` is null or a live writable `buf_T` on the main thread.
    unsafe { LiveBufferMut::from_raw(b) }
        .is_some_and(|mut buf| register_live(&mut buf, channel, cb, send))
}

fn unload_live(buf: &mut LiveBufferMut<'_>, reload: bool) {
    let mut ch_idx = 0;
    while let Some(channel) = get_channel(buf.as_ref(), ch_idx) {
        send_end_live(buf.as_ref(), channel);
        ch_idx += 1;
    }
    if ch_idx != 0 {
        mutate_updates(buf, false, |entry| entry.channels.clear());
    }
    let mut j = 0;
    let mut i = 0;
    while let Some(cb) = get_callback(buf.as_ref(), i) {
        let (keep, reference) = if reload && cb.reload != -2 {
            (true, cb.reload)
        } else {
            (false, cb.detach)
        };
        if reference != -2 {
            let mut items = [api_handle(buf.as_ref())];
            let buf_handle = buf.as_ref().number();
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
            if i != j {
                mutate_updates(buf, false, |entry| {
                    if i < entry.callbacks.len() && j < entry.callbacks.len() {
                        entry.callbacks[j] = entry.callbacks[i];
                    }
                });
            }
            j += 1;
        } else {
            free_callback(cb);
        }
        i += 1;
    }
    mutate_updates(buf, false, |entry| entry.callbacks.truncate(j));
}

/// # Safety
/// Buffer survives unload callbacks; compacted items are reloaded after Lua, preserving Native reload selection.
pub unsafe extern "C-unwind" fn reovim_update_unload(b: *mut c_void, reload: bool) {
    // SAFETY: Caller guarantees `b` is null or a live writable `buf_T` surviving unload callbacks.
    if let Some(mut buf) = unsafe { LiveBufferMut::from_raw(b) } {
        unload_live(&mut buf, reload);
    }
}

fn notify(buf: &mut LiveBufferMut<'_>, mode: NotifyMode, values: &[i64], send_tick: bool) {
    let mut j = 0;
    let mut i = 0;
    while let Some(cb) = get_callback(buf.as_ref(), i) {
        let reference = match mode {
            NotifyMode::Lines => cb.lines,
            NotifyMode::Bytes => cb.bytes,
            NotifyMode::ChangedTick => cb.tick,
        };
        let mut keep = true;
        if should_fire_callback(mode, reference, cb.preview, is_preview()) {
            let mut items = [nil(); 11];
            items[0] = api_handle(buf.as_ref());
            items[1] = if mode == NotifyMode::Lines && !send_tick {
                nil()
            } else {
                api_tick(buf.as_ref())
            };
            let size = match mode {
                NotifyMode::Lines => {
                    for k in 0..4 {
                        items[k + 2] = integer(values[k]);
                    }
                    if cb.utf_sizes {
                        items[6] = integer(values[4]);
                        items[7] = integer(values[5]);
                        8
                    } else {
                        6
                    }
                }
                NotifyMode::Bytes => {
                    for k in 0..9 {
                        items[k + 2] = integer(values[k]);
                    }
                    11
                }
                NotifyMode::ChangedTick => 2,
            };
            let mut array = args(&mut items);
            array.size = size;
            array.capacity = if mode == NotifyMode::Lines { 8 } else { size };
            let buf_handle = buf.as_ref().number();
            let tick_value = buf.as_ref().changedtick();
            let event = || {
                build_notify_event(
                    mode,
                    buf_handle,
                    tick_value,
                    values,
                    send_tick,
                    cb.utf_sizes,
                )
            };
            let detach = listener_call(
                &cb,
                reference,
                match mode {
                    NotifyMode::Lines => c"lines",
                    NotifyMode::Bytes => c"bytes",
                    NotifyMode::ChangedTick => c"changedtick",
                },
                array,
                1,
                event,
            );
            if detach {
                free_callback(cb);
                keep = false;
            }
        }
        if keep {
            if i != j {
                mutate_updates(buf, false, |entry| {
                    if i < entry.callbacks.len() && j < entry.callbacks.len() {
                        entry.callbacks[j] = entry.callbacks[i];
                    }
                });
            }
            j += 1;
        }
        i += 1;
    }
    mutate_updates(buf, false, |entry| entry.callbacks.truncate(j));
}

fn flush_deleted(buf: &mut LiveBufferMut<'_>) -> (usize, usize, usize) {
    let bytes = buf.read(buf::DELETED_BYTES);
    let points = buf.read(buf::DELETED_CODEPOINTS);
    let units = buf.read(buf::DELETED_CODEUNITS);
    buf.write(buf::DELETED_BYTES, 0);
    buf.write(buf::DELETED_CODEPOINTS, 0);
    buf.write(buf::DELETED_CODEUNITS, 0);
    (bytes, points, units)
}

fn changes_live(buf: &mut LiveBufferMut<'_>, line: i32, added: i64, removed: i64) {
    let (bytes, points, units) = flush_deleted(buf);
    if !buf.as_ref().updates_active() {
        return;
    }
    let is_curbuf =
        crate::value::window::host::curbuf_live().is_some_and(|cur| cur.as_ptr() == buf.as_ptr());
    let send_tick = !(is_preview() && is_curbuf);
    let mut bad = 0u64;
    let mut arena = ApiArena::new();
    let data = if added > 0 && buf.read(buf::UPDATE_CHANNELS_SIZE) != 0 {
        collect(
            buf.as_ref(),
            usize::try_from(added).unwrap_or(0),
            line,
            &mut arena,
        )
    } else {
        ApiArray {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        }
    };
    let mut i = 0;
    while let Some(channel) = get_channel(buf.as_ref(), i) {
        let mut items = [
            api_handle(buf.as_ref()),
            if send_tick {
                api_tick(buf.as_ref())
            } else {
                nil()
            },
            integer(i64::from(line - 1)),
            integer(i64::from(line - 1) + removed),
            ApiObject {
                kind: 5,
                data: ApiData { array: data },
            },
            boolean(false),
        ];
        if !send_rpc_event(channel, c"nvim_buf_lines_event", &mut items) {
            bad = channel;
        }
        i += 1;
    }
    if bad != 0 {
        dead_channel(bad);
        unregister_live(buf, bad);
    }
    drop(arena);
    notify(
        buf,
        NotifyMode::Lines,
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

/// # Safety
/// Buffer update/deletion counters and channel/arena lifetimes obey Native's ordered event contract.
pub unsafe extern "C-unwind" fn reovim_update_changes(
    b: *mut c_void,
    line: i32,
    added: i64,
    removed: i64,
) {
    // SAFETY: Caller guarantees `b` is null or a live writable `buf_T` on the main thread.
    if let Some(mut buf) = unsafe { LiveBufferMut::from_raw(b) } {
        changes_live(&mut buf, line, added, removed);
    }
}
/// Counts splices announced to on_bytes callbacks. Those callbacks see the new text before
/// changedtick is bumped, so caches of buffer text key on this as well as on changedtick.
pub static SPLICE_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn splice_live(buf: &mut LiveBufferMut<'_>, coords: [i64; 9]) {
    // Empty splices do not inspect callbacks or channel state.
    if (coords[5] == 0 && coords[8] == 0) || !buf.as_ref().updates_active() {
        return;
    }
    SPLICE_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let t0 = crate::key_trace::enter_stage();
    notify(buf, NotifyMode::Bytes, &coords, true);
    crate::key_trace::record_on_bytes(t0);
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
) {
    // SAFETY: Caller guarantees `b` is null or a live writable `buf_T` surviving callbacks.
    if let Some(mut buf) = unsafe { LiveBufferMut::from_raw(b) } {
        splice_live(
            &mut buf,
            [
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
        );
    }
}

fn tick_live(buf: &mut LiveBufferMut<'_>) {
    let mut i = 0;
    while let Some(channel) = get_channel(buf.as_ref(), i) {
        single_tick_live(buf.as_ref(), channel);
        i += 1;
    }
    notify(buf, NotifyMode::ChangedTick, &[], true);
}

/// # Safety
/// Callback/channel vectors and changedtick remain live through each event; sizes are reloaded after calls.
pub unsafe extern "C-unwind" fn reovim_update_tick(b: *mut c_void) {
    // SAFETY: Caller guarantees `b` is null or a live writable `buf_T`.
    if let Some(mut buf) = unsafe { LiveBufferMut::from_raw(b) } {
        tick_live(&mut buf);
    }
}

use crate::event::rpc_channel::retired::rpc_send_event;
fn dead_channel(channel: u64) {
    // ELOG(...) of the retired reovim_update_dead_channel (LOGLVL_ERR == 4).
    // SAFETY: Logs static function name and formatted channel ID via main-thread logger.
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
    let live = if buf == 0 {
        crate::value::window::host::curbuf_live_mut()
    } else {
        let mut e = crate::decoration::ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        // SAFETY: the lookup returns a live buffer or null with `e` set; any error is cleared immediately.
        unsafe {
            let b = crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_find_buffer_by_handle(
                buf,
                (&raw mut e).cast(),
            );
            if e.kind != -1 {
                crate::upcalls_l6_api::reovim_upcall_l6a_api_clear_error((&raw mut e).cast());
            }
            LiveBufferMut::from_raw(b)
        }
    };
    let attached =
        live.is_some_and(|mut live| register_live(&mut live, NATIVE_LISTENER_CHANNEL, cb, false));
    if !attached {
        free_callback(cb);
    }
    attached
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
    // SAFETY: Caller guarantees `b` is null or a live writable `buf_T`.
    if let Some(mut buf) = unsafe { LiveBufferMut::from_raw(b) } {
        changes_live(&mut buf, line, added, removed);
    }
    crate::key_trace::record_on_bytes(t0);
}

#[cfg(test)]
mod tests {
    use super::{
        BufUpdateEvent, NotifyMode, build_notify_event, compact_channel_slice, should_fire_callback,
    };

    #[test]
    fn build_notify_event_populates_lines_bytes_and_tick_variants() {
        let lines_utf = build_notify_event(
            NotifyMode::Lines,
            7,
            42,
            &[1, 3, 5, 120, 10, 12],
            true,
            true,
        );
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

        let lines_no_tick = build_notify_event(
            NotifyMode::Lines,
            7,
            42,
            &[1, 3, 5, 120, 10, 12],
            false,
            false,
        );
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

        let bytes = build_notify_event(
            NotifyMode::Bytes,
            3,
            9,
            &[1, 2, 3, 4, 5, 6, 7, 8, 9],
            true,
            false,
        );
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

        let tick = build_notify_event(NotifyMode::ChangedTick, 5, 99, &[], true, false);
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
    fn callback_filter_matches_invariants() {
        // Unset reference (-2) never fires
        assert!(!should_fire_callback(NotifyMode::Lines, -2, true, false));
        assert!(!should_fire_callback(
            NotifyMode::ChangedTick,
            -2,
            true,
            true
        ));
        // Preview suppresses lines/bytes unless cb.preview is set; ChangedTick always fires
        assert!(!should_fire_callback(NotifyMode::Lines, 5, false, true));
        assert!(should_fire_callback(NotifyMode::Lines, 5, true, true));
        assert!(should_fire_callback(NotifyMode::Lines, 5, false, false));
        assert!(should_fire_callback(
            NotifyMode::ChangedTick,
            5,
            false,
            true
        ));
    }
}
