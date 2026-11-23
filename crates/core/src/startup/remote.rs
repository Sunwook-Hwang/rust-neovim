//! Connect the startup RPC client and interpret vim._cs_remote's response.
use super::params::StartupParams;
use crate::api::helpers::borrowed;
use crate::decoration::{ApiArray, ApiData, ApiError, ApiObject, ApiString};
use core::ffi::{CStr, c_char, c_int, c_void};
use core::{ptr, slice};

unsafe extern "C" {
    fn socket_address_tcp_host_end(address: *mut c_char) -> *mut c_char;
    fn os_getenv_noalloc(name: *const u8) -> *const u8;
    fn os_exit(status: i32) -> !;
    fn fprintf(stream: *mut c_void, format: *const u8, ...) -> i32;
    fn xmalloc(size: usize) -> *mut c_void;
    fn xfree(pointer: *mut c_void);
    fn nlua_exec(
        script: ApiString,
        name: *const u8,
        args: ApiArray,
        mode: c_int,
        arena: *mut c_void,
        err: *mut ApiError,
    ) -> ApiObject;
    fn api_free_object(object: ApiObject);
    static mut ui_client_channel_id: u64;
}

type Connect = unsafe extern "C" fn(bool, *mut c_char, bool, c_int, *mut *const c_char) -> u64;

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_server_connect(
    address: *mut c_char,
    errmsg: *mut *const c_char,
    connect: Connect,
) -> u64 {
    unsafe {
        if address.is_null() {
            *errmsg = c"no address specified".as_ptr();
            return 0;
        }
        let tcp = !socket_address_tcp_host_end(address).is_null();
        let mut error = ptr::null();
        let id = connect(tcp, address, true, 500, &mut error);
        if error.is_null() {
            id
        } else {
            *errmsg = error;
            0
        }
    }
}

#[repr(C)]
struct Remote {
    stdout: *mut c_void,
    stderr: *mut c_void,
    redirect_error: Option<unsafe extern "C" fn()>,
    connect: unsafe extern "C" fn(*mut c_char, *mut *const c_char) -> u64,
}

unsafe fn string_object(text: *const c_char) -> ApiObject {
    ApiObject {
        kind: 4,
        data: ApiData {
            string: unsafe { borrowed(text.cast()) },
        },
    }
}

unsafe fn remote_lua(
    id: u64,
    address: *const c_char,
    error: *const c_char,
    args: &[*mut c_char],
    err: *mut ApiError,
) -> ApiObject {
    unsafe {
        let items = xmalloc(args.len() * size_of::<ApiObject>()).cast::<ApiObject>();
        for (i, arg) in args.iter().enumerate() {
            items.add(i).write(string_object(*arg));
        }
        let list = ApiArray {
            size: args.len(),
            capacity: args.len(),
            items,
        };
        let mut arguments = [
            ApiObject {
                kind: 2,
                data: ApiData {
                    integer: i64::from(id as i32),
                },
            },
            string_object(address),
            string_object(error),
            ApiObject {
                kind: 5,
                data: ApiData { array: list },
            },
        ];
        let call = ApiArray {
            size: arguments.len(),
            capacity: arguments.len(),
            items: arguments.as_mut_ptr(),
        };
        let script = borrowed(c"return vim._cs_remote(...)".as_ptr().cast());
        let result = nlua_exec(script, ptr::null(), call, 0, ptr::null_mut(), err);
        xfree(items.cast());
        result
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_remote_request(
    params: *mut StartupParams,
    index: i32,
    address: *mut c_char,
    argc: i32,
    argv: *mut *mut c_char,
    ui_only: bool,
    host: *const Remote,
) {
    unsafe {
        let h = &*host;
        let args = slice::from_raw_parts(argv.add(index as usize), (argc - index) as usize);
        let ui = CStr::from_ptr(args[0]) == c"--remote-ui";
        if ui_only && !ui {
            return;
        }
        let mut error = ptr::null();
        let id = (h.connect)(address, &mut error);
        if ui {
            if id == 0 {
                if let Some(redirect) = h.redirect_error {
                    redirect();
                }
                fprintf(
                    h.stderr,
                    c"Remote ui failed to start: %s\n".as_ptr().cast(),
                    error,
                );
                os_exit(1);
            }
            let parent = os_getenv_noalloc(c"NVIM".as_ptr().cast());
            if !parent.is_null() && CStr::from_ptr(address) == CStr::from_ptr(parent.cast()) {
                fprintf(h.stderr,c"Cannot attach UI of :terminal child to its parent. (Unset $NVIM to skip this check)\n".as_ptr().cast());
                os_exit(1);
            }
            ui_client_channel_id = id;
            return;
        }
        let mut err = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        let result = remote_lua(id, address, error, args, &mut err);
        if err.kind != -1 {
            fprintf(h.stderr, c"%s\n".as_ptr().cast(), err.message);
            os_exit(2);
        }
        if result.kind != 6 {
            fprintf(
                h.stderr,
                c"vim._cs_remote returned unexpected value\n"
                    .as_ptr()
                    .cast(),
            );
            os_exit(2);
        }
        let dict = result.data.dict;
        let mut tabbed = None;
        let mut should_exit = None;
        for i in 0..dict.size {
            let pair = &*dict.items.add(i);
            if pair.key.data.is_null() {
                continue;
            }
            let key = CStr::from_ptr(pair.key.data.cast());
            let expected = match key.to_bytes() {
                b"errmsg" | b"result" => 4,
                b"tabbed" | b"should_exit" => 1,
                _ => continue,
            };
            if pair.value.kind != expected {
                fprintf(
                    h.stderr,
                    c"vim._cs_remote returned an unexpected type for '%s'\n"
                        .as_ptr()
                        .cast(),
                    key.as_ptr(),
                );
                os_exit(2);
            }
            match key.to_bytes() {
                b"errmsg" => {
                    fprintf(
                        h.stderr,
                        c"%s\n".as_ptr().cast(),
                        pair.value.data.string.data,
                    );
                    os_exit(2);
                }
                b"result" => {
                    fprintf(h.stdout, c"%s".as_ptr().cast(), pair.value.data.string.data);
                }
                b"tabbed" => tabbed = Some(pair.value.data.boolean),
                _ => should_exit = Some(pair.value.data.boolean),
            }
        }
        let (Some(should_exit), Some(tabbed)) = (should_exit, tabbed) else {
            fprintf(
                h.stderr,
                c"vim._cs_remote didn't return a value for should_exit or tabbed, bailing\n"
                    .as_ptr()
                    .cast(),
            );
            os_exit(2);
        };
        api_free_object(result);
        if should_exit {
            os_exit(0);
        }
        if tabbed {
            (*params).window_count = argc - index - 1;
            (*params).window_layout = 3;
        }
    }
}
