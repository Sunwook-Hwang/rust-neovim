//! Native Rust replacements for universal startup runtime `.vim` scripts (Item 17):
//! - `$VIMRUNTIME/ftplugin.vim`
//!

use std::path::Path;

use crate::api::autocmd::{AutocmdOptions, create_augroup, create_autocmd};
use crate::api::native_call as api;
use crate::script::native::{NativeEvent, NativeResult, register};
use crate::script::{Object, ScriptFn};

fn vimruntime_bytes() -> Option<Vec<u8>> {
    let v = std::env::var_os("VIMRUNTIME")?;
    if v.is_empty() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt as _;
        Some(v.as_bytes().to_vec())
    }
    #[cfg(not(unix))]
    {
        Some(v.to_string_lossy().into_owned().into_bytes())
    }
}

fn matches_under_vimruntime(raw: &[u8], rel: &[u8]) -> bool {
    if let Some(root) = vimruntime_bytes() {
        let root = root.strip_suffix(b"/").unwrap_or(&root);
        if raw.len() == root.len() + 1 + rel.len()
            && raw.starts_with(root)
            && raw[root.len()] == b'/'
            && &raw[root.len() + 1..] == rel
        {
            return true;
        }
    }
    let mut suffix = Vec::with_capacity(b"/runtime/".len() + rel.len());
    suffix.extend_from_slice(b"/runtime/");
    suffix.extend_from_slice(rel);
    raw.ends_with(&suffix)
}

fn g_var_exists(name: &str) -> bool {
    api::call("nvim_get_var", &[Object::Str(name.to_owned())]).is_ok()
}

fn set_g_var(name: &str, val: Object) {
    let _ = api::call("nvim_set_var", &[Object::Str(name.to_owned()), val]);
}

fn get_opt_str(name: &str) -> String {
    match api::call(
        "nvim_get_option_value",
        &[Object::Str(name.to_owned()), Object::Dict(Vec::new())],
    ) {
        Ok(Object::Str(s)) => s,
        _ => String::new(),
    }
}

fn on_filetype_plugin(amatch: &str) {
    if let Ok(Object::Str(undo)) = api::call(
        "nvim_buf_get_var",
        &[Object::Int(0), Object::Str("undo_ftplugin".to_owned())],
    ) {
        if !undo.is_empty() {
            let _ = api::call("nvim_command", &[Object::Str(undo)]);
        }
        let _ = api::call(
            "nvim_buf_del_var",
            &[Object::Int(0), Object::Str("undo_ftplugin".to_owned())],
        );
        let _ = api::call(
            "nvim_buf_del_var",
            &[Object::Int(0), Object::Str("did_ftplugin".to_owned())],
        );
    }

    if amatch.is_empty() {
        return;
    }

    if get_opt_str("cpoptions").contains('S')
        && api::call(
            "nvim_buf_get_var",
            &[Object::Int(0), Object::Str("did_ftplugin".to_owned())],
        )
        .is_ok()
    {
        let _ = api::call(
            "nvim_buf_del_var",
            &[Object::Int(0), Object::Str("did_ftplugin".to_owned())],
        );
    }

    for name in amatch.split('.') {
        if name.is_empty() {
            continue;
        }
        let cmd = format!(
            "runtime! ftplugin/{name}[.]{{vim,lua}} ftplugin/{name}_*.{{vim,lua}} ftplugin/{name}/*.{{vim,lua}}"
        );
        let _ = api::call("nvim_command", &[Object::Str(cmd)]);
    }
}

fn load_native_ftplugin() {
    if g_var_exists("did_load_ftplugin") {
        return;
    }
    set_g_var("did_load_ftplugin", Object::Int(1));
    let Ok(group_id) = create_augroup("filetypeplugin", false) else {
        return;
    };
    let cb = register(|ev: &NativeEvent<'_>| {
        if let NativeEvent::Autocmd(au) = ev {
            on_filetype_plugin(&au.r#match);
        }
        NativeResult::Keep
    });
    let _ = create_autocmd(
        &["FileType"],
        AutocmdOptions {
            group: Some(Object::Int(group_id)),
            pattern: &["*"],
            ..AutocmdOptions::default()
        },
        ScriptFn::native(cb),
    );
}

/// Runs the native equivalent of `$VIMRUNTIME/ftplugin.vim`; `plugin/rplugin.vim` is sourced from upstream (#91).
/// Returns `true` if handled natively (caller should skip Vimscript sourcing).
pub(crate) fn try_load_native_startup_vim(name_bytes: &[u8]) -> bool {
    if matches_under_vimruntime(name_bytes, b"ftplugin.vim") {
        load_native_ftplugin();
        return true;
    }
    false
}
