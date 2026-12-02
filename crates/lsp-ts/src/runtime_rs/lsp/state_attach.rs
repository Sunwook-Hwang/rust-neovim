//! Buffer attach/detach (`lsp.lua` `buf_attach`, `Client:on_attach`,
//! `Client:_on_detach`) and the buffer event hooks that drive change tracking.

use super::*;
use crate::runtime_rs::lsp::{
    changetracking, codelens, diagnostics, document_color, handlers, inlay_hint, log,
    semantic_tokens_editor,
};

/// `client:_get_language_id(bufnr)`.
pub fn language_id(id: ClientId, buf: Bufnr) -> String {
    let ed = editor();
    let filetype = ed.filetype(buf);
    match with_client(id, |c| c.config.get_language_id.clone()).flatten() {
        Some(get) => get(buf, &filetype),
        None => filetype,
    }
}

pub fn buf_doc(id: ClientId, buf: Bufnr) -> BufDoc {
    BufDoc {
        language: language_id(id, buf),
        uri: uri_from_bufname(&editor().buf_name(buf)),
    }
}

/// `lsp._buf_get_line_ending`.
pub fn buf_line_ending(buf: Bufnr) -> &'static str {
    editor().line_ending(buf)
}

/// `lsp._buf_get_full_text`.
pub fn buf_full_text(buf: Bufnr) -> String {
    let ed = editor();
    let line_ending = buf_line_ending(buf);
    crate::runtime_rs::lsp::rpc::count_copy(1);
    let mut text = ed.buf_text(buf, line_ending);
    if ed.eol(buf) {
        text.push_str(line_ending);
    }
    text
}

fn text_document_uri(buf: Bufnr) -> Json {
    Json::Object(vec![(
        "textDocument".into(),
        Json::Object(vec![(
            "uri".into(),
            Json::Str(uri_from_bufname(&editor().buf_name(buf))),
        )]),
    )])
}

/// `Client:_text_document_did_open_handler`.
pub fn did_open(id: ClientId, buf: Bufnr) {
    let lang = language_id(id, buf);
    did_open_with_lang(id, buf, &lang);
}

fn did_open_with_lang(id: ClientId, buf: Bufnr, lang: &str) {
    changetracking::init(id, buf);
    if !supports_method(id, "textDocument/didOpen", None) || !editor().buf_is_loaded(buf) {
        return;
    }
    let document = vec![
        ("version".into(), Json::Int(buf_version(buf))),
        (
            "uri".into(),
            Json::Str(uri_from_bufname(&editor().buf_name(buf))),
        ),
        ("languageId".into(), Json::Str(lang.to_owned())),
        ("text".into(), Json::Str(buf_full_text(buf))),
    ];
    let params = Json::Object(vec![("textDocument".into(), Json::Object(document))]);
    notify(id, "textDocument/didOpen", Some(params), Some(buf));
    editor().schedule(Box::new(move || {
        document_color::on_attach(id, buf);
        if editor().buf_is_valid(buf) {
            handlers::diagnostic_show(id, buf);
        }
    }));
}

/// `Client:_text_document_did_close_handler`.
pub fn did_close(id: ClientId, buf: Bufnr) {
    if !supports_method(id, "textDocument/didClose", None) {
        return;
    }
    notify(
        id,
        "textDocument/didClose",
        Some(text_document_uri(buf)),
        Some(buf),
    );
}

fn client_data(id: ClientId) -> Json {
    Json::Object(vec![("client_id".into(), Json::Int(i64::from(id.0)))])
}

const STEEL_TAGFUNC: &str = "v:steel.rvim_lsp_tagfunc";
const STEEL_OMNIFUNC: &str = "v:steel.rvim_lsp_omnifunc";
const STEEL_FORMATEXPR: &str = "v:steel.rvim_lsp_formatexpr()";

/// `lsp._set_defaults(client, bufnr)` in `lsp.lua`.
fn set_defaults(id: ClientId, buf: Bufnr) {
    let ed = editor();
    if supports_method(id, "textDocument/definition", Some(buf))
        && ed.buf_option_is_empty_or_default(buf, "tagfunc")
    {
        ed.set_buf_option_str(buf, "tagfunc", STEEL_TAGFUNC);
    }
    if supports_method(id, "textDocument/completion", Some(buf))
        && ed.buf_option_is_empty_or_default(buf, "omnifunc")
    {
        ed.set_buf_option_str(buf, "omnifunc", STEEL_OMNIFUNC);
    }
    if supports_method(id, "textDocument/rangeFormatting", Some(buf))
        && ed.buf_option_is_empty_or_default(buf, "formatprg")
        && ed.buf_option_is_empty_or_default(buf, "formatexpr")
    {
        ed.set_buf_option_str(buf, "formatexpr", STEEL_FORMATEXPR);
    }
    if supports_method(id, "textDocument/diagnostic", Some(buf))
        && let Err(err) = diagnostics::enable(buf)
    {
        ed.echo_err(&err);
    }
    let mut keymaps: Vec<(&str, &str, &str, &str)> = Vec::with_capacity(8);
    if supports_method(id, "textDocument/hover", Some(buf))
        && ed.buf_option_is_empty_or_default(buf, "keywordprg")
    {
        keymaps.push((
            "n",
            "K",
            "<Cmd>steel (require \"rvim/lsp\") (lsp-buf-hover)<CR>",
            "vim.lsp.buf.hover()",
        ));
    }
    // Route Neovim v0.12 default gr*/gO LSP keymaps on Steel-attached buffers to the native client.
    keymaps.extend_from_slice(&[
        (
            "n",
            "grn",
            "<Cmd>steel (require \"rvim/lsp\") (lsp-buf-rename)<CR>",
            "vim.lsp.buf.rename()",
        ),
        (
            "n",
            "gra",
            "<Cmd>steel (require \"rvim/lsp\") (lsp-buf-code-action)<CR>",
            "vim.lsp.buf.code_action()",
        ),
        (
            "x",
            "gra",
            "<Cmd>steel (require \"rvim/lsp\") (lsp-buf-code-action)<CR>",
            "vim.lsp.buf.code_action()",
        ),
        (
            "n",
            "grr",
            "<Cmd>steel (require \"rvim/lsp\") (lsp-buf-references)<CR>",
            "vim.lsp.buf.references()",
        ),
        (
            "n",
            "gri",
            "<Cmd>steel (require \"rvim/lsp\") (lsp-buf-implementation)<CR>",
            "vim.lsp.buf.implementation()",
        ),
        (
            "n",
            "grt",
            "<Cmd>steel (require \"rvim/lsp\") (lsp-buf-type-definition)<CR>",
            "vim.lsp.buf.type_definition()",
        ),
        (
            "n",
            "gO",
            "<Cmd>steel (require \"rvim/lsp\") (lsp-buf-document-symbol)<CR>",
            "vim.lsp.buf.document_symbol()",
        ),
    ]);
    ed.set_buf_keymaps_if_unmapped(buf, &keymaps);
}

/// `Client:on_attach`.
pub fn client_on_attach(id: ClientId, buf: Bufnr) {
    let lang = language_id(id, buf);
    did_open_with_lang(id, buf, &lang);
    set_defaults(id, buf);
    editor().exec_autocmds("LspAttach", Some(buf), client_data(id));
    let callbacks = with_client(id, |c| c.config.on_attach.clone().unwrap_or_default());
    for cb in callbacks.unwrap_or_default() {
        if let Err(err) = cb(id, buf) {
            write_error(id, ClientErrorKind::OnAttachError, &Json::Str(err));
        }
    }
    with_client(id, |c| c.attached_buffers.insert(buf, lang));
    #[cfg(not(test))] // The editor integration test supplies the native redraw provider.
    editor().schedule(Box::new(move || {
        if editor().buf_is_valid(buf)
            && let Err(err) = semantic_tokens_editor::attach(id, buf)
        {
            editor().echo_err(&err);
        }
        if editor().buf_is_valid(buf)
            && let Err(err) = codelens::on_client_attach(id, buf)
        {
            editor().echo_err(&err);
        }
    }));
}

/// `Client:_on_detach`.
pub fn on_detach(id: ClientId, buf: Bufnr) {
    let attached = with_client(id, |c| c.attached_buffers.contains_key(&buf)) == Some(true);
    if attached && editor().buf_is_valid(buf) {
        editor().exec_autocmds("LspDetach", Some(buf), client_data(id));
    }
    if let Err(err) = crate::runtime_rs::lsp::completion_editor::detach(id, buf) {
        editor().echo_err(&err);
    }
    semantic_tokens_editor::detach(id, buf);
    inlay_hint::on_detach(id, buf);
    codelens::on_detach(id, buf);
    document_color::on_detach(id, buf);
    changetracking::reset_buf(id, buf);
    did_close(id, buf);
    with_client(id, |c| c.attached_buffers.remove(&buf));
    if editor().buf_is_valid(buf) {
        let remaining = get_clients(&ClientFilter {
            bufnr: Some(buf),
            ..Default::default()
        });
        let clear_if = |opt: &str, expected: &str, method: &str| {
            let still_supported = remaining
                .iter()
                .any(|&cid| supports_method(cid, method, Some(buf)));
            if !still_supported
                && let Ok(crate::script::Object::Str(cur)) =
                    crate::runtime_rs::lsp::api::buf_option(i64::from(buf.0), opt)
                && cur == expected
            {
                editor().set_buf_option_str(buf, opt, "");
            }
        };
        clear_if("tagfunc", STEEL_TAGFUNC, "textDocument/definition");
        clear_if("omnifunc", STEEL_OMNIFUNC, "textDocument/completion");
        clear_if(
            "formatexpr",
            STEEL_FORMATEXPR,
            "textDocument/rangeFormatting",
        );
    }
    handlers::diagnostic_reset(id, buf);
}

/// `buf_attach(bufnr)` in `lsp.lua`: once per buffer, the willSave/didSave
/// autocmds and the `nvim_buf_attach` listener.
fn buf_attach(buf: Bufnr) {
    if !with(|s| s.listened.insert(buf)) {
        return;
    }
    editor().attach_buffer(buf);
}

/// `BufWritePre` of `nvim.lsp.b_<buf>_save`.
pub fn on_buf_write_pre(buf: Bufnr) {
    let params = Json::Object(vec![
        (
            "textDocument".into(),
            Json::Object(vec![(
                "uri".into(),
                // `uri` is captured when the autocmd is created upstream.
                Json::Str(with(|s| s.listened_uri.get(&buf).cloned()).unwrap_or_default()),
            )]),
        ),
        ("reason".into(), Json::Int(1)),
    ]);
    for id in get_clients(&ClientFilter {
        bufnr: Some(buf),
        ..Default::default()
    }) {
        if supports_method(id, "textDocument/willSave", None) {
            notify(id, "textDocument/willSave", Some(params.clone()), Some(buf));
        }
        if supports_method(id, "textDocument/willSaveWaitUntil", None) {
            match request_sync(
                id,
                "textDocument/willSaveWaitUntil",
                Some(params.clone()),
                1000,
                Some(buf),
            ) {
                Ok(Some(response)) if response.result.is_some() => {
                    handlers::apply_text_edits(id, response.result.as_ref(), buf);
                }
                Ok(_) => {}
                Err(err) => log::error(&[(&super::super::inspect::inspect_str(&err)).into()]),
            }
        }
    }
}

/// `BufWritePost` of `nvim.lsp.b_<buf>_save`.
pub fn on_buf_write_post(buf: Bufnr) {
    changetracking::send_did_save(buf);
}

/// `on_lines` of the buffer listener. Returns true to detach.
pub fn on_lines(buf: Bufnr, changedtick: i64, first: i64, last: i64, new_last: i64) -> bool {
    let filter = ClientFilter {
        bufnr: Some(buf),
        ..Default::default()
    };
    if get_clients(&filter).is_empty() {
        return get_clients(&ClientFilter {
            uninitialized: true,
            ..filter
        })
        .is_empty();
    }
    set_buf_version(buf, changedtick);
    let idx = |n: i64| usize::try_from(n).unwrap_or(0);
    changetracking::send_buf_changes(buf, idx(first), idx(last), idx(new_last));
    false
}

/// `on_reload` of the buffer listener.
pub fn on_reload(buf: Bufnr) {
    let clients = get_clients(&ClientFilter {
        bufnr: Some(buf),
        ..Default::default()
    });
    let uri = with(|s| s.listened_uri.get(&buf).cloned()).unwrap_or_default();
    let params = Json::Object(vec![(
        "textDocument".into(),
        Json::Object(vec![("uri".into(), Json::Str(uri))]),
    )]);
    for &id in &clients {
        changetracking::reset_buf(id, buf);
        if supports_method(id, "textDocument/didClose", None) {
            notify(id, "textDocument/didClose", Some(params.clone()), Some(buf));
        }
    }
    for id in clients {
        did_open(id, buf);
    }
}

/// `on_detach` of the buffer listener.
pub fn on_buf_detach(buf: Bufnr) {
    for id in get_clients(&ClientFilter {
        bufnr: Some(buf),
        uninitialized: true,
        ..Default::default()
    }) {
        on_detach(id, buf);
    }
    with(|s| {
        s.listened.remove(&buf);
        s.listened_uri.remove(&buf);
        s.buf_versions.remove(&buf);
    });
}

/// `vim.lsp.buf_attach_client`.
pub fn buf_attach_client(buf: Bufnr, id: ClientId) -> bool {
    if !editor().buf_is_loaded(buf) {
        log::warn(&[(&format!(
            "buf_attach_client called on unloaded buffer (id: {}): ",
            buf.0
        ))
            .into()]);
        return false;
    }
    if with_client(id, |_| ()).is_none() {
        return false;
    }
    if !with(|s| s.listened.contains(&buf)) {
        let uri = uri_from_bufname(&editor().buf_name(buf));
        with(|s| s.listened_uri.insert(buf, uri));
    }
    buf_attach(buf);
    if with_client(id, |c| c.attached_buffers.contains_key(&buf)) == Some(true) {
        return true;
    }
    let lang = language_id(id, buf);
    let initialized = with_client(id, |c| {
        c.attached_buffers.insert(buf, lang);
        c.initialized
    });
    if initialized == Some(true) {
        client_on_attach(id, buf);
    }
    true
}

/// `vim.lsp.buf_detach_client`.
pub fn buf_detach_client(buf: Bufnr, id: ClientId) {
    if with_client(id, |c| c.attached_buffers.contains_key(&buf)) == Some(true) {
        on_detach(id, buf);
    } else {
        editor().notify(
            &format!(
                "Buffer (id: {}) is not attached to client (id: {}). Cannot detach.",
                buf.0, id.0
            ),
            None,
        );
    }
}

/// `vim.lsp.buf_is_attached`.
pub fn buf_is_attached(buf: Bufnr, id: ClientId) -> bool {
    !get_clients(&ClientFilter {
        id: Some(id),
        bufnr: Some(buf),
        uninitialized: true,
        ..Default::default()
    })
    .is_empty()
}

/// The `nvim.lsp.enable` FileType callback (`lsp_enable_callback`).
pub fn on_filetype(buf: Bufnr) {
    let ed = editor();
    let buftype = ed.buftype(buf);
    if !buftype.is_empty() && buftype != "help" {
        return;
    }
    let attached = get_clients(&ClientFilter {
        bufnr: Some(buf),
        uninitialized: true,
        ..Default::default()
    });
    for id in attached {
        let Some(name) = with_client(id, |c| c.name.clone()) else {
            continue;
        };
        if !is_enabled(&name) {
            continue;
        }
        let Ok(Some(config)) = resolved_config(&name) else {
            continue;
        };
        if can_start(buf, &config) {
            let new_lang = language_id(id, buf);
            let old_lang = with_client(id, |c| c.attached_buffers.get(&buf).cloned()).flatten();
            if let Some(old_lang) = old_lang
                && old_lang != new_lang
            {
                did_close(id, buf);
                with_client(id, |c| c.attached_buffers.insert(buf, new_lang));
                did_open(id, buf);
            }
        } else {
            buf_detach_client(buf, id);
        }
    }
    let names: Vec<String> = with(|s| s.enabled.iter().cloned().collect());
    for name in names {
        let Ok(Some(config)) = resolved_config(&name) else {
            continue;
        };
        if can_start(buf, &config) {
            let opts = StartOpts {
                bufnr: Some(buf),
                reuse_client: config.reuse_client.clone(),
                root_markers: config.root_markers.clone(),
                ..Default::default()
            };
            if let Some(RootDir::Fn(resolve)) = config.root_dir.clone() {
                let ed = ed.clone();
                let on_dir = Rc::new(move |root: Option<String>| {
                    let mut config = config.clone();
                    config.root_dir = root.map(RootDir::Path);
                    let opts = opts.clone();
                    ed.schedule(Box::new(move || {
                        start(&config, &opts);
                    }));
                });
                if let Err(err) = resolve(buf, on_dir) {
                    editor().echo_err(&err);
                }
            } else {
                start(&config, &opts);
            }
        }
    }
}

/// `vim.lsp.util.buf_versions[buf] = changedtick` (set by change tracking).
pub fn set_buf_version(buf: Bufnr, version: i64) {
    with(|s| s.buf_versions.insert(buf, version));
}
