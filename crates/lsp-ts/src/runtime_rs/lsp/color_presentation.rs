use std::rc::Rc;

use crate::script::{self, Object};

use super::convert::{field, json_to_object};
use super::json::Json;
use super::state::{self, Bufnr};
use super::{ClientId, apply, buf_feature, document_color, log};

fn is_current(buf: Bufnr, id: ClientId, version: i64) -> bool {
    buf_feature::is_current(buf, version)
        && buf_feature::is_loaded(buf)
        && document_color::is_enabled(Some(buf), Some(id))
}

pub(super) fn present(buf: Bufnr, id: ClientId, color: Json, range: Json) -> Result<(), String> {
    let encoding = state::with_client_ref(id, |client| client.offset_encoding)
        .ok_or("documentColor client not found")?;
    let params = Json::Object(vec![
        ("textDocument".into(), buf_feature::text_document(buf)),
        ("color".into(), color),
        ("range".into(), range.clone()),
    ]);
    buf_feature::request(
        id,
        buf,
        "textDocument/colorPresentation",
        params,
        move |id, buf, version, err, result| {
            if let Some(err) = err {
                log::error(&["color_presentation".into(), (&err.to_json()).into()]);
                return;
            }
            let Some(presentations) = result
                .and_then(Json::as_array)
                .filter(|items| !items.is_empty())
            else {
                return;
            };
            if !is_current(buf, id, version) {
                return;
            }
            let items = presentations.iter().map(json_to_object).collect();
            let presentations = presentations.to_vec();
            let format = Rc::new(|item: &Object| match field(item, "label") {
                Some(Object::Str(label)) => label.clone(),
                _ => String::new(),
            });
            let range = range.clone();
            let on_choice = Box::new(move |choice: Option<(Object, usize)>| {
                let Some(choice) = choice
                    .and_then(|(_, index)| index.checked_sub(1))
                    .and_then(|index| presentations.get(index))
                else {
                    return;
                };
                if !is_current(buf, id, version) {
                    return;
                }
                let first_edit =
                    if let Some(edit) = choice.get("textEdit").filter(|edit| !edit.is_null()) {
                        edit.clone()
                    } else {
                        let Some(label) = choice.get("label").and_then(Json::as_str) else {
                            return;
                        };
                        Json::Object(vec![
                            ("range".into(), range),
                            ("newText".into(), Json::Str(label.into())),
                        ])
                    };
                let mut edits = vec![first_edit];
                if let Some(additional) = choice.get("additionalTextEdits").and_then(Json::as_array)
                {
                    edits.extend_from_slice(additional);
                }
                if let Err(err) = apply::apply_text_edits(&edits, buf.0.into(), encoding, None) {
                    script::report_error("vim.lsp.document_color.color_presentation", &err);
                }
            });
            if let Err(err) = state::editor().select(
                items,
                "Select one of:",
                "color_presentation",
                format,
                on_choice,
            ) {
                script::report_error("vim.lsp.document_color.color_presentation", &err);
            }
        },
    );
    Ok(())
}
