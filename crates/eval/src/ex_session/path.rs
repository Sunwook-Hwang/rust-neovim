//! Session names, argument lists and view paths retain Native allocation ownership.
use crate::garray::GArray;
use crate::options::bytes;
use core::{ffi::CStr, ptr};
use reovim_base::typed_refs::{LiveAlist, LiveBuffer, alist, buf};
use std::ffi::CString;
use std::io::Write;
/// `sizeof(aentry_T)`
const AENTRY_SIZE: usize = 16;
/// `MAXPATHL`
pub(super) const MAXPATHL: usize = 4096;
const PATH_FLAGS: u32 = crate::paths::HOST_PATH_FLAGS;

fn should_use_short_name(
    has_short: bool,
    same_flags: bool,
    ssop_flags: u32,
    autochdir: bool,
    did_lcd: bool,
) -> bool {
    has_short && same_flags && ssop_flags & (4096 | 2048) != 0 && !autochdir && !did_lcd
}

fn normalize_backslashes(bytes: &mut [u8]) {
    for byte in bytes {
        if *byte == b'\\' {
            *byte = b'/';
        }
    }
}

pub(super) fn ses_get_fname<'a>(
    buffer: LiveBuffer<'a>,
    is_session: bool,
    ssop_flags: u32,
    autochdir: bool,
) -> Option<&'a CStr> {
    let short = buffer.read_cstr(buf::SFNAME);
    if should_use_short_name(
        short.is_some(),
        is_session,
        ssop_flags,
        autochdir,
        super::retired::did_lcd(),
    ) {
        short
    } else {
        buffer.read_cstr(buf::FULL_NAME)
    }
}

pub(super) fn ses_escape_fname(name: Option<&CStr>) -> Option<CString> {
    let raw_name = name.map_or(ptr::null(), |s| s.as_ptr().cast());
    // SAFETY: `raw_name` is null or a valid NUL-terminated `CStr`; `home` and `escaped`
    // are owned C allocations freed before returning.
    unsafe {
        let home = super::retired::home_replace_save_c(ptr::null(), raw_name);
        if home.is_null() {
            return None;
        }
        let home_len = CStr::from_ptr(home.cast()).to_bytes().len();
        normalize_backslashes(core::slice::from_raw_parts_mut(home, home_len));
        let escaped = crate::completion::reovim_vim_strsave_fnameescape(home, 0);
        reovim_base::allocation::ops::free(home.cast());
        if escaped.is_null() {
            return None;
        }
        let owned = CStr::from_ptr(escaped.cast()).to_owned();
        reovim_base::allocation::ops::free(escaped.cast());
        Some(owned)
    }
}

pub(super) fn ses_put_fname(out: &mut impl Write, name: Option<&CStr>) -> bool {
    let Some(escaped) = ses_escape_fname(name) else {
        return false;
    };
    out.write_all(escaped.to_bytes()).is_ok()
}

pub(super) fn ses_fname(
    out: &mut impl Write,
    buffer: LiveBuffer<'_>,
    is_session: bool,
    ssop_flags: u32,
    autochdir: bool,
    eol: bool,
) -> bool {
    let name = ses_get_fname(buffer, is_session, ssop_flags, autochdir);
    ses_put_fname(out, name) && (!eol || out.write_all(b"\n").is_ok())
}

pub(super) fn ses_arglist(
    out: &mut impl Write,
    command: &str,
    alist: Option<LiveAlist<'_>>,
    full: bool,
) -> bool {
    if writeln!(out, "{command}\n%argdel").is_err() {
        return false;
    }
    let Some(alist) = alist else {
        return true;
    };
    let count = alist.read(alist::COUNT).max(0) as usize;
    let mut full_buf = [0u8; MAXPATHL];
    for index in 0..count {
        // SAFETY: `LiveAlist` guarantees a live `alist_T` whose leading `GArray` holds
        // `count` `aentry_T` records; `full_buf` is a live `MAXPATHL`-byte output buffer.
        let name = unsafe {
            let array = alist.as_ptr().cast_const().cast::<GArray>();
            let entry = (*array).data.add(index * AENTRY_SIZE).cast();
            let mut name = super::retired::alist_name(entry).cast_const();
            if name.is_null() {
                None
            } else {
                if full {
                    super::retired::vim_FullName(name, full_buf.as_mut_ptr(), MAXPATHL, false);
                    name = full_buf.as_ptr();
                }
                Some(CStr::from_ptr(name.cast()))
            }
        };
        let Some(name) = name else {
            continue;
        };
        let Some(escaped) = ses_escape_fname(Some(name)) else {
            return false;
        };
        if out.write_all(b"$argadd ").is_err()
            || out.write_all(escaped.to_bytes()).is_err()
            || out.write_all(b"\n").is_err()
        {
            return false;
        }
    }
    true
}
fn count_view_name_extra<const UNIX: bool>(name: &[u8], flags: u32) -> usize {
    name.iter()
        .filter(|&&byte| {
            byte == b'='
                || if UNIX {
                    byte == b'/'
                } else {
                    crate::paths::reovim_path_separator(i32::from(byte), flags, false)
                }
        })
        .count()
}

// Platform metadata is immutable, so Unix separator checks can be selected
// outside both loops. Writes the encoded view name into `output` and returns bytes written.
fn encode_view_name<const UNIX: bool>(name: &[u8], output: &mut [u8], flags: u32) -> usize {
    let mut written = 0;
    for &byte in name {
        if byte == b'=' {
            output[written] = b'=';
            output[written + 1] = b'=';
            written += 2;
        } else if if UNIX {
            byte == b'/'
        } else {
            crate::paths::reovim_path_separator(i32::from(byte), flags, false)
        } {
            output[written] = b'=';
            output[written + 1] = if !UNIX && flags & 2 != 0 && byte == b':' {
                b'-'
            } else {
                b'+'
            };
            written += 2;
        } else {
            output[written] = byte;
            written += 1;
        }
    }
    written
}
fn build_view_file(
    view_dir: &[u8],
    name: &[u8],
    character: u8,
    flags: u32,
    separator_byte: u8,
) -> Option<CString> {
    let unix = flags & 1 != 0;
    let extra = if unix {
        count_view_name_extra::<true>(name, flags)
    } else {
        count_view_name_extra::<false>(name, flags)
    };
    let dir_len = view_dir.len();
    let needs_sep =
        dir_len != 0 && !crate::paths::native::is_after_pathsep_slice(view_dir, dir_len);
    let add_sep = needs_sep && dir_len + 2 <= MAXPATHL;
    let encoded_cap = name.len() + extra;
    let suffix_len = if character != 0 { 6 } else { 1 };
    let mut out = vec![0u8; dir_len + usize::from(add_sep) + encoded_cap + suffix_len];
    out[..dir_len].copy_from_slice(view_dir);
    let mut pos = dir_len;
    if add_sep {
        out[pos] = separator_byte;
        pos += 1;
    }
    let written = if unix {
        encode_view_name::<true>(name, &mut out[pos..pos + encoded_cap], flags)
    } else {
        encode_view_name::<false>(name, &mut out[pos..pos + encoded_cap], flags)
    };
    pos += written;
    out[pos] = b'=';
    pos += 1;
    if character != 0 {
        out[pos] = character;
        out[pos + 1..pos + 5].copy_from_slice(b".vim");
        pos += 5;
    }
    out.truncate(pos);
    CString::new(out).ok()
}

pub(super) fn get_view_file(character: u8) -> Option<CString> {
    let Some(full) = crate::value::window::host::curbuf_live()
        .and_then(|buffer| buffer.read_cstr(buf::FULL_NAME))
    else {
        let _ = super::retired::emsg_cstr(c"E32: No file name");
        return None;
    };
    // SAFETY: `full` is a valid NUL-terminated `CStr`; `home` is freed before returning.
    let home_bytes = unsafe {
        let home = super::retired::home_replace_save_c(ptr::null(), full.as_ptr().cast());
        let home_bytes = bytes(home).to_vec();
        reovim_base::allocation::ops::free(home.cast());
        home_bytes
    };
    build_view_file(
        reovim_base::option_values::VIEWDIR.read().to_bytes(),
        &home_bytes,
        character,
        PATH_FLAGS,
        crate::paths::native::separator_byte(),
    )
}

pub(super) fn ex_loadview(character: u8) {
    let Some(name) = get_view_file(character) else {
        return;
    };
    // SAFETY: `name` is a valid NUL-terminated `CString` and `do_source` runs on the main thread.
    let ok = unsafe {
        super::retired::do_source(
            name.as_ptr().cast_mut().cast(),
            false,
            super::retired::DOSO_NONE,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        let _ = crate::message::semsg_fmt(
            c"E484: Can't open file %s",
            &[crate::message::FormatArg::Str(&name)],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_view_name_unix_escapes_slashes_and_equals() {
        let input = b"~/src/a=b/file.rs";
        let extra = count_view_name_extra::<true>(input, 1);
        assert_eq!(extra, 4);
        let mut out = vec![0u8; input.len() + extra];
        let written = encode_view_name::<true>(input, &mut out, 1);
        assert_eq!(written, input.len() + extra);
        assert_eq!(&out[..written], b"~=+src=+a==b=+file.rs");
    }

    #[test]
    fn encode_view_name_windows_escapes_colon_and_backslashes() {
        let input = br"C:\work\a=b\foo.txt";
        let flags = 2 | 4;
        let extra = count_view_name_extra::<false>(input, flags);
        let mut out = vec![0u8; input.len() + extra];
        let written = encode_view_name::<false>(input, &mut out, flags);
        assert_eq!(written, input.len() + extra);
        assert_eq!(&out[..written], b"C=-=+work=+a==b=+foo.txt");
    }

    #[test]
    fn should_use_short_name_checks_all_session_preconditions() {
        assert!(should_use_short_name(true, true, 2048, false, false));
        assert!(should_use_short_name(true, true, 4096, false, false));
        assert!(!should_use_short_name(false, true, 2048, false, false));
        assert!(!should_use_short_name(true, false, 2048, false, false));
        assert!(!should_use_short_name(true, true, 0, false, false));
        assert!(!should_use_short_name(true, true, 2048, true, false));
        assert!(!should_use_short_name(true, true, 2048, false, true));
    }

    #[test]
    fn normalize_backslashes_and_build_view_file_handle_separators_and_default_view() {
        let mut buf = br"C:\a\b".to_vec();
        normalize_backslashes(&mut buf);
        assert_eq!(&buf, b"C:/a/b");

        assert_eq!(
            build_view_file(b"/tmp/view", b"~/a/b.rs", b'1', 1, b'/')
                .unwrap()
                .as_bytes(),
            b"/tmp/view/~=+a=+b.rs=1.vim"
        );
        assert_eq!(
            build_view_file(b"/tmp/view/", b"~/a/b.rs", 0, 1, b'/')
                .unwrap()
                .as_bytes(),
            b"/tmp/view/~=+a=+b.rs="
        );
    }
}
