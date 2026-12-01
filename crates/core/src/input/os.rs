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
pub(crate) const CAPACITY: usize = (0xfff * 4) + 6;
pub(crate) const BUFFER_MAPPED_OFFSET: usize = 12496;
pub(crate) const MOUSE_MOVE: i32 = 100;
pub(crate) const INPUT_FLAGS: i32 = 1;
pub type OsHost = u8;

pub(crate) mod os_hf {
    use super::retired;
    use super::{BufferHost, MouseClicks, StateHost};
    use core::ffi::c_void;

    #[inline(always)]
    pub(crate) fn buffers() -> *const BufferHost {
        &raw const crate::input::buffer::retired::reovim_input_buffer_host
    }
    #[inline(always)]
    pub(crate) fn state() -> *const StateHost {
        &raw const crate::foundations::state_retired::reovim_state_host
    }
    #[inline(always)]
    pub(crate) fn stream() -> *mut c_void {
        (&raw mut retired::READ_STREAM).cast()
    }
    #[inline(always)]
    pub(crate) fn stream_closed() -> *const bool {
        (&raw const retired::READ_STREAM).cast()
    }
    #[inline(always)]
    pub(crate) fn used_stdin() -> *mut bool {
        (&raw mut crate::startup::globals_retired::used_stdin).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn loop_state() -> *mut c_void {
        (&raw mut crate::startup::globals_retired::main_loop).cast::<c_void>()
    }
    #[inline(always)]
    pub(crate) fn buffer() -> *mut u8 {
        (&raw mut retired::INPUT_BUFFER).cast()
    }
    #[inline(always)]
    pub(crate) fn read() -> *mut *mut u8 {
        &raw mut retired::INPUT_READ_POS
    }
    #[inline(always)]
    pub(crate) fn write() -> *mut *mut u8 {
        &raw mut retired::INPUT_WRITE_POS
    }
    #[inline(always)]
    pub(crate) fn eof() -> *mut bool {
        &raw mut retired::INPUT_EOF
    }
    #[inline(always)]
    pub(crate) fn blocking() -> *mut bool {
        &raw mut retired::BLOCKING
    }
    #[inline(always)]
    pub(crate) fn hold_time() -> *mut i32 {
        &raw mut retired::CURSORHOLD_TIME
    }
    #[inline(always)]
    pub(crate) fn hold_changed() -> *mut i32 {
        &raw mut retired::CURSORHOLD_TB_CHANGE_CNT
    }
    #[inline(always)]
    pub(crate) fn hold_option() -> *const i64 {
        (&raw const crate::startup::globals_retired::p_ut).cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn mapped_control_c() -> *const i32 {
        (&raw const crate::startup::globals_retired::mapped_ctrl_c).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn interrupt_control_c() -> *mut bool {
        (&raw mut crate::startup::globals_retired::ctrl_c_interrupts).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn silent() -> *const bool {
        (&raw const crate::startup::globals_retired::silent_mode).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn hold_triggered() -> *mut bool {
        (&raw mut crate::startup::globals_retired::did_cursorhold).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn hold_events() -> [i32; 2] {
        [retired::EVENT_CURSORHOLD, retired::EVENT_CURSORHOLDI]
    }
    #[inline(always)]
    pub(crate) fn breakcheck_count() -> *mut i32 {
        &raw mut retired::reovim_breakcheck_count
    }
    #[inline(always)]
    pub(crate) fn current_ui() -> *mut u64 {
        (&raw mut crate::startup::globals_retired::current_ui).cast::<u64>()
    }
    #[inline(always)]
    pub(crate) fn mouse_state() -> *mut MouseClicks {
        &raw mut retired::MOUSE_CLICKS
    }
    #[inline(always)]
    pub(crate) fn mouse_time() -> *const i64 {
        (&raw const crate::startup::globals_retired::p_mouset).cast::<i64>()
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
        (&raw const crate::startup::globals_retired::Columns).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn rows() -> *const i32 {
        (&raw const crate::startup::globals_retired::Rows).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn profiling() -> *const i32 {
        (&raw const crate::startup::globals_retired::do_profiling).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn blocking_events() -> *const *mut c_void {
        (&raw const crate::startup::globals_retired::ch_before_blocking_events)
            .cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn event_index() -> *mut i32 {
        &raw mut retired::EVENT_INDEX
    }
    #[inline(always)]
    pub(crate) fn event_key() -> [u8; 3] {
        [retired::K_SPECIAL, retired::KS_EXTRA, retired::KE_EVENT]
    }
    #[inline(always)]
    pub(crate) fn profile_input_wait() -> *mut u64 {
        &raw mut crate::profile_retired::reovim_profile_input_wait_time
    }
    #[inline(always)]
    pub(crate) fn profile_total_wait() -> *mut u64 {
        &raw mut crate::profile_retired::reovim_profile_wait_time
    }

    #[inline(always)]
    pub(crate) unsafe fn stream_initialize(loop_state: *mut c_void, stream: *mut c_void, fd: i32) {
        unsafe {
            crate::event::rstream::reovim_event_rstream_rstream_init_fd(
                loop_state,
                stream,
                fd,
                &raw const crate::input::edit::reovim_rstream_host,
            )
        }
    }
    #[inline(always)]
    pub(crate) unsafe fn stream_stop(stream: *mut c_void) {
        unsafe {
            crate::event::rstream::reovim_event_rstream_rstream_stop(
                stream,
                &raw const crate::input::edit::reovim_rstream_host,
            )
        }
    }
    #[inline(always)]
    pub(crate) unsafe fn stream_close(stream: *mut c_void) {
        unsafe {
            crate::event::rstream::reovim_event_rstream_rstream_may_close(
                stream,
                &raw const crate::input::edit::reovim_rstream_host,
            )
        }
    }
    #[inline(always)]
    pub(crate) unsafe fn apply_event(event: i32) {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_apply(
                event,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                false,
                *crate::input::state::state_hf::buffer(),
                crate::host_tables::autocmd_dispatch(),
            );
        }
    }
    #[inline(always)]
    pub(crate) unsafe fn clock() -> u64 {
        unsafe { crate::os_time::entry_os_hrtime() }
    }
    #[inline(always)]
    pub(crate) unsafe fn trigger_hold() -> bool {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_trigger_cursorhold(
                crate::host_tables::autocmd_dispatch(),
            )
        }
    }
    #[inline(always)]
    pub(crate) unsafe fn poll(loop_state: *mut c_void, ms: i64) -> bool {
        unsafe {
            crate::event::loop_state::reovim_event_loop_loop_poll_events(
                loop_state,
                ms,
                &raw const crate::input::edit::reovim_event_runtime_host,
            )
        }
    }
    #[inline(always)]
    pub(crate) unsafe fn coordinates(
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
    #[inline(always)]
    pub(crate) unsafe fn process_events(events: *mut c_void) {
        unsafe {
            crate::event::multiqueue::reovim_multiqueue_process_events(
                events.cast(),
                crate::allocation::host(),
            )
        }
    }
    #[inline(always)]
    pub(crate) unsafe fn preserve_exit(message: *const u8) -> ! {
        unsafe { crate::event::lifecycle::leave::reovim_preserve_exit(message.cast()) }
    }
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
    ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
        /// # Safety
        /// Storage, streams and arguments obey the pinned native input contract.
        pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const OsHost)->$ret {unsafe {let $h=&*host;let _=$h;$body}}
    }
}
macro_rules! export_c {
    ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
        /// # Safety
        /// Storage, streams and arguments obey the pinned native input contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const OsHost)->$ret {unsafe {let $h=&*host;let _=$h;$body}}
    }
}
export!(reovim_input_start,()->(),_h,{
    if !*os_hf::stream_closed() {return;}*os_hf::used_stdin()=true;os_hf::stream_initialize(os_hf::loop_state(),os_hf::stream(),0);retired::reovim_os_stream_start(os_hf::stream());
});
export!(reovim_input_stop,()->(),_h,{if *os_hf::stream_closed() {return;}os_hf::stream_stop(os_hf::stream());os_hf::stream_close(os_hf::stream());});

pub(crate) unsafe fn stop() {
    unsafe { reovim_input_stop(crate::input::hosts::os_input()) }
}
export!(reovim_cursorhold_event,(_arguments:*mut *mut c_void)->(),_h,{
    let event=os_hf::hold_events()[usize::from(*crate::input::state::state_hf::mode() & 16!=0)];os_hf::apply_event(event);*os_hf::hold_triggered()=true;
});
export!(reovim_create_cursorhold_event,(events_enabled:bool)->(),_h,{
    debug_assert!(!events_enabled || (*os_hf::state()).queue_empty(*crate::input::state::state_hf::events()));retired::reovim_os_queue_hold();
});
export!(reovim_reset_cursorhold_wait,(change:i32)->(),_h,{*os_hf::hold_time()=0;*os_hf::hold_changed()=change;});
export!(reovim_input_available,()->usize,_h,{(*os_hf::write()).offset_from(*os_hf::read()) as usize});
export!(reovim_input_space,()->usize,_h,{os_hf::buffer().add(CAPACITY).offset_from(*os_hf::write()) as usize});
export!(reovim_pending_events,(events:*mut c_void)->bool,_h,{!events.is_null() && !(*os_hf::state()).queue_empty(events)});
export!(reovim_os_input_ready,(events:*mut c_void)->bool,h,{*crate::input::buffer::buffer_hf::filled() || reovim_input_available(h)!=0 || reovim_pending_events(events,h)});
export!(reovim_input_blocking,()->bool,_h,{*os_hf::blocking()});
export!(reovim_os_char_avail,()->bool,h,{reovim_inbuf_poll(0,ptr::null_mut(),h)==1});
export!(reovim_os_isatty,(descriptor:i32)->bool,_h,{retired::reovim_os_is_terminal(descriptor)});
export!(reovim_os_breakcheck,()->(),_h,{if *crate::input::state::state_hf::interrupted() || crate::event::loop_state::can_skip_nowait_poll(os_hf::clock()) {return;}os_hf::poll(os_hf::loop_state(),0);});
unsafe fn breakcheck(h: &OsHost, threshold: i32) {
    unsafe {
        *os_hf::breakcheck_count() += 1;
        if *os_hf::breakcheck_count() >= threshold {
            *os_hf::breakcheck_count() = 0;
            reovim_os_breakcheck(h);
        }
    }
}
export!(reovim_line_breakcheck,()->(),h,{breakcheck(h,1000);});
export!(reovim_fast_breakcheck,()->(),h,{breakcheck(h,10000);});
export!(reovim_veryfast_breakcheck,()->(),h,{breakcheck(h,100000);});
export_c!(reovim_input_enqueue_raw,(data:*const u8,size:usize)->(),h,{
    if *os_hf::read()>os_hf::buffer() {let available=reovim_input_available(h);ptr::copy(*os_hf::read(),os_hf::buffer(),available);*os_hf::read()=os_hf::buffer();*os_hf::write()=os_hf::buffer().add(available);}
    let size=size.min(reovim_input_space(h));ptr::copy_nonoverlapping(data,*os_hf::write(),size);*os_hf::write()=(*os_hf::write()).add(size);
});
export!(reovim_input_enqueue,(channel:u64,keys:crate::decoration::ApiString)->usize,h,{
    *os_hf::current_ui()=channel;let mut text=keys.data.cast_const();let end=text.add(keys.size);
    let key_bytes=os_hf::key_bytes();
    while reovim_input_space(h)>=19 && text<end {
        let mut bytes=[0u8;19];let mut size=crate::keycodes::reovim_trans_special(&mut text,end.offset_from(text) as usize,bytes.as_mut_ptr(),INPUT_FLAGS,true,ptr::null_mut(),crate::input::buffer::buffer_hf::keys());
        if size>0 {size=reovim_handle_mouse_event(&mut text,bytes.as_mut_ptr(),size,h);if size>0 {reovim_input_enqueue_raw(bytes.as_ptr(),size as usize,h);}continue;}
        if *text==b'<' {let old=text;loop {text=text.add(1);if text>=end || *text==b'>' {break;}}
    if *text!=b'>' {text=old;break;}text=text.add(1);continue;}
        if *text==key_bytes[0] {for byte in [key_bytes[0],key_bytes[3],key_bytes[4]] {reovim_input_enqueue_raw(&byte,1,h);}} else {reovim_input_enqueue_raw(text,1,h);}text=text.add(1);
    }
    let consumed=text.offset_from(keys.data) as usize;reovim_process_ctrl_c(h);consumed
});
export_c!(reovim_check_multiclick,(code:i32,grid:i32,row:i32,column:i32,skip:*mut bool)->u8,_h,{
    let range=os_hf::mouse_ranges()[2];if code>=range[0] && code<=range[1] {return 0;}
    let clicks=os_hf::mouse_state();let stationary=(*clicks).grid==grid && (*clicks).column==column && (*clicks).row==row;
    if code==MOUSE_MOVE {if stationary {*skip=true;return 0;}}
    else if os_hf::mouse_clicks().contains(&code) {
        let time=os_hf::clock();let difference=time.wrapping_sub((*clicks).time);let limit=(*os_hf::mouse_time() as u64).wrapping_mul(1_000_000);
        if code==(*clicks).code && stationary && difference<limit && (*clicks).count!=4 {(*clicks).count+=1;} else {(*clicks).count=1;}(*clicks).code=code;(*clicks).time=time;
    }
    (*clicks).grid=grid;(*clicks).column=column;(*clicks).row=row;
    let click_modifiers=os_hf::click_modifiers();
    if code==MOUSE_MOVE {0} else {match (*clicks).count {2=>click_modifiers[0],3=>click_modifiers[1],4=>click_modifiers[2],_=>0}}
});
export!(reovim_handle_mouse_event,(text:*mut *const u8,bytes:*mut u8,size:u32)->u32,h,{
    let mut size=size;let (code,kind)=match size {3=>(*bytes.add(2) as i32,*bytes.add(1)),6=>(*bytes.add(5) as i32,*bytes.add(4)),_=>(0,0)};
    let key_bytes=os_hf::key_bytes();
    if kind!=key_bytes[2] || !(os_hf::mouse_ranges().iter().any(|range|code>=range[0] && code<=range[1]) || code==MOUSE_MOVE) {return size;}
    let mut column=0;let mut row=0;let mut advance=0;
    if os_hf::coordinates(*text,&mut column,&mut row,&mut advance)!= -1 && advance!=0 {
        if column>=0 && row>=0 {column=column.min(*os_hf::columns()-1);row=row.min(*os_hf::rows()-1);*crate::input::buffer::buffer_hf::mouse_grid().cast_mut()=0;*crate::input::buffer::buffer_hf::mouse_row().cast_mut()=row;*crate::input::buffer::buffer_hf::mouse_column().cast_mut()=column;}*text=(*text).add(advance as usize);
    }
    let mut skip=false;let modifiers=reovim_check_multiclick(code,*crate::input::buffer::buffer_hf::mouse_grid(),*crate::input::buffer::buffer_hf::mouse_row(),*crate::input::buffer::buffer_hf::mouse_column(),&mut skip,h);if skip {return 0;}
    if modifiers!=0 {if *bytes.add(1)!=key_bytes[1] {ptr::copy_nonoverlapping(bytes,bytes.add(3),3);*bytes=key_bytes[0];*bytes.add(1)=key_bytes[1];*bytes.add(2)=modifiers;size+=3;} else {*bytes.add(2) |= modifiers;}}size
});
export!(reovim_input_enqueue_mouse,(code:i32,modifier:u8,grid:i32,row:i32,column:i32)->(),h,{
    let mut skip=false;let modifier=modifier | reovim_check_multiclick(code,grid,row,column,&mut skip,h);if skip {return;}
    let key_bytes=os_hf::key_bytes();
    let mut bytes=[0u8;7];let offset=if modifier!=0 {bytes[..3].copy_from_slice(&[key_bytes[0],key_bytes[1],modifier]);3} else {0};bytes[offset..offset+3].copy_from_slice(&[key_bytes[0],key_bytes[2],code as u8]);
    *crate::input::buffer::buffer_hf::mouse_grid().cast_mut()=grid;*crate::input::buffer::buffer_hf::mouse_row().cast_mut()=row;*crate::input::buffer::buffer_hf::mouse_column().cast_mut()=column;reovim_input_enqueue_raw(bytes.as_ptr(),offset+3,h);
});
export!(reovim_inbuf_poll,(milliseconds:i32,events:*mut c_void)->i32,h,{
    if reovim_os_input_ready(events,h) {return 1;}
    if milliseconds==0 && !*os_hf::eof() && crate::event::loop_state::can_skip_nowait_poll(os_hf::clock()) {return 0;}
    if *os_hf::profiling()==1 && milliseconds!=0 {os_hf::profile_start();}
    if (milliseconds== -1 || milliseconds>0) && events!= *crate::input::state::state_hf::events() && !*os_hf::eof() {*os_hf::blocking()=true;os_hf::process_events(*os_hf::blocking_events());}
    let mut remaining=milliseconds as i64;let mut before=if remaining>0 {os_hf::clock()} else {0};
    while !reovim_os_input_ready(events,h) && !*os_hf::eof() {
        os_hf::poll(os_hf::loop_state(),remaining);if remaining==0 {break;}else if remaining>0 {let now=os_hf::clock();remaining-=now.wrapping_sub(before).wrapping_div(1_000_000) as i64;before=now;if remaining<=0 {break;}}
    }
    *os_hf::blocking()=false;if *os_hf::profiling()==1 && milliseconds!=0 {os_hf::profile_end();}
    if reovim_os_input_ready(events,h) {1} else if *os_hf::eof() {-1} else {0}
});
export!(reovim_input_read_cb,(_stream:*mut c_void,bytes:*const u8,count:usize,_data:*mut c_void,eof:bool)->usize,h,{
    if eof {*os_hf::eof()=true;}debug_assert!(reovim_input_space(h)>=count);reovim_input_enqueue_raw(bytes,count,h);count
});
export_c!(reovim_process_ctrl_c,()->(),h,{
    if !*os_hf::interrupt_control_c() {return;}
    let key_bytes=os_hf::key_bytes();
    let available=reovim_input_available(h);let mut index=available as isize-1;
    while index>=0 {
        let byte= *(*os_hf::read()).offset(index);
        if byte==3 || (byte==b'C' && index>=3 && *(*os_hf::read()).offset(index-3)==key_bytes[0] && *(*os_hf::read()).offset(index-2)==key_bytes[1] && *(*os_hf::read()).offset(index-1)==crate::input::buffer::buffer_hf::modifier_flags()[2] as u8) {*(*os_hf::read()).offset(index)=3;*crate::input::state::state_hf::interrupted().cast_mut()=true;break;}index-=1;
    }
    if *crate::input::state::state_hf::interrupted() && index>0 {*os_hf::read()=(*os_hf::read()).offset(index);}
});
export_c!(reovim_push_event_key,(bytes:*mut u8,maximum:i32)->i32,_h,{
    let mut count=0;let event_key=os_hf::event_key();loop {*bytes.add(count)=event_key[*os_hf::event_index() as usize];count+=1;*os_hf::event_index()=(*os_hf::event_index()+1)%3;if *os_hf::event_index()==0 || count>=maximum as usize {break;}}count as i32
});
export!(reovim_read_error_exit,()->!,_h,{
    if *os_hf::silent() {retired::getout(0);}
    // `_()` does not translate in this build (`ENABLE_LIBINTL=OFF`).
    os_hf::preserve_exit(c"Nvim: Error reading input, exiting...\n".as_ptr().cast())
});
unsafe fn try_read(h: &OsHost, bytes: *mut u8, maximum: i32, change: i32) -> Option<i32> {
    unsafe {
        let available = reovim_input_available(h);
        if maximum == 0 || available == 0 {
            return None;
        }
        reovim_reset_cursorhold_wait(change, h);
        let count = (maximum as usize).min(available);
        ptr::copy_nonoverlapping(*os_hf::read(), bytes, count);
        *os_hf::read() = (*os_hf::read()).add(count);
        Some(count as i32)
    }
}
export!(reovim_input_get,(bytes:*mut u8,maximum:i32,milliseconds:i32,change:i32,events:*mut c_void)->i32,h,{
    if change!= *os_hf::hold_changed() {reovim_reset_cursorhold_wait(change,h);}
    if let Some(count)=try_read(h,bytes,maximum,change) {return count;}

    let current= *(*crate::input::buffer::buffer_hf::completion()).current_buffer();
    let mapped= *current.cast::<u8>().add(BUFFER_MAPPED_OFFSET).cast::<i32>();
    if (*os_hf::mapped_control_c() | mapped) & super::state::reovim_get_real_state(os_hf::state())!=0 {*os_hf::interrupt_control_c()=false;}
    let mut result;
    if milliseconds>=0 {result=reovim_inbuf_poll(milliseconds,events,h);if result==0 {return 0;}}
    else {
        let started=os_hf::clock();*os_hf::hold_time()=(*os_hf::hold_time()).min(*os_hf::hold_option() as i32);result=reovim_inbuf_poll(*os_hf::hold_option() as i32-*os_hf::hold_time(),events,h);
        if result==0 {
            if *os_hf::stream_closed() && *os_hf::silent() {reovim_read_error_exit(h);}reovim_reset_cursorhold_wait(change,h);
            if os_hf::trigger_hold() && !super::buffer::reovim_typebuf_changed(change,os_hf::buffers()) {reovim_create_cursorhold_event(events== *crate::input::state::state_hf::events(),h);}
            else {super::buffer::reovim_before_blocking(os_hf::buffers());result=reovim_inbuf_poll(-1,events,h);}
        } else {*os_hf::hold_time()+=(os_hf::clock().wrapping_sub(started)/1_000_000) as i32;}
    }
    *os_hf::interrupt_control_c()=true;if super::buffer::reovim_typebuf_changed(change,os_hf::buffers()) {return 0;}
    if let Some(count)=try_read(h,bytes,maximum,change) {return count;}
    if maximum!=0 && reovim_pending_events(events,h) {return reovim_push_event_key(bytes,maximum,h);}
    if result== -1 && milliseconds!=0 {reovim_read_error_exit(h);}0
});

pub(crate) unsafe fn input_start() {
    unsafe { reovim_input_start(crate::input::hosts::os_input()) }
}

pub(crate) unsafe fn line_breakcheck() {
    unsafe { reovim_line_breakcheck(crate::input::hosts::os_input()) }
}

pub(crate) unsafe fn os_breakcheck() {
    unsafe { reovim_os_breakcheck(crate::input::hosts::os_input()) }
}
