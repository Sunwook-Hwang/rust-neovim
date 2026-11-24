//! Job creation and terminal lifecycle preserve callback and autocommand ordering.
use super::*;
use crate::decoration::ApiError;
#[repr(C)]
pub struct Host {
    evaluator: *const EvaluatorHost,
    system: *const system::SystemHost,
    environment: *const job_environment::Host,
    buffer: *const *mut u8,
    window: *const *mut u8,
    offsets: [usize; 13],
    microsoft: bool,
    dict_string: unsafe extern "C" fn(*const Dict, *const u8, bool) -> *mut u8,
    free_argv: unsafe extern "C" fn(*mut *mut u8),
    directory: unsafe extern "C" fn(*const u8) -> bool,
    locked: unsafe extern "C" fn() -> bool,
    locked_message: unsafe extern "C" fn(),
    terminal_running: unsafe extern "C" fn(*const u8) -> bool,
    close_terminal: unsafe extern "C" fn(*mut u8),
    column_offset: unsafe extern "C" fn(*mut u8) -> i32,
    start: unsafe extern "C" fn(
        *mut *mut u8,
        *const u8,
        CallbackReader,
        CallbackReader,
        Callback,
        bool,
        bool,
        bool,
        bool,
        i32,
        *const u8,
        u16,
        u16,
        *mut Dict,
        *mut i64,
    ) -> *mut u8,
    event: unsafe extern "C" fn(*mut u8, *const u8),
    open_memory: unsafe extern "C" fn(*mut u8) -> i32,
    stop: unsafe extern "C" fn(*mut u8),
    increment: unsafe extern "C" fn(*mut u8),
    decrement: unsafe extern "C" fn(*mut u8),
    allocate_terminal: unsafe extern "C" fn(*mut u8, *mut u8),
    autocmd: unsafe extern "C" fn(i32, *mut u8),
    events: [i32; 2],
    terminal_buffer: unsafe extern "C" fn(*const u8) -> i32,
    full_name: unsafe extern "C" fn(*const u8, *mut u8, usize, bool) -> i32,
    home: unsafe extern "C" fn(*const u8, *mut u8, usize) -> usize,
    name_buffer: *mut u8,
    name_size: usize,
    io: *mut u8,
    io_size: usize,
    set_name: unsafe extern "C" fn(*mut u8, *mut u8, *mut u8, bool) -> i32,
    set_variable: unsafe extern "C" fn(*mut Dict, *const u8, i64, *mut ApiError),
    clear_error: unsafe extern "C" fn(*mut ApiError),
    open_terminal: unsafe extern "C" fn(*mut *mut u8, *mut u8),
    diagnostic: unsafe extern "C" fn(i32, *const u8, i32),
    assertion: unsafe extern "C" fn(bool),
}
unsafe extern "C" {
    fn snprintf(buffer: *mut u8, size: usize, format: *const u8, ...) -> i32;
}
unsafe fn values(h: &Host) -> *const ValueHost {
    unsafe { (*(*h.evaluator).expression).value }
}
unsafe fn option(h: &Host, dict: *const Dict, key: *const u8) -> i64 {
    unsafe { crate::value::reovim_tv_dict_get_number_def(values(h), dict, key, 0) }
}
unsafe fn live_terminal(h: &Host, channel: *mut u8) -> bool {
    unsafe {
        let term = *channel.add(h.offsets[11]).cast::<*mut u8>();
        !term.is_null() && (h.terminal_buffer)(term) != 0
    }
}
/// # Safety
/// Native channel services take argv/environment/callback ownership and can reenter buffer state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_job_start(host: *const Host, args: *mut Value, result: *mut Value) {
    unsafe {
        let h = &*host;
        let v = values(h);
        (*result).kind = NUMBER;
        (*result).data.number = 0;
        if (*h.evaluator).secure() {
            return;
        }
        let mut command = ptr::null();
        let mut executable = true;
        let argv = system::reovim_system_argv(h.system, args, &mut command, &mut executable);
        if argv.is_null() {
            (*result).data.number = if executable { 0 } else { -1 };
            return;
        }
        if (*args.add(1)).kind != DICT && (*args.add(1)).kind != UNKNOWN {
            (h.diagnostic)(0, c"expected dictionary".as_ptr().cast(), 0);
            (h.free_argv)(argv);
            return;
        }
        let mut options = ptr::null_mut();
        let mut detach = false;
        let mut rpc = false;
        let mut pty = false;
        let mut term = false;
        let mut clear = false;
        let mut overlapped = false;
        let mut stdin = 0;
        let mut stdout = core::mem::MaybeUninit::<CallbackReader>::zeroed().assume_init();
        let mut stderr = core::mem::MaybeUninit::<CallbackReader>::zeroed().assume_init();
        let mut exit = Callback {
            data: CallbackPayload {
                pointer: ptr::null_mut(),
            },
            kind: 0,
        };
        let mut cwd: *const u8 = ptr::null();
        let mut environment = ptr::null_mut();
        if (*args.add(1)).kind == DICT {
            options = (*args.add(1)).data.dict;
            detach = option(h, options, c"detach".as_ptr().cast()) != 0;
            rpc = option(h, options, c"rpc".as_ptr().cast()) != 0;
            term = option(h, options, c"term".as_ptr().cast()) != 0;
            pty = term || option(h, options, c"pty".as_ptr().cast()) != 0;
            clear = option(h, options, c"clear_env".as_ptr().cast()) != 0;
            overlapped = option(h, options, c"overlapped".as_ptr().cast()) != 0;
            let input = (h.dict_string)(options, c"stdin".as_ptr().cast(), false);
            if !input.is_null() {
                let text = std::ffi::CStr::from_ptr(input.cast()).to_bytes();
                if text == b"null" {
                    stdin = 1;
                } else if text != b"pipe" {
                    (h.diagnostic)(1, input, 0);
                }
            }
            let terminal =
                crate::value::reovim_tv_dict_find(v, options, c"term".as_ptr().cast(), 4);
            let invalid = if !terminal.is_null() && (*terminal).value.kind != BOOL {
                Some(c"'term' must be Boolean")
            } else if pty && rpc {
                Some(c"job cannot have both 'pty' and 'rpc' options set")
            } else if h.microsoft && pty && overlapped {
                Some(c"job cannot have both 'pty' and 'overlapped' options set")
            } else {
                None
            };
            if let Some(message) = invalid {
                (h.diagnostic)(0, message.as_ptr().cast(), 0);
                (h.free_argv)(argv);
                return;
            }
            let directory = (h.dict_string)(options, c"cwd".as_ptr().cast(), false);
            if !directory.is_null() && *directory != 0 {
                cwd = directory;
                if !(h.directory)(cwd) {
                    (h.diagnostic)(0, c"expected valid directory".as_ptr().cast(), 0);
                    (h.free_argv)(argv);
                    return;
                }
            }
            environment = crate::value::reovim_tv_dict_find(v, options, c"env".as_ptr().cast(), 3);
            if !environment.is_null() && (*environment).value.kind != DICT {
                (h.diagnostic)(0, c"env".as_ptr().cast(), 0);
                (h.free_argv)(argv);
                return;
            }
            if !system::reovim_system_job_callbacks(
                h.system,
                options,
                &mut stdout,
                &mut stderr,
                &mut exit,
            ) {
                (h.free_argv)(argv);
                return;
            }
        }
        let mut width = option(h, options, c"width".as_ptr().cast()) as u16;
        let mut height = option(h, options, c"height".as_ptr().cast()) as u16;
        let mut term_name: *const u8 = ptr::null();
        if term {
            if (h.locked)() {
                (h.locked_message)();
                (h.free_argv)(argv);
                return;
            }
            if *(*h.buffer).add(h.offsets[0]).cast::<i32>() != 0 {
                (h.diagnostic)(2, ptr::null(), 0);
                (h.free_argv)(argv);
                return;
            }
            let current_terminal = *(*h.buffer).add(h.offsets[1]).cast::<*mut u8>();
            if !current_terminal.is_null() {
                if (h.terminal_running)(current_terminal) {
                    (h.diagnostic)(3, ptr::null(), *(*h.buffer).add(h.offsets[2]).cast::<i32>());
                    (h.free_argv)(argv);
                    return;
                }
                (h.close_terminal)(*h.buffer);
            }
            (h.assertion)(!rpc);
            term_name = c"xterm-256color".as_ptr().cast();
            if cwd.is_null() {
                cwd = c".".as_ptr().cast();
            }
            overlapped = false;
            detach = false;
            stdin = 0;
            if width == 0 {
                width = (*(*h.window).add(h.offsets[7]).cast::<i32>())
                    .wrapping_sub((h.column_offset)(*h.window))
                    .max(0) as u16;
            }
            if height == 0 {
                height = *(*h.window).add(h.offsets[8]).cast::<i32>() as u16;
            }
        }
        if pty {
            if term_name.is_null() {
                term_name = (h.dict_string)(options, c"TERM".as_ptr().cast(), false);
            }
            if term_name.is_null() {
                term_name = c"ansi".as_ptr().cast();
            }
        }
        let env = job_environment::reovim_job_environment(
            h.environment,
            environment,
            clear,
            pty,
            true,
            term_name,
        );
        let channel = (h.start)(
            argv,
            ptr::null(),
            stdout,
            stderr,
            exit,
            pty,
            rpc,
            overlapped,
            detach,
            stdin,
            cwd,
            width,
            height,
            env,
            ptr::addr_of_mut!((*result).data.number),
        );
        if channel.is_null() {
            return;
        }
        if !term {
            (h.event)(channel, ptr::null());
            return;
        }
        if (*result).data.number <= 0 {
            return;
        }
        let pid = *channel.add(h.offsets[9]).cast::<i32>();
        let buffer = *h.buffer;
        *buffer.add(h.offsets[3]).cast::<i32>() = 0;
        if (*buffer.add(h.offsets[4]).cast::<*mut u8>()).is_null() && (h.open_memory)(buffer) == 0 {
            (h.stop)(channel.add(h.offsets[10]));
            (h.decrement)(channel);
            return;
        }
        (h.increment)(channel);
        (h.allocate_terminal)(buffer, channel);
        (h.autocmd)(h.events[0], buffer);
        'terminal: {
            if !live_terminal(h, channel) {
                break 'terminal;
            }
            (h.full_name)(cwd, h.name_buffer, h.name_size, false);
            let len = (h.home)(h.name_buffer, h.io, h.io_size);
            if len > 1 && matches!(*h.io.add(len.wrapping_sub(1)), b'\\' | b'/') {
                *h.io.add(len.wrapping_sub(1)) = 0;
            }
            if len == 1 && *h.io == b'/' {
                *h.io.add(1) = b'.';
                *h.io.add(2) = 0;
            }
            snprintf(
                h.name_buffer,
                h.name_size,
                c"term://%s//%d:%s".as_ptr().cast(),
                h.io,
                pid,
                command,
            );
            (h.set_name)(buffer, h.name_buffer, ptr::null_mut(), true);
            (h.autocmd)(h.events[1], buffer);
            if !live_terminal(h, channel) {
                break 'terminal;
            }
            let mut error = ApiError {
                kind: -1,
                message: ptr::null_mut(),
            };
            *buffer.add(h.offsets[5]).cast::<i32>() =
                (*buffer.add(h.offsets[5]).cast::<i32>()).wrapping_add(1);
            (h.set_variable)(
                *buffer.add(h.offsets[6]).cast::<*mut Dict>(),
                c"terminal_job_id".as_ptr().cast(),
                *channel.add(h.offsets[12]).cast::<u64>() as i64,
                &mut error,
            );
            (h.clear_error)(&mut error);
            (h.set_variable)(
                *buffer.add(h.offsets[6]).cast::<*mut Dict>(),
                c"terminal_job_pid".as_ptr().cast(),
                i64::from(pid),
                &mut error,
            );
            (h.clear_error)(&mut error);
            *buffer.add(h.offsets[5]).cast::<i32>() =
                (*buffer.add(h.offsets[5]).cast::<i32>()).wrapping_sub(1);
            if !live_terminal(h, channel) {
                break 'terminal;
            }
            (h.open_terminal)(channel.add(h.offsets[11]).cast(), buffer);
        }
        (h.event)(channel, ptr::null());
        (h.decrement)(channel);
    }
}

crate::foundations::layout!(
    reovim_final_layout_22,
    Host {
        evaluator,
        system,
        environment,
        buffer,
        window,
        offsets,
        microsoft,
        dict_string,
        free_argv,
        directory,
        locked,
        locked_message,
        terminal_running,
        close_terminal,
        column_offset,
        start,
        event,
        open_memory,
        stop,
        increment,
        decrement,
        allocate_terminal,
        autocmd,
        events,
        terminal_buffer,
        full_name,
        home,
        name_buffer,
        name_size,
        io,
        io_size,
        set_name,
        set_variable,
        clear_error,
        open_terminal,
        diagnostic,
        assertion
    }
);

#[path = "job_start_funcs_retired.rs"]
pub(crate) mod job_start_funcs_retired;
