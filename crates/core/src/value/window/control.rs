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
  unsafe {let control=&*host;#[allow(unused_variables)] let $h=&*control.windows;$body}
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
            && load::<*mut c_void>(*h.first_tab, crate::value::window::TAB_NEXT).is_null()
    }
}
control!(reovim_min_rows,(tab:*mut c_void)->i32,h,{min_rows(h,tab)});
pub(crate) unsafe fn min_rows(h: &WindowHost, tab: *mut c_void) -> i32 {
    unsafe {
        if (*h.first_win).is_null() {
            return 2;
        }
        let mut total = frame_minheight(
            h,
            load(tab, crate::value::window::TAB_FRAME),
            ptr::null_mut(),
        ) + tabline_height(h)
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
 if !load::<*mut c_void>(*h.first_tab,crate::value::window::TAB_NEXT).is_null(){return false;}
 let mut count=0;let mut w=*h.first_win;
 while !w.is_null(){
  let b=load::<*mut c_void>(w,crate::value::window::WIN_BUFFER);
  if !b.is_null()&&(!((eval_retired::reovim_window_help_buffer(b)&&!eval_retired::reovim_window_help_buffer(*h.current_buf))||load::<bool>(w,crate::value::window::WIN_FLOATING)||load::<i32>(w,crate::value::window::WIN_PREVIEW)!=0)||w==*h.current_win)&&!crate::value::window::eval_retired::reovim_window_aucmd(w){count+=1;}
  w=load(w,crate::value::window::WIN_NEXT);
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
pub(crate) unsafe fn default_scroll(_h: &WindowHost, window: *mut c_void) -> i64 {
    unsafe { i64::from((load::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT) / 2).max(1)) }
}
control!(reovim_win_enter,(window:*mut c_void,sync:bool)->(),h,{super::frame::reovim_win_enter_ext(window,i32::from(sync)|8|16,h)});
control!(reovim_win_locked,(window:*mut c_void)->i32,h,{i32::from(load::<bool>(window,crate::value::window::WIN_LOCKED))});
control!(reovim_win_setheight,(height:i32)->(),h,{super::frame::reovim_win_setheight_win(height,*h.current_win,h)});
control!(reovim_win_setwidth,(width:i32)->(),h,{super::frame::reovim_win_setwidth_win(width,*h.current_win,h)});
control!(reovim_win_valid,(window:*mut c_void)->bool,h,{valid_window(h,window)});
pub(crate) unsafe fn valid_window(h: &WindowHost, window: *mut c_void) -> bool {
    unsafe { tabpage_win_valid(h, *h.current_tab, window) }
}
control!(reovim_window_layout_lock,()->(),h,{let _=h;*retired::reovim_window_split_lock()+=1;*retired::reovim_window_close_lock()+=1;});
control!(reovim_window_layout_unlock,()->(),h,{let _=h;*retired::reovim_window_split_lock()-=1;*retired::reovim_window_close_lock()-=1;});
unsafe fn log_frame(frame: *mut c_void) {
    unsafe {
        // `log_frame` traced through `reovim_window_frame_trace` only in debug builds (the host
        // field was NULL otherwise).
        if !cfg!(debug_assertions) {
            return;
        }
        let w = load::<*mut c_void>(frame, crate::value::window::FRAME_WIN);
        retired::reovim_window_frame_trace(
            0,
            i32::from(load::<u8>(frame, crate::value::window::FRAME_LAYOUT)),
            load(frame, crate::value::window::FRAME_WIDTH),
            load(frame, crate::value::window::FRAME_HEIGHT),
            if w.is_null() {
                -1
            } else {
                load(w, crate::value::window::WIN_WIDTH)
            },
            if w.is_null() {
                -1
            } else {
                load(w, crate::value::window::WIN_HEIGHT)
            },
            if w.is_null() {
                -1
            } else {
                load(w, crate::value::window::WIN_HANDLE)
            },
        );
        let child = load::<*mut c_void>(frame, crate::value::window::FRAME_CHILD);
        let next = load::<*mut c_void>(frame, crate::value::window::FRAME_NEXT);
        if !child.is_null() {
            retired::reovim_window_frame_trace(1, 0, 0, 0, 0, 0, 0);
            log_frame(child);
            if !next.is_null() {
                retired::reovim_window_frame_trace(2, 0, 0, 0, 0, 0, 0);
            }
        }
        if !next.is_null() {
            log_frame(next);
        }
    }
}
/// # Safety
/// The borrowed frame tree is live and trace is a non-mutating Native logging sink.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_log_frame_layout(frame: *mut c_void, _host: *const ControlHost) {
    unsafe { log_frame(frame) }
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
