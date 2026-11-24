//! Make/external grep command construction and cleanup retain Native ownership.
use super::{command, intake, jump, properties, render, retired, window_state};
use crate::{
    autocmd::dispatch,
    command::{buffer_commands, ranges::Exarg, shell_controller, substitution},
    garray::string_len,
    message,
    value::ValueHost,
};
use core::{ffi::c_void, ptr};
unsafe extern "C" {
    fn snprintf(out: *mut u8, size: usize, format: *const u8, ...) -> i32;
}
const IDS: [i32; 6] = [274, 248, 172, 239, 173, 240];
const LOCAL_GREP: usize = 10808;
const LOCAL_GREPFORMAT: usize = 10800;
unsafe fn values() -> &'static ValueHost {
    &retired::reovim_value_host
}
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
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
unsafe fn full_command(command: *const u8, file: *const u8) -> *mut u8 {
    unsafe {
        let mut len = string_len(*retired::p_shq_ptr()) * 2 + string_len(command) + 1;
        if **retired::p_sp_ptr() != 0 {
            len += string_len(*retired::p_sp_ptr()) + string_len(file) + 3;
        }
        let out = (values().malloc)(len).cast();
        snprintf(
            out,
            len,
            c"%s%s%s".as_ptr().cast(),
            *retired::p_shq_ptr(),
            command,
            *retired::p_shq_ptr(),
        );
        if **retired::p_sp_ptr() != 0 {
            substitution::reovim_filter_append_redir(
                out,
                len,
                *retired::p_sp_ptr(),
                file,
                retired::reovim_shell_controller_host.substitution,
            );
        }
        let m = &raw const retired::reovim_message_core_host;
        if *retired::reovim_message_core_host.column == 0 {
            *retired::reovim_message_core_host.did_out = false;
        }
        message::reovim_msg_start(m);
        message::reovim_msg_puts(c":!".as_ptr().cast(), m);
        message::reovim_msg_outtrans(out, 0, false, m);
        out
    }
}
unsafe fn errorfile() -> *mut u8 {
    unsafe {
        if **retired::p_mef_ptr() == 0 {
            let p = crate::command::ex_cmds_retired::vim_tempname();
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
            let p = (values().malloc)(len).cast();
            ptr::copy_nonoverlapping(*retired::p_mef_ptr(), p, len);
            return p;
        }
        loop {
            if retired::reovim_qf_make_start == -1 {
                retired::reovim_qf_make_start =
                    crate::environment::identity::reovim_os_get_pid() as i32;
            } else {
                retired::reovim_qf_make_offset = retired::reovim_qf_make_offset.wrapping_add(19);
            }
            let p = (values().malloc)(string_len(*retired::p_mef_ptr()) + 30).cast::<u8>();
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
                retired::reovim_qf_make_start,
                retired::reovim_qf_make_offset,
            );
            let n = string_len(p);
            ptr::copy_nonoverlapping(marker.add(2), p.add(n), string_len(marker.add(2)) + 1);
            if !retired::reovim_qf_make_exists(p) {
                return p;
            }
            (values().free)(p.cast());
        }
    }
}
unsafe fn internal(cmd: i32) -> i32 {
    unsafe {
        if !IDS[2..].contains(&cmd) {
            return 0;
        }
        let w = retired::window_host();
        let local = *field::<*mut u8>(*w.current_buf, LOCAL_GREP);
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
        let w = retired::window_host();
        let owner = &retired::reovim_quickfix_host;
        let local = *field::<*mut u8>(*w.current_buf, intake::BUFFER_ENCODING);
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
            let b = *w.current_buf;
            dispatch::reovim_autocmd_apply(
                intake::EVENTS[usize::from(post)],
                au,
                *field(b, render::BUFFER_NAME),
                true,
                b,
                &raw const retired::reovim_autocmd_dispatch_host,
            )
        };
        if !au.is_null() && event(false) && (retired::reovim_autocmd_dispatch_host.aborting)() {
            return;
        }
        let win = if crate::command::lookup::reovim_cmd_is_loclist(
            (*e).cmdidx,
            &raw const retired::reovim_ex_lookup_host,
        ) {
            *w.current_win
        } else {
            ptr::null_mut()
        };
        buffer_commands::reovim_cmd_autowrite_all(&raw const retired::reovim_buffer_command_host);
        let file = errorfile();
        if file.is_null() {
            return;
        }
        crate::command::ex_cmds_retired::os_remove(file);
        let cmd = full_command((*e).arg, file);
        shell_controller::reovim_do_shell(cmd, 0, &raw const retired::reovim_shell_controller_host);
        super::reovim_qf_increment_busy(owner);
        let format = if IDS[..2].contains(&(*e).cmdidx) {
            *retired::p_efm_ptr()
        } else {
            let local = *field::<*mut u8>(*w.current_buf, LOCAL_GREPFORMAT);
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
        let mut s = *owner.global();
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
        super::reovim_qf_decrement_busy(owner);
        crate::command::ex_cmds_retired::os_remove(file);
        (values().free)(file.cast());
        (values().free)(cmd.cast());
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
