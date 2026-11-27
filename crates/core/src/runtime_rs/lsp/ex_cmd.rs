//! Native Rust implementation of `:lsp {subcmd} {name}?` and its command-line completion,
//! mirroring upstream `runtime/lua/vim/_core/ex_cmd.lua` for Steel mode with zero Lua entries.

use super::{
    ClientId, api,
    state::{self, Bufnr, ClientFilter, ConfigFilter, StartOpts},
};
use crate::script::Object;
use std::collections::BTreeSet;

const SUBCOMMANDS: [&str; 4] = ["disable", "enable", "restart", "stop"];

fn echo_err(msg: &str) {
    let _ = api::call(
        "nvim_echo",
        &[
            Object::Array(vec![Object::Array(vec![Object::Str(msg.to_string())])]),
            Object::Bool(true),
            Object::Dict(vec![("err".to_string(), Object::Bool(true))]),
        ],
    );
}

/// Splits `:lsp` command arguments on ASCII whitespace, honoring backslash escapes
/// (matches `nvim_parse_cmd('lsp ' .. args, {}).args`).
pub(crate) fn parse_fargs(args: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_token = false;
    let mut chars = args.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            in_token = true;
            if let Some(next) = chars.next() {
                cur.push(next);
            } else {
                cur.push('\\');
            }
        } else if ch.is_ascii_whitespace() {
            if in_token {
                out.push(core::mem::take(&mut cur));
                in_token = false;
            }
        } else {
            in_token = true;
            cur.push(ch);
        }
    }
    if in_token {
        out.push(cur);
    }
    out
}

fn escape_completion_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        if ch == ' ' || ch == '\t' {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn current_bufnr() -> Option<Bufnr> {
    match api::call("nvim_get_current_buf", &[]) {
        Ok(Object::Int(n)) => Some(Bufnr(n as i32)),
        _ => None,
    }
}

fn current_filetype() -> String {
    match api::call(
        "nvim_get_option_value",
        &[
            Object::Str("filetype".to_string()),
            Object::Dict(vec![("buf".to_string(), Object::Int(0))]),
        ],
    ) {
        Ok(Object::Str(s)) => s,
        _ => String::new(),
    }
}

fn unique_client_names() -> Vec<String> {
    let mut names = BTreeSet::new();
    for id in state::get_clients(&ClientFilter::default()) {
        if let Some(name) = state::with_client_ref(id, |c| c.name.clone()) {
            names.insert(name);
        }
    }
    names.into_iter().collect()
}

fn checked_enable(names: &[String], enable: bool) {
    for name in names {
        let valid = !name.contains('*') && state::resolved_config(name).ok().flatten().is_some();
        if valid {
            let _ = state::enable(&[name.as_str()], enable);
        } else {
            echo_err(&format!("No client config named '{name}'"));
        }
    }
}

fn ex_lsp_enable(mut config_names: Vec<String>) {
    if config_names.is_empty() {
        let filetype = current_filetype();
        for cfg in state::get_configs(&ConfigFilter::default()) {
            let matches = match cfg.filetypes.as_ref() {
                None => true,
                Some(fts) => fts.iter().any(|ft| ft == &filetype),
            };
            if matches
                && let Some(name) = cfg.name
                && !name.is_empty()
            {
                config_names.push(name);
            }
        }
        if config_names.is_empty() {
            if filetype.is_empty() {
                echo_err("Current buffer has no filetype");
            } else {
                echo_err(&format!("No configs for filetype '{filetype}'"));
            }
            return;
        }
    }
    checked_enable(&config_names, true);
}

fn ex_lsp_disable(mut config_names: Vec<String>) {
    if config_names.is_empty() {
        let Some(buf) = current_bufnr() else {
            echo_err("No configs with clients attached to current buffer");
            return;
        };
        let mut seen = BTreeSet::new();
        for id in state::get_clients(&ClientFilter {
            bufnr: Some(buf),
            ..Default::default()
        }) {
            if let Some(name) = state::with_client_ref(id, |c| c.name.clone())
                && state::resolved_config(&name).ok().flatten().is_some()
                && seen.insert(name.clone())
            {
                config_names.push(name);
            }
        }
        if config_names.is_empty() {
            echo_err("No configs with clients attached to current buffer");
            return;
        }
    }
    checked_enable(&config_names, false);
}

fn resolve_clients(client_names: &[String]) -> Vec<ClientId> {
    if client_names.is_empty() {
        let Some(buf) = current_bufnr() else {
            echo_err("No clients attached to current buffer");
            return Vec::new();
        };
        let clients = state::get_clients(&ClientFilter {
            bufnr: Some(buf),
            ..Default::default()
        });
        if clients.is_empty() {
            echo_err("No clients attached to current buffer");
        }
        return clients;
    }
    let mut out = Vec::new();
    for name in client_names {
        let clients = state::get_clients(&ClientFilter {
            name: Some(name.clone()),
            ..Default::default()
        });
        if clients.is_empty() {
            echo_err(&format!("No active clients named '{name}'"));
        } else {
            out.extend(clients);
        }
    }
    out
}

fn ex_lsp_stop(client_names: &[String]) {
    for id in resolve_clients(client_names) {
        state::stop(id, None);
    }
}

fn ex_lsp_restart(client_names: &[String]) {
    let ids = resolve_clients(client_names);
    for id in ids {
        let snapshot = state::with_client_ref(id, |c| {
            let bufs: Vec<Bufnr> = c.attached_buffers.keys().copied().collect();
            (c.config.clone(), bufs)
        });
        state::stop(id, None);
        if let Some((cfg, bufs)) = snapshot {
            for bufnr in bufs {
                let _ = state::start(
                    &cfg,
                    &StartOpts {
                        bufnr: Some(bufnr),
                        ..Default::default()
                    },
                );
            }
        }
    }
}

/// Executes `:lsp {subcmd} {name}?` natively in Steel mode.
pub(crate) fn ex_lsp(args: &str) {
    if !state::is_installed() {
        super::editor::install();
    }
    let fargs = parse_fargs(args);
    let subcmd = fargs.first().map(String::as_str).unwrap_or("");
    let rest = if fargs.len() > 1 {
        fargs[1..].to_vec()
    } else {
        Vec::new()
    };
    match subcmd {
        "enable" => ex_lsp_enable(rest),
        "disable" => ex_lsp_disable(rest),
        "restart" => ex_lsp_restart(&rest),
        "stop" => ex_lsp_stop(&rest),
        _ => echo_err(&format!("Invalid subcommand '{subcmd}'")),
    }
}

/// Completes `:lsp` command-line arguments natively in Steel mode.
/// Mirrors `vim._core.ex_cmd.lsp_complete(line)`.
pub(crate) fn lsp_complete(line: &str) -> Vec<String> {
    let mut parts: Vec<&str> = Vec::new();
    let mut start = 0usize;
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_whitespace() {
            parts.push(&line[start..i]);
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            start = i;
        } else {
            i += 1;
        }
    }
    parts.push(&line[start..]);

    if parts.len() == 2 {
        return SUBCOMMANDS.iter().map(|s| (*s).to_string()).collect();
    }
    if parts.len() < 2 || !state::is_installed() {
        return Vec::new();
    }
    let names: Vec<String> = match parts[1] {
        "enable" => state::get_configs(&ConfigFilter {
            enabled: Some(false),
            ..Default::default()
        })
        .into_iter()
        .filter_map(|c| c.name)
        .collect(),
        "disable" => state::get_configs(&ConfigFilter {
            enabled: Some(true),
            ..Default::default()
        })
        .into_iter()
        .filter_map(|c| c.name)
        .collect(),
        "restart" | "stop" => unique_client_names(),
        _ => return Vec::new(),
    };
    names
        .into_iter()
        .map(|n| escape_completion_name(&n))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_fargs_splits_whitespace_and_unescapes() {
        assert!(parse_fargs("").is_empty());
        assert_eq!(parse_fargs("enable"), vec!["enable"]);
        assert_eq!(
            parse_fargs("  enable   lua_ls  rust\\ analyzer "),
            vec!["enable", "lua_ls", "rust analyzer"]
        );
    }

    #[test]
    fn lsp_complete_subcommands_on_second_token() {
        assert_eq!(
            lsp_complete("lsp "),
            vec!["disable", "enable", "restart", "stop"]
        );
        assert_eq!(
            lsp_complete("lsp en"),
            vec!["disable", "enable", "restart", "stop"]
        );
        assert!(lsp_complete("lsp unknown ").is_empty());
    }

    #[test]
    fn escape_completion_name_escapes_spaces_and_tabs() {
        assert_eq!(escape_completion_name("rust_analyzer"), "rust_analyzer");
        assert_eq!(escape_completion_name("my server\t1"), "my\\ server\\\t1");
    }
}
