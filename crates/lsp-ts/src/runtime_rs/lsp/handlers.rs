//! Handlers for server requests, notifications and client responses.

use std::rc::Rc;

use super::client::{Handler, HandlerContext, HandlerOutcome};
use super::json::Json;
use super::rpc::ResponseError;
use super::state::{self, Bufnr, LogLevel};
use super::{ClientId, api, apply, diagnostics, log, util};
use crate::script::Object;

pub fn default_handler(method: &str) -> Option<Handler> {
    type Run = fn(Option<&ResponseError>, Option<&Json>, &HandlerContext) -> HandlerOutcome;
    let run: Run = match method {
        "$/progress" => |_, params, ctx| progress(params, ctx, false),
        "window/workDoneProgress/create" => |_, params, ctx| progress(params, ctx, true),
        "window/showMessage" | "window/logMessage" => |_, params, ctx| message(params, ctx),
        "window/showMessageRequest" => |_, params, ctx| message_request(params, ctx),
        "workspace/applyEdit" => |_, params, ctx| apply_edit(params, ctx),
        "window/showDocument" => |_, params, ctx| show_document(params, ctx),
        "workspace/executeCommand" => |_, _, _| HandlerOutcome::Nothing,
        "textDocument/publishDiagnostics" => |_, params, ctx| diagnostics::on_publish(params, ctx),
        "textDocument/diagnostic" => diagnostics::on_diagnostic,
        "workspace/diagnostic/refresh" => |err, _, ctx| diagnostics::on_refresh(err, ctx),
        "workspace/codeLens/refresh" => |err, _, ctx| {
            if err.is_none() {
                super::codelens::on_refresh(ctx.client_id);
            }
            HandlerOutcome::Result(Json::Null)
        },
        "workspace/inlayHint/refresh" => |err, _, ctx| {
            if err.is_none() {
                super::inlay_hint::on_refresh(ctx.client_id);
            }
            HandlerOutcome::Result(Json::Null)
        },
        "workspace/semanticTokens/refresh" => {
            |err, _, ctx| super::semantic_tokens_editor::refresh(err, ctx)
        }
        "textDocument/hover" => |_, result, ctx| match super::buf::show_hover_result(
            result,
            ctx.bufnr,
            super::float::PreviewOpts::default(),
            false,
        ) {
            Ok(()) => HandlerOutcome::Nothing,
            Err(err) => HandlerOutcome::Failed(err),
        },
        _ => return None,
    };
    Some(Rc::new(move |err, result, ctx| {
        if log::enabled(LogLevel::Trace) {
            let ctx_value = super::convert::object_to_json(&super::buf::ctx_to_object(ctx))
                .expect("LSP handler context contains only JSON values");
            let mut entry = vec![(
                "ctx".into(),
                Json::Str(super::inspect::inspect(&ctx_value, "\n", "  ")),
            )];
            if let Some(err) = err {
                entry.push(("err".into(), err.to_json()));
            }
            if let Some(result) = result {
                entry.push(("result".into(), result.clone()));
            }
            log::trace(&[
                "default_handler".into(),
                ctx.method.as_str().into(),
                (&Json::Object(entry)).into(),
            ]);
        }
        if let Some(err) = err
            && err.code != -32802
        {
            if err.code != -32801 {
                let name = state::with_client_ref(ctx.client_id, |c| c.name.clone())
                    .unwrap_or_else(|| format!("client_id={}", ctx.client_id.0));
                err_message(&format!("{name}: {}: {}", err.code, err.message));
            }
            return HandlerOutcome::Nothing;
        }
        run(err, result, ctx)
    }))
}

fn err_message(message: &str) {
    let ed = state::editor();
    ed.notify(message, Some(LogLevel::Error));
    ed.redraw();
}

fn message(params: Option<&Json>, ctx: &HandlerContext) -> HandlerOutcome {
    let Some(params) = params else {
        return HandlerOutcome::Failed("missing message parameters".into());
    };
    let msg = params
        .get("message")
        .and_then(Json::as_str)
        .unwrap_or_default();
    let level = params.get("type").and_then(Json::as_i64);
    let name = state::with_client_ref(ctx.client_id, |c| c.name.clone()).unwrap_or_else(|| {
        let name = format!("id={}", ctx.client_id.0);
        err_message(&format!(
            "LSP[{name}] client has shut down after sending {msg}"
        ));
        name
    });
    if ctx.method == "window/logMessage" {
        let level = match level {
            Some(1) => LogLevel::Error,
            Some(2) => LogLevel::Warn,
            Some(3 | 4) => LogLevel::Info,
            _ => LogLevel::Debug,
        };
        log::log(level, &[msg.into()]);
    } else {
        state::notify_editor(
            &format!("LSP[{name}] {msg}"),
            Some(log::from_lsp_level(level)),
        );
    }
    HandlerOutcome::Result(params.clone())
}

fn message_request(params: Option<&Json>, ctx: &HandlerContext) -> HandlerOutcome {
    let Some(params) = params else {
        return HandlerOutcome::Failed("missing message parameters".into());
    };
    let actions = params
        .get("actions")
        .and_then(Json::as_array)
        .unwrap_or_default();
    if actions.is_empty() {
        message(Some(params), ctx);
        return HandlerOutcome::Result(Json::Null);
    }
    let message = params
        .get("message")
        .and_then(Json::as_str)
        .unwrap_or_default()
        .to_owned();
    HandlerOutcome::SelectMessageAction {
        message,
        actions: actions.to_vec(),
    }
}

pub(super) fn select_message_action(
    message: &str,
    actions: &[Json],
    on_choice: state::Choose,
) -> Result<(), String> {
    use super::convert::{field, json_to_object};
    let format = Rc::new(|item: &Object| match field(item, "title") {
        Some(Object::Str(title)) => title.replace("\r\n", "\\r\\n").replace('\n', "\\n"),
        _ => String::new(),
    });
    let items = actions.iter().map(json_to_object).collect();
    state::editor().select(
        items,
        &format!("{message}: "),
        "lsp_message",
        format,
        on_choice,
    )
}

fn progress(params: Option<&Json>, ctx: &HandlerContext, create: bool) -> HandlerOutcome {
    let Some(params) = params else {
        return HandlerOutcome::Failed("missing progress parameters".into());
    };
    let Some((params, kind)) = state::record_progress(ctx.client_id, params.clone(), create) else {
        err_message(&format!(
            "LSP[id={}] client has shut down during progress update",
            ctx.client_id.0
        ));
        return HandlerOutcome::Result(Json::Null);
    };
    if create {
        return HandlerOutcome::Result(Json::Null);
    }
    state::editor().exec_autocmds_pattern(
        "LspProgress",
        kind.as_deref(),
        Json::Object(vec![
            ("client_id".into(), Json::Int(ctx.client_id.0.into())),
            ("params".into(), params),
        ]),
    );
    HandlerOutcome::Nothing
}

fn apply_edit(params: Option<&Json>, ctx: &HandlerContext) -> HandlerOutcome {
    let Some(params) = params else {
        return HandlerOutcome::Failed("workspace/applyEdit must be called with `ApplyWorkspaceEditParams`. Server is violating the specification".into());
    };
    let Some(enc) = state::with_client_ref(ctx.client_id, |c| c.offset_encoding) else {
        return HandlerOutcome::Failed("assertion failed!".into());
    };
    if let Some(label) = params.get("label").and_then(Json::as_str) {
        let _ = api::call(
            "nvim_echo",
            &[
                Object::Array(vec![Object::Array(vec![Object::Str(format!(
                    "Workspace edit\t{label}"
                ))])]),
                Object::Bool(true),
                Object::Dict(vec![]),
            ],
        );
    }
    let result = apply::apply_workspace_edit(params.get("edit").unwrap_or(&Json::Null), Some(enc));
    let mut reply = vec![("applied".into(), Json::Bool(result.is_ok()))];
    if let Err(reason) = result {
        reply.push(("failureReason".into(), Json::Str(reason)));
    }
    HandlerOutcome::Result(Json::Object(reply))
}

fn show_document(params: Option<&Json>, ctx: &HandlerContext) -> HandlerOutcome {
    let Some(params) = params else {
        return HandlerOutcome::Failed("missing showDocument parameters".into());
    };
    if params.get("external") == Some(&Json::Bool(true)) {
        let Some(uri) = params.get("uri").and_then(Json::as_str) else {
            return HandlerOutcome::Failed("missing showDocument URI".into());
        };
        let result = state::editor().open_external(uri);
        let mut reply = vec![("success".into(), Json::Bool(result.is_ok()))];
        if let Err(message) = result {
            let mut err = vec![("code".into(), Json::Int(-32001))];
            if let Some(message) = message {
                err.push(("message".into(), Json::Str(message)));
            }
            reply.push(("error".into(), Json::Object(err)));
        }
        return HandlerOutcome::Result(Json::Object(reply));
    }
    let Some(enc) = state::with_client_ref(ctx.client_id, |c| c.offset_encoding) else {
        err_message(&format!(
            "LSP[id={}] client has shut down after sending {}",
            ctx.client_id.0, ctx.method
        ));
        return HandlerOutcome::Result(Json::Null);
    };
    let mut location = vec![];
    if let Some(uri) = params.get("uri") {
        location.push(("uri".into(), uri.clone()));
    }
    if let Some(range) = params.get("selection") {
        location.push(("range".into(), range.clone()));
    }
    let focus = params
        .get("takeFocus")
        .map(|value| super::protocol::truthy(Some(value)));
    match util::show_document(&Json::Object(location), Some(enc), true, focus) {
        Ok(success) => {
            HandlerOutcome::Result(Json::Object(vec![("success".into(), Json::Bool(success))]))
        }
        Err(err) => HandlerOutcome::Failed(err),
    }
}

pub(crate) fn apply_text_edits(id: ClientId, edits: Option<&Json>, buf: Bufnr) {
    if let Some(items) = edits.and_then(Json::as_array)
        && let Some(enc) = state::with_client_ref(id, |c| c.offset_encoding)
        && let Err(err) = apply::apply_text_edits(items, buf.0.into(), enc, None)
    {
        err_message(&err);
    }
}

pub(crate) use diagnostics::{diagnostic_namespace, diagnostic_reset, diagnostic_show};
