//! `vim.rvim.review`: the operations of the crate `reovim-review` for the Lua modules in `runtime/lua/vim/rvim`.
//! `call` does the work at once, `start` in a thread of its own. The result is a table, or the text of an error.
#![forbid(unsafe_code)]

use super::{
    luv::async_waker,
    stack::{LuaStack, entries},
};
use reovim_review::{Context, Value, call};
use std::{
    collections::HashMap,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicI32, Ordering},
    },
};

const BOOLEAN: i32 = 1;
const NUMBER: i32 = 3;
const STRING: i32 = 4;
const TABLE: i32 = 5;
/// Arguments are not nested deeper than this. A table that contains itself is.
const DEEPEST: u32 = 8;

type Answer = Result<Value, String>;

/// What `start` has done and `take` has not fetched yet.
static ANSWERS: Mutex<Option<HashMap<i32, Answer>>> = Mutex::new(None);
static NEXT_ID: AtomicI32 = AtomicI32::new(1);

pub(super) fn register_on_vim(lua: LuaStack) {
    lua.register_rvim_safe_subtable(
        c"review",
        &entries![(c"call", call_now), (c"start", start), (c"take", take)],
    );
}

fn answers() -> MutexGuard<'static, Option<HashMap<i32, Answer>>> {
    ANSWERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The value at the index `at`, which counts from the bottom of the stack.
fn read(lua: LuaStack, at: i32, depth: u32) -> Answer {
    if depth > DEEPEST || !lua.check_stack(4) {
        return Err("the arguments are nested too deep".to_owned());
    }
    Ok(match lua.type_at(at) {
        0 => Value::Nil,
        BOOLEAN => Value::Bool(lua.to_bool(at)),
        NUMBER => Value::Int(lua.to_number(at) as i64),
        STRING => Value::Bytes(lua.bytes_at(at).to_vec()),
        TABLE if lua.obj_len(at) > 0 => {
            let mut items = Vec::new();
            for index in 1..=lua.obj_len(at) {
                lua.raw_geti(at, index as i32);
                items.push(read(lua, lua.get_top(), depth + 1)?);
                lua.pop(1);
            }
            Value::List(items)
        }
        TABLE => {
            let mut entries = Vec::new();
            lua.push_nil();
            while lua.next(at) {
                let value = lua.get_top();
                if lua.type_at(value - 1) != STRING {
                    return Err("a key of the arguments is not a string".to_owned());
                }
                let key = String::from_utf8_lossy(lua.bytes_at(value - 1)).into_owned();
                entries.push((key, read(lua, value, depth + 1)?));
                lua.pop(1);
            }
            Value::Map(entries)
        }
        _ => return Err("an argument is no plain value".to_owned()),
    })
}

/// The operation and its arguments.
fn request(lua: LuaStack) -> Result<(String, Value), String> {
    let op = String::from_utf8_lossy(lua.bytes_at(1)).into_owned();
    let args = read(lua, 2, 0);
    lua.set_top(3);
    Ok((op, args?))
}

fn push(lua: LuaStack, value: &Value) -> i32 {
    if !lua.check_stack(4) {
        lua.raise_error("no room for the result");
    }
    match value {
        Value::Nil => lua.push_nil(),
        Value::Bool(value) => lua.push_bool(*value),
        Value::Int(value) => lua.push_int(*value),
        Value::Bytes(bytes) => lua.push_bytes(bytes),
        Value::List(items) => {
            lua.create_table(items.len() as i32, 0);
            for (at, item) in items.iter().enumerate() {
                push(lua, item);
                lua.raw_seti(-2, at as i32 + 1);
            }
        }
        Value::Map(entries) => {
            lua.create_table(0, entries.len() as i32);
            for (key, value) in entries {
                lua.push_bytes(key.as_bytes());
                push(lua, value);
                lua.raw_set(-3);
            }
        }
    }
    1
}

fn give(lua: LuaStack, answer: Answer) -> i32 {
    let value = answer.unwrap_or_else(|error| Value::Bytes(error.into_bytes()));
    // An error of Lua would skip the end of `value`.
    let status = lua.protected_with(&value, push);
    drop(value);
    if status != 0 {
        return lua.rethrow_error();
    }
    1
}

/// `call(op, args)`
fn call_now(lua: LuaStack) -> i32 {
    let answer = request(lua).and_then(|(op, args)| call(&Context::current(), &op, &args));
    give(lua, answer)
}

/// `start(op, args, async)` returns the number that `take` wants after `async` was called.
fn start(lua: LuaStack) -> i32 {
    let waker = async_waker(lua, 3);
    let (op, args) = match request(lua) {
        Ok(request) => request,
        Err(error) => return give(lua, Err(error)),
    };
    let context = Context::current();
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let work = move || {
        let answer = catch_unwind(AssertUnwindSafe(|| call(&context, &op, &args)));
        let answer = answer.unwrap_or_else(|_| Err(format!("{op}: internal error")));
        answers().get_or_insert_default().insert(id, answer);
        waker.wake();
    };
    let thread = std::thread::Builder::new().name("rvim-review".to_owned());
    match thread.spawn(work) {
        Ok(_) => lua.push_int(id.into()),
        Err(error) => return give(lua, Err(format!("no thread for the work: {error}"))),
    }
    1
}

/// `take(id)`
fn take(lua: LuaStack) -> i32 {
    let id = lua.to_number(1) as i32;
    let answer = answers().as_mut().and_then(|answers| answers.remove(&id));
    give(
        lua,
        answer.unwrap_or_else(|| Err("there is no such work".to_owned())),
    )
}
