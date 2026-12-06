//! Open command-line buffers, tags, stdin and error lists.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{globals_retired, main_retired as host};
use crate::{
    upcalls_l2::reovim_upcall_l2_readfile as readfile,
    upcalls_l2_storage::reovim_upcall_l2s_buffer_empty as buf_is_empty,
    upcalls_l3::reovim_upcall_l3_qf_init as qf_init,
    upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd as do_cmdline_cmd,
    upcalls_l6_ui::reovim_upcall_l6u_c_error_exit as ui_call_error_exit,
    value::window::frame::direct::{
        buflist_new, handle_swap_exists, open_buffer, set_buflisted, set_curbuf,
    },
};
use core::ffi::{c_char, c_int};
use core::ptr;

unsafe fn check_swap_exists_action() {
    unsafe {
        if *globals_retired::swap_exists_action
            .get()
            .cast_const()
            .cast::<c_int>()
            == 2
        {
            ui_call_error_exit(1);
            super::getout(1);
        }
        handle_swap_exists(ptr::null_mut());
    }
}

pub(super) unsafe fn handle_quickfix(edit_type: c_int, file: *mut c_char) {
    if edit_type != 4 {
        return;
    }
    unsafe {
        if !file.is_null() {
            host::startup_set_errorfile(file);
        }
        let io = globals_retired::IObuff.get().cast::<u8>();
        let p_ef = *globals_retired::p_ef
            .get()
            .cast_const()
            .cast::<*mut c_char>();
        let p_efm = *globals_retired::p_efm
            .get()
            .cast_const()
            .cast::<*mut c_char>();
        let p_menc = *globals_retired::p_menc
            .get()
            .cast_const()
            .cast::<*mut c_char>();
        let ef = if p_ef.is_null() {
            b"[NULL]" as &[u8]
        } else {
            core::ffi::CStr::from_ptr(p_ef).to_bytes()
        };
        let mut msg = Vec::with_capacity(6 + ef.len());
        msg.extend_from_slice(b"cfile ");
        msg.extend_from_slice(ef);
        crate::message::copy_bytes_to_buf(io, host::IOSIZE, &msg);
        if qf_init(
            ptr::null_mut(),
            p_ef.cast(),
            p_efm.cast(),
            1,
            io.cast(),
            p_menc.cast(),
        ) < 0
        {
            crate::message::msg_putchar(i32::from(b'\n'));
            host::os_exit(3);
        }
        host::startup_time_msg(c"reading errorfile".as_ptr());
    }
}

pub(super) unsafe fn handle_tag(tag: *const c_char) {
    if tag.is_null() {
        return;
    }
    unsafe {
        let io = globals_retired::IObuff.get().cast::<u8>();
        *globals_retired::swap_exists_did_quit.get().cast::<bool>() = false;
        let tag_bytes = core::ffi::CStr::from_ptr(tag).to_bytes();
        let mut cmd = Vec::with_capacity(3 + tag_bytes.len());
        cmd.extend_from_slice(b"ta ");
        cmd.extend_from_slice(tag_bytes);
        crate::message::copy_bytes_to_buf(io, host::IOSIZE, &cmd);
        do_cmdline_cmd(io);
        host::startup_time_msg(c"jumping to tag".as_ptr());
        if *globals_retired::swap_exists_did_quit
            .get()
            .cast_const()
            .cast::<bool>()
        {
            ui_call_error_exit(1);
            super::getout(1);
        }
    }
}

pub(super) unsafe fn read_stdin() {
    unsafe {
        *globals_retired::swap_exists_action.get().cast::<c_int>() = 1;
        *globals_retired::no_wait_return.get().cast::<c_int>() = 1;
        let didany = *globals_retired::msg_didany
            .get()
            .cast_const()
            .cast::<bool>();
        let curbuf = *globals_retired::curbuf.get().cast_const().cast::<*mut u8>();
        if !(*curbuf.add(host::BUF_B_FFNAME).cast::<*mut c_char>()).is_null() {
            let stdin = buflist_new(ptr::null_mut(), ptr::null_mut(), 0, 2);
            if stdin.is_null() {
                crate::message::semsg_bytes(b"Failed to create buffer for stdin");
                return;
            }
            let initial_handle = *curbuf.add(host::BUF_HANDLE).cast::<c_int>();
            set_curbuf(stdin, 0, false);
            readfile(
                ptr::null_mut(),
                ptr::null_mut(),
                0,
                0,
                host::MAXLNUM,
                ptr::null_mut(),
                5,
                true,
            );
            let stdin_handle = *stdin.cast::<u8>().add(host::BUF_HANDLE).cast::<c_int>();
            let curbuf = *globals_retired::curbuf.get().cast_const().cast::<*mut u8>();
            let empty = buf_is_empty(curbuf.cast());
            let mut command = [0u8; 100];
            let text = format!("silent! buffer {initial_handle}");
            crate::message::copy_bytes_to_buf(command.as_mut_ptr(), command.len(), text.as_bytes());
            do_cmdline_cmd(command.as_ptr());
            if empty {
                let text = format!("silent! bwipeout! {stdin_handle}");
                crate::message::copy_bytes_to_buf(
                    command.as_mut_ptr(),
                    command.len(),
                    text.as_bytes(),
                );
                do_cmdline_cmd(command.as_ptr());
            }
        } else {
            set_buflisted(1);
            open_buffer(true, ptr::null_mut(), 0);
            let curbuf = *globals_retired::curbuf.get().cast_const().cast::<*mut u8>();
            if buf_is_empty(curbuf.cast())
                && !(*curbuf.add(host::BUF_B_NEXT).cast::<*mut u8>()).is_null()
            {
                do_cmdline_cmd(c"silent! bnext".as_ptr().cast());
                do_cmdline_cmd(c"silent! bwipeout 1".as_ptr().cast());
            }
        }
        *globals_retired::no_wait_return.get().cast::<c_int>() = 0;
        *globals_retired::msg_didany.get().cast::<bool>() = didany;
        host::startup_time_msg(c"reading stdin".as_ptr());
        check_swap_exists_action();
    }
}
