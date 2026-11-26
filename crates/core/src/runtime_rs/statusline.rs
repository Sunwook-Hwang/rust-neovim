//! Native assembly of the FLASH statusline format.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::rc::Rc;

use steel::SteelVal;
use steel::rvals::Custom;
use steel::steel_vm::builtin::BuiltInModule;
use steel::steel_vm::register_fn::RegisterFn;

use super::diagnostic::{self, GetOpts, Severity};
use super::lsp::api;
use super::lsp::state::{self, Bufnr, ClientFilter};
use crate::script::Object;

thread_local! {
    static DIAGNOSTIC_COUNTS: RefCell<BTreeMap<i32, [usize; 5]>> =
        const { RefCell::new(BTreeMap::new()) };
}

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '%' => escaped.push_str("%%"),
            ch => escaped.push(ch),
        }
    }
    escaped
}

fn git_status(text: &str, group: &str) -> String {
    if text.is_empty() {
        String::new()
    } else {
        format!("%#{group}# {} %*", escape(text))
    }
}

fn diagnostic_status(counts: [usize; 5], error_group: &str, warning_group: &str) -> String {
    let mut out = String::new();
    for (severity, label, group) in [
        (Severity::Error, "E:", error_group),
        (Severity::Warn, "W:", warning_group),
        (Severity::Hint, "H:", ""),
    ] {
        let n = counts[severity as usize];
        if n == 0 {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        if group.is_empty() {
            let _ = write!(out, "{label} {n}");
        } else {
            let _ = write!(out, "%#{group}#{label} {n}%*");
        }
    }
    out
}

fn diagnostic_segment(buf: i32, error_group: &str, warning_group: &str) -> String {
    let counts = DIAGNOSTIC_COUNTS.with_borrow_mut(|cache| {
        *cache
            .entry(buf)
            .or_insert_with(|| diagnostic::count(Some(buf), &GetOpts::default()))
    });
    diagnostic_status(counts, error_group, warning_group)
}

fn invalidate_diagnostics(buf: i32) -> SteelVal {
    DIAGNOSTIC_COUNTS.with_borrow_mut(|cache| cache.remove(&buf));
    SteelVal::Void
}

fn client_names(buf: i32, method: Option<&str>) -> BTreeSet<String> {
    if !state::is_installed() {
        return BTreeSet::new();
    }
    state::get_clients(&ClientFilter {
        bufnr: Some(Bufnr(buf)),
        method: method.map(str::to_owned),
        ..Default::default()
    })
    .into_iter()
    .filter_map(|id| {
        state::with_client_ref(id, |client| {
            (!client.is_stopped()).then(|| {
                client
                    .name
                    .chars()
                    .map(|ch| if ch.is_ascii_control() { ' ' } else { ch })
                    .collect::<String>()
            })
        })
        .flatten()
    })
    .collect()
}

fn join_names(names: BTreeSet<String>) -> String {
    let mut result = String::new();
    for (index, name) in names.into_iter().enumerate() {
        if index > 0 {
            result.push_str(", ");
        }
        result.push_str(&name);
    }
    result
}

fn lsp_segment(buf: i32) -> String {
    let names = client_names(buf, None);
    if names.is_empty() {
        String::new()
    } else {
        format!("[LSP: {}]", escape(&join_names(names)))
    }
}

fn formatter_segment(buf: i32) -> String {
    let names = client_names(buf, Some("textDocument/formatting"));
    if names.is_empty() {
        "[FORMAT X]".into()
    } else {
        format!("[FORMAT: {}]", join_names(names))
    }
}

fn relative_path(path: String, root: String) -> SteelVal {
    let prefix = format!("{}/", root.trim_end_matches('/'));
    path.strip_prefix(&prefix)
        .map_or(SteelVal::BoolV(false), |path| path.to_owned().into())
}

#[derive(Clone)]
struct Style(Rc<(String, String, String)>);
impl Custom for Style {}

fn style(git: String, error: String, warning: String) -> Style {
    Style(Rc::new((git, error, warning)))
}

fn compose(
    active: bool,
    buf: i32,
    file: String,
    breadcrumbs: String,
    lsp: String,
    formatter: String,
    style: Style,
) -> String {
    let file = escape(&file);
    if !active {
        return format!(" {file} %= %y ");
    }
    let (git_group, error_group, warning_group) = &*style.0;
    let git = match api::buf_var(buf.into(), "nopack_git_status") {
        Object::Str(text) => git_status(&text, git_group),
        _ => String::new(),
    };
    let diagnostics = diagnostic_segment(buf, error_group, warning_group);
    let formatter = escape(&formatter);
    format!(
        "{git} %<{file}{breadcrumbs} %m%r%h %= {diagnostics} {lsp} {formatter} %y | %4l:%3c | %3p%% "
    )
}

pub(crate) fn module() -> BuiltInModule {
    let mut m = BuiltInModule::new("rvim/statusline");
    m.register_fn("statusline-style", style);
    m.register_fn("statusline-compose", compose);
    m.register_fn("statusline-git", |text: String, group: String| {
        git_status(&text, &group)
    });
    m.register_fn(
        "statusline-diagnostics",
        |buf: i32, error: String, warn: String| diagnostic_segment(buf, &error, &warn),
    );
    m.register_fn("statusline-invalidate-diagnostics!", invalidate_diagnostics);
    m.register_fn("statusline-lsp", lsp_segment);
    m.register_fn("statusline-formatter", formatter_segment);
    m.register_fn("statusline-relative-path", relative_path);
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_statusline_groups_and_literal_percent() {
        assert_eq!(git_status("100%", "Branch"), "%#Branch# 100%% %*");
        assert_eq!(
            diagnostic_status([0, 2, 1, 9, 3], "Error", "Warn"),
            "%#Error#E: 2%* %#Warn#W: 1%* H: 3"
        );
        assert_eq!(
            relative_path("/repo/f".into(), "/repo///".into()),
            "f".to_owned().into()
        );
        assert_eq!(
            relative_path("/repo-other/f".into(), "/repo".into()),
            SteelVal::BoolV(false)
        );
        assert_eq!(
            compose(
                false,
                1,
                "100%".into(),
                String::new(),
                String::new(),
                String::new(),
                style("Git".into(), "Error".into(), "Warn".into())
            ),
            " 100%% %= %y "
        );
    }
}
