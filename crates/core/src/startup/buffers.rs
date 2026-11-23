//! Open command-line buffers, tags, stdin and error lists.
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
    fn os_exit(status: c_int) -> !;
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

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_check_swap_exists_action() {
    unsafe {
        if swap_exists_action == 2 {
            ui_call_error_exit(1);
            super::getout(1);
        }
        handle_swap_exists(ptr::null_mut());
    }
}

type Timing = unsafe extern "C" fn(*const c_char);

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_handle_quickfix(
    edit_type: c_int,
    file: *mut c_char,
    io: *mut u8,
    size: usize,
    set_file: unsafe extern "C" fn(*mut c_char),
    timing: Timing,
) {
    if edit_type != 4 {
        return;
    }
    unsafe {
        if !file.is_null() {
            set_file(file);
        }
        let ef = if p_ef.is_null() {
            b"[NULL]" as &[u8]
        } else {
            core::ffi::CStr::from_ptr(p_ef).to_bytes()
        };
        let mut msg = Vec::with_capacity(6 + ef.len());
        msg.extend_from_slice(b"cfile ");
        msg.extend_from_slice(ef);
        crate::message::copy_bytes_to_buf(io, size, &msg);
        if qf_init(ptr::null_mut(), p_ef, p_efm, 1, io.cast(), p_menc) < 0 {
            crate::message::msg_putchar(i32::from(b'\n'));
            os_exit(3);
        }
        timing(c"reading errorfile".as_ptr());
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_handle_tag(
    tag: *const c_char,
    io: *mut u8,
    size: usize,
    timing: Timing,
) {
    if tag.is_null() {
        return;
    }
    unsafe {
        swap_exists_did_quit = false;
        let tag_bytes = core::ffi::CStr::from_ptr(tag).to_bytes();
        let mut cmd = Vec::with_capacity(3 + tag_bytes.len());
        cmd.extend_from_slice(b"ta ");
        cmd.extend_from_slice(tag_bytes);
        crate::message::copy_bytes_to_buf(io, size, &cmd);
        do_cmdline_cmd(io);
        timing(c"jumping to tag".as_ptr());
        if swap_exists_did_quit {
            ui_call_error_exit(1);
            super::getout(1);
        }
    }
}

#[repr(C)]
struct BufferFields {
    full_name: usize,
    next: usize,
    handle: usize,
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_read_stdin(fields: *const BufferFields, maxline: i32, timing: Timing) {
    unsafe {
        let fields = &*fields;
        swap_exists_action = 1;
        no_wait_return = 1;
        let didany = msg_didany;
        if !(*curbuf.add(fields.full_name).cast::<*mut c_char>()).is_null() {
            let stdin = buflist_new(ptr::null_mut(), ptr::null_mut(), 0, 2);
            if stdin.is_null() {
                crate::message::semsg_bytes(b"Failed to create buffer for stdin");
                return;
            }
            let initial_handle = *curbuf.add(fields.handle).cast::<c_int>();
            set_curbuf(stdin, 0, false);
            readfile(
                ptr::null_mut(),
                ptr::null_mut(),
                0,
                0,
                maxline,
                ptr::null_mut(),
                5,
                true,
            );
            let stdin_handle = *stdin.cast::<u8>().add(fields.handle).cast::<c_int>();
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
                && !(*curbuf.add(fields.next).cast::<*mut u8>()).is_null()
            {
                do_cmdline_cmd(c"silent! bnext".as_ptr().cast());
                do_cmdline_cmd(c"silent! bwipeout 1".as_ptr().cast());
            }
        }
        no_wait_return = 0;
        msg_didany = didany;
        timing(c"reading stdin".as_ptr());
        reovim_check_swap_exists_action();
    }
}
