//! Steel client records and methods whose calls can re-enter Steel.

use std::cell::Cell;

use super::super::client::{Handler, StopMode};
use super::super::state::ClientFilter;
use super::*;

thread_local! {
    static BIND_METHOD: Cell<Option<i32>> = const { Cell::new(None) };
}

#[cfg(test)]
pub(super) fn install(engine: &mut ::steel::steel_vm::engine::Engine) -> Result<()> {
    let bind = engine
        .compile_and_run_raw_program(
            "(lambda (invoke method value) (lambda args (invoke method value args)))",
        )?
        .pop()
        .ok_or_else(|| invalid("missing LSP method binder"))?;
    let reference = crate::steel::register_ref(bind)?;
    if let Some(previous) = BIND_METHOD.replace(Some(reference)) {
        crate::steel::free_ref(previous);
    }
    Ok(())
}

fn bound(id: ClientId, method: SteelVal) -> Result<SteelVal> {
    bound_value(SteelVal::IntV(id.0 as isize), method)
}

pub(super) fn bound_value(value: SteelVal, method: SteelVal) -> Result<SteelVal> {
    let factory = match BIND_METHOD.get() {
        Some(id) => id,
        None => {
            let bind = match crate::steel::global(crate::steel::BINDER_METHOD_GLOBAL) {
                Ok(bind) => bind,
                Err(_) => crate::steel::eval(
                    "(lambda (invoke method value) (lambda args (invoke method value args)))",
                    None,
                )?,
            };
            let id = crate::steel::register_ref(bind)?;
            BIND_METHOD.set(Some(id));
            id
        }
    };
    crate::steel::call_ref(factory, &[SteelVal::BuiltIn(invoke_bound), method, value])
}

fn invoke_bound(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal>> {
    let [SteelVal::BuiltIn(method), value, SteelVal::ListV(args)] = args else {
        return Some(Err(invalid("invalid bound LSP method")));
    };
    let mut arguments = Vec::with_capacity(args.len() + 1);
    arguments.push(value.clone());
    arguments.extend(args.iter().cloned());
    method(ctx, &arguments)
}

pub(super) fn client_value(id: ClientId) -> Result<SteelVal> {
    let Some((
        name,
        cfg,
        settings,
        attached,
        offset,
        capabilities,
        wrapped_request,
        wrapped_cancel,
    )) = state::with_client_ref(id, |c| {
        (
            c.name.clone(),
            c.config.clone(),
            c.settings.clone(),
            c.attached_buffers.keys().copied().collect::<Vec<_>>(),
            c.offset_encoding,
            c.server_capabilities.clone(),
            c.request_override.is_some(),
            c.cancel_override.is_some(),
        )
    })
    else {
        return Ok(SteelVal::BoolV(false));
    };
    let mut buffers = ::steel::HashMap::new();
    for buf in attached {
        buffers.insert(SteelVal::IntV(buf.0 as isize), SteelVal::BoolV(true));
    }
    let attached_buffers = SteelVal::HashMapV(::steel::rvals::SteelHashMap::from(
        ::steel::gc::Gc::new(buffers),
    ));
    let mut fields = vec![
        ("id", SteelVal::IntV(id.0 as isize)),
        ("name", name.into()),
        ("config", config::from_config(&cfg)?),
        ("settings", to_val(&settings)?),
        ("attached_buffers", attached_buffers),
        ("offset_encoding", offset.name().to_owned().into()),
        ("server_capabilities", to_val(&capabilities)?),
    ];
    // A previously fetched method must keep calling the original when used by a wrapper.
    let request_method: Method = if wrapped_request {
        request
    } else {
        request_raw
    };
    let cancel_method: Method = if wrapped_cancel { cancel } else { cancel_raw };
    for (name, method) in [
        ("request", request_method),
        ("request_sync", request_sync),
        ("notify", notify),
        ("cancel_request", cancel_method),
        ("stop", stop),
        ("supports_method", supports_method),
        ("is_stopped", is_stopped),
    ] {
        fields.push((name, bound(id, SteelVal::BuiltIn(method))?));
    }
    record(fields)
}

fn method_args(
    ctx: &mut VmCore<'_>,
    args: &[SteelVal],
    min: usize,
    max: usize,
    f: impl FnOnce(ClientId, &[SteelVal]) -> Result<SteelVal>,
) -> Option<Result<SteelVal>> {
    Some((|| {
        let (id, args) = args
            .split_first()
            .ok_or_else(|| invalid("missing client id"))?;
        let id = client_id(id)?;
        let args = match args.first() {
            Some(SteelVal::HashMapV(_)) if client_id(&args[0]).ok() == Some(id) => &args[1..],
            _ => args,
        };
        invoke(ctx, args, min, max, |args| f(id, args))
    })())
}

fn request_impl(id: ClientId, args: &[SteelVal], raw: bool) -> Result<SteelVal> {
    let method = text(&args[0])?;
    let params = opt_data(value(args, 1))?;
    let handler = value(args, 2)
        .map(procedure)
        .transpose()?
        .map(response_handler);
    let bufnr = value(args, 3).map(buf_nr).transpose()?;
    let request = if raw {
        state::request_raw
    } else {
        state::request
    };
    let id = request(id, &method, params, handler, bufnr).map_err(invalid)?;
    ::steel::primitives::lists::cons(
        &mut SteelVal::BoolV(id.is_some()),
        &mut id.map_or(SteelVal::BoolV(false), |id| SteelVal::IntV(id as isize)),
    )
}

fn request(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal>> {
    method_args(ctx, args, 1, 4, |id, args| request_impl(id, args, false))
}

fn request_raw(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal>> {
    method_args(ctx, args, 1, 4, |id, args| request_impl(id, args, true))
}

fn request_sync(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal>> {
    method_args(ctx, args, 1, 4, |id, args| {
        let reply = state::request_sync(
            id,
            &text(&args[0])?,
            opt_data(value(args, 1))?,
            value(args, 2).map(integer).transpose()?.unwrap_or(1000),
            value(args, 3).map(buf_nr).transpose()?,
        )
        .map_err(invalid)?;
        let Some(reply) = reply else {
            return Ok(SteelVal::BoolV(false));
        };
        record([
            (
                "err",
                reply
                    .err
                    .map(|err| to_val(&err.to_json()))
                    .transpose()?
                    .unwrap_or(SteelVal::BoolV(false)),
            ),
            (
                "result",
                reply
                    .result
                    .as_ref()
                    .map(to_val)
                    .transpose()?
                    .unwrap_or(SteelVal::BoolV(false)),
            ),
        ])
    })
}

fn notify(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal>> {
    method_args(ctx, args, 1, 3, |id, args| {
        Ok(SteelVal::BoolV(state::notify(
            id,
            &text(&args[0])?,
            opt_data(value(args, 1))?,
            value(args, 2).map(buf_nr).transpose()?,
        )))
    })
}

fn cancel(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal>> {
    method_args(ctx, args, 1, 1, |id, args| {
        Ok(SteelVal::BoolV(state::cancel_request(
            id,
            integer(&args[0])?,
        )))
    })
}

fn cancel_raw(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal>> {
    method_args(ctx, args, 1, 1, |id, args| {
        Ok(SteelVal::BoolV(state::cancel_request_raw(
            id,
            integer(&args[0])?,
        )))
    })
}

pub(super) fn stop_mode(value: &SteelVal) -> Result<StopMode> {
    match value {
        SteelVal::BoolV(true) => Ok(StopMode::Force),
        SteelVal::BoolV(false) => Ok(StopMode::Graceful),
        value => Ok(StopMode::ForceAfter(integer(value)?)),
    }
}

fn stop(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal>> {
    method_args(ctx, args, 0, 1, |id, args| {
        let force = args
            .first()
            .filter(|value| !matches!(value, SteelVal::Void))
            .map(stop_mode)
            .transpose()?;
        state::stop(id, force);
        Ok(SteelVal::Void)
    })
}

fn supports_method(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal>> {
    method_args(ctx, args, 1, 2, |id, args| {
        Ok(SteelVal::BoolV(state::supports_method(
            id,
            &text(&args[0])?,
            value(args, 1).map(buf_nr).transpose()?,
        )))
    })
}

fn is_stopped(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal>> {
    method_args(ctx, args, 0, 0, |id, _| {
        Ok(SteelVal::BoolV(state::is_stopped(id)))
    })
}

#[derive(Clone)]
struct HandlerValue(Handler);
impl ::steel::rvals::Custom for HandlerValue {}

pub(super) fn raw_handler(call: Option<Handler>) -> Result<SteelVal> {
    let Some(call) = call else {
        return Ok(SteelVal::BoolV(false));
    };
    bound_value(
        HandlerValue(call).into_steelval()?,
        SteelVal::BuiltIn(invoke_handler),
    )
}

fn invoke_handler(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal>> {
    Some(invoke(ctx, args, 4, 4, |args| {
        let call = HandlerValue::from_steelval(&args[0])?.0;
        if let Some((fn_id, ignore_return)) = steel_handler_fn(&call) {
            let ret = call_fn(
                fn_id,
                vec![args[1].clone(), args[2].clone(), args[3].clone()],
            )?;
            return Ok(if ignore_return { SteelVal::Void } else { ret });
        }
        outcome(call(
            value(args, 1).map(response_error).transpose()?.as_ref(),
            opt_data(value(args, 2))?.as_ref(),
            &handler_context(&args[3])?,
        ))
    }))
}

pub(super) fn register(m: &mut BuiltInModule) {
    use crate::runtime_rs::uv::steel::field;
    bind!(m, "lsp-get-clients", 0, 1, |args| {
        with_editor();
        let options = value(args, 0).unwrap_or(&SteelVal::Void);
        let filter = ClientFilter {
            id: field(options, "id")?.map(client_id).transpose()?,
            bufnr: field(options, "bufnr")?.map(buf_nr).transpose()?,
            name: field(options, "name")?.map(text).transpose()?,
            method: field(options, "method")?.map(text).transpose()?,
            uninitialized: field(options, "_uninitialized")?.is_some_and(|value| !absent(value)),
        };
        let clients = state::get_clients(&filter)
            .into_iter()
            .map(client_value)
            .collect::<Result<Vec<_>>>()?;
        Ok(SteelVal::ListV(clients.into_iter().collect()))
    });
    bind!(m, "lsp-get-client-by-id", 1, 1, |args| {
        with_editor();
        client_value(client_id(&args[0])?)
    });
    bind!(m, "lsp-client-set-settings!", 2, 2, |args| {
        with_editor();
        state::set_settings(client_id(&args[0])?, data(&args[1])?);
        Ok(SteelVal::Void)
    });
    bind!(m, "lsp-client-handler", 2, 2, |args| {
        with_editor();
        raw_handler(state::resolve_handler(
            client_id(&args[0])?,
            &text(&args[1])?,
        ))
    });
    bind!(m, "lsp-client-wrap-requests!", 1, 3, |args| {
        with_editor();
        let id = client_id(&args[0])?;
        let request = value(args, 1).map(procedure).transpose()?;
        let cancel = value(args, 2).map(procedure).transpose()?;
        let request = request.map(|request| -> state::RequestOverride {
            Rc::new(move |id, method, params, handler, buf| {
                let run = || -> Result<Option<i64>> {
                    let params = params
                        .as_ref()
                        .map(to_val)
                        .transpose()?
                        .unwrap_or(SteelVal::BoolV(false));
                    let callback = raw_handler(handler.clone())?;
                    let buf =
                        buf.map_or(SteelVal::BoolV(false), |buf| SteelVal::IntV(buf.0 as isize));
                    let result = call_fn(
                        request.id(),
                        vec![
                            client_value(id)?,
                            method.to_owned().into(),
                            params,
                            callback,
                            buf,
                        ],
                    )?;
                    if absent(&result) {
                        return Ok(None);
                    }
                    let pair = result
                        .pair()
                        .ok_or_else(|| invalid("expected a request result pair"))?;
                    if absent(pair.car_ref()) {
                        Ok(None)
                    } else {
                        Ok(Some(integer(pair.cdr_ref())?))
                    }
                };
                run().map_err(|err| err.to_string())
            })
        });
        let cancel = cancel.map(|cancel| -> state::CancelOverride {
            Rc::new(move |id, rid| {
                let result = client_value(id).and_then(|client| {
                    call_fn(cancel.id(), vec![client, SteelVal::IntV(rid as isize)])
                });
                match result {
                    Ok(result) => !absent(&result),
                    Err(err) => {
                        crate::steel::report(&err);
                        false
                    }
                }
            })
        });
        state::set_request_overrides(id, request, cancel);
        Ok(SteelVal::Void)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::steel::steel_vm::{engine::Engine, primitives::register_builtin_modules};

    #[test]
    fn bound_method_uses_vm_context_before_prelude() {
        let mut engine = Engine::new_raw_no_kernel();
        register_builtin_modules(&mut engine, false);
        install(&mut engine).unwrap();
        let factory = BIND_METHOD.take().unwrap();
        let closure = crate::steel::ref_value(factory).unwrap();
        crate::steel::free_ref(factory);

        let method = SteelVal::BuiltIn(|_, args| {
            assert_eq!(args, &[SteelVal::IntV(7), SteelVal::IntV(4)]);
            Some(Ok(SteelVal::IntV(11)))
        });
        let bound = engine
            .call_function_with_args(
                closure,
                vec![SteelVal::BuiltIn(invoke_bound), method, SteelVal::IntV(7)],
            )
            .unwrap();
        assert_eq!(
            engine
                .call_function_with_args(bound, vec![SteelVal::IntV(4)])
                .unwrap(),
            SteelVal::IntV(11)
        );
    }
}
