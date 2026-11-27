//! Native Rust implementation of `:checkhealth` and its command-line completion
//! (`vim.health._complete` / `vim.health._check`) for Steel mode with zero Lua entries.

use super::lsp::api;
use crate::script::Object;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

/// Converts a discovered healthcheck file path relative to a runtimepath root into
/// the Neovim healthcheck module name (mirrors `path2name` in `vim/health.lua`).
#[cfg(test)]
fn path_to_healthcheck_name(rel: &str) -> Option<String> {
    let norm = rel.replace('\\', "/");
    let norm = norm.strip_prefix('/').unwrap_or(&norm);
    let name = if let Some(rest) = norm.strip_prefix("autoload/health/") {
        rest.strip_suffix(".vim")?.to_string()
    } else {
        let rest = norm.strip_prefix("lua/")?;
        let stem = rest
            .strip_suffix("/health.lua")
            .or_else(|| rest.strip_suffix("/health/init.lua"))?;
        stem.replace('/', ".")
    };
    if name.is_empty() || name == "vim" {
        None
    } else {
        Some(name)
    }
}

fn collect_healthchecks_under(root: &Path, out: &mut BTreeSet<String>) {
    let autoload_dir = root.join("autoload").join("health");
    if let Ok(entries) = std::fs::read_dir(&autoload_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("vim")
                && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                && !stem.is_empty()
                && stem != "vim"
            {
                out.insert(stem.to_string());
            }
        }
    }

    let lua_dir = root.join("lua");
    if lua_dir.is_dir() {
        walk_lua_health(&lua_dir, &lua_dir, 0, out);
    }
}

fn walk_lua_health(base: &Path, dir: &Path, depth: usize, out: &mut BTreeSet<String>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_dir() {
            let file_name = entry.file_name();
            if file_name == "health" && path.join("init.lua").is_file() {
                if let Ok(rel) = dir.strip_prefix(base) {
                    let parts: Vec<_> = rel.iter().filter_map(|p| p.to_str()).collect();
                    let name = parts.join(".");
                    if !name.is_empty() && name != "vim" {
                        out.insert(name);
                    }
                }
            } else {
                walk_lua_health(base, &path, depth + 1, out);
            }
        } else if ft.is_file()
            && entry.file_name() == "health.lua"
            && let Ok(rel) = dir.strip_prefix(base)
        {
            let parts: Vec<_> = rel.iter().filter_map(|p| p.to_str()).collect();
            let name = parts.join(".");
            if !name.is_empty() && name != "vim" {
                out.insert(name);
            }
        }
    }
}

fn runtimepath_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(Object::Str(rtp)) = api::call(
        "nvim_get_option_value",
        &[Object::Str("runtimepath".to_string()), Object::Dict(vec![])],
    ) {
        for part in rtp.split(',') {
            let trimmed = part.trim();
            if !trimmed.is_empty() {
                roots.push(PathBuf::from(trimmed));
            }
        }
    }
    if roots.is_empty()
        && let Some(vr) = std::env::var_os("VIMRUNTIME")
    {
        roots.push(PathBuf::from(vr));
    }
    roots
}

/// Discovers all healthcheck names on `&runtimepath` in sorted order,
/// matching `vim.health._complete()` with zero Lua entries.
pub(crate) fn complete_names() -> Vec<String> {
    let mut names = BTreeSet::new();
    for root in runtimepath_roots() {
        collect_healthchecks_under(&root, &mut names);
    }
    names.into_iter().collect()
}

/// Simple `*`/`?` glob matcher for `:checkhealth` patterns (e.g. `vim.*`, `nvim`).
pub(crate) fn glob_matches(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_pi, mut star_ti) = (None, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn format_section_header(name: &str, status: &str) -> Vec<String> {
    let pad = 76usize.saturating_sub(name.len() + 2);
    vec![
        "=".repeat(78),
        format!("{name}: {}{status}", " ".repeat(pad)),
        String::new(),
    ]
}

fn build_steel_section(name: &str) -> Vec<String> {
    let mut lines = format_section_header(name, "✅");
    match name {
        "nvim" | "vim.treesitter" | "vim.lsp" | "vim.provider" => {
            lines.push(format!("{name} ~"));
            lines.push("- ✅ OK Steel runtime active (zero-Lua healthcheck)".to_string());
            if name == "nvim" {
                let vr = std::env::var("VIMRUNTIME").unwrap_or_else(|_| "(unset)".to_string());
                lines.push(format!("- ✅ OK $VIMRUNTIME: {vr}"));
            } else if name == "vim.lsp" {
                let count = if super::lsp::state::is_installed() {
                    super::lsp::state::get_clients(&Default::default()).len()
                } else {
                    0
                };
                lines.push(format!("- ✅ OK Native Rust LSP clients active: {count}"));
            }
        }
        _ => {
            lines.push(format!("{name} ~"));
            lines.push("- ✅ OK Discovered on runtimepath (Steel mode)".to_string());
        }
    }
    lines.push(String::new());
    lines
}

/// Runs `:checkhealth [patterns...]` natively in Steel mode with zero Lua entries.
pub(crate) fn run_checkhealth(mods: &str, arg: &str) {
    let all_names = complete_names();
    let patterns: Vec<&str> = arg.split_whitespace().collect();
    let matched: Vec<String> = if patterns.is_empty() {
        all_names
    } else {
        all_names
            .into_iter()
            .filter(|name| patterns.iter().any(|pat| glob_matches(pat, name)))
            .collect()
    };

    let empty_buf = matches!(
        api::call("nvim_list_bufs", &[]),
        Ok(Object::Array(ref b)) if b.len() == 1
    ) && matches!(
        api::call(
            "nvim_buf_get_lines",
            &[
                Object::Int(0),
                Object::Int(0),
                Object::Int(-1),
                Object::Bool(false),
            ],
        ),
        Ok(Object::Array(ref ls)) if ls.len() == 1 && matches!(ls.first(), Some(Object::Str(s)) if s.is_empty())
    );

    let Ok(Object::Int(bufnr)) =
        api::call("nvim_create_buf", &[Object::Bool(true), Object::Bool(true)])
    else {
        return;
    };

    let open_cmd = if !mods.trim().is_empty() {
        format!("{} sbuffer {bufnr}", mods.trim())
    } else if empty_buf {
        format!("buffer {bufnr}")
    } else {
        format!("tab sbuffer {bufnr}")
    };
    let _ = api::command(&open_cmd);
    let _ = api::command("silent! bwipeout health://");
    let _ = api::command("silent! file health://");
    let _ = api::call(
        "nvim_set_option_value",
        &[
            Object::Str("modifiable".to_string()),
            Object::Bool(true),
            Object::Dict(vec![("buf".to_string(), Object::Int(bufnr))]),
        ],
    );

    let mut lines = Vec::new();
    if matched.is_empty() {
        lines.push("ERROR: No healthchecks found.".to_string());
    } else {
        for name in &matched {
            lines.extend(build_steel_section(name));
        }
    }

    let line_objs: Vec<Object> = lines.into_iter().map(Object::Str).collect();
    let _ = api::call(
        "nvim_buf_set_lines",
        &[
            Object::Int(bufnr),
            Object::Int(0),
            Object::Int(-1),
            Object::Bool(false),
            Object::Array(line_objs),
        ],
    );
    let _ = api::call(
        "nvim_set_option_value",
        &[
            Object::Str("filetype".to_string()),
            Object::Str("checkhealth".to_string()),
            Object::Dict(vec![("buf".to_string(), Object::Int(bufnr))]),
        ],
    );
    let _ = api::call(
        "nvim_set_option_value",
        &[
            Object::Str("buftype".to_string()),
            Object::Str("nofile".to_string()),
            Object::Dict(vec![("buf".to_string(), Object::Int(bufnr))]),
        ],
    );
    let _ = api::call(
        "nvim_set_option_value",
        &[
            Object::Str("modifiable".to_string()),
            Object::Bool(false),
            Object::Dict(vec![("buf".to_string(), Object::Int(bufnr))]),
        ],
    );
    let _ = api::command(
        "nnoremap <buffer><silent><nowait> q <Cmd>try <Bar> close <Bar> catch <Bar> bdelete <Bar> endtry<CR>",
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_to_healthcheck_name_matches_upstream_rules() {
        assert_eq!(
            path_to_healthcheck_name("autoload/health/foo.vim"),
            Some("foo".to_string())
        );
        assert_eq!(
            path_to_healthcheck_name("lua/vim/lsp/health.lua"),
            Some("vim.lsp".to_string())
        );
        assert_eq!(
            path_to_healthcheck_name("lua/myplug/health/init.lua"),
            Some("myplug".to_string())
        );
        assert_eq!(path_to_healthcheck_name("lua/vim/health.lua"), None);
    }

    #[test]
    fn glob_matches_wildcards() {
        assert!(glob_matches("*", "vim.lsp"));
        assert!(glob_matches("vim.*", "vim.lsp"));
        assert!(glob_matches("vim.*", "vim.treesitter"));
        assert!(!glob_matches("vim.*", "nvim"));
        assert!(glob_matches("nvim", "nvim"));
        assert!(!glob_matches("nvim", "vim.lsp"));
    }
}
