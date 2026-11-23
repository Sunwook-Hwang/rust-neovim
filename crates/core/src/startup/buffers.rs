//! Open command-line buffers, tags, stdin and error lists.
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
    fn vim_snprintf(dst: *mut u8, size: usize, fmt: *const u8, ...) -> i32;
    fn getout(status: c_int) -> !;
    fn os_exit(status: c_int) -> !;
    fn ui_call_error_exit(status: i64);
    fn handle_swap_exists(old: *mut c_void);
    fn do_cmdline_cmd(cmd: *const c_char) -> c_int;
    fn qf_init(
        win: *mut c_void,
        file: *const c_char,
        format: *mut c_char,
        newlist: c_int,
        title: *const c_char,
        encoding: *mut c_char,
    ) -> c_int;
    fn set_buflisted(on: c_int);
    fn open_buffer(stdin: bool, cmd: *mut c_void, flags: c_int) -> c_int;
    fn buf_is_empty(buf: *mut c_void) -> bool;
    fn buflist_new(full: *mut c_char, short: *mut c_char, line: i32, flags: i32) -> *mut u8;
    fn semsg(fmt: *const c_char, ...) -> bool;
    fn set_curbuf(buf: *mut u8, action: c_int, jumplist: bool);
    fn readfile(
        full: *mut c_char,
        short: *mut c_char,
        from: i32,
        skip: i32,
        lines: i32,
        cmd: *mut c_void,
        flags: c_int,
        silent: bool,
    ) -> c_int;
}

unsafe extern "C-unwind" {
    fn msg_putchar(c: c_int);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_check_swap_exists_action() {
    unsafe {
        if swap_exists_action == 2 {
            ui_call_error_exit(1);
            getout(1);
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
        vim_snprintf(io, size, c"cfile %s".as_ptr().cast(), p_ef);
        if qf_init(ptr::null_mut(), p_ef, p_efm, 1, io.cast(), p_menc) < 0 {
            msg_putchar(i32::from(b'\n'));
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
        vim_snprintf(io, size, c"ta %s".as_ptr().cast(), tag);
        do_cmdline_cmd(io.cast());
        timing(c"jumping to tag".as_ptr());
        if swap_exists_did_quit {
            ui_call_error_exit(1);
            getout(1);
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
                semsg(c"Failed to create buffer for stdin".as_ptr());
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
            let stdin_handle = *stdin.add(fields.handle).cast::<c_int>();
            let empty = buf_is_empty(curbuf.cast());
            let mut command = [0u8; 100];
            vim_snprintf(
                command.as_mut_ptr(),
                command.len(),
                c"silent! buffer %d".as_ptr().cast(),
                initial_handle,
            );
            do_cmdline_cmd(command.as_ptr().cast());
            if empty {
                vim_snprintf(
                    command.as_mut_ptr(),
                    command.len(),
                    c"silent! bwipeout! %d".as_ptr().cast(),
                    stdin_handle,
                );
                do_cmdline_cmd(command.as_ptr().cast());
            }
        } else {
            set_buflisted(1);
            open_buffer(true, ptr::null_mut(), 0);
            if buf_is_empty(curbuf.cast())
                && !(*curbuf.add(fields.next).cast::<*mut u8>()).is_null()
            {
                do_cmdline_cmd(c"silent! bnext".as_ptr());
                do_cmdline_cmd(c"silent! bwipeout 1".as_ptr());
            }
        }
        no_wait_return = 0;
        msg_didany = didany;
        timing(c"reading stdin".as_ptr());
        reovim_check_swap_exists_action();
    }
}
