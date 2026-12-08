//! OS input buffers and polling keep native stream and event ownership.
#[path = "os_retired.rs"]
pub mod retired;

use core::{
    cell::RefCell,
    ffi::{CStr, c_void},
    ptr,
};
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseClicks {
    pub count: i32,
    pub code: i32,
    pub grid: i32,
    pub column: i32,
    pub row: i32,
    pub time: u64,
}
pub(crate) const CAPACITY: usize = (0xfff * 4) + 6;
pub(crate) const BUFFER_MAPPED_OFFSET: usize = 12496;
pub(crate) const MOUSE_MOVE: i32 = 100;
pub(crate) const INPUT_FLAGS: i32 = 1;

/// Owned OS input byte buffer with safe index-based read/write cursors,
/// replacing the raw `INPUT_BUFFER`/`INPUT_READ_POS`/`INPUT_WRITE_POS` globals.
struct OsInputBuffer {
    buf: [u8; CAPACITY],
    read: usize,
    write: usize,
}

impl OsInputBuffer {
    const fn new() -> Self {
        Self {
            buf: [0; CAPACITY],
            read: 0,
            write: 0,
        }
    }

    #[inline]
    fn available(&self) -> usize {
        self.write - self.read
    }

    #[inline]
    fn space(&self) -> usize {
        CAPACITY - self.write
    }

    fn enqueue_raw(&mut self, data: &[u8]) {
        if self.read > 0 {
            let available = self.available();
            self.buf.copy_within(self.read..self.write, 0);
            self.read = 0;
            self.write = available;
        }
        let n = data.len().min(self.space());
        self.buf[self.write..self.write + n].copy_from_slice(&data[..n]);
        self.write += n;
    }

    fn read_into(&mut self, dst: &mut [u8]) -> usize {
        let count = dst.len().min(self.available());
        dst[..count].copy_from_slice(&self.buf[self.read..self.read + count]);
        self.read += count;
        count
    }

    /// Scans backwards for Ctrl-C (`0x03` or `[k_special, ks_modifier, mod_ctrl, b'C']`).
    /// If found, replaces the byte with `0x03`, discards preceding unread bytes, and returns `true`.
    fn scan_ctrl_c(&mut self, k_special: u8, ks_modifier: u8, mod_ctrl: u8) -> bool {
        let slice = &mut self.buf[self.read..self.write];
        let mut idx = slice.len();
        while idx > 0 {
            idx -= 1;
            let b = slice[idx];
            let is_ctrl_c = b == 3
                || (b == b'C'
                    && idx >= 3
                    && slice[idx - 3] == k_special
                    && slice[idx - 2] == ks_modifier
                    && slice[idx - 1] == mod_ctrl);
            if is_ctrl_c {
                slice[idx] = 3;
                if idx > 0 {
                    self.read += idx;
                }
                return true;
            }
        }
        false
    }
}

impl MouseClicks {
    const fn empty() -> Self {
        Self {
            count: 0,
            code: 0,
            grid: 0,
            column: 0,
            row: 0,
            time: 0,
        }
    }

    /// Updates multi-click tracking state and returns `(modifier_mask, skip)`.
    fn record_click(
        &mut self,
        code: i32,
        grid: i32,
        row: i32,
        column: i32,
        now: u64,
        mouse_time_ms: i64,
    ) -> (u8, bool) {
        let range = os_hf::mouse_ranges()[2];
        if code >= range[0] && code <= range[1] {
            return (0, false);
        }
        let stationary = self.grid == grid && self.column == column && self.row == row;
        if code == MOUSE_MOVE {
            if stationary {
                return (0, true);
            }
        } else if os_hf::mouse_clicks().contains(&code) {
            let difference = now.wrapping_sub(self.time);
            let limit = (mouse_time_ms as u64).wrapping_mul(1_000_000);
            if code == self.code && stationary && difference < limit && self.count != 4 {
                self.count += 1;
            } else {
                self.count = 1;
            }
            self.code = code;
            self.time = now;
        }
        self.grid = grid;
        self.column = column;
        self.row = row;
        let click_modifiers = os_hf::click_modifiers();
        let mask = if code == MOUSE_MOVE {
            0
        } else {
            match self.count {
                2 => click_modifiers[0],
                3 => click_modifiers[1],
                4 => click_modifiers[2],
                _ => 0,
            }
        };
        (mask, false)
    }
}

/// Parses `<col,row>` mouse coordinate suffixes in pure Safe Rust, returning
/// `Some((column, row, bytes_consumed))` when a complete `<col,row>` token is present.
fn parse_mouse_coordinates(text: &[u8]) -> Option<(i32, i32, usize)> {
    if text.first().copied() != Some(b'<') {
        return None;
    }
    let mut pos = 1usize;
    let parse_int = |idx: &mut usize| -> Option<i32> {
        while *idx < text.len() && matches!(text[*idx], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
        {
            *idx += 1;
        }
        let neg = match text.get(*idx).copied() {
            Some(b'-') => {
                *idx += 1;
                true
            }
            Some(b'+') => {
                *idx += 1;
                false
            }
            _ => false,
        };
        if !text.get(*idx).is_some_and(u8::is_ascii_digit) {
            return None;
        }
        let mut val = 0i32;
        while let Some(&b) = text.get(*idx) {
            if !b.is_ascii_digit() {
                break;
            }
            val = val.wrapping_mul(10).wrapping_add(i32::from(b - b'0'));
            *idx += 1;
        }
        Some(if neg { val.wrapping_neg() } else { val })
    };
    let col = parse_int(&mut pos)?;
    if text.get(pos).copied() != Some(b',') {
        return None;
    }
    pos += 1;
    let row = parse_int(&mut pos)?;
    if text.get(pos).copied() != Some(b'>') {
        return None;
    }
    pos += 1;
    Some((col, row, pos))
}

/// Writes up to `dst.len()` bytes of the 3-byte `K_EVENT` sequence into `dst`,
/// advancing `event_index` modulo 3 and stopping at sequence wrap or `dst.len()`.
fn push_event_key_slice(event_index: &mut i32, dst: &mut [u8], event_key: [u8; 3]) -> usize {
    let mut count = 0usize;
    while count < dst.len() {
        dst[count] = event_key[*event_index as usize];
        count += 1;
        *event_index = (*event_index + 1) % 3;
        if *event_index == 0 {
            break;
        }
    }
    count
}

/// Safe Rust runtime state for OS input polling, CursorHold tracking, breakcheck throttling,
/// and `K_EVENT` byte emission — replacing 6 `SyncCell` globals in `os_retired.rs`.
struct OsInputRuntimeState {
    eof: bool,
    blocking: bool,
    cursorhold_time: i32,
    cursorhold_tb_change_cnt: i32,
    event_index: i32,
    breakcheck_count: i32,
}

impl OsInputRuntimeState {
    const fn new() -> Self {
        Self {
            eof: false,
            blocking: false,
            cursorhold_time: 0,
            cursorhold_tb_change_cnt: 0,
            event_index: 0,
            breakcheck_count: 0,
        }
    }

    fn reset_cursorhold_wait(&mut self, change: i32) {
        self.cursorhold_time = 0;
        self.cursorhold_tb_change_cnt = change;
    }

    fn record_breakcheck(&mut self, threshold: i32) -> bool {
        self.breakcheck_count += 1;
        if self.breakcheck_count >= threshold {
            self.breakcheck_count = 0;
            true
        } else {
            false
        }
    }
}

/// Unwind-safe RAII guard ensuring `OsInputRuntimeState::blocking` is always cleared on exit.
struct BlockingGuard {
    active: bool,
}

impl BlockingGuard {
    const fn inactive() -> Self {
        Self { active: false }
    }

    fn set_blocking(&mut self) {
        self.active = true;
        with_os_state(|s| s.blocking = true);
    }
}

impl Drop for BlockingGuard {
    fn drop(&mut self) {
        if self.active {
            with_os_state(|s| s.blocking = false);
        }
    }
}

/// Pure Safe Rust classifier for a 3-byte or 6-byte encoded key sequence header.
/// Returns `Some((code, kind))` when `size` is 3 or 6.
fn classify_mouse_event_header(bytes: &[u8]) -> Option<(i32, u8)> {
    match bytes.len() {
        3 => Some((i32::from(bytes[2]), bytes[1])),
        6 => Some((i32::from(bytes[5]), bytes[4])),
        _ => None,
    }
}

/// Pure Safe Rust modifier prepender/merger for a 3-byte or 6-byte encoded mouse key sequence.
fn apply_mouse_modifiers(
    bytes: &mut [u8; 6],
    size: usize,
    modifiers: u8,
    key_bytes: [u8; 5],
) -> usize {
    if modifiers == 0 || size < 3 {
        return size;
    }
    if bytes[1] != key_bytes[1] {
        bytes.copy_within(0..3, 3);
        bytes[0] = key_bytes[0];
        bytes[1] = key_bytes[1];
        bytes[2] = modifiers;
        size + 3
    } else {
        bytes[2] |= modifiers;
        size
    }
}

/// Pure Safe Rust encoder for a mouse key sequence with optional modifier prefix.
fn encode_mouse_key_sequence(code: i32, modifier: u8, key_bytes: [u8; 5]) -> ([u8; 6], usize) {
    let mut bytes = [0u8; 6];
    let offset = if modifier != 0 {
        bytes[..3].copy_from_slice(&[key_bytes[0], key_bytes[1], modifier]);
        3
    } else {
        0
    };
    bytes[offset..offset + 3].copy_from_slice(&[key_bytes[0], key_bytes[2], code as u8]);
    (bytes, offset + 3)
}

/// Pure Safe Rust scanner for an unrecognized `<...>` token in `input_enqueue`.
/// Returns `Some(consumed)` when a closing `>` is found, or `None` if incomplete.
fn skip_unrecognized_angle_token(text: &[u8]) -> Option<usize> {
    if text.first().copied() != Some(b'<') {
        return None;
    }
    text[1..].iter().position(|&b| b == b'>').map(|pos| pos + 2)
}

std::thread_local! {
    static OS_INPUT_BUF: RefCell<OsInputBuffer> = const { RefCell::new(OsInputBuffer::new()) };
    static MOUSE_CLICKS_STATE: RefCell<MouseClicks> = const { RefCell::new(MouseClicks::empty()) };
    static OS_INPUT_STATE: RefCell<OsInputRuntimeState> =
        const { RefCell::new(OsInputRuntimeState::new()) };
}

#[inline]
fn with_os_state<R>(f: impl FnOnce(&mut OsInputRuntimeState) -> R) -> R {
    OS_INPUT_STATE.with(|cell| f(&mut cell.borrow_mut()))
}

pub(crate) mod os_hf {
    use super::retired;
    use core::ffi::c_void;
    #[inline(always)]
    pub(crate) fn stream() -> *mut c_void {
        retired::read_stream_ptr()
    }
    #[inline(always)]
    pub(crate) fn stream_closed() -> *const bool {
        retired::read_stream_closed_ptr()
    }
    #[inline(always)]
    pub(crate) fn loop_state() -> *mut c_void {
        crate::startup::globals_retired::main_loop
            .get()
            .cast::<c_void>()
    }
    #[inline(always)]
    pub(crate) fn hold_option() -> *const i64 {
        crate::startup::globals_retired::p_ut
            .get()
            .cast_const()
            .cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn hold_triggered() -> *mut bool {
        crate::startup::globals_retired::did_cursorhold
            .get()
            .cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn hold_events() -> [i32; 2] {
        [retired::EVENT_CURSORHOLD, retired::EVENT_CURSORHOLDI]
    }
    #[inline(always)]
    pub(crate) fn current_ui() -> *mut u64 {
        crate::startup::globals_retired::current_ui
            .get()
            .cast::<u64>()
    }
    #[inline(always)]
    pub(crate) fn mouse_time() -> *const i64 {
        crate::startup::globals_retired::p_mouset
            .get()
            .cast_const()
            .cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn mouse_ranges() -> [[i32; 2]; 3] {
        [
            [retired::KE_LEFTMOUSE, retired::KE_RIGHTRELEASE],
            [retired::KE_X1MOUSE, retired::KE_X2RELEASE],
            [retired::KE_MOUSEDOWN, retired::KE_MOUSERIGHT],
        ]
    }
    #[inline(always)]
    pub(crate) fn mouse_clicks() -> [i32; 5] {
        [
            retired::KE_LEFTMOUSE,
            retired::KE_RIGHTMOUSE,
            retired::KE_MIDDLEMOUSE,
            retired::KE_X1MOUSE,
            retired::KE_X2MOUSE,
        ]
    }
    #[inline(always)]
    pub(crate) fn click_modifiers() -> [u8; 3] {
        [
            retired::MOD_MASK_2CLICK,
            retired::MOD_MASK_3CLICK,
            retired::MOD_MASK_4CLICK,
        ]
    }
    #[inline(always)]
    pub(crate) fn key_bytes() -> [u8; 5] {
        [
            retired::K_SPECIAL,
            retired::KS_MODIFIER,
            retired::KS_EXTRA,
            retired::KS_SPECIAL,
            retired::KE_FILLER,
        ]
    }
    #[inline(always)]
    pub(crate) fn columns() -> *const i32 {
        crate::startup::globals_retired::Columns
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn rows() -> *const i32 {
        crate::startup::globals_retired::Rows
            .get()
            .cast_const()
            .cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn blocking_events() -> *const *mut c_void {
        crate::startup::globals_retired::ch_before_blocking_events
            .get()
            .cast_const()
            .cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn event_key() -> [u8; 3] {
        [retired::K_SPECIAL, retired::KS_EXTRA, retired::KE_EVENT]
    }
    #[inline(always)]
    pub(crate) fn profile_input_wait() -> *mut u64 {
        crate::profile_retired::reovim_profile_input_wait_time.get()
    }
    #[inline(always)]
    pub(crate) fn profile_total_wait() -> *mut u64 {
        crate::profile_retired::reovim_profile_wait_time.get()
    }

    pub(crate) use crate::event::rstream::reovim_event_rstream_rstream_init_fd as stream_initialize;
    pub(crate) use crate::event::rstream::reovim_event_rstream_rstream_may_close as stream_close;
    pub(crate) use crate::event::rstream::reovim_event_rstream_rstream_stop as stream_stop;
    #[inline(always)]
    pub(crate) fn apply_event(event: i32) {
        // SAFETY: Single-threaded editor runtime; `curbuf` and autocommand dispatch are live.
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_apply(
                event,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                false,
                *crate::input::state::state_hf::buffer(),
            );
        }
    }
    pub(crate) use crate::autocmd::dispatch::reovim_autocmd_trigger_cursorhold as trigger_hold;
    pub(crate) use crate::event::loop_state::reovim_event_loop_loop_poll_events as poll;
    pub(crate) use crate::os_time::entry_os_hrtime as clock;
    #[inline(always)]
    pub(crate) fn profile_start() {
        // SAFETY: Single-threaded editor runtime; profile input timer slot is live.
        unsafe {
            crate::profile::reovim_profile_input_start(
                profile_input_wait(),
                crate::os_time::entry_os_hrtime,
            )
        }
    }
    #[inline(always)]
    pub(crate) fn profile_end() {
        // SAFETY: Single-threaded editor runtime; profile wait timer slots are live.
        unsafe {
            crate::profile::reovim_profile_input_end(
                profile_input_wait(),
                profile_total_wait(),
                crate::os_time::entry_os_hrtime,
            )
        }
    }
}

macro_rules! export {
    (safe $name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$_h:ident,$body:block)=>{
        pub fn $name($($arg:$ty),*)->$ret {
            // SAFETY: Single-threaded editor runtime; input loop, streams, and globals are live.
            unsafe {$body}
        }
    };
    ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$_h:ident,$body:block)=>{
        /// # Safety
        /// Storage, streams and arguments obey the pinned native input contract.
        pub unsafe fn $name($($arg:$ty),*)->$ret {
            // SAFETY: Caller upholds the enclosing unsafe fn and native input contract.
            unsafe {$body}
        }
    };
}
export!(safe reovim_input_start,()->(),_h,{
    if !*os_hf::stream_closed() {return;}reovim_base::editor_globals::set_used_stdin(true);os_hf::stream_initialize(os_hf::loop_state(),os_hf::stream(),0);retired::reovim_os_stream_start();
});
export!(safe reovim_input_stop,()->(),_h,{if *os_hf::stream_closed() {return;}os_hf::stream_stop(os_hf::stream());os_hf::stream_close(os_hf::stream());});

pub(crate) use reovim_input_stop as stop;
export!(reovim_cursorhold_event,(_arguments:*mut *mut c_void)->(),_h,{
    let event=os_hf::hold_events()[usize::from(*crate::input::state::state_hf::mode() & 16!=0)];os_hf::apply_event(event);*os_hf::hold_triggered()=true;
});
pub fn reovim_create_cursorhold_event(events_enabled: bool) {
    debug_assert!(!events_enabled || super::state::main_queue_empty());
    retired::reovim_os_queue_hold();
}
pub fn reovim_reset_cursorhold_wait(change: i32) {
    with_os_state(|s| s.reset_cursorhold_wait(change));
}
pub fn reovim_input_available() -> usize {
    OS_INPUT_BUF.with_borrow(OsInputBuffer::available)
}
pub fn reovim_input_space() -> usize {
    OS_INPUT_BUF.with_borrow(OsInputBuffer::space)
}
export!(reovim_pending_events,(events:*mut c_void)->bool,_h,{!events.is_null() && !crate::event::multiqueue::reovim_multiqueue_empty(events.cast())});
export!(reovim_os_input_ready,(events:*mut c_void)->bool,h,{*crate::input::buffer::buffer_hf::filled() || reovim_input_available()!=0 || reovim_pending_events(events)});
pub fn reovim_input_blocking() -> bool {
    with_os_state(|s| s.blocking)
}
export!(safe reovim_os_char_avail,()->bool,h,{reovim_inbuf_poll(0,ptr::null_mut())==1});
pub fn reovim_os_isatty(descriptor: i32) -> bool {
    retired::reovim_os_is_terminal(descriptor)
}
export!(safe reovim_os_breakcheck,()->(),_h,{if *crate::input::state::state_hf::interrupted() || crate::event::loop_state::can_skip_nowait_poll(os_hf::clock()) {return;}os_hf::poll(os_hf::loop_state(),0);});
fn breakcheck(threshold: i32) {
    if with_os_state(|s| s.record_breakcheck(threshold)) {
        reovim_os_breakcheck();
    }
}
pub fn reovim_line_breakcheck() {
    breakcheck(1000);
}
pub fn reovim_fast_breakcheck() {
    breakcheck(10000);
}
pub fn reovim_veryfast_breakcheck() {
    breakcheck(100000);
}
/// # Safety
/// Caller passes `data` readable for `size` bytes (or `size == 0`).
pub unsafe fn reovim_input_enqueue_raw(data: *const u8, size: usize) {
    let slice = if size == 0 {
        &[]
    } else {
        // SAFETY: Caller guarantees `data` is valid for reading `size` bytes.
        unsafe { core::slice::from_raw_parts(data, size) }
    };
    OS_INPUT_BUF.with_borrow_mut(|buf| buf.enqueue_raw(slice));
}
export!(reovim_input_enqueue,(channel:u64,keys:crate::decoration::ApiString)->usize,h,{
    *os_hf::current_ui()=channel;let mut text=keys.data.cast_const();let end=text.add(keys.size);
    let key_bytes=os_hf::key_bytes();
    while reovim_input_space()>=19 && text<end {
        let mut bytes=[0u8;19];let mut size=crate::keycodes::reovim_trans_special(&mut text,end.offset_from(text) as usize,bytes.as_mut_ptr(),INPUT_FLAGS,true,ptr::null_mut());
        if size>0 {size=reovim_handle_mouse_event(&mut text,bytes.as_mut_ptr(),size);if size>0 {reovim_input_enqueue_raw(bytes.as_ptr(),size as usize);}continue;}
        if *text == b'<' {
            let remaining = core::slice::from_raw_parts(text, end.offset_from(text) as usize);
            match skip_unrecognized_angle_token(remaining) {
                Some(consumed) => {
                    text = text.add(consumed);
                    continue;
                }
                None => break,
            }
        }
        if *text==key_bytes[0] {for byte in [key_bytes[0],key_bytes[3],key_bytes[4]] {reovim_input_enqueue_raw(&byte,1);}} else {reovim_input_enqueue_raw(text,1);}text=text.add(1);
    }
    let consumed=text.offset_from(keys.data) as usize;reovim_process_ctrl_c();consumed
});
export!(reovim_check_multiclick,(code:i32,grid:i32,row:i32,column:i32,skip:*mut bool)->u8,_h,{
    let (mask, should_skip) = MOUSE_CLICKS_STATE.with_borrow_mut(|clicks| {
        clicks.record_click(code, grid, row, column, os_hf::clock(), *os_hf::mouse_time())
    });
    if should_skip {
        *skip = true;
    }
    mask
});
export!(reovim_handle_mouse_event,(text:*mut *const u8,bytes:*mut u8,size:u32)->u32,h,{
    let size_usize = size as usize;
    let Some((code, kind)) = classify_mouse_event_header(core::slice::from_raw_parts(bytes, size_usize)) else {
        return size;
    };
    let key_bytes = os_hf::key_bytes();
    if kind != key_bytes[2]
        || !(os_hf::mouse_ranges().iter().any(|range| code >= range[0] && code <= range[1])
            || code == MOUSE_MOVE)
    {
        return size;
    }
    if let Some((mut column, mut row, advance)) = parse_mouse_coordinates(CStr::from_ptr((*text).cast()).to_bytes()) {
        if column >= 0 && row >= 0 {
            column = column.min(*os_hf::columns() - 1);
            row = row.min(*os_hf::rows() - 1);
            reovim_base::editor_globals::set_mouse_grid(0);
            reovim_base::editor_globals::set_mouse_row(row);
            reovim_base::editor_globals::set_mouse_col(column);
        }
        *text = (*text).add(advance);
    }
    let mut skip = false;
    let modifiers = reovim_check_multiclick(
        code,
        reovim_base::editor_globals::mouse_grid(),
        reovim_base::editor_globals::mouse_row(),
        reovim_base::editor_globals::mouse_col(),
        &mut skip,
    );
    if skip {
        return 0;
    }
    if modifiers != 0 {
        let mut buf = [0u8; 6];
        buf[..size_usize].copy_from_slice(core::slice::from_raw_parts(bytes, size_usize));
        let new_size = apply_mouse_modifiers(&mut buf, size_usize, modifiers, key_bytes);
        core::slice::from_raw_parts_mut(bytes, new_size).copy_from_slice(&buf[..new_size]);
        return new_size as u32;
    }
    size
});
export!(safe reovim_input_enqueue_mouse,(code:i32,modifier:u8,grid:i32,row:i32,column:i32)->(),h,{
    let mut skip = false;
    let modifier = modifier | reovim_check_multiclick(code, grid, row, column, &mut skip);
    if skip {
        return;
    }
    let (bytes, len) = encode_mouse_key_sequence(code, modifier, os_hf::key_bytes());
    reovim_base::editor_globals::set_mouse_grid(grid);
    reovim_base::editor_globals::set_mouse_row(row);
    reovim_base::editor_globals::set_mouse_col(column);
    reovim_input_enqueue_raw(bytes.as_ptr(), len);
});
export!(reovim_inbuf_poll,(milliseconds:i32,events:*mut c_void)->i32,h,{
    if reovim_os_input_ready(events) { return 1; }
    if milliseconds == 0 && !with_os_state(|s| s.eof) && crate::event::loop_state::can_skip_nowait_poll(os_hf::clock()) {
        return 0;
    }
    if reovim_base::editor_globals::do_profiling() == 1 && milliseconds != 0 {
        os_hf::profile_start();
    }
    let mut blocking_guard = BlockingGuard::inactive();
    if (milliseconds == -1 || milliseconds > 0)
        && events != *crate::input::state::state_hf::events()
        && !with_os_state(|s| s.eof)
    {
        blocking_guard.set_blocking();
        crate::event::multiqueue::reovim_multiqueue_process_events((*os_hf::blocking_events()).cast());
    }
    let mut remaining = milliseconds as i64;
    let mut before = if remaining > 0 { os_hf::clock() } else { 0 };
    while !reovim_os_input_ready(events) && !with_os_state(|s| s.eof) {
        os_hf::poll(os_hf::loop_state(), remaining);
        if remaining == 0 {
            break;
        } else if remaining > 0 {
            let now = os_hf::clock();
            remaining -= now.wrapping_sub(before).wrapping_div(1_000_000) as i64;
            before = now;
            if remaining <= 0 {
                break;
            }
        }
    }
    drop(blocking_guard);
    if reovim_base::editor_globals::do_profiling() == 1 && milliseconds != 0 {
        os_hf::profile_end();
    }
    if reovim_os_input_ready(events) {
        1
    } else if with_os_state(|s| s.eof) {
        -1
    } else {
        0
    }
});
export!(reovim_input_read_cb,(_stream:*mut c_void,bytes:*const u8,count:usize,_data:*mut c_void,eof:bool)->usize,h,{
    if eof {
        with_os_state(|s| s.eof = true);
    }
    debug_assert!(reovim_input_space() >= count);
    reovim_input_enqueue_raw(bytes, count);
    count
});
export!(safe reovim_process_ctrl_c,()->(),h,{
    if !reovim_base::editor_globals::ctrl_c_interrupts() {return;}
    let key_bytes=os_hf::key_bytes();
    let mod_ctrl = crate::input::buffer::buffer_hf::modifier_flags()[2] as u8;
    if OS_INPUT_BUF.with_borrow_mut(|buf| buf.scan_ctrl_c(key_bytes[0], key_bytes[1], mod_ctrl)) {
        *crate::input::state::state_hf::interrupted().cast_mut() = true;
    }
});
export!(reovim_push_event_key,(bytes:*mut u8,maximum:i32)->i32,_h,{
    if maximum <= 0 {
        return 0;
    }
    let dst = core::slice::from_raw_parts_mut(bytes, maximum as usize);
    with_os_state(|s| push_event_key_slice(&mut s.event_index, dst, os_hf::event_key()) as i32)
});
export!(safe reovim_read_error_exit,()->!,_h,{
    if reovim_base::editor_globals::silent_mode() {retired::getout(0);}
    // `_()` does not translate in this build (`ENABLE_LIBINTL=OFF`).
    crate::event::lifecycle::leave::reovim_preserve_exit(c"Nvim: Error reading input, exiting...\n".as_ptr().cast())
});
fn try_read(dst: &mut [u8], change: i32) -> Option<i32> {
    if dst.is_empty() || OS_INPUT_BUF.with_borrow(OsInputBuffer::available) == 0 {
        return None;
    }
    reovim_reset_cursorhold_wait(change);
    let count = OS_INPUT_BUF.with_borrow_mut(|buf| buf.read_into(dst));
    Some(count as i32)
}
export!(reovim_input_get,(bytes:*mut u8,maximum:i32,milliseconds:i32,change:i32,events:*mut c_void)->i32,h,{
    if change != with_os_state(|s| s.cursorhold_tb_change_cnt) {
        reovim_reset_cursorhold_wait(change);
    }
    let dst = if maximum > 0 && !bytes.is_null() {
        core::slice::from_raw_parts_mut(bytes, maximum as usize)
    } else {
        &mut []
    };
    if let Some(count) = try_read(dst, change) {
        return count;
    }

    const BUF_MAPPED_CTRL_C: reovim_state::typed_refs::FieldOffset<
        reovim_state::typed_refs::BufferTag,
        i32,
    > = reovim_state::typed_refs::FieldOffset::new(BUFFER_MAPPED_OFFSET);
    let mapped = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
        *crate::input::complete::host::current_buffer(),
    )
    .read(BUF_MAPPED_CTRL_C);
    if (reovim_base::editor_globals::mapped_ctrl_c() | mapped) & super::state::reovim_get_real_state() != 0 {
        reovim_base::editor_globals::set_ctrl_c_interrupts(false);
    }
    let mut result;
    if milliseconds >= 0 {
        result = reovim_inbuf_poll(milliseconds, events);
        if result == 0 {
            return 0;
        }
    } else {
        let started = os_hf::clock();
        let hold_opt = *os_hf::hold_option() as i32;
        let wait_ms = with_os_state(|s| {
            s.cursorhold_time = s.cursorhold_time.min(hold_opt);
            hold_opt - s.cursorhold_time
        });
        result = reovim_inbuf_poll(wait_ms, events);
        if result == 0 {
            if *os_hf::stream_closed() && reovim_base::editor_globals::silent_mode() {
                reovim_read_error_exit();
            }
            reovim_reset_cursorhold_wait(change);
            if os_hf::trigger_hold() && !super::buffer::reovim_typebuf_changed(change) {
                reovim_create_cursorhold_event(events == *crate::input::state::state_hf::events());
            } else {
                super::buffer::reovim_before_blocking();
                result = reovim_inbuf_poll(-1, events);
            }
        } else {
            let elapsed = (os_hf::clock().wrapping_sub(started) / 1_000_000) as i32;
            with_os_state(|s| s.cursorhold_time += elapsed);
        }
    }
    reovim_base::editor_globals::set_ctrl_c_interrupts(true);
    if super::buffer::reovim_typebuf_changed(change) {
        return 0;
    }
    if let Some(count) = try_read(dst, change) {
        return count;
    }
    if maximum != 0 && reovim_pending_events(events) {
        return reovim_push_event_key(bytes, maximum);
    }
    if result == -1 && milliseconds != 0 {
        reovim_read_error_exit();
    }
    0
});

pub(crate) use reovim_input_start as input_start;
pub(crate) use reovim_line_breakcheck as line_breakcheck;
pub(crate) use reovim_os_breakcheck as os_breakcheck;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_input_buffer_enqueue_compact_read_and_ctrl_c() {
        let mut buf = OsInputBuffer::new();
        assert_eq!(buf.available(), 0);
        assert_eq!(buf.space(), CAPACITY);

        buf.enqueue_raw(b"hello");
        assert_eq!(buf.available(), 5);
        assert_eq!(buf.space(), CAPACITY - 5);

        let mut out = [0u8; 2];
        assert_eq!(buf.read_into(&mut out), 2);
        assert_eq!(&out, b"he");
        assert_eq!(buf.available(), 3);

        // Enqueue compacts remaining "llo" to index 0 before appending.
        buf.enqueue_raw(b"!");
        assert_eq!(buf.read, 0);
        assert_eq!(buf.write, 4);
        let mut rest = [0u8; 8];
        assert_eq!(buf.read_into(&mut rest), 4);
        assert_eq!(&rest[..4], b"llo!");

        // Raw Ctrl-C (0x03) discards preceding unread bytes.
        buf.enqueue_raw(&[b'a', b'b', 3, b'z']);
        assert!(buf.scan_ctrl_c(retired::K_SPECIAL, retired::KS_MODIFIER, 0x04));
        let mut after = [0u8; 4];
        assert_eq!(buf.read_into(&mut after), 2);
        assert_eq!(&after[..2], &[3, b'z']);

        // Modified K_SPECIAL + KS_MODIFIER + MOD_CTRL + 'C' converts 'C' to 0x03.
        buf.enqueue_raw(&[
            b'x',
            retired::K_SPECIAL,
            retired::KS_MODIFIER,
            0x04,
            b'C',
            b'y',
        ]);
        assert!(buf.scan_ctrl_c(retired::K_SPECIAL, retired::KS_MODIFIER, 0x04));
        let mut after_mod = [0u8; 4];
        assert_eq!(buf.read_into(&mut after_mod), 2);
        assert_eq!(&after_mod[..2], &[3, b'y']);

        // No Ctrl-C leaves buffer untouched.
        buf.enqueue_raw(b"abc");
        assert!(!buf.scan_ctrl_c(retired::K_SPECIAL, retired::KS_MODIFIER, 0x04));
        assert_eq!(buf.available(), 3);
    }

    #[test]
    fn parse_mouse_coordinates_valid_and_invalid() {
        assert_eq!(parse_mouse_coordinates(b"<12,34>rest"), Some((12, 34, 7)));
        assert_eq!(parse_mouse_coordinates(b"< -5, +10>"), Some((-5, 10, 10)));
        assert_eq!(parse_mouse_coordinates(b"12,34>"), None);
        assert_eq!(parse_mouse_coordinates(b"<12>"), None);
        assert_eq!(parse_mouse_coordinates(b"<12,>"), None);
        assert_eq!(parse_mouse_coordinates(b"<12,34"), None);
        assert_eq!(parse_mouse_coordinates(b""), None);
    }

    #[test]
    fn mouse_clicks_tracks_multiclick_and_stationary_move_skip() {
        let mut clicks = MouseClicks::empty();
        // First click at (1, 2, 3).
        assert_eq!(
            clicks.record_click(retired::KE_LEFTMOUSE, 1, 2, 3, 1_000_000, 500),
            (0, false)
        );
        // Second click within 500ms at same position -> 2-click modifier.
        assert_eq!(
            clicks.record_click(retired::KE_LEFTMOUSE, 1, 2, 3, 100_000_000, 500),
            (retired::MOD_MASK_2CLICK, false)
        );
        // Third click within 500ms -> 3-click modifier.
        assert_eq!(
            clicks.record_click(retired::KE_LEFTMOUSE, 1, 2, 3, 200_000_000, 500),
            (retired::MOD_MASK_3CLICK, false)
        );
        // Fourth click within 500ms -> 4-click modifier.
        assert_eq!(
            clicks.record_click(retired::KE_LEFTMOUSE, 1, 2, 3, 300_000_000, 500),
            (retired::MOD_MASK_4CLICK, false)
        );
        // Fifth click wraps back to 1.
        assert_eq!(
            clicks.record_click(retired::KE_LEFTMOUSE, 1, 2, 3, 400_000_000, 500),
            (0, false)
        );
        // Stationary MOUSE_MOVE is skipped.
        assert_eq!(
            clicks.record_click(MOUSE_MOVE, 1, 2, 3, 500_000_000, 500),
            (0, true)
        );
        // Moved MOUSE_MOVE is not skipped and updates coords.
        assert_eq!(
            clicks.record_click(MOUSE_MOVE, 1, 2, 4, 500_000_000, 500),
            (0, false)
        );
        // Scroll events in range [KE_MOUSEDOWN, KE_MOUSERIGHT] return (0, false).
        assert_eq!(
            clicks.record_click(retired::KE_MOUSEDOWN, 1, 2, 4, 500_000_000, 500),
            (0, false)
        );
    }

    #[test]
    fn push_event_key_slice_splits_across_partial_buffers() {
        let key = [retired::K_SPECIAL, retired::KS_EXTRA, retired::KE_EVENT];
        let mut idx = 0;
        let mut out1 = [0u8; 2];
        assert_eq!(push_event_key_slice(&mut idx, &mut out1, key), 2);
        assert_eq!(out1, [retired::K_SPECIAL, retired::KS_EXTRA]);
        assert_eq!(idx, 2);

        let mut out2 = [0u8; 4];
        assert_eq!(push_event_key_slice(&mut idx, &mut out2, key), 1);
        assert_eq!(out2[0], retired::KE_EVENT);
        assert_eq!(idx, 0);
    }

    #[test]
    fn os_input_runtime_state_and_blocking_guard_unwind() {
        let mut st = OsInputRuntimeState::new();
        assert!(!st.record_breakcheck(3));
        assert!(!st.record_breakcheck(3));
        assert!(st.record_breakcheck(3));
        assert_eq!(st.breakcheck_count, 0);

        st.cursorhold_time = 250;
        st.reset_cursorhold_wait(42);
        assert_eq!((st.cursorhold_time, st.cursorhold_tb_change_cnt), (0, 42));

        let _ = std::panic::catch_unwind(|| {
            let mut guard = BlockingGuard::inactive();
            guard.set_blocking();
            assert!(reovim_input_blocking());
            panic!("simulated poll panic");
        });
        assert!(!reovim_input_blocking());
    }

    #[test]
    fn mouse_key_encoding_modifiers_and_angle_token_helpers() {
        let kb = os_hf::key_bytes();
        // Unmodified 3-byte mouse sequence.
        let (seq, len) = encode_mouse_key_sequence(retired::KE_LEFTMOUSE, 0, kb);
        assert_eq!(len, 3);
        assert_eq!(
            classify_mouse_event_header(&seq[..len]),
            Some((retired::KE_LEFTMOUSE, kb[2]))
        );

        // Prepending modifiers expands 3-byte sequence to 6 bytes.
        let mut buf = seq;
        let new_len = apply_mouse_modifiers(&mut buf, 3, retired::MOD_MASK_2CLICK, kb);
        assert_eq!(new_len, 6);
        assert_eq!(
            buf,
            [
                kb[0],
                kb[1],
                retired::MOD_MASK_2CLICK,
                kb[0],
                kb[2],
                retired::KE_LEFTMOUSE as u8
            ]
        );
        // Merging additional modifiers ORs into existing modifier byte.
        let merged_len = apply_mouse_modifiers(&mut buf, 6, 0x04, kb);
        assert_eq!(merged_len, 6);
        assert_eq!(buf[2], retired::MOD_MASK_2CLICK | 0x04);
        assert_eq!(
            classify_mouse_event_header(&buf[..merged_len]),
            Some((retired::KE_LEFTMOUSE, kb[2]))
        );
        assert_eq!(classify_mouse_event_header(&buf[..2]), None);

        // Angle token scanning.
        assert_eq!(skip_unrecognized_angle_token(b"<Foo>rest"), Some(5));
        assert_eq!(skip_unrecognized_angle_token(b"<unterminated"), None);
        assert_eq!(skip_unrecognized_angle_token(b"plain"), None);
    }
}
