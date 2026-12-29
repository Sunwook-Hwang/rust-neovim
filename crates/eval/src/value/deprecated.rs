//! Deprecated builtins retain Native process primitives and Rust value ownership.
use super::*;
use crate::allocation::HeapText;
use crate::value::expression::evaluator::channel_builtins::reovim_f_jobstop;
use crate::value::expression::evaluator::job_start::reovim_job_start;
use crate::value::owned::{Arguments, OwnedDict};
mod retired;

/// `rpcstart()`.
pub fn f_rpcstart(args: &mut [Value], ret: &mut Value) {
    if retired::check_secure() {
        return;
    }
    if args[0].kind != STRING || args.get(1).is_some_and(|words| words.kind != LIST) {
        crate::message::emsg_cstr(reovim_base::errors::E_INVARG);
        return;
    }
    let words = args.get(1).and_then(Value::as_list);
    if let Some(index) = words.and_then(|words| words.iter().position(|word| word.kind != STRING)) {
        let text = format!("E5010: List item {index} of the second argument is not a string");
        crate::message::semsg_bytes(text.as_bytes());
        return;
    }
    let program = args[0].as_text().unwrap_or_default();
    if program.is_empty() {
        crate::message::emsg_cstr(reovim_base::errors::E_API_SPAWN_FAILED);
        return;
    }
    let words = words.into_iter().flat_map(List::iter);
    let argv = core::iter::once(program)
        .chain(words.map(|word| word.as_text().unwrap_or_default()))
        .map(HeapText::from)
        .collect();
    ret.set_number(retired::start_rpc_job(argv));
}

/// `rpcstop()`.
pub fn f_rpcstop(args: &mut [Value], ret: &mut Value) {
    if retired::check_secure() {
        return;
    }
    if args[0].kind != NUMBER {
        crate::message::emsg_cstr(reovim_base::errors::E_INVARG);
        return;
    }
    let id = args[0].as_number().unwrap_or(0) as u64;
    if retired::find_job(id, false).is_some() {
        reovim_f_jobstop(&mut args[..1], ret);
        return;
    }
    let closed = retired::close_rpc(id);
    ret.set_number(i64::from(closed.is_ok()));
    if let Err(message) = closed {
        crate::message::emsg_cstr(message);
    }
}

/// `termopen()`: `jobstart()` with `term` in its options.
pub fn f_termopen(args: &mut [Value], ret: &mut Value) {
    if retired::check_secure() {
        return;
    }
    if args.len() == 1 {
        let options = OwnedDict::new();
        let command = core::mem::replace(&mut args[0], Value::unknown());
        let mut call = Arguments::from([command, options.into()]);
        f_termopen(&mut call, ret);
        args[0] = core::mem::take(&mut call[0]);
        return;
    }
    if args[1].kind != DICT {
        crate::message::semsg_fmt(
            reovim_base::errors::E_INVARG2,
            &[crate::message::FormatArg::Str(c"expected dictionary")],
        );
        return;
    }
    if let Some(options) = args[1].as_dict_mut() {
        options.add_bool(b"term", true);
    }
    reovim_job_start(args, ret);
}

/// `last_buffer_nr()`: the highest number of a buffer that exists.
pub fn f_last_buffer_nr(ret: &mut Value) {
    let last = reovim_base::live_state::buffers()
        .map(|buffer| buffer.number())
        .max();
    ret.set_number(i64::from(last.unwrap_or(0)));
}
