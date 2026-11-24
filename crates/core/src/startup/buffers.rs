//! Open command-line buffers, tags, stdin and error lists.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::main_retired as host;
use crate::{
    command::services::do_cmdline_cmd,
    fileio::read::readfile,
    storage::buffer::buf_is_empty,
    value::window::frame::direct::{
        buflist_new, handle_swap_exists, open_buffer, set_buflisted, set_curbuf,
    },
};
use core::ffi::{c_char, c_int, c_void};
use core::ptr;

unsafe extern "C" {
    static mut curbuf: *mut u8;
    static mut swap_exists_action: c_int;
    static mut swap_exists_did_quit: bool;
    static mut no_wait_return: c_int;
    static mut msg_didany: bool;
    static mut p_ef: *mut c_char;
    static mut p_efm: *mut c_char;
    static mut p_menc: *mut c_char;
    fn ui_call_error_exit(status: i64);
    fn qf_init(
        win: *mut c_void,
        file: *const c_char,
        format: *mut c_char,
        newlist: c_int,
        title: *const c_char,
        encoding: *mut c_char,
    ) -> c_int;
}

unsafe fn check_swap_exists_action() {
    unsafe {
        if swap_exists_action == 2 {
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
        let io = (&raw mut host::IObuff).cast::<u8>();
        let ef = if p_ef.is_null() {
            b"[NULL]" as &[u8]
        } else {
            core::ffi::CStr::from_ptr(p_ef).to_bytes()
        };
        let mut msg = Vec::with_capacity(6 + ef.len());
        msg.extend_from_slice(b"cfile ");
        msg.extend_from_slice(ef);
        crate::message::copy_bytes_to_buf(io, host::IOSIZE, &msg);
        if qf_init(ptr::null_mut(), p_ef, p_efm, 1, io.cast(), p_menc) < 0 {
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
        let io = (&raw mut host::IObuff).cast::<u8>();
        swap_exists_did_quit = false;
        let tag_bytes = core::ffi::CStr::from_ptr(tag).to_bytes();
        let mut cmd = Vec::with_capacity(3 + tag_bytes.len());
        cmd.extend_from_slice(b"ta ");
        cmd.extend_from_slice(tag_bytes);
        crate::message::copy_bytes_to_buf(io, host::IOSIZE, &cmd);
        do_cmdline_cmd(io);
        host::startup_time_msg(c"jumping to tag".as_ptr());
        if swap_exists_did_quit {
            ui_call_error_exit(1);
            super::getout(1);
        }
    }
}

pub(super) unsafe fn read_stdin() {
    unsafe {
        swap_exists_action = 1;
        no_wait_return = 1;
        let didany = msg_didany;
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
            if buf_is_empty(curbuf.cast())
                && !(*curbuf.add(host::BUF_B_NEXT).cast::<*mut u8>()).is_null()
            {
                do_cmdline_cmd(c"silent! bnext".as_ptr().cast());
                do_cmdline_cmd(c"silent! bwipeout 1".as_ptr().cast());
            }
        }
        no_wait_return = 0;
        msg_didany = didany;
        host::startup_time_msg(c"reading stdin".as_ptr());
        check_swap_exists_action();
    }
}
