//! Request and display LSP completion in the current insert session.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::time::Instant;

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

const INITIAL_RTT_MS: f64 = 50.0;
const RTT_AVG_WINDOW: usize = 10;
const RTT_AVG_WARMUP: usize = 10;

/// Exponential moving average matching `exp_avg(10, 10)` in upstream
/// `runtime/lua/vim/lsp/completion.lua`.
struct ExpAvg {
    count: usize,
    sum: f64,
    value: f64,
}

impl Default for ExpAvg {
    fn default() -> Self {
        Self {
            count: 0,
            sum: 0.0,
            value: INITIAL_RTT_MS,
        }
    }
}

impl ExpAvg {
    fn update(&mut self, sample_ms: f64) -> f64 {
        if self.count < RTT_AVG_WARMUP {
            self.count += 1;
            self.sum += sample_ms;
            self.value = self.sum / self.count as f64;
        } else {
            let factor = 2.0 / (RTT_AVG_WINDOW as f64 + 1.0);
            self.value = self.value * (1.0 - factor) + sample_ms * factor;
        }
        self.value
    }
}

/// Adaptive debounce matching `adaptive_debounce(last_request_time, rtt_ms)` in
/// upstream `runtime/lua/vim/lsp/completion.lua`.
fn adaptive_debounce_ms(last_request: Option<Instant>, rtt_ms: f64, now: Instant) -> u64 {
    let Some(last) = last_request else {
        return rtt_ms.max(0.0).floor() as u64;
    };
    let elapsed_ms = now.saturating_duration_since(last).as_secs_f64() * 1000.0;
    (rtt_ms - elapsed_ms).max(0.0).floor() as u64
}

#[derive(Default)]
struct Session {
    incomplete: bool,
    last_request_time: Option<Instant>,
    rtt_avg: ExpAvg,
    pending: BTreeMap<ClientId, i64>,
    timer: Option<CancelTimer>,
    generation: u64,
    start_cursor: Option<(usize, usize)>,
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
            session.last_request_time = None;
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
    let (incomplete, debounce_ms) = SESSION.with_borrow(|session| {
        (
            session.incomplete,
            adaptive_debounce_ms(
                session.last_request_time,
                session.rtt_avg.value,
                Instant::now(),
            ),
        )
    });
    if pum_visible() {
        if !incomplete {
            return;
        }
        if let Some(cancel) = SESSION.with_borrow_mut(|session| session.timer.take()) {
            cancel();
        }
        let ids = clients(buf);
        if ids.is_empty() {
            return;
        }
        let context = Json::Object(vec![("triggerKind".into(), Json::Int(3))]);
        if debounce_ms == 0 {
            state::editor().schedule(Box::new(move || {
                if let Err(err) = trigger(buf, ids, context) {
                    state::editor().echo_err(&err);
                }
            }));
        } else {
            let timer = state::editor().start_timer(
                debounce_ms,
                Box::new(move || {
                    if let Err(err) = trigger(buf, ids, context) {
                        state::editor().echo_err(&err);
                    }
                }),
            );
            SESSION.with_borrow_mut(|session| session.timer = Some(timer));
        }
        return;
    }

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
    let context = Json::Object(vec![
        ("triggerKind".into(), Json::Int(2)),
        ("triggerCharacter".into(), Json::Str(character)),
    ]);
    if let Some(cancel) = SESSION.with_borrow_mut(|session| session.timer.take()) {
        cancel();
    }
    if !ids.is_empty() {
        let timer = state::editor().start_timer(
            25,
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
    let start_time = Instant::now();
    SESSION.with_borrow_mut(|session| session.last_request_time = Some(start_time));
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
            let elapsed_ms = start_time.elapsed().as_secs_f64() * 1000.0;
            let responses = std::mem::take(&mut *responses.borrow_mut());
            SESSION.with_borrow_mut(|session| {
                session.rtt_avg.update(elapsed_ms);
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
        let has_items = result
            .get("items")
            .and_then(Json::as_array)
            .or_else(|| result.as_array())
            .is_some_and(|items| !items.is_empty());
        if has_items && truthy(result.get("isIncomplete")) {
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
    let start_col = server_boundary.unwrap_or(boundary);
    SESSION.with_borrow_mut(|session| {
        session.start_cursor = Some(((row - 1).max(0) as usize, start_col));
    });
    api::call_function(
        "complete",
        vec![Object::Int(start_col as i64 + 1), Object::Array(matches)],
    )
    .map(drop)
}

fn expand_snippet_text(
    input: &str,
    row: usize,
    col: usize,
) -> Result<(String, crate::runtime_rs::plugins::snippet::SnippetSpan), String> {
    #[cfg(feature = "steel")]
    {
        crate::runtime_rs::plugins::steel::expand_snippet_session(input, row, col)
    }
    #[cfg(not(feature = "steel"))]
    {
        let env = crate::runtime_rs::plugins::snippet::SnippetEnv::new();
        let mut session = crate::runtime_rs::plugins::snippet::SnippetSession::new();
        session
            .expand(input, row, col, &env)
            .map_err(|e| e.to_string())
    }
}

fn indent_snippet_body(
    buf: Bufnr,
    start_row: usize,
    start_col: usize,
    snippet_body: &str,
) -> Result<String, String> {
    let line = match api::call(
        "nvim_buf_get_lines",
        &[
            Object::Int(buf.0.into()),
            Object::Int(start_row as i64),
            Object::Int(start_row as i64 + 1),
            Object::Bool(false),
        ],
    )? {
        Object::Array(mut lines) if !lines.is_empty() => match lines.remove(0) {
            Object::Str(s) => s,
            _ => String::new(),
        },
        _ => String::new(),
    };
    let prefix_len = start_col.min(line.len());
    let base_indent: String = line
        .as_bytes()
        .iter()
        .take(prefix_len)
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .map(|&b| b as char)
        .collect();
    let expandtab = api::call(
        "nvim_get_option_value",
        &[
            Object::Str("expandtab".into()),
            Object::Dict(vec![("buf".into(), Object::Int(buf.0.into()))]),
        ],
    )?
    .is_truthy();
    let sw = api::int_of("shiftwidth", &[])
        .ok()
        .or_else(|| match api::call_function("shiftwidth", vec![]) {
            Ok(Object::Int(n)) => Some(n),
            _ => None,
        })
        .unwrap_or(2)
        .max(0) as usize;
    let tab_replacement = if expandtab {
        " ".repeat(sw)
    } else {
        "\t".to_string()
    };
    let mut out = String::with_capacity(snippet_body.len() + base_indent.len() * 4);
    for (i, part) in snippet_body.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
            out.push_str(&base_indent);
        }
        if expandtab {
            out.push_str(&part.replace('\t', &tab_replacement));
        } else {
            out.push_str(part);
        }
    }
    Ok(out)
}

fn apply_snippet_at(
    buf: Bufnr,
    start_row: usize,
    start_col: usize,
    snippet_body: &str,
) -> Result<(), String> {
    let indented = indent_snippet_body(buf, start_row, start_col, snippet_body)?;
    let (rendered, span) = expand_snippet_text(&indented, start_row, start_col)?;
    let lines: Vec<Object> = rendered
        .split('\n')
        .map(|s| Object::Str(s.to_owned()))
        .collect();
    let line_count = lines.len();
    api::call(
        "nvim_buf_set_text",
        &[
            Object::Int(buf.0.into()),
            Object::Int(start_row as i64),
            Object::Int(start_col as i64),
            Object::Int(start_row as i64),
            Object::Int(start_col as i64),
            Object::Array(lines),
        ],
    )?;
    #[cfg(feature = "steel")]
    {
        let end_row = start_row + line_count.saturating_sub(1);
        let last_line_len = rendered.rsplit('\n').next().map_or(0, str::len);
        let end_col = if line_count <= 1 {
            start_col + last_line_len
        } else {
            last_line_len
        };
        crate::runtime_rs::plugins::steel::activate_snippet_editor_session(
            buf.0.into(),
            start_row,
            start_col,
            end_row,
            end_col,
        )?;
        crate::runtime_rs::plugins::steel::select_snippet_span(&span)?;
    }
    #[cfg(not(feature = "steel"))]
    {
        let _ = (line_count, span);
    }
    Ok(())
}

fn complete_done(buf: Bufnr) -> Result<(), String> {
    let event = api::call("nvim_get_vvar", &[Object::Str("event".into())])?;
    if convert::field(&event, "reason") != Some(&Object::Str("accept".into())) {
        return Ok(());
    }
    let start_cursor = SESSION.with_borrow_mut(|session| session.start_cursor.take());
    let (cur_row_1, cur_col_0) = api::win_cursor(api::current_win())?;
    let cur_row = (cur_row_1 - 1).max(0) as usize;
    let cur_col = cur_col_0.max(0) as usize;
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
    let snippet_body = if item.get("insertTextFormat").and_then(Json::as_i64) == Some(2) {
        item.get("textEdit")
            .and_then(|te| te.get("newText"))
            .and_then(Json::as_str)
            .or_else(|| item.get("insertText").and_then(Json::as_str))
            .map(str::to_owned)
    } else {
        None
    };
    let context = HandlerContext {
        method: "textDocument/completion".into(),
        client_id: id,
        request_id: None,
        bufnr: Some(buf),
        params: None,
        version: None,
    };
    let apply = move |edits: Option<&Json>, command: Option<&Json>| -> Result<(), String> {
        let (mut sr, mut sc) = start_cursor.unwrap_or((cur_row, cur_col));
        let mut anchor_mark: Option<(i64, i64)> = None;
        if snippet_body.is_some() {
            if cur_row > sr || (cur_row == sr && cur_col > sc) {
                api::call(
                    "nvim_buf_set_text",
                    &[
                        Object::Int(buf.0.into()),
                        Object::Int(sr as i64),
                        Object::Int(sc as i64),
                        Object::Int(cur_row as i64),
                        Object::Int(cur_col as i64),
                        Object::Array(vec![Object::Str(String::new())]),
                    ],
                )?;
            }
            if edits
                .and_then(Json::as_array)
                .is_some_and(|e| !e.is_empty())
            {
                let ns = api::int_of(
                    "nvim_create_namespace",
                    &[Object::Str("nvim.lsp.completion.snippet".into())],
                )?;
                let mark_id = api::int_of(
                    "nvim_buf_set_extmark",
                    &[
                        Object::Int(buf.0.into()),
                        Object::Int(ns),
                        Object::Int(sr as i64),
                        Object::Int(sc as i64),
                        Object::Dict(vec![("right_gravity".into(), Object::Bool(true))]),
                    ],
                )?;
                anchor_mark = Some((ns, mark_id));
            }
        }
        let edits_res = if let Some(edits) = edits.and_then(Json::as_array) {
            apply::apply_text_edits(edits, buf.0.into(), enc, None)
        } else {
            Ok(())
        };
        if let Some((ns, mark_id)) = anchor_mark {
            if edits_res.is_ok()
                && let Ok(Object::Array(pos)) = api::call(
                    "nvim_buf_get_extmark_by_id",
                    &[
                        Object::Int(buf.0.into()),
                        Object::Int(ns),
                        Object::Int(mark_id),
                        Object::Dict(Vec::new()),
                    ],
                )
                && pos.len() >= 2
            {
                sr = api::int(&pos[0]).max(0) as usize;
                sc = api::int(&pos[1]).max(0) as usize;
            }
            let _ = api::call(
                "nvim_buf_del_extmark",
                &[
                    Object::Int(buf.0.into()),
                    Object::Int(ns),
                    Object::Int(mark_id),
                ],
            );
        }
        edits_res?;
        if let Some(body) = snippet_body.as_deref() {
            apply_snippet_at(buf, sr, sc, body)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn exp_avg_matches_upstream_formula() {
        let mut avg = ExpAvg::default();
        assert_eq!(avg.value, 50.0);
        for i in 1..=10 {
            let v = avg.update(i as f64 * 10.0);
            let expected = (1..=i).map(|x| x as f64 * 10.0).sum::<f64>() / i as f64;
            assert!((v - expected).abs() < 1e-9);
        }
        assert!((avg.value - 55.0).abs() < 1e-9);
        let factor = 2.0 / 11.0;
        let expected_11 = 55.0 * (1.0 - factor) + 100.0 * factor;
        assert!((avg.update(100.0) - expected_11).abs() < 1e-9);
    }

    #[test]
    fn adaptive_debounce_matches_upstream_formula() {
        let t0 = Instant::now();
        assert_eq!(adaptive_debounce_ms(None, 50.7, t0), 50);
        assert_eq!(
            adaptive_debounce_ms(Some(t0), 60.0, t0 + Duration::from_millis(15)),
            45
        );
        assert_eq!(
            adaptive_debounce_ms(Some(t0), 60.0, t0 + Duration::from_millis(75)),
            0
        );
    }
}
