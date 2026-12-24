//! Make/external grep command construction and cleanup retain Native ownership.
use super::{command, intake, jump, properties, retired, window_state};
use crate::{autocmd::dispatch, garray::string_len, message, value::abi_types::Exarg};
use core::{ffi::CStr, ptr};
use reovim_state::typed_refs::{BufferRef, buf};
const IDS: [i32; 6] = [274, 248, 172, 239, 173, 240];
const LOCAL_GREP: usize = 10808;
const LOCAL_GREPFORMAT: usize = 10800;
use crate::options::field;
fn name(cmd: i32) -> *mut u8 {
    let names = [
        c"make",
        c"lmake",
        c"grep",
        c"lgrep",
        c"grepadd",
        c"lgrepadd",
    ];
    IDS.iter()
        .position(|&i| cmd == i)
        .map_or(ptr::null_mut(), |i| names[i].as_ptr().cast_mut().cast())
}
fn format_quoted_command(dst: &mut [u8], shq: &[u8], command: &[u8]) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let max_len = dst.len() - 1;
    let mut pos = 0usize;
    for part in [shq, command, shq] {
        let take = part.len().min(max_len - pos);
        dst[pos..pos + take].copy_from_slice(&part[..take]);
        pos += take;
    }
    dst[pos] = 0;
    pos
}

fn full_command(command: *const u8, file: *const u8) -> Vec<u8> {
    // SAFETY: Caller passes valid NUL-terminated command and errorfile C strings on the main thread.
    unsafe {
        let shq = reovim_base::option_values::SHELLQUOTE.read();
        let shq = shq.to_bytes();
        let cmd = core::ffi::CStr::from_ptr(command.cast()).to_bytes();
        let mut len = shq.len() * 2 + cmd.len() + 1;
        if reovim_base::option_values::SHELLPIPE.first_byte() != 0 {
            len += string_len(reovim_base::option_values::SHELLPIPE.read().as_ptr().cast())
                + string_len(file)
                + 3;
        }
        let mut out = vec![0u8; len];
        format_quoted_command(&mut out, shq, cmd);
        if reovim_base::option_values::SHELLPIPE.first_byte() != 0 {
            crate::upcalls_l4_eval::reovim_upcall_l4e_filter_append_redir(
                out.as_mut_ptr(),
                len,
                reovim_base::option_values::SHELLPIPE.read().as_ptr().cast(),
                file,
            );
        }
        if reovim_base::editor_globals::msg_col() == 0 {
            reovim_base::editor_globals::set_msg_didout(false);
        }
        message::reovim_msg_start();
        message::reovim_msg_puts(c":!".as_ptr().cast());
        message::reovim_msg_outtrans(out.as_ptr(), 0, false);
        out
    }
}
fn errorfile() -> Option<Vec<u8>> {
    // SAFETY: Option pointers and tempname allocation run on the editor main thread.
    unsafe {
        if reovim_base::option_values::MAKEEF.first_byte() == 0 {
            let p = crate::fileio::retired::c_vim_tempname();
            if p.is_null() {
                crate::message::emsg(c"E483: Can't get temp file name".as_ptr().cast());
                return None;
            }
            let mut out = CStr::from_ptr(p.cast()).to_bytes().to_vec();
            out.push(0);
            crate::allocation::xfree(p.cast());
            return Some(out);
        }
        let template = reovim_base::option_values::MAKEEF.read();
        let template = template.to_bytes();
        let Some(index) = template.windows(2).position(|w| w == b"##") else {
            let mut out = Vec::with_capacity(template.len() + 1);
            out.extend_from_slice(template);
            out.push(0);
            return Some(out);
        };
        loop {
            if retired::make_start() == -1 {
                retired::set_make_start(crate::environment::identity::reovim_os_get_pid() as i32);
            } else {
                retired::bump_make_offset();
            }
            let number = format!("{}{}", retired::make_start(), retired::make_offset());
            // nvim cuts the number to one byte less than the option is long. A cut name is the
            // same in every round, so when it exists (nvim never returns then) use all digits.
            let cut = number.len().min(template.len() - 1);
            for digits in [&number[..cut], &number[..]] {
                let candidate = errorfile_candidate(template, index, digits);
                if !retired::reovim_qf_make_exists(candidate.as_ptr()) {
                    return Some(candidate);
                }
            }
        }
    }
}
/// Returns `1` if `cmd` is a grep command and `'grepprg'` is `"internal"`, else `0`.
pub extern "C-unwind" fn reovim_qf_make_internal(cmd: i32) -> i32 {
    // SAFETY: Caller invokes on the editor main thread with initialized buffer and option globals.
    unsafe {
        if !IDS[2..].contains(&cmd) {
            return 0;
        }
        let local = *field::<*mut u8>(*crate::value::window::host::current_buf(), LOCAL_GREP);
        i32::from(if *local == 0 {
            reovim_base::option_values::GREPPRG.read().to_bytes() == b"internal"
        } else {
            CStr::from_ptr(local.cast()).to_bytes() == b"internal"
        })
    }
}
/// # Safety
/// Native options, Ex arguments, buffers and allocator/services follow the original live-state contracts.
pub(crate) fn reovim_qf_make(e: *mut Exarg) {
    // SAFETY: Caller invokes `:make`/`:grep` on the editor main thread with a valid `Exarg`.
    unsafe {
        let local = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::value::window::host::current_buf(),
        )
        .field(reovim_state::typed_refs::buf::MAKEENCODING);
        let makeencoding = reovim_base::option_values::MAKEENCODING.read();
        let encoding = if *local != 0 {
            local
        } else {
            makeencoding.as_ptr().cast_mut().cast()
        };
        if reovim_qf_make_internal((*e).cmdidx) != 0 {
            super::vimgrep::reovim_qf_vimgrep_native(e);
            return;
        }
        let au = name((*e).cmdidx);
        let event = |post: bool| {
            let b = *crate::value::window::host::current_buf();
            dispatch::reovim_autocmd_apply(
                intake::EVENTS[usize::from(post)],
                au,
                BufferRef::from_raw_unchecked(b).read(buf::FNAME),
                true,
                b,
            )
        };
        if !au.is_null()
            && event(false)
            && crate::upcalls_features::reovim_upcall_feat_ex_aborting()
        {
            return;
        }
        let win = if crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_is_loclist((*e).cmdidx) {
            *crate::value::window::host::current_win()
        } else {
            ptr::null_mut()
        };
        crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_autowrite_all();
        let Some(file) = errorfile() else {
            return;
        };
        crate::filesystem::operations::reovim_os_remove(file.as_ptr());
        let mut cmd = full_command((*e).arg, file.as_ptr());
        crate::upcalls_l4_eval::reovim_upcall_l4e_do_shell(cmd.as_mut_ptr(), 0);
        super::reovim_qf_increment_busy();
        let errorformat = reovim_base::option_values::ERRORFORMAT.read();
        let grepformat = reovim_base::option_values::GREPFORMAT.read();
        let format = if IDS[..2].contains(&(*e).cmdidx) {
            errorformat.as_ptr().cast_mut().cast()
        } else {
            let local =
                *field::<*mut u8>(*crate::value::window::host::current_buf(), LOCAL_GREPFORMAT);
            if *local != 0 {
                local
            } else {
                grepformat.as_ptr().cast_mut().cast()
            }
        };
        let result = command::reovim_qf_command_initialize(
            win,
            file.as_ptr(),
            format,
            i32::from(!IDS[4..].contains(&(*e).cmdidx)),
            command::reovim_qf_command_title(*(*e).cmdlinep),
            encoding,
        );
        let mut s = *super::global();
        assert!(!s.is_null());
        if let Some(live_win) = reovim_state::typed_refs::LiveWindow::from_raw(win) {
            s = properties::window_stack(live_win);
        }
        if !s.is_null() {
            let l = (*s).current_list_ptr();
            if result >= 0 {
                (*l).bump_changed();
            }
            let id = (*l).id;
            if !au.is_null() {
                event(true);
            }
            if result > 0 && (*e).forceit == 0 && window_state::reovim_qf_valid_id(win, id) {
                jump::reovim_qf_jump_first(s, id, 0);
            }
        }
        super::reovim_qf_decrement_busy();
        crate::filesystem::operations::reovim_os_remove(file.as_ptr());
    }
}
/// The NUL-terminated errorfile name of `template` with `digits` for the `##` at `marker`.
fn errorfile_candidate(template: &[u8], marker: usize, digits: &str) -> Vec<u8> {
    [
        &template[..marker],
        digits.as_bytes(),
        &template[marker + 2..],
        b"\0",
    ]
    .concat()
}

#[cfg(test)]
mod make_format_tests {
    use super::format_quoted_command;

    #[test]
    fn format_quoted_command_wraps_raw_bytes_and_truncates() {
        let mut buf = [0xffu8; 32];
        let n = format_quoted_command(&mut buf, b"\"", b"cargo \xfe");
        assert_eq!(&buf[..n + 1], b"\"cargo \xfe\"\0");

        let mut small = [0xffu8; 5];
        let n = format_quoted_command(&mut small, b"'", b"make");
        assert_eq!(&small[..n + 1], b"'mak\0");
    }

    #[test]
    fn errorfile_candidate_expands_marker_preserving_raw_bytes() {
        let name = super::errorfile_candidate(b"err_##_\xfe.log", 4, "12319");
        assert_eq!(name, b"err_12319_\xfe.log\0");
        assert_eq!(super::errorfile_candidate(b"##", 0, "1"), b"1\0");
    }
}
