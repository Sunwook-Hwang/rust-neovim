//! Owner C (f1): runtimepath `.scm` sourcing and the `scm/` module loader.
//!
//! Tree-sitter query files also use the `.scm` extension under `queries/`. Every helper
//! in this module rejects paths containing a `queries` component so query files are never
//! sourced or resolved as Steel scripts.

use core::ffi::CStr;
use std::path::{Component, Path, PathBuf};

use steel::rerrs::ErrorKind;

use super::SteelErr;

/// Returns `true` if any component of `path` is `queries` (case-insensitive on ASCII).
pub(crate) fn is_queries_path(path: &Path) -> bool {
    path.components().any(|comp| match comp {
        Component::Normal(seg) => seg
            .to_str()
            .is_some_and(|s| s.eq_ignore_ascii_case("queries")),
        _ => false,
    })
}

/// Validate a Steel module specifier such as `"foo/bar"`.
///
/// Rejects empty specs, leading or trailing `/`, empty segments, `.` / `..` traversal,
/// NUL bytes, backslashes, and any `queries` segment.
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

/// Collect existing `<root>/scm` directories across `roots` in runtimepath order,
/// excluding any `queries/` path.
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
    entries.sort_unstable();
    for path in entries {
        if is_queries_path(&path) {
            continue;
        }
        if path.is_dir() {
            collect_scm_recursive(&path, out);
        } else if path.is_file()
            && path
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
pub(crate) fn collect_plugin_scm_files(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for root in roots {
        let plugin_dir = root.join("plugin");
        if !is_queries_path(&plugin_dir) && plugin_dir.is_dir() {
            collect_scm_recursive(&plugin_dir, &mut out);
        }
    }
    out
}

/// Source a `.scm` file through the Steel runtime, rejecting any tree-sitter `queries/` path.
pub(crate) fn source_scm_file(path: &Path) -> Result<(), SteelErr> {
    if is_queries_path(path) {
        return Err(SteelErr::new(
            ErrorKind::Generic,
            format!(
                "steel: refusing to source tree-sitter query file '{}'",
                path.display()
            ),
        ));
    }
    super::eval_file(path)
}

/// Resolve a Steel module against the editor's live `&runtimepath`.
///
/// # Safety
/// Must be called on the main editor thread while `p_rtp` is initialized.
pub(crate) unsafe fn resolve_rtp_module(spec: &str) -> Option<PathBuf> {
    // SAFETY: `p_rtp` is a NUL-terminated global string pointer maintained on the main thread.
    let raw = unsafe { *(&raw const crate::startup::globals_retired::p_rtp).cast::<*const u8>() };
    if raw.is_null() {
        return None;
    }
    // SAFETY: `raw` is non-null and NUL-terminated by the option subsystem.
    let rtp = unsafe { CStr::from_ptr(raw.cast()) }.to_str().ok()?;
    let roots = split_rtp_entries(rtp);
    resolve_module_in_roots(&roots, spec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("rvi-steel-loader-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn rejects_queries_paths() {
        assert!(is_queries_path(Path::new(
            "/rtp/queries/lua/highlights.scm"
        )));
        assert!(is_queries_path(Path::new("queries/c/folds.scm")));
        assert!(is_queries_path(Path::new("/rtp/QUERIES/rust/locals.scm")));
        assert!(is_queries_path(Path::new("/rtp/plugin/queries/skip.scm")));

        assert!(!is_queries_path(Path::new("/rtp/plugin/demo.scm")));
        assert!(!is_queries_path(Path::new("/rtp/scm/rvim/keymap.scm")));
        assert!(!is_queries_path(Path::new("/rtp/scm/my_queries.scm")));
    }

    #[test]
    fn validates_module_specs() {
        assert_eq!(validate_module_spec("alpha"), Some("alpha"));
        assert_eq!(validate_module_spec("foo/bar"), Some("foo/bar"));
        assert_eq!(
            validate_module_spec("rvim/keymap/core"),
            Some("rvim/keymap/core")
        );

        assert_eq!(validate_module_spec(""), None);
        assert_eq!(validate_module_spec("/abs"), None);
        assert_eq!(validate_module_spec("trailing/"), None);
        assert_eq!(validate_module_spec("foo//bar"), None);
        assert_eq!(validate_module_spec("."), None);
        assert_eq!(validate_module_spec("foo/./bar"), None);
        assert_eq!(validate_module_spec(".."), None);
        assert_eq!(validate_module_spec("foo/../bar"), None);
        assert_eq!(validate_module_spec("foo\0bar"), None);
        assert_eq!(validate_module_spec("a\\b"), None);
        assert_eq!(validate_module_spec("queries"), None);
        assert_eq!(validate_module_spec("queries/lua"), None);
        assert_eq!(validate_module_spec("foo/queries/bar"), None);
        assert_eq!(validate_module_spec("QUERIES/lua"), None);
    }

    #[test]
    fn splits_rtp_entries_with_escaped_commas() {
        assert_eq!(
            split_rtp_entries(r"/a/one,/b/two\,comma,/c/three"),
            vec![
                PathBuf::from("/a/one"),
                PathBuf::from("/b/two,comma"),
                PathBuf::from("/c/three"),
            ]
        );
        assert_eq!(
            split_rtp_entries(",/first,,/second,"),
            vec![PathBuf::from("/first"), PathBuf::from("/second")]
        );
        assert_eq!(
            split_rtp_entries(r"/dir\x/sub"),
            vec![PathBuf::from(r"/dir\x/sub")]
        );
        assert_eq!(
            split_rtp_entries(r"/trailing\"),
            vec![PathBuf::from(r"/trailing\")]
        );
        assert!(split_rtp_entries("").is_empty());
    }

    #[test]
    fn resolves_modules_in_rtp_order_and_prefers_direct_over_init() {
        let base = temp_dir("resolve");
        let rtp1 = base.join("rtp1");
        let rtp2 = base.join("rtp2");
        let query_root = base.join("queries").join("fake");

        fs::create_dir_all(rtp1.join("scm/both")).unwrap();
        fs::create_dir_all(rtp1.join("scm/nested")).unwrap();
        fs::create_dir_all(rtp2.join("scm")).unwrap();
        fs::create_dir_all(query_root.join("scm")).unwrap();

        let direct = rtp1.join("scm/both.scm");
        let direct_init = rtp1.join("scm/both/init.scm");
        let nested_init = rtp1.join("scm/nested/init.scm");
        let rtp2_both = rtp2.join("scm/both.scm");
        let rtp2_only = rtp2.join("scm/beta.scm");
        let in_queries = query_root.join("scm/hidden.scm");

        for p in [
            &direct,
            &direct_init,
            &nested_init,
            &rtp2_both,
            &rtp2_only,
            &in_queries,
        ] {
            fs::write(p, "; scm\n").unwrap();
        }

        let roots = vec![rtp1, rtp2, query_root];
        assert_eq!(resolve_module_in_roots(&roots, "both"), Some(direct));
        assert_eq!(resolve_module_in_roots(&roots, "nested"), Some(nested_init));
        assert_eq!(resolve_module_in_roots(&roots, "beta"), Some(rtp2_only));
        assert_eq!(resolve_module_in_roots(&roots, "hidden"), None);
        assert_eq!(resolve_module_in_roots(&roots, "missing"), None);
        assert_eq!(
            resolve_module_in_roots(&roots, "queries/lua/highlights"),
            None
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn collects_scm_dirs_and_plugin_scm_files_excluding_queries() {
        let base = temp_dir("collect");
        let rtp1 = base.join("rtp1");
        let rtp2 = base.join("rtp2");
        let rtp3 = base.join("rtp3_no_scm");
        let query_root = base.join("queries");

        fs::create_dir_all(rtp1.join("scm")).unwrap();
        fs::create_dir_all(rtp1.join("plugin/sub")).unwrap();
        fs::create_dir_all(rtp1.join("plugin/queries")).unwrap();
        fs::create_dir_all(rtp1.join("queries/lua")).unwrap();
        fs::create_dir_all(rtp2.join("scm")).unwrap();
        fs::create_dir_all(rtp2.join("plugin")).unwrap();
        fs::create_dir_all(&rtp3).unwrap();
        fs::create_dir_all(query_root.join("scm")).unwrap();
        fs::create_dir_all(query_root.join("plugin")).unwrap();

        let plug_a = rtp1.join("plugin/a.scm");
        let plug_b = rtp1.join("plugin/sub/b.scm");
        let plug_c = rtp2.join("plugin/c.scm");
        let plug_lua = rtp1.join("plugin/ignored.lua");
        let query_in_plug = rtp1.join("plugin/queries/skip.scm");
        let query_in_rtp = rtp1.join("queries/lua/highlights.scm");
        let query_root_plug = query_root.join("plugin/skip.scm");

        for p in [
            &plug_a,
            &plug_b,
            &plug_c,
            &plug_lua,
            &query_in_plug,
            &query_in_rtp,
            &query_root_plug,
        ] {
            fs::write(p, "; file\n").unwrap();
        }

        let roots = vec![rtp1.clone(), rtp2.clone(), rtp3, query_root];
        assert_eq!(
            collect_scm_dirs(&roots),
            vec![rtp1.join("scm"), rtp2.join("scm")]
        );
        assert_eq!(
            collect_plugin_scm_files(&roots),
            vec![plug_a, plug_b, plug_c]
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn source_scm_file_rejects_queries_paths() {
        let abs_err = source_scm_file(Path::new("/rtp/queries/lua/highlights.scm")).unwrap_err();
        assert!(
            abs_err.to_string().contains("query"),
            "unexpected error for queries path: {abs_err}"
        );

        let rel_err = source_scm_file(Path::new("queries/lua/highlights.scm")).unwrap_err();
        assert!(
            rel_err.to_string().contains("query"),
            "unexpected error for relative queries path: {rel_err}"
        );

        // Non-queries path delegates to `super::eval_file` instead of returning the query guard error.
        if let Err(err) = source_scm_file(Path::new("/rtp/plugin/demo.scm")) {
            assert!(
                !err.to_string()
                    .contains("refusing to source tree-sitter query"),
                "valid plugin path should not trip the queries guard: {err}"
            );
        }
    }
}
