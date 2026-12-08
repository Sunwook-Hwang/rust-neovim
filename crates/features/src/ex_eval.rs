//! Ex exception state and message ownership on Native storage.
use crate::value::{Value, reovim_tv_free};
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
macro_rules! export {
    ($name:ident,($($argument:ident:$typ:ty),*)->$ret:ty,$body:block)=> {
        /// # Safety
        /// Arguments, Native slots and services follow the original Ex contract.
        pub unsafe extern "C-unwind" fn $name($($argument:$typ),*)->$ret {
            #[allow(unused_imports)]
            use self::retired::exc;
            unsafe { $body }
        }
    };
}
macro_rules! export_safe {
    ($vis:vis $name:ident,($($argument:ident:$typ:ty),*)->$ret:ty,$body:block)=> {
        $vis extern "C-unwind" fn $name($($argument:$typ),*)->$ret {
            #[allow(unused_imports)]
            use self::retired::exc;
            // SAFETY: Editor-thread exception globals are valid for the editor lifetime.
            unsafe { $body }
        }
    };
}
export_safe!(pub reovim_aborting,()->bool,{(*exc::errors()!=0 && *exc::force_abort()) || *exc::interrupted() || *exc::thrown()});
export_safe!(pub reovim_update_force_abort,()->(),{if exc::get_cause_abort() {*exc::force_abort()=true;}});
export_safe!(pub reovim_should_abort,(result:i32)->bool,{(result==0 && *exc::try_level()!=0 && *exc::silent()==0) || reovim_aborting()});
export_safe!(pub reovim_aborted_in_try,()->bool,{*exc::force_abort()});
export!(reovim_discard_pending_return,(value:*mut Value)->(),{reovim_tv_free(value);});
export!(reovim_free_msglist,(messages:*mut Message)->(),{
    let mut messages = messages;
    while !messages.is_null() {
        let next=(*messages).next;
        reovim_base::allocation::ops::free((*messages).message.cast());
        reovim_base::allocation::ops::free((*messages).source.cast());
        reovim_base::allocation::ops::free(messages.cast());
        messages=next;
    }
});
export_safe!(pub reovim_free_global_msglist,()->(),{
    reovim_free_msglist(**exc::messages());
    **exc::messages()=ptr::null_mut();
});
export_safe!(pub(crate) reovim_exception_state_save,(state:*mut ExceptionState)->(),{
    (*state).current= *exc::current();
    (*state).thrown= *exc::thrown();
    (*state).rethrow= reovim_base::editor_globals::need_rethrow();
    (*state).try_level= *exc::try_level();
    (*state).errors= *exc::errors();
});
export_safe!(pub(crate) reovim_exception_state_restore,(state:*const ExceptionState)->(),{
    if *exc::thrown() {(exc::handle_throw())();}
    *exc::current()=(*state).current;
    *exc::thrown()=(*state).thrown;
    reovim_base::editor_globals::set_need_rethrow((*state).rethrow);
    *exc::try_level()=(*state).try_level;
    *exc::errors()=(*state).errors;
});
export_safe!(pub reovim_exception_state_clear,()->(),{
    *exc::current()=ptr::null_mut();*exc::thrown()=false;reovim_base::editor_globals::set_need_rethrow(false);*exc::try_level()=0;*exc::errors()=0;
});
fn stack_field<T>(stack: *mut c_void, index: usize) -> *mut T {
    // SAFETY: `index` is within `exc::stack_offsets()` and `stack` is a valid `cstack_T*`.
    unsafe {
        stack
            .cast::<u8>()
            .add(*retired::exc::stack_offsets().add(index))
            .cast()
    }
}
export!(reovim_rewind_conditionals,(stack:*mut c_void,index:i32,kind:i32,level:*mut i32)->(),{
    while *stack_field::<i32>(stack,0)>index {
        let position=*stack_field::<i32>(stack,0) as usize;
        if *stack_field::<i32>(stack,1).add(position)&kind!=0 {*level-=1;}
        if *stack_field::<i32>(stack,1).add(*stack_field::<i32>(stack,0) as usize)&16!=0 {
            (exc::free_for())(*stack_field::<*mut c_void>(stack,2).add(*stack_field::<i32>(stack,0) as usize));
        }
        *stack_field::<i32>(stack,0)-=1;
    }
});
export!(reovim_get_end_emsg,(stack:*mut c_void)->*const u8,{
    let flags=*stack_field::<i32>(stack,1).add(*stack_field::<i32>(stack,0) as usize);
    (exc::end_error())(if flags&8!=0 {0}else if flags&16!=0 {1}else {2})
});
export!(reovim_has_loop_cmd,(text:*const u8)->bool,{
    let mut text = text;
    loop {
        while matches!(*text,b' '|b'\t'|b':') {text=text.add(1);}
        let length=reovim_modifier_len(text);
        if length==0 {break;}
        text=text.add(length as usize);
    }
    (*text==b'w' && *text.add(1)==b'h') || (*text==b'f' && *text.add(1)==b'o' && *text.add(2)==b'r')
});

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
/// Returns the byte length of a leading Ex command modifier (with optional
/// leading count for count-accepting modifiers), or `0` if `source` does not
/// start with a valid modifier.
pub fn modifier_len(source: &[u8]) -> usize {
    let mut offset = 0usize;
    if source.first().is_some_and(u8::is_ascii_digit) {
        offset = source.iter().take_while(|b| b.is_ascii_digit()).count();
        offset += source[offset..]
            .iter()
            .take_while(|b| matches!(b, b' ' | b'\t'))
            .count();
    }
    let rest = &source[offset..];
    let Some(&first) = rest.first() else {
        return 0;
    };
    let candidates = match first {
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
        let matched = rest
            .iter()
            .zip(name.iter())
            .take_while(|(a, b)| a == b)
            .count();
        let followed_by_alpha = rest.get(matched).is_some_and(u8::is_ascii_alphabetic);
        if matched >= minimum && !followed_by_alpha && (offset == 0 || has_count) {
            return offset + matched;
        }
    }
    0
}

pub unsafe extern "C" fn reovim_modifier_len(source: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated Ex command string.
    let bytes = unsafe { core::ffi::CStr::from_ptr(source.cast()).to_bytes() };
    modifier_len(bytes) as i32
}

pub mod lifecycle;

pub mod pending;

pub mod cleanup;

pub mod commands;

pub mod try_commands;

pub mod retired;

pub use reovim_aborting as aborting;

#[cfg(test)]
mod modifier_len_tests {
    use super::modifier_len;

    #[test]
    fn recognizes_abbreviations_and_rejects_short_or_trailing_alpha() {
        assert_eq!(modifier_len(b""), 0);
        assert_eq!(modifier_len(b"echo 1"), 0);
        assert_eq!(modifier_len(b"sil echo 1"), 3);
        assert_eq!(modifier_len(b"silent! echo 1"), 6);
        assert_eq!(modifier_len(b"si echo 1"), 0);
        assert_eq!(modifier_len(b"silentx echo 1"), 0);
        assert_eq!(modifier_len(b"vert split"), 4);
        assert_eq!(modifier_len(b"noautocmd w"), 9);
        assert_eq!(modifier_len(b"noa w"), 3);
    }

    #[test]
    fn enforces_count_prefix_rules() {
        assert_eq!(modifier_len(b"3tab split"), 4);
        assert_eq!(modifier_len(b"12 \t verbose echo"), 12);
        assert_eq!(modifier_len(b"2silent echo"), 0);
        assert_eq!(modifier_len(b"123"), 0);
    }
}
