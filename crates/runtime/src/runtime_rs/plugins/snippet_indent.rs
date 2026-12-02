use crate::api::native_call as api;
use crate::script::Object;

/// Indents a snippet from the line's leading whitespace. Completion limits the
/// indent to the prefix before its replacement column.
pub fn indent_snippet_body(
    buf: i64,
    start_row: usize,
    start_col: Option<usize>,
    snippet_body: &str,
) -> Result<String, String> {
    let lines = api::buf_lines(buf, start_row as i64, start_row as i64 + 1)?;
    let line = lines.first().map_or("", String::as_str);
    let prefix_len = start_col.unwrap_or(line.len());
    let indent_len = line
        .as_bytes()
        .iter()
        .take(prefix_len)
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    let base_indent = &line[..indent_len];
    let expandtab = api::call(
        "nvim_get_option_value",
        &[
            Object::Str("expandtab".into()),
            Object::Dict(vec![("buf".into(), Object::Int(buf))]),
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
            out.push_str(base_indent);
        }
        if expandtab {
            out.push_str(&part.replace('\t', &tab_replacement));
        } else {
            out.push_str(part);
        }
    }
    Ok(out)
}
