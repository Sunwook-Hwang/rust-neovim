//! Runtime-independent Steel `.scm` path collection, module resolver, and executor hook.
//!
//! Tree-sitter query files also use the `.scm` extension under `queries/`. Every helper
//! in this module rejects paths containing a `queries` component so query files are never
//! sourced or resolved as Steel scripts.

#[cfg(any(feature = "steel", test))]
use core::sync::atomic::AtomicBool;
use core::{
    ffi::CStr,
    ptr,
    sync::atomic::{AtomicPtr, Ordering},
};
use std::path::{Component, Path, PathBuf};

/// Function-pointer hook for executing a `.scm` file once the Steel runtime (W1) is linked.
pub(crate) type SteelFileExecutor = unsafe fn(*const u8) -> bool;

static STEEL_FILE_EXECUTOR: AtomicPtr<()> = AtomicPtr::new(ptr::null_mut());
#[cfg(any(feature = "steel", test))]
static STEEL_STARTUP_MODE: AtomicBool = AtomicBool::new(false);

/// Mark whether the current session initialized from a Steel (`.scm`) startup config.
#[cfg(any(feature = "steel", test))]
pub(crate) fn set_steel_startup_mode(active: bool) {
    STEEL_STARTUP_MODE.store(active, Ordering::Release);
}

/// No-op in non-Steel release builds so every `is_steel_startup_mode()` branch dead-strips.
#[cfg(all(not(feature = "steel"), not(test)))]
#[inline(always)]
pub(crate) fn set_steel_startup_mode(_active: bool) {}

/// Returns `true` when the session started with a Steel (`.scm`) init config.
#[cfg(any(feature = "steel", test))]
pub fn is_steel_startup_mode() -> bool {
    STEEL_STARTUP_MODE.load(Ordering::Acquire)
}

/// Compile-time `false` in non-Steel release builds so Steel-only runtime paths dead-strip.
#[cfg(all(not(feature = "steel"), not(test)))]
#[inline(always)]
pub const fn is_steel_startup_mode() -> bool {
    false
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

/// Upstream runtime Lua ftplugins replaced by native Rust/Vimscript implementations in Steel mode
/// so opening `.lua`/`.md`/`.c`/help/query buffers never invokes Lua or registers a duplicate Lua
/// `vim.treesitter.highlighter` decoration provider.
const STEEL_REPLACED_RUNTIME_FTPLUGINS: [(&[u8], &str); 19] = [
    (b"arduino.lua", "arduino"),
    (b"c.lua", "c"),
    (b"ch.lua", "ch"),
    (b"checkhealth.lua", "checkhealth"),
    (b"cs.lua", "cs"),
    (b"d.lua", "d"),
    (b"dot.lua", "dot"),
    (b"faust.lua", "faust"),
    (b"glsl.lua", "glsl"),
    (b"help.lua", "help"),
    (b"indent.lua", "indent"),
    (b"lua.lua", "lua"),
    (b"markdown.lua", "markdown"),
    (b"objc.lua", "objc"),
    (b"query.lua", "query"),
    (b"stata.lua", "stata"),
    (b"supercollider.lua", "supercollider"),
    (b"swift.lua", "swift"),
    (b"xs.lua", "xs"),
];

/// Upstream runtime Lua ftplugins whose buffers only exist after running a Lua subsystem
/// (`vim.health`, `vim.pack`), so blocking them would drop functionality without saving Lua entry.
const STEEL_ALLOWED_LUA_ONLY_FTPLUGINS: [&[u8]; 2] = [b"checkhealth.lua", b"nvim-pack.lua"];

fn matches_subdir_under_root<'a>(path: &'a [u8], root: &[u8], subdir: &[u8]) -> Option<&'a [u8]> {
    let trimmed = root
        .iter()
        .rposition(|&b| b != b'/' && b != b'\\')
        .map_or(&root[..0], |idx| &root[..=idx]);
    if trimmed.is_empty() || !path.starts_with(trimmed) {
        return None;
    }
    let rest = &path[trimmed.len()..];
    let after_sep = rest
        .strip_prefix(b"/")
        .or_else(|| rest.strip_prefix(b"\\"))?;
    let after_subdir = after_sep.strip_prefix(subdir)?;
    after_subdir
        .strip_prefix(b"/")
        .or_else(|| after_subdir.strip_prefix(b"\\"))
}

fn matches_replaced_plugin_under_root(path: &[u8], root: &[u8]) -> bool {
    matches_subdir_under_root(path, root, b"plugin")
        .is_some_and(|file| STEEL_REPLACED_RUNTIME_PLUGINS.contains(&file))
}

fn matches_replaced_ftplugin_under_root(path: &[u8], root: &[u8]) -> Option<&'static str> {
    if let Some(file) = matches_subdir_under_root(path, root, b"ftplugin") {
        return STEEL_REPLACED_RUNTIME_FTPLUGINS
            .iter()
            .find_map(|&(name, ft)| (name == file).then_some(ft));
    }
    if matches_subdir_under_root(path, root, b"indent") == Some(b"query.lua") {
        return Some("indent/query");
    }
    match matches_subdir_under_root(path, root, b"syntax") {
        Some(b"query.lua") => Some("syntax/query"),
        Some(b"tutor.lua") => Some("syntax/tutor"),
        _ => None,
    }
}

fn is_upstream_runtime_ft_syntax_indent_under_root(path: &[u8], root: &[u8]) -> bool {
    if let Some(file) = matches_subdir_under_root(path, root, b"ftplugin") {
        return !STEEL_ALLOWED_LUA_ONLY_FTPLUGINS.contains(&file);
    }
    matches_subdir_under_root(path, root, b"indent").is_some()
        || matches_subdir_under_root(path, root, b"syntax").is_some()
}

/// Returns `true` when `raw` points to an upstream `$VIMRUNTIME/{ftplugin,indent,syntax}/...`
/// `.lua` file (excluding Lua-only ftplugins `checkhealth.lua` and `nvim-pack.lua`) so Steel
/// mode never silently falls back to Lua runtime scripts. Only matches when `VIMRUNTIME` is set
/// and `raw` starts with that exact prefix, so user paths outside `$VIMRUNTIME` are never blocked.
pub(crate) fn is_upstream_runtime_ft_syntax_indent_lua_bytes(raw: &[u8]) -> bool {
    if !raw.ends_with(b".lua") {
        return false;
    }
    let Some(vimruntime) = std::env::var_os("VIMRUNTIME").filter(|v| !v.is_empty()) else {
        return false;
    };
    #[cfg(unix)]
    let root_bytes = {
        use std::os::unix::ffi::OsStrExt as _;
        vimruntime.as_bytes()
    };
    #[cfg(not(unix))]
    let root_bytes = vimruntime.to_string_lossy().into_owned();
    #[cfg(not(unix))]
    let root_bytes = root_bytes.as_bytes();
    is_upstream_runtime_ft_syntax_indent_under_root(raw, root_bytes)
}

/// Returns `true` if `raw` points to one of the upstream `$VIMRUNTIME/plugin/{editorconfig,man,net,osc52,shada,spellfile}.lua`
/// files that Steel mode replaces with native Steel/Rust equivalents.
pub(crate) fn is_steel_replaced_runtime_plugin_bytes(raw: &[u8]) -> bool {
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
        return matches_replaced_plugin_under_root(raw, root_bytes);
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

/// Returns `true` if `raw` points to upstream `$VIMRUNTIME/plugin/matchparen.vim`,
/// which is replaced by `runtime_rs::plugins::matchparen` in Steel mode (RS-154).
pub(crate) fn is_steel_replaced_matchparen_bytes(raw: &[u8]) -> bool {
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
        return matches_subdir_under_root(raw, root_bytes, b"plugin") == Some(b"matchparen.vim");
    }
    raw.ends_with(b"/runtime/plugin/matchparen.vim")
}

/// Returns `Some(ft)` if `raw` points to an upstream `$VIMRUNTIME/ftplugin/<ft>.lua`
/// file replaced by native Rust/Vimscript handling in Steel mode.
pub(crate) fn steel_replaced_runtime_ftplugin_name(raw: &[u8]) -> Option<&'static str> {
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
        return matches_replaced_ftplugin_under_root(raw, root_bytes);
    }
    for &(name, ft) in &STEEL_REPLACED_RUNTIME_FTPLUGINS {
        let mut suffix = Vec::with_capacity(b"/runtime/ftplugin/".len() + name.len());
        suffix.extend_from_slice(b"/runtime/ftplugin/");
        suffix.extend_from_slice(name);
        if raw.ends_with(&suffix) {
            return Some(ft);
        }
    }
    if raw.ends_with(b"/runtime/indent/query.lua") {
        return Some("indent/query");
    }
    if raw.ends_with(b"/runtime/syntax/query.lua") {
        return Some("syntax/query");
    }
    if raw.ends_with(b"/runtime/syntax/tutor.lua") {
        return Some("syntax/tutor");
    }
    None
}

fn start_steel_ts_ftplugin(lang: &str) {
    crate::upcalls_l8_l9::ts_start_in_editor(0, lang);
}

/// Execute the native Rust/Steel/Vimscript equivalent of an upstream `$VIMRUNTIME/ftplugin/<ft>.lua`
/// (or `indent/query.lua`, `syntax/query.lua`) file in Steel mode without invoking Lua.
pub(crate) fn run_steel_replaced_ftplugin(ft: &str) {
    match ft {
        "lua" => {
            start_steel_ts_ftplugin("lua");
            for cmd in [
                c"let &l:includeexpr = 'v:steel.rvim_ft_lua_includeexpr(v:fname)'",
                c"let &l:omnifunc = 'v:steel.rvim_ft_lua_omnifunc'",
                c"let &l:foldexpr = 'v:steel.rvim_ft_ts_foldexpr()'",
                c"let b:undo_ftplugin = get(b:, 'undo_ftplugin', '') .. \"\\n call v:steel.rvim_ft_ts_stop()\\n setl omnifunc< foldexpr< includeexpr<\"",
            ] {
                // SAFETY: Static NUL-terminated Vimscript command executed on the editor thread.
                unsafe {
                    crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(cmd.as_ptr().cast());
                }
            }
        }
        "markdown" => {
            start_steel_ts_ftplugin("markdown");
            for cmd in [
                c"nnoremap <buffer><silent> gO <Cmd>call v:steel.rvim_ft_show_toc('markdown')<CR>",
                c"nnoremap <buffer> ]] <Cmd>call v:steel.rvim_ft_jump_heading('markdown', 1)<CR>",
                c"nnoremap <buffer> [[ <Cmd>call v:steel.rvim_ft_jump_heading('markdown', -1)<CR>",
                c"let b:undo_ftplugin = get(b:, 'undo_ftplugin', '') .. \"\\n call v:steel.rvim_ft_ts_stop()\\n sil! exe 'nunmap <buffer> gO'\\n sil! exe 'nunmap <buffer> ]]' | sil! exe 'nunmap <buffer> [['\"",
            ] {
                // SAFETY: Static NUL-terminated Vimscript command executed on the editor thread.
                unsafe {
                    crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(cmd.as_ptr().cast());
                }
            }
        }
        "help" => {
            start_steel_ts_ftplugin("vimdoc");
            for cmd in [
                c"nnoremap <buffer><silent> gO <Cmd>call v:steel.rvim_ft_show_toc('help')<CR>",
                c"nnoremap <buffer> ]] <Cmd>call v:steel.rvim_ft_jump_heading('help', 1)<CR>",
                c"nnoremap <buffer> [[ <Cmd>call v:steel.rvim_ft_jump_heading('help', -1)<CR>",
                c"nnoremap <buffer> g== <Cmd>call v:steel.rvim_ft_help_runnable()<CR>",
                c"let b:undo_ftplugin = get(b:, 'undo_ftplugin', '') .. \"\\n sil! exe 'nunmap <buffer> gO' | sil! exe 'nunmap <buffer> g=='\\n sil! exe 'nunmap <buffer> ]]' | sil! exe 'nunmap <buffer> [['\\n call v:steel.rvim_ft_ts_stop()\"",
            ] {
                // SAFETY: Static NUL-terminated Vimscript command executed on the editor thread.
                unsafe {
                    crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(cmd.as_ptr().cast());
                }
            }
        }
        "checkhealth" => {
            for cmd in [
                c"nnoremap <buffer><silent> gO <Cmd>call v:steel.rvim_ft_show_toc('checkhealth')<CR>",
                c"nnoremap <buffer> ]] <Cmd>call v:steel.rvim_ft_jump_heading('checkhealth', 1)<CR>",
                c"nnoremap <buffer> [[ <Cmd>call v:steel.rvim_ft_jump_heading('checkhealth', -1)<CR>",
                c"let &l:tags = join(map(nvim_get_runtime_file('doc/tags doc/tags-??', v:true), {_, p -> escape(fnameescape(p), ',')}), ',')",
                c"let b:undo_ftplugin = get(b:, 'undo_ftplugin', '') .. \"\\n sil! exe 'nunmap <buffer> gO'\\n sil! exe 'nunmap <buffer> ]]' | sil! exe 'nunmap <buffer> [['\\n setlocal tags<\"",
            ] {
                // SAFETY: Static NUL-terminated Vimscript command executed on the editor thread.
                unsafe {
                    crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(cmd.as_ptr().cast());
                }
            }
        }
        "query" => {
            // SAFETY: Static NUL-terminated Vimscript expression evaluated on the editor thread.
            let did = unsafe {
                crate::upcalls_l4_eval::reovim_upcall_l4e_x_eval_to_number(
                    c"get(b:, 'did_ftplugin', 0)".as_ptr().cast_mut().cast(),
                    false,
                )
            };
            if did == 1 {
                return;
            }
            start_steel_ts_ftplugin("query");
            for cmd in [
                c"let &l:omnifunc = 'v:steel.rvim_ft_query_omnifunc'",
                c"setlocal iskeyword+=.",
                c"runtime! ftplugin/lisp.vim",
                c"let b:undo_ftplugin = get(b:, 'undo_ftplugin', '') .. \"\\n setl omnifunc< iskeyword< | call v:steel.rvim_ft_ts_stop()\"",
            ] {
                // SAFETY: Static NUL-terminated Vimscript command executed on the editor thread.
                unsafe {
                    crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(cmd.as_ptr().cast());
                }
            }
        }
        "indent/query" => {
            // SAFETY: Static NUL-terminated Vimscript command executed on the editor thread.
            unsafe {
                crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(
                    c"runtime! indent/lisp.vim".as_ptr().cast(),
                );
            }
        }
        "syntax/query" => {
            // SAFETY: Static NUL-terminated Vimscript command executed on the editor thread.
            unsafe {
                crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(
                    c"runtime! syntax/lisp.vim".as_ptr().cast(),
                );
            }
        }
        "syntax/tutor" => {
            // SAFETY: Static NUL-terminated Vimscript command executed on the editor thread.
            unsafe {
                crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(
                    c"syntax match tutorExpect /^--->.*$/".as_ptr().cast(),
                );
            }
        }
        "c" => {
            let cmd = if Path::new("/usr/include").is_dir() {
                c"let &l:commentstring = '// %s' | let &l:define = '^\\s*#\\s*define' | let &l:include = '^\\s*#\\s*include' | setlocal path^=/usr/include path-=. path^=. | let b:undo_ftplugin = get(b:, 'undo_ftplugin', '') .. \"\\n setl commentstring< define< include< path<\""
            } else {
                c"let &l:commentstring = '// %s' | let &l:define = '^\\s*#\\s*define' | let &l:include = '^\\s*#\\s*include' | let b:undo_ftplugin = get(b:, 'undo_ftplugin', '') .. \"\\n setl commentstring< define< include< path<\""
            };
            // SAFETY: Static NUL-terminated Vimscript command executed on the editor thread.
            unsafe {
                crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(cmd.as_ptr().cast());
            }
        }
        "arduino" | "ch" | "cs" | "d" | "dot" | "faust" | "glsl" | "indent" | "objc" | "stata"
        | "supercollider" | "swift" | "xs" => {
            // SAFETY: Static NUL-terminated Vimscript command executed on the editor thread.
            unsafe {
                crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(
                    c"setlocal commentstring=//\\ %s | let b:undo_ftplugin = get(b:, 'undo_ftplugin', '') .. \"\\n setl commentstring<\""
                        .as_ptr()
                        .cast(),
                );
            }
        }
        _ => {}
    }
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
        crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(cmd.as_ptr().cast());
    }
}

/// Register the Steel file executor provided by the Steel runtime crate/module.
#[allow(dead_code)]
pub fn register_file_executor(exec: SteelFileExecutor) {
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
#[cfg(any(feature = "steel", test))]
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

#[cfg(any(feature = "steel", test))]
static RTP_SPLITS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
#[cfg(any(feature = "steel", test))]
static MODULE_PROBES: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Dump Steel `require` resolution counters if `RVI_STEEL_REQUIRE_STATS_PATH` is set.
#[cfg(feature = "steel")]
pub(crate) fn dump_require_stats() {
    if let Some(path) = std::env::var_os("RVI_STEEL_REQUIRE_STATS_PATH")
        && !path.is_empty()
    {
        let splits = RTP_SPLITS.load(Ordering::Relaxed);
        let probes = MODULE_PROBES.load(Ordering::Relaxed);
        let _ = std::fs::write(
            path,
            format!("{{\"rtp_splits\":{splits},\"module_probes\":{probes}}}\n"),
        );
    }
}

/// Parse Vim's comma-separated `&runtimepath` string (respecting `\,` escapes).
#[cfg(any(feature = "steel", test))]
pub(crate) fn split_rtp_entries(rtp: &str) -> Vec<PathBuf> {
    RTP_SPLITS.fetch_add(1, Ordering::Relaxed);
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
#[cfg(any(feature = "steel", test))]
pub fn resolve_module_in_roots(roots: &[PathBuf], spec: &str) -> Option<PathBuf> {
    let spec = validate_module_spec(spec)?;
    for root in roots {
        let scm_root = root.join("scm");
        if is_queries_path(&scm_root) {
            continue;
        }
        let direct = scm_root.join(format!("{spec}.scm"));
        MODULE_PROBES.fetch_add(1, Ordering::Relaxed);
        if !is_queries_path(&direct) && direct.is_file() {
            return Some(direct);
        }
        let nested = scm_root.join(spec).join("init.scm");
        MODULE_PROBES.fetch_add(1, Ordering::Relaxed);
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
    let mut entries: Vec<(PathBuf, bool)> = rd
        .filter_map(|e| {
            let e = e.ok()?;
            let ty = e.file_type().ok()?;
            let path = e.path();
            // `file_type` does not follow symlinks; only a link needs the extra stat.
            let is_dir = ty.is_dir() || (ty.is_symlink() && path.is_dir());
            Some((path, is_dir))
        })
        .collect();
    entries.sort_unstable();
    for (path, is_dir) in entries {
        if is_queries_path(&path) {
            continue;
        }
        if is_dir {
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

/// `&runtimepath` roots and resolved `require` paths, kept until the option text changes.
#[cfg(feature = "steel")]
struct RequireCache {
    rtp: Box<[u8]>,
    roots: std::sync::Arc<[PathBuf]>,
    /// `spec -> canonical path` for modules that were found. Misses are not stored, so a
    /// module file created later is still found; like Lua's `package.loaded`, a hit is
    /// kept until `&runtimepath` changes.
    hits: std::collections::HashMap<Box<str>, PathBuf>,
}

#[cfg(feature = "steel")]
thread_local! {
    static REQUIRE_CACHE: core::cell::RefCell<Option<RequireCache>> =
        const { core::cell::RefCell::new(None) };
}

/// Run `f` on the cache for the current `&runtimepath`, rebuilding it if the option changed.
///
/// # Safety
/// Must be called on the main editor thread while `p_rtp` is initialized.
#[cfg(feature = "steel")]
unsafe fn with_require_cache<R>(f: impl FnOnce(&mut RequireCache) -> R) -> Option<R> {
    // SAFETY: `p_rtp` is a NUL-terminated global string pointer maintained on the main thread.
    let raw = unsafe { *(&raw const crate::startup::globals_retired::p_rtp).cast::<*const u8>() };
    if raw.is_null() {
        return None;
    }
    // SAFETY: `raw` is non-null and NUL-terminated by the option subsystem.
    let rtp = unsafe { CStr::from_ptr(raw.cast()) }.to_bytes();
    REQUIRE_CACHE.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.as_ref().is_none_or(|c| *c.rtp != *rtp) {
            let text = core::str::from_utf8(rtp).ok()?;
            *slot = Some(RequireCache {
                rtp: rtp.into(),
                roots: split_rtp_entries(text).into(),
                hits: std::collections::HashMap::new(),
            });
        }
        slot.as_mut().map(f)
    })
}

/// Read the editor's live `&runtimepath` roots.
///
/// # Safety
/// Must be called on the main editor thread while `p_rtp` is initialized.
#[cfg(feature = "steel")]
pub unsafe fn runtimepath_roots() -> Option<std::sync::Arc<[PathBuf]>> {
    // SAFETY: The caller guarantees live runtimepath access on the main thread.
    unsafe { with_require_cache(|c| c.roots.clone()) }
}

/// Resolve a Steel module against the editor's live `&runtimepath`. The result is
/// canonical, so the Steel compiler does not need to `realpath` it again.
///
/// # Safety
/// Must be called on the main editor thread while `p_rtp` is initialized.
#[cfg(feature = "steel")]
pub unsafe fn resolve_rtp_module(spec: &str) -> Option<PathBuf> {
    // SAFETY: The caller guarantees live runtimepath access on the main thread.
    unsafe {
        with_require_cache(|c| {
            if let Some(hit) = c.hits.get(spec) {
                return Some(hit.clone());
            }
            let found = resolve_module_in_roots(&c.roots, spec)?;
            let canonical = std::fs::canonicalize(&found).unwrap_or(found);
            c.hits.insert(spec.into(), canonical.clone());
            Some(canonical)
        })
    }
    .flatten()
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

    static VIMRUNTIME_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn syntax_qf_replacement_matches_only_vimruntime_file() {
        let _guard = VIMRUNTIME_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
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
        let _guard = VIMRUNTIME_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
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

    #[test]
    fn steel_replaced_runtime_ftplugins_matches_upstream_only() {
        let _guard = VIMRUNTIME_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for (name, ft) in [
            ("lua.lua", "lua"),
            ("markdown.lua", "markdown"),
            ("help.lua", "help"),
            ("checkhealth.lua", "checkhealth"),
            ("query.lua", "query"),
            ("c.lua", "c"),
            ("swift.lua", "swift"),
        ] {
            let p = format!("/opt/nvim/runtime/ftplugin/{name}");
            assert_eq!(
                steel_replaced_runtime_ftplugin_name(p.as_bytes()),
                Some(ft),
                "expected {p} to match {ft}"
            );
            assert_eq!(
                matches_replaced_ftplugin_under_root(
                    format!("/tmp/vimrt/ftplugin/{name}").as_bytes(),
                    b"/tmp/vimrt/",
                ),
                Some(ft)
            );
        }
        assert_eq!(
            steel_replaced_runtime_ftplugin_name(b"/opt/nvim/runtime/ftplugin/lua.vim"),
            None
        );
        assert_eq!(
            matches_replaced_ftplugin_under_root(
                b"/home/user/.config/rvim/ftplugin/lua.lua",
                b"/tmp/vimrt",
            ),
            None
        );
        // When VIMRUNTIME is set, third-party paths containing `/runtime/ftplugin/*.lua`
        // must NOT be intercepted via suffix fallback.
        assert_eq!(
            matches_replaced_ftplugin_under_root(
                b"/home/user/.local/share/pack/thirdparty/runtime/ftplugin/c.lua",
                b"/tmp/vimrt",
            ),
            None
        );
        assert!(!matches_replaced_plugin_under_root(
            b"/home/user/.local/share/pack/thirdparty/runtime/plugin/man.lua",
            b"/tmp/vimrt",
        ));
        assert_eq!(
            matches_replaced_ftplugin_under_root(b"/tmp/vimrt/syntax/tutor.lua", b"/tmp/vimrt"),
            Some("syntax/tutor")
        );
        assert!(!is_upstream_runtime_ft_syntax_indent_under_root(
            b"/tmp/vimrt/ftplugin/checkhealth.lua",
            b"/tmp/vimrt"
        ));
        assert!(!is_upstream_runtime_ft_syntax_indent_under_root(
            b"/tmp/vimrt/ftplugin/nvim-pack.lua",
            b"/tmp/vimrt"
        ));
        assert!(is_upstream_runtime_ft_syntax_indent_under_root(
            b"/tmp/vimrt/ftplugin/future_lang.lua",
            b"/tmp/vimrt"
        ));
        assert!(is_upstream_runtime_ft_syntax_indent_under_root(
            b"/tmp/vimrt/syntax/future_syn.lua",
            b"/tmp/vimrt"
        ));
        assert!(is_upstream_runtime_ft_syntax_indent_under_root(
            b"/tmp/vimrt/indent/future_ind.lua",
            b"/tmp/vimrt"
        ));
        assert!(!is_upstream_runtime_ft_syntax_indent_under_root(
            b"/home/user/my/runtime/ftplugin/c.lua",
            b"/tmp/vimrt"
        ));
    }

    #[test]
    fn upstream_runtime_ft_syntax_indent_requires_nonempty_vimruntime() {
        let _guard = VIMRUNTIME_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let prev = std::env::var_os("VIMRUNTIME");
        // SAFETY: Test-only env restoration in unit test.
        unsafe { std::env::remove_var("VIMRUNTIME") };
        assert!(!is_upstream_runtime_ft_syntax_indent_lua_bytes(
            b"/opt/nvim/runtime/ftplugin/future_lang.lua"
        ));
        // SAFETY: Test-only env restoration in unit test.
        unsafe { std::env::set_var("VIMRUNTIME", "") };
        assert!(!is_upstream_runtime_ft_syntax_indent_lua_bytes(
            b"/opt/nvim/runtime/syntax/future_syn.lua"
        ));
        // SAFETY: Test-only env restoration in unit test.
        unsafe { std::env::set_var("VIMRUNTIME", "/opt/rvi/share/nvim/runtime") };
        assert!(is_upstream_runtime_ft_syntax_indent_lua_bytes(
            b"/opt/rvi/share/nvim/runtime/ftplugin/future_lang.lua"
        ));
        assert!(!is_upstream_runtime_ft_syntax_indent_lua_bytes(
            b"/opt/rvi/share/nvim/runtime/ftplugin/checkhealth.lua"
        ));
        assert!(!is_upstream_runtime_ft_syntax_indent_lua_bytes(
            b"/opt/rvi/share/nvim/runtime/ftplugin/nvim-pack.lua"
        ));
        assert!(!is_upstream_runtime_ft_syntax_indent_lua_bytes(
            b"/Users/dev/plugins/custom/runtime/ftplugin/future_lang.lua"
        ));
        // SAFETY: Test-only env restoration in unit test.
        unsafe {
            match prev {
                Some(v) => std::env::set_var("VIMRUNTIME", v),
                None => std::env::remove_var("VIMRUNTIME"),
            }
        }
    }
}
