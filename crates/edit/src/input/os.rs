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

std::thread_local! {
    static OS_INPUT_BUF: RefCell<OsInputBuffer> = const { RefCell::new(OsInputBuffer::new()) };
    static MOUSE_CLICKS_STATE: RefCell<MouseClicks> = const { RefCell::new(MouseClicks::empty()) };
}

pub(crate) mod os_hf {
    use super::retired;
    use core::ffi::c_void;
    #[inline(always)]
    pub(crate) fn stream() -> *mut c_void {
        retired::READ_STREAM.get().cast()
    }
    #[inline(always)]
    pub(crate) fn stream_closed() -> *const bool {
        retired::READ_STREAM.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn loop_state() -> *mut c_void {
        crate::startup::globals_retired::main_loop
            .get()
            .cast::<c_void>()
    }
    #[inline(always)]
    pub(crate) fn eof() -> *mut bool {
        retired::INPUT_EOF.get()
    }
    #[inline(always)]
    pub(crate) fn blocking() -> *mut bool {
        retired::BLOCKING.get()
    }
    #[inline(always)]
    pub(crate) fn hold_time() -> *mut i32 {
        retired::CURSORHOLD_TIME.get()
    }
    #[inline(always)]
    pub(crate) fn hold_changed() -> *mut i32 {
        retired::CURSORHOLD_TB_CHANGE_CNT.get()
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
    pub(crate) fn breakcheck_count() -> *mut i32 {
        retired::reovim_breakcheck_count.get()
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
    pub(crate) fn event_index() -> *mut i32 {
        retired::EVENT_INDEX.get()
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
    pub(crate) unsafe fn apply_event(event: i32) {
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
    pub(crate) unsafe fn profile_start() {
        unsafe {
            crate::profile::reovim_profile_input_start(
                profile_input_wait(),
                crate::os_time::entry_os_hrtime,
            )
        }
    }
    #[inline(always)]
    pub(crate) unsafe fn profile_end() {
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
    ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$_h:ident,$body:block)=>{
        /// # Safety
        /// Storage, streams and arguments obey the pinned native input contract.
        pub unsafe fn $name($($arg:$ty),*)->$ret {unsafe {$body}}
    }
}
macro_rules! export_c {
    ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$_h:ident,$body:block)=>{
        /// # Safety
        /// Storage, streams and arguments obey the pinned native input contract.
        pub unsafe fn $name($($arg:$ty),*)->$ret {unsafe {$body}}
    }
}
export!(reovim_input_start,()->(),_h,{
    if !*os_hf::stream_closed() {return;}reovim_base::editor_globals::set_used_stdin(true);os_hf::stream_initialize(os_hf::loop_state(),os_hf::stream(),0);retired::reovim_os_stream_start(os_hf::stream());
});
export!(reovim_input_stop,()->(),_h,{if *os_hf::stream_closed() {return;}os_hf::stream_stop(os_hf::stream());os_hf::stream_close(os_hf::stream());});

pub(crate) use reovim_input_stop as stop;
export!(reovim_cursorhold_event,(_arguments:*mut *mut c_void)->(),_h,{
    let event=os_hf::hold_events()[usize::from(*crate::input::state::state_hf::mode() & 16!=0)];os_hf::apply_event(event);*os_hf::hold_triggered()=true;
});
export!(reovim_create_cursorhold_event,(events_enabled:bool)->(),_h,{
    debug_assert!(!events_enabled || super::state::queue_empty(*crate::input::state::state_hf::events()));retired::reovim_os_queue_hold();
});
export!(reovim_reset_cursorhold_wait,(change:i32)->(),_h,{*os_hf::hold_time()=0;*os_hf::hold_changed()=change;});
/// # Safety
/// Storage, streams and arguments obey the pinned native input contract.
pub unsafe fn reovim_input_available() -> usize {
    OS_INPUT_BUF.with_borrow(OsInputBuffer::available)
}
/// # Safety
/// Storage, streams and arguments obey the pinned native input contract.
pub unsafe fn reovim_input_space() -> usize {
    OS_INPUT_BUF.with_borrow(OsInputBuffer::space)
}
export!(reovim_pending_events,(events:*mut c_void)->bool,_h,{!events.is_null() && !super::state::queue_empty(events)});
export!(reovim_os_input_ready,(events:*mut c_void)->bool,h,{*crate::input::buffer::buffer_hf::filled() || reovim_input_available()!=0 || reovim_pending_events(events)});
export!(reovim_input_blocking,()->bool,_h,{*os_hf::blocking()});
export!(reovim_os_char_avail,()->bool,h,{reovim_inbuf_poll(0,ptr::null_mut())==1});
/// # Safety
/// Storage, streams and arguments obey the pinned native input contract.
pub unsafe fn reovim_os_isatty(descriptor: i32) -> bool {
    retired::reovim_os_is_terminal(descriptor)
}
export!(reovim_os_breakcheck,()->(),_h,{if *crate::input::state::state_hf::interrupted() || crate::event::loop_state::can_skip_nowait_poll(os_hf::clock()) {return;}os_hf::poll(os_hf::loop_state(),0);});
unsafe fn breakcheck(threshold: i32) {
    unsafe {
        *os_hf::breakcheck_count() += 1;
        if *os_hf::breakcheck_count() >= threshold {
            *os_hf::breakcheck_count() = 0;
            reovim_os_breakcheck();
        }
    }
}
export!(reovim_line_breakcheck,()->(),h,{breakcheck(1000);});
export!(reovim_fast_breakcheck,()->(),h,{breakcheck(10000);});
export!(reovim_veryfast_breakcheck,()->(),h,{breakcheck(100000);});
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
        if *text==b'<' {let old=text;loop {text=text.add(1);if text>=end || *text==b'>' {break;}}
    if *text!=b'>' {text=old;break;}text=text.add(1);continue;}
        if *text==key_bytes[0] {for byte in [key_bytes[0],key_bytes[3],key_bytes[4]] {reovim_input_enqueue_raw(&byte,1);}} else {reovim_input_enqueue_raw(text,1);}text=text.add(1);
    }
    let consumed=text.offset_from(keys.data) as usize;reovim_process_ctrl_c();consumed
});
export_c!(reovim_check_multiclick,(code:i32,grid:i32,row:i32,column:i32,skip:*mut bool)->u8,_h,{
    let (mask, should_skip) = MOUSE_CLICKS_STATE.with_borrow_mut(|clicks| {
        clicks.record_click(code, grid, row, column, os_hf::clock(), *os_hf::mouse_time())
    });
    if should_skip {
        *skip = true;
    }
    mask
});
export!(reovim_handle_mouse_event,(text:*mut *const u8,bytes:*mut u8,size:u32)->u32,h,{
    let mut size=size;let (code,kind)=match size {3=>(*bytes.add(2) as i32,*bytes.add(1)),6=>(*bytes.add(5) as i32,*bytes.add(4)),_=>(0,0)};
    let key_bytes=os_hf::key_bytes();
    if kind!=key_bytes[2] || !(os_hf::mouse_ranges().iter().any(|range|code>=range[0] && code<=range[1]) || code==MOUSE_MOVE) {return size;}
    if let Some((mut column, mut row, advance)) = parse_mouse_coordinates(CStr::from_ptr((*text).cast()).to_bytes()) {
        if column>=0 && row>=0 {column=column.min(*os_hf::columns()-1);row=row.min(*os_hf::rows()-1);reovim_base::editor_globals::set_mouse_grid(0);reovim_base::editor_globals::set_mouse_row(row);reovim_base::editor_globals::set_mouse_col(column);}*text=(*text).add(advance);
    }
    let mut skip=false;let modifiers=reovim_check_multiclick(code,reovim_base::editor_globals::mouse_grid(),reovim_base::editor_globals::mouse_row(),reovim_base::editor_globals::mouse_col(),&mut skip);if skip {return 0;}
    if modifiers!=0 {if *bytes.add(1)!=key_bytes[1] {ptr::copy_nonoverlapping(bytes,bytes.add(3),3);*bytes=key_bytes[0];*bytes.add(1)=key_bytes[1];*bytes.add(2)=modifiers;size+=3;} else {*bytes.add(2) |= modifiers;}}size
});
export!(reovim_input_enqueue_mouse,(code:i32,modifier:u8,grid:i32,row:i32,column:i32)->(),h,{
    let mut skip=false;let modifier=modifier | reovim_check_multiclick(code,grid,row,column,&mut skip);if skip {return;}
    let key_bytes=os_hf::key_bytes();
    let mut bytes=[0u8;7];let offset=if modifier!=0 {bytes[..3].copy_from_slice(&[key_bytes[0],key_bytes[1],modifier]);3} else {0};bytes[offset..offset+3].copy_from_slice(&[key_bytes[0],key_bytes[2],code as u8]);
    reovim_base::editor_globals::set_mouse_grid(grid);reovim_base::editor_globals::set_mouse_row(row);reovim_base::editor_globals::set_mouse_col(column);reovim_input_enqueue_raw(bytes.as_ptr(),offset+3);
});
export!(reovim_inbuf_poll,(milliseconds:i32,events:*mut c_void)->i32,h,{
    if reovim_os_input_ready(events) {return 1;}
    if milliseconds==0 && !*os_hf::eof() && crate::event::loop_state::can_skip_nowait_poll(os_hf::clock()) {return 0;}
    if reovim_base::editor_globals::do_profiling()==1 && milliseconds!=0 {os_hf::profile_start();}
    if (milliseconds== -1 || milliseconds>0) && events!= *crate::input::state::state_hf::events() && !*os_hf::eof() {*os_hf::blocking()=true;crate::event::multiqueue::reovim_multiqueue_process_events((*os_hf::blocking_events()).cast());}
    let mut remaining=milliseconds as i64;let mut before=if remaining>0 {os_hf::clock()} else {0};
    while !reovim_os_input_ready(events) && !*os_hf::eof() {
        os_hf::poll(os_hf::loop_state(),remaining);if remaining==0 {break;}else if remaining>0 {let now=os_hf::clock();remaining-=now.wrapping_sub(before).wrapping_div(1_000_000) as i64;before=now;if remaining<=0 {break;}}
    }
    *os_hf::blocking()=false;if reovim_base::editor_globals::do_profiling()==1 && milliseconds!=0 {os_hf::profile_end();}
    if reovim_os_input_ready(events) {1} else if *os_hf::eof() {-1} else {0}
});
export!(reovim_input_read_cb,(_stream:*mut c_void,bytes:*const u8,count:usize,_data:*mut c_void,eof:bool)->usize,h,{
    if eof {*os_hf::eof()=true;}debug_assert!(reovim_input_space()>=count);reovim_input_enqueue_raw(bytes,count);count
});
export_c!(reovim_process_ctrl_c,()->(),h,{
    if !reovim_base::editor_globals::ctrl_c_interrupts() {return;}
    let key_bytes=os_hf::key_bytes();
    let mod_ctrl = crate::input::buffer::buffer_hf::modifier_flags()[2] as u8;
    if OS_INPUT_BUF.with_borrow_mut(|buf| buf.scan_ctrl_c(key_bytes[0], key_bytes[1], mod_ctrl)) {
        *crate::input::state::state_hf::interrupted().cast_mut() = true;
    }
});
export_c!(reovim_push_event_key,(bytes:*mut u8,maximum:i32)->i32,_h,{
    if maximum <= 0 {
        return 0;
    }
    let dst = core::slice::from_raw_parts_mut(bytes, maximum as usize);
    push_event_key_slice(&mut *os_hf::event_index(), dst, os_hf::event_key()) as i32
});
export!(reovim_read_error_exit,()->!,_h,{
    if reovim_base::editor_globals::silent_mode() {retired::getout(0);}
    // `_()` does not translate in this build (`ENABLE_LIBINTL=OFF`).
    crate::event::lifecycle::leave::reovim_preserve_exit(c"Nvim: Error reading input, exiting...\n".as_ptr().cast())
});
unsafe fn try_read(bytes: *mut u8, maximum: i32, change: i32) -> Option<i32> {
    if maximum <= 0 || OS_INPUT_BUF.with_borrow(OsInputBuffer::available) == 0 {
        return None;
    }
    // SAFETY: Caller passes writable `bytes` of length `maximum` and live cursorhold state.
    let dst = unsafe {
        reovim_reset_cursorhold_wait(change);
        core::slice::from_raw_parts_mut(bytes, maximum as usize)
    };
    let count = OS_INPUT_BUF.with_borrow_mut(|buf| buf.read_into(dst));
    Some(count as i32)
}
export!(reovim_input_get,(bytes:*mut u8,maximum:i32,milliseconds:i32,change:i32,events:*mut c_void)->i32,h,{
    if change!= *os_hf::hold_changed() {reovim_reset_cursorhold_wait(change);}
    if let Some(count)=try_read(bytes,maximum,change) {return count;}

    let current= *crate::input::complete::host::current_buffer();
    let mapped= *current.cast::<u8>().add(BUFFER_MAPPED_OFFSET).cast::<i32>();
    if (reovim_base::editor_globals::mapped_ctrl_c() | mapped) & super::state::reovim_get_real_state()!=0 {reovim_base::editor_globals::set_ctrl_c_interrupts(false);}
    let mut result;
    if milliseconds>=0 {result=reovim_inbuf_poll(milliseconds,events);if result==0 {return 0;}}
    else {
        let started=os_hf::clock();*os_hf::hold_time()=(*os_hf::hold_time()).min(*os_hf::hold_option() as i32);result=reovim_inbuf_poll(*os_hf::hold_option() as i32-*os_hf::hold_time(),events);
        if result==0 {
            if *os_hf::stream_closed() && reovim_base::editor_globals::silent_mode() {reovim_read_error_exit();}reovim_reset_cursorhold_wait(change);
            if os_hf::trigger_hold() && !super::buffer::reovim_typebuf_changed(change) {reovim_create_cursorhold_event(events== *crate::input::state::state_hf::events());}
            else {super::buffer::reovim_before_blocking();result=reovim_inbuf_poll(-1,events);}
        } else {*os_hf::hold_time()+=(os_hf::clock().wrapping_sub(started)/1_000_000) as i32;}
    }
    reovim_base::editor_globals::set_ctrl_c_interrupts(true);if super::buffer::reovim_typebuf_changed(change) {return 0;}
    if let Some(count)=try_read(bytes,maximum,change) {return count;}
    if maximum!=0 && reovim_pending_events(events) {return reovim_push_event_key(bytes,maximum);}
    if result== -1 && milliseconds!=0 {reovim_read_error_exit();}0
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
}
