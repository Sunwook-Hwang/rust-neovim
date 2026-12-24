//! Help search keeps regex, option restoration and location-list ownership connected.
use super::{
    List, Stack, buffer, command, flow, intake, jump,
    open::{self, BufType},
    properties, retired,
};
use crate::{
    autocmd::dispatch,
    garray::string_len,
    options::{self, OptionData, OptionString, OptionValue, PATH_CAPACITY},
    paths::native::is_after_pathsep_slice,
    regex::{self, Match},
    value::abi_types::Exarg,
};
use core::{ffi::c_char, ptr};
use reovim_base::text::option_parts;
use reovim_state::typed_refs::{BufferRef, LiveBuffer, WindowRef, buf, win};
use std::ffi::CString;
const IDS: [i32; 2] = [178, 241];
const FLAGS: [i32; 2] = [34, 3];
const CPO_OPTION: i32 = crate::options::ids::K_OPT_CPOPTIONS;
const HELP_GLOB_SUFFIX: &[u8] = b"doc/*.\\(txt\\|??x\\)";
use crate::options::field;

/// Pure Safe Rust trailing whitespace trim matching C's `*(char*)p <= ' '` semantics
/// (preserving platform `c_char` signedness for high bytes) on a NUL-terminated buffer.
pub(crate) fn trim_trailing_signed_ws(buf: &mut [u8]) -> usize {
    let mut n = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    while n > 0 && i32::from(buf[n - 1] as c_char) <= i32::from(b' ') {
        n -= 1;
        buf[n] = 0;
    }
    n
}

/// Pure Safe Rust language filter for `:helpgrep` help files (`*.txt` / `*.??x`).
pub(crate) fn help_file_matches_lang(name: &[u8], lang: Option<&[u8]>) -> bool {
    let Some(lang) = lang else {
        return true;
    };
    if name.len() < 3 || lang.len() < 2 {
        return false;
    }
    let tail = &name[name.len() - 3..];
    tail[..2].eq_ignore_ascii_case(&lang[..2])
        || (lang[..2].eq_ignore_ascii_case(b"en") && tail.eq_ignore_ascii_case(b"txt"))
}

/// The wildcard for the help files below the 'runtimepath' entry `dir`, or `None` when it is
/// longer than a path can be.
fn help_glob(dir: &[u8]) -> Option<CString> {
    let mut glob = dir.to_vec();
    if !dir.is_empty() && !is_after_pathsep_slice(dir, dir.len()) {
        glob.push(std::path::MAIN_SEPARATOR as u8);
    }
    glob.extend_from_slice(HELP_GLOB_SUFFIX);
    if glob.len() >= PATH_CAPACITY {
        return None;
    }
    CString::new(glob).ok()
}
fn location(new: &mut bool) -> *mut Stack {
    // SAFETY: `curwin` and window location-list slots are live on the editor main thread.
    unsafe {
        let curwin = WindowRef::from_raw_unchecked(*crate::value::window::host::current_win());
        let p = if LiveBuffer::from_raw(curwin.read(win::BUFFER).cast())
            .is_some_and(|b| open::is_type(b, BufType::Help))
        {
            curwin.as_ptr()
        } else {
            open::reovim_qf_open_find_help()
        };
        let mut s: *mut Stack = if p.is_null() {
            ptr::null_mut()
        } else {
            *field(p, crate::quickfix::OFF_WIN_LL)
        };
        if s.is_null() {
            s = super::reovim_qf_alloc_stack(1, 1);
            *new = true;
        }
        s
    }
}
fn file(list: *mut List, name: *mut u8, m: &mut Match) {
    // SAFETY: Caller supplies live `list` and NUL-terminated `name` on the editor main thread.
    unsafe {
        let fd = crate::filesystem::descriptors::reovim_os_fopen(name, c"r".as_ptr().cast());
        if fd.is_null() {
            return;
        }
        let mut line = 1i32;
        let io = crate::startup::globals_retired::IObuff.get().cast::<u8>();
        while !crate::fileio::stdio::vim_fgets(io, 1025, fd)
            && !reovim_base::editor_globals::got_int()
        {
            if regex::reovim_vim_regexec_string(m, io, 0, false) {
                let io_slice = core::slice::from_raw_parts_mut(io, 1025);
                trim_trailing_signed_ws(io_slice);
                if flow::reovim_qf_add_entry(
                    list,
                    ptr::null_mut(),
                    name,
                    ptr::null_mut(),
                    0,
                    io,
                    line,
                    0,
                    m.start[0].offset_from(io) as i32 + 1,
                    m.end[0].offset_from(io) as i32 + 1,
                    0,
                    ptr::null_mut(),
                    0,
                    1,
                    ptr::null_mut(),
                    1,
                ) == 0
                {
                    reovim_base::editor_globals::set_got_int(true);
                    break;
                }
            }
            line = line.wrapping_add(1);
            crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
        }
        crate::ffi::libc_ext::fclose(fd);
    }
}
fn directory(list: *mut List, dir: &[u8], m: &mut Match, lang: Option<&[u8]>) {
    let Some(glob) = help_glob(dir) else {
        return;
    };
    // SAFETY: `list` and `m` are live main-thread pointers; `glob` outlives the expansion.
    unsafe {
        let mut count = 0;
        let mut names = ptr::null_mut();
        let mut pattern = glob.as_ptr().cast_mut().cast();
        if crate::paths::retired::entry_gen_expand_wildcards(
            1,
            &mut pattern,
            &mut count,
            &mut names,
            FLAGS[0],
        ) == 1
            && count > 0
        {
            for &name in core::slice::from_raw_parts(names, count as usize) {
                if reovim_base::editor_globals::got_int() {
                    break;
                }
                let name_bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
                if !help_file_matches_lang(name_bytes, lang) {
                    continue;
                }
                file(list, name, m);
            }
            crate::paths::retired::entry_free_wild(count, names);
        }
    }
}
fn runtime(list: *mut List, m: &mut Match, lang: Option<&[u8]>) {
    let runtimepath = reovim_base::option_values::RUNTIMEPATH.read();
    for path in option_parts(runtimepath.to_bytes()).at_most(4095) {
        if reovim_base::editor_globals::got_int() {
            break;
        }
        directory(list, &path, m, lang);
    }
}
/// # Safety
/// Native hosts, borrowed inputs and Quickfix lifetimes follow their original contracts.
pub(crate) fn reovim_qf_help(e: *mut Exarg) {
    // SAFETY: `e` is a live `exarg_T*` on the editor main thread.
    unsafe {
        let mut s = *super::global();
        assert!(!s.is_null());
        let name: *mut u8 = if (*e).cmdidx == IDS[0] {
            c"helpgrep".as_ptr().cast_mut().cast()
        } else if (*e).cmdidx == IDS[1] {
            c"lhelpgrep".as_ptr().cast_mut().cast()
        } else {
            ptr::null_mut()
        };
        let event = |post: bool| {
            let b = *crate::value::window::host::current_buf();
            dispatch::reovim_autocmd_apply(
                intake::EVENTS[usize::from(post)],
                name,
                BufferRef::from_raw_unchecked(b).read(buf::FNAME),
                true,
                b,
            )
        };
        if !name.is_null()
            && event(false)
            && crate::upcalls_features::reovim_upcall_feat_ex_aborting()
        {
            return;
        }
        let blank_cpo = reovim_base::option_values::CPOPTIONS.blank();
        let mut new = false;
        if crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_is_loclist((*e).cmdidx) {
            s = location(&mut new);
        }
        super::reovim_qf_increment_busy();
        let lang_ptr = crate::upcalls_l4_eval::reovim_upcall_l4e_help_language((*e).arg);
        let lang =
            (!lang_ptr.is_null()).then(|| core::ffi::CStr::from_ptr(lang_ptr.cast()).to_bytes());
        let mut m = retired::empty_match();
        m.prog = regex::reovim_vim_regcomp((*e).arg, FLAGS[1]);
        let updated = !m.prog.is_null();
        if updated {
            super::reovim_qf_new_list(s, command::reovim_qf_command_title(*(*e).cmdlinep));
            let list = (*s).current_list_ptr();
            runtime(list, &mut m, lang);
            regex::boundaries::reovim_regex_free_program(m.prog);
            (*list).none_valid = false;
            (*list).current = (*list).first;
            (*list).index = 1;
            (*list).bump_changed();
        }
        if let Some(saved) = blank_cpo.restore_unless_set()
            && reovim_base::option_values::CPOPTIONS.first_byte() == 0
        {
            options::reovim_set_option_value_give_err(
                CPO_OPTION,
                OptionValue {
                    kind: 2,
                    data: OptionData {
                        string: OptionString {
                            data: saved.as_ptr().cast_mut().cast(),
                            size: saved.count_bytes(),
                        },
                    },
                },
                0,
            );
        }
        if updated {
            buffer::reovim_qf_buffer_update(s, ptr::null_mut());
        }
        if !name.is_null() {
            event(true);
            if !new && (*s).kind == 1 && properties::reovim_qf_find_file_window(s).is_null() {
                super::reovim_qf_decrement_busy();
                return;
            }
        }
        if !(*s).current_list().is_none_or(super::List::is_empty) {
            jump::reovim_qf_jump(s, 0, 0, 0);
        } else {
            crate::message::semsg_fmt(
                c"E480: No match: %s".as_ptr().cast(),
                &[crate::message::FormatArg::Str((*e).arg)],
            );
        }
        super::reovim_qf_decrement_busy();
        if (*e).cmdidx == IDS[1] {
            let curwin = WindowRef::from_raw_unchecked(*crate::value::window::host::current_win());
            let slot = field::<*mut Stack>(curwin.as_ptr(), crate::quickfix::OFF_WIN_LL);
            if !LiveBuffer::from_raw(curwin.read(win::BUFFER).cast())
                .is_some_and(|b| open::is_type(b, BufType::Help))
                || *slot == s
            {
                if new {
                    super::reovim_qf_free_location(&mut s);
                }
            } else if (*slot).is_null() && new {
                *slot = s;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PATH_CAPACITY, help_file_matches_lang, help_glob, trim_trailing_signed_ws};

    #[test]
    fn trim_trailing_signed_ws_strips_ascii_ws_and_control() {
        let mut buf = *b"hello world \t\r\n\0xxxx";
        let n = trim_trailing_signed_ws(&mut buf);
        assert_eq!(&buf[..n + 1], b"hello world\0");

        let mut empty = *b"   \n\0";
        assert_eq!(trim_trailing_signed_ws(&mut empty), 0);
        assert_eq!(empty[0], 0);
    }

    #[test]
    fn help_file_matches_lang_handles_en_txt_custom_and_short_names() {
        assert!(help_file_matches_lang(b"doc/intro.txt", None));
        assert!(help_file_matches_lang(b"doc/intro.txt", Some(b"en")));
        assert!(help_file_matches_lang(b"doc/intro.ENx", Some(b"en")));
        assert!(help_file_matches_lang(b"doc/intro.jax", Some(b"ja")));
        assert!(!help_file_matches_lang(b"doc/intro.txt", Some(b"ja")));
        assert!(!help_file_matches_lang(b"doc/intro.frx", Some(b"en")));
        // Short names (< 3 bytes) must not underflow.
        assert!(!help_file_matches_lang(b"ab", Some(b"en")));
        assert!(!help_file_matches_lang(b"", Some(b"en")));
    }

    #[test]
    fn help_glob_adds_one_separator_and_rejects_a_path_too_long() {
        let glob = help_glob(b"/rtp/").expect("fits");
        assert_eq!(glob.as_bytes(), b"/rtp/doc/*.\\(txt\\|??x\\)");
        let glob = help_glob(b"").expect("fits");
        assert_eq!(glob.as_bytes(), b"doc/*.\\(txt\\|??x\\)");
        assert!(
            help_glob(b"/rtp")
                .expect("fits")
                .as_bytes()
                .ends_with(b"rtp/doc/*.\\(txt\\|??x\\)")
        );
        assert!(help_glob(&[b'a'; PATH_CAPACITY - 5]).is_none());
    }
}
