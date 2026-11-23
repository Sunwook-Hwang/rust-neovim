//! Ex exception state and message ownership on Native storage.
use crate::{
    allocation::AllocationHost,
    value::{Value, ValueHost, reovim_tv_free},
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct Message {
    pub next: *mut Message,
    pub message: *mut u8,
    pub throw_message: *mut u8,
    pub source: *mut u8,
    pub source_line: i32,
    pub multiline: bool,
}
#[repr(C)]
pub struct ExceptionState {
    pub current: *mut c_void,
    pub thrown: bool,
    pub rethrow: bool,
    pub try_level: i32,
    pub errors: i32,
}
#[repr(C)]
pub struct ExceptionHost {
    pub current: *mut *mut c_void,
    pub thrown: *mut bool,
    pub rethrow: *mut bool,
    pub try_level: *mut i32,
    pub errors: *mut i32,
    pub force_abort: *mut bool,
    pub cause_abort: *mut bool,
    pub interrupted: *const bool,
    pub silent: *const i32,
    pub messages: *mut *mut *mut Message,
    pub allocation: *const AllocationHost,
    pub values: *const ValueHost,
    pub handle_throw: unsafe extern "C-unwind" fn(),
    pub stack_offsets: *const usize,
    pub free_for: unsafe extern "C-unwind" fn(*mut c_void),
    pub end_error: unsafe extern "C" fn(i32) -> *const u8,
}
macro_rules! export {
    ($name:ident,($($argument:ident:$typ:ty),*)->$ret:ty,$h:ident,$body:block)=> {
        /// # Safety
        /// Arguments, Native slots and services follow the original Ex contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $name($($argument:$typ,)*host:*const ExceptionHost)->$ret {
            unsafe {let $h=&*host;$body}
        }
    };
}
export!(reovim_aborting,()->bool,h,{(*h.errors!=0 && *h.force_abort) || *h.interrupted || *h.thrown});
export!(reovim_update_force_abort,()->(),h,{if *h.cause_abort {*h.force_abort=true;}});
export!(reovim_should_abort,(result:i32)->bool,h,{(result==0 && *h.try_level!=0 && *h.silent==0) || reovim_aborting(h)});
export!(reovim_aborted_in_try,()->bool,h,{*h.force_abort});
export!(reovim_discard_pending_return,(value:*mut Value)->(),h,{reovim_tv_free(h.values,value);});
export!(reovim_free_msglist,(messages:*mut Message)->(),h,{
    let mut messages = messages;
    while !messages.is_null() {
        let next=(*messages).next;
        ((*h.allocation).free)((*messages).message.cast());
        ((*h.allocation).free)((*messages).source.cast());
        ((*h.allocation).free)(messages.cast());
        messages=next;
    }
});
export!(reovim_free_global_msglist,()->(),h,{
    reovim_free_msglist(**h.messages,h);
    **h.messages=ptr::null_mut();
});
export!(reovim_exception_state_save,(state:*mut ExceptionState)->(),h,{
    (*state).current= *h.current;
    (*state).thrown= *h.thrown;
    (*state).rethrow= *h.rethrow;
    (*state).try_level= *h.try_level;
    (*state).errors= *h.errors;
});
export!(reovim_exception_state_restore,(state:*const ExceptionState)->(),h,{
    if *h.thrown {(h.handle_throw)();}
    *h.current=(*state).current;
    *h.thrown=(*state).thrown;
    *h.rethrow=(*state).rethrow;
    *h.try_level=(*state).try_level;
    *h.errors=(*state).errors;
});
export!(reovim_exception_state_clear,()->(),h,{
    *h.current=ptr::null_mut();*h.thrown=false;*h.rethrow=false;*h.try_level=0;*h.errors=0;
});
unsafe fn stack_field<T>(stack: *mut c_void, index: usize, h: &ExceptionHost) -> *mut T {
    unsafe { stack.cast::<u8>().add(*h.stack_offsets.add(index)).cast() }
}
export!(reovim_rewind_conditionals,(stack:*mut c_void,index:i32,kind:i32,level:*mut i32)->(),h,{
    while *stack_field::<i32>(stack,0,h)>index {
        let position=*stack_field::<i32>(stack,0,h) as usize;
        if *stack_field::<i32>(stack,1,h).add(position)&kind!=0 {*level-=1;}
        if *stack_field::<i32>(stack,1,h).add(*stack_field::<i32>(stack,0,h) as usize)&16!=0 {
            (h.free_for)(*stack_field::<*mut c_void>(stack,2,h).add(*stack_field::<i32>(stack,0,h) as usize));
        }
        *stack_field::<i32>(stack,0,h)-=1;
    }
});
export!(reovim_get_end_emsg,(stack:*mut c_void)->*const u8,h,{
    let flags=*stack_field::<i32>(stack,1,h).add(*stack_field::<i32>(stack,0,h) as usize);
    (h.end_error)(if flags&8!=0 {0}else if flags&16!=0 {1}else {2})
});
export!(reovim_has_loop_cmd,(text:*const u8)->bool,h,{
    let _ = h;
    let mut text = text;
    loop {
        while matches!(*text,b' '|b'\t'|b':') {text=text.add(1);}
        let length=reovim_modifier_len(text);
        if length==0 {break;}
        text=text.add(length as usize);
    }
    (*text==b'w' && *text.add(1)==b'h') || (*text==b'f' && *text.add(1)==b'o' && *text.add(2)==b'r')
});
crate::foundations::layout!(
    reovim_ex_exception_host_layout,
    ExceptionHost {
        current,
        thrown,
        rethrow,
        try_level,
        errors,
        force_abort,
        cause_abort,
        interrupted,
        silent,
        messages,
        allocation,
        values,
        handle_throw,
        stack_offsets,
        free_for,
        end_error
    }
);
crate::foundations::layout!(
    reovim_ex_exception_state_layout,
    ExceptionState {
        current,
        thrown,
        rethrow,
        try_level,
        errors
    }
);
crate::foundations::layout!(
    reovim_ex_message_layout,
    Message {
        next,
        message,
        throw_message,
        source,
        source_line,
        multiline
    }
);

const MODIFIERS: &[(&[u8], usize, bool)] = &[
    (b"aboveleft", 3, false),
    (b"belowright", 3, false),
    (b"botright", 2, false),
    (b"browse", 3, false),
    (b"confirm", 4, false),
    (b"filter", 4, false),
    (b"hide", 3, false),
    (b"horizontal", 3, false),
    (b"keepalt", 5, false),
    (b"keepjumps", 5, false),
    (b"keepmarks", 3, false),
    (b"keeppatterns", 5, false),
    (b"leftabove", 5, false),
    (b"lockmarks", 3, false),
    (b"noautocmd", 3, false),
    (b"noswapfile", 3, false),
    (b"rightbelow", 6, false),
    (b"sandbox", 3, false),
    (b"silent", 3, false),
    (b"tab", 3, true),
    (b"topleft", 2, false),
    (b"unsilent", 3, false),
    (b"verbose", 4, true),
    (b"vertical", 4, false),
];

/// # Safety
/// Source is a valid Native NUL-terminated command string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_modifier_len(source: *const u8) -> i32 {
    unsafe {
        let mut text = source;
        if (*source).is_ascii_digit() {
            text = source.add(1);
            while (*text).is_ascii_digit() {
                text = text.add(1);
            }
            while matches!(*text, b' ' | b'\t') {
                text = text.add(1);
            }
        }
        let candidates = match *text {
            b'a' => 0..1,
            b'b' => 1..4,
            b'c' => 4..5,
            b'f' => 5..6,
            b'h' => 6..8,
            b'k' => 8..12,
            b'l' => 12..14,
            b'n' => 14..16,
            b'r' => 16..17,
            b's' => 17..19,
            b't' => 19..21,
            b'u' => 21..22,
            b'v' => 22..24,
            _ => return 0,
        };
        for &(name, minimum, has_count) in &MODIFIERS[candidates] {
            let mut matched = 0;
            while matched < name.len() && *text.add(matched) == name[matched] {
                matched += 1;
            }
            if matched >= minimum
                && !(*text.add(matched)).is_ascii_alphabetic()
                && (text == source || has_count)
            {
                return matched as i32 + text.offset_from(source) as i32;
            }
        }
        0
    }
}

pub mod lifecycle;

pub mod pending;

pub mod cleanup;

pub mod commands;

pub mod try_commands;

pub(crate) unsafe fn aborting() -> bool {
    unsafe { reovim_aborting(crate::host_tables::ex_exception()) }
}
