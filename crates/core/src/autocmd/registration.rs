//! Pattern reuse, compilation and registry insertion preserve Native service ordering.
use super::{
    field, groups::GroupHost, local_number, local_pattern, normalize, pattern_span, registry,
    strncmp,
};
use crate::{
    api::autocmd::{Command, Pattern},
    decoration::ApiObject,
    garray::{GArray, string_len},
    value::{
        Callback, CallbackPayload,
        expression::{
            self,
            evaluator::{Position, parser::ScriptContext},
        },
    },
};
use core::{ffi::c_void, mem::size_of, ptr};
#[repr(C)]
pub struct ActiveCommand {
    pub last_pattern: *mut Pattern,
    pub index: usize,
    pub size: usize,
    pub original_file: *mut u8,
    pub filename: *mut u8,
    pub shortname: *mut u8,
    pub tail: *mut u8,
    pub group: i32,
    pub event: i32,
    pub script: ScriptContext,
    pub buffer: i32,
    pub data: *mut ApiObject,
    pub next: *mut ActiveCommand,
}
#[repr(C)]
pub struct RegistrationHost {
    pub groups: *const GroupHost,
    pub events: [i32; 5],
    pub mode: *mut u8,
    pub window: *const *mut c_void,
    pub last_window: *mut *mut c_void,
    pub last_cursor: *mut Position,
    pub cursor: usize,
    pub tab: *const *mut c_void,
    pub first_tab: *const *mut c_void,
    pub next_tab: usize,
    pub script: *const ScriptContext,
    pub stack: *const GArray,
    pub stack_item: usize,
    pub stack_line: usize,
    pub active: *const *mut ActiveCommand,
    pub verbose: *const i64,
    pub find_buffer: unsafe extern "C-unwind" fn(i32) -> *mut c_void,
    pub invalid_buffer: unsafe extern "C-unwind" fn(i32),
    pub pattern_regex: unsafe extern "C-unwind" fn(*const u8, *const u8, *mut i8, i32) -> *mut u8,
    pub compile: unsafe extern "C-unwind" fn(*const u8, i32) -> *mut c_void,
    pub get_mode: unsafe extern "C-unwind" fn(*mut u8),
    pub unuse_tab: unsafe extern "C-unwind" fn(*mut c_void),
    pub use_tab: unsafe extern "C-unwind" fn(*mut c_void),
    pub snapshot: unsafe extern "C-unwind" fn(),
    pub lua_context: unsafe extern "C-unwind" fn(*mut ScriptContext),
    pub verbose_enter: unsafe extern "C-unwind" fn(),
    pub verbose_message: unsafe extern "C-unwind" fn(*const u8, i32),
    pub verbose_leave: unsafe extern "C-unwind" fn(),
}
unsafe fn duplicate(h: &RegistrationHost, text: *const u8, length: usize) -> *mut u8 {
    unsafe {
        let arrays = (*(*(*h.groups).registry).arrays).alloc;
        let p = arrays(length + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text, p, length);
        *p.add(length) = 0;
        p
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn register(
    h: &RegistrationHost,
    id: i64,
    event: i32,
    mut text: *const u8,
    mut length: i32,
    group: i32,
    once: bool,
    nested: bool,
    desc: *const u8,
    command: *const u8,
    callback: *mut Callback,
) -> i32 {
    unsafe {
        debug_assert!(group != 0);
        if length > string_len(text) as i32 {
            return 0;
        }
        let groups = &*h.groups;
        let r = &*groups.registry;
        let m = &*groups.metadata;
        let findgroup = if group == -3 { *groups.current } else { group };
        let local = local_pattern(text, length);
        let mut number = 0;
        let mut normalized = [0u8; 25];
        if local {
            number = local_number(m, text, length);
            normalize(m, normalized.as_mut_ptr(), text, length, number);
            text = normalized.as_ptr();
            length = string_len(text) as i32;
        }
        let commands = r.commands.add(event as usize);
        let mut pat = ptr::null_mut::<Pattern>();
        let mut i = (*commands).size;
        while i > 0 {
            i -= 1;
            pat = (*(*commands).items.add(i)).pattern;
            if pat.is_null() {
                continue;
            }
            if (*pat).group != findgroup
                || (*pat).len != length
                || strncmp(text, (*pat).pattern, length as usize) != 0
            {
                pat = ptr::null_mut();
            }
            break;
        }
        if pat.is_null() {
            if local && (number == 0 || (h.find_buffer)(number).is_null()) {
                (h.invalid_buffer)(number);
                return 0;
            }
            pat = ((*r.arrays).alloc)(size_of::<Pattern>()).cast();
            if local {
                (*pat).buffer = number;
                (*pat).regex = ptr::null_mut();
            } else {
                (*pat).buffer = 0;
                let regex = (h.pattern_regex)(
                    text,
                    text.add(length as usize),
                    ptr::addr_of_mut!((*pat).allow_dirs),
                    1,
                );
                if !regex.is_null() {
                    (*pat).regex = (h.compile)(regex, 1);
                }
                ((*r.arrays).free)(regex.cast());
                if regex.is_null() || (*pat).regex.is_null() {
                    ((*r.arrays).free)(pat.cast());
                    return 0;
                }
            }
            (*pat).refs = 0;
            (*pat).pattern = duplicate(h, text, length as usize);
            (*pat).len = length;
            if event == h.events[0] && (*r.commands.add(h.events[0] as usize)).size == 0 {
                (h.get_mode)(h.mode);
            }
            if (event == h.events[1] && (*r.commands.add(h.events[1] as usize)).size == 0)
                || (event == h.events[2] && (*r.commands.add(h.events[2] as usize)).size == 0)
            {
                *h.last_window = *h.window;
                *h.last_cursor = *field::<Position>(*h.window, h.cursor);
            }
            if (event == h.events[3] || event == h.events[4])
                && (*r.commands.add(h.events[3] as usize)).size == 0
                && (*r.commands.add(h.events[4] as usize)).size == 0
            {
                let saved = *h.tab;
                let mut tab = *h.first_tab;
                while !tab.is_null() {
                    (h.unuse_tab)(*h.tab);
                    (h.use_tab)(tab);
                    (h.snapshot)();
                    tab = *field(tab, h.next_tab);
                }
                (h.unuse_tab)(*h.tab);
                (h.use_tab)(saved);
            }
            (*pat).group = if group == -3 { *groups.current } else { group };
        }
        (*pat).refs += 1;
        if (*commands).size == (*commands).capacity {
            let capacity = if (*commands).capacity == 0 {
                8
            } else {
                (*commands).capacity * 2
            };
            (*commands).items =
                ((*r.arrays).realloc)((*commands).items.cast(), capacity * size_of::<Command>())
                    .cast();
            (*commands).capacity = capacity;
        }
        let ac = (*commands).items.add((*commands).size);
        (*commands).size += 1;
        (*ac).pattern = pat;
        (*ac).id = id;
        if !command.is_null() {
            (*ac).command = duplicate(h, command, string_len(command));
            // Repeated deletion can reach callback_free after clearing command.
            // The inactive callback must carry a defined NONE value in Rust storage.
            (*ac).callback = Callback {
                data: CallbackPayload {
                    pointer: ptr::null_mut(),
                },
                kind: 0,
            };
        } else {
            (*ac).command = ptr::null_mut();
            expression::reovim_callback_copy(
                r.expression,
                ptr::addr_of_mut!((*ac).callback),
                callback,
            );
        }
        (*ac).script = *h.script;
        let stack = &*h.stack;
        let item = stack.data.add((stack.len - 1) as usize * h.stack_item);
        (*ac).script.line += *field::<i32>(item.cast(), h.stack_line);
        (h.lua_context)(ptr::addr_of_mut!((*ac).script));
        (*ac).once = once;
        (*ac).nested = nested;
        (*ac).desc = if desc.is_null() {
            ptr::null_mut()
        } else {
            duplicate(h, desc, string_len(desc))
        };
        1
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn event(
    h: &RegistrationHost,
    event: i32,
    mut text: *const u8,
    once: bool,
    nested: i32,
    command: *const u8,
    del: bool,
    group: i32,
) -> i32 {
    unsafe {
        debug_assert!(*text != 0 || del);
        let groups = &*h.groups;
        let r = &*groups.registry;
        let m = &*groups.metadata;
        let adding = *command != 0;
        let findgroup = if group == -3 { *groups.current } else { group };
        if *text == 0 && del {
            registry::reovim_autocmd_delete_group_event(event, findgroup, r);
            return 1;
        }
        let mut length = pattern_span(text, &mut text) as i32;
        let mut normalized = [0u8; 25];
        while length != 0 {
            let end = text.add(length as usize);
            if local_pattern(text, length) {
                let number = local_number(m, text, length);
                normalize(m, normalized.as_mut_ptr(), text, length, number);
                text = normalized.as_ptr();
                length = string_len(text) as i32;
            }
            if del {
                debug_assert!(*text != 0);
                let commands = r.commands.add(event as usize);
                let mut i = 0;
                while i < (*commands).size {
                    let ac = (*commands).items.add(i);
                    let pat = (*ac).pattern;
                    if !pat.is_null()
                        && (*pat).group == findgroup
                        && (*pat).len == length
                        && strncmp(text, (*pat).pattern, length as usize) == 0
                    {
                        registry::release(r, ac);
                    }
                    i += 1;
                }
            }
            if adding {
                let mut callback = Callback {
                    data: CallbackPayload {
                        pointer: ptr::null_mut(),
                    },
                    kind: 0,
                };
                // Native deliberately ignores registration failure in this command controller.
                register(
                    h,
                    0,
                    event,
                    text,
                    length,
                    group,
                    once,
                    nested != 0,
                    ptr::null(),
                    command,
                    &mut callback,
                );
            }
            length = pattern_span(end, &mut text) as i32;
        }
        registry::cleanup(r);
        1
    }
}
macro_rules! export {
    ($symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// # Safety
        /// Host, terminated strings and editor-owned storage follow Native registration contracts.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $symbol($($arg:$ty,)*host:*const RegistrationHost)->$ret{unsafe{($body)(&*host)}}
    };
}
export!(reovim_autocmd_register,(id:i64,event:i32,text:*const u8,length:i32,group:i32,once:bool,nested:bool,desc:*const u8,command:*const u8,callback:*mut Callback)->i32,|h|register(h,id,event,text,length,group,once,nested,desc,command,callback));
export!(reovim_autocmd_event_modify,(event_number:i32,text:*const u8,once:bool,nested:i32,command:*const u8,del:bool,group:i32)->i32,|h|event(h,event_number,text,once,nested,command,del,group));
export!(reovim_autocmd_all_events,(text:*const u8,once:bool,nested:i32,command:*const u8,del:bool,group:i32)->(),|h:&RegistrationHost| {
    for e in 0..(*(*h.groups).registry).count {if event(h,e,text,once,nested,command,del,group)==0{return;}}
});
export!(reovim_autocmd_delete_event,(group:i32,event_number:i32,text:*const u8)->i32,|h|event(h,event_number,text,false,0,c"".as_ptr().cast(),true,group));
export!(reovim_autocmd_remove_buffer,(buffer:*mut c_void)->(),|h:&RegistrationHost| {
    let groups=&*h.groups;let r=&*groups.registry;let m=&*groups.metadata;
    let mut active=*h.active;
    while !active.is_null() {if (*active).buffer==*field::<i32>(buffer,m.buffer_number){(*active).buffer=0;}active=(*active).next;}
    for e in 0..r.count {
        let commands=r.commands.add(e as usize);let mut i=0;
        while i<(*commands).size {
            let ac=(*commands).items.add(i);let pat=(*ac).pattern;
            if !pat.is_null() && (*pat).buffer==*field::<i32>(buffer,m.buffer_number) {
                registry::release(r,ac);
                if *h.verbose>=6 {(h.verbose_enter)();(h.verbose_message)((*m.names.add(e as usize)).name,*field::<i32>(buffer,m.buffer_number));(h.verbose_leave)();}
            }
            i+=1;
        }
    }
    registry::cleanup(r);
});
crate::foundations::layout!(
    reovim_autocmd_registration_layout,
    RegistrationHost {
        groups,
        events,
        mode,
        window,
        last_window,
        last_cursor,
        cursor,
        tab,
        first_tab,
        next_tab,
        script,
        stack,
        stack_item,
        stack_line,
        active,
        verbose,
        find_buffer,
        invalid_buffer,
        pattern_regex,
        compile,
        get_mode,
        unuse_tab,
        use_tab,
        snapshot,
        lua_context,
        verbose_enter,
        verbose_message,
        verbose_leave
    },
    ActiveCommand {
        last_pattern,
        index,
        size,
        original_file,
        filename,
        shortname,
        tail,
        group,
        event,
        script,
        buffer,
        data,
        next
    },
    Pattern {
        refs,
        pattern,
        regex,
        group,
        len,
        buffer,
        allow_dirs
    }
);
