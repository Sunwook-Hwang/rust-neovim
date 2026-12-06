//! Make/external grep command construction and cleanup retain Native ownership.
use super::{command, intake, jump, properties, render, retired, window_state};
use crate::ffi::libc_ext::snprintf;
use crate::{autocmd::dispatch, garray::string_len, message, value::abi_types::Exarg};
use core::{ffi::c_void, ptr};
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

unsafe fn full_command(command: *const u8, file: *const u8) -> *mut u8 {
    unsafe {
        let shq = core::ffi::CStr::from_ptr((*retired::p_shq_ptr()).cast()).to_bytes();
        let cmd = core::ffi::CStr::from_ptr(command.cast()).to_bytes();
        let mut len = shq.len() * 2 + cmd.len() + 1;
        if **retired::p_sp_ptr() != 0 {
            len += string_len(*retired::p_sp_ptr()) + string_len(file) + 3;
        }
        let out = crate::allocation::xmalloc(len).cast::<u8>();
        let out_buf = core::slice::from_raw_parts_mut(out, len);
        format_quoted_command(out_buf, shq, cmd);
        if **retired::p_sp_ptr() != 0 {
            crate::upcalls_l4_eval::reovim_upcall_l4e_filter_append_redir(
                out,
                len,
                *retired::p_sp_ptr(),
                file,
            );
        }
        if *crate::message::host::column() == 0 {
            *crate::message::host::did_out() = false;
        }
        message::reovim_msg_start();
        message::reovim_msg_puts(c":!".as_ptr().cast());
        message::reovim_msg_outtrans(out, 0, false);
        out
    }
}
unsafe fn errorfile() -> *mut u8 {
    unsafe {
        if **retired::p_mef_ptr() == 0 {
            let p = crate::fileio::retired::c_vim_tempname();
            if p.is_null() {
                crate::message::emsg(c"E483: Can't get temp file name".as_ptr().cast());
            }
            return p;
        }
        let mut marker = *retired::p_mef_ptr();
        while *marker != 0 {
            if *marker == b'#' && *marker.add(1) == b'#' {
                break;
            }
            marker = marker.add(1);
        }
        if *marker == 0 {
            let len = string_len(*retired::p_mef_ptr()) + 1;
            let p = crate::allocation::xmalloc(len).cast();
            ptr::copy_nonoverlapping(*retired::p_mef_ptr(), p, len);
            return p;
        }
        loop {
            if *retired::reovim_qf_make_start.get() == -1 {
                *retired::reovim_qf_make_start.get() =
                    crate::environment::identity::reovim_os_get_pid() as i32;
            } else {
                *retired::reovim_qf_make_offset.get() =
                    (*retired::reovim_qf_make_offset.get()).wrapping_add(19);
            }
            let p = crate::allocation::xmalloc(string_len(*retired::p_mef_ptr()) + 30).cast::<u8>();
            ptr::copy_nonoverlapping(
                *retired::p_mef_ptr(),
                p,
                string_len(*retired::p_mef_ptr()) + 1,
            );
            let index = marker.offset_from(*retired::p_mef_ptr()) as usize;
            // The original capacity is the full copied pattern length, not the suffix capacity.
            snprintf(
                p.add(index),
                string_len(p),
                c"%d%d".as_ptr().cast(),
                *retired::reovim_qf_make_start.get(),
                *retired::reovim_qf_make_offset.get(),
            );
            let n = string_len(p);
            ptr::copy_nonoverlapping(marker.add(2), p.add(n), string_len(marker.add(2)) + 1);
            if !retired::reovim_qf_make_exists(p) {
                return p;
            }
            crate::allocation::xfree(p.cast());
        }
    }
}
unsafe fn internal(cmd: i32) -> i32 {
    unsafe {
        if !IDS[2..].contains(&cmd) {
            return 0;
        }
        let local = *field::<*mut u8>(*crate::value::window::host::current_buf(), LOCAL_GREP);
        let p = if *local == 0 {
            *retired::p_gp_ptr()
        } else {
            local
        };
        let expected = b"internal\0";
        for (i, &b) in expected.iter().enumerate() {
            if *p.add(i) != b {
                return 0;
            }
        }
        1
    }
}
unsafe fn run(e: *mut Exarg) {
    unsafe {
        let local = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::value::window::host::current_buf(),
        )
        .field(reovim_state::typed_refs::buf::ENCODING);
        let encoding = if *local != 0 {
            local
        } else {
            *retired::p_menc_ptr()
        };
        if internal((*e).cmdidx) != 0 {
            super::vimgrep::reovim_qf_vimgrep_native(e);
            return;
        }
        let au = name((*e).cmdidx);
        let event = |post: bool| {
            let b = *crate::value::window::host::current_buf();
            dispatch::reovim_autocmd_apply(
                intake::EVENTS[usize::from(post)],
                au,
                *field(b, render::BUFFER_NAME),
                true,
                b,
            )
        };
        if !au.is_null() && event(false) && crate::upcalls_l4_eval::reovim_upcall_l4e_aborting() {
            return;
        }
        let win = if crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_is_loclist((*e).cmdidx) {
            *crate::value::window::host::current_win()
        } else {
            ptr::null_mut()
        };
        crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_autowrite_all();
        let file = errorfile();
        if file.is_null() {
            return;
        }
        crate::filesystem::operations::reovim_os_remove(file);
        let cmd = full_command((*e).arg, file);
        crate::upcalls_l4_eval::reovim_upcall_l4e_do_shell(cmd, 0);
        super::reovim_qf_increment_busy();
        let format = if IDS[..2].contains(&(*e).cmdidx) {
            *retired::p_efm_ptr()
        } else {
            let local =
                *field::<*mut u8>(*crate::value::window::host::current_buf(), LOCAL_GREPFORMAT);
            if *local != 0 {
                local
            } else {
                *retired::p_gefm_ptr()
            }
        };
        let result = command::reovim_qf_command_initialize(
            win,
            file,
            format,
            i32::from(!IDS[4..].contains(&(*e).cmdidx)),
            command::reovim_qf_command_title(*(*e).cmdlinep),
            encoding,
        );
        let mut s = *super::global();
        assert!(!s.is_null());
        if !win.is_null() {
            s = *field(
                win,
                if properties::ll_window(win) {
                    crate::quickfix::OFF_WIN_LL_REF
                } else {
                    crate::quickfix::OFF_WIN_LL
                },
            );
        }
        if !s.is_null() {
            let l = (*s).lists.add((*s).current as usize);
            if result >= 0 {
                super::reovim_qf_changed(l);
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
        crate::filesystem::operations::reovim_os_remove(file);
        crate::allocation::xfree(file.cast());
        crate::allocation::xfree(cmd.cast());
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Native options, Ex arguments, buffers and allocator/services follow the original live-state contracts.
pub unsafe extern "C-unwind" fn $name($($a:$t),*)->$r{unsafe{$inner($($a),*)}}
};}
export!(reovim_qf_make_command,full_command,(command:*const u8,file:*const u8)->*mut u8);
export!(reovim_qf_make_errorfile,errorfile,()->*mut u8);
export!(reovim_qf_make_internal,internal,(cmd:i32)->i32);
export!(reovim_qf_make,run,(e:*mut Exarg)->());
/// # Safety
/// Returns a static NUL-terminated command name or null.
pub unsafe extern "C" fn reovim_qf_make_name(cmd: i32) -> *mut u8 {
    name(cmd)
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
}
