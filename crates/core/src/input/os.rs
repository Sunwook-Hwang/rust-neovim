//! OS input buffers and polling keep native stream and event ownership.
#[path = "os_retired.rs"]
pub(crate) mod retired;

use super::{buffer::BufferHost, state::StateHost};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct MouseClicks {
    pub count: i32,
    pub code: i32,
    pub grid: i32,
    pub column: i32,
    pub row: i32,
    pub time: u64,
}
#[repr(C)]
pub struct OsHost {
    pub buffers: *const BufferHost,
    pub state: *const StateHost,
    pub stream: *mut c_void,
    pub stream_closed: *const bool,
    pub used_stdin: *mut bool,
    pub loop_state: *mut c_void,
    pub buffer: *mut u8,
    pub capacity: usize,
    pub read: *mut *mut u8,
    pub write: *mut *mut u8,
    pub eof: *mut bool,
    pub blocking: *mut bool,
    pub hold_time: *mut i32,
    pub hold_changed: *mut i32,
    pub hold_option: *const i64,
    pub mapped_control_c: *const i32,
    pub buffer_mapped_offset: usize,
    pub interrupt_control_c: *mut bool,
    pub silent: *const bool,
    pub hold_triggered: *mut bool,
    pub hold_events: [i32; 2],
    pub stream_start: unsafe extern "C" fn(*mut c_void),
    pub queue_hold: unsafe extern "C" fn(),
    pub breakcheck_count: *mut i32,
    pub is_terminal: unsafe extern "C" fn(i32) -> bool,
    pub current_ui: *mut u64,
    pub mouse_state: *mut MouseClicks,
    pub mouse_time: *const i64,
    pub mouse_ranges: [[i32; 2]; 3],
    pub mouse_move: i32,
    pub mouse_clicks: [i32; 5],
    pub click_modifiers: [u8; 3],
    pub input_flags: i32,
    pub key_bytes: [u8; 5],
    pub columns: *const i32,
    pub rows: *const i32,
    pub profiling: *const i32,
    pub blocking_events: *const *mut c_void,
    pub log_wait: unsafe extern "C" fn(bool),
    pub event_index: *mut i32,
    pub event_key: [u8; 3],
    pub quit: unsafe extern "C" fn(i32) -> !,
    pub translate: unsafe extern "C" fn(*const u8) -> *const u8,
    pub profile_input_wait: *mut u64,
    pub profile_total_wait: *mut u64,
}
impl OsHost {
    #[inline]
    pub(crate) unsafe fn stream_initialize(
        &self,
        loop_state: *mut c_void,
        stream: *mut c_void,
        fd: i32,
    ) {
        unsafe {
            crate::event::rstream::reovim_event_rstream_rstream_init_fd(
                loop_state,
                stream,
                fd,
                &raw const crate::input::edit::reovim_rstream_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn stream_stop(&self, stream: *mut c_void) {
        unsafe {
            crate::event::rstream::reovim_event_rstream_rstream_stop(
                stream,
                &raw const crate::input::edit::reovim_rstream_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn stream_close(&self, stream: *mut c_void) {
        unsafe {
            crate::event::rstream::reovim_event_rstream_rstream_may_close(
                stream,
                &raw const crate::input::edit::reovim_rstream_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn apply_event(&self, event: i32) {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_apply(
                event,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                false,
                *(*self.state).buffer,
                crate::host_tables::autocmd_dispatch(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn clock(&self) -> u64 {
        unsafe { crate::os_time::entry_os_hrtime() }
    }
    #[inline]
    pub(crate) unsafe fn trigger_hold(&self) -> bool {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_trigger_cursorhold(
                crate::host_tables::autocmd_dispatch(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn poll(&self, loop_state: *mut c_void, ms: i64) -> bool {
        unsafe {
            crate::event::loop_state::reovim_event_loop_loop_poll_events(
                loop_state,
                ms,
                &raw const crate::input::edit::reovim_event_runtime_host,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn coordinates(
        &self,
        text: *const u8,
        column: *mut i32,
        row: *mut i32,
        advance: *mut i32,
    ) -> i32 {
        unsafe {
            if *text != b'<' {
                return 0;
            }
            let mut p = text.add(1);
            let parse_int = |ptr: &mut *const u8| -> Option<i32> {
                while matches!(**ptr, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
                    *ptr = ptr.add(1);
                }
                let neg = if **ptr == b'-' {
                    *ptr = ptr.add(1);
                    true
                } else {
                    if **ptr == b'+' {
                        *ptr = ptr.add(1);
                    }
                    false
                };
                if !(**ptr).is_ascii_digit() {
                    return None;
                }
                let mut val = 0i32;
                while (**ptr).is_ascii_digit() {
                    val = val.wrapping_mul(10).wrapping_add((**ptr - b'0') as i32);
                    *ptr = ptr.add(1);
                }
                Some(if neg { val.wrapping_neg() } else { val })
            };
            let Some(c) = parse_int(&mut p) else {
                return 0;
            };
            if *p != b',' {
                return 1;
            }
            p = p.add(1);
            let Some(r) = parse_int(&mut p) else {
                *column = c;
                return 1;
            };
            *column = c;
            *row = r;
            if *p != b'>' {
                return 2;
            }
            p = p.add(1);
            *advance = p.offset_from(text) as i32;
            2
        }
    }
    #[inline]
    pub(crate) unsafe fn process_events(&self, events: *mut c_void) {
        unsafe {
            crate::event::multiqueue::reovim_multiqueue_process_events(
                events.cast(),
                crate::allocation::host(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn preserve_exit(&self, message: *const u8) -> ! {
        unsafe { crate::event::lifecycle::leave::reovim_preserve_exit(message.cast()) }
    }
    #[inline]
    pub(crate) unsafe fn profile_start(&self) {
        unsafe {
            crate::profile::reovim_profile_input_start(
                self.profile_input_wait,
                crate::os_time::entry_os_hrtime,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn profile_end(&self) {
        unsafe {
            crate::profile::reovim_profile_input_end(
                self.profile_input_wait,
                self.profile_total_wait,
                crate::os_time::entry_os_hrtime,
            )
        }
    }
}

macro_rules! export {
    ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
        /// # Safety
        /// Storage, streams and arguments obey the pinned native input contract.
        pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const OsHost)->$ret {unsafe {let $h=&*host;$body}}
    }
}
macro_rules! export_c {
    ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
        /// # Safety
        /// Storage, streams and arguments obey the pinned native input contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const OsHost)->$ret {unsafe {let $h=&*host;$body}}
    }
}
export!(reovim_input_start,()->(),h,{
    if !*h.stream_closed {return;}*h.used_stdin=true;h.stream_initialize(h.loop_state,h.stream,0);(h.stream_start)(h.stream);
});
export!(reovim_input_stop,()->(),h,{if *h.stream_closed {return;}h.stream_stop(h.stream);h.stream_close(h.stream);});

pub(crate) unsafe fn stop() {
    unsafe { reovim_input_stop(crate::runtime::os_input_host()) }
}
export!(reovim_cursorhold_event,(_arguments:*mut *mut c_void)->(),h,{
    let event=h.hold_events[usize::from(*(*h.state).mode & 16!=0)];h.apply_event(event);*h.hold_triggered=true;
});
export!(reovim_create_cursorhold_event,(events_enabled:bool)->(),h,{
    debug_assert!(!events_enabled || (*h.state).queue_empty(*(*h.state).events));(h.queue_hold)();
});
export!(reovim_reset_cursorhold_wait,(change:i32)->(),h,{*h.hold_time=0;*h.hold_changed=change;});
export!(reovim_input_available,()->usize,h,{(*h.write).offset_from(*h.read) as usize});
export!(reovim_input_space,()->usize,h,{h.buffer.add(h.capacity).offset_from(*h.write) as usize});
export!(reovim_pending_events,(events:*mut c_void)->bool,h,{!events.is_null() && !(*h.state).queue_empty(events)});
export!(reovim_os_input_ready,(events:*mut c_void)->bool,h,{*(*h.buffers).filled || reovim_input_available(h)!=0 || reovim_pending_events(events,h)});
export!(reovim_input_blocking,()->bool,h,{*h.blocking});
export!(reovim_os_char_avail,()->bool,h,{reovim_inbuf_poll(0,ptr::null_mut(),h)==1});
export!(reovim_os_isatty,(descriptor:i32)->bool,h,{(h.is_terminal)(descriptor)});
export!(reovim_os_breakcheck,()->(),h,{if *(*h.state).interrupted {return;}h.poll(h.loop_state,0);});
unsafe fn breakcheck(h: &OsHost, threshold: i32) {
    unsafe {
        *h.breakcheck_count += 1;
        if *h.breakcheck_count >= threshold {
            *h.breakcheck_count = 0;
            reovim_os_breakcheck(h);
        }
    }
}
export!(reovim_line_breakcheck,()->(),h,{breakcheck(h,1000);});
export!(reovim_fast_breakcheck,()->(),h,{breakcheck(h,10000);});
export!(reovim_veryfast_breakcheck,()->(),h,{breakcheck(h,100000);});
export_c!(reovim_input_enqueue_raw,(data:*const u8,size:usize)->(),h,{
    if *h.read>h.buffer {let available=reovim_input_available(h);ptr::copy(*h.read,h.buffer,available);*h.read=h.buffer;*h.write=h.buffer.add(available);}
    let size=size.min(reovim_input_space(h));ptr::copy_nonoverlapping(data,*h.write,size);*h.write=(*h.write).add(size);
});
export!(reovim_input_enqueue,(channel:u64,keys:crate::decoration::ApiString)->usize,h,{
    *h.current_ui=channel;let mut text=keys.data.cast_const();let end=text.add(keys.size);
    while reovim_input_space(h)>=19 && text<end {
        let mut bytes=[0u8;19];let mut size=crate::keycodes::reovim_trans_special(&mut text,end.offset_from(text) as usize,bytes.as_mut_ptr(),h.input_flags,true,ptr::null_mut(),(*h.buffers).keys);
        if size>0 {size=reovim_handle_mouse_event(&mut text,bytes.as_mut_ptr(),size,h);if size>0 {reovim_input_enqueue_raw(bytes.as_ptr(),size as usize,h);}continue;}
        if *text==b'<' {let old=text;loop {text=text.add(1);if text>=end || *text==b'>' {break;}}
    if *text!=b'>' {text=old;break;}text=text.add(1);continue;}
        if *text==h.key_bytes[0] {for byte in [h.key_bytes[0],h.key_bytes[3],h.key_bytes[4]] {reovim_input_enqueue_raw(&byte,1,h);}} else {reovim_input_enqueue_raw(text,1,h);}text=text.add(1);
    }
    let consumed=text.offset_from(keys.data) as usize;reovim_process_ctrl_c(h);consumed
});
export_c!(reovim_check_multiclick,(code:i32,grid:i32,row:i32,column:i32,skip:*mut bool)->u8,h,{
    let range=h.mouse_ranges[2];if code>=range[0] && code<=range[1] {return 0;}
    let clicks=h.mouse_state;let stationary=(*clicks).grid==grid && (*clicks).column==column && (*clicks).row==row;
    if code==h.mouse_move {if stationary {*skip=true;return 0;}}
    else if h.mouse_clicks.contains(&code) {
        let time=h.clock();let difference=time.wrapping_sub((*clicks).time);let limit=(*h.mouse_time as u64).wrapping_mul(1_000_000);
        if code==(*clicks).code && stationary && difference<limit && (*clicks).count!=4 {(*clicks).count+=1;} else {(*clicks).count=1;}(*clicks).code=code;(*clicks).time=time;
    }
    (*clicks).grid=grid;(*clicks).column=column;(*clicks).row=row;
    if code==h.mouse_move {0} else {match (*clicks).count {2=>h.click_modifiers[0],3=>h.click_modifiers[1],4=>h.click_modifiers[2],_=>0}}
});
export!(reovim_handle_mouse_event,(text:*mut *const u8,bytes:*mut u8,size:u32)->u32,h,{
    let mut size=size;let (code,kind)=match size {3=>(*bytes.add(2) as i32,*bytes.add(1)),6=>(*bytes.add(5) as i32,*bytes.add(4)),_=>(0,0)};
    if kind!=h.key_bytes[2] || !(h.mouse_ranges.iter().any(|range|code>=range[0] && code<=range[1]) || code==h.mouse_move) {return size;}
    let mut column=0;let mut row=0;let mut advance=0;let buffers=&*h.buffers;
    if h.coordinates(*text,&mut column,&mut row,&mut advance)!= -1 && advance!=0 {
        if column>=0 && row>=0 {column=column.min(*h.columns-1);row=row.min(*h.rows-1);*buffers.mouse_grid.cast_mut()=0;*buffers.mouse_row.cast_mut()=row;*buffers.mouse_column.cast_mut()=column;}*text=(*text).add(advance as usize);
    }
    let mut skip=false;let modifiers=reovim_check_multiclick(code,*buffers.mouse_grid,*buffers.mouse_row,*buffers.mouse_column,&mut skip,h);if skip {return 0;}
    if modifiers!=0 {if *bytes.add(1)!=h.key_bytes[1] {ptr::copy_nonoverlapping(bytes,bytes.add(3),3);*bytes=h.key_bytes[0];*bytes.add(1)=h.key_bytes[1];*bytes.add(2)=modifiers;size+=3;} else {*bytes.add(2) |= modifiers;}}size
});
export!(reovim_input_enqueue_mouse,(code:i32,modifier:u8,grid:i32,row:i32,column:i32)->(),h,{
    let mut skip=false;let modifier=modifier | reovim_check_multiclick(code,grid,row,column,&mut skip,h);if skip {return;}
    let mut bytes=[0u8;7];let offset=if modifier!=0 {bytes[..3].copy_from_slice(&[h.key_bytes[0],h.key_bytes[1],modifier]);3} else {0};bytes[offset..offset+3].copy_from_slice(&[h.key_bytes[0],h.key_bytes[2],code as u8]);
    let buffers=&*h.buffers;*buffers.mouse_grid.cast_mut()=grid;*buffers.mouse_row.cast_mut()=row;*buffers.mouse_column.cast_mut()=column;reovim_input_enqueue_raw(bytes.as_ptr(),offset+3,h);
});
export!(reovim_inbuf_poll,(milliseconds:i32,events:*mut c_void)->i32,h,{
    if reovim_os_input_ready(events,h) {return 1;}
    if *h.profiling==1 && milliseconds!=0 {h.profile_start();}
    if (milliseconds== -1 || milliseconds>0) && events!= *(*h.state).events && !*h.eof {*h.blocking=true;h.process_events(*h.blocking_events);}
    (h.log_wait)(!events.is_null());let mut remaining=milliseconds as i64;let mut before=if remaining>0 {h.clock()} else {0};
    while !reovim_os_input_ready(events,h) && !*h.eof {
        h.poll(h.loop_state,remaining);if remaining==0 {break;}else if remaining>0 {let now=h.clock();remaining-=now.wrapping_sub(before).wrapping_div(1_000_000) as i64;before=now;if remaining<=0 {break;}}
    }
    *h.blocking=false;if *h.profiling==1 && milliseconds!=0 {h.profile_end();}
    if reovim_os_input_ready(events,h) {1} else if *h.eof {-1} else {0}
});
export!(reovim_input_read_cb,(_stream:*mut c_void,bytes:*const u8,count:usize,_data:*mut c_void,eof:bool)->usize,h,{
    if eof {*h.eof=true;}debug_assert!(reovim_input_space(h)>=count);reovim_input_enqueue_raw(bytes,count,h);count
});
export_c!(reovim_process_ctrl_c,()->(),h,{
    if !*h.interrupt_control_c {return;}
    let available=reovim_input_available(h);let mut index=available as isize-1;
    while index>=0 {
        let byte= *(*h.read).offset(index);
        if byte==3 || (byte==b'C' && index>=3 && *(*h.read).offset(index-3)==h.key_bytes[0] && *(*h.read).offset(index-2)==h.key_bytes[1] && *(*h.read).offset(index-1)==(*h.buffers).modifier_flags[2] as u8) {*(*h.read).offset(index)=3;*(*h.state).interrupted.cast_mut()=true;break;}index-=1;
    }
    if *(*h.state).interrupted && index>0 {*h.read=(*h.read).offset(index);}
});
export_c!(reovim_push_event_key,(bytes:*mut u8,maximum:i32)->i32,h,{
    let mut count=0;loop {*bytes.add(count)=h.event_key[*h.event_index as usize];count+=1;*h.event_index=(*h.event_index+1)%3;if *h.event_index==0 || count>=maximum as usize {break;}}count as i32
});
export!(reovim_read_error_exit,()->!,h,{
    if *h.silent {(h.quit)(0);}h.preserve_exit((h.translate)(c"Nvim: Error reading input, exiting...\n".as_ptr().cast()))
});
unsafe fn try_read(h: &OsHost, bytes: *mut u8, maximum: i32, change: i32) -> Option<i32> {
    unsafe {
        let available = reovim_input_available(h);
        if maximum == 0 || available == 0 {
            return None;
        }
        reovim_reset_cursorhold_wait(change, h);
        let count = (maximum as usize).min(available);
        ptr::copy_nonoverlapping(*h.read, bytes, count);
        *h.read = (*h.read).add(count);
        Some(count as i32)
    }
}
export!(reovim_input_get,(bytes:*mut u8,maximum:i32,milliseconds:i32,change:i32,events:*mut c_void)->i32,h,{
    if change!= *h.hold_changed {reovim_reset_cursorhold_wait(change,h);}
    if let Some(count)=try_read(h,bytes,maximum,change) {return count;}
    let buffers=&*h.buffers;
    let current= *(*buffers.completion).current_buffer;
    let mapped= *current.cast::<u8>().add(h.buffer_mapped_offset).cast::<i32>();
    if (*h.mapped_control_c | mapped) & super::state::reovim_get_real_state(h.state)!=0 {*h.interrupt_control_c=false;}
    let mut result;
    if milliseconds>=0 {result=reovim_inbuf_poll(milliseconds,events,h);if result==0 {return 0;}}
    else {
        let started=h.clock();*h.hold_time=(*h.hold_time).min(*h.hold_option as i32);result=reovim_inbuf_poll(*h.hold_option as i32-*h.hold_time,events,h);
        if result==0 {
            if *h.stream_closed && *h.silent {reovim_read_error_exit(h);}reovim_reset_cursorhold_wait(change,h);
            if h.trigger_hold() && !super::buffer::reovim_typebuf_changed(change,h.buffers) {reovim_create_cursorhold_event(events== *(*h.state).events,h);}
            else {super::buffer::reovim_before_blocking(h.buffers);result=reovim_inbuf_poll(-1,events,h);}
        } else {*h.hold_time+=(h.clock().wrapping_sub(started)/1_000_000) as i32;}
    }
    *h.interrupt_control_c=true;if super::buffer::reovim_typebuf_changed(change,h.buffers) {return 0;}
    if let Some(count)=try_read(h,bytes,maximum,change) {return count;}
    if maximum!=0 && reovim_pending_events(events,h) {return reovim_push_event_key(bytes,maximum,h);}
    if result== -1 && milliseconds!=0 {reovim_read_error_exit(h);}0
});

pub(crate) unsafe fn input_start() {
    unsafe { reovim_input_start(crate::host_tables::os_input()) }
}

pub(crate) unsafe fn line_breakcheck() {
    unsafe { reovim_line_breakcheck(crate::host_tables::os_input()) }
}

pub(crate) unsafe fn os_breakcheck() {
    unsafe { reovim_os_breakcheck(crate::host_tables::os_input()) }
}
