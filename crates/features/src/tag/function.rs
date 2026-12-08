//! Tagfunc arguments and returned dictionaries share canonical Rust value owners.
use crate::{
    garray::GArray,
    value::{self, Callback, Payload, Value, mbyte::Position},
};
use core::ptr;

const fn empty_value() -> Value {
    Value {
        kind: 0,
        lock: 0,
        data: Payload { number: 0 },
    }
}
const BUFFER_OPTION: usize = 10328;
pub(super) const BUFFER_CALLBACK: usize = 10336;
pub(super) const WINDOW_STACK: usize = 9016;
const STACK_SIZE: usize = 64;
const STACK_USER: usize = 56;
pub(super) const WINDOW_LENGTH: usize = 10300;
pub(super) const WINDOW_INDEX: usize = 10296;
pub(super) const WINDOW_CURSOR: usize = 136;
fn invalid() {
    // SAFETY: Static NUL-terminated error string on the editor main thread.
    unsafe {
        crate::message::reovim_emsg(c"E987: Invalid return value from tagfunc".as_ptr().cast());
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TagFieldKey {
    Name,
    Filename,
    Cmd,
    Kind,
    Extra,
}

impl TagFieldKey {
    #[inline]
    fn from_bytes(key: &[u8]) -> Self {
        match key {
            b"name" => Self::Name,
            b"filename" => Self::Filename,
            b"cmd" => Self::Cmd,
            b"kind" => Self::Kind,
            _ => Self::Extra,
        }
    }

    #[inline]
    fn slot(self) -> Option<usize> {
        match self {
            Self::Name => Some(0),
            Self::Filename => Some(1),
            Self::Cmd => Some(2),
            Self::Kind => Some(3),
            Self::Extra => None,
        }
    }
}
#[inline]
fn copy_string(out: *mut u8, source: *const u8) -> *mut u8 {
    // SAFETY: `source` is NUL-terminated and `out` has capacity for `strlen(source) + 1` bytes.
    unsafe {
        let n = crate::text::length(source);
        ptr::copy_nonoverlapping(source, out, n + 1);
        out.add(n)
    }
}
/// # Safety
/// Callback arguments/return values obey Native reference counts and owned-record lifetimes.
pub(crate) fn reovim_tag_function(
    pat: *mut u8,
    ga: *mut GArray,
    count: *mut i32,
    flags: i32,
    filename: *mut u8,
) -> i32 {
    unsafe {
        let win = (*super::retired::curwin_ptr()).cast::<u8>();
        let len = *win.add(WINDOW_LENGTH).cast::<i32>();
        let mut tag = ptr::null_mut();
        if len > 0 {
            let index = *win.add(WINDOW_INDEX).cast::<i32>();
            tag = win
                .add(WINDOW_STACK)
                .add((if index == len { index - 1 } else { index }) as usize * STACK_SIZE);
        }
        let buffer = (*super::retired::curbuf_ptr()).cast::<u8>();
        if **buffer.add(BUFFER_OPTION).cast::<*mut u8>() == 0
            || (*buffer.add(BUFFER_CALLBACK).cast::<Callback>()).kind == 0
        {
            return 0;
        }
        let mut args = [empty_value(); 4];
        let mut flags_string = [0u8; 4];
        args[0].kind = 2;
        args[0].data.string = pat;
        args[1].kind = 2;
        let dict = value::reovim_tv_dict_alloc_lock(2);
        if flags & 64 == 0 && !tag.is_null() {
            let data = *tag.add(STACK_USER).cast::<*mut u8>();
            if !data.is_null() {
                value::reovim_tv_dict_add_str_len(dict, c"user_data".as_ptr().cast(), 9, data, -1);
            }
        }
        if !filename.is_null() {
            value::reovim_tv_dict_add_str_len(
                dict,
                c"buf_ffname".as_ptr().cast(),
                10,
                filename,
                -1,
            );
        }
        (*dict).refs += 1;
        args[2].kind = 5;
        args[2].data.dict = dict;
        args[3].kind = 0;
        let mut n = 0;
        if reovim_base::editor_globals::g_tag_at_cursor() != 0 {
            flags_string[n] = b'c';
            n += 1;
        }
        if flags & 64 != 0 {
            flags_string[n] = b'i';
            n += 1;
        }
        if flags & 4 != 0 {
            flags_string[n] = b'r';
        }
        args[1].data.string = flags_string.as_mut_ptr();
        let saved = *(*super::retired::curwin_ptr())
            .cast::<u8>()
            .add(WINDOW_CURSOR)
            .cast::<Position>();
        let mut returned = empty_value();
        let ret = &raw mut returned;
        let called = crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_call(
            (*super::retired::curbuf_ptr())
                .cast::<u8>()
                .add(BUFFER_CALLBACK)
                .cast(),
            3,
            args.as_mut_ptr(),
            ret,
        );
        *(*super::retired::curwin_ptr())
            .cast::<u8>()
            .add(WINDOW_CURSOR)
            .cast::<Position>() = saved;
        crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(*super::retired::curwin_ptr());
        (*dict).refs -= 1;
        if !called {
            return 0;
        }
        if (*ret).kind == 8 && (*ret).data.small == 0 {
            value::clear_value(ret);
            return 2;
        }
        if (*ret).kind != 4 || (*ret).data.list.is_null() {
            value::clear_value(ret);
            invalid();
            return 0;
        }
        let names_only = flags & 2 != 0;
        let mut item = (*(*ret).data.list).first;
        let mut total = 0;
        let result = 1;
        while !item.is_null() {
            let tv = ptr::addr_of_mut!((*item).value);
            if (*tv).kind != 5 {
                invalid();
                break;
            }
            let d = (*tv).data.dict;
            let mut size = 2;
            let mut fields = [ptr::null_mut::<u8>(); 4];
            let mut extra = false;
            value::each_dict(d, |_, di| {
                let tv = ptr::addr_of_mut!((*di).value);
                if (*tv).kind != 2 || (*tv).data.string.is_null() {
                    return true;
                }
                let string = (*tv).data.string;
                let key = value::dict_key(di);
                if !names_only {
                    size += crate::text::length(string) + 1;
                }
                let key_bytes = core::ffi::CStr::from_ptr(key.cast()).to_bytes();
                let kind = TagFieldKey::from_bytes(key_bytes);
                if let Some(slot) = kind.slot() {
                    fields[slot] = string;
                }
                if !names_only && matches!(kind, TagFieldKey::Extra | TagFieldKey::Kind) {
                    extra = true;
                }
                if !names_only && kind == TagFieldKey::Extra {
                    size += key_bytes.len() + 1;
                }
                true
            });
            if fields[..3].iter().any(|p| p.is_null()) {
                invalid();
                break;
            }
            if extra {
                size += 2;
            }
            let record;
            if names_only {
                let size = crate::text::length(fields[0]) + 1;
                record = crate::allocation::xmalloc(size).cast::<u8>();
                ptr::copy_nonoverlapping(fields[0], record, size);
            } else {
                record = crate::allocation::xmalloc(size + 2).cast::<u8>();
                *record = 3;
                *record.add(1) = 2;
                let mut out = copy_string(record.add(2), fields[0]);
                *out = b'\t';
                out = copy_string(out.add(1), fields[1]);
                *out = b'\t';
                out = copy_string(out.add(1), fields[2]);
                if extra {
                    *out = b';';
                    *out.add(1) = b'"';
                    *out.add(2) = 0;
                    out = out.add(2);
                    if !fields[3].is_null() {
                        *out = b'\t';
                        out = copy_string(out.add(1), fields[3]);
                    }
                    value::each_dict(d, |_, di| {
                        let tv = ptr::addr_of_mut!((*di).value);
                        if (*tv).kind != 2 || (*tv).data.string.is_null() {
                            return true;
                        }
                        let key = value::dict_key(di);
                        let key_bytes = core::ffi::CStr::from_ptr(key.cast()).to_bytes();
                        if TagFieldKey::from_bytes(key_bytes) != TagFieldKey::Extra {
                            return true;
                        }
                        *out = b'\t';
                        out = copy_string(out.add(1), key);
                        *out = b':';
                        out = copy_string(out.add(1), (*tv).data.string);
                        true
                    });
                }
            }
            crate::garray::reovim_ga_grow(ga, 1);
            *(*ga).data.cast::<*mut u8>().add((*ga).len as usize) = record;
            (*ga).len += 1;
            total += 1;
            item = (*item).next;
        }
        value::clear_value(ret);
        *count = total;
        result
    }
}

#[cfg(test)]
mod tag_field_key_tests {
    use super::TagFieldKey;

    #[test]
    fn classifies_known_and_extra_tag_keys() {
        assert_eq!(TagFieldKey::from_bytes(b"name"), TagFieldKey::Name);
        assert_eq!(TagFieldKey::Name.slot(), Some(0));
        assert_eq!(TagFieldKey::from_bytes(b"filename"), TagFieldKey::Filename);
        assert_eq!(TagFieldKey::Filename.slot(), Some(1));
        assert_eq!(TagFieldKey::from_bytes(b"cmd"), TagFieldKey::Cmd);
        assert_eq!(TagFieldKey::Cmd.slot(), Some(2));
        assert_eq!(TagFieldKey::from_bytes(b"kind"), TagFieldKey::Kind);
        assert_eq!(TagFieldKey::Kind.slot(), Some(3));
        assert_eq!(TagFieldKey::from_bytes(b"name2"), TagFieldKey::Extra);
        assert_eq!(TagFieldKey::from_bytes(b"line"), TagFieldKey::Extra);
        assert_eq!(TagFieldKey::from_bytes(b""), TagFieldKey::Extra);
        assert_eq!(TagFieldKey::Extra.slot(), None);
    }
}
