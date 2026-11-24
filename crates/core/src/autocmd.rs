//! Autocommand metadata and bounded argument parsing retain Native event identities.
use crate::decoration::ApiString;
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct EventName {
    pub length: usize,
    pub name: *const u8,
    pub event: i32,
}
include!("autocmd/event_lookup.rs");
pub mod commands;
pub mod context;
pub mod dispatch;
pub mod engine;
pub mod execution;
pub mod groups;
pub mod registration;
pub mod registry;
pub mod retired;
pub mod triggers;
use crate::ffi::libc_ext::{atoi, strncmp as compare_native};
use retired::reovim_autocmd_dispatch_host;
unsafe extern "C" {
    // Stays local: `autocmd` is the first module (crate order) to declare `snprintf` with `u8`
    // pointers, so `clashing_extern_declarations` compares the other `u8` declarations to this
    // one. Moving it makes `event`'s `c_char` declaration the reference and warns at each of them.
    fn snprintf(p: *mut u8, size: usize, format: *const u8, ...) -> i32;
}

pub(crate) unsafe fn apply_autocmds(
    event: i32,
    fname: *const u8,
    fname_io: *const u8,
    force: bool,
    buf: *mut c_void,
) -> bool {
    unsafe {
        dispatch::reovim_autocmd_apply(
            event,
            fname.cast_mut(),
            fname_io.cast_mut(),
            force,
            buf,
            &raw const reovim_autocmd_dispatch_host,
        )
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn apply_autocmds_group(
    event: i32,
    fname: *const u8,
    fname_io: *const u8,
    force: bool,
    group: i32,
    buf: *mut c_void,
    eap: *mut c_void,
    data: *mut crate::decoration::ApiObject,
) -> bool {
    unsafe {
        dispatch::apply_group(
            &reovim_autocmd_dispatch_host,
            event,
            fname.cast_mut(),
            fname_io.cast_mut(),
            force,
            group,
            buf,
            eap,
            data.cast(),
        )
    }
}

pub(crate) unsafe fn block_autocmds() {
    unsafe { dispatch::reovim_autocmd_block(&raw const reovim_autocmd_dispatch_host) }
}

pub(crate) unsafe fn unblock_autocmds() {
    unsafe { dispatch::reovim_autocmd_unblock(&raw const reovim_autocmd_dispatch_host) }
}
fn white(c: u8) -> bool {
    c == b' ' || c == b'\t'
}
unsafe fn strncmp(a: *const u8, b: *const u8, size: usize) -> i32 {
    unsafe { compare_native(a.cast(), b.cast(), size) }
}
unsafe fn field<T>(object: *mut c_void, offset: usize) -> *mut T {
    unsafe { object.byte_add(offset).cast() }
}
unsafe fn lookup(source: *const u8, size: usize) -> i32 {
    unsafe {
        let (lo, hi) = bucket(source, size);
        for i in lo..hi {
            let entry = &*NAMES.add(*INDICES.add(i) as usize);
            let mut equal = true;
            for j in 0..size {
                if !(*source.add(j)).eq_ignore_ascii_case(&*entry.name.add(j)) {
                    equal = false;
                    break;
                }
            }
            if equal {
                return entry.event.abs();
            }
        }
        COUNT
    }
}
unsafe fn parse(source: *const u8, end: *mut *mut u8) -> i32 {
    unsafe {
        let mut p = source;
        while *p != 0 && !white(*p) && *p != b',' && *p != b'|' {
            p = p.add(1);
        }
        let event = lookup(source, p.offset_from(source) as usize);
        if *p == b',' {
            p = p.add(1);
        }
        end.write(p.cast_mut());
        event
    }
}
unsafe fn ignored(event: i32, mut input: *mut u8) -> bool {
    unsafe {
        let mut result = false;
        while *input != 0 {
            let unignore = *input == b'-';
            input = input.add(unignore as usize);
            if retired::reovim_autocmd_compare_case(input, c"all".as_ptr().cast(), 3) == 0
                && (*input.add(3) == 0 || *input.add(3) == b',')
            {
                result = input == *IGNORED || (*NAMES.add(event as usize)).event <= 0;
                input = input.add(3 + usize::from(*input.add(3) == b','));
            } else if parse(input, &mut input) == event {
                if unignore {
                    return false;
                }
                result = true;
            }
        }
        result
    }
}
unsafe fn check(mut input: *mut u8) -> i32 {
    unsafe {
        let local = input != *IGNORED;
        while *input != 0 {
            if retired::reovim_autocmd_compare_case(input, c"all".as_ptr().cast(), 3) == 0
                && (*input.add(3) == 0 || *input.add(3) == b',')
            {
                input = input.add(3 + usize::from(*input.add(3) == b','));
            } else {
                input = input.add(usize::from(*input == b'-'));
                let event = parse(input, &mut input);
                if event == COUNT || (local && (*NAMES.add(event as usize)).event > 0) {
                    return 0;
                }
            }
        }
        1
    }
}
unsafe fn pattern_span(mut pattern: *const u8, start: *mut *const u8) -> usize {
    unsafe {
        while *pattern == b',' {
            pattern = pattern.add(1);
        }
        let mut p = pattern;
        let mut level = 0i32;
        while *p != 0 && (*p != b',' || level != 0 || (p > pattern && *p.sub(1) == b'\\')) {
            if *p == b'{' {
                level += 1;
            } else if *p == b'}' {
                level -= 1;
            }
            p = p.add(1);
        }
        start.write(pattern);
        p.offset_from(pattern) as usize
    }
}
unsafe fn local_pattern(pattern: *const u8, size: i32) -> bool {
    unsafe {
        size >= 8
            && strncmp(pattern, c"<buffer".as_ptr().cast(), 7) == 0
            && *pattern.add((size - 1) as usize) == b'>'
    }
}
unsafe fn local_number(pattern: *const u8, size: i32) -> i32 {
    unsafe {
        debug_assert!(local_pattern(pattern, size));
        if size == 8 {
            return *field(*CURRENT_BUFFER, BUFFER_NUMBER);
        }
        if size > 9 && *pattern.add(7) == b'=' {
            if size == 13
                && retired::reovim_autocmd_compare_case(
                    pattern,
                    c"<buffer=abuf>".as_ptr().cast(),
                    13,
                ) == 0
            {
                return *AUTOCMD_BUFFER;
            }
            let mut digits = pattern.add(8);
            while (*digits).is_ascii_digit() {
                digits = digits.add(1);
            }
            if digits == pattern.add((size - 1) as usize) {
                return atoi(pattern.add(8));
            }
        }
        0
    }
}
unsafe fn normalize(dest: *mut u8, pattern: *const u8, size: i32, number: i32) {
    unsafe {
        debug_assert!(local_pattern(pattern, size));
        let number = if number == 0 {
            *field::<i32>(*CURRENT_BUFFER, BUFFER_HANDLE)
        } else {
            number
        };
        snprintf(dest, 25, c"<buffer=%d>".as_ptr().cast(), number);
    }
}
unsafe fn flag(value: *mut bool, command: *mut *mut u8, pattern: *const u8, size: i32) -> bool {
    unsafe {
        if strncmp(*command, pattern, size as usize) == 0 && white(*(*command).add(size as usize)) {
            if *value {
                retired::reovim_autocmd_duplicate_error(pattern);
                return true;
            }
            *value = true;
            *command = crate::text::reovim_text_skipwhite((*command).add(size as usize));
        }
        false
    }
}
macro_rules! metadata {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
/// # Safety
/// Native metadata, option storage and arguments obey their original bounded/NUL contracts.
#[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*_h:*const core::ffi::c_void)->$ret{unsafe{$body}}
};}
metadata!(reovim_autocmd_event_parse,(source:*const u8,end:*mut *mut u8)->i32,{parse(source,end)});
metadata!(reovim_autocmd_event_string,(s:ApiString)->i32,{lookup(s.data,s.size)});
metadata!(reovim_autocmd_event_name,(event:i32)->*const u8,{if (0..COUNT).contains(&event){(*NAMES.add(event as usize)).name}else{c"Unknown".as_ptr().cast()}});
metadata!(reovim_autocmd_event_ignored,(event:i32,input:*mut u8)->bool,{ignored(event,input)});
metadata!(reovim_autocmd_check_ignored,(input:*mut u8)->i32,{check(input)});
metadata!(reovim_autocmd_pattern_span,(pattern:*const u8,start:*mut *const u8)->usize,{pattern_span(pattern,start)});
metadata!(reovim_autocmd_local_pattern,(pattern:*const u8,size:i32)->bool,{local_pattern(pattern,size)});
metadata!(reovim_autocmd_local_number,(pattern:*const u8,size:i32)->i32,{local_number(pattern,size)});
metadata!(reovim_autocmd_normalize,(dest:*mut u8,pattern:*const u8,size:i32,number:i32)->(),{normalize(dest,pattern,size,number)});
metadata!(reovim_autocmd_flag,(value:*mut bool,command:*mut *mut u8,pattern:*const u8,size:i32)->bool,{flag(value,command,pattern,size)});
metadata!(reovim_autocmd_nomodeline,(argument:*mut *mut u8)->bool,{if strncmp(*argument,c"<nomodeline>".as_ptr().cast(),12)==0{*argument=crate::text::reovim_text_skipwhite((*argument).add(12));false}else{true}});
metadata!(reovim_autocmd_supported,(event:*const u8)->bool,{let mut end=ptr::null_mut();parse(event,&mut end)!=COUNT});
crate::foundations::layout!(
    reovim_autocmd_metadata_layout,
    EventName {
        length,
        name,
        event
    }
);

// Compile-time values that replaced `MetadataHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `&EVENT_NAMES`
pub(crate) const NAMES: *const EventName = (&raw const crate::autocmd::retired::EVENT_NAMES).cast();
/// `&EVENT_HASH`
pub(crate) const INDICES: *const i32 = (&raw const crate::autocmd::retired::EVENT_HASH).cast();
/// `NUM_EVENTS`
pub(crate) const COUNT: i32 = crate::autocmd::retired::NUM_EVENTS as i32;
/// `&p_ei`
pub(crate) const IGNORED: *const *mut u8 =
    (&raw const crate::startup::globals_retired::p_ei).cast();
/// `&curbuf`
pub(crate) const CURRENT_BUFFER: *const *mut c_void =
    (&raw const crate::startup::globals_retired::curbuf).cast();
/// `offsetof(buf_T, b_fnum)`
pub(crate) const BUFFER_NUMBER: usize = 0;
/// `offsetof(buf_T, handle)`
pub(crate) const BUFFER_HANDLE: usize = 0;
/// `&autocmd_bufnr`
pub(crate) const AUTOCMD_BUFFER: *const i32 =
    (&raw const crate::startup::globals_retired::autocmd_bufnr).cast();
