//! LSP formatting triggered by a character typed in Insert mode.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::script::Object;

use super::buf_feature as feature;
use super::json::Json;
use super::state::{self, Bufnr};
use super::{ClientId, OffsetEncoding, api, apply, convert, log, util};

const METHOD: &str = "textDocument/onTypeFormatting";
type Scope = (Option<Bufnr>, Option<ClientId>);

#[derive(Default)]
struct State {
    enabled: bool,
    overrides: BTreeMap<Scope, bool>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

/// Returns whether a key callback is needed after updating the selected scope.
pub fn enable(enabled: bool, buf: Option<Bufnr>, client: Option<ClientId>) -> Result<bool, String> {
    if let Some(id) = client
        && (!state::is_installed() || state::with_client_ref(id, |_| ()).is_none())
    {
        return Err(format!("Client not found for id {}", id.0));
    }
    Ok(STATE.with_borrow_mut(|s| {
        if buf.is_none() && client.is_none() {
            s.enabled = enabled;
            s.overrides.clear();
        } else {
            s.overrides.insert((buf, client), enabled);
        }
        s.enabled || s.overrides.values().any(|&enabled| enabled)
    }))
}

pub fn is_enabled(buf: Option<Bufnr>, client: Option<ClientId>) -> bool {
    STATE.with_borrow(|s| {
        s.overrides
            .get(&(buf, client))
            .or_else(|| s.overrides.get(&(buf, None)))
            .or_else(|| s.overrides.get(&(None, client)))
            .copied()
            .unwrap_or(s.enabled)
    })
}

fn has_trigger(id: ClientId, typed: &str) -> bool {
    state::with_client_ref(id, |client| {
        let Some(provider) = client
            .server_capabilities
            .get("documentOnTypeFormattingProvider")
        else {
            return false;
        };
        provider.get("firstTriggerCharacter").and_then(Json::as_str) == Some(typed)
            || provider
                .get("moreTriggerCharacter")
                .and_then(Json::as_array)
                .is_some_and(|more| more.iter().any(|ch| ch.as_str() == Some(typed)))
    })
    .unwrap_or(false)
}

pub fn on_key(typed: &str) {
    if typed.is_empty() || !state::is_installed() {
        return;
    }
    let Ok(mode) = api::call("nvim_get_mode", &[]) else {
        return;
    };
    if !matches!(convert::field(&mode, "mode"), Some(Object::Str(m)) if m == "i")
        || matches!(convert::field(&mode, "blocking"), Some(Object::Bool(true)))
    {
        return;
    }
    let buf = Bufnr(api::current_buf() as i32);
    let typed = if typed == "\r" { "\n" } else { typed };
    let clients: Vec<_> = feature::clients(buf, METHOD, None)
        .into_iter()
        .filter(|&id| is_enabled(Some(buf), Some(id)) && has_trigger(id, typed))
        .collect();
    if clients.is_empty() {
        return;
    }

    let trigger = Rc::new(Trigger {
        buf,
        win: api::current_win(),
        typed: typed.to_owned(),
        clients,
    });
    // Wait until the typed character is in the buffer and can be sent with didChange.
    state::editor().schedule(Box::new(move || trigger.send(0)));
}

fn changedtick(buf: Bufnr) -> Result<i64, String> {
    api::int_of("nvim_buf_get_changedtick", &[Object::Int(buf.0.into())])
}

struct Trigger {
    buf: Bufnr,
    win: i64,
    typed: String,
    clients: Vec<ClientId>,
}

impl Trigger {
    fn params(&self, encoding: OffsetEncoding) -> Result<Json, String> {
        let Json::Object(mut params) = util::make_position_params(Some(self.win), Some(encoding))?
        else {
            unreachable!();
        };
        let Json::Object(formatting) = util::make_formatting_params(None)? else {
            unreachable!();
        };
        params.extend(
            formatting
                .into_iter()
                .filter(|(key, _)| key != "textDocument"),
        );
        params.push(("ch".into(), Json::Str(self.typed.clone())));
        Ok(Json::Object(params))
    }

    fn send(self: &Rc<Self>, first: usize) {
        if api::current_win() != self.win || api::current_buf() != i64::from(self.buf.0) {
            return;
        }
        let Ok(tick) = changedtick(self.buf) else {
            return;
        };
        for (index, &id) in self.clients.iter().enumerate().skip(first) {
            if !state::buf_is_attached(self.buf, id) || !is_enabled(Some(self.buf), Some(id)) {
                continue;
            }
            let encoding = feature::encoding(id);
            let params = match self.params(encoding) {
                Ok(params) => params,
                Err(err) => {
                    log::error(&[METHOD.into(), err.as_str().into()]);
                    return;
                }
            };
            let trigger = Rc::clone(self);
            if feature::request(
                id,
                self.buf,
                METHOD,
                params,
                move |id, buf, version, err, result| {
                    if !feature::is_current(buf, version)
                        || !feature::is_loaded(buf)
                        || changedtick(buf) != Ok(tick)
                    {
                        return;
                    }
                    if let Some(err) = err {
                        log::error(&[METHOD.into(), err.message.as_str().into()]);
                    } else if state::buf_is_attached(buf, id)
                        && is_enabled(Some(buf), Some(id))
                        && let Some(edits) = result.and_then(Json::as_array)
                        && let Err(err) =
                            apply::apply_text_edits(edits, buf.0.into(), encoding, None)
                    {
                        log::error(&[METHOD.into(), err.as_str().into()]);
                    }
                    trigger.send(index + 1);
                },
            )
            .is_some()
            {
                break;
            }
        }
    }
}
