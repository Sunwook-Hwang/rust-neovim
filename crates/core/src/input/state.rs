//! Mode, event-loop and safe-state control preserve native callback order.
use crate::value::expression::evaluator::{
    EvaluatorHost,
    parser::{SavedEvent, reovim_get_v_event, reovim_restore_v_event},
};
use crate::value::{ValueHost, reovim_tv_dict_add_str_len, reovim_tv_dict_set_keys_readonly};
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
#[repr(C)]
pub struct StateHost {
    pub buffers: *const super::buffer::BufferHost,
    pub values: *const ValueHost,
    pub evaluator: *const EvaluatorHost,
    pub events: *const *mut c_void,
    pub typeahead_length: *const i32,
    pub typeahead_change: *const i32,
    pub redraw: *const i32,
    pub wait_return: *const bool,
    pub mode: *const i32,
    pub interrupted: *const bool,
    pub virtual_operation: *const i32,
    pub visual_active: *const bool,
    pub visual_select: *const bool,
    pub visual_mode: *const i32,
    pub finish_operation: *const bool,
    pub restart_visual_select: *const i32,
    pub ex_mode: *const bool,
    pub motion_force: *const i32,
    pub restart_edit: *const i32,
    pub buffer: *const *mut c_void,
    pub terminal_offset: usize,
    pub previous_mode: *mut u8,
    pub global_busy: *const i32,
    pub debug_mode: *const bool,
    pub was_safe: *mut bool,
    pub event_key: i32,
    pub mode_changed_event: i32,
    pub safe_state_event: i32,
    pub virtual_all: u32,
    pub virtual_block: u32,
    pub virtual_insert: u32,
    pub log_safe_transition: unsafe extern "C" fn(bool),
    pub log_safe_reset: unsafe extern "C" fn(*const u8),
    pub log_key_name: Option<unsafe extern "C" fn(*const u8)>,
}
impl StateHost {
    #[inline]
    pub(crate) unsafe fn queue_empty(&self, events: *mut c_void) -> bool {
        unsafe {
            crate::event::multiqueue::reovim_multiqueue_empty(
                events.cast(),
                crate::allocation::host(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn queue_get(&self, events: *mut c_void) -> Event {
        unsafe {
            core::mem::transmute(crate::event::multiqueue::reovim_multiqueue_get(
                events.cast(),
                crate::allocation::host(),
            ))
        }
    }
    #[inline]
    pub(crate) unsafe fn has_event(&self, event: i32) -> bool {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_has_event(
                event,
                crate::host_tables::autocmd_dispatch(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn apply_event(
        &self,
        event: i32,
        fname: *mut u8,
        io: *mut u8,
        force: bool,
        buf: *mut c_void,
    ) -> bool {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_apply(
                event,
                fname,
                io,
                force,
                buf,
                crate::host_tables::autocmd_dispatch(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn virtual_flags(&self, window: *mut c_void) -> u32 {
        unsafe {
            let m = (*crate::input::buffer::buffer_hf::input()).messages;
            crate::options::lifecycle::reovim_get_ve_flags(window, (*(*m).options).table)
        }
    }
    #[inline]
    pub(crate) unsafe fn log_key(&self, key: i32) {
        unsafe {
            let Some(log) = self.log_key_name else {
                return;
            };
            let _b = &*self.buffers;
            let name = if key == self.event_key {
                c"K_EVENT".as_ptr().cast()
            } else {
                crate::keycodes::reovim_get_special_key_name(
                    key,
                    *crate::input::buffer::buffer_hf::modifiers(),
                    crate::input::buffer::buffer_hf::keys(),
                )
                .cast_const()
            };
            log(name)
        }
    }

    #[inline]
    pub(crate) unsafe fn flush(&self) {
        unsafe {
            let m = (*crate::input::buffer::buffer_hf::input()).messages;
            crate::ui::reovim_ui_flush((*m).ui)
        }
    }
    #[inline]
    pub(crate) unsafe fn update_screen(&self) -> i32 {
        unsafe {
            let m = (*crate::input::buffer::buffer_hf::input()).messages;
            crate::screen::reovim_update_screen((*m).screen)
        }
    }
    #[inline]
    pub(crate) unsafe fn set_cursor(&self) {
        unsafe {
            let m = (*crate::input::buffer::buffer_hf::input()).messages;
            crate::screen::reovim_setcursor((*m).screen)
        }
    }
    #[inline]
    pub(crate) unsafe fn command_one_key(&self) -> bool {
        unsafe {
            let m = (*crate::input::buffer::buffer_hf::input()).messages;
            {
                let line = crate::completion::boundary::reovim_get_cmdline_info(
                    (*(*(*m).screen).popup).command,
                );
                *(line
                    .cast::<u8>()
                    .add(*(*crate::host_tables::option()).cmdline_offsets.add(23))
                    .cast::<bool>())
            }
        }
    }
    #[inline]
    pub(crate) unsafe fn command_overstrike(&self) -> bool {
        unsafe {
            let m = (*crate::input::buffer::buffer_hf::input()).messages;
            crate::completion::boundary::reovim_cmdline_overstrike((*(*(*m).screen).popup).command)
        }
    }
}

macro_rules! export {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Native state, buffers and callbacks must satisfy the original state contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg:$typ,)* host:*const StateHost) -> $ret {
            unsafe { let $h = &*host; $body }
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
                if super::buffer::reovim_vpeekc(h.buffers)!=0 || *h.typeahead_length > 0 { break super::buffer::reovim_safe_vgetc(h.buffers); }
                if !h.queue_empty(*h.events) {
                    h.flush();
                    break h.event_key;
                }
                if *h.redraw != 0 && !*h.wait_return && *h.mode & 0x08 == 0 {
                    h.update_screen();
                    h.set_cursor();
                }
                h.flush();
                super::os::reovim_input_get(ptr::null_mut(),0,-1,*h.typeahead_change,*h.events,super::reader::rh_hf::os());
                if super::os::reovim_input_available(super::reader::rh_hf::os())==0 && !h.queue_empty(*h.events) { break h.event_key; }
            };
            if key == h.event_key { super::buffer::reovim_check_end_reg_executing(true,h.buffers);super::buffer::reovim_may_sync_undo(h.buffers); }
            h.log_key(key);
            let result = ((*state).execute)(state,key);
            if result == 0 { break 'check; }
            if result != -1 { continue 'check; }
        }
    }
});
export!(reovim_state_handle_k_event,()->(),h,{
    loop {
        let mut event = h.queue_get(*h.events);
        if let Some(handler)=event.handler { handler(event.arguments.as_mut_ptr()); }
        if h.queue_empty(*h.events) { return; }
        super::os::reovim_os_breakcheck(super::reader::rh_hf::os());
        if super::os::reovim_input_available(super::reader::rh_hf::os())!=0 || *h.interrupted { return; }
    }
});
export!(reovim_virtual_active,(window:*mut c_void)->bool,h,{
    if *h.virtual_operation != -1 { return *h.virtual_operation != 0; }
    if *h.mode & 0x80 != 0 { return true; }
    let flags = h.virtual_flags(window);
    flags == h.virtual_all || (flags & h.virtual_block != 0 && *h.visual_active && *h.visual_mode==22)
        || (flags & h.virtual_insert != 0 && *h.mode & 0x10 != 0)
});
export!(reovim_get_real_state,()->i32,h,{
    if *h.mode & 1 != 0 {
        if *h.visual_active { return if *h.visual_select { 0x40 } else { 0x02 }; }
        if *h.finish_operation { return 0x04; }
    }
    *h.mode
});
unsafe fn mode_string(buffer: *mut u8, h: &StateHost) {
    unsafe {
        let mut index = 0;
        let mut push = |byte: u8| {
            *buffer.add(index) = byte;
            index += 1;
        };
        if *h.mode == 0x2001
            || *h.mode == 0x3000
            || *h.mode == 0x4000
            || (*h.mode & 0x08 != 0 && h.command_one_key())
        {
            push(b'r');
            if *h.mode == 0x3000 {
                push(b'm');
            } else if *h.mode & 0x08 != 0 {
                push(b'?');
            }
        } else if *h.mode == 0x5000 {
            push(b'!');
        } else if *h.mode & 0x10 != 0 {
            if *h.mode & 0x200 != 0 {
                push(b'R');
                push(b'v');
            } else {
                push(if *h.mode & 0x100 != 0 { b'R' } else { b'i' });
            }
            if super::complete::tail::reovim_ins_compl_active(
                crate::input::buffer::buffer_hf::completion(),
            ) {
                push(b'c');
            } else if super::complete::tail::reovim_ctrl_x_mode_not_defined_yet(
                crate::input::buffer::buffer_hf::completion(),
            ) {
                push(b'x');
            }
        } else if *h.mode & 0x08 != 0 || *h.ex_mode {
            push(b'c');
            if *h.ex_mode {
                push(b'v');
            }
            if *h.mode & 0x08 != 0 && h.command_overstrike() {
                push(b'r');
            }
        } else if *h.mode & 0x80 != 0 {
            push(b't');
        } else if *h.visual_active {
            if *h.visual_select {
                push((*h.visual_mode + 115 - 118) as u8);
            } else {
                push(*h.visual_mode as u8);
                if *h.restart_visual_select != 0 {
                    push(b's');
                }
            }
        } else {
            push(b'n');
            if *h.finish_operation {
                push(b'o');
                push(*h.motion_force as u8);
            } else if !(*(*h.buffer)
                .cast::<u8>()
                .add(h.terminal_offset)
                .cast::<*mut c_void>())
            .is_null()
            {
                push(b't');
                if *h.restart_edit == 73 {
                    push(b'T');
                }
            } else if [73, 82, 86].contains(&*h.restart_edit) {
                push(b'i');
                push(*h.restart_edit as u8);
            }
        }
        *buffer.add(index) = 0;
    }
}
export!(reovim_get_mode,(buffer:*mut u8)->(),h,{mode_string(buffer,h);});
export!(reovim_may_trigger_modechanged,()->(),h,{
    if !h.has_event(h.mode_changed_event) || *h.interrupted { return; }
    let mut mode = [0u8;4];
    mode_string(mode.as_mut_ptr(),h);
    let current = CStr::from_ptr(mode.as_ptr().cast()).to_bytes();
    let previous = CStr::from_ptr(h.previous_mode.cast()).to_bytes();
    if current == previous { return; }
    let mut saved:SavedEvent = core::mem::zeroed();
    let event = reovim_get_v_event(h.evaluator,&mut saved);
    reovim_tv_dict_add_str_len(h.values,event,c"new_mode".as_ptr().cast(),8,mode.as_ptr(),-1);
    reovim_tv_dict_add_str_len(h.values,event,c"old_mode".as_ptr().cast(),8,h.previous_mode,-1);
    reovim_tv_dict_set_keys_readonly(h.values,event);
    let mut pattern = [0u8;8];
    ptr::copy_nonoverlapping(h.previous_mode,pattern.as_mut_ptr(),previous.len());
    pattern[previous.len()]=b':';
    ptr::copy_nonoverlapping(mode.as_ptr(),pattern.as_mut_ptr().add(previous.len()+1),current.len());
    h.apply_event(h.mode_changed_event,pattern.as_mut_ptr(),ptr::null_mut(),false,*h.buffer);
    ptr::copy_nonoverlapping(mode.as_ptr(),h.previous_mode,current.len()+1);
    reovim_restore_v_event(h.evaluator,event,&mut saved);
});
unsafe fn safe_now(h: &StateHost) -> bool {
    unsafe {
        super::buffer::reovim_stuff_empty(h.buffers)
            && *h.typeahead_length == 0
            && super::reader::reovim_using_script(super::reader::rh_hf::mapping()) == 0
            && *h.global_busy == 0
            && !*h.debug_mode
    }
}
export!(reovim_is_safe_now,()->bool,h,{safe_now(h)});
export!(reovim_may_trigger_safestate,(safe:bool)->(),h,{
    let is_safe = safe && safe_now(h);
    if *h.was_safe != is_safe { (h.log_safe_transition)(is_safe); }
    if is_safe { h.apply_event(h.safe_state_event,ptr::null_mut(),ptr::null_mut(),false,*h.buffer); }
    *h.was_safe = is_safe;
});
export!(reovim_state_no_longer_safe,(reason:*const u8)->(),h,{
    if *h.was_safe && !reason.is_null() { (h.log_safe_reset)(reason); }
    *h.was_safe = false;
});
export!(reovim_get_was_safe_state,()->bool,h,{*h.was_safe});

pub(crate) unsafe fn may_trigger_modechanged() {
    unsafe { reovim_may_trigger_modechanged(crate::host_tables::state()) }
}

pub(crate) unsafe fn state_enter(state: *mut VimState) {
    unsafe { reovim_state_enter(state, crate::host_tables::state()) }
}

pub(crate) unsafe fn state_handle_k_event() {
    unsafe { reovim_state_handle_k_event(crate::host_tables::state()) }
}
