//! Group identity maps and command/query parsing share the registry owner.
use super::{field, parse_event, registry, white};
use crate::{garray::string_len, maps, script::api_object::ApiString};
use core::{
    ffi::{CStr, c_void},
    mem::size_of,
    ptr,
};
const ERROR: i32 = -2;
const ALL: i32 = -3;
const DELETED: i32 = -4;

/// Pure Safe Rust scanner for a leading augroup name token (stopped by whitespace or `|`).
/// Returns `(token_len, next_offset_after_whitespace)`.
pub(crate) fn scan_group_token(input: &[u8]) -> (usize, usize) {
    let token_len = input
        .iter()
        .position(|&b| white(b) || b == b'|')
        .unwrap_or(input.len());
    let mut next = token_len;
    while next < input.len() && white(input[next]) {
        next += 1;
    }
    (token_len, next)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EventScanError {
    WildcardTrailing,
    UnknownEvent(usize),
}

/// Pure Safe Rust validator/scanner for the event list in `:autocmd` / `:doautocmd`.
/// Returns `Ok(end_offset)` on success, or `Err(EventScanError)` on invalid wildcard or unknown event.
pub(crate) fn scan_event_list(input: &[u8]) -> Result<usize, EventScanError> {
    if input.first() == Some(&b'*') {
        if let Some(&next) = input.get(1)
            && !white(next)
        {
            return Err(EventScanError::WildcardTrailing);
        }
        return Ok(1);
    }
    let mut pos = 0;
    while pos < input.len() && input[pos] != b'|' && !white(input[pos]) {
        let (event, adv) = parse_event(&input[pos..]);
        if event >= super::COUNT {
            return Err(EventScanError::UnknownEvent(pos));
        }
        pos += adv;
    }
    Ok(pos)
}

/// Pure Safe Rust lookup of the first `#` separator in an `exists('#group#event#pat')` query.
#[inline]
pub(crate) fn split_hash_offset(input: &[u8]) -> Option<usize> {
    input.iter().position(|&b| b == b'#')
}

/// Pure Safe Rust lookup of the `index`-th event name (optionally restricted to window-local events).
pub(crate) fn event_entry_by_index(index: i32, window_only: bool) -> Option<usize> {
    if !(0..super::COUNT).contains(&index) {
        return None;
    }
    if !window_only {
        return Some(index as usize);
    }
    let mut j = 0i32;
    for i in 0..super::COUNT as usize {
        j += i32::from(super::retired::EVENT_NAMES[i].event <= 0);
        if j == index + 1 {
            return Some(i);
        }
    }
    None
}
unsafe fn duplicate(text: *const u8, length: usize) -> *mut u8 {
    unsafe {
        let p = reovim_base::array_host::alloc(length + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text, p, length);
        *p.add(length) = 0;
        p
    }
}
unsafe fn borrowed(text: *const u8) -> ApiString {
    unsafe {
        ApiString {
            data: text.cast_mut(),
            size: if text.is_null() { 0 } else { string_len(text) },
        }
    }
}
unsafe fn find(name: *const u8) -> i32 {
    unsafe { find_key(borrowed(name)) }
}
unsafe fn find_key(key: ApiString) -> i32 {
    unsafe {
        let initial = 0i32;
        let value = *maps::reovim_map_get(
            crate::autocmd::registry::NAMES,
            ptr::addr_of!(key).cast(),
            size_of::<ApiString>(),
            3,
            size_of::<i32>(),
            ptr::addr_of!(initial).cast(),
        )
        .cast::<i32>();
        if value == DELETED || value > 0 {
            value
        } else {
            ERROR
        }
    }
}
unsafe fn map_delete(id: i32, name: *const u8) {
    unsafe {
        if !name.is_null() {
            let mut key = ApiString {
                data: name.cast_mut(),
                size: string_len(name),
            };
            let mut original = ApiString {
                data: ptr::null_mut(),
                size: 0,
            };
            let mut value = 0i32;
            maps::reovim_map_del(
                crate::autocmd::registry::NAMES,
                ptr::addr_of_mut!(key).cast(),
                size_of::<ApiString>(),
                3,
                size_of::<i32>(),
                ptr::addr_of_mut!(value).cast(),
                ptr::addr_of_mut!(original).cast(),
            );
            reovim_base::array_host::free(original.data.cast());
        }
        if id > 0 {
            let mut key = id;
            let mut value = ApiString {
                data: ptr::null_mut(),
                size: 0,
            };
            maps::reovim_map_del(
                crate::autocmd::registry::IDS,
                ptr::addr_of_mut!(key).cast(),
                size_of::<i32>(),
                0,
                size_of::<ApiString>(),
                ptr::addr_of_mut!(value).cast(),
                ptr::null_mut(),
            );
            reovim_base::array_host::free(value.data.cast());
        }
    }
}
pub(super) unsafe fn deleted() -> *mut u8 {
    unsafe {
        if (*GROUP_DELETED).is_null() {
            *GROUP_DELETED = c"--Deleted--".as_ptr().cast();
        }
        (*GROUP_DELETED).cast_mut()
    }
}
pub(super) unsafe fn name(mut group: i32) -> *mut u8 {
    unsafe {
        debug_assert!(group != 0);
        if group == DELETED {
            return deleted();
        }
        if group == ALL {
            group = *CURRENT;
        }
        if group == *NEXT {
            return c"END".as_ptr().cast_mut().cast();
        }
        if group > *NEXT {
            return ptr::null_mut();
        }
        let initial = ApiString {
            data: ptr::null_mut(),
            size: 0,
        };
        let value = *maps::reovim_map_get(
            crate::autocmd::registry::IDS,
            ptr::addr_of!(group).cast(),
            size_of::<i32>(),
            0,
            size_of::<ApiString>(),
            ptr::addr_of!(initial).cast(),
        )
        .cast::<ApiString>();
        if value.data.is_null() {
            deleted()
        } else {
            value.data
        }
    }
}
unsafe fn put_name(key: ApiString, value: i32) {
    unsafe {
        let initial = 0i32;
        maps::reovim_map_put_ref(
            crate::autocmd::registry::NAMES,
            ptr::addr_of!(key).cast(),
            size_of::<ApiString>(),
            3,
            size_of::<i32>(),
            ptr::addr_of!(initial).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
        )
        .cast::<i32>()
        .write(value);
    }
}
pub(super) unsafe fn add(text: *const u8) -> i32 {
    unsafe {
        debug_assert!(
            !core::ffi::CStr::from_ptr(text.cast())
                .to_bytes()
                .eq_ignore_ascii_case(b"end")
        );
        let mut key = borrowed(text);
        let old = find_key(key);
        if old > 0 {
            return old;
        }
        if old == DELETED {
            map_delete(old, text);
            // Reacquire the name after the deletion/free service boundary.
            key = borrowed(text);
        }
        let id = *NEXT;
        *NEXT += 1;
        let mut value = key;
        // Native cstr_to_string preserves NULL, and duplicates non-NULL empty strings.
        // The two maps own independent allocations.
        if !text.is_null() {
            key.data = duplicate(text, key.size);
            value.data = duplicate(text, value.size);
        }
        put_name(key, id);
        let initial = ApiString {
            data: ptr::null_mut(),
            size: 0,
        };
        maps::reovim_map_put_ref(
            crate::autocmd::registry::IDS,
            ptr::addr_of!(id).cast(),
            size_of::<i32>(),
            0,
            size_of::<ApiString>(),
            ptr::addr_of!(initial).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
        )
        .cast::<ApiString>()
        .write(value);
        id
    }
}
pub(super) unsafe fn delete(text: *const u8, legacy: bool) {
    unsafe {
        let group = find(text);
        if group == ERROR {
            super::retired::reovim_autocmd_group_message(0, text);
            return;
        }
        if group == *CURRENT {
            super::retired::reovim_autocmd_group_message(1, text);
            return;
        }
        for event in 0..crate::autocmd::registry::COUNT {
            let commands = crate::autocmd::registry::COMMANDS.add(event as usize);
            let mut i = 0;
            while i < (*commands).size {
                let ac = (*commands).items.add(i);
                let pat = (*ac).pattern;
                if !pat.is_null() && (*pat).group == group {
                    if legacy {
                        super::retired::reovim_autocmd_group_message(2, text);
                        put_name(borrowed(text), DELETED);
                        map_delete((*pat).group, ptr::null());
                        return;
                    }
                    registry::release(ac);
                }
                i += 1;
            }
        }
        map_delete(group, text);
        registry::cleanup();
    }
}
pub(super) unsafe fn argument_group(input: *mut *mut u8) -> i32 {
    // SAFETY: Caller guarantees `*input` is a valid NUL-terminated C string.
    unsafe {
        let start = *input;
        let bytes = CStr::from_ptr(start.cast()).to_bytes();
        let (token_len, next_off) = scan_group_token(bytes);
        if token_len == 0 {
            return ALL;
        }
        let copy = duplicate(start, token_len);
        let group = find(copy);
        if group != ERROR {
            *input = start.add(next_off);
        }
        reovim_base::array_host::free(copy.cast());
        if group == ERROR { ALL } else { group }
    }
}
pub(super) unsafe fn event_skip(input: *mut u8, have_group: bool) -> *mut u8 {
    // SAFETY: Caller guarantees `input` is a valid NUL-terminated C string.
    unsafe {
        let bytes = CStr::from_ptr(input.cast()).to_bytes();
        match scan_event_list(bytes) {
            Ok(end_off) => input.add(end_off),
            Err(EventScanError::WildcardTrailing) => {
                super::retired::reovim_autocmd_group_message(3, input);
                ptr::null_mut()
            }
            Err(EventScanError::UnknownEvent(off)) => {
                super::retired::reovim_autocmd_group_message(
                    if have_group { 4 } else { 5 },
                    input.add(off),
                );
                ptr::null_mut()
            }
        }
    }
}
unsafe fn split(text: *mut u8) -> *mut u8 {
    // SAFETY: Caller guarantees `text` is a mutable NUL-terminated C string.
    unsafe {
        let bytes = CStr::from_ptr(text.cast()).to_bytes();
        if let Some(off) = split_hash_offset(bytes) {
            *text.add(off) = 0;
            text.add(off + 1)
        } else {
            ptr::null_mut()
        }
    }
}
unsafe fn exists(input: *const u8) -> bool {
    unsafe {
        let copy = duplicate(input, string_len(input));
        let mut pattern = split(copy);
        let mut group = find(copy);
        let event_name;
        if group == ERROR {
            group = ALL;
            event_name = copy;
        } else {
            if pattern.is_null() {
                reovim_base::array_host::free(copy.cast());
                return true;
            }
            event_name = pattern;
            pattern = split(event_name);
        }
        let event = parse_event(CStr::from_ptr(event_name.cast()).to_bytes()).0;
        let mut result = false;
        if event != super::COUNT {
            let commands = crate::autocmd::registry::COMMANDS.add(event as usize);
            let buffer = if !pattern.is_null()
                && core::ffi::CStr::from_ptr(pattern.cast())
                    .to_bytes()
                    .eq_ignore_ascii_case(b"<buffer>")
            {
                *super::CURRENT_BUFFER
            } else {
                ptr::null_mut()
            };
            for i in 0..(*commands).size {
                let pat = (*(*commands).items.add(i)).pattern;
                if !pat.is_null()
                    && (group == ALL || (*pat).group == group)
                    && (pattern.is_null()
                        || if buffer.is_null() {
                            super::retired::path_fnamecmp((*pat).pattern, pattern) == 0
                        } else {
                            (*pat).buffer == *field::<i32>(buffer, super::BUFFER_NUMBER)
                        })
                {
                    result = true;
                    break;
                }
            }
        }
        reovim_base::array_host::free(copy.cast());
        result
    }
}
macro_rules! export {
    ($symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// # Safety
        /// Host and editor-owned storage follow the Native group lifetime contract.
        pub unsafe fn $symbol($($arg:$ty,)*_h:*const c_void)->$ret{unsafe{($body)()}}
    };
}
export!(reovim_autocmd_group_map_delete,(id:i32,text:*const u8)->(),||map_delete(id,text));
export!(reovim_autocmd_deleted_group,()->*mut u8,deleted);
export!(reovim_autocmd_group_add,(text:*const u8)->i32,||add(text));
export!(reovim_autocmd_group_find,(text:*const u8)->i32,||find(text));
export!(reovim_autocmd_group_name,(group:i32)->*mut u8,||name(group));
export!(reovim_autocmd_group_exists,(text:*const u8)->bool,||find(text)>0);
export!(reovim_autocmd_group_delete,(text:*const u8,legacy:bool)->(),||delete(text,legacy));
export!(reovim_autocmd_argument_group,(input:*mut *mut u8)->i32,||argument_group(input));
export!(reovim_autocmd_event_skip,(input:*mut u8,have_group:bool)->*mut u8,||event_skip(input,have_group));
export!(reovim_autocmd_exists,(text:*const u8)->bool,||exists(text));
export!(reovim_autocmd_expand_group,(_xp:*mut c_void,index:i32)->*mut u8,||name(index+1));
export!(reovim_autocmd_expand_event,(_xp:*mut c_void,index:i32)->*mut u8,|| {
    let n=name(index+1);
    if !n.is_null(){return if !*INCLUDE || n==deleted(){c"".as_ptr().cast_mut().cast()}else{n};}
    let i=index-*NEXT;
    if !(0..super::COUNT).contains(&i) {ptr::null_mut()} else {(*super::NAMES.add(i as usize)).name.cast_mut()}
});
pub fn reovim_autocmd_event_no_group(
    _xp: *mut c_void,
    index: i32,
    window: bool,
    _h: *const c_void,
) -> *mut u8 {
    match event_entry_by_index(index, window) {
        Some(i) => super::retired::EVENT_NAMES[i].name.cast_mut(),
        None => ptr::null_mut(),
    }
}

// Compile-time values that replaced `GroupHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `&current_augroup`
pub(crate) const CURRENT: *mut i32 = crate::autocmd::retired::current_augroup.get();
/// `&next_augroup_id`
pub(crate) const NEXT: *mut i32 = crate::autocmd::retired::next_augroup_id.get();
/// `&deleted_augroup`
pub(crate) const GROUP_DELETED: *mut *const u8 = crate::autocmd::retired::deleted_augroup.get();
/// `&autocmd_include_groups`
pub(crate) const INCLUDE: *const bool = crate::autocmd::retired::autocmd_include_groups
    .get()
    .cast_const();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_group_token_boundaries() {
        assert_eq!(scan_group_token(b"MyGroup   BufRead"), (7, 10));
        assert_eq!(scan_group_token(b"MyGroup|echo"), (7, 7));
        assert_eq!(scan_group_token(b"MyGroup"), (7, 7));
        assert_eq!(scan_group_token(b"  leading"), (0, 2));
        assert_eq!(scan_group_token(b""), (0, 0));
    }

    #[test]
    fn scan_event_list_valid_and_errors() {
        assert_eq!(scan_event_list(b"*"), Ok(1));
        assert_eq!(scan_event_list(b"* *.rs"), Ok(1));
        assert_eq!(
            scan_event_list(b"*foo"),
            Err(EventScanError::WildcardTrailing)
        );
        assert_eq!(scan_event_list(b"BufRead,BufWrite *.rs"), Ok(16));
        assert_eq!(scan_event_list(b"BufRead|echo"), Ok(7));
        assert_eq!(
            scan_event_list(b"BufRead,Bogus *.rs"),
            Err(EventScanError::UnknownEvent(8))
        );
        assert_eq!(scan_event_list(b""), Ok(0));
    }

    #[test]
    fn split_hash_offset_cases() {
        assert_eq!(split_hash_offset(b"MyGroup#BufRead#*.rs"), Some(7));
        assert_eq!(split_hash_offset(b"#leading"), Some(0));
        assert_eq!(split_hash_offset(b"nohash"), None);
        assert_eq!(split_hash_offset(b""), None);
    }

    #[test]
    fn event_entry_by_index_bounds_and_window_filter() {
        assert_eq!(event_entry_by_index(-1, false), None);
        assert_eq!(event_entry_by_index(super::super::COUNT, false), None);
        assert_eq!(event_entry_by_index(0, false), Some(0));

        // Window-only filter must only return entries with `event <= 0`
        if let Some(idx) = event_entry_by_index(0, true) {
            assert!(super::super::retired::EVENT_NAMES[idx].event <= 0);
        }
        assert_eq!(event_entry_by_index(super::super::COUNT, true), None);
    }
}
