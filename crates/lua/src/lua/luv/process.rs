//! Lua process arguments, stream inheritance, and child exit notifications.

use super::handle::HandleData;
use super::native::{self, HandleStorage, Native, OnExit, Process, Stream};
use super::{CallbackSlot, LuvStack, SafeMethod, context, handle, signal};
use crate::runtime_rs::uv::luv_process as uv;
use core::{
    ffi::{CStr, c_char},
    ptr,
};

const NIL: i32 = 0;
const NUMBER: i32 = 3;
const STRING: i32 = 4;
const TABLE: i32 = 5;
const USERDATA: i32 = 7;

extern "C-unwind" fn exit_cb(process: Native<'_, Process>, status: i64, signal: i32) {
    let Some(data) = HandleData::of(process) else {
        return;
    };
    let ctx = data.ctx();
    let s = ctx.state;
    s.push_integer(status as isize);
    s.push_integer(signal as isize);
    data.call_callback_with(ctx, CallbackSlot::Event, 2);
}

struct SpawnArgErr {
    arg_idx: i32,
    msg: &'static CStr,
}

struct ParsedSpawnOptions {
    opts: uv::Options<OnExit>,
    _args: Vec<*const c_char>,
    _env: Option<Vec<*const c_char>>,
    _stdio: Vec<uv::Stdio>,
}

fn collect_string_array(
    s: LuvStack,
    source: i32,
    first: Option<*const c_char>,
) -> Result<Vec<*const c_char>, SpawnArgErr> {
    let count = if s.type_at(source) == TABLE {
        s.obj_len(source)
    } else {
        0
    };
    let offset = usize::from(first.is_some());
    let slots = count + offset + 1;
    let mut strings = Vec::with_capacity(slots);
    if let Some(first) = first {
        strings.push(first);
    }
    // Anchor converted strings in a Lua table on the stack until `uv::spawn` finishes.
    s.create_table(count as i32, 0);
    for row in 0..count {
        s.raw_geti(source, (row + 1) as i32);
        if first.is_none() && !s.is_string(-1) {
            return Err(SpawnArgErr {
                arg_idx: 2,
                msg: c"env table entries must be strings",
            });
        }
        // A non-string args entry becomes NULL in luv, terminating argv at that entry.
        let ptr = if s.is_string(-1) {
            s.bytes_at(-1).as_ptr().cast::<c_char>()
        } else {
            ptr::null()
        };
        strings.push(ptr);
        s.raw_seti(-2, (row + 1) as i32);
    }
    strings.push(ptr::null());
    Ok(strings)
}

fn sparse_len(s: LuvStack, table: i32) -> usize {
    let mut max = 0;
    s.push_nil();
    while s.next(table) {
        let index = s.to_number(-2) as i32;
        if s.type_at(-2) != NUMBER || index < 1 {
            s.set_top(-3);
            return s.obj_len(table);
        }
        max = max.max(index);
        s.set_top(-2);
    }
    max as usize
}

fn collect_stdio(s: LuvStack, source: i32) -> Result<Vec<uv::Stdio>, SpawnArgErr> {
    let count = sparse_len(s, source);
    let mut entries = Vec::with_capacity(count);
    s.create_table(0, 0);
    for i in 0..count {
        s.raw_geti(source, (i + 1) as i32);
        let desc = match s.type_at(-1) {
            NIL => uv::Stdio::ignored(),
            NUMBER => uv::Stdio::inherited_fd(s.to_integer(-1) as i32),
            USERDATA => {
                let st = handle::check::<Stream>(s, -1);
                let mut fd = 0;
                let status = native::uv_fileno(st.native().any(), &mut fd);
                uv::Stdio::from_stream_status(i, st.native().as_ptr(), status)
            }
            _ => {
                return Err(SpawnArgErr {
                    arg_idx: 2,
                    msg: c"stdio table entries must be nil, uv_stream_t, or integer",
                });
            }
        };
        entries.push(desc);
        s.raw_seti(-2, (i + 1) as i32);
    }
    Ok(entries)
}

fn parse_options(s: LuvStack, file: *const c_char) -> Result<ParsedSpawnOptions, SpawnArgErr> {
    let mut opts = uv::Options::for_lua(file, exit_cb as OnExit);
    s.get_field(2, c"args");
    if !matches!(s.type_at(-1), NIL | TABLE) {
        return Err(SpawnArgErr {
            arg_idx: 3,
            msg: c"args option must be table",
        });
    }
    let args = collect_string_array(s, s.get_top(), Some(file))?;
    opts.args = args.as_ptr();

    s.get_field(2, c"stdio");
    let mut stdio = match s.type_at(-1) {
        NIL => Vec::new(),
        TABLE => collect_stdio(s, s.get_top())?,
        _ => {
            return Err(SpawnArgErr {
                arg_idx: 2,
                msg: c"stdio option must be table",
            });
        }
    };
    if !stdio.is_empty() {
        opts.stdio_count = stdio.len() as i32;
        opts.stdio = stdio.as_mut_ptr();
    }

    s.get_field(2, c"env");
    let env = match s.type_at(-1) {
        NIL => None,
        TABLE => Some(collect_string_array(s, s.get_top(), None)?),
        _ => {
            return Err(SpawnArgErr {
                arg_idx: 2,
                msg: c"env option must be table",
            });
        }
    };
    if let Some(ref env_vec) = env {
        opts.env = env_vec.as_ptr();
    }

    s.get_field(2, c"cwd");
    match s.type_at(-1) {
        NIL => (),
        STRING => opts.cwd = s.bytes_at(-1).as_ptr().cast(),
        _ => {
            return Err(SpawnArgErr {
                arg_idx: 2,
                msg: c"cwd option must be string",
            });
        }
    }

    for (key, flag, msg) in [
        (c"uid", 1, c"uid option must be number"),
        (c"gid", 2, c"gid option must be number"),
    ] {
        s.get_field(2, key);
        match s.type_at(-1) {
            NIL => (),
            NUMBER => {
                let id = s.to_integer(-1) as _;
                if flag == 1 {
                    opts.uid = id;
                } else {
                    opts.gid = id;
                }
                opts.flags |= flag;
            }
            _ => return Err(SpawnArgErr { arg_idx: 2, msg }),
        }
        s.pop(1);
    }
    for (key, flag) in [
        (c"verbatim", 4),
        (c"detached", 8),
        (c"hide", 16),
        (c"hide_console", 32),
        (c"hide_gui", 64),
    ] {
        s.get_field(2, key);
        if s.to_bool(-1) {
            opts.flags |= flag;
        }
        s.pop(1);
    }
    Ok(ParsedSpawnOptions {
        opts,
        _args: args,
        _env: env,
        _stdio: stdio,
    })
}

fn spawn(s: LuvStack) -> i32 {
    // Validate `file` before allocating any Rust `Vec`s in `parse_options`.
    let file = s.check_cstr_ptr(1).cast::<c_char>();
    s.check_type(2, TABLE);
    if s.get_top() < 3 {
        s.set_top(3);
    }
    let has_cb = s.type_at(3) != NIL;
    let parsed = match parse_options(s, file) {
        Ok(p) => p,
        Err(err) => s.arg_error(err.arg_idx, err.msg),
    };
    if has_cb {
        // Validate callback before `handle::alloc` — drop `parsed` on error?
        // `check_callable` raises on non-callable; validate callable via `is_callable` first?
        // Actually `s.check_callable` can raise, so check after dropping? No, we need `parsed` for `uv::spawn`!
        // Keep `check_callable` BEFORE `parse_options`? No, arg order is file(1), opts(2), cb(3)!
        // We already validated opts(2); if cb(3) is invalid we can drop `parsed` first!
        let callable = if s.get_metafield(3, c"__call") {
            let ok = s.type_at(-1) == super::FUNCTION;
            s.pop(1);
            ok
        } else {
            s.type_at(3) == super::FUNCTION
        };
        if !callable {
            drop(parsed);
            s.check_callable(3);
            unreachable!();
        }
    }
    let loop_ = context(s).get().open_loop(s);
    // SAFETY: `parsed` owns every pointer inside `parsed.opts` (`file`, `args`, `env`, `cwd`, `stdio`)
    // for the duration of `uv_spawn`.
    let (storage, status) = HandleStorage::init_process(|fresh| unsafe {
        native::uv_spawn(loop_, fresh, &parsed.opts)
    });
    let process = handle::register_process(s, storage);
    let pid_or_err = if status < 0 {
        handle::close_native(process.native().any(), handle::close_cb);
        Err(status)
    } else {
        if has_cb {
            handle::set_callback(s, &process, CallbackSlot::Event, 3);
        }
        Ok(native::uv_process_get_pid(process.native()) as isize)
    };
    drop(parsed);
    match pid_or_err {
        Ok(pid) => {
            s.push_integer(pid);
            2
        }
        Err(status) => s.push_error(status),
    }
}

pub(super) fn parse_signal(s: LuvStack, index: i32) -> i32 {
    if s.is_number(index) {
        s.to_number(index) as i32
    } else if s.is_string(index) {
        signal::signal_number_bytes(s.c_bytes_at(index)).unwrap_or(0)
    } else {
        15
    }
}

fn kill_process(s: LuvStack) -> i32 {
    let sig = |s: LuvStack<'_>| parse_signal(s, 2);
    handle::run_arg(s, sig, native::uv_process_kill)
}

fn kill(s: LuvStack) -> i32 {
    let pid = s.check_integer(1) as i32;
    let sig = parse_signal(s, 2);
    s.push_result(uv::kill(pid, sig))
}

fn get_pid(s: LuvStack) -> i32 {
    handle::integer(s, native::uv_process_get_pid, |p| p as isize)
}

fn disable_inheritance(_: LuvStack) -> i32 {
    uv::disable_stdio_inheritance();
    0
}

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"disable_stdio_inheritance", disable_inheritance),
    (c"spawn", spawn),
    (c"process_kill", kill_process),
    (c"process_get_pid", get_pid),
    (c"kill", kill),
];
pub(super) const METHODS: &[SafeMethod] = &[(c"kill", kill_process), (c"get_pid", get_pid)];

#[cfg(all(test, unix))]
mod tests;
