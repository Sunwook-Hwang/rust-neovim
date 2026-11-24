//! Remaining window entry points compose the established Rust window controllers.
use super::*;
#[repr(C)]
pub struct ControlHost {
    pub windows: *const WindowHost,
    pub commandline: *const crate::completion::boundary::BoundaryHost,
}
macro_rules! control {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block) => {
 /// # Safety
 /// Window/frame pointers, shared globals and callback order obey the pinned Native contract.
 #[unsafe(no_mangle)]
 pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const ControlHost)->$ret {
  unsafe {let control=&*host;let $h=&*control.windows;$body}
 }
 };
}
control!(reovim_check_lnums,(current:bool)->(),h,{super::frame::reovim_check_lnums_both(current,false,h)});
control!(reovim_check_lnums_nested,(current:bool)->(),h,{super::frame::reovim_check_lnums_both(current,true,h)});
control!(reovim_curwin_init,()->(),h,{super::frame::reovim_win_init_empty(*h.current_win,h)});
control!(reovim_frames_locked,()->bool,h,{let _=h;*retired::reovim_window_frame_lock()!=0});

pub(crate) unsafe fn frames_locked(_h: &WindowHost) -> bool {
    unsafe { *retired::reovim_window_frame_lock() != 0 }
}
control!(reovim_get_last_winid,()->i32,h,{let _=h;*retired::reovim_window_last_win_id()});
control!(reovim_window_int_cmp,(a:*const i32,b:*const i32)->i32,h,{let _=h;match (*a).cmp(&*b) {core::cmp::Ordering::Less=>-1,core::cmp::Ordering::Equal=>0,core::cmp::Ordering::Greater=>1}});
control!(reovim_last_window,(window:*mut c_void)->bool,h,{last_window(h,window)});
pub(crate) unsafe fn last_window(h: &WindowHost, window: *mut c_void) -> bool {
    unsafe {
        one_window(h, window, ptr::null_mut())
            && load::<*mut c_void>(*h.first_tab, h.tab_next).is_null()
    }
}
control!(reovim_min_rows,(tab:*mut c_void)->i32,h,{min_rows(h,tab)});
pub(crate) unsafe fn min_rows(h: &WindowHost, tab: *mut c_void) -> i32 {
    unsafe {
        if (*h.first_win).is_null() {
            return 2;
        }
        let mut total = frame_minheight(h, load(tab, h.tab_frame), ptr::null_mut())
            + tabline_height(h)
            + global_stl_height(h);
        if (if tab == *h.current_tab {
            *h.command_height
        } else {
            load::<i64>(tab, super::TAB_CH_USED)
        }) > 0
        {
            total += 1;
        }
        total
    }
}
control!(reovim_only_one_window,()->bool,h,{
 if !load::<*mut c_void>(*h.first_tab,h.tab_next).is_null(){return false;}
 let mut count=0;let mut w=*h.first_win;
 while !w.is_null(){
  let b=load::<*mut c_void>(w,h.win_buffer);
  if !b.is_null()&&(!((eval_retired::reovim_window_help_buffer(b)&&!eval_retired::reovim_window_help_buffer(*h.current_buf))||load::<bool>(w,h.win_floating)||load::<i32>(w,h.win_preview)!=0)||w==*h.current_win)&&!(h.aucmd)(w){count+=1;}
  w=load(w,h.win_next);
 }
 count<=1
});
/// # Safety
/// Host references live command-line state and windows.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_prevwin_curwin(host: *const ControlHost) -> *mut c_void {
    unsafe {
        let c = &*host;
        let h = &*c.windows;
        if crate::completion::boundary::reovim_is_in_cmdwin(c.commandline)
            && !(*h.prev_win).is_null()
        {
            *h.prev_win
        } else {
            *h.current_win
        }
    }
}
control!(reovim_win_default_scroll,(window:*mut c_void)->i64,h,{default_scroll(h,window)});
pub(crate) unsafe fn default_scroll(h: &WindowHost, window: *mut c_void) -> i64 {
    unsafe { i64::from((load::<i32>(window, h.win_view_height) / 2).max(1)) }
}
control!(reovim_win_enter,(window:*mut c_void,sync:bool)->(),h,{super::frame::reovim_win_enter_ext(window,i32::from(sync)|8|16,h)});
control!(reovim_win_locked,(window:*mut c_void)->i32,h,{i32::from(load::<bool>(window,h.win_locked))});
control!(reovim_win_setheight,(height:i32)->(),h,{super::frame::reovim_win_setheight_win(height,*h.current_win,h)});
control!(reovim_win_setwidth,(width:i32)->(),h,{super::frame::reovim_win_setwidth_win(width,*h.current_win,h)});
control!(reovim_win_valid,(window:*mut c_void)->bool,h,{valid_window(h,window)});
pub(crate) unsafe fn valid_window(h: &WindowHost, window: *mut c_void) -> bool {
    unsafe { tabpage_win_valid(h, *h.current_tab, window) }
}
control!(reovim_window_layout_lock,()->(),h,{let _=h;*retired::reovim_window_split_lock()+=1;*retired::reovim_window_close_lock()+=1;});
control!(reovim_window_layout_unlock,()->(),h,{let _=h;*retired::reovim_window_split_lock()-=1;*retired::reovim_window_close_lock()-=1;});
unsafe fn log_frame(control: &ControlHost, frame: *mut c_void) {
    unsafe {
        // `log_frame` traced through `reovim_window_frame_trace` only in debug builds (the host
        // field was NULL otherwise).
        if !cfg!(debug_assertions) {
            return;
        }
        let h = &*control.windows;
        let w = load::<*mut c_void>(frame, h.frame_win);
        retired::reovim_window_frame_trace(
            0,
            i32::from(load::<u8>(frame, h.frame_layout)),
            load(frame, h.frame_width),
            load(frame, h.frame_height),
            if w.is_null() {
                -1
            } else {
                load(w, h.win_width)
            },
            if w.is_null() {
                -1
            } else {
                load(w, h.win_height)
            },
            if w.is_null() {
                -1
            } else {
                load(w, h.win_handle)
            },
        );
        let child = load::<*mut c_void>(frame, h.frame_child);
        let next = load::<*mut c_void>(frame, h.frame_next);
        if !child.is_null() {
            retired::reovim_window_frame_trace(1, 0, 0, 0, 0, 0, 0);
            log_frame(control, child);
            if !next.is_null() {
                retired::reovim_window_frame_trace(2, 0, 0, 0, 0, 0, 0);
            }
        }
        if !next.is_null() {
            log_frame(control, next);
        }
    }
}
/// # Safety
/// The borrowed frame tree is live and trace is a non-mutating Native logging sink.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_log_frame_layout(frame: *mut c_void, host: *const ControlHost) {
    unsafe { log_frame(&*host, frame) }
}
/// # Safety
/// Output is writable for capacity usize values or null for a size query.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_control_layout(out: *mut usize, capacity: usize) -> usize {
    const DATA: &[usize] = &[
        core::mem::size_of::<ControlHost>(),
        core::mem::align_of::<ControlHost>(),
        core::mem::offset_of!(ControlHost, windows),
        core::mem::offset_of!(ControlHost, commandline),
    ];
    if !out.is_null() && capacity >= DATA.len() {
        unsafe {
            ptr::copy_nonoverlapping(DATA.as_ptr(), out, DATA.len());
        }
    }
    DATA.len()
}

pub(crate) unsafe fn only_one_window() -> bool {
    unsafe { reovim_only_one_window(crate::host_tables::window_control()) }
}

pub(crate) unsafe fn win_enter(window: *mut c_void, sync: bool) {
    unsafe { reovim_win_enter(window, sync, crate::host_tables::window_control()) }
}

pub(crate) unsafe fn win_valid(window: *mut c_void) -> bool {
    unsafe { reovim_win_valid(window, crate::host_tables::window_control()) }
}
