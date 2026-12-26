//! Help search keeps regex, option restoration and location-list ownership connected.
use super::StackKind;
use super::stacks;
use super::{ListHandle, Stack, buffer, command, flow, intake, jump, open, properties, retired};
use crate::{
    autocmd::dispatch,
    ex_command::ExCommand,
    garray::string_len,
    options::{self, PATH_CAPACITY},
    paths::native::is_after_pathsep_slice,
    regex::{self, Match},
};
use core::{
    ffi::{CStr, c_char},
    ptr,
};
use reovim_base::{help_subject::split_language, text::option_parts};
use reovim_state::typed_refs::{BufferRef, BufferTypeKind, LiveBuffer, WindowRef, buf, win};
use std::ffi::CString;
use std::rc::Rc;
const IDS: [i32; 2] = [178, 241];
const FLAGS: [i32; 2] = [34, 3];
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
/// The location stack for `:lhelpgrep`: that of the help window, or else a new one.
fn location(new: &mut bool) -> Rc<Stack> {
    crate::value::window::host::curwin_live()
        .filter(open::shows_help)
        .or_else(open::find_help_window)
        .and_then(|window| stacks::location(stacks::of_window(window)))
        .unwrap_or_else(|| {
            *new = true;
            stacks::new_location(1)
        })
}
fn file(list: &ListHandle, name: &CStr, m: &mut Match) {
    // SAFETY: Caller supplies live `list` and NUL-terminated `name` on the editor main thread.
    unsafe {
        let fd = crate::filesystem::descriptors::reovim_os_fopen(
            name.as_ptr().cast(),
            c"r".as_ptr().cast(),
        );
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
                let start = m.start[0].offset_from(io) as i32;
                let new = flow::NewEntry {
                    name: Some(name),
                    text: CStr::from_ptr(io.cast()).to_owned().into(),
                    line,
                    column: start + 1,
                    end_column: m.end[0].offset_from(io) as i32 + 1,
                    kind: 1,
                    valid: true,
                    ..flow::NewEntry::default()
                };
                flow::reovim_qf_add_entry(list, new);
            }
            line = line.wrapping_add(1);
            crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
        }
        crate::ffi::libc_ext::fclose(fd);
    }
}
fn directory(list: &ListHandle, dir: &[u8], m: &mut Match, lang: Option<&[u8]>) {
    let Some(glob) = help_glob(dir) else {
        return;
    };
    let Some(names) = crate::completion::expand_files(&glob, FLAGS[0]) else {
        return;
    };
    for name in names.names() {
        if reovim_base::editor_globals::got_int() {
            break;
        }
        if help_file_matches_lang(name.to_bytes(), lang) {
            file(list, name, m);
        }
    }
}
fn runtime(list: &ListHandle, m: &mut Match, lang: Option<&[u8]>) {
    let runtimepath = reovim_base::option_values::RUNTIMEPATH.read();
    for path in option_parts(runtimepath.to_bytes()).at_most(4095) {
        if reovim_base::editor_globals::got_int() {
            break;
        }
        directory(list, &path, m, lang);
    }
}
/// `:helpgrep` and `:lhelpgrep`.
pub fn reovim_qf_help(e: &mut ExCommand<'_>) {
    // SAFETY: The stack, its lists and the option texts are live on the editor main thread.
    unsafe {
        let mut s = stacks::global();
        let name = if e.cmdidx == IDS[0] {
            Some(c"helpgrep")
        } else if e.cmdidx == IDS[1] {
            Some(c"lhelpgrep")
        } else {
            None
        };
        let event = |post: bool| {
            crate::autocmd::fire(
                crate::autocmd::AutoEvent::current(intake::EVENTS[usize::from(post)])
                    .named(name)
                    .file(crate::autocmd::AutoText::BufferName)
                    .forced(),
            )
        };
        if name.is_some()
            && event(false)
            && crate::upcalls_features::reovim_upcall_feat_ex_aborting()
        {
            return;
        }
        let blank_cpo = reovim_base::option_values::CPOPTIONS.blank();
        let mut new = false;
        if crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_is_loclist(e.cmdidx) {
            s = location(&mut new);
        }
        super::stacks::enter();
        let (pattern, language) = split_language(e.arg());
        let language = language.map(<[u8]>::to_vec);
        if language.is_some() {
            // The title is the command line up to the language.
            e.split_arg_at(pattern.len());
        }
        let mut m = retired::empty_match();
        m.prog = regex::reovim_vim_regcomp(e.arg, FLAGS[1]);
        let updated = !m.prog.is_null();
        if updated {
            s.new_list(Some(&command::title_of(e.line())));
            let list = s.current_place().unwrap_or_default();
            runtime(&list, &mut m, language.as_deref());
            regex::boundaries::reovim_regex_free_program(m.prog);
            list.with(|list| {
                list.none_valid = false;
                list.select_first();
                list.bump_changed();
            });
        }
        options::restore_cpoptions(blank_cpo);
        if updated {
            buffer::reovim_qf_buffer_update(&s, None);
        }
        if name.is_some() {
            event(true);
            if !new && s.kind == StackKind::Location && properties::find_file_window(&s).is_none() {
                super::stacks::leave();
                return;
            }
        }
        if !s.has_no_entries() {
            jump::reovim_qf_jump(&s, 0, 0, 0);
        } else {
            crate::message::semsg_fmt(
                c"E480: No match: %s",
                &[crate::message::FormatArg::from_ptr(e.arg)],
            );
        }
        super::stacks::leave();
        if new && let Some(mut curwin) = crate::value::window::host::curwin_live_mut() {
            let own = stacks::of_window(curwin.as_ref());
            if !open::shows_help(&curwin.as_ref()) || own == s.number {
                stacks::release(s.number);
            } else if own == 0 {
                curwin.write(stacks::WIN_LLIST, s.number);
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
