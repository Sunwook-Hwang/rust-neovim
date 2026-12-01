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

#[test]
fn builtin_lua_modules_compile_to_luajit_bytecode_with_chunk_names() {
    let root = repo_root();
    let runtime_lua_vim = root.join("upstream/neovim/runtime/lua/vim");
    let Some(luajit) = build_codegen::lua_modules::find_luajit() else {
        return;
    };
    if !runtime_lua_vim.is_dir() {
        return;
    }

    let discovered = build_codegen::lua_modules::discover_builtin_lua_modules(&runtime_lua_vim);
    let compiled =
        build_codegen::lua_modules::compile_lua_modules_with_luajit(&luajit, &discovered)
            .expect("compile builtin Lua modules to LuaJIT bytecode");
    assert_eq!(compiled.len(), discovered.len());

    let mut total_src = 0usize;
    let mut total_bc = 0usize;
    let ignorelist = ["vim._core.editor", "vim._core.options", "vim.keymap"];
    for ((name, bc), (_, src_path)) in compiled.iter().zip(&discovered) {
        let src = fs::read(src_path).expect("read source");
        total_src += src.len() + 1;
        total_bc += bc.len();
        assert!(
            bc.starts_with(b"\x1bLJ"),
            "{name} should start with LuaJIT bytecode magic"
        );
        assert_eq!(bc.last(), Some(&0), "{name} should keep trailing NUL byte");
        let expected_chunk = if ignorelist.contains(&name.as_str()) {
            name.replace('.', "/")
        } else {
            format!("@{}", name.replace('.', "/"))
        };
        assert!(
            bc.windows(expected_chunk.len())
                .any(|w| w == expected_chunk.as_bytes()),
            "{name} bytecode missing expected chunk name {expected_chunk:?}"
        );
    }
    assert!(
        total_bc < total_src,
        "expected bytecode ({total_bc} B) to be smaller than source ({total_src} B)"
    );
}

// ============================================================================
// 4. Phase 4D: Pure-Rust `gen_api_dispatch.lua`, `gen_eval.lua`, `gen_api_metadata.lua`
// ============================================================================

#[test]
fn pure_rust_c_grammar_and_hashy_unit_fixtures() {
    use build_codegen::c_grammar::{CItem, parse_c_file, real_type};
    use build_codegen::hashy::hashy_order;

    let c_src = r#"
typedef struct {
  OptionalKeys is_set__sample_;
  Boolean flag;
  HLGroupID hl DictKey(hl_group);
  Union(Integer, String) value;
} Dict(sample);

ArrayOf(String) nvim_sample_fn(uint64_t channel_id, Buffer buf, Dict(sample) *opts, Arena *arena, Error *err)
  FUNC_API_SINCE(10) FUNC_API_FAST FUNC_API_RET_ALLOC
{
  return (Array)ARRAY_DICT_INIT;
}
"#;
    let items = parse_c_file(c_src);
    assert_eq!(items.len(), 2);
    let CItem::Keyset(ks) = &items[0] else {
        panic!("expected keyset");
    };
    assert_eq!(ks.keyset_name, "sample");
    assert_eq!(ks.fields.len(), 4);
    assert_eq!(ks.fields[2].dict_key.as_deref(), Some("hl_group"));

    let CItem::Proto(p) = &items[1] else {
        panic!("expected proto");
    };
    assert_eq!(p.name, "nvim_sample_fn");
    assert_eq!(p.return_type, "ArrayOf(String)");
    assert_eq!(p.since, Some(10));
    assert!(p.fast);
    assert!(p.ret_alloc);
    assert_eq!(p.parameters.len(), 5);
    assert_eq!(p.parameters[3].0, "arena");
    assert_eq!(p.parameters[4].0, "error");

    assert_eq!(real_type("ArrayOf(String)", true), "ArrayOf(String)");
    assert_eq!(real_type("ArrayOf(String)", false), "Array");
    assert_eq!(real_type("Dict(sample)", true), "Dict");
    assert_eq!(real_type("Dict(sample)", false), "KeyDict_sample");
    assert_eq!(real_type("Union(Integer, String)", false), "Object");

    let keys: Vec<String> = ["abc", "abd", "xyz", "a"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let (order, ph) = hashy_order(&keys);
    assert_eq!(order.len(), 4);
    assert_eq!(ph.maxlen, 3);
    assert_eq!(order[0], "a");
}

#[test]
fn pure_rust_api_dispatch_matches_baseline_generated_headers_when_present() {
    use build_codegen::api_dispatch::{
        load_api_dispatch_from_upstream, render_api_dispatch_wrappers_rs,
        render_lua_api_bindings_rs,
    };

    let root = repo_root();
    let api_dir = root.join("upstream/neovim/src/nvim/api");
    let dispatch_path =
        root.join("build/baseline/src/nvim/auto/api/private/dispatch_wrappers.generated.h");
    let lua_path = root.join("build/baseline/src/nvim/auto/lua_api_c_bindings.generated.h");
    if !api_dir.exists() || !dispatch_path.exists() || !lua_path.exists() {
        return;
    }

    let model = load_api_dispatch_from_upstream(&api_dir);
    let dispatch_text = fs::read_to_string(&dispatch_path).unwrap();
    let lua_text = fs::read_to_string(&lua_path).unwrap();

    // 1. Verify exact `method_handlers` list (name, handler fn, fast, ret_alloc) and order.
    let mh_marker = "const MsgpackRpcRequestHandler method_handlers[] = {";
    let mh_start = dispatch_text.find(mh_marker).unwrap() + mh_marker.len();
    let mh_end = mh_start + dispatch_text[mh_start..].find("};").unwrap();
    let mut baseline_handlers = Vec::new();
    for line in dispatch_text[mh_start..mh_end].lines().map(str::trim) {
        if !line.starts_with('{') {
            continue;
        }
        let between = |s: &str, a: &str, b: &str| {
            let i = s.find(a).unwrap() + a.len();
            let j = i + s[i..].find(b).unwrap();
            s[i..j].trim().to_owned()
        };
        let name = between(line, ".name = \"", "\"");
        let func = between(line, ".fn = handle_", ",");
        let fast = between(line, ".fast = ", ",") == "true";
        let ret_alloc = between(line, ".ret_alloc = ", "}") == "true";
        baseline_handlers.push((name, func, fast, ret_alloc));
    }
    let rust_handlers: Vec<(String, String, bool, bool)> = model
        .method_handlers
        .iter()
        .map(|h| (h.name.clone(), h.impl_name.clone(), h.fast, h.ret_alloc))
        .collect();
    assert_eq!(
        rust_handlers, baseline_handlers,
        "method_handlers diverged from gen_api_dispatch.lua"
    );

    // 2. Verify exact `reovim_api_method_positions` and `reovim_api_method_ranges` if present in baseline.
    let pos_marker = "static const uint8_t reovim_api_method_positions[";
    if let Some(pos_idx) = dispatch_text.find(pos_marker) {
        let pos_start = pos_idx + pos_marker.len();
        let pos_len: usize = dispatch_text
            [pos_start..pos_start + dispatch_text[pos_start..].find(']').unwrap()]
            .trim()
            .parse()
            .unwrap();
        let pos_brace = pos_start + dispatch_text[pos_start..].find('{').unwrap() + 1;
        let pos_end = pos_brace + dispatch_text[pos_brace..].find("};").unwrap();
        let mut baseline_pos = vec![0u8; pos_len];
        for line in dispatch_text[pos_brace..pos_end].lines().map(str::trim) {
            if let Some(rest_l) = line.strip_prefix('[') {
                let idx: usize = rest_l[..rest_l.find(']').unwrap()].trim().parse().unwrap();
                let val: u8 = rest_l[rest_l.find('=').unwrap() + 1..]
                    .trim()
                    .trim_end_matches(',')
                    .parse()
                    .unwrap();
                baseline_pos[idx] = val;
            }
        }
        assert_eq!(model.method_positions, baseline_pos);
    }

    // 3. Verify exact `KeySetLink <name>_table` names and key order.
    let mut baseline_keysets = Vec::new();
    let mut rest = dispatch_text.as_str();
    while let Some(pos) = rest.find("KeySetLink ") {
        let after = &rest[pos + "KeySetLink ".len()..];
        let Some(eq) = after.find("_table[] = {") else {
            rest = after;
            continue;
        };
        let table_name = after[..eq].trim();
        if table_name.contains('\n') || table_name.contains(' ') {
            rest = after;
            continue;
        }
        let body_start = eq + "_table[] = {".len();
        let body_end = body_start + after[body_start..].find("};").unwrap();
        let body = &after[body_start..body_end];
        rest = &after[body_end + 2..];
        let mut keys = Vec::new();
        for line in body.lines().map(str::trim).filter(|l| l.starts_with('{')) {
            let first = line
                .strip_prefix('{')
                .unwrap()
                .split(',')
                .next()
                .unwrap()
                .trim();
            if first != "NULL" {
                keys.push(first.trim_matches('"').to_owned());
            }
        }
        baseline_keysets.push((table_name.to_owned(), keys));
    }
    let rust_keysets: Vec<(String, Vec<String>)> = model
        .keysets
        .iter()
        .map(|ks| {
            let (order, _) = build_codegen::hashy::hashy_order(&ks.keys);
            (ks.name.clone(), order)
        })
        .collect();
    assert_eq!(
        rust_keysets, baseline_keysets,
        "KeySetLink tables diverged from gen_api_dispatch.lua"
    );

    // 4. Verify exact `nlua_api_*` function list and order against `lua_api_c_bindings.generated.h`.
    let mut baseline_lua_fns = Vec::new();
    let mut lrest = lua_text.as_str();
    while let Some(pos) = lrest.find("static int nlua_api_") {
        let after = &lrest[pos + "static int nlua_api_".len()..];
        let sig_end = after.find("(lua_State *lstate)").unwrap();
        baseline_lua_fns.push(after[..sig_end].trim().to_owned());
        lrest = &after[sig_end..];
    }
    let rust_lua_fns: Vec<String> = model
        .functions
        .iter()
        .filter(|f| f.lua || f.name.starts_with("_vim"))
        .map(|f| f.name.clone())
        .collect();
    assert_eq!(
        rust_lua_fns, baseline_lua_fns,
        "lua_api_c_bindings function list diverged from gen_api_dispatch.lua"
    );

    // Ensure renderers succeed and produce non-empty Rust source.
    assert!(!render_api_dispatch_wrappers_rs(&model).is_empty());
    assert!(!render_lua_api_bindings_rs(&model).is_empty());
}

#[test]
fn pure_rust_eval_funcs_matches_baseline_generated_header_when_present() {
    use build_codegen::api_dispatch::load_api_dispatch_from_upstream;
    use build_codegen::eval_funcs::{
        EvalFuncData, EvalFuncEntry, build_eval_funcs_table, render_eval_funcs_rs,
    };

    let root = repo_root();
    let api_dir = root.join("upstream/neovim/src/nvim/api");
    let eval_lua = root.join("upstream/neovim/src/nvim/eval.lua");
    let gen_path = root.join("build/baseline/src/nvim/auto/funcs.generated.h");
    if !api_dir.exists() || !eval_lua.exists() || !gen_path.exists() {
        return;
    }

    let model = load_api_dispatch_from_upstream(&api_dir);
    let from_rust = build_eval_funcs_table(
        &fs::read_to_string(&eval_lua).unwrap(),
        &model.functions,
        false,
    );

    let text = fs::read_to_string(&gen_path).unwrap();
    let table_start = text
        .find("static const EvalFuncDef functions[] = {")
        .unwrap()
        + "static const EvalFuncDef functions[] = {".len();
    let table_end = table_start + text[table_start..].find("};").unwrap();
    let mut baseline_entries = Vec::new();
    for line in text[table_start..table_end]
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
    {
        let inner = line
            .strip_prefix("{ ")
            .and_then(|l| l.strip_suffix(" },"))
            .unwrap();
        if inner.starts_with("NULL, ") {
            continue;
        }
        let (head, data) = inner.split_once(", { ").unwrap();
        let fields: Vec<&str> = head.split(", ").collect();
        let name = fields[0].trim_matches('"').to_owned();
        let count = |v: &str| match v {
            "MAX_FUNC_ARGS" => "MAX_FUNC_ARGS".to_owned(),
            v => v.parse::<u8>().unwrap().to_string(),
        };
        let base = match fields[3] {
            "BASE_NONE" => "0".to_owned(),
            "BASE_LAST" => "u8::MAX".to_owned(),
            v => v.parse::<u8>().unwrap().to_string(),
        };
        let fast = fields[4] == "true";
        let function = fields[5].strip_prefix('&').unwrap().to_owned();
        let data = data.strip_suffix(" }").unwrap();
        let data = if data == ".null = NULL" {
            EvalFuncData::Null
        } else if let Some(f) = data.strip_prefix(".float_func = &") {
            EvalFuncData::Float(f.to_owned())
        } else if let Some(i) = data
            .strip_prefix(".api_handler = &method_handlers[")
            .and_then(|i| i.strip_suffix(']'))
        {
            EvalFuncData::Api(i.parse().unwrap())
        } else {
            panic!("unexpected eval func data: {data}");
        };
        baseline_entries.push(EvalFuncEntry {
            name,
            min_args: count(fields[1]),
            max_args: count(fields[2]),
            base,
            fast,
            function,
            data,
        });
    }

    assert_eq!(
        from_rust.entries, baseline_entries,
        "eval_funcs entries diverged from gen_eval.lua"
    );
    assert!(!render_eval_funcs_rs(&from_rust).is_empty());
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum MpackVal {
    Nil,
    Bool(bool),
    Int(i64),
    Str(String),
    Array(Vec<MpackVal>),
    Map(BTreeMap<String, MpackVal>),
}

fn decode_mpack(bytes: &[u8], pos: &mut usize) -> MpackVal {
    let b = bytes[*pos];
    *pos += 1;
    match b {
        0x00..=0x7f => MpackVal::Int(i64::from(b)),
        0xe0..=0xff => MpackVal::Int(i64::from(b as i8)),
        0xc0 => MpackVal::Nil,
        0xc2 => MpackVal::Bool(false),
        0xc3 => MpackVal::Bool(true),
        0xcc => {
            let v = bytes[*pos];
            *pos += 1;
            MpackVal::Int(i64::from(v))
        }
        0xcd => {
            let v = u16::from_be_bytes([bytes[*pos], bytes[*pos + 1]]);
            *pos += 2;
            MpackVal::Int(i64::from(v))
        }
        0xce => {
            let v = u32::from_be_bytes([
                bytes[*pos],
                bytes[*pos + 1],
                bytes[*pos + 2],
                bytes[*pos + 3],
            ]);
            *pos += 4;
            MpackVal::Int(i64::from(v))
        }
        0xd0 => {
            let v = bytes[*pos] as i8;
            *pos += 1;
            MpackVal::Int(i64::from(v))
        }
        0xd1 => {
            let v = i16::from_be_bytes([bytes[*pos], bytes[*pos + 1]]);
            *pos += 2;
            MpackVal::Int(i64::from(v))
        }
        0xd2 => {
            let v = i32::from_be_bytes([
                bytes[*pos],
                bytes[*pos + 1],
                bytes[*pos + 2],
                bytes[*pos + 3],
            ]);
            *pos += 4;
            MpackVal::Int(i64::from(v))
        }
        0xa0..=0xbf => {
            let len = (b & 0x1f) as usize;
            let s = std::str::from_utf8(&bytes[*pos..*pos + len])
                .unwrap()
                .to_owned();
            *pos += len;
            MpackVal::Str(s)
        }
        0xd9 => {
            let len = bytes[*pos] as usize;
            *pos += 1;
            let s = std::str::from_utf8(&bytes[*pos..*pos + len])
                .unwrap()
                .to_owned();
            *pos += len;
            MpackVal::Str(s)
        }
        0xda => {
            let len = u16::from_be_bytes([bytes[*pos], bytes[*pos + 1]]) as usize;
            *pos += 2;
            let s = std::str::from_utf8(&bytes[*pos..*pos + len])
                .unwrap()
                .to_owned();
            *pos += len;
            MpackVal::Str(s)
        }
        0x90..=0x9f => {
            let len = (b & 0x0f) as usize;
            MpackVal::Array((0..len).map(|_| decode_mpack(bytes, pos)).collect())
        }
        0xdc => {
            let len = u16::from_be_bytes([bytes[*pos], bytes[*pos + 1]]) as usize;
            *pos += 2;
            MpackVal::Array((0..len).map(|_| decode_mpack(bytes, pos)).collect())
        }
        0x80..=0x8f => {
            let len = (b & 0x0f) as usize;
            let mut m = BTreeMap::new();
            for _ in 0..len {
                let MpackVal::Str(k) = decode_mpack(bytes, pos) else {
                    panic!("expected string map key");
                };
                let v = decode_mpack(bytes, pos);
                m.insert(k, v);
            }
            MpackVal::Map(m)
        }
        0xde => {
            let len = u16::from_be_bytes([bytes[*pos], bytes[*pos + 1]]) as usize;
            *pos += 2;
            let mut m = BTreeMap::new();
            for _ in 0..len {
                let MpackVal::Str(k) = decode_mpack(bytes, pos) else {
                    panic!("expected string map key");
                };
                let v = decode_mpack(bytes, pos);
                m.insert(k, v);
            }
            MpackVal::Map(m)
        }
        other => panic!("unsupported msgpack tag 0x{other:02x} at {}", *pos - 1),
    }
}

#[test]
fn pure_rust_api_metadata_matches_baseline_generated_header_when_present() {
    use build_codegen::api_dispatch::load_api_dispatch_from_upstream;
    use build_codegen::api_metadata::generate_api_metadata_from_upstream;

    let root = repo_root();
    let upstream = root.join("upstream/neovim");
    let api_dir = upstream.join("src/nvim/api");
    let gen_path = root.join("build/baseline/src/nvim/auto/api/private/api_metadata.generated.h");
    if !api_dir.exists() || !gen_path.exists() {
        return;
    }

    let model = load_api_dispatch_from_upstream(&api_dir);
    let (rust_bytes, _) = generate_api_metadata_from_upstream(&upstream, &model.exported_functions);

    let text = fs::read_to_string(&gen_path).unwrap();
    let start = text.find("packed_api_metadata[] = {").unwrap();
    let body = &text[start..];
    let body = &body[body.find('{').unwrap() + 1..body.find('}').unwrap()];
    let baseline_bytes: Vec<u8> = body
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<u8>().unwrap())
        .collect();

    let mut p1 = 0;
    let rust_decoded = decode_mpack(&rust_bytes, &mut p1);
    assert_eq!(p1, rust_bytes.len());

    let mut p2 = 0;
    let baseline_decoded = decode_mpack(&baseline_bytes, &mut p2);
    assert_eq!(p2, baseline_bytes.len());

    assert_eq!(
        rust_decoded, baseline_decoded,
        "pure-Rust api_metadata msgpack diverged from gen_api_metadata.lua"
    );
}

#[test]
fn steel_overlay_off_keeps_rpc_lua_metadata_bytes_identical() {
    use build_codegen::api_dispatch::{
        load_api_dispatch_from_upstream, load_api_dispatch_from_upstream_with_steel,
        render_api_dispatch_wrappers_rs, render_api_keysets_rs, render_lua_api_bindings_rs,
    };
    use build_codegen::api_metadata::generate_api_metadata_from_upstream;

    let root = repo_root();
    let upstream = root.join("upstream/neovim");
    let api_dir = upstream.join("src/nvim/api");
    if !api_dir.exists() {
        return;
    }

    let default_model = load_api_dispatch_from_upstream(&api_dir);
    let steel_off_model = load_api_dispatch_from_upstream_with_steel(&api_dir, false);

    assert_eq!(
        render_api_keysets_rs(&default_model.keysets),
        render_api_keysets_rs(&steel_off_model.keysets),
        "api_keysets.rs changed when steel overlay is OFF"
    );
    assert_eq!(
        render_api_dispatch_wrappers_rs(&default_model),
        render_api_dispatch_wrappers_rs(&steel_off_model),
        "api_dispatch_wrappers.rs changed when steel overlay is OFF"
    );
    assert_eq!(
        render_lua_api_bindings_rs(&default_model),
        render_lua_api_bindings_rs(&steel_off_model),
        "lua_api_bindings.rs changed when steel overlay is OFF"
    );
    let (meta_default, _) =
        generate_api_metadata_from_upstream(&upstream, &default_model.exported_functions);
    let (meta_off, _) =
        generate_api_metadata_from_upstream(&upstream, &steel_off_model.exported_functions);
    assert_eq!(
        meta_default, meta_off,
        "api_metadata.bin bytes changed when steel overlay is OFF"
    );
    assert!(
        !steel_off_model
            .functions
            .iter()
            .any(|f| f.name == "nvim_exec_steel"),
        "nvim_exec_steel must not appear when steel overlay is OFF"
    );
}

#[test]
fn steel_overlay_on_and_api_steel_renderer_cover_all_public_apis() {
    use build_codegen::api_dispatch::{
        load_api_dispatch_from_upstream_with_steel, render_api_dispatch_wrappers_rs,
        render_lua_api_bindings_rs,
    };
    use build_codegen::api_metadata::generate_api_metadata_from_upstream;
    use build_codegen::api_steel::{render_steel_api_bindings_rs, steel_api_function_names};

    let root = repo_root();
    let upstream = root.join("upstream/neovim");
    let api_dir = upstream.join("src/nvim/api");
    if !api_dir.exists() {
        return;
    }

    let model = load_api_dispatch_from_upstream_with_steel(&api_dir, true);

    // 1. `nvim_exec_steel` is present across RPC, Lua, Steel, and api_metadata.bin.
    let rpc_code = render_api_dispatch_wrappers_rs(&model);
    let lua_code = render_lua_api_bindings_rs(&model);
    let steel_code = render_steel_api_bindings_rs(&model);
    let (meta_bytes, _) = generate_api_metadata_from_upstream(&upstream, &model.exported_functions);

    assert!(rpc_code.contains("handle_nvim_exec_steel"));
    assert!(lua_code.contains("nlua_api_nvim_exec_steel"));
    assert!(steel_code.contains("fn steel_api_nvim_exec_steel("));
    assert!(
        model
            .exported_functions
            .iter()
            .any(|f| f.name == "nvim_exec_steel"
                && f.return_type == "Object"
                && f.parameters
                    == vec![
                        ("String".to_owned(), "code".to_owned()),
                        ("Array".to_owned(), "args".to_owned()),
                    ]),
        "nvim_exec_steel metadata entry mismatch"
    );
    assert!(
        meta_bytes
            .windows(b"nvim_exec_steel".len())
            .any(|w| w == b"nvim_exec_steel"),
        "api_metadata.bin missing nvim_exec_steel"
    );

    // 2. 100% coverage of Lua-exposed + `_vim*` API functions, including key FLASH symbols.
    let names = steel_api_function_names(&model);
    let expected_count = model
        .functions
        .iter()
        .filter(|f| f.lua || f.name.starts_with("_vim"))
        .count();
    assert_eq!(names.len(), expected_count);
    for required in [
        "nvim_buf_get_lines",
        "nvim_buf_set_lines",
        "nvim_buf_get_text",
        "nvim_buf_set_extmark",
        "nvim_create_autocmd",
        "nvim_create_augroup",
        "nvim_create_user_command",
        "nvim_create_buf",
        "nvim_open_win",
        "nvim_set_hl",
        "nvim_get_hl",
        "nvim_set_keymap",
        "nvim_set_option_value",
        "nvim_get_option_value",
        "nvim_exec2",
        "nvim_eval",
        "nvim_exec_steel",
    ] {
        assert!(
            names.contains(&required),
            "steel_api_bindings missing {required}"
        );
        let kind = if matches!(required, "nvim_get_option_value" | "nvim_buf_get_lines") {
            "Reference"
        } else {
            "Context"
        };
        assert!(
            steel_code.contains(&format!(
                "BuiltInFunctionType::{kind}(steel_api_{required})"
            )),
            "build_api_module missing registration for {required}"
        );
    }

    // 3. Structural invariants: module builder, reentrancy guard, panic catch, E5560,
    //    textlock, KeyDict conversion, and the direct `nvim_buf_get_lines` path.
    assert!(steel_code.contains("BuiltInModule::new(\"rvim/api\")"));
    assert!(steel_code.contains("crate::steel::push_vm_core(ctx)"));
    assert!(steel_code.contains("std::panic::catch_unwind"));
    assert!(steel_code.contains("crate::steel::is_deferred_safe()"));
    assert!(steel_code.contains("steel_to_keydict("));
    assert!(steel_code.contains("keydict_to_steel("));
    assert!(steel_code.contains("// SAFETY:"));

    let (_, get_lines_tail) = steel_code
        .split_once("fn steel_api_nvim_buf_get_lines(")
        .expect("steel_api_nvim_buf_get_lines");
    let get_lines_body = get_lines_tail.split("\nfn ").next().unwrap();
    assert!(
        get_lines_body
            .contains("crate::steel::buffer_lines::get_lines_steel(arg0, arg1, arg2, arg3, err)"),
        "nvim_buf_get_lines must call the direct Steel buffer reader"
    );
}
