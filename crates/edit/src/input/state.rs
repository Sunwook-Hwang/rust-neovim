#![allow(unused_variables)]
//! Mode, event-loop and safe-state control preserve native callback order.
use crate::value::expression::evaluator::parser::{
    SavedEvent, reovim_get_v_event, reovim_restore_v_event,
};
use crate::value::{reovim_tv_dict_add_str_len, reovim_tv_dict_set_keys_readonly};
use core::ffi::{CStr, c_void};
use core::ptr;
#[repr(C)]
pub struct VimState {
    pub check: Option<unsafe extern "C" fn(*mut VimState) -> i32>,
    pub execute: unsafe extern "C" fn(*mut VimState, i32) -> i32,
}
#[repr(C)]
pub struct Event {
    pub handler: Option<unsafe extern "C" fn(*mut *mut c_void)>,
    pub arguments: [*mut c_void; 10],
}
pub(crate) const TERMINAL_OFFSET: usize = 12480;
pub(crate) const EVENT_KEY: i32 = -26365;
pub(crate) const MODE_CHANGED_EVENT: i32 = 84;
pub(crate) const SAFE_STATE_EVENT: i32 = 95;
pub(crate) const VIRTUAL_ALL: u32 = 4;
pub(crate) const VIRTUAL_BLOCK: u32 = 5;
pub(crate) const VIRTUAL_INSERT: u32 = 6;
pub(crate) use crate::foundations::state_retired::state_hf;

#[inline]
pub(crate) unsafe fn queue_empty(events: *mut c_void) -> bool {
    unsafe { crate::event::multiqueue::reovim_multiqueue_empty(events.cast()) }
}
#[inline]
pub(crate) unsafe fn queue_get(events: *mut c_void) -> Event {
    unsafe {
        core::mem::transmute(crate::event::multiqueue::reovim_multiqueue_get(
            events.cast(),
        ))
    }
}
pub(crate) use crate::autocmd::dispatch::reovim_autocmd_apply as apply_event;
pub(crate) use crate::autocmd::dispatch::reovim_autocmd_has_event as has_event;
pub(crate) use crate::options::lifecycle::reovim_get_ve_flags as virtual_flags;
#[inline]
pub(crate) fn log_key(key: i32) {
    let _ = key;
}

pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor as set_cursor;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen as update_screen;
pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_flush as flush;
#[inline]
pub(crate) unsafe fn command_one_key() -> bool {
    unsafe {
        {
            let line = crate::completion::boundary::reovim_get_cmdline_info();
            *(line
                .cast::<u8>()
                .add(*crate::options::host::cmdline_offsets().add(23))
                .cast::<bool>())
        }
    }
}
pub(crate) use crate::completion::boundary::reovim_cmdline_overstrike as command_overstrike;

macro_rules! export {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $_h:ident, $body:block) => {
        /// # Safety
        /// Native state, buffers and callbacks must satisfy the original state contract.
        pub unsafe fn $name($($arg:$typ),*) -> $ret {
            unsafe { $body }
        }
    };
}
export!(reovim_state_enter,(state:*mut VimState)->(),h,{
    'check: loop {
        let check = if let Some(callback)=(*state).check { callback(state) } else { 1 };
        if check == 0 { break; }
        if check == -1 { continue; }
        loop {
            let key = loop {
                if super::buffer::reovim_vpeekc()!=0 || *state_hf::typeahead_length() > 0 { break super::buffer::reovim_safe_vgetc(); }
                if !queue_empty(*state_hf::events()) {
                    flush();
                    break EVENT_KEY;
                }
                if reovim_base::editor_globals::must_redraw() != 0 && !*state_hf::wait_return() && *state_hf::mode() & 0x08 == 0 {
                    update_screen();
                    set_cursor();
                }
                flush();
                super::os::reovim_input_get(ptr::null_mut(),0,-1,*state_hf::typeahead_change(),*state_hf::events());
                if super::os::reovim_input_available()==0 && !queue_empty(*state_hf::events()) { break EVENT_KEY; }
            };
            if key == EVENT_KEY { super::buffer::reovim_check_end_reg_executing(true);super::buffer::reovim_may_sync_undo(); }
            log_key(key);
            let result = ((*state).execute)(state,key);
            if result == 0 { break 'check; }
            if result != -1 { continue 'check; }
        }
    }
});
export!(reovim_state_handle_k_event,()->(),h,{
    loop {
        let mut event = queue_get(*state_hf::events());
        if let Some(handler)=event.handler { handler(event.arguments.as_mut_ptr()); }
        if queue_empty(*state_hf::events()) { return; }
        super::os::reovim_os_breakcheck();
        if super::os::reovim_input_available()!=0 || *state_hf::interrupted() { return; }
    }
});
export!(reovim_virtual_active,(window:*mut c_void)->bool,h,{
    if *state_hf::virtual_operation() != -1 { return *state_hf::virtual_operation() != 0; }
    if *state_hf::mode() & 0x80 != 0 { return true; }
    let flags = virtual_flags(window);
    flags == VIRTUAL_ALL || (flags & VIRTUAL_BLOCK != 0 && *state_hf::visual_active() && reovim_base::editor_globals::visual_mode()==22)
        || (flags & VIRTUAL_INSERT != 0 && *state_hf::mode() & 0x10 != 0)
});
export!(reovim_get_real_state,()->i32,h,{
    if *state_hf::mode() & 1 != 0 {
        if *state_hf::visual_active() { return if *state_hf::visual_select() { 0x40 } else { 0x02 }; }
        if *state_hf::finish_operation() { return 0x04; }
    }
    *state_hf::mode()
});
unsafe fn mode_string(buffer: *mut u8) {
    unsafe {
        let mut index = 0;
        let mut push = |byte: u8| {
            *buffer.add(index) = byte;
            index += 1;
        };
        if *state_hf::mode() == 0x2001
            || *state_hf::mode() == 0x3000
            || *state_hf::mode() == 0x4000
            || (*state_hf::mode() & 0x08 != 0 && command_one_key())
        {
            push(b'r');
            if *state_hf::mode() == 0x3000 {
                push(b'm');
            } else if *state_hf::mode() & 0x08 != 0 {
                push(b'?');
            }
        } else if *state_hf::mode() == 0x5000 {
            push(b'!');
        } else if *state_hf::mode() & 0x10 != 0 {
            if *state_hf::mode() & 0x200 != 0 {
                push(b'R');
                push(b'v');
            } else {
                push(if *state_hf::mode() & 0x100 != 0 {
                    b'R'
                } else {
                    b'i'
                });
            }
            if super::complete::tail::reovim_ins_compl_active() {
                push(b'c');
            } else if super::complete::tail::reovim_ctrl_x_mode_not_defined_yet() {
                push(b'x');
            }
        } else if *state_hf::mode() & 0x08 != 0 || reovim_base::editor_globals::exmode_active() {
            push(b'c');
            if reovim_base::editor_globals::exmode_active() {
                push(b'v');
            }
            if *state_hf::mode() & 0x08 != 0 && command_overstrike() {
                push(b'r');
            }
        } else if *state_hf::mode() & 0x80 != 0 {
            push(b't');
        } else if *state_hf::visual_active() {
            if *state_hf::visual_select() {
                push((reovim_base::editor_globals::visual_mode() + 115 - 118) as u8);
            } else {
                push(reovim_base::editor_globals::visual_mode() as u8);
                if reovim_base::editor_globals::restart_visual_select() != 0 {
                    push(b's');
                }
            }
        } else {
            push(b'n');
            if *state_hf::finish_operation() {
                push(b'o');
                push(reovim_base::editor_globals::motion_force() as u8);
            } else if !(*(*state_hf::buffer())
                .cast::<u8>()
                .add(TERMINAL_OFFSET)
                .cast::<*mut c_void>())
            .is_null()
            {
                push(b't');
                if reovim_base::editor_globals::restart_edit() == 73 {
                    push(b'T');
                }
            } else if [73, 82, 86].contains(&reovim_base::editor_globals::restart_edit()) {
                push(b'i');
                push(reovim_base::editor_globals::restart_edit() as u8);
            }
        }
        *buffer.add(index) = 0;
    }
}
export!(reovim_get_mode,(buffer:*mut u8)->(),h,{mode_string(buffer);});
export!(reovim_may_trigger_modechanged,()->(),h,{
    if !has_event(MODE_CHANGED_EVENT) || *state_hf::interrupted() { return; }
    let mut mode = [0u8;4];
    mode_string(mode.as_mut_ptr());
    let current = CStr::from_ptr(mode.as_ptr().cast()).to_bytes();
    let previous = CStr::from_ptr(state_hf::previous_mode().cast()).to_bytes();
    if current == previous { return; }
    let mut saved:SavedEvent = core::mem::zeroed();
    let event = reovim_get_v_event(&mut saved);
    reovim_tv_dict_add_str_len(event,c"new_mode".as_ptr().cast(),8,mode.as_ptr(),-1);
    reovim_tv_dict_add_str_len(event,c"old_mode".as_ptr().cast(),8,state_hf::previous_mode(),-1);
    reovim_tv_dict_set_keys_readonly(event);
    let mut pattern = [0u8;8];
    ptr::copy_nonoverlapping(state_hf::previous_mode(),pattern.as_mut_ptr(),previous.len());
    pattern[previous.len()]=b':';
    ptr::copy_nonoverlapping(mode.as_ptr(),pattern.as_mut_ptr().add(previous.len()+1),current.len());
    apply_event(MODE_CHANGED_EVENT,pattern.as_mut_ptr(),ptr::null_mut(),false,*state_hf::buffer());
    ptr::copy_nonoverlapping(mode.as_ptr(),state_hf::previous_mode(),current.len()+1);
    reovim_restore_v_event(event,&mut saved);
});
unsafe fn safe_now() -> bool {
    unsafe {
        super::buffer::reovim_stuff_empty()
            && *state_hf::typeahead_length() == 0
            && super::reader::reovim_using_script() == 0
            && reovim_base::editor_globals::global_busy() == 0
            && !reovim_base::editor_globals::debug_mode()
    }
}
thread_local! {
    static WAS_SAFE: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

pub(crate) fn is_was_safe() -> bool {
    WAS_SAFE.with(core::cell::Cell::get)
}

fn set_was_safe(value: bool) {
    WAS_SAFE.with(|cell| cell.set(value));
}

export!(reovim_is_safe_now,()->bool,h,{safe_now()});
export!(reovim_may_trigger_safestate,(safe:bool)->(),h,{
    let is_safe = safe && safe_now();
    if is_was_safe() != is_safe { crate::foundations::state_retired::reovim_state_native_log_safe_transition(is_safe); }
    if is_safe { apply_event(SAFE_STATE_EVENT,ptr::null_mut(),ptr::null_mut(),false,*state_hf::buffer()); }
    set_was_safe(is_safe);
});
export!(reovim_state_no_longer_safe,(reason:*const u8)->(),h,{
    if is_was_safe() && !reason.is_null() { crate::foundations::state_retired::reovim_state_native_log_safe_reset(reason); }
    set_was_safe(false);
});
/// # Safety
/// Native state host and arguments obey the original input state contract.
pub unsafe fn reovim_get_was_safe_state() -> bool {
    is_was_safe()
}

pub use reovim_may_trigger_modechanged as may_trigger_modechanged;
pub use reovim_state_enter as state_enter;
pub use reovim_state_handle_k_event as state_handle_k_event;

#[cfg(test)]
mod tests {
    use super::{is_was_safe, set_was_safe};

    #[test]
    fn was_safe_thread_local_roundtrips() {
        let saved = is_was_safe();
        set_was_safe(false);
        assert!(!is_was_safe());
        set_was_safe(true);
        assert!(is_was_safe());
        set_was_safe(saved);
    }
}
