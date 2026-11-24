//! Pure-Rust prototypes and parity verification tests for Neovim's simplest
//! build-time Lua code generators:
//!
//! 1. `gen_keycodes.lua` (`src/nvim/keycodes.lua` -> `keycode_names.generated.h`)
//! 2. `gen_events.lua` (`src/nvim/auevents.lua` -> `auevents_enum.generated.h` +
//!    `auevents_name_map.generated.h`)
//! 3. `gen_char_blob.lua` (`runtime/lua/vim/**/*.lua` -> `lua/vim_module.generated.h`)
//!
//! Unit tests always run hermetically with embedded fixtures. When `upstream/neovim`
//! and `build/baseline` are present in the checkout, parity tests also verify exact
//! agreement against Neovim's live Lua inputs and generated C headers.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

#[allow(dead_code)]
#[path = "../build_codegen/mod.rs"]
mod build_codegen;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates/")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

// ============================================================================
// 1. Pure-Rust `gen_keycodes.lua` replacement
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
struct KeycodeEntry {
    key_expr: String,
    name: String,
    is_alt: bool,
}

/// Parses `names = { { [[KEY]], 'Name' }, ... }` from Neovim's `src/nvim/keycodes.lua`.
fn parse_keycodes_lua(src: &str) -> Vec<KeycodeEntry> {
    let mut entries = Vec::new();
    let mut seen_keys = BTreeSet::new();

    for raw_line in src.lines() {
        // Strip Lua single-line comments outside quotes/brackets.
        let line = strip_lua_comment(raw_line).trim();
        let Some(inner) = line
            .strip_prefix('{')
            .and_then(|s| s.trim_end().strip_suffix("},"))
            .map(str::trim)
        else {
            continue;
        };
        let Some(after_open) = inner.strip_prefix("[[") else {
            continue;
        };
        let Some(close_idx) = after_open.find("]]") else {
            continue;
        };
        let key_expr = after_open[..close_idx].trim().to_owned();
        let rest = after_open[close_idx + 2..].trim();
        let Some(after_comma) = rest.strip_prefix(',').map(str::trim) else {
            continue;
        };
        let Some(name) = after_comma
            .strip_prefix('\'')
            .and_then(|s| s.strip_suffix('\''))
        else {
            continue;
        };
        let is_alt = !seen_keys.insert(key_expr.clone());
        entries.push(KeycodeEntry {
            key_expr,
            name: name.to_owned(),
            is_alt,
        });
    }
    entries
}

/// Strips a trailing `-- ...` Lua comment while respecting single-quoted strings
/// and `[[...]]` long brackets.
fn strip_lua_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut in_single = false;
    let mut in_long = false;
    while i < bytes.len() {
        if in_long {
            if i + 1 < bytes.len() && bytes[i] == b']' && bytes[i + 1] == b']' {
                in_long = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if in_single {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == b'\'' {
                in_single = false;
            }
            i += 1;
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'[' && bytes[i + 1] == b'[' {
            in_long = true;
            i += 2;
            continue;
        }
        if bytes[i] == b'\'' {
            in_single = true;
            i += 1;
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'-' && bytes[i + 1] == b'-' {
            return &line[..i];
        }
        i += 1;
    }
    line
}

/// Parses `{KEY, is_alt, {"Name", len}},` rows from `keycode_names.generated.h`.
fn parse_generated_keycode_header(src: &str) -> Vec<KeycodeEntry> {
    let start = src
        .find("key_names_table[] = {")
        .expect("key_names_table header");
    let body = &src[start..];
    let body = &body[body.find('{').unwrap() + 1..body.find("};").expect("table end")];
    let mut out = Vec::new();
    for line in body.lines().map(str::trim) {
        let Some(inner) = line.strip_prefix('{').and_then(|s| s.strip_suffix("},")) else {
            continue;
        };
        let Some((key_part, rest)) = inner.split_once(',') else {
            continue;
        };
        let Some((alt_part, name_part)) = rest.split_once(',') else {
            continue;
        };
        let name_inner = name_part
            .trim()
            .strip_prefix('{')
            .and_then(|s| s.strip_suffix('}'))
            .expect("String initializer");
        let name_lit = name_inner
            .split_once(',')
            .expect("name/len")
            .0
            .trim()
            .trim_matches('"');
        out.push(KeycodeEntry {
            key_expr: key_part.trim().to_owned(),
            name: name_lit.to_owned(),
            is_alt: alt_part.trim() == "true",
        });
    }
    out
}

// ============================================================================
// 2. Pure-Rust `gen_events.lua` replacement
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
struct EventDef {
    enum_id: usize,
    name: String,
    canonical_id: usize,
    win_local: bool,
}

/// Parses `events = { ... }` and `aliases = { ... }` from Neovim's `src/nvim/auevents.lua`
/// and computes the exact case-insensitive sorted `event_T` table.
fn parse_auevents_lua(src: &str) -> Vec<EventDef> {
    let mut events: BTreeMap<String, bool> = BTreeMap::new();
    let mut aliases: BTreeMap<String, String> = BTreeMap::new();

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Section {
        None,
        Events,
        Aliases,
        Other,
    }
    let mut section = Section::None;

    for raw_line in src.lines() {
        let line = strip_lua_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line == "events = {" {
            section = Section::Events;
            continue;
        }
        if line == "aliases = {" {
            section = Section::Aliases;
            continue;
        }
        if line.ends_with("= {") {
            section = Section::Other;
            continue;
        }
        if line == "}," || line == "}" {
            section = Section::None;
            continue;
        }

        let Some((lhs, rhs)) = line.split_once('=') else {
            continue;
        };
        let key = lhs.trim().to_owned();
        let val = rhs.trim().trim_end_matches(',').trim();
        match section {
            Section::Events => {
                let win_local = match val {
                    "true" => true,
                    "false" => false,
                    other => panic!("unexpected event win_local value for {key}: {other}"),
                };
                assert!(events.insert(key, win_local).is_none(), "duplicate event");
            }
            Section::Aliases => {
                let target = val
                    .strip_prefix('\'')
                    .and_then(|s| s.strip_suffix('\''))
                    .expect("quoted alias target")
                    .to_owned();
                assert!(aliases.insert(key, target).is_none(), "duplicate alias");
            }
            Section::None | Section::Other => {}
        }
    }

    let mut all_names: Vec<String> = events.keys().chain(aliases.keys()).cloned().collect();
    all_names.sort_by_key(|name| name.to_ascii_lowercase());

    let name_to_id: BTreeMap<String, usize> = all_names
        .iter()
        .enumerate()
        .map(|(idx, name)| (name.clone(), idx))
        .collect();

    all_names
        .into_iter()
        .enumerate()
        .map(|(enum_id, name)| {
            let canonical = aliases.get(&name).unwrap_or(&name);
            let win_local = *events
                .get(canonical)
                .unwrap_or_else(|| panic!("alias target {canonical} missing from events"));
            let canonical_id = name_to_id[canonical];
            EventDef {
                enum_id,
                name,
                canonical_id,
                win_local,
            }
        })
        .collect()
}

/// Parses `EVENT_<NAME> = <id>,` entries from `auevents_enum.generated.h`.
fn parse_generated_events_enum(src: &str) -> (Vec<(String, usize)>, usize) {
    let mut entries = Vec::new();
    let mut num_events = None;
    for line in src.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("EVENT_") {
            let (name, val) = rest.split_once('=').expect("EVENT_ assignment");
            let id: usize = val.trim().trim_end_matches(',').parse().expect("event id");
            entries.push((format!("EVENT_{}", name.trim()), id));
        } else if let Some(rest) = line.strip_prefix("NUM_EVENTS") {
            let (_, val) = rest.split_once('=').expect("NUM_EVENTS assignment");
            num_events = Some(
                val.trim()
                    .trim_end_matches(',')
                    .parse::<usize>()
                    .expect("NUM_EVENTS"),
            );
        }
    }
    (entries, num_events.expect("NUM_EVENTS present"))
}

// ============================================================================
// 3. Pure-Rust `gen_char_blob.lua` replacement
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
struct LuaModuleBlob {
    name: String,
    c_var: String,
    bytes: Vec<u8>,
}

/// Packs `(module_name, source_bytes)` pairs into NUL-terminated blobs and emits
/// Rust module table code compatible with `crates/core/build.rs::lua_modules`.
fn generate_lua_module_blobs(
    inputs: &[(&str, &[u8])],
) -> Result<(Vec<LuaModuleBlob>, String), String> {
    let mut seen = BTreeSet::new();
    let mut blobs = Vec::with_capacity(inputs.len());
    for &(name, raw) in inputs {
        if !seen.insert(name) {
            return Err(format!("duplicate builtin Lua module name: {name}"));
        }
        let mut bytes = Vec::with_capacity(raw.len() + 1);
        bytes.extend_from_slice(raw);
        bytes.push(0); // Match gen_char_blob.lua trailing NUL counted by sizeof.
        let c_var = format!("{}_module", name.replace('.', "_dot_"));
        blobs.push(LuaModuleBlob {
            name: name.to_owned(),
            c_var,
            bytes,
        });
    }

    let mut code = String::new();
    for (i, blob) in blobs.iter().enumerate() {
        writeln!(
            code,
            "static MODULE_{i}: [u8; {}] = *include_bytes!(\"lua_module_{i}.bin\");",
            blob.bytes.len()
        )
        .unwrap();
    }
    writeln!(
        code,
        "static BUILTIN_MODULES: Modules<{}> = Modules([",
        blobs.len()
    )
    .unwrap();
    for (i, blob) in blobs.iter().enumerate() {
        writeln!(
            code,
            "    Module {{ name: c\"{}\".as_ptr().cast(), data: MODULE_{i}.as_ptr(), size: {} }},",
            blob.name,
            blob.bytes.len()
        )
        .unwrap();
    }
    code.push_str("]);\n");
    Ok((blobs, code))
}

/// Discovers builtin `vim.*` Lua modules in the exact order required by
/// `upstream/neovim/src/nvim/CMakeLists.txt` (`vim._init_packages` first,
/// `vim.inspect` second for `--luamod-dev`).
fn discover_builtin_lua_modules(runtime_lua_vim: &Path) -> Vec<(String, PathBuf)> {
    let mut modules = vec![
        (
            "vim._init_packages".to_owned(),
            runtime_lua_vim.join("_init_packages.lua"),
        ),
        (
            "vim.inspect".to_owned(),
            runtime_lua_vim.join("inspect.lua"),
        ),
        (
            "vim.filetype".to_owned(),
            runtime_lua_vim.join("filetype.lua"),
        ),
        ("vim.fs".to_owned(), runtime_lua_vim.join("fs.lua")),
        ("vim.F".to_owned(), runtime_lua_vim.join("F.lua")),
        ("vim.keymap".to_owned(), runtime_lua_vim.join("keymap.lua")),
        ("vim.loader".to_owned(), runtime_lua_vim.join("loader.lua")),
        ("vim.text".to_owned(), runtime_lua_vim.join("text.lua")),
    ];

    let core_dir = runtime_lua_vim.join("_core");
    if let Ok(read_dir) = fs::read_dir(&core_dir) {
        let mut core_entries: Vec<(String, PathBuf)> = read_dir
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|ext| ext == "lua"))
            .map(|p| {
                let stem = p
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .expect("utf-8 lua stem");
                (format!("vim._core.{stem}"), p)
            })
            .collect();
        core_entries.sort_by(|a, b| a.0.cmp(&b.0));
        modules.extend(core_entries);
    }
    modules
}

// ============================================================================
// Unit & Parity Tests
// ============================================================================

#[test]
fn pure_rust_keycodes_parser_handles_preferred_and_aliases() {
    let fixture = r#"
return {
  names = {
    { [[' ']], 'Space' },
    { [[TAB]], 'Tab' },
    { [[K_TAB]], 'Tab' },
    { [[NL]], 'NL' },
    { [[NL]], 'NewLine' }, -- Alternative name
    { [['\\']], 'Bslash' },
  },
}
"#;
    let parsed = parse_keycodes_lua(fixture);
    assert_eq!(parsed.len(), 6);
    assert_eq!(parsed[0].key_expr, "' '");
    assert_eq!(parsed[0].name, "Space");
    assert!(!parsed[0].is_alt);

    // Same name, distinct keys: both are preferred for their own key.
    assert!(!parsed[1].is_alt);
    assert!(!parsed[2].is_alt);

    // Same key, second name: marked as alternative.
    assert!(!parsed[3].is_alt);
    assert!(parsed[4].is_alt);
    assert_eq!(parsed[4].name, "NewLine");

    assert_eq!(parsed[5].key_expr, "'\\\\'");
    assert_eq!(parsed[5].name, "Bslash");
}

#[test]
fn pure_rust_keycodes_matches_baseline_generated_header_when_present() {
    let root = repo_root();
    let lua_path = root.join("upstream/neovim/src/nvim/keycodes.lua");
    let gen_path = root.join("build/baseline/src/nvim/auto/keycode_names.generated.h");
    if !lua_path.exists() || !gen_path.exists() {
        return;
    }

    let mut from_rust = parse_keycodes_lua(&fs::read_to_string(&lua_path).unwrap());
    let mut from_lua = parse_generated_keycode_header(&fs::read_to_string(&gen_path).unwrap());

    assert_eq!(
        from_rust.len(),
        from_lua.len(),
        "keycode count mismatch against gen_keycodes.lua"
    );

    // Compare as sorted multiset of (key_expr, name, is_alt) independent of hashy permutation.
    let sort_key = |e: &KeycodeEntry| (e.name.to_ascii_lowercase(), e.key_expr.clone(), e.is_alt);
    from_rust.sort_by_key(sort_key);
    from_lua.sort_by_key(sort_key);
    assert_eq!(from_rust, from_lua);
}

#[test]
fn pure_rust_auevents_parser_resolves_aliases_and_sort_order() {
    let fixture = r#"
return {
  events = {
    BufReadPost = true, -- after reading
    BufAdd = true,
    ChanOpen = false,
  },
  aliases = {
    BufCreate = 'BufAdd',
    BufRead = 'BufReadPost',
  },
  nvim_specific = {
    ChanOpen = true,
  },
}
"#;
    let events = parse_auevents_lua(fixture);
    let names: Vec<&str> = events.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["BufAdd", "BufCreate", "BufRead", "BufReadPost", "ChanOpen"]
    );
    assert_eq!(events[0].enum_id, 0);
    assert_eq!(events[1].canonical_id, 0); // BufCreate -> BufAdd
    assert!(events[1].win_local);
    assert_eq!(events[2].canonical_id, 3); // BufRead -> BufReadPost
    assert!(events[2].win_local);
    assert_eq!(events[4].canonical_id, 4);
    assert!(!events[4].win_local);
}

#[test]
fn pure_rust_auevents_matches_baseline_generated_headers_when_present() {
    let root = repo_root();
    let lua_path = root.join("upstream/neovim/src/nvim/auevents.lua");
    let enum_path = root.join("build/baseline/include/auevents_enum.generated.h");
    let map_path = root.join("build/baseline/src/nvim/auto/auevents_name_map.generated.h");
    if !lua_path.exists() || !enum_path.exists() || !map_path.exists() {
        return;
    }

    let parsed = parse_auevents_lua(&fs::read_to_string(&lua_path).unwrap());
    let (gen_enum, num_events) =
        parse_generated_events_enum(&fs::read_to_string(&enum_path).unwrap());
    assert_eq!(parsed.len(), num_events);
    assert_eq!(parsed.len(), gen_enum.len());

    let map_text = fs::read_to_string(&map_path).unwrap();
    for (ev, (gen_ident, gen_id)) in parsed.iter().zip(gen_enum.iter()) {
        let expected_ident = format!("EVENT_{}", ev.name.to_ascii_uppercase());
        assert_eq!(&expected_ident, gen_ident);
        assert_eq!(ev.enum_id, *gen_id);

        let canonical_ident = format!(
            "EVENT_{}",
            parsed[ev.canonical_id].name.to_ascii_uppercase()
        );
        let sign = if ev.win_local { "-" } else { "" };
        let expected_row = format!(
            "[{expected_ident}] = {{{}, \"{}\", {sign}{canonical_ident}}},",
            ev.name.len(),
            ev.name
        );
        assert!(
            map_text.contains(&expected_row),
            "missing expected event_names row: {expected_row}"
        );
    }
}

#[test]
fn pure_rust_char_blob_packs_nul_terminated_modules_and_rejects_duplicates() {
    let (blobs, code) = generate_lua_module_blobs(&[
        ("vim._init_packages", b"return {}"),
        ("vim.inspect", b"local M = {}\nreturn M\n"),
    ])
    .expect("valid modules");

    assert_eq!(blobs.len(), 2);
    assert_eq!(blobs[0].c_var, "vim_dot__init_packages_module");
    assert_eq!(blobs[0].bytes, b"return {}\0");
    assert_eq!(blobs[1].c_var, "vim_dot_inspect_module");
    assert_eq!(blobs[1].bytes.last(), Some(&0));
    assert!(code.contains("static BUILTIN_MODULES: Modules<2>"));
    assert!(code.contains("c\"vim._init_packages\""));
    assert!(code.contains("c\"vim.inspect\""));

    let dup = generate_lua_module_blobs(&[("vim.fs", b"a"), ("vim.fs", b"b")]);
    assert!(dup.is_err());
}

#[test]
fn pure_rust_char_blob_discovers_upstream_builtin_modules_in_luamod_dev_order() {
    let root = repo_root();
    let runtime_lua_vim = root.join("upstream/neovim/runtime/lua/vim");
    if !runtime_lua_vim.exists() {
        return;
    }

    let modules = discover_builtin_lua_modules(&runtime_lua_vim);
    assert!(modules.len() >= 8);
    // Required by CMakeLists.txt for `--luamod-dev`.
    assert_eq!(modules[0].0, "vim._init_packages");
    assert_eq!(modules[1].0, "vim.inspect");

    let mut owned = Vec::with_capacity(modules.len());
    for (name, path) in &modules {
        let bytes = fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        owned.push((name.as_str(), bytes));
    }
    let refs: Vec<(&str, &[u8])> = owned.iter().map(|(n, b)| (*n, b.as_slice())).collect();
    let (blobs, _) = generate_lua_module_blobs(&refs).expect("pack upstream lua modules");
    assert_eq!(blobs.len(), modules.len());
    assert!(blobs.iter().all(|b| b.bytes.last() == Some(&0)));
}

#[test]
fn pure_rust_ex_cmds_parser_matches_baseline_generated_header_when_present() {
    let root = repo_root();
    let lua_path = root.join("upstream/neovim/src/nvim/ex_cmds.lua");
    let gen_path = root.join("build/baseline/src/nvim/auto/ex_cmds_defs.generated.h");
    if !lua_path.exists() || !gen_path.exists() {
        return;
    }

    let from_rust =
        build_codegen::ex_cmds::parse_ex_cmds_lua(&fs::read_to_string(&lua_path).unwrap());
    let gen_text = fs::read_to_string(&gen_path).unwrap();

    // Parse baseline ex_cmds_defs.generated.h for exact parity verification.
    let count_marker = "static const int command_count = ";
    let count_start = gen_text.find(count_marker).unwrap() + count_marker.len();
    let count_end = count_start + gen_text[count_start..].find(';').unwrap();
    let gen_count: usize = gen_text[count_start..count_end].trim().parse().unwrap();
    assert_eq!(from_rust.entries.len(), gen_count);

    let table_start = gen_text.find("static CommandDefinition cmdnames[").unwrap();
    let table_brace = table_start + gen_text[table_start..].find('{').unwrap() + 1;
    let table_end = table_brace + gen_text[table_brace..].find("\n};").unwrap();
    let mut rest = &gen_text[table_brace..table_end];
    let mut gen_entries = Vec::with_capacity(gen_count);
    while let Some(pos) = rest.find("[CMD_") {
        let entry_start = pos + rest[pos..].find('{').unwrap() + 1;
        let entry_end = entry_start + rest[entry_start..].find('}').unwrap();
        let block = &rest[entry_start..entry_end];
        rest = &rest[entry_end + 1..];

        let mut name = String::new();
        let mut func = String::new();
        let mut preview = None;
        let mut argt: u32 = 0;
        let mut addr: i32 = 0;
        for line in block.lines().map(str::trim) {
            if let Some(v) = line.strip_prefix(".cmd_name = ") {
                name = v.trim_end_matches(',').trim_matches('"').to_owned();
            } else if let Some(v) = line.strip_prefix(".cmd_func = ") {
                let f = v
                    .trim_end_matches(',')
                    .trim_start_matches("(ex_func_T)&")
                    .trim_start_matches('&')
                    .trim();
                func = match f {
                    "ex_spellrepall" => "reovim_spell_repall_direct",
                    "ex_spellinfo" => "reovim_spell_info_direct",
                    "ex_spelldump" => "reovim_spell_ex_dump_direct",
                    other => other,
                }
                .to_owned();
            } else if let Some(v) = line.strip_prefix(".cmd_preview_func = ") {
                let p = v.trim_end_matches(',').trim();
                if p != "NULL" {
                    preview = Some(
                        p.trim_start_matches("(ex_preview_func_T)&")
                            .trim_start_matches('&')
                            .trim()
                            .to_owned(),
                    );
                }
            } else if let Some(v) = line.strip_prefix(".cmd_argt = ") {
                argt = v
                    .trim_end_matches(',')
                    .trim()
                    .trim_end_matches(['L', 'U'])
                    .parse()
                    .unwrap();
            } else if let Some(v) = line.strip_prefix(".cmd_addr_type = ") {
                addr = build_codegen::ex_cmds::addr_type_value(v.trim_end_matches(',').trim());
            }
        }
        gen_entries.push(build_codegen::ex_cmds::ExCmdEntry {
            name,
            func,
            preview,
            argt,
            addr,
        });
    }
    assert_eq!(from_rust.entries, gen_entries);

    // Strip C comments to parse cmdidxs1 and cmdidxs2.
    let strip_c = |s: &str| -> String {
        let mut out = String::with_capacity(s.len());
        let b = s.as_bytes();
        let mut i = 0;
        while i < b.len() {
            if i + 1 < b.len() && b[i] == b'/' && b[i + 1] == b'*' {
                i += 2;
                while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                    i += 1;
                }
                i += 2;
            } else {
                out.push(b[i] as char);
                i += 1;
            }
        }
        out
    };
    let idx1_start = gen_text
        .find("static const uint16_t cmdidxs1[26] = {")
        .unwrap();
    let idx1_brace = idx1_start + gen_text[idx1_start..].find('{').unwrap() + 1;
    let idx1_end = idx1_brace + gen_text[idx1_brace..].find("};").unwrap();
    let gen_idx1: [u16; 26] = strip_c(&gen_text[idx1_brace..idx1_end])
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<u16>().unwrap())
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    assert_eq!(from_rust.cmdidxs1, gen_idx1);

    let idx2_start = gen_text
        .find("static const uint8_t cmdidxs2[26][26] = {")
        .unwrap();
    let idx2_brace = idx2_start + gen_text[idx2_start..].find('{').unwrap() + 1;
    let idx2_end = idx2_brace + gen_text[idx2_brace..].find("\n};").unwrap();
    let idx2_clean = strip_c(&gen_text[idx2_brace..idx2_end]);
    let mut gen_idx2 = [[0u8; 26]; 26];
    let mut r2 = idx2_clean.as_str();
    for row in &mut gen_idx2 {
        let b = r2.find('{').unwrap();
        let e = b + r2[b..].find('}').unwrap();
        *row = r2[b + 1..e]
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.parse::<u8>().unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        r2 = &r2[e + 1..];
    }
    assert_eq!(from_rust.cmdidxs2, gen_idx2);
}

#[test]
fn pure_rust_options_table_matches_baseline_generated_header_when_present() {
    use build_codegen::options::{
        Conditionals, OptionNames, TargetPlatform, generate_options_table_from_lua,
        render_options_rs, rust_cstr,
    };

    let root = repo_root();
    let native = root.join("upstream/neovim/src/nvim");
    let lua_path = native.join("options.lua");
    let gen_path = root.join("build/baseline/src/nvim/auto/options.generated.h");
    let enum_path = root.join("build/baseline/src/nvim/auto/options_enum.generated.h");
    if !lua_path.exists() || !gen_path.exists() || !enum_path.exists() {
        return;
    }

    let plat = TargetPlatform::from_env_or_host();
    let (from_rust, _) =
        generate_options_table_from_lua(&fs::read_to_string(&lua_path).unwrap(), &native, plat);

    // Generate the reference output from baseline options.generated.h + options_enum.generated.h.
    let (mut names, _) = OptionNames::load_native(&native, plat);
    for line in fs::read_to_string(&enum_path).unwrap().lines() {
        if let Some((member, value)) = line.trim().trim_end_matches(',').split_once(" = ")
            && let Ok(value) = value.parse()
        {
            names.constants.insert(member.to_owned(), value);
        }
    }
    let text = fs::read_to_string(&gen_path).unwrap();
    let start = text.find("static vimoption_T options[] = {").unwrap();
    let mut conditionals = Conditionals::default();
    let mut entries: Vec<BTreeMap<String, String>> = Vec::new();
    let (mut variables, mut functions) = (BTreeSet::new(), BTreeMap::new());
    let mut scope = None;
    for line in text[start..].lines().skip(1).map(str::trim) {
        if line.starts_with('#') {
            assert!(conditionals.directive(line, |n| plat.eval(n)));
            continue;
        }
        if conditionals.active() == Some(false) || line.is_empty() {
            continue;
        }
        if line == "};" {
            break;
        }
        if let Some(index) = line.strip_prefix('[').and_then(|l| l.strip_suffix("]={")) {
            assert_eq!(index.parse::<usize>().unwrap(), entries.len());
            entries.push(Default::default());
            continue;
        }
        let entry = entries.last_mut().unwrap();
        if line == "}," || line == "}" {
            scope = None;
            continue;
        }
        if line == ".scope_idx={" {
            scope = Some([String::new(), String::new(), String::new()]);
            entry.insert("scope_idx".into(), String::new());
            continue;
        }
        if let Some(slots) = scope.as_mut() {
            let (slot, value) = line.trim_end_matches(',').split_once(" = ").unwrap();
            let slot = names.number(slot.trim_start_matches('[').trim_end_matches(']'));
            slots[slot as usize] = names.number(value).to_string();
            if !line.ends_with(',') {
                entry.insert("scope_idx".into(), format!("[{}]", slots.join(", ")));
            }
            continue;
        }
        let (field, value) = line
            .strip_prefix('.')
            .and_then(|l| l.strip_suffix(','))
            .and_then(|l| l.split_once('='))
            .unwrap();
        let rust = match field {
            "fullname" | "shortname" => rust_cstr(&names.string(value).0),
            "type" | "flags" | "scope_flags" | "values_len" => names.number(value).to_string(),
            "immutable" => value.to_owned(),
            "values" | "flags_var" | "var" if value == "NULL" => "ptr::null_mut()".into(),
            "values" => {
                variables.insert(value.to_owned());
                format!("(&raw mut {value}).cast()")
            }
            "flags_var" | "var" => {
                let place = value.strip_prefix('&').unwrap();
                if let Some(index) = place
                    .strip_prefix("options[")
                    .and_then(|p| p.strip_suffix("].def_val.data"))
                {
                    format!("unsafe {{ (&raw mut OPTIONS[{index}].def_val.data).cast() }}")
                } else {
                    variables.insert(place.to_owned());
                    format!("(&raw mut {place}).cast()")
                }
            }
            "opt_did_set_cb" | "opt_expand_cb" if value == "NULL" => "None".into(),
            "opt_did_set_cb" | "opt_expand_cb" => {
                functions.insert(value.to_owned(), field == "opt_did_set_cb");
                format!("Some({value})")
            }
            "def_val" => {
                let value = value
                    .trim()
                    .trim_start_matches('{')
                    .trim_end_matches('}')
                    .trim();
                let (kind, data) = value.split_once(',').unwrap();
                let kind = names.number(kind.trim().strip_prefix(".type = ").unwrap());
                let data = data.trim();
                if let Some(text) = data.strip_prefix(".data.string = { .data = ") {
                    let (bytes, rest) = names.string(text);
                    assert!(rest.starts_with(", .size = sizeof("));
                    format!(
                        "OptionValue {{ kind: {kind}, data: OptionData {{ string: OptionString {{ data: {}, size: {} }} }} }}",
                        rust_cstr(&bytes),
                        bytes.len()
                    )
                } else {
                    let (member, number) = data.split_once(" = ").unwrap();
                    let number = match number.trim() {
                        "true" => 1,
                        "false" => 0,
                        number => names.number(number),
                    };
                    let member = member.strip_prefix(".data.").unwrap();
                    format!(
                        "OptionValue {{ kind: {kind}, data: OptionData {{ {member}: {number} }} }}"
                    )
                }
            }
            other => panic!("unexpected field {other}"),
        };
        entry.insert(field.to_owned(), rust);
    }
    let from_baseline = render_options_rs(entries, &variables, &functions);

    assert_eq!(
        from_rust, from_baseline,
        "pure-Rust options.lua codegen diverged from baseline options.generated.h"
    );
}

#[test]
fn pure_rust_lua_modules_matches_baseline_module_names_and_order_when_present() {
    let root = repo_root();
    let runtime_lua_vim = root.join("upstream/neovim/runtime/lua/vim");
    let gen_path = root.join("build/baseline/src/nvim/auto/lua/vim_module.generated.h");
    if !runtime_lua_vim.exists() || !gen_path.exists() {
        return;
    }

    let (from_rust, _) = build_codegen::lua_modules::load_builtin_lua_modules(&runtime_lua_vim);
    let rust_names: Vec<&str> = from_rust.iter().map(|(n, _)| n.as_str()).collect();

    let gen_text = fs::read_to_string(&gen_path).unwrap();
    let table = gen_text
        .find("static ModuleDef builtin_modules[] = {")
        .unwrap();
    let index = &gen_text[table..];
    let index = &index[index.find('{').unwrap() + 1..index.find("};").unwrap()];
    let baseline_names: Vec<&str> = index
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| {
            let inner = l.strip_prefix('{').unwrap().strip_suffix("},").unwrap();
            inner.split(',').next().unwrap().trim().trim_matches('"')
        })
        .collect();

    assert_eq!(
        rust_names, baseline_names,
        "pure-Rust builtin Lua module list/order diverged from gen_char_blob.lua"
    );
}
