//! Build-time resolver mapping exported C symbol names (`ex_*`, `f_*`, `p_*`,
//! `did_set_*`, `expand_set_*`) to their direct `crate::...` Rust paths inside
//! `crates/core/src/`.
//!
//! Used by `build.rs` so generated dispatch tables (`ex_cmds_defs.rs`,
//! `options_table.rs`, `eval_funcs.rs`) emit direct `use crate::...;` imports
//! instead of `unsafe extern "C"` declarations whenever the target lives in a
//! `pub` / `pub(crate)` reachable module.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct FnSymbol {
    pub mod_path: String,
    pub rust_name: String,
    pub abi: String,
    pub params: Vec<String>,
    pub ret: String,
}

impl FnSymbol {
    pub fn use_stmt(&self, exported_name: &str) -> String {
        if self.rust_name == exported_name {
            format!("use {}::{};", self.mod_path, self.rust_name)
        } else {
            format!(
                "use {}::{} as {};",
                self.mod_path, self.rust_name, exported_name
            )
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct DirectSymbolIndex {
    pub fns: BTreeMap<String, FnSymbol>,
    pub mut_statics: BTreeMap<String, (String, String)>,
    pub const_statics: BTreeMap<String, (String, String)>,
    pub sync_cell_statics: BTreeMap<String, (String, String)>,
}

impl DirectSymbolIndex {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn scan(src_root: &Path) -> Self {
        Self::scan_with_extra(src_root, &[])
    }

    pub fn scan_with_extra(src_root: &Path, extra_libs: &[&Path]) -> Self {
        let mut reachable = BTreeMap::new();
        let state_rs = src_root.join("state.rs");
        let lib_rs = if state_rs.exists() {
            state_rs
        } else {
            src_root.join("lib.rs")
        };
        if !lib_rs.exists() {
            return Self::empty();
        }
        reachable.insert(lib_rs.clone(), "crate".to_owned());
        walk_pub_mods(&lib_rs, "", &mut reachable);
        for extra in extra_libs {
            if extra.is_file() {
                reachable.insert((*extra).to_path_buf(), "crate".to_owned());
                walk_pub_mods(extra, "", &mut reachable);
            }
        }
        // Include globals moved into `crates/base` (re-exported at `crate::startup::globals_retired`).
        let core_globals = src_root.join("startup/globals_retired.rs");
        if !core_globals.is_file() {
            let base_globals = src_root
                .parent()
                .and_then(Path::parent)
                .map(|crates_dir| crates_dir.join("base/src/globals_retired.rs"))
                .expect("crates/base/src/globals_retired.rs path must be resolvable");
            assert!(
                base_globals.is_file(),
                "expected moved globals at {}",
                base_globals.display()
            );
            reachable.insert(base_globals, "crate::startup::globals_retired".to_owned());
        }

        let mut index = Self::default();
        for (file_path, mod_path) in &reachable {
            if file_path
                .strip_prefix(src_root)
                .ok()
                .and_then(|p| p.to_str())
                .is_some_and(|s| s.starts_with("ffi/"))
            {
                continue;
            }
            let Ok(text) = fs::read_to_string(file_path) else {
                continue;
            };
            index_file(&text, mod_path, &mut index);
        }
        index
    }

    pub fn resolve_any_fn(&self, name: &str) -> Option<&FnSymbol> {
        self.fns.get(name)
    }

    pub fn resolve_fn_with_sig(
        &self,
        name: &str,
        abi: &str,
        expected_params: &[&str],
        expected_ret: &str,
    ) -> Option<&FnSymbol> {
        let sym = self.fns.get(name)?;
        if sym.abi != abi {
            return None;
        }
        if sym.params.len() != expected_params.len() {
            return None;
        }
        if sym.ret != expected_ret {
            return None;
        }
        for (actual, expected) in sym.params.iter().zip(expected_params.iter()) {
            if actual != expected {
                return None;
            }
        }
        Some(sym)
    }

    pub fn has_any_statics(&self) -> bool {
        !self.mut_statics.is_empty()
            || !self.const_statics.is_empty()
            || !self.sync_cell_statics.is_empty()
    }

    pub fn is_sync_cell_static(&self, name: &str) -> bool {
        self.sync_cell_statics.contains_key(name)
    }

    pub fn resolve_static(&self, name: &str) -> Option<String> {
        let (mod_path, rust_name) = self
            .mut_statics
            .get(name)
            .or_else(|| self.sync_cell_statics.get(name))
            .or_else(|| self.const_statics.get(name))?;
        if rust_name == name {
            Some(format!("use {mod_path}::{rust_name};"))
        } else {
            Some(format!("use {mod_path}::{rust_name} as {name};"))
        }
    }
}

fn walk_pub_mods(file_path: &Path, mod_prefix: &str, reachable: &mut BTreeMap<PathBuf, String>) {
    let Ok(text) = fs::read_to_string(file_path) else {
        return;
    };
    let is_crate_root = mod_prefix.is_empty();
    let lines: Vec<&str> = text.lines().collect();
    let mut depth: i32 = 0;
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if depth == 0
            && let Some(sub) = parse_mod_decl(trimmed, is_crate_root)
        {
            // Check preceding attribute lines for #[cfg(...)] or #[path = "..."]
            let mut has_cfg = false;
            let mut custom_path: Option<String> = None;
            let mut k = idx;
            while k > 0 {
                k -= 1;
                let prev = lines[k].trim();
                if prev.is_empty() || prev.starts_with("//") {
                    continue;
                }
                if prev.starts_with("#[") {
                    if prev.contains("#[cfg(") {
                        has_cfg = true;
                    }
                    if let Some(p) = extract_attr_string(prev, "path") {
                        custom_path = Some(p);
                    }
                    continue;
                }
                break;
            }
            if !has_cfg {
                let sub_prefix = if mod_prefix.is_empty() {
                    sub.to_owned()
                } else {
                    format!("{mod_prefix}::{sub}")
                };
                if let Some(target) = resolve_mod_file(file_path, sub, custom_path.as_deref())
                    && !reachable.contains_key(&target)
                {
                    reachable.insert(target.clone(), format!("crate::{sub_prefix}"));
                    walk_pub_mods(&target, &sub_prefix, reachable);
                }
            }
        }
        let code_part = line.split("//").next().unwrap_or("");
        depth += code_part.bytes().filter(|&b| b == b'{').count() as i32;
        depth -= code_part.bytes().filter(|&b| b == b'}').count() as i32;
    }
}

fn parse_mod_decl(trimmed: &str, allow_private: bool) -> Option<&str> {
    let rest = trimmed
        .strip_prefix("pub(crate) mod ")
        .or_else(|| trimmed.strip_prefix("pub mod "))
        .or_else(|| {
            allow_private
                .then(|| trimmed.strip_prefix("mod "))
                .flatten()
        })?;
    let name = rest.strip_suffix(';')?.trim();
    if !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        Some(name)
    } else {
        None
    }
}

fn extract_attr_string(attr_line: &str, key: &str) -> Option<String> {
    let pos = attr_line.find(key)?;
    let after = &attr_line[pos + key.len()..];
    let eq = after.find('=')?;
    let after_eq = after[eq + 1..].trim_start();
    let rest = after_eq.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

fn resolve_mod_file(parent_file: &Path, sub: &str, custom_path: Option<&str>) -> Option<PathBuf> {
    let parent_dir = parent_file.parent()?;
    let fname = parent_file.file_name()?.to_str()?;
    let is_dir_root = fname == "lib.rs" || fname == "state.rs" || fname == "mod.rs";
    if let Some(cp) = custom_path {
        if is_dir_root {
            let p = parent_dir.join(cp);
            return p.exists().then_some(p);
        }
        let stem = parent_file.file_stem()?.to_str()?;
        let p1 = parent_dir.join(stem).join(cp);
        if p1.exists() {
            return Some(p1);
        }
        let p2 = parent_dir.join(cp);
        return p2.exists().then_some(p2);
    }
    if is_dir_root {
        let c1 = parent_dir.join(format!("{sub}.rs"));
        if c1.exists() {
            return Some(c1);
        }
        let c2 = parent_dir.join(sub).join("mod.rs");
        return c2.exists().then_some(c2);
    }
    let stem = parent_file.file_stem()?.to_str()?;
    let c1 = parent_dir.join(stem).join(format!("{sub}.rs"));
    if c1.exists() {
        return Some(c1);
    }
    let c2 = parent_dir.join(stem).join(sub).join("mod.rs");
    c2.exists().then_some(c2)
}

fn index_file(text: &str, mod_path: &str, index: &mut DirectSymbolIndex) {
    let lines: Vec<&str> = text.lines().collect();
    let is_api_mod = mod_path.starts_with("crate::api");
    let macro_abis = if is_api_mod {
        scan_api_macro_abis(text)
    } else {
        BTreeMap::new()
    };
    let mut depth: i32 = 0;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if depth == 0 {
            if let Some(sym) = try_parse_pub_mut_static(trimmed) {
                let (has_cfg, exp_name) = scan_preceding_attrs(&lines, i);
                if !has_cfg {
                    let exported = exp_name.unwrap_or_else(|| sym.to_owned());
                    index
                        .mut_statics
                        .entry(exported)
                        .or_insert_with(|| (mod_path.to_owned(), sym.to_owned()));
                }
            } else if let Some((sym, is_sync_cell)) =
                try_parse_pub_const_static(trimmed, lines.get(i + 1).copied())
            {
                let (has_cfg, exp_name) = scan_preceding_attrs(&lines, i);
                if !has_cfg {
                    let exported = exp_name.unwrap_or_else(|| sym.to_owned());
                    let target = if is_sync_cell {
                        &mut index.sync_cell_statics
                    } else {
                        &mut index.const_statics
                    };
                    target
                        .entry(exported)
                        .or_insert_with(|| (mod_path.to_owned(), sym.to_owned()));
                }
            } else if strip_extern_fn(trimmed).is_some()
                || trimmed.starts_with("pub fn did_set_")
                || (is_api_mod
                    && (trimmed.starts_with("pub fn nvim_")
                        || trimmed.starts_with("pub unsafe fn nvim_")))
            {
                let (has_cfg, exp_name) = scan_preceding_attrs(&lines, i);
                if !has_cfg {
                    // Collect signature lines up to '{'
                    let mut sig_buf = String::new();
                    let mut j = i;
                    while j < lines.len() {
                        sig_buf.push_str(lines[j]);
                        sig_buf.push(' ');
                        if lines[j].contains('{') || lines[j].contains(';') {
                            break;
                        }
                        j += 1;
                    }
                    if let Some(brace) = sig_buf.find('{')
                        && let Some(fn_sym) = parse_fn_header(&sig_buf[..brace], mod_path)
                    {
                        let rust_name = fn_sym.rust_name.clone();
                        let exported = exp_name.unwrap_or_else(|| rust_name.clone());
                        index.fns.entry(exported.clone()).or_insert(fn_sym.clone());
                        if is_api_mod
                            && let Some(stripped) = rust_name.strip_prefix("entry_")
                            && stripped != exported
                        {
                            index.fns.entry(stripped.to_owned()).or_insert(fn_sym);
                        }
                    }
                }
            } else if is_api_mod
                && !macro_abis.is_empty()
                && let Some((exported, rust_name, abi)) =
                    try_parse_api_macro_call(trimmed, &macro_abis)
            {
                let params = macro_entry_params(&lines[i..]).unwrap_or_default();
                index.fns.entry(exported).or_insert(FnSymbol {
                    mod_path: mod_path.to_owned(),
                    rust_name,
                    abi,
                    params,
                    ret: String::new(),
                });
            } else if let Some((exported, fn_sym)) = try_parse_option_cb_reexport(trimmed, mod_path)
            {
                let (has_cfg, _) = scan_preceding_attrs(&lines, i);
                if !has_cfg {
                    index.fns.entry(exported).or_insert(fn_sym);
                }
            }
        }
        let code_part = line.split("//").next().unwrap_or("");
        depth += code_part.bytes().filter(|&b| b == b'{').count() as i32;
        depth -= code_part.bytes().filter(|&b| b == b'}').count() as i32;
        i += 1;
    }
}

fn scan_api_macro_abis(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut rest = text;
    while let Some(pos) = rest.find("macro_rules!") {
        let after = rest[pos + "macro_rules!".len()..].trim_start();
        let name_end = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(after.len());
        let name = &after[..name_end];
        if let Some(brace) = after[name_end..].find('{') {
            let body_start = name_end + brace + 1;
            let mut bdepth = 1i32;
            let mut end_rel = after.len();
            for (idx, ch) in after[body_start..].char_indices() {
                match ch {
                    '{' => bdepth += 1,
                    '}' => {
                        bdepth -= 1;
                        if bdepth == 0 {
                            end_rel = body_start + idx;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let body = &after[body_start..end_rel];
            if matches!(
                name,
                "entry"
                    | "api_entry"
                    | "buffer_entry"
                    | "entry_export"
                    | "entry_script"
                    | "api_entry_export"
                    | "buffer_entry_export"
            ) {
                let abi = if body.contains("extern \"C-unwind\"") {
                    "C-unwind"
                } else {
                    "C"
                };
                out.insert(name.to_owned(), abi.to_owned());
            }
            rest = &after[end_rel..];
        } else {
            break;
        }
    }
    out
}

fn try_parse_api_macro_call(
    trimmed: &str,
    macro_abis: &BTreeMap<String, String>,
) -> Option<(String, String, String)> {
    let bang = trimmed.find("!(")?;
    let mname = trimmed[..bang].trim();
    let abi = macro_abis.get(mname)?;
    let args = &trimmed[bang + 2..];
    let first_comma = args.find(',')?;
    let first = args[..first_comma].trim();
    // Pattern 1: entry!("c_sym", rust_fn, ...)
    if let Some(quoted) = first.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        let after_first = args[first_comma + 1..].trim_start();
        let second_end = after_first
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(after_first.len());
        let rust_fn = &after_first[..second_end];
        if !quoted.is_empty() && !rust_fn.is_empty() {
            return Some((quoted.to_owned(), rust_fn.to_owned(), abi.clone()));
        }
        return None;
    }
    // Pattern 2: entry!(rust_fn = "c_sym", ...)
    if let Some((lhs, rhs)) = first.split_once('=') {
        let rust_fn = lhs.trim();
        let quoted = rhs.trim().strip_prefix('"')?.strip_suffix('"')?;
        if !quoted.is_empty()
            && !rust_fn.is_empty()
            && rust_fn
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Some((quoted.to_owned(), rust_fn.to_owned(), abi.clone()));
        }
        return None;
    }
    // Pattern 3: entry!(sym, kernel, ...) where sym is both C name and Rust fn name
    if !first.is_empty()
        && first
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Some((first.to_owned(), first.to_owned(), abi.clone()));
    }
    None
}

fn scan_preceding_attrs(lines: &[&str], idx: usize) -> (bool, Option<String>) {
    let mut has_cfg = false;
    let mut exp_name = None;
    let mut k = idx;
    while k > 0 {
        k -= 1;
        let prev = lines[k].trim();
        if prev.is_empty() || prev.starts_with("//") {
            continue;
        }
        if prev.starts_with("#[") {
            if prev.contains("#[cfg(") {
                has_cfg = true;
            }
            if prev.contains("export_name")
                && let Some(name) = extract_attr_string(prev, "export_name")
            {
                exp_name = Some(name);
            }
            continue;
        }
        break;
    }
    (has_cfg, exp_name)
}

fn try_parse_option_cb_reexport(trimmed: &str, mod_path: &str) -> Option<(String, FnSymbol)> {
    let rest = trimmed
        .strip_prefix("pub(crate) use ")
        .or_else(|| trimmed.strip_prefix("pub use "))?;
    let body = rest.strip_suffix(';')?.trim();
    let (_, alias) = body.rsplit_once(" as ")?;
    let alias = alias.trim();
    if !alias
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return None;
    }
    let (abi, params, ret) = if alias.starts_with("did_set_") {
        (
            "Rust",
            vec!["&mut OptionSet<'_>".to_owned()],
            "Option<OptionError>".to_owned(),
        )
    } else if alias.starts_with("expand_set_") {
        (
            "C",
            vec![
                "*mut c_void".to_owned(),
                "*mut i32".to_owned(),
                "*mut *mut *mut u8".to_owned(),
            ],
            "i32".to_owned(),
        )
    } else {
        return None;
    };
    Some((
        alias.to_owned(),
        FnSymbol {
            mod_path: mod_path.to_owned(),
            rust_name: alias.to_owned(),
            abi: abi.to_owned(),
            params,
            ret,
        },
    ))
}

fn try_parse_pub_mut_static(trimmed: &str) -> Option<&str> {
    let rest = trimmed
        .strip_prefix("pub static mut ")
        .or_else(|| trimmed.strip_prefix("pub(crate) static mut "))?;
    let colon = rest.find(':')?;
    let name = rest[..colon].trim();
    if !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        Some(name)
    } else {
        None
    }
}

fn try_parse_pub_const_static<'a>(
    trimmed: &'a str,
    next_line: Option<&str>,
) -> Option<(&'a str, bool)> {
    let rest = trimmed
        .strip_prefix("pub static ")
        .or_else(|| trimmed.strip_prefix("pub(crate) static "))?;
    if rest.starts_with("mut ") {
        return None;
    }
    let colon = rest.find(':')?;
    let name = rest[..colon].trim();
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return None;
    }
    let ty = rest[colon + 1..].trim_start();
    let ty_head = if ty.is_empty() {
        next_line.map_or("", str::trim_start)
    } else {
        ty
    };
    let is_sync_cell = ty_head.starts_with("SyncCell<")
        || ty_head
            .split('=')
            .next()
            .is_some_and(|lhs| lhs.contains("::SyncCell<"));
    Some((name, is_sync_cell))
}

/// The text after `extern "` of a visible function, `unsafe` or safe: a safe callback has the
/// same type in the generated tables.
/// The parameter types of the entry that starts at `lines`: `entry!("name", name, (a: T, b: U) -> R, body)`.
fn macro_entry_params(lines: &[&str]) -> Option<Vec<String>> {
    let text = lines.iter().take(40).copied().collect::<Vec<_>>().join(" ");
    let args = &text[text.find("!(")? + 2..];
    let list = &args[args.find('(')? + 1..];
    let mut depth = 1i32;
    let end = list.find(|c: char| {
        depth += i32::from(c == '(') - i32::from(c == ')');
        depth == 0
    })?;
    parse_param_types(&list[..end])
}

fn strip_extern_fn(trimmed: &str) -> Option<&str> {
    let rest = trimmed
        .strip_prefix("pub(crate) ")
        .or_else(|| trimmed.strip_prefix("pub "))?;
    rest.strip_prefix("unsafe ")
        .unwrap_or(rest)
        .strip_prefix("extern \"")
}

fn parse_fn_header(header: &str, mod_path: &str) -> Option<FnSymbol> {
    let trimmed = header.trim();
    let (abi, after_abi) = if let Some(rest) = strip_extern_fn(trimmed) {
        let q_end = rest.find('"')?;
        let abi = rest[..q_end].to_owned();
        let after_abi = rest[q_end + 1..].trim_start().strip_prefix("fn ")?;
        (abi, after_abi)
    } else {
        let after_abi = trimmed
            .strip_prefix("pub unsafe fn ")
            .or_else(|| trimmed.strip_prefix("pub fn "))?;
        ("Rust".to_owned(), after_abi)
    };
    let lparen = after_abi.find('(')?;
    let rust_name = after_abi[..lparen].trim().to_owned();
    if rust_name.is_empty()
        || !rust_name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return None;
    }
    // Find matching ')'
    let after_lparen = &after_abi[lparen + 1..];
    let mut pdepth = 1i32;
    let mut rparen = None;
    for (idx, ch) in after_lparen.char_indices() {
        match ch {
            '(' => pdepth += 1,
            ')' => {
                pdepth -= 1;
                if pdepth == 0 {
                    rparen = Some(idx);
                    break;
                }
            }
            _ => {}
        }
    }
    let rparen = rparen?;
    let params_str = &after_lparen[..rparen];
    let after_rparen = after_lparen[rparen + 1..].trim();
    let ret = if let Some(r) = after_rparen.strip_prefix("->") {
        norm_type(r)
    } else {
        "()".to_owned()
    };
    let params = parse_param_types(params_str)?;
    Some(FnSymbol {
        mod_path: mod_path.to_owned(),
        rust_name,
        abi,
        params,
        ret,
    })
}

fn parse_param_types(params_str: &str) -> Option<Vec<String>> {
    let trimmed = params_str.trim();
    if trimmed.is_empty() {
        return Some(Vec::new());
    }
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    for ch in trimmed.chars() {
        match ch {
            '(' | '[' | '<' => {
                depth += 1;
                cur.push(ch);
            }
            ')' | ']' | '>' => {
                depth -= 1;
                cur.push(ch);
            }
            ',' if depth == 0 => {
                if !cur.trim().is_empty() {
                    parts.push(cur.trim().to_owned());
                }
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    if !cur.trim().is_empty() {
        parts.push(cur.trim().to_owned());
    }
    let mut out = Vec::with_capacity(parts.len());
    for part in parts {
        let (_, ty) = part.split_once(':')?;
        out.push(norm_type(ty));
    }
    Some(out)
}

fn norm_type(ty: &str) -> String {
    let collapsed = ty.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .replace("core::ffi::c_void", "c_void")
        .replace("std::ffi::c_void", "c_void")
        .replace("core::ffi::c_int", "i32")
        .replace("c_int", "i32")
}

/// Helper to deduplicate and sort `use` imports cleanly.
pub fn render_sorted_uses(uses: &BTreeSet<String>) -> String {
    let mut out = String::new();
    for u in uses {
        out.push_str(u);
        out.push('\n');
    }
    out
}
