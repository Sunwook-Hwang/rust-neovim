//! Request dispatch, cancellation and command execution.

use super::*;

// ---------------------------------------------------------------- requests

fn fire_lsp_request(id: ClientId, request_id: i64, kind: &str, info: &RequestInfo) {
    let ed = editor();
    let buf = ed.buf_is_valid(info.bufnr).then_some(info.bufnr);
    let request = Json::Object(vec![
        ("type".into(), Json::Str(kind.to_string())),
        ("bufnr".into(), Json::Int(i64::from(info.bufnr.0))),
        ("method".into(), Json::Str(info.method.clone())),
    ]);
    let data = Json::Object(vec![
        ("client_id".into(), Json::Int(i64::from(id.0))),
        ("request_id".into(), Json::Int(request_id)),
        ("request".into(), request),
    ]);
    ed.exec_autocmds("LspRequest", buf, data);
}

/// A replacement `client.request` (FLASH assigns `client.request = wrapped`).
pub(crate) type RequestOverride = Rc<
    dyn Fn(
        ClientId,
        &str,
        Option<Json>,
        Option<Handler>,
        Option<Bufnr>,
    ) -> Result<Option<i64>, String>,
>;
/// A replacement `client.cancel_request`.
pub(crate) type CancelOverride = Rc<dyn Fn(ClientId, i64) -> bool>;

/// Installs (or clears) the `client.request` / `client.cancel_request`
/// replacements. Every internal caller goes through [`request`] and
/// [`cancel_request`], so the override sees them too.
pub(crate) fn set_request_overrides(
    id: ClientId,
    request: Option<RequestOverride>,
    cancel: Option<CancelOverride>,
) {
    with_client(id, |c| {
        c.request_override = request;
        c.cancel_override = cancel;
    });
}

/// `{ err, result }` of `Client:request_sync`.
#[derive(Clone, Debug)]
pub(crate) struct SyncResult {
    pub(crate) err: Option<ResponseError>,
    pub(crate) result: Option<Json>,
}

/// `Client:request_sync(method, params, timeout_ms, bufnr)`. `Ok(None)` when
/// the request could not be sent; `Err(reason)` on timeout / interrupt / error.
pub(crate) fn request_sync(
    id: ClientId,
    method: &str,
    params: Option<Json>,
    timeout_ms: u64,
    bufnr: Option<Bufnr>,
) -> Result<Option<SyncResult>, String> {
    let slot: Rc<RefCell<Option<SyncResult>>> = Rc::new(RefCell::new(None));
    let sink = slot.clone();
    let handler: Handler = Rc::new(move |err, result, _ctx| {
        *sink.borrow_mut() = Some(SyncResult {
            err: err.cloned(),
            result: result.cloned(),
        });
        HandlerOutcome::Nothing
    });
    let request_id = match request(id, method, params, Some(handler), bufnr) {
        Ok(Some(rid)) => Some(rid),
        Ok(None) => return Ok(None),
        Err(e) => return Err(e),
    };
    let waited = editor().wait(timeout_ms, 10, &mut || slot.borrow().is_some());
    match waited {
        Ok(true) => Ok(slot.borrow_mut().take()),
        Ok(false) | Err(_) => {
            if let Some(rid) = request_id {
                cancel_request(id, rid);
            }
            Err(match waited {
                Err(-2) => "interrupted",
                Err(-3) => "error",
                _ => "timeout",
            }
            .to_string())
        }
    }
}

/// `vim.lsp.commands[name] = f` (or `nil`).
pub(crate) fn set_command(name: &str, f: Option<Command>) {
    with(|s| match f {
        Some(f) => s.commands.insert(name.to_string(), f),
        None => s.commands.remove(name),
    });
}

/// `vim.notify(msg, level)` through the installed editor.
pub(crate) fn notify_editor(msg: &str, level: Option<LogLevel>) {
    editor().notify(msg, level);
}

/// `Client:_provider_foreach(method, fn)`: the values `fn` receives.
pub(crate) fn provider_foreach(id: ClientId, method: &str, bufnr: Option<Bufnr>) -> Vec<Json> {
    let buf = bufnr.unwrap_or_else(|| editor().current_buf());
    let doc = buf_doc(id, buf);
    with_client(id, |c| c.provider_foreach(method, &doc)).unwrap_or_default()
}

/// `Client:exec_cmd(cmd, context, handler)`. `Err` carries a command
/// function's error, which upstream raises to the caller.
pub(crate) fn exec_cmd(
    id: ClientId,
    cmd: &Json,
    ctx: &HandlerContext,
    handler: Option<Handler>,
) -> Result<(), String> {
    let mut ctx = ctx.clone();
    ctx.bufnr = Some(ctx.bufnr.unwrap_or_else(|| editor().current_buf()));
    ctx.client_id = id;
    let cmdname = cmd
        .get("command")
        .and_then(Json::as_str)
        .unwrap_or_default()
        .to_string();
    let f = with(|s| {
        s.clients
            .get(&id)
            .and_then(|c| c.config.commands.as_ref()?.get(&cmdname).cloned())
            .or_else(|| s.commands.get(&cmdname).cloned())
    });
    if let Some(f) = f {
        return f(cmd, &ctx);
    }
    let Some((name, supported)) = with_client(id, |c| {
        let commands = c
            .server_capabilities
            .get("executeCommandProvider")
            .and_then(|p| p.get("commands"))
            .and_then(Json::as_array)
            .unwrap_or_default();
        (
            c.name.clone(),
            commands
                .iter()
                .any(|v| v.as_str() == Some(cmdname.as_str())),
        )
    }) else {
        return Ok(());
    };
    if !supported {
        crate::runtime_rs::lsp::util::notify_once(
            &format!(
                "Language server `{name}` does not support command `{cmdname}`. This command may require a client extension."
            ),
            LogLevel::Warn as i64,
        );
        return Ok(());
    }
    let mut params = vec![("command".into(), Json::Str(cmdname))];
    if let Some(args) = cmd.get("arguments") {
        params.push(("arguments".into(), args.clone()));
    }
    request(
        id,
        "workspace/executeCommand",
        Some(Json::Object(params)),
        handler,
        ctx.bufnr,
    )
    .map(|_| ())
}

/// `client:request(...)`: the override when one is set, else [`request_raw`].
pub(crate) fn request(
    id: ClientId,
    method: &str,
    params: Option<Json>,
    handler: Option<Handler>,
    bufnr: Option<Bufnr>,
) -> Result<Option<i64>, String> {
    match with_client(id, |c| c.request_override.clone()).flatten() {
        Some(f) => f(id, method, params, handler, bufnr),
        None => request_raw(id, method, params, handler, bufnr),
    }
}

/// `client:cancel_request(id)`: the override when one is set, else [`cancel_request_raw`].
pub(crate) fn cancel_request(id: ClientId, request_id: i64) -> bool {
    match with_client(id, |c| c.cancel_override.clone()).flatten() {
        Some(f) => f(id, request_id),
        None => cancel_request_raw(id, request_id),
    }
}

/// `Client:request`. `Err` when no handler is given or registered.
pub(crate) fn request_raw(
    id: ClientId,
    method: &str,
    params: Option<Json>,
    handler: Option<Handler>,
    bufnr: Option<Bufnr>,
) -> Result<Option<i64>, String> {
    let name = with_client(id, |c| c.name.clone()).ok_or("client not found")?;
    let handler = match handler.or_else(|| resolve_handler(id, method)) {
        Some(h) => h,
        None => {
            return Err(format!(
                "not found: \"{method}\" request handler for client \"{name}\"."
            ));
        }
    };
    // Pending didChange goes out first so the server sees current text.
    crate::runtime_rs::lsp::changetracking::flush(id, bufnr);
    let buf = bufnr.unwrap_or_else(|| editor().current_buf());
    let version = buf_version(buf);
    let ctx = HandlerContext {
        method: method.to_string(),
        client_id: id,
        request_id: None,
        bufnr: Some(buf),
        params: params.clone(),
        version: Some(version),
    };
    let request_id = with_client(id, |c| {
        c.rpc_request(method, params, Reply::Handler { handler, ctx })
    })
    .flatten();
    if let Some(request_id) = request_id {
        let info = RequestInfo {
            kind: RequestKind::Pending,
            bufnr: buf,
            method: method.to_string(),
        };
        let fresh = with_client(id, |c| {
            c.requests.insert(request_id, info.clone()).is_none()
        });
        if fresh == Some(true) {
            fire_lsp_request(id, request_id, "pending", &info);
        }
    }
    Ok(request_id)
}

/// `Client:notify`.
pub(crate) fn notify(
    id: ClientId,
    method: &str,
    params: Option<Json>,
    bufnr: Option<Bufnr>,
) -> bool {
    notify_shared(id, method, params.map(std::rc::Rc::new), bufnr)
}

/// [`notify`] with params shared between clients and the LspNotify data.
pub(crate) fn notify_shared(
    id: ClientId,
    method: &str,
    params: Option<std::rc::Rc<Json>>,
    bufnr: Option<Bufnr>,
) -> bool {
    if method != "textDocument/didChange" {
        crate::runtime_rs::lsp::changetracking::flush(id, None);
    }
    let active = with_client(id, |c| c.rpc_notify(method, params.as_deref())) == Some(true);
    if active {
        let method = method.to_string();
        editor().schedule(Box::new(move || {
            let fire = with_client(id, |c| {
                !c.is_stopped() && bufnr.is_none_or(|b| c.attached_buffers.contains_key(&b))
            });
            if fire == Some(true) && editor().has_autocmds("LspNotify") {
                let params = params.map_or(Json::Null, std::rc::Rc::unwrap_or_clone);
                let data = Json::Object(vec![
                    ("client_id".into(), Json::Int(i64::from(id.0))),
                    ("method".into(), Json::Str(method)),
                    ("params".into(), params),
                ]);
                crate::runtime_rs::lsp::rpc::count_copy(1);
                editor().exec_autocmds("LspNotify", bufnr, data);
            }
        }));
    }
    active
}

/// `Client:cancel_request`.
pub(crate) fn cancel_request_raw(id: ClientId, request_id: i64) -> bool {
    let info = with_client(id, |c| {
        c.requests.get_mut(&request_id).map(|info| {
            info.kind = RequestKind::Cancel;
            info.clone()
        })
    })
    .flatten();
    if let Some(info) = info {
        fire_lsp_request(id, request_id, RequestKind::Cancel.name(), &info);
    }
    let params = Json::Object(vec![("id".into(), Json::Int(request_id))]);
    with_client(id, |c| c.rpc_notify("$/cancelRequest", Some(&params))) == Some(true)
}

/// The `notify_reply_callback`: the request is no longer pending.
pub(super) fn complete_request(id: ClientId, request_id: i64) {
    if let Some(Some(info)) = with_client(id, |c| c.requests.remove(&request_id)) {
        fire_lsp_request(id, request_id, "complete", &info);
    }
}
