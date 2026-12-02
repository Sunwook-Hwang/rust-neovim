//! Transport events: framed reads, dispatch to handlers, errors and exit.

use super::*;
use crate::runtime_rs::lsp::inspect::inspect;
use crate::runtime_rs::lsp::log;

/// Bytes, EOF or a read error from a client's server. Call at a safe point.
pub fn on_read(id: ClientId, event: ReadEvent) {
    match event {
        ReadEvent::Data(bytes) => {
            let Some(frames) = with_client(id, |c| c.framer.feed(&bytes)) else {
                return;
            };
            for frame in frames {
                match frame {
                    Ok(body) => {
                        if let Some(incoming) = with_client(id, |c| c.rpc.on_body(&body)) {
                            dispatch(id, incoming);
                        }
                    }
                    Err(err) => {
                        on_error(
                            id,
                            ClientErrorKind::InvalidServerMessage,
                            &Json::Str(format!("{err:?}")),
                        );
                        with_client(id, |c| c.transport.terminate());
                    }
                }
            }
        }
        ReadEvent::Error(err) => on_error(id, ClientErrorKind::ReadError, &Json::Str(err)),
        ReadEvent::Eof => {}
    }
}

fn dispatch(id: ClientId, incoming: Incoming<Reply>) {
    match incoming {
        Incoming::Request {
            id: rid,
            method,
            params,
        } => server_request(id, rid, &method, params),
        Incoming::Notification { method, params } => notification(id, &method, params),
        Incoming::Reply {
            id: request_id,
            result,
            callback,
        } => {
            complete_request(id, request_id);
            match callback {
                Reply::Initialize => initialize_reply(id, result),
                Reply::Shutdown => shutdown_reply(id, result),
                Reply::Handler { handler, mut ctx } => {
                    ctx.request_id = Some(request_id);
                    let (err, result) = match &result {
                        Ok(r) => (None, r.as_ref()),
                        Err(e) => (Some(e), None),
                    };
                    if let HandlerOutcome::Failed(msg) = handler(err, result, &ctx) {
                        on_error(
                            id,
                            ClientErrorKind::ServerResultCallbackError,
                            &Json::Str(msg),
                        );
                    }
                }
            }
        }
        Incoming::CancelAck { id: request_id } => complete_request(id, request_id),
        Incoming::Orphan {
            id: request_id,
            message,
        } => {
            on_error(id, ClientErrorKind::NoResultCallbackFound, &message);
            log::error(&[
                (&format!("No callback found for server response id {request_id}")).into(),
            ]);
        }
        Incoming::Invalid { kind, detail } => {
            if detail.get("id").is_some_and(Json::is_null) {
                log::warn(&[
                    "Server sent response with null id".into(),
                    detail.get("error").into(),
                ]);
            }
            on_error(id, kind, &detail);
        }
    }
}

/// `Client:_notification`.
fn notification(id: ClientId, method: &str, params: Option<Json>) {
    log::trace(&["notification".into(), method.into(), params.as_ref().into()]);
    let Some(handler) = resolve_handler(id, method) else {
        return;
    };
    let ctx = HandlerContext {
        method: method.to_string(),
        client_id: id,
        request_id: None,
        bufnr: None,
        params: None,
        version: None,
    };
    if let HandlerOutcome::Failed(msg) = handler(None, params.as_ref(), &ctx) {
        on_error(
            id,
            ClientErrorKind::NotificationHandlerError,
            &Json::Str(msg),
        );
    }
}

/// `rpc.lua` schedules each server request before running its handler.
fn server_request(id: ClientId, request_id: RequestId, method: &str, params: Option<Json>) {
    let method = method.to_string();
    editor().schedule(Box::new(move || {
        run_server_request(id, request_id, &method, params);
    }));
}

/// `Client:_server_request` plus `rpc.lua`'s response rules.
fn run_server_request(id: ClientId, request_id: RequestId, method: &str, params: Option<Json>) {
    log::trace(&[
        "server_request".into(),
        method.into(),
        params.as_ref().into(),
    ]);
    let handler = resolve_handler(id, method);
    if handler.is_some() {
        log::trace(&["server_request: found handler for".into(), method.into()]);
    } else {
        log::warn(&["server_request: no handler found for".into(), method.into()]);
    }
    let builtin = handler.is_none();
    let mut outcome = match handler {
        Some(handler) => {
            let ctx = HandlerContext {
                method: method.to_string(),
                client_id: id,
                request_id: None,
                bufnr: None,
                params: None,
                version: None,
            };
            handler(None, params.as_ref(), &ctx)
        }
        None => with_client(id, |c| c.builtin_server_request(method, params.as_ref()))
            .flatten()
            .unwrap_or_else(|| HandlerOutcome::Error(ResponseError::new(METHOD_NOT_FOUND, None))),
    };
    if builtin
        && method == "client/registerCapability"
        && matches!(outcome, HandlerOutcome::Result(_))
        && let Err(err) = crate::runtime_rs::lsp::diagnostics::on_registration(id, params.as_ref())
    {
        outcome = HandlerOutcome::Failed(err);
    }
    let response = match outcome {
        HandlerOutcome::Result(value) => Ok(value),
        HandlerOutcome::Error(err)
            if crate::runtime_rs::lsp::rpc::error_code_name(err.code).is_some() =>
        {
            Err(err)
        }
        HandlerOutcome::Error(_) => {
            editor().echo_err(
                "Errors must use protocol.ErrorCodes. Use rpc_response_error to help format errors.",
            );
            return;
        }
        HandlerOutcome::Nothing => {
            editor().echo_err(&format!(
                "method \"{method}\": either a result or an error must be sent to the server in response"
            ));
            return;
        }
        HandlerOutcome::SelectMessageAction { message, actions } => {
            use std::cell::Cell;
            let sent = Rc::new(Cell::new(false));
            let callback_sent = sent.clone();
            let callback_id = request_id.clone();
            let callback = Box::new(move |choice: Option<(Object, usize)>| {
                callback_sent.set(true);
                let reply = choice.map_or(Ok(Json::Null), |(item, _)| {
                    crate::runtime_rs::lsp::convert::object_to_json(&item)
                        .map_err(|err| ResponseError::new(INTERNAL_ERROR, Some(err)))
                });
                with_client(id, |client| client.send_response(callback_id, reply));
            });
            let selected = crate::runtime_rs::lsp::handlers::select_message_action(
                &message, &actions, callback,
            );
            match selected {
                Err(err) if !sent.get() => Err(ResponseError::new(INTERNAL_ERROR, Some(err))),
                _ => return,
            }
        }
        HandlerOutcome::Failed(msg) | HandlerOutcome::Unencodable(msg) => {
            on_error(
                id,
                ClientErrorKind::ServerRequestHandlerError,
                &Json::Str(msg.clone()),
            );
            Err(ResponseError::new(INTERNAL_ERROR, Some(msg)))
        }
    };
    with_client(id, |c| c.send_response(request_id, response));
}

/// `Client:write_error`.
pub fn write_error(id: ClientId, kind: ClientErrorKind, err: &Json) {
    let Some(name) = with_client(id, |c| c.name.clone()) else {
        return;
    };
    let prefix = format!("LSP[{name}]");
    let entry = Json::Object(vec![
        ("code".into(), Json::Str(kind.name().to_string())),
        ("err".into(), err.clone()),
    ]);
    log::error(&[(&prefix).into(), "on_error".into(), (&entry).into()]);
    editor().echo_err(&format!(
        "{prefix}: Error {}: {}",
        kind.name(),
        inspect(err, "\n", "  ")
    ));
}

/// `Client:_on_error`.
pub fn on_error(id: ClientId, kind: ClientErrorKind, err: &Json) {
    write_error(id, kind, err);
    let Some((name, cb)) = with_client(id, |c| (c.name.clone(), c.config.on_error.clone())) else {
        return;
    };
    if let Some(cb) = cb
        && let Err(user_err) = cb(kind, err)
    {
        let entry = Json::Object(vec![("err".into(), Json::Str(user_err.clone()))]);
        log::error(&[
            (&format!("LSP[{name}]")).into(),
            "user on_error failed".into(),
            (&entry).into(),
        ]);
        editor().echo_err(&format!("LSP[{name}] user on_error failed: {user_err}"));
    }
}

/// The server process exited (`Client:_on_exit`). Call at a safe point.
pub fn on_exit(id: ClientId, code: i64, signal: i32) {
    let Some((callbacks, name)) = with_client(id, |c| {
        c.shutdown_timer = None;
        (c.config.on_exit.clone().unwrap_or_default(), c.name.clone())
    }) else {
        return;
    };
    let ed = editor();
    ed.schedule(Box::new(move || {
        let bufs: Vec<Bufnr> =
            with_client(id, |c| c.attached_buffers.keys().copied().collect()).unwrap_or_default();
        for buf in bufs {
            on_detach(id, buf);
        }
        editor().schedule(Box::new(move || {
            // Upstream resets with the removed client object; its group is
            // read from the client, so reset first.
            crate::runtime_rs::lsp::changetracking::reset(id);
            with(|s| s.clients.remove(&id));
            if code != 0 || (signal != 0 && signal != 15) {
                let ed = editor();
                let msg = format!(
                    "Client {name} quit with exit code {code} and signal {signal}. Check log for errors: {}",
                    super::super::log::get_filename()
                );
                ed.notify(&msg, Some(LogLevel::Warn));
            }
        }));
    }));
    for cb in callbacks {
        if let Err(err) = cb(code, signal, id) {
            write_error(id, ClientErrorKind::OnExitCallbackError, &Json::Str(err));
        }
    }
}
