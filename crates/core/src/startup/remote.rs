//! Connect the startup RPC client and interpret vim._cs_remote's response.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{globals_retired, main_retired as host, params::StartupParams};
use crate::{
    environment::access::os_getenv_noalloc,
    event::socket::is_tcp_address,
    script::api_object::{ApiArray, ApiData, ApiError, ApiObject, borrowed},
    upcalls::nlua_exec,
    upcalls_l6_api::reovim_upcall_l6a_api_free_object as api_free_object,
};
use core::ffi::{CStr, c_char};
use core::{ptr, slice};
use std::io::{self, Write};

const OBJ_BOOLEAN: i32 = 1;
const OBJ_INTEGER: i32 = 2;
const OBJ_STRING: i32 = 4;
const OBJ_ARRAY: i32 = 5;
const OBJ_DICT: i32 = 6;
const ERR_NONE: i32 = -1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RemoteReplyKey {
    ErrMsg,
    Result,
    Tabbed,
    ShouldExit,
}

impl RemoteReplyKey {
    pub(super) fn from_bytes(key: &[u8]) -> Option<Self> {
        match key {
            b"errmsg" => Some(Self::ErrMsg),
            b"result" => Some(Self::Result),
            b"tabbed" => Some(Self::Tabbed),
            b"should_exit" => Some(Self::ShouldExit),
            _ => None,
        }
    }

    pub(super) const fn expected_obj_kind(self) -> i32 {
        match self {
            Self::ErrMsg | Self::Result => OBJ_STRING,
            Self::Tabbed | Self::ShouldExit => OBJ_BOOLEAN,
        }
    }
}

fn server_connect(address: Option<&CStr>) -> Result<u64, *const c_char> {
    let Some(address) = address else {
        return Err(c"no address specified".as_ptr());
    };
    let tcp = is_tcp_address(address.to_bytes());
    host::startup_connect(tcp, address, true, 500)
}

fn string_object(text: Option<&CStr>) -> ApiObject {
    let (data, size) = match text {
        Some(cstr) => (cstr.as_ptr().cast_mut().cast(), cstr.to_bytes().len()),
        None => (ptr::null_mut(), 0),
    };
    ApiObject {
        kind: OBJ_STRING,
        data: ApiData {
            string: reovim_base::api_string::ApiString { data, size },
        },
    }
}

fn remote_lua(
    id: u64,
    address: Option<&CStr>,
    error: Option<&CStr>,
    args: &[Option<&CStr>],
    err: &mut ApiError,
) -> ApiObject {
    let mut items: Vec<ApiObject> = args.iter().map(|&arg| string_object(arg)).collect();
    let list = ApiArray {
        size: items.len(),
        capacity: items.capacity(),
        items: items.as_mut_ptr(),
    };
    let mut arguments = [
        ApiObject {
            kind: OBJ_INTEGER,
            data: ApiData {
                integer: i64::from(id as i32),
            },
        },
        string_object(address),
        string_object(error),
        ApiObject {
            kind: OBJ_ARRAY,
            data: ApiData { array: list },
        },
    ];
    let call = ApiArray {
        size: arguments.len(),
        capacity: arguments.len(),
        items: arguments.as_mut_ptr(),
    };
    // SAFETY: All borrowed CStr payloads and `items`/`arguments` stay alive until `nlua_exec` returns.
    unsafe {
        let script = borrowed(c"return vim._cs_remote(...)".as_ptr().cast());
        nlua_exec(script, ptr::null(), call, 0, ptr::null_mut(), err)
    }
}

pub(super) unsafe fn remote_request(
    params: &mut StartupParams,
    index: i32,
    address: *mut c_char,
    argc: i32,
    argv: *mut *mut c_char,
    ui_only: bool,
) {
    // SAFETY: `argv[index..argc]` are valid NUL-terminated OS arguments and `address` is NULL or a C string.
    unsafe {
        let mut stdout = io::stdout();
        let mut stderr = io::stderr();
        let raw_args = slice::from_raw_parts(argv.add(index as usize), (argc - index) as usize);
        let ui = CStr::from_ptr(raw_args[0]) == c"--remote-ui";
        if ui_only && !ui {
            return;
        }
        let addr_cstr = (!address.is_null()).then(|| CStr::from_ptr(address));
        let (id, error) = match server_connect(addr_cstr) {
            Ok(id) => (id, ptr::null()),
            Err(err) => (0, err),
        };
        if ui {
            if id == 0 {
                let err_bytes = if error.is_null() {
                    b"".as_slice()
                } else {
                    CStr::from_ptr(error).to_bytes()
                };
                let _ = stderr.write_all(b"Remote ui failed to start: ");
                let _ = stderr.write_all(err_bytes);
                let _ = stderr.write_all(b"\n");
                host::os_exit(1);
            }
            let parent = os_getenv_noalloc(c"NVIM".as_ptr().cast());
            if !parent.is_null() && addr_cstr == Some(CStr::from_ptr(parent.cast())) {
                let _ = stderr.write_all(
                    b"Cannot attach UI of :terminal child to its parent. (Unset $NVIM to skip this check)\n",
                );
                host::os_exit(1);
            }
            *globals_retired::ui_client_channel_id.get().cast::<u64>() = id;
            return;
        }
        let mut err = ApiError {
            kind: ERR_NONE,
            message: ptr::null_mut(),
        };
        let args: Vec<Option<&CStr>> = raw_args
            .iter()
            .map(|&p| (!p.is_null()).then(|| CStr::from_ptr(p)))
            .collect();
        let err_cstr = (!error.is_null()).then(|| CStr::from_ptr(error));
        let result = remote_lua(id, addr_cstr, err_cstr, &args, &mut err);
        if err.kind != ERR_NONE {
            if !err.message.is_null() {
                let _ = stderr.write_all(CStr::from_ptr(err.message.cast()).to_bytes());
            }
            let _ = stderr.write_all(b"\n");
            host::os_exit(2);
        }
        if result.kind != OBJ_DICT {
            let _ = stderr.write_all(b"vim._cs_remote returned unexpected value\n");
            host::os_exit(2);
        }
        let dict = result.data.dict;
        let pairs = if dict.size == 0 || dict.items.is_null() {
            &[]
        } else {
            slice::from_raw_parts(dict.items, dict.size)
        };
        let mut tabbed = None;
        let mut should_exit = None;
        for pair in pairs {
            if pair.key.data.is_null() {
                continue;
            }
            let key = CStr::from_ptr(pair.key.data.cast());
            let Some(field) = RemoteReplyKey::from_bytes(key.to_bytes()) else {
                continue;
            };
            if pair.value.kind != field.expected_obj_kind() {
                let _ = stderr.write_all(b"vim._cs_remote returned an unexpected type for '");
                let _ = stderr.write_all(key.to_bytes());
                let _ = stderr.write_all(b"'\n");
                host::os_exit(2);
            }
            match field {
                RemoteReplyKey::ErrMsg => {
                    let s = pair.value.data.string;
                    if !s.data.is_null() {
                        let _ = stderr.write_all(CStr::from_ptr(s.data.cast()).to_bytes());
                    }
                    let _ = stderr.write_all(b"\n");
                    host::os_exit(2);
                }
                RemoteReplyKey::Result => {
                    let s = pair.value.data.string;
                    if !s.data.is_null() {
                        let _ = stdout.write_all(CStr::from_ptr(s.data.cast()).to_bytes());
                        let _ = stdout.flush();
                    }
                }
                RemoteReplyKey::Tabbed => tabbed = Some(pair.value.data.boolean),
                RemoteReplyKey::ShouldExit => should_exit = Some(pair.value.data.boolean),
            }
        }
        let (Some(should_exit), Some(tabbed)) = (should_exit, tabbed) else {
            let _ = stderr.write_all(
                b"vim._cs_remote didn't return a value for should_exit or tabbed, bailing\n",
            );
            host::os_exit(2);
        };
        api_free_object(result);
        if should_exit {
            host::os_exit(0);
        }
        if tabbed {
            params.window_count = argc - index - 1;
            params.window_layout = 3;
        }
    }
}
