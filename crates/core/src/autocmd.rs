//! Autocommand metadata and bounded argument parsing retain Native event identities.
use crate::decoration::ApiString;
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct EventName {
    pub length: usize,
    pub name: *const u8,
    pub event: i32,
}
#[repr(C)]
pub struct MetadataHost {
    pub names: *const EventName,
    pub indices: *const i32,
    pub count: i32,
    pub ignored: *const *mut u8,
    pub current_buffer: *const *mut c_void,
    pub buffer_number: usize,
    pub buffer_handle: usize,
    pub autocmd_buffer: *const i32,
    pub compare_case: unsafe extern "C-unwind" fn(*const u8, *const u8, usize) -> i32,
    pub duplicate_error: unsafe extern "C-unwind" fn(*const u8),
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
unsafe extern "C" {
    static reovim_autocmd_dispatch_host: dispatch::DispatchHost;
    fn atoi(p: *const u8) -> i32;
    fn snprintf(p: *mut u8, size: usize, format: *const u8, ...) -> i32;
    #[link_name = "strncmp"]
    fn compare_native(a: *const core::ffi::c_char, b: *const core::ffi::c_char, size: usize)
    -> i32;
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
unsafe fn lookup(h: &MetadataHost, source: *const u8, size: usize) -> i32 {
    unsafe {
        let (lo, hi) = bucket(source, size);
        for i in lo..hi {
            let entry = &*h.names.add(*h.indices.add(i) as usize);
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
        h.count
    }
}
unsafe fn parse(h: &MetadataHost, source: *const u8, end: *mut *mut u8) -> i32 {
    unsafe {
        let mut p = source;
        while *p != 0 && !white(*p) && *p != b',' && *p != b'|' {
            p = p.add(1);
        }
        let event = lookup(h, source, p.offset_from(source) as usize);
        if *p == b',' {
            p = p.add(1);
        }
        end.write(p.cast_mut());
        event
    }
}
unsafe fn ignored(h: &MetadataHost, event: i32, mut input: *mut u8) -> bool {
    unsafe {
        let mut result = false;
        while *input != 0 {
            let unignore = *input == b'-';
            input = input.add(unignore as usize);
            if (h.compare_case)(input, c"all".as_ptr().cast(), 3) == 0
                && (*input.add(3) == 0 || *input.add(3) == b',')
            {
                result = input == *h.ignored || (*h.names.add(event as usize)).event <= 0;
                input = input.add(3 + usize::from(*input.add(3) == b','));
            } else if parse(h, input, &mut input) == event {
                if unignore {
                    return false;
                }
                result = true;
            }
        }
        result
    }
}
unsafe fn check(h: &MetadataHost, mut input: *mut u8) -> i32 {
    unsafe {
        let local = input != *h.ignored;
        while *input != 0 {
            if (h.compare_case)(input, c"all".as_ptr().cast(), 3) == 0
                && (*input.add(3) == 0 || *input.add(3) == b',')
            {
                input = input.add(3 + usize::from(*input.add(3) == b','));
            } else {
                input = input.add(usize::from(*input == b'-'));
                let event = parse(h, input, &mut input);
                if event == h.count || (local && (*h.names.add(event as usize)).event > 0) {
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
unsafe fn local_number(h: &MetadataHost, pattern: *const u8, size: i32) -> i32 {
    unsafe {
        debug_assert!(local_pattern(pattern, size));
        if size == 8 {
            return *field(*h.current_buffer, h.buffer_number);
        }
        if size > 9 && *pattern.add(7) == b'=' {
            if size == 13 && (h.compare_case)(pattern, c"<buffer=abuf>".as_ptr().cast(), 13) == 0 {
                return *h.autocmd_buffer;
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
unsafe fn normalize(h: &MetadataHost, dest: *mut u8, pattern: *const u8, size: i32, number: i32) {
    unsafe {
        debug_assert!(local_pattern(pattern, size));
        let number = if number == 0 {
            *field::<i32>(*h.current_buffer, h.buffer_handle)
        } else {
            number
        };
        snprintf(dest, 25, c"<buffer=%d>".as_ptr().cast(), number);
    }
}
unsafe fn flag(
    h: &MetadataHost,
    value: *mut bool,
    command: *mut *mut u8,
    pattern: *const u8,
    size: i32,
) -> bool {
    unsafe {
        if strncmp(*command, pattern, size as usize) == 0 && white(*(*command).add(size as usize)) {
            if *value {
                (h.duplicate_error)(pattern);
                return true;
            }
            *value = true;
            *command = crate::text::reovim_text_skipwhite((*command).add(size as usize));
        }
        false
    }
}
macro_rules! metadata {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$h:ident,$body:block)=>{
/// # Safety
/// Native metadata, option storage and arguments obey their original bounded/NUL contracts.
#[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($arg:$ty,)*host:*const MetadataHost)->$ret{unsafe{let $h=&*host;$body}}
};}
metadata!(reovim_autocmd_event_parse,(source:*const u8,end:*mut *mut u8)->i32,h,{parse(h,source,end)});
metadata!(reovim_autocmd_event_string,(s:ApiString)->i32,h,{lookup(h,s.data,s.size)});
metadata!(reovim_autocmd_event_name,(event:i32)->*const u8,h,{if event>=0&&event<h.count{(*h.names.add(event as usize)).name}else{c"Unknown".as_ptr().cast()}});
metadata!(reovim_autocmd_event_ignored,(event:i32,input:*mut u8)->bool,h,{ignored(h,event,input)});
metadata!(reovim_autocmd_check_ignored,(input:*mut u8)->i32,h,{check(h,input)});
metadata!(reovim_autocmd_pattern_span,(pattern:*const u8,start:*mut *const u8)->usize,_h,{pattern_span(pattern,start)});
metadata!(reovim_autocmd_local_pattern,(pattern:*const u8,size:i32)->bool,_h,{local_pattern(pattern,size)});
metadata!(reovim_autocmd_local_number,(pattern:*const u8,size:i32)->i32,h,{local_number(h,pattern,size)});
metadata!(reovim_autocmd_normalize,(dest:*mut u8,pattern:*const u8,size:i32,number:i32)->(),h,{normalize(h,dest,pattern,size,number)});
metadata!(reovim_autocmd_flag,(value:*mut bool,command:*mut *mut u8,pattern:*const u8,size:i32)->bool,h,{flag(h,value,command,pattern,size)});
metadata!(reovim_autocmd_nomodeline,(argument:*mut *mut u8)->bool,_h,{if strncmp(*argument,c"<nomodeline>".as_ptr().cast(),12)==0{*argument=crate::text::reovim_text_skipwhite((*argument).add(12));false}else{true}});
metadata!(reovim_autocmd_supported,(event:*const u8)->bool,h,{let mut end=ptr::null_mut();parse(h,event,&mut end)!=h.count});
crate::foundations::layout!(
    reovim_autocmd_metadata_layout,
    MetadataHost {
        names,
        indices,
        count,
        ignored,
        current_buffer,
        buffer_number,
        buffer_handle,
        autocmd_buffer,
        compare_case,
        duplicate_error
    },
    EventName {
        length,
        name,
        event
    }
);
