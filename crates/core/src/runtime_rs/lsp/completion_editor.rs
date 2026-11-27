//! Request and display LSP completion in the current insert session.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::api::autocmd::{AutocmdOptions, create_autocmd};
use crate::script::native::{NativeEvent, NativeResult, register};
use crate::script::{Object, ScriptFn};

use super::client::{Handler, HandlerContext, HandlerOutcome};
use super::completion::{CompleteItem, MatchOptions, convert_results, lua_sort};
use super::json::Json;
use super::protocol::{tbl_get, truthy};
use super::rpc::ResponseError;
use super::state::{self, Bufnr, CancelTimer};
use super::{ClientId, api, apply, buf, convert, util};

pub(crate) type ConvertItem = Rc<dyn Fn(&Json) -> Result<Object, String>>;
pub(crate) type CompareItems = Rc<dyn Fn(&Object, &Object) -> Result<bool, String>>;

#[derive(Clone, Default)]
pub(crate) struct CompletionOpts {
    pub(crate) autotrigger: bool,
    pub(crate) convert: Option<ConvertItem>,
    pub(crate) compare: Option<CompareItems>,
}

#[derive(Default)]
struct Buffer {
    options: CompletionOpts,
    group: Option<i64>,
    clients: BTreeMap<ClientId, Vec<String>>,
}

#[derive(Default)]
struct Session {
    incomplete: bool,
    pending: BTreeMap<ClientId, i64>,
    timer: Option<CancelTimer>,
    generation: u64,
}

thread_local! {
    static BUFFERS: RefCell<BTreeMap<Bufnr, Buffer>> = const { RefCell::new(BTreeMap::new()) };
    static SESSION: RefCell<Session> = RefCell::default();
}

fn group_name(buf: Bufnr) -> String {
    format!("nvim.lsp.completion_{}", buf.0)
}

fn trigger_chars(id: ClientId) -> Option<Vec<String>> {
    state::with_client_ref(id, |client| {
        tbl_get(
            &client.server_capabilities,
            &["completionProvider", "triggerCharacters"],
        )
        .and_then(Json::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(Json::as_str)
        .map(str::to_owned)
        .collect()
    })
}

pub(crate) fn extend_triggers(id: ClientId, chars: Vec<String>) -> Result<(), String> {
    state::extend_completion_triggers(id, chars)?;
    let chars = trigger_chars(id).unwrap_or_default();
    BUFFERS.with_borrow_mut(|buffers| {
        for buffer in buffers.values_mut() {
            if let Some(triggers) = buffer.clients.get_mut(&id) {
                triggers.clone_from(&chars);
            }
        }
    });
    Ok(())
}

pub(crate) fn enable(
    enabled: bool,
    id: ClientId,
    buf: Bufnr,
    options: CompletionOpts,
) -> Result<(), String> {
    if !enabled {
        return detach(id, buf);
    }
    let triggers = trigger_chars(id).ok_or("invalid client ID")?;
    let first = BUFFERS.with_borrow(|buffers| !buffers.contains_key(&buf));
    let group = if first {
        let group = api::int_of(
            "nvim_create_augroup",
            &[
                Object::Str(group_name(buf)),
                Object::Dict(vec![("clear".into(), Object::Bool(false))]),
            ],
        )?;
        let mut events = vec!["CompleteDone"];
        if options.autotrigger {
            events.extend(["InsertCharPre", "InsertLeave"]);
        }
        for event in events {
            let callback = register(move |event| {
                if let NativeEvent::Autocmd(event) = event {
                    match event.event.as_str() {
                        "InsertCharPre" => on_insert_char_pre(Bufnr(event.buf)),
                        "InsertLeave" => reset(true),
                        "CompleteDone" => {
                            if let Err(err) = complete_done(Bufnr(event.buf)) {
                                state::editor().echo_err(&err);
                            }
                        }
                        _ => {}
                    }
                }
                NativeResult::Keep
            });
            if let Err(err) = create_autocmd(
                &[event],
                AutocmdOptions {
                    group: Some(Object::Int(group)),
                    buffer: Some(buf.0),
                    ..Default::default()
                },
                ScriptFn::native(callback),
            ) {
                let _ = api::call("nvim_del_augroup_by_id", &[Object::Int(group)]);
                return Err(err);
            }
        }
        Some(group)
    } else {
        None
    };
    BUFFERS.with_borrow_mut(|buffers| {
        let buffer = buffers.entry(buf).or_insert_with(|| Buffer {
            options,
            group,
            ..Default::default()
        });
        buffer.clients.entry(id).or_insert(triggers);
    });
    Ok(())
}

pub(crate) fn detach(id: ClientId, buf: Bufnr) -> Result<(), String> {
    let removed = BUFFERS.with_borrow_mut(|buffers| {
        let buffer = buffers.get_mut(&buf)?;
        buffer.clients.remove(&id);
        if buffer.clients.is_empty() {
            return buffers.remove(&buf).and_then(|buffer| buffer.group);
        }
        None
    });
    if let Some(group) = removed {
        api::call("nvim_del_augroup_by_id", &[Object::Int(group)])?;
    }
    Ok(())
}

fn reset(insert_leave: bool) {
    let (timer, pending) = SESSION.with_borrow_mut(|session| {
        if insert_leave {
            session.incomplete = false;
        }
        session.generation += 1;
        (session.timer.take(), std::mem::take(&mut session.pending))
    });
    if let Some(cancel) = timer {
        cancel();
    }
    buf::cancel_all(&pending);
}

fn pum_visible() -> bool {
    api::call_function("pumvisible", vec![]).is_ok_and(|v| api::int(&v) != 0)
}

fn clients(buf: Bufnr) -> Vec<ClientId> {
    BUFFERS.with_borrow(|buffers| {
        buffers
            .get(&buf)
            .map(|buffer| buffer.clients.keys().copied().collect())
            .unwrap_or_default()
    })
}

fn on_insert_char_pre(buf: Bufnr) {
    let incomplete = SESSION.with_borrow(|session| session.incomplete);
    let (ids, context, delay) = if pum_visible() {
        if !incomplete {
            return;
        }
        (
            clients(buf),
            Json::Object(vec![("triggerKind".into(), Json::Int(3))]),
            0,
        )
    } else {
        let Ok(character) = api::str_of("nvim_get_vvar", &[Object::Str("char".into())]) else {
            return;
        };
        let ids = BUFFERS.with_borrow(|buffers| {
            buffers
                .get(&buf)
                .map(|buffer| {
                    buffer
                        .clients
                        .iter()
                        .filter_map(|(&id, triggers)| triggers.contains(&character).then_some(id))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        });
        (
            ids,
            Json::Object(vec![
                ("triggerKind".into(), Json::Int(2)),
                ("triggerCharacter".into(), Json::Str(character)),
            ]),
            25,
        )
    };
    if let Some(cancel) = SESSION.with_borrow_mut(|session| session.timer.take()) {
        cancel();
    }
    if !ids.is_empty() {
        let timer = state::editor().start_timer(
            delay,
            Box::new(move || {
                if let Err(err) = trigger(buf, ids, context) {
                    state::editor().echo_err(&err);
                }
            }),
        );
        SESSION.with_borrow_mut(|session| session.timer = Some(timer));
    }
}

pub(crate) fn get(opts: Option<&Json>) -> Result<(), String> {
    let buf = state::editor().current_buf();
    let context = opts
        .and_then(|v| v.get("ctx"))
        .cloned()
        .unwrap_or_else(|| Json::Object(vec![("triggerKind".into(), Json::Int(1))]));
    trigger(buf, clients(buf), context)
}

type Responses = BTreeMap<ClientId, (Option<ResponseError>, Option<Json>)>;

fn trigger(buf: Bufnr, ids: Vec<ClientId>, context: Json) -> Result<(), String> {
    let incomplete = SESSION.with_borrow(|session| session.incomplete);
    reset(false);
    if ids.is_empty() || (pum_visible() && !incomplete) {
        return Ok(());
    }
    let generation = SESSION.with_borrow(|session| session.generation);
    let win = api::current_win();
    let (row, _) = api::win_cursor(win)?;
    let remaining = Rc::new(Cell::new(ids.len()));
    let responses = Rc::new(RefCell::new(Responses::new()));
    let callback: Handler = Rc::new(move |err, result, ctx: &HandlerContext| {
        if SESSION.with_borrow(|session| session.generation) != generation {
            return HandlerOutcome::Nothing;
        }
        responses
            .borrow_mut()
            .insert(ctx.client_id, (err.cloned(), result.cloned()));
        remaining.set(remaining.get() - 1);
        if remaining.get() == 0 {
            let responses = std::mem::take(&mut *responses.borrow_mut());
            SESSION.with_borrow_mut(|session| {
                session.pending.clear();
                session.incomplete = false;
            });
            if let Err(err) = complete(win, row, buf, responses) {
                return HandlerOutcome::Failed(err);
            }
        }
        HandlerOutcome::Nothing
    });
    for id in ids {
        let enc = state::with_client_ref(id, |client| client.offset_encoding).unwrap_or_default();
        let mut params = util::make_position_params(Some(win), Some(enc))?;
        if let Json::Object(map) = &mut params {
            map.push(("context".into(), context.clone()));
        }
        if let Some(request) = state::request(
            id,
            "textDocument/completion",
            Some(params),
            Some(callback.clone()),
            Some(buf),
        )? {
            SESSION.with_borrow_mut(|session| session.pending.insert(id, request));
        }
    }
    Ok(())
}

fn fuzzy_score(word: &[u8], prefix: &[u8]) -> Option<i64> {
    let word = std::str::from_utf8(word).ok()?;
    let prefix = std::str::from_utf8(prefix).ok()?;
    let Object::Array(result) = api::call_function(
        "matchfuzzypos",
        vec![
            Object::Array(vec![Object::Str(word.to_owned())]),
            Object::Str(prefix.to_owned()),
        ],
    )
    .ok()?
    else {
        return None;
    };
    match result.get(2)? {
        Object::Array(scores) => scores.first().map(api::int),
        _ => None,
    }
}

fn complete(win: i64, original_row: i64, buf: Bufnr, responses: Responses) -> Result<(), String> {
    let (row, col) = api::win_cursor(win)?;
    let mode = api::call("nvim_get_mode", &[])?;
    let mode = convert::field(&mode, "mode");
    if row != original_row
        || !matches!(mode, Some(Object::Str(mode)) if mode == "i" || mode == "ic")
        || api::current_buf() != i64::from(buf.0)
    {
        return Ok(());
    }
    let line = api::str_of("nvim_get_current_line", &[])?;
    let prefix = line
        .get(..col as usize)
        .ok_or("invalid completion cursor column")?;
    let boundary = api::int(&api::call_function(
        "match",
        vec![
            Object::Str(prefix.to_owned()),
            Object::Str(r"\k*$".to_owned()),
        ],
    )?) as usize;
    let completeopt = match api::buf_option(buf.0.into(), "completeopt")? {
        Object::Str(value) if !value.is_empty() => Object::Str(value),
        _ => api::global_option("completeopt")?,
    };
    let option = |name| matches!(&completeopt, Object::Str(value) if value.split(',').any(|option| option == name));
    let user_options = BUFFERS.with_borrow(|buffers| {
        buffers
            .get(&buf)
            .map(|buffer| buffer.options.clone())
            .unwrap_or_default()
    });
    let options = MatchOptions {
        ignorecase: api::global_option("ignorecase")?.is_truthy(),
        smartcase: api::global_option("smartcase")?.is_truthy(),
        fuzzy_score: option("fuzzy").then_some(fuzzy_score),
        nosort: option("nosort"),
        custom_comparator: user_options.compare.is_some(),
    };
    let mut items = Vec::new();
    let mut server_boundary = None;
    let responded: BTreeSet<_> = responses.keys().copied().collect();
    for (id, (err, result)) in responses {
        let Some((enc, name)) =
            state::with_client_ref(id, |client| (client.offset_encoding, client.name.clone()))
        else {
            continue;
        };
        if let Some(err) = err {
            util::notify_once(
                &format!("{name}: {} {}", err.code, err.message),
                api::LOG_WARN,
            );
        }
        let Some(result) = result.filter(|result| !result.is_null()) else {
            continue;
        };
        if result.get("items") == Some(&Json::Null) {
            return Err(format!(
                "{name}: completion response has items=null, expected CompletionItem[]"
            ));
        }
        if truthy(result.get("isIncomplete")) {
            SESSION.with_borrow_mut(|session| session.incomplete = true);
        }
        let (converted, start) = convert_results(
            line.as_bytes(),
            row - 1,
            col as usize,
            Some(i64::from(id.0)),
            boundary,
            None,
            &result,
            enc,
            options,
        );
        server_boundary = start.or(server_boundary);
        for item in converted {
            if let Some(group) = item.kind_hlgroup.as_deref()
                && let Some(color) = group.strip_prefix("@lsp.color.")
            {
                let name = Object::Str(group.to_owned());
                let attrs = api::call(
                    "nvim_get_hl",
                    &[
                        Object::Int(0),
                        Object::Dict(vec![("name".into(), name.clone())]),
                    ],
                )?;
                if matches!(attrs, Object::Dict(fields) if fields.is_empty()) {
                    api::call(
                        "nvim_set_hl",
                        &[
                            Object::Int(0),
                            name,
                            Object::Dict(vec![("fg".into(), Object::Str(format!("#{color}")))]),
                        ],
                    )?;
                }
            }
            let overrides = user_options
                .convert
                .as_ref()
                .map(|f| f(&item.completion_item))
                .transpose()?;
            let mut complete = complete_item(item);
            if let Some(overrides) = overrides {
                let (Object::Dict(complete), Object::Dict(overrides)) = (&mut complete, overrides)
                else {
                    return Err("completion convert must return a hash table".into());
                };
                complete.retain(|(key, _)| !overrides.iter().any(|(other, _)| other == key));
                complete.extend(overrides);
            }
            items.push(complete);
        }
    }
    let info = api::call_function(
        "complete_info",
        vec![Object::Array(vec![
            Object::Str("items".into()),
            Object::Str("matches".into()),
        ])],
    )?;
    let mut matches = match convert::field(&info, "items") {
        Some(Object::Array(previous)) => previous
            .iter()
            .filter(|item| {
                let client = ["user_data", "nvim", "lsp", "client_id"]
                    .iter()
                    .try_fold(*item, |value, key| convert::field(value, key));
                let replaced = client
                    .is_some_and(|value| responded.contains(&ClientId(api::int(value) as u32)));
                !replaced && convert::field(item, "match").is_some_and(Object::is_truthy)
            })
            .cloned()
            .collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    matches.extend(items);
    if let Some(compare) = user_options.compare {
        let error = RefCell::new(None);
        lua_sort(&mut matches, &|left, right| {
            if error.borrow().is_some() {
                return false;
            }
            match compare(left, right) {
                Ok(lt) => lt,
                Err(err) => {
                    *error.borrow_mut() = Some(err);
                    false
                }
            }
        });
        if let Some(err) = error.into_inner() {
            return Err(err);
        }
    }
    api::call_function(
        "complete",
        vec![
            Object::Int(server_boundary.unwrap_or(boundary) as i64 + 1),
            Object::Array(matches),
        ],
    )
    .map(drop)
}

fn complete_done(buf: Bufnr) -> Result<(), String> {
    let event = api::call("nvim_get_vvar", &[Object::Str("event".into())])?;
    if convert::field(&event, "reason") != Some(&Object::Str("accept".into())) {
        return Ok(());
    }
    reset(false);
    let raw = api::call("nvim_get_vvar", &[Object::Str("completed_item".into())])?;
    let data = ["user_data", "nvim", "lsp"]
        .iter()
        .try_fold(&raw, |value, key| convert::field(value, key));
    let Some(data) = data else {
        return Ok(());
    };
    let Some(item) = convert::field(data, "completion_item") else {
        return Ok(());
    };
    let item = convert::object_to_json(item)?;
    let Some(Object::Int(id)) = convert::field(data, "client_id") else {
        return Ok(());
    };
    let id = ClientId(*id as u32);
    let Some((enc, resolve)) = state::with_client_ref(id, |c| {
        let resolve = tbl_get(
            &c.server_capabilities,
            &["completionProvider", "resolveProvider"],
        );
        (c.offset_encoding, truthy(resolve))
    }) else {
        return Ok(());
    };
    if item.get("insertTextFormat").and_then(Json::as_i64) == Some(2)
        && (item.get("textEdit").is_some() || item.get("insertText").is_some())
    {
        return Err("interactive snippet expansion requires a native vim.snippet.expand".into());
    }
    let context = HandlerContext {
        method: "textDocument/completion".into(),
        client_id: id,
        request_id: None,
        bufnr: Some(buf),
        params: None,
        version: None,
    };
    let apply = move |edits: Option<&Json>, command: Option<&Json>| -> Result<(), String> {
        if let Some(edits) = edits.and_then(Json::as_array) {
            apply::apply_text_edits(edits, buf.0.into(), enc, None)?;
        }
        if let Some(command) = command {
            state::exec_cmd(id, command, &context, None)?;
        }
        Ok(())
    };
    let edits = item.get("additionalTextEdits");
    let command = item.get("command");
    if edits
        .and_then(Json::as_array)
        .is_some_and(|edits| !edits.is_empty())
        || !resolve
    {
        return apply(edits, command);
    }
    let tick = |buf: Bufnr| api::int_of("nvim_buf_get_changedtick", &[Object::Int(buf.0.into())]);
    let initial_tick = tick(buf)?;
    let fallback_command = command.cloned();
    let callback: Handler = Rc::new(move |err, result, _| {
        if tick(buf) != Ok(initial_tick) {
            return HandlerOutcome::Nothing;
        }
        if let Some(err) = err {
            util::notify_once(&err.message, api::LOG_WARN);
        }
        let result = result.filter(|_| err.is_none());
        let edits = result.and_then(|item| item.get("additionalTextEdits"));
        let command = result
            .and_then(|item| item.get("command"))
            .or(fallback_command.as_ref());
        match apply(edits, command) {
            Ok(()) => HandlerOutcome::Nothing,
            Err(err) => HandlerOutcome::Failed(err),
        }
    });
    state::request(
        id,
        "completionItem/resolve",
        Some(item),
        Some(callback),
        Some(buf),
    )?;
    Ok(())
}

fn complete_item(item: CompleteItem) -> Object {
    let mut lsp = vec![(
        "completion_item".into(),
        convert::json_to_object(&item.completion_item),
    )];
    if let Some(id) = item.client_id {
        lsp.push(("client_id".into(), Object::Int(id)));
    }
    let mut fields = vec![
        (
            "word".into(),
            Object::Str(String::from_utf8_lossy(&item.word).into_owned()),
        ),
        ("abbr".into(), Object::Str(item.abbr)),
        ("menu".into(), Object::Str(item.menu)),
        ("info".into(), Object::Str(item.info)),
        ("abbr_hlgroup".into(), Object::Str(item.abbr_hlgroup.into())),
        ("icase".into(), Object::Int(1)),
        ("dup".into(), Object::Int(1)),
        ("empty".into(), Object::Int(1)),
        (
            "user_data".into(),
            Object::Dict(vec![(
                "nvim".into(),
                Object::Dict(vec![("lsp".into(), Object::Dict(lsp))]),
            )]),
        ),
    ];
    if let Some(score) = item.fuzzy_score {
        fields.push(("_fuzzy_score".into(), Object::Int(score)));
    }
    if let Some(kind) = item.kind {
        fields.push(("kind".into(), Object::Str(kind)));
    }
    if let Some(group) = item.kind_hlgroup {
        fields.push(("kind_hlgroup".into(), Object::Str(group)));
    }
    Object::Dict(fields)
}
