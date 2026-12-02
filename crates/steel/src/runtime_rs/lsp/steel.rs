//! Steel bindings for the Rust LSP client.

mod clients;
mod config;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ::steel::SteelVal;
use ::steel::rvals::{FromSteelVal, IntoSteelVal, SteelVector};
use ::steel::steel_vm::VmCore;
use ::steel::steel_vm::builtin::{
    Arity, BuiltInFunctionType, BuiltInModule, NativeFunctionDefinition,
};

use crate::runtime_rs::uv::steel::{Result, absent, bytes, integer, invalid, record};
use crate::script::Object;
use crate::steel::{object_to_steel, push_vm_core, steel_to_object};

use super::buf::{self, ListOpts, Params};
use super::client::{Handler, HandlerContext, HandlerOutcome};
use super::convert::{json_to_object, object_to_json};
use super::json::Json;
use super::rpc::ResponseError;
use super::state::{self, Bufnr};
use super::{
    ClientId, OffsetEncoding, api, apply, diagnostics, editor, float, folding_range, position,
    protocol, util,
};

type Method = fn(&mut VmCore<'_>, &[SteelVal]) -> Option<Result<SteelVal>>;

// Out of line: `bind!` expands to one call per function, so an inlined body repeats it 78 times.
#[inline(never)]
fn register_builtin(
    module: &mut BuiltInModule,
    name: &'static str,
    min: usize,
    max: usize,
    f: Method,
) {
    module.register_native_fn_definition(NativeFunctionDefinition {
        name,
        aliases: &[],
        signature: None,
        func: BuiltInFunctionType::Context(f),
        arity: Arity::Range(min, max),
        doc: None,
        is_const: false,
    });
}

macro_rules! bind {
    ($module:expr, $name:literal, $min:literal, $max:literal, |$args:ident| $body:block) => {
        register_builtin($module, $name, $min, $max, |ctx, $args| {
            Some(invoke(ctx, $args, $min, $max, |$args| $body))
        });
    };
}
use bind;

fn invoke(
    ctx: &mut VmCore<'_>,
    args: &[SteelVal],
    min: usize,
    max: usize,
    f: impl FnOnce(&[SteelVal]) -> Result<SteelVal>,
) -> Result<SteelVal> {
    if !(min..=max).contains(&args.len()) {
        return Err(invalid(format!("expected {min} to {max} arguments")));
    }
    let _guard = push_vm_core(ctx);
    f(args)
}

fn with_editor() {
    if !state::is_installed() {
        editor::install();
    }
}

fn value(args: &[SteelVal], i: usize) -> Option<&SteelVal> {
    args.get(i).filter(|value| !absent(value))
}

fn text(value: &SteelVal) -> Result<String> {
    String::from_steelval(value)
}

fn sequence<T: FromSteelVal>(value: &SteelVal) -> Result<Vec<T>> {
    match value {
        SteelVal::MutableVector(items) => {
            items.borrow(|items| items.iter().map(T::from_steelval).collect())
        }
        value => Vec::from_steelval(value),
    }
}

fn buf_nr(value: &SteelVal) -> Result<Bufnr> {
    let nr: i32 = integer(value)?;
    Ok(if nr == 0 {
        state::editor().current_buf()
    } else {
        Bufnr(nr)
    })
}

/// The `bufnr` of an optional filter hash, resolved (0 = current buffer).
fn filter_buf(filter: Option<&SteelVal>) -> Result<Option<Bufnr>> {
    let Some(filter) = filter else {
        return Ok(None);
    };
    crate::runtime_rs::uv::steel::field(filter, "bufnr")?
        .filter(|v| !absent(v))
        .map(buf_nr)
        .transpose()
}

/// The `client_id` of an optional filter hash.
fn filter_client(filter: Option<&SteelVal>) -> Result<Option<ClientId>> {
    let Some(filter) = filter.filter(|f| matches!(f, SteelVal::HashMapV(_))) else {
        return Ok(None);
    };
    crate::runtime_rs::uv::steel::field(filter, "client_id")?
        .filter(|v| !absent(v))
        .map(client_id)
        .transpose()
}

fn client_id(value: &SteelVal) -> Result<ClientId> {
    let id = match value {
        SteelVal::HashMapV(_) => crate::runtime_rs::uv::steel::field(value, "id")?
            .ok_or_else(|| invalid("missing client id"))?,
        value => value,
    };
    Ok(ClientId(integer(id)?))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct JsonNull;
impl ::steel::rvals::Custom for JsonNull {}

fn json_null() -> SteelVal {
    JsonNull.into_steelval().expect("JsonNull")
}

fn is_json_null(value: &SteelVal) -> bool {
    JsonNull::from_steelval(value).is_ok()
}

fn data(value: &SteelVal) -> Result<Json> {
    if is_json_null(value) {
        return Ok(Json::Null);
    }
    object_to_json(&steel_to_object(value)?).map_err(invalid)
}

fn opt_data(value: Option<&SteelVal>) -> Result<Option<Json>> {
    value
        .filter(|value| !matches!(value, SteelVal::Void))
        .map(data)
        .transpose()
}

fn to_val(value: &Json) -> Result<SteelVal> {
    let mut keys = std::collections::HashMap::<&str, ::steel::rvals::SteelString>::new();
    json_to_steel(value, &mut keys)
}

/// Convert wire JSON directly to `SteelVal`, skipping the intermediate `script::Object`
/// tree and interning repeated object keys within the conversion.
fn json_to_steel<'a>(
    value: &'a Json,
    keys: &mut std::collections::HashMap<&'a str, ::steel::rvals::SteelString>,
) -> Result<SteelVal> {
    Ok(match value {
        Json::Null => SteelVal::Void,
        Json::Bool(b) => SteelVal::BoolV(*b),
        Json::Int(n) => SteelVal::IntV(
            isize::try_from(*n).map_err(|_| invalid("integer out of range for Steel"))?,
        ),
        Json::Float(f) => SteelVal::NumV(*f),
        Json::Str(s) => SteelVal::StringV(s.as_str().into()),
        Json::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(json_to_steel(item, keys)?);
            }
            SteelVal::VectorV(SteelVector::from_iter(out))
        }
        Json::Object(pairs) => {
            let mut map = ::steel::HashMap::with_capacity(pairs.len());
            for (k, v) in pairs {
                let key = keys
                    .entry(k.as_str())
                    .or_insert_with(|| ::steel::rvals::SteelString::from(k.as_str()))
                    .clone();
                map.insert(SteelVal::StringV(key), json_to_steel(v, keys)?);
            }
            SteelVal::HashMapV(::steel::rvals::SteelHashMap::from(::steel::gc::Gc::new(
                map,
            )))
        }
    })
}

fn enc(value: &SteelVal) -> Result<OffsetEncoding> {
    OffsetEncoding::from_name(&text(value)?).ok_or_else(|| invalid("invalid position encoding"))
}

fn call_fn(id: i32, mut args: Vec<SteelVal>) -> Result<SteelVal> {
    if let Some(SteelVal::Closure(closure)) = crate::steel::ref_value(id)
        && !closure.is_multi_arity()
    {
        args.resize(closure.arity(), SteelVal::Void);
    }
    crate::steel::call_ref_vec(id, args)
}

fn procedure(value: &SteelVal) -> Result<crate::script::ScriptFn> {
    match steel_to_object(value)? {
        Object::Fn(f) => Ok(f),
        _ => Err(invalid("expected a procedure")),
    }
}

fn handler_args(
    err: Option<&ResponseError>,
    result: Option<&Json>,
    ctx: &HandlerContext,
) -> Result<Vec<SteelVal>> {
    Ok(vec![
        err.map(|err| to_val(&err.to_json()))
            .transpose()?
            .unwrap_or(SteelVal::BoolV(false)),
        result
            .filter(|result| **result != Json::Null)
            .map(to_val)
            .transpose()?
            .unwrap_or(SteelVal::BoolV(false)),
        object_to_steel(&buf::ctx_to_object(ctx))?,
    ])
}

thread_local! {
    /// Maps a Steel-backed `Handler`'s `Rc` data pointer to `(ScriptFn id, ignore_return)`
    /// so `clients::invoke_handler` can forward `SteelVal` arguments directly without a
    /// `SteelVal -> Object -> Json -> SteelVal` round-trip when wrappers like
    /// `lsp-client-wrap-requests!` invoke a Steel callback.
    static STEEL_HANDLERS: RefCell<std::collections::HashMap<usize, (i32, bool)>> =
        RefCell::new(std::collections::HashMap::new());
}

struct SteelHandlerGuard(Rc<Cell<usize>>);

impl Drop for SteelHandlerGuard {
    fn drop(&mut self) {
        let key = self.0.get();
        if key != 0 {
            let _ = STEEL_HANDLERS.try_with(|m| m.borrow_mut().remove(&key));
        }
    }
}

fn register_steel_handler(
    h: &Handler,
    key_slot: &Rc<Cell<usize>>,
    fn_id: i32,
    ignore_return: bool,
) {
    let addr = Rc::as_ptr(h) as *const () as usize;
    key_slot.set(addr);
    STEEL_HANDLERS.with(|m| m.borrow_mut().insert(addr, (fn_id, ignore_return)));
}

pub(super) fn steel_handler_fn(h: &Handler) -> Option<(i32, bool)> {
    let addr = Rc::as_ptr(h) as *const () as usize;
    STEEL_HANDLERS.with(|m| m.borrow().get(&addr).copied())
}

fn handler(f: crate::script::ScriptFn) -> Handler {
    let fn_id = f.id();
    let key_slot = Rc::new(Cell::new(0usize));
    let guard = SteelHandlerGuard(Rc::clone(&key_slot));
    let h: Handler = Rc::new(move |err, result, ctx| {
        let _keep = &guard;
        match handler_args(err, result, ctx).and_then(|args| call_fn(f.id(), args)) {
            Ok(value) if is_json_null(&value) => HandlerOutcome::Result(Json::Null),
            Ok(SteelVal::Void) => HandlerOutcome::Nothing,
            Ok(value) => match data(&value) {
                Ok(result) => HandlerOutcome::Result(result),
                Err(err) => HandlerOutcome::Unencodable(err.to_string()),
            },
            Err(err) => HandlerOutcome::Failed(err.to_string()),
        }
    });
    register_steel_handler(&h, &key_slot, fn_id, false);
    h
}

/// Response callback for client-initiated `client:request` / `buf_request`:
/// matches Lua by ignoring the callback's return value instead of converting it to JSON.
fn response_handler(f: crate::script::ScriptFn) -> Handler {
    let fn_id = f.id();
    let key_slot = Rc::new(Cell::new(0usize));
    let guard = SteelHandlerGuard(Rc::clone(&key_slot));
    let h: Handler = Rc::new(move |err, result, ctx| {
        let _keep = &guard;
        match handler_args(err, result, ctx).and_then(|args| call_fn(f.id(), args)) {
            Ok(_) => HandlerOutcome::Nothing,
            Err(err) => HandlerOutcome::Failed(err.to_string()),
        }
    });
    register_steel_handler(&h, &key_slot, fn_id, true);
    h
}

fn handler_context(value: &SteelVal) -> Result<HandlerContext> {
    let ctx = data(value)?;
    let num = |key| ctx.get(key).and_then(Json::as_i64);
    Ok(HandlerContext {
        method: ctx
            .get("method")
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_owned(),
        client_id: ClientId(num("client_id").unwrap_or_default() as u32),
        request_id: num("request_id"),
        bufnr: num("bufnr").map(|n| Bufnr(n as i32)),
        params: ctx.get("params").cloned(),
        version: num("version"),
    })
}

fn response_error(value: &SteelVal) -> Result<ResponseError> {
    let err = data(value)?;
    Ok(ResponseError {
        code: err
            .get("code")
            .and_then(Json::as_i64)
            .ok_or_else(|| invalid("missing error code"))?,
        message: err
            .get("message")
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_owned(),
        data: err.get("data").cloned(),
    })
}

fn outcome(outcome: HandlerOutcome) -> Result<SteelVal> {
    match outcome {
        HandlerOutcome::Nothing => Ok(SteelVal::Void),
        HandlerOutcome::Result(Json::Null) => Ok(json_null()),
        HandlerOutcome::Result(value) => to_val(&value),
        HandlerOutcome::Error(err) => to_val(&err.to_json()),
        HandlerOutcome::SelectMessageAction { .. } => Err(invalid(
            "window/showMessageRequest actions require the LSP server request context",
        )),
        HandlerOutcome::Failed(err) | HandlerOutcome::Unencodable(err) => Err(invalid(err)),
    }
}

#[derive(Clone)]
struct CancelRequests(std::collections::BTreeMap<ClientId, i64>);
impl ::steel::rvals::Custom for CancelRequests {}

fn cancel_requests(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal>> {
    Some(invoke(ctx, args, 1, 1, |args| {
        let requests = CancelRequests::from_steelval(&args[0])?;
        buf::cancel_all(&requests.0);
        Ok(SteelVal::Void)
    }))
}

/// Registers the native exports and the binder used by client method values.
pub(crate) fn register(engine: &mut ::steel::steel_vm::engine::Engine) -> Result<()> {
    engine.register_module(module());
    Ok(())
}

pub(crate) fn module() -> BuiltInModule {
    let mut module = BuiltInModule::new("rvim/lsp");
    let m = &mut module;
    clients::register(m);
    config::register(m);

    bind!(m, "lsp-buf-attach-client!", 2, 2, |args| {
        with_editor();
        Ok(SteelVal::BoolV(state::buf_attach_client(
            buf_nr(&args[0])?,
            client_id(&args[1])?,
        )))
    });
    bind!(m, "lsp-buf-detach-client!", 2, 2, |args| {
        with_editor();
        state::buf_detach_client(buf_nr(&args[0])?, client_id(&args[1])?);
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-buf-is-attached?", 2, 2, |args| {
        with_editor();
        Ok(SteelVal::BoolV(state::buf_is_attached(
            buf_nr(&args[0])?,
            client_id(&args[1])?,
        )))
    });
    bind!(m, "lsp-buf-version", 1, 1, |args| {
        with_editor();
        state::buf_version(buf_nr(&args[0])?).into_steelval()
    });
    bind!(m, "lsp-buf-call", 2, 2, |args| {
        with_editor();
        let buf = buf_nr(&args[0])?;
        let callback = procedure(&args[1])?;
        api::buf_call(buf.0, || {
            call_fn(callback.id(), vec![]).map_err(|err| err.to_string())
        })
        .map_err(invalid)
    });
    bind!(m, "lsp-buf-request", 2, 4, |args| {
        with_editor();
        let bufnr = buf_nr(&args[0])?;
        let method = text(&args[1])?;
        let cb = value(args, 3)
            .map(procedure)
            .transpose()?
            .map(response_handler);
        let params = if value(args, 2).is_some_and(SteelVal::is_function) {
            let f = procedure(&args[2])?;
            Params::PerClient(Rc::new(move |id, buf| {
                let value = clients::client_value(id)
                    .and_then(|client| {
                        call_fn(f.id(), vec![client, SteelVal::IntV(buf.0 as isize)])
                    })
                    .map_err(|err| err.to_string())?;
                opt_data((!absent(&value)).then_some(&value)).map_err(|err| err.to_string())
            }))
        } else {
            Params::Value(opt_data(value(args, 2))?)
        };
        let ids =
            buf::buf_request(Some(bufnr.0.into()), &method, &params, cb, None).map_err(invalid)?;
        let mut map = ::steel::HashMap::new();
        for (&cid, &rid) in &ids {
            map.insert(SteelVal::IntV(cid.0 as isize), SteelVal::IntV(rid as isize));
        }
        let ids_val = SteelVal::HashMapV(::steel::rvals::SteelHashMap::from(::steel::gc::Gc::new(
            map,
        )));
        let cancel_fn = clients::bound_value(
            CancelRequests(ids).into_steelval()?,
            SteelVal::BuiltIn(cancel_requests),
        )?;
        Ok(SteelVal::ListV(
            vec![ids_val, cancel_fn].into_iter().collect(),
        ))
    });
    bind!(m, "lsp-is-enabled?", 1, 1, |args| {
        with_editor();
        Ok(SteelVal::BoolV(state::is_enabled(&text(&args[0])?)))
    });
    bind!(m, "lsp-client-is-stopped?", 1, 1, |args| {
        with_editor();
        Ok(SteelVal::BoolV(state::is_stopped(client_id(&args[0])?)))
    });
    bind!(m, "lsp-stop-client!", 1, 2, |args| {
        with_editor();
        let force = value(args, 1).map(clients::stop_mode).transpose()?;
        let ids: Vec<ClientId> = match &args[0] {
            SteelVal::ListV(items) => items.iter().map(client_id).collect::<Result<Vec<_>>>()?,
            SteelVal::VectorV(items) => items.iter().map(client_id).collect::<Result<Vec<_>>>()?,
            SteelVal::MutableVector(items) => {
                items.borrow(|items| items.iter().map(client_id).collect::<Result<Vec<_>>>())?
            }
            single => vec![client_id(single)?],
        };
        for id in ids {
            state::stop(id, force);
        }
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-get-log-path", 0, 0, |args| {
        let _ = args;
        with_editor();
        Ok(super::log::get_filename().into())
    });
    bind!(m, "lsp-set-log-level!", 1, 1, |args| {
        with_editor();
        match &args[0] {
            SteelVal::StringV(s) => super::log::set_level_name(s.as_str()).map_err(invalid)?,
            other => super::log::set_level_number(integer(other)?).map_err(invalid)?,
        }
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-log-get-level", 0, 0, |args| {
        let _ = args;
        with_editor();
        (super::log::get_level() as i64).into_steelval()
    });
    bind!(m, "lsp-log-write!", 2, 2, |args| {
        with_editor();
        let level = text(&args[0])?;
        let msg = text(&args[1])?;
        let arg = super::log::Arg::from(msg.as_str());
        match level.to_ascii_lowercase().as_str() {
            "trace" => super::log::trace(&[arg]),
            "debug" => super::log::debug(&[arg]),
            "info" => super::log::info(&[arg]),
            "warn" => super::log::warn(&[arg]),
            "error" => super::log::error(&[arg]),
            _ => return Err(invalid(format!("invalid log level: {level}"))),
        }
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-rpc-framer", 0, 0, |_args| {
        let framer = std::sync::Mutex::new(super::rpc::Framer::default());
        Ok(SteelVal::anonymous_boxed_function(std::sync::Arc::new(
            move |args| {
                let [chunk] = args else {
                    return Err(invalid("LSP RPC framer expects one chunk"));
                };
                let frames = framer
                    .lock()
                    .map_err(|_| invalid("LSP RPC framer lock poisoned"))?
                    .feed(&bytes(chunk)?);
                let frames = frames
                    .into_iter()
                    .map(|frame| {
                        let (valid, message) = match frame {
                            Ok(body) => (true, crate::steel::convert::bytes_to_steel_string(&body)),
                            Err(super::rpc::FrameError::NoContentLength(header)) => {
                                (false, format!("Content-Length not found: {header}").into())
                            }
                            Err(super::rpc::FrameError::BadContentLength(value)) => {
                                (false, format!("Invalid Content-Length: {value}").into())
                            }
                        };
                        vec![SteelVal::BoolV(valid), SteelVal::StringV(message)].into_steelval()
                    })
                    .collect::<Result<Vec<_>>>()?;
                frames.into_steelval()
            },
        )))
    });
    bind!(m, "lsp-rpc-response-error", 1, 3, |args| {
        let code: i64 = integer(&args[0])?;
        let message = value(args, 1).map(text).transpose()?;
        let data = opt_data(value(args, 2))?;
        let mut err = ResponseError::new(code, message);
        err.data = data;
        to_val(&err.to_json())
    });
    bind!(m, "lsp-rpc-format-error", 1, 1, |args| {
        Ok(super::client::format_rpc_error(&response_error(&args[0])?).into())
    });
    bind!(m, "lsp-sync-compute-diff", 6, 7, |args| {
        let prev = sequence::<String>(&args[0])?;
        let curr = sequence::<String>(&args[1])?;
        let firstline: usize = integer(&args[2])?;
        let lastline: usize = integer(&args[3])?;
        let new_lastline: usize = integer(&args[4])?;
        let encoding = enc(&args[5])?;
        let line_ending = value(args, 6)
            .map(text)
            .transpose()?
            .unwrap_or_else(|| "\n".to_owned());
        let Some(diff) = super::sync::compute_diff(
            &prev,
            &curr,
            firstline,
            lastline,
            new_lastline,
            encoding,
            line_ending.as_bytes(),
        ) else {
            return Ok(SteelVal::BoolV(false));
        };
        let obj = Json::Object(vec![
            (
                "range".into(),
                Json::Object(vec![
                    (
                        "start".into(),
                        Json::Object(vec![
                            ("line".into(), Json::Int(i64::from(diff.start.line))),
                            (
                                "character".into(),
                                Json::Int(i64::from(diff.start.character)),
                            ),
                        ]),
                    ),
                    (
                        "end".into(),
                        Json::Object(vec![
                            ("line".into(), Json::Int(i64::from(diff.end.line))),
                            ("character".into(), Json::Int(i64::from(diff.end.character))),
                        ]),
                    ),
                ]),
            ),
            ("rangeLength".into(), Json::Int(diff.range_length)),
            (
                "text".into(),
                Json::Str(String::from_utf8_lossy(&diff.text).into_owned()),
            ),
        ]);
        to_val(&obj)
    });
    bind!(m, "lsp-status", 0, 0, |args| {
        let _ = args;
        with_editor();
        let clients = state::get_clients(&state::ClientFilter::default());
        let mut parts = Vec::new();
        for id in clients {
            if let Some((name, titles)) = state::with_client_ref(id, |c| {
                (
                    c.name.clone(),
                    c.progress_titles
                        .iter()
                        .filter_map(|(_, t)| t.as_str().map(str::to_owned))
                        .collect::<Vec<_>>(),
                )
            }) && !titles.is_empty()
            {
                parts.push(format!("{name}: {}", titles.join(", ")));
            }
        }
        Ok(parts.join(", ").into())
    });
    bind!(m, "lsp-health-check", 0, 0, |args| {
        let _ = args;
        with_editor();
        let active = state::get_clients(&state::ClientFilter::default()).len() as i64;
        let configs = state::get_configs(&state::ConfigFilter::default()).len() as i64;
        record([
            ("log_path", super::log::get_filename().into()),
            (
                "log_level",
                SteelVal::IntV(super::log::get_level() as isize),
            ),
            ("active_clients", SteelVal::IntV(active as isize)),
            ("configs", SteelVal::IntV(configs as isize)),
        ])
    });
    {
        let mut errs = ::steel::HashMap::new();
        for &(name, code) in &[
            ("INVALID_SERVER_MESSAGE", 1isize),
            ("INVALID_SERVER_JSON", 2),
            ("NO_RESULT_CALLBACK_FOUND", 3),
            ("READ_ERROR", 4),
            ("NOTIFICATION_HANDLER_ERROR", 5),
            ("SERVER_REQUEST_HANDLER_ERROR", 6),
            ("SERVER_RESULT_CALLBACK_ERROR", 7),
        ] {
            let s: SteelVal = name.to_owned().into();
            let n = SteelVal::IntV(code);
            errs.insert(s.clone(), n.clone());
            errs.insert(n, s);
        }
        m.register_value(
            "lsp-client-errors",
            SteelVal::HashMapV(::steel::rvals::SteelHashMap::from(::steel::gc::Gc::new(
                errs,
            ))),
        );
    }
    bind!(m, "lsp-buf-request-all", 2, 4, |args| {
        with_editor();
        let bufnr = buf_nr(&args[0])?;
        let method = text(&args[1])?;
        let callback = value(args, 3).map(procedure).transpose()?;
        let params = if value(args, 2).is_some_and(SteelVal::is_function) {
            let f = procedure(&args[2])?;
            Params::PerClient(Rc::new(move |id, buf| {
                let value = clients::client_value(id)
                    .and_then(|client| {
                        call_fn(f.id(), vec![client, SteelVal::IntV(buf.0 as isize)])
                    })
                    .map_err(|err| err.to_string())?;
                opt_data((!absent(&value)).then_some(&value)).map_err(|err| err.to_string())
            }))
        } else {
            Params::Value(opt_data(value(args, 2))?)
        };
        let ids = buf::buf_request_all(
            Some(bufnr.0.into()),
            &method,
            &params,
            Rc::new(move |results, ctx| {
                let Some(callback) = &callback else {
                    return;
                };
                let result = (|| -> Result<SteelVal> {
                    let mut map = ::steel::HashMap::new();
                    for (id, result) in results {
                        let args = handler_args(
                            result.err.as_ref(),
                            result.result.as_ref(),
                            &result.context,
                        )?;
                        map.insert(
                            SteelVal::IntV(id.0 as isize),
                            record([
                                ("err", args[0].clone()),
                                ("result", args[1].clone()),
                                ("ctx", args[2].clone()),
                            ])?,
                        );
                    }
                    let map = SteelVal::HashMapV(::steel::rvals::SteelHashMap::from(
                        ::steel::gc::Gc::new(map),
                    ));
                    call_fn(
                        callback.id(),
                        vec![map, object_to_steel(&buf::ctx_to_object(ctx))?],
                    )
                })();
                if let Err(err) = result {
                    crate::steel::report(&err);
                }
            }),
        )
        .map_err(invalid)?;
        clients::bound_value(
            CancelRequests(ids).into_steelval()?,
            SteelVal::BuiltIn(cancel_requests),
        )
    });
    bind!(m, "lsp-uri-from-bufnr", 1, 1, |args| {
        Ok(util::uri_from_bufnr(integer(&args[0])?).into())
    });
    bind!(m, "lsp-uri-to-bufnr", 1, 1, |args| {
        util::uri_to_bufnr(&text(&args[0])?).into_steelval()
    });
    bind!(m, "lsp-uri-to-fname", 1, 1, |args| {
        Ok(super::client::uri_to_fname(&text(&args[0])?).into())
    });
    bind!(m, "lsp-get-offset-encoding", 0, 1, |args| {
        let buf = api::resolve_buf(value(args, 0).map(integer).transpose()?);
        Ok(util::get_offset_encoding(buf)
            .map_or(SteelVal::BoolV(false), |e| e.name().to_owned().into()))
    });
    bind!(m, "lsp-str-utfindex", 2, 4, |args| {
        let bytes = bytes(&args[0])?;
        let enc = enc(&args[1])?;
        let index = value(args, 2)
            .map(integer)
            .transpose()?
            .unwrap_or(bytes.len());
        let strict = value(args, 3)
            .map(bool::from_steelval)
            .transpose()?
            .unwrap_or(true);
        if strict {
            position::utf_index(&bytes, enc, index)
                .ok_or_else(|| invalid("index out of range"))?
                .into_steelval()
        } else {
            position::utf_index_lax(&bytes, enc, index).into_steelval()
        }
    });
    bind!(m, "lsp-str-byteindex", 3, 4, |args| {
        let bytes = bytes(&args[0])?;
        let enc = enc(&args[1])?;
        let index = integer(&args[2])?;
        let strict = value(args, 3)
            .map(bool::from_steelval)
            .transpose()?
            .unwrap_or(true);
        if strict {
            position::byte_index(&bytes, enc, index)
                .ok_or_else(|| invalid("index out of range"))?
                .into_steelval()
        } else {
            position::byte_index_lax(&bytes, enc, index).into_steelval()
        }
    });
    bind!(m, "lsp-make-position-params", 0, 2, |args| {
        with_editor();
        to_val(
            &util::make_position_params(
                value(args, 0).map(integer).transpose()?,
                value(args, 1).map(enc).transpose()?,
            )
            .map_err(invalid)?,
        )
    });
    bind!(m, "lsp-make-formatting-params", 0, 1, |args| {
        to_val(&util::make_formatting_params(opt_data(value(args, 0))?).map_err(invalid)?)
    });
    bind!(m, "lsp-make-range-params", 0, 2, |args| {
        with_editor();
        to_val(
            &util::make_range_params(
                value(args, 0).map(integer).transpose()?,
                value(args, 1).map(enc).transpose()?,
            )
            .map_err(invalid)?,
        )
    });
    bind!(m, "lsp-make-given-range-params", 0, 4, |args| {
        with_editor();
        let pair = |v: &SteelVal| -> Result<(i64, i64)> {
            let items = sequence::<i64>(v)?;
            let [row, col] = items.as_slice() else {
                return Err(invalid("expected a 2-element (row, col) position"));
            };
            Ok((*row, *col))
        };
        to_val(
            &util::make_given_range_params(
                value(args, 0).map(pair).transpose()?,
                value(args, 1).map(pair).transpose()?,
                value(args, 2).map(integer).transpose()?,
                value(args, 3).map(enc).transpose()?,
            )
            .map_err(invalid)?,
        )
    });
    bind!(m, "lsp-character-offset", 4, 4, |args| {
        util::character_offset(
            integer(&args[0])?,
            integer(&args[1])?,
            integer(&args[2])?,
            enc(&args[3])?,
        )
        .map_err(invalid)?
        .into_steelval()
    });
    bind!(m, "lsp-apply-text-edits", 3, 4, |args| {
        let items = data(&args[0])?;
        let items = items
            .as_array()
            .ok_or_else(|| invalid("expected an array of edits"))?;
        apply::apply_text_edits(
            items,
            integer(&args[1])?,
            enc(&args[2])?,
            opt_data(value(args, 3))?.as_ref(),
        )
        .map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-apply-workspace-edit", 1, 2, |args| {
        apply::apply_workspace_edit(&data(&args[0])?, value(args, 1).map(enc).transpose()?)
            .map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-locations-to-items", 2, 2, |args| {
        let locations = data(&args[0])?;
        let locations = locations
            .as_array()
            .ok_or_else(|| invalid("expected an array of locations"))?;
        let items = util::locations_to_items(locations, Some(enc(&args[1])?)).map_err(invalid)?;
        let items = items
            .iter()
            .map(object_to_steel)
            .collect::<Result<Vec<_>>>()?;
        Ok(SteelVal::ListV(items.into_iter().collect()))
    });
    bind!(m, "lsp-show-document", 2, 3, |args| {
        let location = data(&args[0])?;
        let opts = opt_data(value(args, 2))?;
        let option = |key| opts.as_ref().and_then(|v| v.get(key));
        let reuse_win = protocol::truthy(option("reuse_win"));
        let focus = option("focus").map(|v| protocol::truthy(Some(v)));
        Ok(SteelVal::BoolV(
            util::show_document(&location, Some(enc(&args[1])?), reuse_win, focus)
                .map_err(invalid)?,
        ))
    });
    bind!(m, "lsp-open-floating-preview", 2, 3, |args| {
        let contents = sequence::<String>(&args[0])?;
        let syntax = value(args, 1).map(text).transpose()?;
        let opts = value(args, 2)
            .map(steel_to_object)
            .transpose()?
            .unwrap_or(Object::Nil);
        let (buf, win) = float::open_floating_preview(
            &contents,
            syntax.as_deref(),
            float::PreviewOpts::from_object(&opts).map_err(invalid)?,
        )
        .map_err(invalid)?;
        Ok(SteelVal::VectorV(SteelVector::from_iter([
            buf.into_steelval()?,
            win.into_steelval()?,
        ])))
    });
    bind!(m, "lsp-symbol-kind-name", 1, 1, |args| {
        Ok(protocol::symbol_kind_name(integer(&args[0])?)
            .map_or(SteelVal::Void, |name| name.to_owned().into()))
    });
    m.register_value("lsp-json-null", json_null());
    m.register_value("json-null", json_null());
    bind!(m, "lsp-json-null?", 1, 1, |args| {
        Ok(SteelVal::BoolV(is_json_null(&args[0])))
    });
    m.register_value(
        "lsp-error-codes",
        record(
            super::rpc::ERROR_CODES
                .iter()
                .map(|(name, code)| (*name, SteelVal::IntV(*code as isize))),
        )
        .expect("protocol error codes"),
    );
    bind!(m, "lsp-diagnostic-on-publish", 3, 3, |args| {
        with_editor();
        outcome(diagnostics::on_publish(
            opt_data(value(args, 1))?.as_ref(),
            &handler_context(&args[2])?,
        ))
    });
    bind!(m, "lsp-diagnostic-on-diagnostic", 3, 3, |args| {
        with_editor();
        outcome(diagnostics::on_diagnostic(
            value(args, 0).map(response_error).transpose()?.as_ref(),
            opt_data(value(args, 1))?.as_ref(),
            &handler_context(&args[2])?,
        ))
    });
    bind!(m, "lsp-diagnostic-on-refresh", 3, 3, |args| {
        with_editor();
        outcome(diagnostics::on_refresh(
            value(args, 0).map(response_error).transpose()?.as_ref(),
            &handler_context(&args[2])?,
        ))
    });
    bind!(m, "lsp-diagnostic-refresh!", 1, 3, |args| {
        with_editor();
        diagnostics::refresh(
            buf_nr(&args[0])?,
            value(args, 1).map(client_id).transpose()?,
            value(args, 2)
                .map(bool::from_steelval)
                .transpose()?
                .unwrap_or(false),
        )
        .map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-diagnostic-has-refresh?", 0, 0, |args| {
        let _ = args;
        Ok(SteelVal::BoolV(true))
    });
    bind!(m, "lsp-buf-references", 0, 2, |args| {
        with_editor();
        let context = opt_data(value(args, 0))?;
        let opts = value(args, 1).unwrap_or(&SteelVal::Void);
        let field = |key| crate::runtime_rs::uv::steel::field(opts, key);
        let on_list = field("on_list")?
            .filter(|value| !absent(value))
            .map(procedure)
            .transpose()?
            .map(|callback| -> buf::OnList {
                Rc::new(move |list| {
                    let run = || call_fn(callback.id(), vec![object_to_steel(&list)?]);
                    run().map(drop).map_err(|err| err.to_string())
                })
            });
        let loclist = field("loclist")?.is_some_and(|value| !absent(value));
        buf::references(context, ListOpts { on_list, loclist }).map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    fn parse_list_opts(opts: &SteelVal) -> Result<ListOpts> {
        let field = |key| crate::runtime_rs::uv::steel::field(opts, key);
        let on_list = field("on_list")?
            .filter(|value| !absent(value))
            .map(procedure)
            .transpose()?
            .map(|callback| -> buf::OnList {
                Rc::new(move |list| {
                    let run = || call_fn(callback.id(), vec![object_to_steel(&list)?]);
                    run().map(drop).map_err(|err| err.to_string())
                })
            });
        let loclist = field("loclist")?.is_some_and(|value| !absent(value));
        Ok(ListOpts { on_list, loclist })
    }
    fn parse_loc_opts(opts: &SteelVal) -> Result<buf::LocationOpts> {
        let list = parse_list_opts(opts)?;
        let reuse_win = crate::runtime_rs::uv::steel::field(opts, "reuse_win")?
            .is_some_and(|value| !absent(value));
        Ok(buf::LocationOpts {
            on_list: list.on_list,
            loclist: list.loclist,
            reuse_win,
        })
    }
    bind!(m, "lsp-buf-hover", 0, 1, |args| {
        with_editor();
        let opts_val = value(args, 0);
        let opts_obj = opts_val
            .map(steel_to_object)
            .transpose()?
            .unwrap_or(Object::Nil);
        let silent = opts_val
            .and_then(|v| {
                crate::runtime_rs::uv::steel::field(v, "silent")
                    .ok()
                    .flatten()
            })
            .is_some_and(|v| !absent(v));
        let preview = float::PreviewOpts::from_object(&opts_obj).map_err(invalid)?;
        buf::hover(preview, silent).map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-buf-signature-help", 0, 1, |args| {
        with_editor();
        let opts_val = value(args, 0);
        let opts_obj = opts_val
            .map(steel_to_object)
            .transpose()?
            .unwrap_or(Object::Nil);
        // Upstream shows the message unless `silent == true`.
        let silent = opts_val
            .map(|v| crate::runtime_rs::uv::steel::field(v, "silent"))
            .transpose()?
            .flatten()
            .is_some_and(|v| matches!(v, SteelVal::BoolV(true)));
        let preview = float::PreviewOpts::from_object(&opts_obj).map_err(invalid)?;
        super::signature_help::signature_help(preview, silent).map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-buf-declaration", 0, 1, |args| {
        with_editor();
        let opts = parse_loc_opts(value(args, 0).unwrap_or(&SteelVal::Void))?;
        buf::declaration(opts).map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-buf-definition", 0, 1, |args| {
        with_editor();
        let opts = parse_loc_opts(value(args, 0).unwrap_or(&SteelVal::Void))?;
        buf::definition(opts).map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-omnifunc", 0, 2, |args| {
        with_editor();
        let objs = args
            .iter()
            .map(steel_to_object)
            .collect::<Result<Vec<_>>>()?;
        let out = buf::omnifunc(&objs).map_err(invalid)?;
        object_to_steel(&out)
    });
    bind!(m, "lsp-formatexpr", 0, 1, |args| {
        with_editor();
        let objs = args
            .iter()
            .map(steel_to_object)
            .collect::<Result<Vec<_>>>()?;
        let out = buf::formatexpr(&objs).map_err(invalid)?;
        object_to_steel(&out)
    });
    bind!(m, "lsp-foldexpr", 0, 1, |args| {
        let line = value(args, 0).map(integer).transpose()?;
        Ok(SteelVal::StringV(
            folding_range::foldexpr(line).map_err(invalid)?.into(),
        ))
    });
    bind!(m, "lsp-foldtext", 0, 0, |_args| {
        Ok(SteelVal::StringV(
            folding_range::foldtext().map_err(invalid)?.into(),
        ))
    });
    bind!(m, "lsp-foldclose", 0, 2, |args| {
        let Some(kind) = value(args, 0) else {
            return Ok(SteelVal::BoolV(false));
        };
        let win = value(args, 1).map(integer).transpose()?;
        Ok(SteelVal::BoolV(
            folding_range::foldclose(&text(kind)?, win).map_err(invalid)?,
        ))
    });
    bind!(m, "lsp-tagfunc", 0, 3, |args| {
        with_editor();
        let objs = args
            .iter()
            .map(steel_to_object)
            .collect::<Result<Vec<_>>>()?;
        let out = buf::tagfunc(&objs).map_err(invalid)?;
        object_to_steel(&out)
    });
    bind!(m, "lsp-buf-implementation", 0, 1, |args| {
        with_editor();
        let opts = parse_loc_opts(value(args, 0).unwrap_or(&SteelVal::Void))?;
        buf::implementation(opts).map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-buf-type-definition", 0, 1, |args| {
        with_editor();
        let opts = parse_loc_opts(value(args, 0).unwrap_or(&SteelVal::Void))?;
        buf::type_definition(opts).map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-buf-rename", 0, 2, |args| {
        with_editor();
        let new_name = value(args, 0).map(text).transpose()?;
        buf::rename(new_name).map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-buf-document-symbol", 0, 1, |args| {
        with_editor();
        let opts = parse_list_opts(value(args, 0).unwrap_or(&SteelVal::Void))?;
        buf::document_symbol(opts).map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-buf-code-action", 0, 1, |args| {
        with_editor();
        let opts = value(args, 0).unwrap_or(&SteelVal::Void);
        let field = |key| crate::runtime_rs::uv::steel::field(opts, key);
        let filter = field("filter")?
            .filter(|value| !absent(value))
            .map(procedure)
            .transpose()?
            .map(|callback| -> buf::ActionFilter {
                Rc::new(move |action, id| {
                    let run = || {
                        call_fn(
                            callback.id(),
                            vec![to_val(action)?, SteelVal::IntV(id.0 as isize)],
                        )
                    };
                    run()
                        .map(|result| !absent(&result))
                        .map_err(|err| err.to_string())
                })
            });
        let range = opt_data(field("range")?)?
            .map(|range| -> Result<buf::BufferRange> {
                let point = |key: &str| -> Result<(i64, i64)> {
                    let point = range
                        .get(key)
                        .and_then(Json::as_array)
                        .ok_or_else(|| invalid("range positions must be arrays"))?;
                    let [line, col] = point else {
                        return Err(invalid("range positions must have a line and a column"));
                    };
                    let integer = |value: &Json| {
                        value
                            .as_i64()
                            .ok_or_else(|| invalid("range positions must contain integers"))
                    };
                    Ok((integer(line)?, integer(col)?))
                };
                Ok((point("start")?, point("end")?))
            })
            .transpose()?;
        let opts = buf::CodeActionOpts {
            context: opt_data(field("context")?)?,
            filter,
            apply: field("apply")?.is_some_and(|value| !absent(value)),
            range,
        };
        buf::code_action(opts).map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-completion-get", 0, 1, |args| {
        with_editor();
        super::completion_editor::get(opt_data(value(args, 0))?.as_ref()).map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-completion-enable!", 3, 4, |args| {
        use super::completion_editor::{self, CompareItems, CompletionOpts, ConvertItem};
        with_editor();
        let opts = value(args, 3).unwrap_or(&SteelVal::Void);
        let field = |key| crate::runtime_rs::uv::steel::field(opts, key);
        let callback = |key| -> Result<_> {
            field(key)?
                .filter(|value| !absent(value))
                .map(procedure)
                .transpose()
        };
        let convert = callback("convert")?.map(|callback| -> ConvertItem {
            Rc::new(move |item| {
                let execute = || steel_to_object(&call_fn(callback.id(), vec![to_val(item)?])?);
                execute().map_err(|err| err.to_string())
            })
        });
        let compare = callback("cmp")?.map(|callback| -> CompareItems {
            Rc::new(move |left, right| {
                let run = || {
                    call_fn(
                        callback.id(),
                        vec![object_to_steel(left)?, object_to_steel(right)?],
                    )
                };
                run()
                    .map(|result| !absent(&result))
                    .map_err(|err| err.to_string())
            })
        });
        completion_editor::enable(
            bool::from_steelval(&args[0])?,
            client_id(&args[1])?,
            buf_nr(&args[2])?,
            CompletionOpts {
                autotrigger: field("autotrigger")?.is_some_and(|v| !absent(v)),
                convert,
                compare,
            },
        )
        .map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-completion-extend-triggers!", 2, 2, |args| {
        with_editor();
        let chars = match &args[1] {
            SteelVal::StringV(s) => s.chars().map(|c| c.to_string()).collect(),
            _ => sequence::<String>(&args[1])?,
        };
        super::completion_editor::extend_triggers(client_id(&args[0])?, chars).map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-semantic-tokens-enabled?", 0, 1, |args| {
        with_editor();
        let filter = value(args, 0);
        Ok(SteelVal::BoolV(super::semantic_tokens_editor::is_enabled(
            filter_buf(filter)?,
            filter_client(filter)?,
        )))
    });
    bind!(m, "lsp-semantic-tokens-enable!", 0, 2, |args| {
        with_editor();
        let enable = match args.first() {
            None | Some(SteelVal::Void) => true,
            Some(value) => bool::from_steelval(value)?,
        };
        let filter = value(args, 1);
        super::semantic_tokens_editor::enable(enable, filter_buf(filter)?, filter_client(filter)?)
            .map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-semantic-tokens-start!", 2, 3, |args| {
        with_editor();
        super::semantic_tokens_editor::attach(client_id(&args[1])?, buf_nr(&args[0])?)
            .map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-semantic-tokens-stop!", 2, 2, |args| {
        with_editor();
        super::semantic_tokens_editor::detach(client_id(&args[1])?, buf_nr(&args[0])?);
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-semantic-tokens-refresh", 3, 3, |args| {
        with_editor();
        outcome(super::semantic_tokens_editor::refresh(
            value(args, 0).map(response_error).transpose()?.as_ref(),
            &handler_context(&args[2])?,
        ))
    });
    bind!(m, "lsp-codelens-enabled?", 0, 1, |args| {
        with_editor();
        Ok(SteelVal::BoolV(super::codelens::is_enabled(
            filter_buf(value(args, 0))?,
            filter_client(value(args, 0))?,
        )))
    });
    bind!(m, "lsp-codelens-enable!", 0, 2, |args| {
        with_editor();
        // `value` treats #f as absent; here #f means disable, absent means enable.
        let flag = !matches!(args.first(), Some(SteelVal::BoolV(false)));
        super::codelens::enable(
            flag,
            filter_buf(value(args, 1))?,
            filter_client(value(args, 1))?,
        )
        .map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-codelens-get", 0, 1, |args| {
        with_editor();
        // Deprecated `get(bufnr)`: the lenses only.
        if let Some(SteelVal::IntV(_)) = value(args, 0) {
            let lenses = super::codelens::get(buf_nr(&args[0])?, None);
            return to_val(&Json::Array(
                lenses.into_iter().map(|(_, lens)| lens).collect(),
            ));
        }
        let buf = filter_buf(value(args, 0))?.unwrap_or_else(|| state::editor().current_buf());
        let items = super::codelens::get(buf, filter_client(value(args, 0))?);
        to_val(&Json::Array(
            items
                .into_iter()
                .map(|(id, lens)| {
                    Json::Object(vec![
                        ("client_id".into(), Json::Int(id.0.into())),
                        ("lens".into(), lens),
                    ])
                })
                .collect(),
        ))
    });
    bind!(m, "lsp-codelens-run", 0, 1, |args| {
        with_editor();
        super::codelens::run(filter_client(value(args, 0))?).map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-document-color-enabled?", 0, 1, |args| {
        with_editor();
        let filter = value(args, 0);
        Ok(SteelVal::BoolV(super::document_color::is_enabled(
            filter_buf(filter)?,
            filter_client(filter)?,
        )))
    });
    bind!(m, "lsp-document-color-enable!", 0, 3, |args| {
        use super::document_color::Style;
        with_editor();
        let flag = match args.first() {
            None | Some(SteelVal::Void) => true,
            Some(value) => bool::from_steelval(value)?,
        };
        let filter = value(args, 1);
        let style = match args.get(2) {
            None | Some(SteelVal::Void) => None,
            Some(opts) => crate::runtime_rs::uv::steel::field(opts, "style")?,
        }
        .map(|style| -> Result<Style> {
            match style {
                SteelVal::StringV(text) => Ok(match text.as_str() {
                    "background" => Style::Background,
                    "foreground" => Style::Foreground,
                    "virtual" => Style::Swatch(" ".into()),
                    text => Style::Swatch(text.into()),
                }),
                style => Ok(Style::Callback(procedure(style)?)),
            }
        })
        .transpose()?;
        super::document_color::enable(flag, filter_buf(filter)?, filter_client(filter)?, style)
            .map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-document-color-presentation", 0, 0, |_args| {
        with_editor();
        super::document_color::color_presentation().map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-inline-completion-enabled?", 0, 1, |args| {
        with_editor();
        let filter = value(args, 0);
        Ok(SteelVal::BoolV(super::inline_completion::is_enabled(
            filter_buf(filter)?,
            filter_client(filter)?,
        )))
    });
    bind!(m, "lsp-inline-completion-enable!", 0, 2, |args| {
        with_editor();
        let enabled = match value(args, 0) {
            None => !matches!(args.first(), Some(SteelVal::BoolV(false))),
            Some(value) => bool::from_steelval(value)?,
        };
        let filter = value(args, 1);
        super::inline_completion::enable(enabled, filter_buf(filter)?, filter_client(filter)?)
            .map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-inline-completion-get!", 0, 1, |args| {
        with_editor();
        let opts = value(args, 0);
        let callback =
            crate::runtime_rs::uv::steel::field(opts.unwrap_or(&SteelVal::Void), "on_accept")?
                .filter(|value| !absent(value))
                .map(procedure)
                .transpose()?
                .map(|callback| -> super::inline_completion::OnAccept {
                    Box::new(move |item| {
                        let run = || {
                            let value = call_fn(callback.id(), vec![to_val(item)?])?;
                            if absent(&value) {
                                Ok(None)
                            } else {
                                data(&value).map(Some)
                            }
                        };
                        run().map_err(|err: ::steel::rerrs::SteelErr| err.to_string())
                    })
                });
        Ok(SteelVal::BoolV(super::inline_completion::get(
            filter_buf(opts)?,
            callback,
        )))
    });
    bind!(m, "lsp-inline-completion-select!", 0, 1, |args| {
        with_editor();
        let opts = value(args, 0);
        let field = |key| crate::runtime_rs::uv::steel::field(opts.unwrap_or(&SteelVal::Void), key);
        let count = field("count")?
            .filter(|value| !absent(value))
            .map(integer)
            .transpose()?
            .unwrap_or_else(|| {
                api::int_of("nvim_get_vvar", &[Object::Str("count1".into())]).unwrap_or(1)
            });
        let wrap = !matches!(field("wrap")?, Some(SteelVal::BoolV(false)));
        super::inline_completion::select(filter_buf(opts)?, count, wrap);
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-linked-editing-range-enabled?", 0, 1, |args| {
        with_editor();
        let filter = value(args, 0);
        Ok(SteelVal::BoolV(super::linked_editing_range::is_enabled(
            filter_buf(filter)?,
            filter_client(filter)?,
        )))
    });
    bind!(m, "lsp-linked-editing-range-enable!", 0, 2, |args| {
        with_editor();
        let enable = !matches!(args.first(), Some(SteelVal::BoolV(false)));
        let filter = value(args, 1);
        super::linked_editing_range::enable(enable, filter_buf(filter)?, filter_client(filter)?)
            .map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-on-type-formatting-enabled?", 0, 1, |args| {
        with_editor();
        let filter = value(args, 0);
        Ok(SteelVal::BoolV(super::on_type_formatting::is_enabled(
            filter_buf(filter)?,
            filter_client(filter)?,
        )))
    });
    bind!(m, "lsp-on-type-formatting-enable!", 0, 2, |args| {
        with_editor();
        let enable = !matches!(args.first(), Some(SteelVal::BoolV(false)));
        let filter = value(args, 1);
        Ok(SteelVal::BoolV(
            super::on_type_formatting::enable(enable, filter_buf(filter)?, filter_client(filter)?)
                .map_err(invalid)?,
        ))
    });
    bind!(m, "lsp-on-type-formatting-key", 1, 1, |args| {
        super::on_type_formatting::on_key(&text(&args[0])?);
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-inlay-hint-enabled?", 0, 1, |args| {
        with_editor();
        Ok(SteelVal::BoolV(super::inlay_hint::is_enabled(filter_buf(
            value(args, 0),
        )?)))
    });
    bind!(m, "lsp-inlay-hint-enable!", 0, 2, |args| {
        with_editor();
        // `value` treats #f as absent; here #f means disable, absent means enable.
        let flag = !matches!(args.first(), Some(SteelVal::BoolV(false)));
        super::inlay_hint::enable(flag, filter_buf(value(args, 1))?).map_err(invalid)?;
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-inlay-hint-get", 0, 1, |args| {
        with_editor();
        let filter = opt_data(value(args, 0))?.unwrap_or(Json::Null);
        let range = filter.get("range").map(|r| {
            let at = |p: &str, k: &str| {
                r.get(p)
                    .and_then(|p| p.get(k))
                    .and_then(Json::as_i64)
                    .unwrap_or(0)
            };
            (
                at("start", "line"),
                at("start", "character"),
                at("end", "line"),
                at("end", "character"),
            )
        });
        let items = super::inlay_hint::get(filter_buf(value(args, 0))?, range).map_err(invalid)?;
        to_val(&Json::Array(
            items
                .into_iter()
                .map(|item| {
                    Json::Object(vec![
                        ("bufnr".into(), Json::Int(item.bufnr.0.into())),
                        ("client_id".into(), Json::Int(item.client_id.0.into())),
                        ("inlay_hint".into(), item.inlay_hint),
                    ])
                })
                .collect(),
        ))
    });
    bind!(m, "lsp-diagnostic-get-namespace", 1, 3, |args| {
        with_editor();
        let id = client_id(&args[0])?;
        let is_pull = value(args, 1)
            .map(bool::from_steelval)
            .transpose()?
            .unwrap_or(false);
        let pull_id = value(args, 2).map(text).transpose()?;
        diagnostics::diagnostic_namespace(id, is_pull, pull_id.as_deref()).into_steelval()
    });
    bind!(m, "lsp-default-handler", 1, 1, |args| {
        with_editor();
        clients::raw_handler(super::handlers::default_handler(&text(&args[0])?))
    });
    bind!(m, "lsp-make-client-capabilities", 0, 0, |args| {
        let _ = args;
        to_val(&protocol::make_client_capabilities())
    });
    bind!(m, "lsp-protocol-table", 1, 1, |args| {
        let build_bimap = |entries: &[(&str, i64)]| -> SteelVal {
            let mut map = ::steel::HashMap::new();
            for &(name, code) in entries {
                let s: SteelVal = name.to_owned().into();
                let n = SteelVal::IntV(code as isize);
                map.insert(s.clone(), n.clone());
                map.insert(n, s);
            }
            SteelVal::HashMapV(::steel::rvals::SteelHashMap::from(::steel::gc::Gc::new(
                map,
            )))
        };
        let build_1based = |names: &[&str]| -> SteelVal {
            let mut map = ::steel::HashMap::new();
            for (i, &name) in names.iter().enumerate() {
                let s: SteelVal = name.to_owned().into();
                let n = SteelVal::IntV((i + 1) as isize);
                map.insert(s.clone(), n.clone());
                map.insert(n, s);
            }
            SteelVal::HashMapV(::steel::rvals::SteelHashMap::from(::steel::gc::Gc::new(
                map,
            )))
        };
        Ok(match text(&args[0])?.as_str() {
            "ErrorCodes" => build_bimap(super::rpc::ERROR_CODES),
            "SymbolKind" => build_1based(protocol::SYMBOL_KIND),
            "CompletionItemKind" => build_1based(protocol::COMPLETION_ITEM_KIND),
            "DiagnosticSeverity" => build_bimap(&[
                ("Error", 1),
                ("Warning", 2),
                ("Information", 3),
                ("Hint", 4),
            ]),
            "TextDocumentSyncKind" => build_bimap(&[("None", 0), ("Full", 1), ("Incremental", 2)]),
            "MessageType" => build_bimap(&[
                ("Error", 1),
                ("Warning", 2),
                ("Info", 3),
                ("Log", 4),
                ("Debug", 5),
            ]),
            _ => SteelVal::BoolV(false),
        })
    });
    module
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_null_sentinel_distinguishes_null_result_from_nothing() {
        let null_val = outcome(HandlerOutcome::Result(Json::Null)).unwrap();
        assert!(is_json_null(&null_val));
        assert!(!matches!(null_val, SteelVal::Void));
        assert_eq!(data(&null_val).unwrap(), Json::Null);

        let nothing_val = outcome(HandlerOutcome::Nothing).unwrap();
        assert!(matches!(nothing_val, SteelVal::Void));
        assert!(!is_json_null(&nothing_val));
    }

    #[test]
    fn to_val_matches_object_to_steel_for_all_json_variants() {
        let json = Json::parse(
            br#"{
                "null": null,
                "bool_t": true,
                "bool_f": false,
                "int": -42,
                "float": 3.5,
                "str": "hello",
                "empty_arr": [],
                "empty_obj": {},
                "nested": [{"line": 1, "character": 2}, {"line": 3, "character": 4}]
            }"#,
        )
        .unwrap();
        let direct = to_val(&json).unwrap();
        let via_object = object_to_steel(&json_to_object(&json)).unwrap();
        assert_eq!(direct, via_object);
        assert_eq!(to_val(&data(&direct).unwrap()).unwrap(), direct);
    }

    #[test]
    fn to_val_interns_repeated_object_keys() {
        let json = Json::parse(
            br#"[
                {"range": {"start": {"line": 0, "character": 1}, "end": {"line": 0, "character": 5}}},
                {"range": {"start": {"line": 2, "character": 3}, "end": {"line": 2, "character": 9}}}
            ]"#,
        )
        .unwrap();
        let SteelVal::VectorV(items) = to_val(&json).unwrap() else {
            panic!("expected vector");
        };
        let key_ptr = |val: &SteelVal, target: &str| -> *const u8 {
            let SteelVal::HashMapV(map) = val else {
                panic!("expected hashmap");
            };
            map.iter()
                .find_map(|(k, _)| match k {
                    SteelVal::StringV(s) if s.as_str() == target => Some(s.as_str().as_ptr()),
                    _ => None,
                })
                .expect("missing key")
        };
        let r0 = &items[0];
        let r1 = &items[1];
        assert_eq!(key_ptr(r0, "range"), key_ptr(r1, "range"));
        let SteelVal::HashMapV(m0) = r0 else {
            unreachable!()
        };
        let SteelVal::HashMapV(m1) = r1 else {
            unreachable!()
        };
        let range0 = m0.get(&SteelVal::StringV("range".into())).unwrap();
        let range1 = m1.get(&SteelVal::StringV("range".into())).unwrap();
        assert_eq!(key_ptr(range0, "start"), key_ptr(range1, "start"));
        let SteelVal::HashMapV(rm0) = range0 else {
            unreachable!()
        };
        let SteelVal::HashMapV(rm1) = range1 else {
            unreachable!()
        };
        let start0 = rm0.get(&SteelVal::StringV("start".into())).unwrap();
        let end0 = rm0.get(&SteelVal::StringV("end".into())).unwrap();
        let start1 = rm1.get(&SteelVal::StringV("start".into())).unwrap();
        assert_eq!(key_ptr(start0, "line"), key_ptr(end0, "line"));
        assert_eq!(key_ptr(start0, "line"), key_ptr(start1, "line"));
        assert_eq!(key_ptr(start0, "character"), key_ptr(start1, "character"));
    }

    #[test]
    fn steel_handler_registry_cleans_up_on_drop() {
        let key_slot = Rc::new(Cell::new(0usize));
        let guard = SteelHandlerGuard(Rc::clone(&key_slot));
        let h: Handler = Rc::new(move |_, _, _| {
            let _keep = &guard;
            HandlerOutcome::Nothing
        });
        register_steel_handler(&h, &key_slot, 42, true);
        assert_eq!(steel_handler_fn(&h), Some((42, true)));
        let addr = Rc::as_ptr(&h) as *const () as usize;
        drop(h);
        let still_present = STEEL_HANDLERS.with(|m| m.borrow().contains_key(&addr));
        assert!(!still_present);
    }
}
