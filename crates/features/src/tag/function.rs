//! Tagfunc arguments and returned dictionaries share canonical Rust value owners.
use super::{matches::Collector, search::Search};
use crate::option_callbacks::{self, CallbackOwner, CallbackUse};
use crate::value::{self, Callback, TypedPayload, Value, mbyte::Position};
use core::ptr;
use reovim_base::{buffer_store::BufferNumber, typed_refs::FieldOffset};
use std::ffi::CString;

const fn empty_value() -> Value {
    Value::new(TypedPayload::Unknown)
}
const BUFFER_OPTION: usize = 10328;
pub(super) const WINDOW_CURSOR: usize = 136;
fn invalid() {
    crate::message::emsg_cstr(c"E987: Invalid return value from tagfunc");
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
/// The line of a tags file that says what a tagfunc returned.
fn build_tag_line(
    name: &[u8],
    filename: &[u8],
    cmd: &[u8],
    kind: Option<&[u8]>,
    extras: &[(&[u8], &[u8])],
) -> Vec<u8> {
    let has_extra = kind.is_some() || !extras.is_empty();
    let mut buf = Vec::with_capacity(
        name.len() + 1 + filename.len() + 1 + cmd.len() + if has_extra { 2 } else { 0 },
    );
    buf.extend_from_slice(name);
    buf.push(b'\t');
    buf.extend_from_slice(filename);
    buf.push(b'\t');
    buf.extend_from_slice(cmd);
    if has_extra {
        buf.extend_from_slice(b";\"");
        if let Some(k) = kind {
            buf.push(b'\t');
            buf.extend_from_slice(k);
        }
        for &(key, val) in extras {
            buf.push(b'\t');
            buf.extend_from_slice(key);
            buf.push(b':');
            buf.extend_from_slice(val);
        }
    }
    buf
}
/// The user data of the tag that `:tag` would go to, or of the last one behind it.
fn stack_user_data() -> Option<CString> {
    super::current_window()?.with_tags(|tags| {
        let index = tags.index().min(tags.len().checked_sub(1)?);
        tags.get(index)?.0.user_data.clone()
    })
}

/// # Safety
/// Callback arguments/return values obey Native reference counts and owned-record lifetimes.
pub(super) fn reovim_tag_function(found: &mut Collector, search: &Search<'_>) -> i32 {
    let flags = search.flags;
    unsafe {
        let Some(buffer) = crate::value::window::host::curbuf_live() else {
            return 0;
        };
        // With a reference of its own: the function can set the option.
        let held = option_callbacks::callback(
            CallbackOwner::Buffer(BufferNumber::of(buffer)),
            CallbackUse::Tag,
        );
        if buffer
            .read_cstr_bytes(FieldOffset::new(BUFFER_OPTION))
            .is_empty()
            || held.is_none()
        {
            return 0;
        }
        let mut args = [empty_value(); 4];
        let mut flags_string = [0u8; 4];
        args[0].set_payload(TypedPayload::Text(
            search.pattern.as_ptr().cast_mut().cast(),
        ));
        args[1].kind = 2;
        let mut dict = value::owned::OwnedDict::new();
        dict.lock = 2;
        if flags & 64 == 0
            && let Some(data) = stack_user_data()
        {
            dict.add_text(b"user_data", Some(&data));
        }
        if let Some(filename) = search.filename {
            dict.add_text(b"buf_ffname", Some(filename));
        }
        args[2] = dict.as_value();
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
        args[1].set_owned_string(flags_string.as_mut_ptr());
        let saved = *(reovim_base::live_state::current_window_ptr())
            .cast::<u8>()
            .add(WINDOW_CURSOR)
            .cast::<Position>();
        let mut returned = empty_value();
        let ret = &raw mut returned;
        let called =
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_call(&held, &mut args, &mut *ret);
        drop(held);
        *(reovim_base::live_state::current_window_ptr())
            .cast::<u8>()
            .add(WINDOW_CURSOR)
            .cast::<Position>() = saved;
        crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(
            crate::value::window::host::curwin(),
        );
        drop(dict);
        if !called {
            return 0;
        }
        if (*ret).kind == 8 && (*ret).data.small == 0 {
            (*ret).clear();
            return 2;
        }
        if (*ret).kind != 4 || (*ret).list_ptr().is_null() {
            (*ret).clear();
            invalid();
            return 0;
        }
        let names_only = flags & 2 != 0;
        for tv in &*(*ret).list_ptr() {
            if tv.kind != 5 {
                invalid();
                break;
            }
            let mut fields: [Option<&[u8]>; 4] = [None; 4];
            let mut extras: Vec<(&[u8], &[u8])> = Vec::new();
            for (item, _) in tv.as_dict().into_iter().flat_map(value::Dict::items) {
                let text = Some(&item.value).filter(|value| value.kind == 2);
                let Some(text) = text.and_then(Value::as_text) else {
                    continue;
                };
                let val_bytes = text.to_bytes();
                let key_bytes = item.name().to_bytes();
                let kind = TagFieldKey::from_bytes(key_bytes);
                if let Some(slot) = kind.slot() {
                    fields[slot] = Some(val_bytes);
                } else if !names_only {
                    extras.push((key_bytes, val_bytes));
                }
            }
            let (Some(name), Some(fname), Some(cmd)) = (fields[0], fields[1], fields[2]) else {
                invalid();
                break;
            };
            if names_only {
                found.push_name(name);
            } else {
                // The bucket of a match in another file with the same case.
                let line = build_tag_line(name, fname, cmd, fields[3], &extras);
                found.push_line(2, b"", &line);
            }
        }
        (*ret).clear();
        1
    }
}

#[cfg(test)]
mod tag_field_key_tests {
    use super::{TagFieldKey, build_tag_line};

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

    #[test]
    fn build_tag_line_formats_basic_and_extra_fields() {
        assert_eq!(
            build_tag_line(b"foo", b"a.c", b"/^foo/", None, &[]),
            b"foo\ta.c\t/^foo/"
        );
        assert_eq!(
            build_tag_line(b"foo", b"a.c", b"42", Some(b"f"), &[(b"line", b"42")]),
            b"foo\ta.c\t42;\"\tf\tline:42"
        );
    }
}
