//! Runtime-independent Steel `.scm` path collection, module resolver, and executor hook.
//!
//! Tree-sitter query files also use the `.scm` extension under `queries/`. Every helper
//! in this module rejects paths containing a `queries` component so query files are never
//! sourced or resolved as Steel scripts.

use core::{
    ffi::CStr,
    ptr,
    sync::atomic::{AtomicBool, AtomicPtr, Ordering},
};
use std::path::{Component, Path, PathBuf};

/// Function-pointer hook for executing a `.scm` file once the Steel runtime (W1) is linked.
pub(crate) type SteelFileExecutor = unsafe fn(*const u8) -> bool;

static STEEL_FILE_EXECUTOR: AtomicPtr<()> = AtomicPtr::new(ptr::null_mut());
static STEEL_STARTUP_MODE: AtomicBool = AtomicBool::new(false);

/// Mark whether the current session initialized from a Steel (`.scm`) startup config.
pub(crate) fn set_steel_startup_mode(active: bool) {
    STEEL_STARTUP_MODE.store(active, Ordering::Release);
}

/// Returns `true` when the session started with a Steel (`.scm`) init config.
pub(crate) fn is_steel_startup_mode() -> bool {
    STEEL_STARTUP_MODE.load(Ordering::Acquire)
}

/// Upstream runtime Lua plugins replaced by native Steel/Rust implementations in Steel mode.
const STEEL_REPLACED_RUNTIME_PLUGINS: [&[u8]; 6] = [
    b"editorconfig.lua",
    b"man.lua",
    b"net.lua",
    b"osc52.lua",
    b"shada.lua",
    b"spellfile.lua",
];

fn matches_replaced_plugin_under_root(path: &[u8], root: &[u8]) -> bool {
    let trimmed = root
        .iter()
        .rposition(|&b| b != b'/' && b != b'\\')
        .map_or(&root[..0], |idx| &root[..=idx]);
    if trimmed.is_empty() || !path.starts_with(trimmed) {
        return false;
    }
    let rest = &path[trimmed.len()..];
    let Some(after_sep) = rest.strip_prefix(b"/").or_else(|| rest.strip_prefix(b"\\")) else {
        return false;
    };
    let Some(after_plugin) = after_sep
        .strip_prefix(b"plugin/")
        .or_else(|| after_sep.strip_prefix(b"plugin\\"))
    else {
        return false;
    };
    STEEL_REPLACED_RUNTIME_PLUGINS.contains(&after_plugin)
}

/// Returns `true` if `raw` points to one of the upstream `$VIMRUNTIME/plugin/{man,net,osc52,shada,spellfile}.lua`
/// files that Steel mode replaces with native Steel/Rust equivalents.
pub(crate) fn is_steel_replaced_runtime_plugin_bytes(raw: &[u8]) -> bool {
    if let Some(vimruntime) = std::env::var_os("VIMRUNTIME") {
        #[cfg(unix)]
        let root_bytes = {
            use std::os::unix::ffi::OsStrExt as _;
            vimruntime.as_bytes()
        };
        #[cfg(not(unix))]
        let root_bytes = vimruntime.to_string_lossy().into_owned();
        #[cfg(not(unix))]
        let root_bytes = root_bytes.as_bytes();
        if matches_replaced_plugin_under_root(raw, root_bytes) {
            return true;
        }
    }
    for name in STEEL_REPLACED_RUNTIME_PLUGINS {
        let mut suffix = Vec::with_capacity(b"/runtime/plugin/".len() + name.len());
        suffix.extend_from_slice(b"/runtime/plugin/");
        suffix.extend_from_slice(name);
        if raw.ends_with(&suffix) {
            return true;
        }
    }
    false
}

/// Returns `true` if `raw` points to upstream `$VIMRUNTIME/syntax/qf.lua`, which Steel mode
/// replaces with a Vimscript equivalent to avoid booting Lua when opening quickfix windows.
pub(crate) fn is_steel_replaced_runtime_syntax_qf_bytes(raw: &[u8]) -> bool {
    if let Some(vimruntime) = std::env::var_os("VIMRUNTIME")
        && !vimruntime.is_empty()
    {
        #[cfg(unix)]
        let root_bytes = {
            use std::os::unix::ffi::OsStrExt as _;
            vimruntime.as_bytes()
        };
        #[cfg(not(unix))]
        let root_bytes = vimruntime.to_string_lossy().into_owned();
        #[cfg(not(unix))]
        let root_bytes = root_bytes.as_bytes();
        let trimmed = root_bytes
            .iter()
            .rposition(|&b| b != b'/' && b != b'\\')
            .map_or(&root_bytes[..0], |idx| &root_bytes[..=idx]);
        if trimmed.is_empty() || !raw.starts_with(trimmed) {
            return false;
        }
        let rest = &raw[trimmed.len()..];
        let Some(after_sep) = rest.strip_prefix(b"/").or_else(|| rest.strip_prefix(b"\\")) else {
            return false;
        };
        return after_sep == b"syntax/qf.lua" || after_sep == b"syntax\\qf.lua";
    }
    raw.ends_with(b"/runtime/syntax/qf.lua") || raw.ends_with(b"\\runtime\\syntax\\qf.lua")
}

/// Executes the native Vimscript equivalent of upstream `$VIMRUNTIME/syntax/qf.lua`
/// without invoking Lua.
pub(crate) fn run_steel_replaced_syntax_qf() {
    let cmd = c"if !empty(get(w:, 'qf_toc', 0)) || (type(get(w:, 'quickfix_title', 0)) == v:t_string && w:quickfix_title =~ '\\<TOC$\\|\\<Table of contents\\>') | setlocal conceallevel=3 concealcursor=nc | syn match Ignore \"^[^|]*|[^|]*| \" conceal | endif";
    // SAFETY: Static NUL-terminated Vimscript command executed on the editor thread.
    unsafe {
        crate::command::services::do_cmdline_cmd(cmd.as_ptr().cast());
    }
}

/// Register the Steel file executor provided by the Steel runtime crate/module.
#[allow(dead_code)]
pub(crate) fn register_file_executor(exec: SteelFileExecutor) {
    STEEL_FILE_EXECUTOR.store(exec as *mut (), Ordering::Release);
}

/// Clear the registered Steel file executor (used by tests and teardown).
#[cfg(test)]
pub(crate) fn clear_file_executor() {
    STEEL_FILE_EXECUTOR.store(ptr::null_mut(), Ordering::Release);
}

/// Returns `true` if any component of `path` is `queries` (case-insensitive on ASCII).
pub(crate) fn is_queries_path(path: &Path) -> bool {
    path.components().any(|comp| match comp {
        Component::Normal(seg) => seg
            .to_str()
            .is_some_and(|s| s.eq_ignore_ascii_case("queries")),
        _ => false,
    })
}

/// Byte-slice variant of [`is_queries_path`] for raw C path pointers.
pub(crate) fn is_queries_path_bytes(raw: &[u8]) -> bool {
    raw.split(|&b| b == b'/' || b == b'\\')
        .any(|seg| seg.eq_ignore_ascii_case(b"queries"))
}

/// Validate a Steel module specifier such as `"foo/bar"`.
///
/// Rejects empty specs, NUL bytes, path traversal (`..`), absolute paths, backslashes,
/// and any `queries` segment.
pub(crate) fn validate_module_spec(spec: &str) -> Option<&str> {
    if spec.is_empty()
        || spec.starts_with('/')
        || spec.ends_with('/')
        || spec.contains('\\')
        || spec.contains('\0')
    {
        return None;
    }
    for seg in spec.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." || seg.eq_ignore_ascii_case("queries") {
            return None;
        }
    }
    Some(spec)
}

/// Parse Vim's comma-separated `&runtimepath` string (respecting `\,` escapes).
pub(crate) fn split_rtp_entries(rtp: &str) -> Vec<PathBuf> {
    let mut entries = Vec::new();
    let mut cur = String::new();
    let mut chars = rtp.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.next() {
                if next == ',' {
                    cur.push(',');
                } else {
                    cur.push('\\');
                    cur.push(next);
                }
            } else {
                cur.push('\\');
            }
        } else if ch == ',' {
            if !cur.is_empty() {
                entries.push(PathBuf::from(core::mem::take(&mut cur)));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        entries.push(PathBuf::from(cur));
    }
    entries
}

/// Resolve `(require "<spec>")` against `roots` (`<root>/scm/<spec>.scm`, then
/// `<root>/scm/<spec>/init.scm`), never consulting `STEEL_HOME` and excluding `queries/`.
pub(crate) fn resolve_module_in_roots(roots: &[PathBuf], spec: &str) -> Option<PathBuf> {
    let spec = validate_module_spec(spec)?;
    for root in roots {
        let scm_root = root.join("scm");
        if is_queries_path(&scm_root) {
            continue;
        }
        let direct = scm_root.join(format!("{spec}.scm"));
        if !is_queries_path(&direct) && direct.is_file() {
            return Some(direct);
        }
        let nested = scm_root.join(spec).join("init.scm");
        if !is_queries_path(&nested) && nested.is_file() {
            return Some(nested);
        }
    }
    None
}

/// Collect existing `<root>/scm` directories across `roots` in runtimepath order.
#[allow(dead_code)]
pub(crate) fn collect_scm_dirs(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for root in roots {
        let dir = root.join("scm");
        if !is_queries_path(&dir) && dir.is_dir() {
            out.push(dir);
        }
    }
    out
}

fn collect_scm_recursive(dir: &Path, out: &mut Vec<PathBuf>) {
    if is_queries_path(dir) {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for path in entries {
        if is_queries_path(&path) {
            continue;
        }
        if path.is_dir() {
            collect_scm_recursive(&path, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("scm"))
        {
            out.push(path);
        }
    }
}

/// Collect `<root>/plugin/**/*.scm` files across `roots` in runtimepath order,
/// excluding any `queries/` path.
#[allow(dead_code)]
pub(crate) fn collect_plugin_scm_files(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for root in roots {
        let plugin_dir = root.join("plugin");
        if plugin_dir.is_dir() {
            collect_scm_recursive(&plugin_dir, &mut out);
        }
    }
    out
}

/// Read the editor's live `&runtimepath` roots.
///
/// # Safety
/// Must be called on the main editor thread while `p_rtp` is initialized.
#[allow(dead_code)]
pub(crate) unsafe fn runtimepath_roots() -> Option<Vec<PathBuf>> {
    // SAFETY: `p_rtp` is a NUL-terminated global string pointer maintained on the main thread.
    let raw = unsafe { *(&raw const crate::startup::globals_retired::p_rtp).cast::<*const u8>() };
    if raw.is_null() {
        return None;
    }
    // SAFETY: `raw` is non-null and NUL-terminated by the option subsystem.
    let rtp = unsafe { CStr::from_ptr(raw.cast()) }.to_str().ok()?;
    Some(split_rtp_entries(rtp))
}

/// Resolve a Steel module against the editor's live `&runtimepath`.
///
/// # Safety
/// Must be called on the main editor thread while `p_rtp` is initialized.
#[allow(dead_code)]
pub(crate) unsafe fn resolve_rtp_module(spec: &str) -> Option<PathBuf> {
    // SAFETY: The caller guarantees live runtimepath access on the main thread.
    let roots = unsafe { runtimepath_roots()? };
    resolve_module_in_roots(&roots, spec)
}

/// Execute a `.scm` file through the registered Steel runtime hook, or report a clear
/// error if the Steel runtime is not built into this binary.
///
/// # Safety
/// `path` must be a valid NUL-terminated C string pointer.
pub(crate) unsafe fn exec_file(path: *const u8) -> bool {
    if path.is_null() {
        return false;
    }
    // SAFETY: Caller guarantees `path` is a valid NUL-terminated C string.
    let bytes = unsafe { CStr::from_ptr(path.cast()) }.to_bytes();
    if is_queries_path_bytes(bytes) {
        return false;
    }
    let fn_ptr = STEEL_FILE_EXECUTOR.load(Ordering::Acquire);
    if !fn_ptr.is_null() {
        // SAFETY: `STEEL_FILE_EXECUTOR` only stores function pointers registered via
        // `register_file_executor` with type `SteelFileExecutor` (`unsafe fn(*const u8) -> bool`).
        let exec: SteelFileExecutor = unsafe { core::mem::transmute(fn_ptr) };
        // SAFETY: `path` is non-null and NUL-terminated (verified above and guaranteed by caller),
        // and `exec` is a valid `SteelFileExecutor` registered for the editor's lifetime.
        return unsafe { exec(path) };
    }
    #[cfg(not(test))]
    // SAFETY: `semsg_fmt` accepts a static format string and one NUL-terminated C string arg.
    unsafe {
        crate::message::semsg_fmt(
            c"Steel runtime is not available in this build; cannot source \"%s\""
                .as_ptr()
                .cast(),
            &[crate::message::FormatArg::Str(path)],
        );
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn rejects_queries_paths_and_invalid_specs() {
        assert!(is_queries_path(Path::new(
            "/rtp/queries/lua/highlights.scm"
        )));
        assert!(is_queries_path(Path::new("queries/c/folds.scm")));
        assert!(!is_queries_path(Path::new("/rtp/plugin/demo.scm")));
        assert!(!is_queries_path(Path::new("/rtp/scm/rvim/keymap.scm")));

        assert!(is_queries_path_bytes(b"/rtp/queries/lua/highlights.scm"));
        assert!(!is_queries_path_bytes(b"/rtp/plugin/demo.scm"));

        assert_eq!(validate_module_spec("foo/bar"), Some("foo/bar"));
        assert_eq!(validate_module_spec(""), None);
        assert_eq!(validate_module_spec("/abs"), None);
        assert_eq!(validate_module_spec("foo/../bar"), None);
        assert_eq!(validate_module_spec("queries/lua"), None);
        assert_eq!(validate_module_spec("a\\b"), None);
    }

    #[test]
    fn splits_rtp_with_escaped_commas() {
        let roots = split_rtp_entries(r"/a/one,/b/two\,comma,/c/three");
        assert_eq!(
            roots,
            vec![
                PathBuf::from("/a/one"),
                PathBuf::from("/b/two,comma"),
                PathBuf::from("/c/three"),
            ]
        );
    }

    #[test]
    fn resolves_scm_modules_and_collects_plugins_excluding_queries() {
        let base = std::env::temp_dir().join(format!("rvi-steel-loader-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let rtp1 = base.join("rtp1");
        let rtp2 = base.join("rtp2");

        fs::create_dir_all(rtp1.join("scm/foo")).unwrap();
        fs::create_dir_all(rtp1.join("plugin/sub")).unwrap();
        fs::create_dir_all(rtp1.join("plugin/queries")).unwrap();
        fs::create_dir_all(rtp1.join("queries/lua")).unwrap();
        fs::create_dir_all(rtp2.join("scm")).unwrap();

        let direct = rtp1.join("scm/alpha.scm");
        let nested = rtp1.join("scm/foo/init.scm");
        let fallback = rtp2.join("scm/beta.scm");
        let plug1 = rtp1.join("plugin/a.scm");
        let plug2 = rtp1.join("plugin/sub/b.scm");
        let query_in_plug = rtp1.join("plugin/queries/skip.scm");
        let query_root = rtp1.join("queries/lua/highlights.scm");

        for p in [
            &direct,
            &nested,
            &fallback,
            &plug1,
            &plug2,
            &query_in_plug,
            &query_root,
        ] {
            fs::write(p, "; scm\n").unwrap();
        }

        let roots = vec![rtp1.clone(), rtp2.clone()];
        assert_eq!(resolve_module_in_roots(&roots, "alpha"), Some(direct));
        assert_eq!(resolve_module_in_roots(&roots, "foo"), Some(nested));
        assert_eq!(resolve_module_in_roots(&roots, "beta"), Some(fallback));
        assert_eq!(
            resolve_module_in_roots(&roots, "queries/lua/highlights"),
            None
        );

        assert_eq!(
            collect_scm_dirs(&roots),
            vec![rtp1.join("scm"), rtp2.join("scm")]
        );
        assert_eq!(collect_plugin_scm_files(&roots), vec![plug1, plug2]);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn file_executor_hook_invokes_registered_fn_and_blocks_queries() {
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        unsafe fn fake_exec(_path: *const u8) -> bool {
            CALLS.fetch_add(1, Ordering::SeqCst);
            true
        }

        CALLS.store(0, Ordering::SeqCst);
        register_file_executor(fake_exec);
        let ok = unsafe { exec_file(c"/rtp/plugin/demo.scm".as_ptr().cast()) };
        let blocked = unsafe { exec_file(c"/rtp/queries/lua/highlights.scm".as_ptr().cast()) };
        clear_file_executor();

        assert!(ok);
        assert!(!blocked);
        assert_eq!(CALLS.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn syntax_qf_replacement_matches_only_vimruntime_file() {
        let prev = std::env::var_os("VIMRUNTIME");
        // SAFETY: Test-only env restoration in single-threaded unit test.
        unsafe { std::env::set_var("VIMRUNTIME", "/opt/rvi/share/nvim/runtime") };
        assert!(is_steel_replaced_runtime_syntax_qf_bytes(
            b"/opt/rvi/share/nvim/runtime/syntax/qf.lua"
        ));
        assert!(!is_steel_replaced_runtime_syntax_qf_bytes(
            b"/Users/dev/plugins/custom/runtime/syntax/qf.lua"
        ));
        assert!(!is_steel_replaced_runtime_syntax_qf_bytes(
            b"/opt/rvi/share/nvim/runtime/syntax/lua.lua"
        ));
        // SAFETY: Test-only env restoration in single-threaded unit test.
        unsafe {
            match prev {
                Some(v) => std::env::set_var("VIMRUNTIME", v),
                None => std::env::remove_var("VIMRUNTIME"),
            }
        }
    }

    #[test]
    fn steel_replaced_runtime_plugins_matches_six_upstream_lua_files_only() {
        for name in [
            "editorconfig.lua",
            "man.lua",
            "net.lua",
            "osc52.lua",
            "shada.lua",
            "spellfile.lua",
        ] {
            let p = format!("/opt/nvim/runtime/plugin/{name}");
            assert!(
                is_steel_replaced_runtime_plugin_bytes(p.as_bytes()),
                "expected {p} to be replaced in Steel mode"
            );
            assert!(
                matches_replaced_plugin_under_root(
                    format!("/tmp/vimrt/plugin/{name}").as_bytes(),
                    b"/tmp/vimrt/",
                ),
                "expected trimmed VIMRUNTIME match for {name}"
            );
        }
        assert!(!is_steel_replaced_runtime_plugin_bytes(
            b"/opt/nvim/runtime/plugin/other.lua"
        ));
        assert!(!is_steel_replaced_runtime_plugin_bytes(
            b"/opt/nvim/runtime/plugin/man.vim"
        ));
        assert!(!is_steel_replaced_runtime_plugin_bytes(
            b"/opt/nvim/runtime/plugin/man.scm"
        ));
        assert!(!matches_replaced_plugin_under_root(
            b"/home/user/.config/nvim/plugin/man.lua",
            b"/tmp/vimrt",
        ));
    }
}
