//! Connect the startup RPC client and interpret vim._cs_remote's response.
#![cfg_attr(any(test, not(feature = "nvim-main")), allow(dead_code))]

use super::{main_retired as host, params::StartupParams};
use crate::script::{Call, Keep};
use crate::{
    environment::access::getenv_bytes,
    event::socket::is_tcp_address,
    script::{
        api_object::{ApiArray, ApiData, ApiError, ApiObject},
        api_own::{OwnedError, OwnedObject},
        api_value::{ApiValue, dict_pairs, text_bytes},
    },
};
use core::ffi::CStr;
use core::ptr;
use std::ffi::CString;
use std::io::{self, Write};

const OBJ_INTEGER: i32 = 2;
const OBJ_STRING: i32 = 4;
const OBJ_ARRAY: i32 = 5;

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
}

fn server_connect(address: Option<&CStr>) -> Result<u64, &'static CStr> {
    let Some(address) = address else {
        return Err(c"no address specified");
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
    args: &[CString],
    err: &mut ApiError,
) -> OwnedObject {
    let mut items: Vec<ApiObject> = args.iter().map(|arg| string_object(Some(arg))).collect();
    let list = ApiArray {
        size: items.len(),
        capacity: items.capacity(),
        items: items.as_mut_ptr(),
    };
    let arguments = [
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
    Call::new(&arguments, Keep::First).chunk(b"return vim._cs_remote(...)", err)
}

pub(super) fn remote_request(params: &mut StartupParams, index: usize, ui_only: bool) {
    let mut stdout = io::stdout();
    let mut stderr = io::stderr();
    let ui = params.args[index].as_c_str() == c"--remote-ui";
    if ui_only && !ui {
        return;
    }
    let addr_cstr = params.server_addr.as_deref();
    let (id, error) = match server_connect(addr_cstr) {
        Ok(id) => (id, None),
        Err(err) => (0, Some(err)),
    };
    if ui {
        if id == 0 {
            let _ = stderr.write_all(b"Remote ui failed to start: ");
            let _ = stderr.write_all(error.unwrap_or_default().to_bytes());
            let _ = stderr.write_all(b"\n");
            host::os_exit(1);
        }
        let parent = getenv_bytes(c"NVIM");
        if parent.is_some() && addr_cstr.map(CStr::to_bytes) == parent.as_deref() {
            let _ = stderr.write_all(
                b"Cannot attach UI of :terminal child to its parent. (Unset $NVIM to skip this check)\n",
            );
            host::os_exit(1);
        }
        reovim_base::editor_globals::set_ui_client_channel_id(id);
        return;
    }
    let mut err = OwnedError::default();
    let result = remote_lua(id, addr_cstr, error, &params.args[index..], err.slot());
    if err.has_error() {
        let _ = stderr.write_all(err.message().unwrap_or_default().to_bytes());
        let _ = stderr.write_all(b"\n");
        host::os_exit(2);
    }
    let Some(ApiValue::Dict(reply)) = ApiValue::decode(result.get()) else {
        let _ = stderr.write_all(b"vim._cs_remote returned unexpected value\n");
        host::os_exit(2);
    };
    let mut tabbed = None;
    let mut should_exit = None;
    for pair in dict_pairs(reply) {
        let key = text_bytes(&pair.key);
        let Some(field) = RemoteReplyKey::from_bytes(key) else {
            continue;
        };
        match (field, ApiValue::decode(&pair.value)) {
            (RemoteReplyKey::ErrMsg, Some(ApiValue::String(text))) => {
                let _ = stderr.write_all(text_bytes(text));
                let _ = stderr.write_all(b"\n");
                host::os_exit(2);
            }
            (RemoteReplyKey::Result, Some(ApiValue::String(text))) => {
                let _ = stdout.write_all(text_bytes(text));
                let _ = stdout.flush();
            }
            (RemoteReplyKey::Tabbed, Some(ApiValue::Boolean(value))) => tabbed = Some(value),
            (RemoteReplyKey::ShouldExit, Some(ApiValue::Boolean(value))) => {
                should_exit = Some(value);
            }
            _ => {
                let _ = stderr.write_all(b"vim._cs_remote returned an unexpected type for '");
                let _ = stderr.write_all(key);
                let _ = stderr.write_all(b"'\n");
                host::os_exit(2);
            }
        }
    }
    let (Some(should_exit), Some(tabbed)) = (should_exit, tabbed) else {
        let _ = stderr.write_all(
            b"vim._cs_remote didn't return a value for should_exit or tabbed, bailing\n",
        );
        host::os_exit(2);
    };
    drop(result);
    if should_exit {
        host::os_exit(0);
    }
    if tabbed {
        params.window_count = (params.args.len() - index - 1) as i32;
        params.window_layout = 3;
    }
}
