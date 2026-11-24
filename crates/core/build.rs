//! Embeds Neovim's generated metadata, builtin Lua modules, Ex command definitions,
//! API keysets/dispatch wrappers, and Lua API C bindings into the Rust core library.
//!
//! CMake passes:
//! - `REOVIM_API_METADATA` (`api/private/api_metadata.generated.h`)
//! - `REOVIM_LUA_MODULES` (`lua/vim_module.generated.h`)
//! - `REOVIM_EX_CMDS_DEFS` (`ex_cmds_defs.generated.h`)
//! - `REOVIM_KEYSETS_DEFS` (`src/nvim/api/keysets_defs.h`)
//! - `REOVIM_API_DISPATCH_WRAPPERS` (`api/private/dispatch_wrappers.generated.h`)
//! - `REOVIM_LUA_API_BINDINGS` (`lua_api_c_bindings.generated.h`)
//! - `REOVIM_OPTIONS` (`options.generated.h`: the `options[]` table, formerly compiled into
//!   `option.c`; `options_enum.generated.h` is read from the same directory)
//! - `REOVIM_EVAL_FUNCS` (`funcs.generated.h`: the builtin Vimscript function table,
//!   formerly compiled into `eval/funcs.c`)
//!
//! Plain `cargo` runs without them emit empty stubs so `cargo test` and `cargo clippy` pass.
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    for var in [
        "REOVIM_API_METADATA",
        "REOVIM_LUA_MODULES",
        "REOVIM_EX_CMDS_DEFS",
        "REOVIM_KEYSETS_DEFS",
        "REOVIM_API_DISPATCH_WRAPPERS",
        "REOVIM_LUA_API_BINDINGS",
        "REOVIM_OPTIONS",
        "REOVIM_EVAL_FUNCS",
    ] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    api_metadata(&out_dir);
    lua_modules(&out_dir);
    options_table(&out_dir);
    ex_cmds_defs(&out_dir);
    api_keysets(&out_dir);
    api_dispatch_wrappers(&out_dir);
    lua_api_bindings(&out_dir);
    eval_funcs(&out_dir);
}

fn read_env_file(var: &str) -> Option<String> {
    let path = PathBuf::from(env::var_os(var)?);
    println!("cargo:rerun-if-changed={}", path.display());
    Some(
        fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {var} ({}): {e}", path.display())),
    )
}

fn parse_bytes(body: &str) -> Vec<u8> {
    body.split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(|item| item.parse::<u8>().expect("blob byte"))
        .collect()
}

fn api_metadata(out_dir: &Path) {
    let bytes = match read_env_file("REOVIM_API_METADATA") {
        Some(text) => {
            let start = text
                .find("packed_api_metadata[] = {")
                .expect("packed_api_metadata");
            let body = &text[start..];
            let body = &body[body.find('{').unwrap() + 1..body.find('}').expect("array end")];
            parse_bytes(body)
        }
        None => Vec::new(),
    };
    fs::write(out_dir.join("api_metadata.bin"), bytes).expect("write api_metadata.bin");
}

/// Writes `lua_modules.rs`: one blob per `builtin_modules[]` entry, in table order (each keeps
/// the trailing NUL the generator appends, which `sizeof` counted), and `BUILTIN_MODULES`, the
/// `{name, data, size}` table.
fn lua_modules(out_dir: &Path) {
    let mut entries = Vec::new();
    if let Some(text) = read_env_file("REOVIM_LUA_MODULES") {
        let table = text
            .find("static ModuleDef builtin_modules[] = {")
            .expect("builtin_modules");
        let index = &text[table..];
        let index = &index[index.find('{').unwrap() + 1..index.find("};").expect("table end")];
        // `  { "vim.inspect", vim_dot_inspect_module, sizeof vim_dot_inspect_module },`
        for line in index.lines().map(str::trim).filter(|line| !line.is_empty()) {
            let inner = line
                .strip_prefix('{')
                .and_then(|l| l.strip_suffix("},"))
                .expect("module entry");
            let fields: Vec<&str> = inner.split(',').map(str::trim).collect();
            let name = fields[0].trim_matches('"').to_owned();
            let var = fields[1];
            assert_eq!(fields[2], format!("sizeof {var}"), "module size expression");
            let head = format!("static const uint8_t {var}[] = {{");
            let start = text.find(&head).expect("module blob") + head.len();
            let body = &text[start..start + text[start..].find('}').expect("blob end")];
            entries.push((name, parse_bytes(body)));
        }
    }
    let mut code = String::new();
    for (i, (_, bytes)) in entries.iter().enumerate() {
        let file = out_dir.join(format!("lua_module_{i}.bin"));
        fs::write(&file, bytes).expect("write Lua module blob");
        writeln!(
            code,
            "static MODULE_{i}: [u8; {}] = *include_bytes!({:?});",
            bytes.len(),
            file.display().to_string()
        )
        .unwrap();
    }
    writeln!(
        code,
        "static BUILTIN_MODULES: Modules<{}> = Modules([",
        entries.len()
    )
    .unwrap();
    for (i, (name, bytes)) in entries.iter().enumerate() {
        assert!(
            name.bytes()
                .all(|b| b.is_ascii_graphic() && b != b'"' && b != b'\\')
        );
        writeln!(
            code,
            "    Module {{ name: c\"{name}\".as_ptr().cast(), data: MODULE_{i}.as_ptr(), size: {} }},",
            bytes.len()
        )
        .unwrap();
    }
    code.push_str("]);\n");
    fs::write(out_dir.join("lua_modules.rs"), code).expect("write lua_modules.rs");
}

// ---------------------------------------------------------------------------
// 1. Ex command definitions (`ex_cmds_defs.generated.h` -> `ex_cmds_defs.rs`)
// ---------------------------------------------------------------------------

fn addr_type_value(name: &str) -> i32 {
    match name {
        "ADDR_LINES" => 0,
        "ADDR_WINDOWS" => 1,
        "ADDR_ARGUMENTS" => 2,
        "ADDR_LOADED_BUFFERS" => 3,
        "ADDR_BUFFERS" => 4,
        "ADDR_TABS" => 5,
        "ADDR_TABS_RELATIVE" => 6,
        "ADDR_QUICKFIX_VALID" => 7,
        "ADDR_QUICKFIX" => 8,
        "ADDR_UNSIGNED" => 9,
        "ADDR_OTHER" => 10,
        "ADDR_NONE" => 11,
        other => panic!("unknown cmd_addr_T: {other}"),
    }
}

fn ex_cmds_defs(out_dir: &Path) {
    let Some(text) = read_env_file("REOVIM_EX_CMDS_DEFS") else {
        let stub = "\
pub const COMMAND_COUNT: i32 = 0;\n\
pub static CMDNAMES: SyncCmdDefs<0> = SyncCmdDefs([]);\n\
pub static CMDIDXS1: [u16; 26] = [0; 26];\n\
pub static CMDIDXS2: [[u8; 26]; 26] = [[0; 26]; 26];\n";
        fs::write(out_dir.join("ex_cmds_defs.rs"), stub).expect("write ex_cmds_defs.rs");
        return;
    };

    // Parse command_count
    let count_marker = "static const int command_count = ";
    let count_start = text.find(count_marker).expect("command_count") + count_marker.len();
    let count_end = count_start + text[count_start..].find(';').unwrap();
    let command_count: usize = text[count_start..count_end].trim().parse().unwrap();

    // Parse cmdnames[] entries
    let table_start = text
        .find("static CommandDefinition cmdnames[")
        .expect("cmdnames");
    let table_brace = table_start + text[table_start..].find('{').unwrap() + 1;
    let table_end = table_brace + text[table_brace..].find("\n};").expect("cmdnames end");
    let table_body = &text[table_brace..table_end];

    struct CmdEntry {
        name: String,
        func: String,
        preview: Option<String>,
        argt: u32,
        addr: i32,
    }
    let mut entries = Vec::with_capacity(command_count);
    let mut funcs = BTreeSet::new();
    let mut pfuncs = BTreeSet::new();

    // Each entry starts with `[CMD_...] = {` and ends with `},`
    let mut rest = table_body;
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
                // Map the 3 spell commands redirected via #define in ex_docmd.c
                let mapped = match f {
                    "ex_spellrepall" => "reovim_spell_repall_direct",
                    "ex_spellinfo" => "reovim_spell_info_direct",
                    "ex_spelldump" => "reovim_spell_ex_dump_direct",
                    other => other,
                };
                func = mapped.to_owned();
                funcs.insert(func.clone());
            } else if let Some(v) = line.strip_prefix(".cmd_preview_func = ") {
                let p = v.trim_end_matches(',').trim();
                if p != "NULL" {
                    let pf = p
                        .trim_start_matches("(ex_preview_func_T)&")
                        .trim_start_matches('&')
                        .trim()
                        .to_owned();
                    pfuncs.insert(pf.clone());
                    preview = Some(pf);
                }
            } else if let Some(v) = line.strip_prefix(".cmd_argt = ") {
                let n = v.trim_end_matches(',').trim().trim_end_matches(['L', 'U']);
                argt = n.parse().unwrap_or_else(|e| panic!("cmd_argt {n}: {e}"));
            } else if let Some(v) = line.strip_prefix(".cmd_addr_type = ") {
                addr = addr_type_value(v.trim_end_matches(',').trim());
            }
        }
        entries.push(CmdEntry {
            name,
            func,
            preview,
            argt,
            addr,
        });
    }
    assert_eq!(entries.len(), command_count, "cmdnames count mismatch");

    // Parse cmdidxs1[26]
    let idx1_start = text
        .find("static const uint16_t cmdidxs1[26] = {")
        .expect("cmdidxs1");
    let idx1_brace = idx1_start + text[idx1_start..].find('{').unwrap() + 1;
    let idx1_end = idx1_brace + text[idx1_brace..].find("};").unwrap();
    let idx1: Vec<u16> = strip_c_comments(&text[idx1_brace..idx1_end])
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<u16>().expect("cmdidxs1 item"))
        .collect();
    assert_eq!(idx1.len(), 26);

    // Parse cmdidxs2[26][26]
    let idx2_start = text
        .find("static const uint8_t cmdidxs2[26][26] = {")
        .expect("cmdidxs2");
    let idx2_brace = idx2_start + text[idx2_start..].find('{').unwrap() + 1;
    let idx2_end = idx2_brace + text[idx2_brace..].find("\n};").unwrap();
    let idx2_clean = strip_c_comments(&text[idx2_brace..idx2_end]);
    let mut idx2 = Vec::with_capacity(26);
    let mut r2 = idx2_clean.as_str();
    while let Some(b) = r2.find('{') {
        let e = b + r2[b..].find('}').unwrap();
        let row: Vec<u8> = r2[b + 1..e]
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.parse::<u8>().expect("cmdidxs2 item"))
            .collect();
        assert_eq!(row.len(), 26);
        idx2.push(row);
        r2 = &r2[e + 1..];
    }
    assert_eq!(idx2.len(), 26);

    let mut code = String::new();
    code.push_str("#[allow(clashing_extern_declarations)]\nunsafe extern \"C-unwind\" {\n");
    for f in &funcs {
        writeln!(code, "    fn {f}(eap: *mut core::ffi::c_void);").unwrap();
    }
    for pf in &pfuncs {
        writeln!(
            code,
            "    fn {pf}(eap: *mut core::ffi::c_void, ns: i32, bufnr: i32) -> i32;"
        )
        .unwrap();
    }
    code.push_str("}\n");
    writeln!(code, "pub const COMMAND_COUNT: i32 = {command_count};").unwrap();
    writeln!(
        code,
        "pub static CMDNAMES: SyncCmdDefs<{command_count}> = SyncCmdDefs(["
    )
    .unwrap();
    for e in &entries {
        let escaped = escape_rust_cstr(&e.name);
        let prev = match &e.preview {
            Some(pf) => format!("{pf} as *const core::ffi::c_void"),
            None => "core::ptr::null()".to_owned(),
        };
        writeln!(
            code,
            "    crate::command::lookup::Definition {{ name: c\"{escaped}\".as_ptr().cast::<u8>().cast_mut(), function: {} as *const core::ffi::c_void, preview: {prev}, flags: {}u32, address: {} }},",
            e.func, e.argt, e.addr
        )
        .unwrap();
    }
    code.push_str("]);\n");
    write!(code, "pub static CMDIDXS1: [u16; 26] = [").unwrap();
    for v in &idx1 {
        write!(code, "{v}, ").unwrap();
    }
    code.push_str("];\n");
    code.push_str("pub static CMDIDXS2: [[u8; 26]; 26] = [\n");
    for row in &idx2 {
        code.push_str("    [");
        for v in row {
            write!(code, "{v}, ").unwrap();
        }
        code.push_str("],\n");
    }
    code.push_str("];\n");

    fs::write(out_dir.join("ex_cmds_defs.rs"), code).expect("write ex_cmds_defs.rs");
}

fn strip_c_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i += 2;
        } else if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else {
            out.push(bytes[i] as char);
            i += 1;
        }
    }
    out
}

fn escape_rust_cstr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn rust_ident(name: &str) -> String {
    match name {
        "as" | "async" | "await" | "break" | "const" | "continue" | "crate" | "dyn" | "else"
        | "enum" | "extern" | "false" | "fn" | "for" | "if" | "impl" | "in" | "let" | "loop"
        | "match" | "mod" | "move" | "mut" | "pub" | "ref" | "return" | "self" | "Self"
        | "static" | "struct" | "super" | "trait" | "true" | "type" | "unsafe" | "use"
        | "where" | "while" | "abstract" | "become" | "box" | "do" | "final" | "macro"
        | "override" | "priv" | "try" | "typeof" | "unsized" | "virtual" | "yield" | "gen" => {
            format!("r#{name}")
        }
        other => other.to_owned(),
    }
}

fn c_api_type_to_rust(c_ty: &str) -> String {
    let t = c_ty.trim();
    if let Some(rest) = t.strip_prefix("Dict(")
        && let Some(name) = rest.strip_suffix(')')
    {
        return format!("KeyDict_{}", name.trim());
    }
    if t.starts_with("KeyDict_") {
        return t.to_owned();
    }
    let base = t.split('(').next().unwrap_or(t).trim();
    match base {
        "void" => "()".to_owned(),
        "OptionalKeys" => "u64".to_owned(),
        "Integer" | "HLGroupID" => "i64".to_owned(),
        "Boolean" => "bool".to_owned(),
        "Float" => "f64".to_owned(),
        "String" | "Enum" => "ApiString".to_owned(),
        "Array" | "ArrayOf" | "Tuple" | "StringArray" => "ApiArray".to_owned(),
        "Dict" | "DictOf" | "DictAs" => "ApiDict".to_owned(),
        "Object" | "Union" => "ApiObject".to_owned(),
        "Buffer" | "Window" | "Tabpage" | "LuaRef" | "LuaRefOf" => "i32".to_owned(),
        other => panic!("unknown Neovim API type: {other:?} (from {c_ty:?})"),
    }
}

// ---------------------------------------------------------------------------
// 2. API KeyDict structs (`keysets_defs.h` -> `api_keysets.rs`)
// ---------------------------------------------------------------------------

fn api_keysets(out_dir: &Path) {
    let Some(text) = read_env_file("REOVIM_KEYSETS_DEFS") else {
        fs::write(out_dir.join("api_keysets.rs"), "").expect("write api_keysets.rs");
        return;
    };

    let clean = strip_c_comments(&text);
    let mut code = String::new();
    let mut rest = clean.as_str();

    while let Some(pos) = rest.find("typedef struct") {
        let brace = pos + rest[pos..].find('{').unwrap() + 1;
        let end_brace = brace + rest[brace..].find('}').unwrap();
        let body = &rest[brace..end_brace];
        let after = &rest[end_brace + 1..];
        let semi = after.find(';').unwrap();
        let tag = after[..semi].trim();
        rest = &after[semi + 1..];

        let Some(dict_name) = tag.strip_prefix("Dict(").and_then(|s| s.strip_suffix(')')) else {
            continue;
        };
        let struct_name = format!("KeyDict_{}", dict_name.trim());
        writeln!(
            code,
            "#[repr(C)]\n#[allow(non_camel_case_types, non_snake_case, dead_code)]\npub struct {struct_name} {{"
        )
        .unwrap();

        for raw_stmt in body.split(';') {
            let stmt: String = raw_stmt.split_whitespace().collect::<Vec<_>>().join(" ");
            if stmt.is_empty() {
                continue;
            }
            // Strip optional `DictKey(...)` suffix
            let cleaned = if let Some(dk) = stmt.find("DictKey(") {
                stmt[..dk].trim()
            } else {
                stmt.as_str()
            };
            // Split off the trailing identifier (field name)
            let split_idx = cleaned
                .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .expect("field separator")
                + 1;
            let ty_str = cleaned[..split_idx].trim();
            let field_name = cleaned[split_idx..].trim();
            let rust_ty = c_api_type_to_rust(ty_str);
            let ident = rust_ident(field_name);
            writeln!(code, "    pub {ident}: {rust_ty},").unwrap();
        }
        code.push_str("}\n");
    }

    fs::write(out_dir.join("api_keysets.rs"), code).expect("write api_keysets.rs");
}

// ---------------------------------------------------------------------------
// 3. API dispatch wrappers (`dispatch_wrappers.generated.h` -> `api_dispatch_wrappers.rs`)
// ---------------------------------------------------------------------------

fn object_type_const(name: &str) -> i32 {
    match name {
        "kUnpackTypeStringArray" => -1,
        "kObjectTypeNil" => 0,
        "kObjectTypeBoolean" => 1,
        "kObjectTypeInteger" => 2,
        "kObjectTypeFloat" => 3,
        "kObjectTypeString" => 4,
        "kObjectTypeArray" => 5,
        "kObjectTypeDict" => 6,
        "kObjectTypeLuaRef" => 7,
        "kObjectTypeBuffer" => 8,
        "kObjectTypeWindow" => 9,
        "kObjectTypeTabpage" => 10,
        other => panic!("unknown ObjectType/UnpackType: {other}"),
    }
}

fn api_dispatch_wrappers(out_dir: &Path) {
    let Some(text) = read_env_file("REOVIM_API_DISPATCH_WRAPPERS") else {
        let stub = "\
#[unsafe(no_mangle)]\n\
pub static method_handlers: SyncHandlers<0> = SyncHandlers([]);\n\
static REOVIM_API_METHOD_POSITIONS: [u8; 1] = [0];\n\
static REOVIM_API_METHOD_RANGES: [[[u16; 2]; 128]; 1] = [[[0; 2]; 128]; 1];\n\
#[unsafe(no_mangle)]\n\
pub static reovim_api_dispatch_host: Host = Host {\n\
    helpers: &raw const reovim_api_helpers_host,\n\
    methods: method_handlers.0.as_ptr(),\n\
    method_count: 0,\n\
    positions: REOVIM_API_METHOD_POSITIONS.as_ptr(),\n\
    ranges: REOVIM_API_METHOD_RANGES.as_ptr(),\n\
    lengths: 1,\n\
};\n";
        fs::write(out_dir.join("api_dispatch_wrappers.rs"), stub)
            .expect("write api_dispatch_wrappers.rs");
        return;
    };

    let mut code = String::new();
    let mut extern_fns: BTreeMap<String, (Vec<String>, String)> = BTreeMap::new();

    // 3a. Parse all KeySetLink <name>_table[] = { ... };
    let mut rest = text.as_str();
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
        let body_end = body_start + after[body_start..].find("};").expect("table end");
        let body = &after[body_start..body_end];
        rest = &after[body_end + 2..];

        let mut rows = Vec::new();
        for line in body.lines().map(str::trim).filter(|l| l.starts_with('{')) {
            let inner = line
                .strip_prefix('{')
                .and_then(|l| l.strip_suffix("},"))
                .expect("KeySetLink row");
            // Parse carefully because `offsetof(KeyDict_x, y)` has a comma inside parens!
            let parts = split_top_level_commas(inner);
            assert_eq!(parts.len(), 5, "KeySetLink row: {line}");
            let key_lit = parts[0].trim();
            let off_expr = parts[1].trim();
            let ty_val = object_type_const(parts[2].trim());
            let opt_idx: i32 = parts[3].trim().parse().expect("opt_index");
            let is_hl = parts[4].trim() == "true";

            if key_lit == "NULL" {
                rows.push((None, "0".to_owned(), ty_val, opt_idx, is_hl));
            } else {
                let key = key_lit.trim_matches('"').to_owned();
                let off_inner = off_expr
                    .strip_prefix("offsetof(")
                    .and_then(|s| s.strip_suffix(')'))
                    .expect("offsetof");
                let mut it = off_inner.split(',');
                let st = it.next().unwrap().trim();
                let fld = rust_ident(it.next().unwrap().trim());
                let rust_off = format!("core::mem::offset_of!({st}, {fld})");
                rows.push((Some(key), rust_off, ty_val, opt_idx, is_hl));
            }
        }

        let n = rows.len();
        writeln!(
            code,
            "#[unsafe(no_mangle)]\npub static {table_name}_table: SyncKeyTable<{n}> = SyncKeyTable(["
        )
        .unwrap();
        for (key, off, ty_val, opt_idx, is_hl) in &rows {
            let name_expr = match key {
                Some(k) => format!("c\"{}\".as_ptr().cast()", escape_rust_cstr(k)),
                None => "core::ptr::null()".to_owned(),
            };
            writeln!(
                code,
                "    Key {{ name: {name_expr}, offset: {off}, kind: {ty_val}, optional: {opt_idx}, highlight: {is_hl} }},"
            )
            .unwrap();
        }
        code.push_str("]);\n");

        // Emit `<table_name>_hash`
        writeln!(
            code,
            "#[unsafe(no_mangle)]\npub unsafe extern \"C\" fn {table_name}_hash(text: *const u8, len: usize) -> i32 {{"
        )
        .unwrap();
        if rows.iter().all(|(k, ..)| k.is_none()) {
            code.push_str("    let _ = (text, len);\n    -1\n}\n");
        } else {
            code.push_str("    if text.is_null() { return -1; }\n");
            code.push_str("    let slice = unsafe { core::slice::from_raw_parts(text, len) };\n");
            code.push_str("    match slice {\n");
            for (idx, (key, ..)) in rows.iter().enumerate() {
                if let Some(k) = key {
                    writeln!(code, "        b\"{}\" => {idx},", escape_rust_cstr(k)).unwrap();
                }
            }
            code.push_str("        _ => -1,\n    }\n}\n");
        }

        // Emit `KeyDict_<table_name>_get_field`
        writeln!(
            code,
            "#[unsafe(no_mangle)]\npub unsafe extern \"C\" fn KeyDict_{table_name}_get_field(text: *const u8, len: usize) -> *mut Key {{\n\
             \x20   let hash = unsafe {{ {table_name}_hash(text, len) }};\n\
             \x20   if hash < 0 {{ core::ptr::null_mut() }} else {{ unsafe {{ (&raw const {table_name}_table.0).cast::<Key>().add(hash as usize).cast_mut() }} }}\n\
             }}\n"
        )
        .unwrap();
    }

    // 3b. Parse all `Object handle_<name>(uint64_t channel_id, Array args, Arena* arena, Error *error)`
    let mut hrest = text.as_str();
    let sig_suffix = "(uint64_t channel_id, Array args, Arena* arena, Error *error)\n{";
    while let Some(pos) = hrest.find("Object handle_") {
        let after = &hrest[pos + "Object ".len()..];
        let Some(sig_pos) = after.find(sig_suffix) else {
            hrest = after;
            continue;
        };
        let handle_name = after[..sig_pos].trim();
        let body_start = sig_pos + sig_suffix.len();
        let body_end = body_start + after[body_start..].find("\n}\n").expect("handle end");
        let body = &after[body_start..body_end];
        hrest = &after[body_end + 3..];

        emit_handle_fn(&mut code, handle_name, body, &mut extern_fns);
    }

    // 3c. Parse `const MsgpackRpcRequestHandler method_handlers[] = { ... };`
    let mh_marker = "const MsgpackRpcRequestHandler method_handlers[] = {";
    let mh_start = text.find(mh_marker).expect("method_handlers") + mh_marker.len();
    let mh_end = mh_start + text[mh_start..].find("};").expect("method_handlers end");
    let mut handlers = Vec::new();
    for line in text[mh_start..mh_end].lines().map(str::trim) {
        if !line.starts_with('{') {
            continue;
        }
        let name = extract_between(line, ".name = \"", "\"").expect("handler name");
        let func = extract_between(line, ".fn = ", ",")
            .expect("handler fn")
            .trim();
        let fast = extract_between(line, ".fast = ", ",")
            .expect("handler fast")
            .trim();
        let ret_alloc = extract_between(line, ".ret_alloc = ", "}")
            .expect("handler ret_alloc")
            .trim();
        handlers.push((
            name.to_owned(),
            func.to_owned(),
            fast == "true",
            ret_alloc == "true",
        ));
    }
    let mh_len = handlers.len();
    writeln!(
        code,
        "#[unsafe(no_mangle)]\npub static method_handlers: SyncHandlers<{mh_len}> = SyncHandlers(["
    )
    .unwrap();
    for (name, func, fast, ret_alloc) in &handlers {
        writeln!(
            code,
            "    Handler {{ name: c\"{}\".as_ptr().cast(), function: Some({func}), fast: {fast}, allocated: {ret_alloc} }},",
            escape_rust_cstr(name)
        )
        .unwrap();
    }
    code.push_str("]);\n");

    // 3d. Parse `reovim_api_method_positions[N]` and `reovim_api_method_ranges[N][128][2]`
    let pos_marker = "static const uint8_t reovim_api_method_positions[";
    let pos_start = text.find(pos_marker).expect("positions") + pos_marker.len();
    let pos_len: usize = text[pos_start..pos_start + text[pos_start..].find(']').unwrap()]
        .trim()
        .parse()
        .unwrap();
    let pos_brace = pos_start + text[pos_start..].find('{').unwrap() + 1;
    let pos_end = pos_brace + text[pos_brace..].find("};").unwrap();
    let mut positions = vec![0u8; pos_len];
    for line in text[pos_brace..pos_end].lines().map(str::trim) {
        if let Some(rest_l) = line.strip_prefix('[') {
            let idx: usize = rest_l[..rest_l.find(']').unwrap()].trim().parse().unwrap();
            let val: u8 = rest_l[rest_l.find('=').unwrap() + 1..]
                .trim()
                .trim_end_matches(',')
                .parse()
                .unwrap();
            positions[idx] = val;
        }
    }

    let rng_marker = "static const uint16_t reovim_api_method_ranges[";
    let rng_start = text.find(rng_marker).expect("ranges") + rng_marker.len();
    let rng_brace = rng_start + text[rng_start..].find('{').unwrap() + 1;
    let rng_end = rng_brace + text[rng_brace..].find("\n};").unwrap();
    let mut ranges = vec![[[0u16; 2]; 128]; pos_len];
    let mut cur_len: Option<usize> = None;
    for line in text[rng_brace..rng_end].lines().map(str::trim) {
        if line.ends_with("= {") && line.starts_with('[') {
            let idx: usize = line[1..line.find(']').unwrap()].trim().parse().unwrap();
            cur_len = Some(idx);
        } else if line == "}," {
            cur_len = None;
        } else if let Some(l) = cur_len
            && line.starts_with('[')
        {
            let ch: usize = line[1..line.find(']').unwrap()].trim().parse().unwrap();
            let brace_i = line.find('{').unwrap() + 1;
            let brace_e = line.find('}').unwrap();
            let mut nums = line[brace_i..brace_e].split(',');
            let lo: u16 = nums.next().unwrap().trim().parse().unwrap();
            let hi: u16 = nums.next().unwrap().trim().parse().unwrap();
            ranges[l][ch] = [lo, hi];
        }
    }

    write!(
        code,
        "static REOVIM_API_METHOD_POSITIONS: [u8; {pos_len}] = ["
    )
    .unwrap();
    for p in &positions {
        write!(code, "{p}, ").unwrap();
    }
    code.push_str("];\n");
    writeln!(
        code,
        "static REOVIM_API_METHOD_RANGES: [[[u16; 2]; 128]; {pos_len}] = ["
    )
    .unwrap();
    for table in &ranges {
        code.push_str("    [");
        for [lo, hi] in table {
            write!(code, "[{lo},{hi}],").unwrap();
        }
        code.push_str("],\n");
    }
    code.push_str("];\n");
    writeln!(
        code,
        "#[unsafe(no_mangle)]\n\
         pub static reovim_api_dispatch_host: Host = Host {{\n\
         \x20   helpers: &raw const reovim_api_helpers_host,\n\
         \x20   methods: method_handlers.0.as_ptr(),\n\
         \x20   method_count: {mh_len},\n\
         \x20   positions: REOVIM_API_METHOD_POSITIONS.as_ptr(),\n\
         \x20   ranges: REOVIM_API_METHOD_RANGES.as_ptr(),\n\
         \x20   lengths: {pos_len},\n\
         }};"
    )
    .unwrap();

    // Emit extern declarations for all called API functions
    let mut header =
        String::from("#[allow(clashing_extern_declarations)]\nunsafe extern \"C-unwind\" {\n");
    for (fname, (params, ret)) in &extern_fns {
        let pstr = params
            .iter()
            .enumerate()
            .map(|(i, t)| format!("a{i}: {t}"))
            .collect::<Vec<_>>()
            .join(", ");
        if ret == "()" {
            writeln!(header, "    fn {fname}({pstr});").unwrap();
        } else {
            writeln!(header, "    fn {fname}({pstr}) -> {ret};").unwrap();
        }
    }
    header.push_str("}\n");

    fs::write(
        out_dir.join("api_dispatch_wrappers.rs"),
        format!("{header}{code}"),
    )
    .expect("write api_dispatch_wrappers.rs");
}

fn emit_handle_fn(
    code: &mut String,
    handle_name: &str,
    body: &str,
    extern_fns: &mut BTreeMap<String, (Vec<String>, String)>,
) {
    // Parse arg declarations: `  <Type> arg_<j>;`
    let mut arg_types: Vec<String> = Vec::new();
    for line in body.lines().map(str::trim) {
        if line.starts_with("if (args.size") {
            break;
        }
        if let Some(rest) = line.strip_suffix(';') {
            let parts: Vec<&str> = rest.split_whitespace().collect();
            if parts.len() == 2
                && let Some(num) = parts[1].strip_prefix("arg_")
                && !num.is_empty()
                && num.bytes().all(|b| b.is_ascii_digit())
            {
                arg_types.push(parts[0].to_owned());
            }
        }
    }

    // Parse expected arg type strings from error messages (for exact error fidelity)
    let mut expected_param_names: Vec<String> = vec![String::new(); arg_types.len()];
    for line in body.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("\"Wrong type for argument ") {
            let num_end = rest.find(' ').unwrap();
            let idx: usize = rest[..num_end].parse::<usize>().unwrap() - 1;
            let exp = extract_between(rest, ", expecting ", "\");").expect("expecting type");
            expected_param_names[idx] = exp.to_owned();
        }
    }

    let api_name = handle_name.strip_prefix("handle_").unwrap();
    let has_text_locked = body.contains("if (text_locked())");
    let has_textlock_cmdwin = body.contains("if (textlock != 0 || expr_map_locked())");
    let can_fail = body.contains("if (ERROR_SET(error))");

    // Find the call line: either `<RetType> rv = <api_name>(<args>);` or `<api_name>(<args>);`
    let call_needle = format!("{api_name}(");
    let call_line = body
        .lines()
        .map(str::trim)
        .find(|l| l.contains(&call_needle) && l.ends_with(");"))
        .unwrap_or_else(|| panic!("call line for {handle_name}"));
    let (ret_c_ty, call_args_str) = if let Some(eq_pos) = call_line.find(" rv = ") {
        let rty = call_line[..eq_pos].trim();
        let after = &call_line[eq_pos + " rv = ".len()..];
        let args = after
            .strip_prefix(&call_needle)
            .and_then(|s| s.strip_suffix(");"))
            .unwrap();
        (rty.to_owned(), args)
    } else {
        let args = call_line
            .strip_prefix(&call_needle)
            .and_then(|s| s.strip_suffix(");"))
            .unwrap();
        ("void".to_owned(), args)
    };

    let call_args: Vec<&str> = if call_args_str.trim().is_empty() {
        Vec::new()
    } else {
        call_args_str.split(',').map(str::trim).collect()
    };

    // Build extern signature for `api_name`
    let mut extern_params = Vec::new();
    let mut rust_call_args = Vec::new();
    for ca in &call_args {
        if *ca == "channel_id" {
            extern_params.push("u64".to_owned());
            rust_call_args.push("channel_id".to_owned());
        } else if *ca == "args" {
            extern_params.push("ApiArray".to_owned());
            rust_call_args.push("args".to_owned());
        } else if *ca == "arena" {
            extern_params.push("*mut Arena".to_owned());
            rust_call_args.push("arena".to_owned());
        } else if *ca == "NULL" {
            extern_params.push("*mut core::ffi::c_void".to_owned());
            rust_call_args.push("core::ptr::null_mut()".to_owned());
        } else if *ca == "error" {
            extern_params.push("*mut ApiError".to_owned());
            rust_call_args.push("error".to_owned());
        } else if let Some(stripped) = ca.strip_prefix("&arg_") {
            let idx: usize = stripped.parse::<usize>().unwrap() - 1;
            let kty = &arg_types[idx];
            extern_params.push(format!("*mut {kty}"));
            rust_call_args.push(format!("&mut arg_{}", idx + 1));
        } else if let Some(stripped) = ca.strip_prefix("arg_") {
            let idx: usize = stripped.parse::<usize>().unwrap() - 1;
            let rty = c_api_type_to_rust(&arg_types[idx]);
            extern_params.push(rty);
            rust_call_args.push(format!("arg_{}", idx + 1));
        } else {
            panic!("unexpected call arg {ca:?} in {handle_name}");
        }
    }
    let ret_rust_ty = c_api_type_to_rust(&ret_c_ty);
    extern_fns
        .entry(api_name.to_owned())
        .or_insert((extern_params, ret_rust_ty.clone()));

    let nargs = arg_types.len();
    writeln!(
        code,
        "#[unsafe(no_mangle)]\n\
         #[allow(unused_variables, unused_mut)]\n\
         pub unsafe extern \"C\" fn {handle_name}(channel_id: u64, args: ApiArray, arena: *mut Arena, error: *mut ApiError) -> ApiObject {{\n\
         \x20   unsafe {{\n\
         \x20       if args.size != {nargs} {{\n\
         \x20           api_set_error(error, 0, c\"Wrong number of arguments: expecting {nargs} but got %zu\".as_ptr().cast(), args.size);\n\
         \x20           return nil_object();\n\
         \x20       }}"
    )
    .unwrap();

    for (i, aty) in arg_types.iter().enumerate() {
        let j = i + 1;
        let exp = escape_rust_cstr(&expected_param_names[i]);
        let err_stmt = format!(
            "api_set_error(error, 0, c\"Wrong type for argument {j} when calling {api_name}, expecting {exp}\".as_ptr().cast()); return nil_object();"
        );
        if aty == "Object" {
            writeln!(code, "        let arg_{j} = *args.items.add({i});").unwrap();
        } else if aty.starts_with("KeyDict_") {
            writeln!(
                code,
                "        let mut arg_{j}: {aty} = core::mem::zeroed();\n\
                 \x20       let item_{j} = *args.items.add({i});\n\
                 \x20       if item_{j}.kind == 6 {{\n\
                 \x20           if !api_dict_to_keydict((&raw mut arg_{j}).cast(), {aty}_get_field, item_{j}.data.dict, error) {{ return nil_object(); }}\n\
                 \x20       }} else if item_{j}.kind == 5 && item_{j}.data.array.size == 0 {{\n\
                 \x20       }} else {{ {err_stmt} }}"
            )
            .unwrap();
        } else if matches!(aty.as_str(), "Buffer" | "Window" | "Tabpage") {
            let kind_id = match aty.as_str() {
                "Buffer" => 8,
                "Window" => 9,
                "Tabpage" => 10,
                _ => unreachable!(),
            };
            writeln!(
                code,
                "        let item_{j} = *args.items.add({i});\n\
                 \x20       let arg_{j}: i32 = if (item_{j}.kind == {kind_id} || item_{j}.kind == 2) && item_{j}.data.integer >= 0 {{\n\
                 \x20           item_{j}.data.integer as i32\n\
                 \x20       }} else {{ {err_stmt} }};"
            )
            .unwrap();
        } else if aty == "Boolean" {
            writeln!(
                code,
                "        let item_{j} = *args.items.add({i});\n\
                 \x20       let arg_{j}: bool = if item_{j}.kind == 1 {{\n\
                 \x20           item_{j}.data.boolean\n\
                 \x20       }} else if item_{j}.kind == 2 && item_{j}.data.integer >= 0 {{\n\
                 \x20           (item_{j}.data.integer as i32) != 0\n\
                 \x20       }} else {{ {err_stmt} }};"
            )
            .unwrap();
        } else if aty == "Float" {
            writeln!(
                code,
                "        let item_{j} = *args.items.add({i});\n\
                 \x20       let arg_{j}: f64 = if item_{j}.kind == 3 {{\n\
                 \x20           item_{j}.data.floating\n\
                 \x20       }} else if item_{j}.kind == 2 {{\n\
                 \x20           item_{j}.data.integer as f64\n\
                 \x20       }} else {{ {err_stmt} }};"
            )
            .unwrap();
        } else if aty == "Dict" {
            writeln!(
                code,
                "        let item_{j} = *args.items.add({i});\n\
                 \x20       let arg_{j}: ApiDict = if item_{j}.kind == 6 {{\n\
                 \x20           item_{j}.data.dict\n\
                 \x20       }} else if item_{j}.kind == 5 && item_{j}.data.array.size == 0 {{\n\
                 \x20           ApiDict {{ size: 0, capacity: 0, items: core::ptr::null_mut() }}\n\
                 \x20       }} else {{ {err_stmt} }};"
            )
            .unwrap();
        } else {
            let (kind_id, rust_ty, field) = match aty.as_str() {
                "Integer" => (2, "i64", "integer"),
                "String" => (4, "ApiString", "string"),
                "Array" => (5, "ApiArray", "array"),
                "LuaRef" => (7, "i32", "lua_ref"),
                other => panic!("unexpected handle arg type {other} in {handle_name}"),
            };
            writeln!(
                code,
                "        let item_{j} = *args.items.add({i});\n\
                 \x20       let arg_{j}: {rust_ty} = if item_{j}.kind == {kind_id} {{ item_{j}.data.{field} }} else {{ {err_stmt} }};"
            )
            .unwrap();
        }
    }

    if has_text_locked {
        code.push_str(
            "        if text_locked() {\n\
             \x20           api_set_error(error, 0, c\"%s\".as_ptr().cast(), get_text_locked_msg());\n\
             \x20           return nil_object();\n\
             \x20       }\n",
        );
    } else if has_textlock_cmdwin {
        code.push_str(
            "        if textlock != 0 || expr_map_locked() {\n\
             \x20           api_set_error(error, 0, c\"%s\".as_ptr().cast(), (&raw const e_textlock).cast::<u8>());\n\
             \x20           return nil_object();\n\
             \x20       }\n",
        );
    }

    let call_expr = format!("{api_name}({})", rust_call_args.join(", "));
    if ret_rust_ty == "()" {
        writeln!(code, "        {call_expr};").unwrap();
        if can_fail {
            code.push_str("        if (*error).kind != -1 { return nil_object(); }\n");
        }
        code.push_str("        nil_object()\n");
    } else {
        writeln!(code, "        let mut rv = {call_expr};").unwrap();
        if can_fail {
            code.push_str("        if (*error).kind != -1 { return nil_object(); }\n");
        }
        if let Some(kname) = ret_rust_ty.strip_prefix("KeyDict_") {
            writeln!(
                code,
                "        let d = api_keydict_to_dict((&raw mut rv).cast(), (&raw const {kname}_table.0).cast::<Key>().cast_mut(), {kname}_table.0.len(), arena);\n\
                 \x20       ApiObject {{ kind: 6, data: ApiData {{ dict: d }} }}"
            )
            .unwrap();
        } else {
            let wrap = match ret_c_ty.split('(').next().unwrap().trim() {
                "Boolean" => "ApiObject { kind: 1, data: ApiData { boolean: rv } }",
                "Integer" | "HLGroupID" => "ApiObject { kind: 2, data: ApiData { integer: rv } }",
                "Float" => "ApiObject { kind: 3, data: ApiData { floating: rv } }",
                "String" | "Enum" => "ApiObject { kind: 4, data: ApiData { string: rv } }",
                "Array" | "ArrayOf" | "Tuple" | "StringArray" => {
                    "ApiObject { kind: 5, data: ApiData { array: rv } }"
                }
                "Dict" | "DictOf" | "DictAs" => "ApiObject { kind: 6, data: ApiData { dict: rv } }",
                "LuaRef" | "LuaRefOf" => "ApiObject { kind: 7, data: ApiData { lua_ref: rv } }",
                "Buffer" => "ApiObject { kind: 8, data: ApiData { integer: rv as i64 } }",
                "Window" => "ApiObject { kind: 9, data: ApiData { integer: rv as i64 } }",
                "Tabpage" => "ApiObject { kind: 10, data: ApiData { integer: rv as i64 } }",
                "Object" | "Union" => "rv",
                other => panic!("unexpected return type {other} in {handle_name}"),
            };
            writeln!(code, "        {wrap}").unwrap();
        }
    }
    code.push_str("    }\n}\n");
}

// ---------------------------------------------------------------------------
// 4. Lua API bindings (`lua_api_c_bindings.generated.h` -> `lua_api_bindings.rs`)
// ---------------------------------------------------------------------------

fn lua_api_bindings(out_dir: &Path) {
    let Some(text) = read_env_file("REOVIM_LUA_API_BINDINGS") else {
        let stub = "\
#[unsafe(no_mangle)]\n\
pub unsafe extern \"C-unwind\" fn nlua_add_api_functions(_lstate: *mut State) {}\n";
        fs::write(out_dir.join("lua_api_bindings.rs"), stub).expect("write lua_api_bindings.rs");
        return;
    };

    let mut code = String::new();
    let mut extern_fns: BTreeMap<String, (Vec<String>, String)> = BTreeMap::new();
    let mut registered: Vec<(String, String)> = Vec::new();

    let mut rest = text.as_str();
    let prefix = "static int nlua_api_";
    while let Some(pos) = rest.find(prefix) {
        let after = &rest[pos + "static int ".len()..];
        let sig_end = after.find("(lua_State *lstate)\n{").expect("nlua sig");
        let fn_name = after[..sig_end].trim();
        let body_start = sig_end + "(lua_State *lstate)\n{".len();
        let body_end = body_start + after[body_start..].find("\n}\n").expect("nlua end");
        let body = &after[body_start..body_end];
        rest = &after[body_end + 3..];

        let api_name = fn_name.strip_prefix("nlua_api_").unwrap();
        registered.push((fn_name.to_owned(), api_name.to_owned()));
        emit_lua_api_fn(&mut code, fn_name, api_name, body, &mut extern_fns);
    }

    // Emit `nlua_add_api_functions`
    writeln!(
        code,
        "#[unsafe(no_mangle)]\n\
         pub unsafe extern \"C-unwind\" fn nlua_add_api_functions(lstate: *mut State) {{\n\
         \x20   unsafe {{\n\
         \x20       lua_createtable(lstate, 0, {});",
        registered.len()
    )
    .unwrap();
    for (binding, api) in &registered {
        writeln!(
            code,
            "        lua_pushcclosure(lstate, {binding}, 0);\n\
             \x20       lua_setfield(lstate, -2, c\"{api}\".as_ptr().cast());"
        )
        .unwrap();
    }
    code.push_str(
        "        lua_setfield(lstate, -2, c\"api\".as_ptr().cast());\n\
         \x20   }\n\
         }\n",
    );

    let mut header =
        String::from("#[allow(clashing_extern_declarations)]\nunsafe extern \"C-unwind\" {\n");
    for (fname, (params, ret)) in &extern_fns {
        let pstr = params
            .iter()
            .enumerate()
            .map(|(i, t)| format!("a{i}: {t}"))
            .collect::<Vec<_>>()
            .join(", ");
        if ret == "()" {
            writeln!(header, "    fn {fname}({pstr});").unwrap();
        } else {
            writeln!(header, "    fn {fname}({pstr}) -> {ret};").unwrap();
        }
    }
    header.push_str("}\n");

    fs::write(
        out_dir.join("lua_api_bindings.rs"),
        format!("{header}{code}"),
    )
    .expect("write lua_api_bindings.rs");
}

fn emit_lua_api_fn(
    code: &mut String,
    fn_name: &str,
    api_name: &str,
    body: &str,
    extern_fns: &mut BTreeMap<String, (Vec<String>, String)>,
) {
    // Expected argument count from `if (lua_gettop(lstate) != N)`
    let expected_args: usize = extract_between(body, "if (lua_gettop(lstate) != ", ")")
        .expect("lua_gettop")
        .trim()
        .parse()
        .unwrap();
    let expected_msg =
        extract_between(body, "kErrorTypeValidation, \"", "\"").expect("expected msg");
    let check_deferred = body.contains("if (!nlua_is_deferred_safe())");
    let has_text_locked = body.contains("if (text_locked())");
    let has_textlock_cmdwin = body.contains("if (textlock != 0 || expr_map_locked())");

    // Parse popped arguments in order of appearance (which is N down to 1)
    enum PopKind {
        KeyDict {
            idx: usize,
            kty: String,
            table: String,
        },
        Scalar {
            idx: usize,
            rust_ty: String,
            pop_fn: String,
            extra_bool: Option<bool>,
            err_param: String,
            free_fn: Option<String>,
        },
    }
    let mut pops: Vec<PopKind> = Vec::new();
    let mut arg_rust_types: BTreeMap<usize, String> = BTreeMap::new();
    let lines: Vec<&str> = body.lines().map(str::trim).collect();
    for (li, line) in lines.iter().enumerate() {
        if line.starts_with("KeyDict_") && line.ends_with("= KEYDICT_INIT;") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            let kty = parts[0].to_owned();
            let idx: usize = parts[1].strip_prefix("arg").unwrap().parse().unwrap();
            let table = format!("{}_table", kty.strip_prefix("KeyDict_").unwrap());
            arg_rust_types.insert(idx, kty.clone());
            pops.push(PopKind::KeyDict { idx, kty, table });
        } else if line.starts_with("const ") && line.contains(" = nlua_pop_") {
            let eq = line.find(" = nlua_pop_").unwrap();
            let lhs = line["const ".len()..eq].trim();
            let sp = lhs
                .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap()
                + 1;
            let c_ty = lhs[..sp].trim();
            let idx: usize = lhs[sp..].strip_prefix("arg").unwrap().parse().unwrap();
            let rhs = &line[eq + " = ".len()..];
            let paren = rhs.find('(').unwrap();
            let raw_pop = &rhs[..paren];
            let pop_fn = match raw_pop {
                "nlua_pop_Buffer" | "nlua_pop_Window" | "nlua_pop_Tabpage" => {
                    "nlua_pop_handle".to_owned()
                }
                other => other.to_owned(),
            };
            let extra_bool = if rhs.contains("(lstate, true, ") {
                Some(true)
            } else if rhs.contains("(lstate, false, ") {
                Some(false)
            } else {
                None
            };
            // Next lines contain `err_param = "<name>";`
            let mut err_param = String::new();
            for next_l in lines.iter().skip(li + 1).take(4) {
                if let Some(ep) = extract_between(next_l, "err_param = \"", "\";") {
                    err_param = ep.to_owned();
                    break;
                }
            }
            let rust_ty = c_api_type_to_rust(c_ty);
            let free_fn = if body.contains(&format!("api_luarefs_free_object(arg{idx});")) {
                Some("api_luarefs_free_object".to_owned())
            } else if body.contains(&format!("api_luarefs_free_dict(arg{idx});")) {
                Some("api_luarefs_free_dict".to_owned())
            } else if body.contains(&format!("api_free_luaref(arg{idx});")) {
                Some("api_free_luaref".to_owned())
            } else {
                None
            };
            arg_rust_types.insert(idx, rust_ty.clone());
            pops.push(PopKind::Scalar {
                idx,
                rust_ty,
                pop_fn,
                extra_bool,
                err_param,
                free_fn,
            });
        }
    }

    // Parse the API call between ENTER_LUA_ACTIVE_STATE and LEAVE_LUA_ACTIVE_STATE
    let enter_pos = body
        .find("ENTER_LUA_ACTIVE_STATE(lstate);")
        .expect("ENTER_LUA");
    let leave_pos = body.find("LEAVE_LUA_ACTIVE_STATE();").expect("LEAVE_LUA");
    let active_block = &body[enter_pos + "ENTER_LUA_ACTIVE_STATE(lstate);".len()..leave_pos];

    let call_needle = format!("{api_name}(");
    let call_line = active_block
        .lines()
        .map(str::trim)
        .find(|l| l.contains(&call_needle) && l.ends_with(");"))
        .unwrap_or_else(|| panic!("lua call line for {fn_name}"));
    let (ret_c_ty, call_args_str) = if let Some(eq_pos) = call_line.find(" ret = ") {
        let rty = call_line[..eq_pos].trim();
        let after = &call_line[eq_pos + " ret = ".len()..];
        let args = after
            .strip_prefix(&call_needle)
            .and_then(|s| s.strip_suffix(");"))
            .unwrap();
        (rty.to_owned(), args)
    } else {
        let args = call_line
            .strip_prefix(&call_needle)
            .and_then(|s| s.strip_suffix(");"))
            .unwrap();
        ("void".to_owned(), args)
    };

    let call_args: Vec<&str> = if call_args_str.trim().is_empty() {
        Vec::new()
    } else {
        call_args_str.split(',').map(str::trim).collect()
    };

    let mut extern_params = Vec::new();
    let mut rust_call_args = Vec::new();
    for ca in &call_args {
        if *ca == "LUA_INTERNAL_CALL" {
            extern_params.push("u64".to_owned());
            rust_call_args.push("LUA_INTERNAL_CALL".to_owned());
        } else if *ca == "&arena" {
            extern_params.push("*mut Arena".to_owned());
            rust_call_args.push("&mut arena".to_owned());
        } else if *ca == "lstate" {
            extern_params.push("*mut State".to_owned());
            rust_call_args.push("lstate".to_owned());
        } else if *ca == "&err" {
            extern_params.push("*mut ApiError".to_owned());
            rust_call_args.push("&mut err".to_owned());
        } else if let Some(stripped) = ca.strip_prefix("&arg") {
            let idx: usize = stripped.parse().unwrap();
            let kty = &arg_rust_types[&idx];
            extern_params.push(format!("*mut {kty}"));
            rust_call_args.push(format!("&mut arg{idx}"));
        } else if let Some(stripped) = ca.strip_prefix("arg") {
            let idx: usize = stripped.parse().unwrap();
            let rty = &arg_rust_types[&idx];
            extern_params.push(rty.clone());
            rust_call_args.push(format!("arg{idx}"));
        } else {
            panic!("unexpected lua call arg {ca:?} in {fn_name}");
        }
    }
    let ret_rust_ty = c_api_type_to_rust(&ret_c_ty);
    extern_fns
        .entry(api_name.to_owned())
        .or_insert((extern_params, ret_rust_ty.clone()));

    let has_lua_imp = active_block.contains("if (lua_gettop(lstate) == 0)");
    let push_line = active_block
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("nlua_push_"));
    let ret_free_line = body[leave_pos..]
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("api_free_") && l.ends_with("(ret);"));

    writeln!(
        code,
        "#[allow(unused_variables, unused_mut, unused_assignments, unused_labels)]\n\
         unsafe extern \"C-unwind\" fn {fn_name}(lstate: *mut State) -> i32 {{\n\
         \x20   unsafe {{\n\
         \x20       let mut err = ApiError {{ kind: -1, message: core::ptr::null_mut() }};\n\
         \x20       let mut arena = Arena {{ block: core::ptr::null_mut(), position: 0, size: 0 }};\n\
         \x20       let mut err_param: *const u8 = core::ptr::null();\n\
         \x20       'exit_0: {{\n\
         \x20           if lua_gettop(lstate) != {expected_args} {{\n\
         \x20               api_set_error(&mut err, 1, c\"{expected_msg}\".as_ptr().cast());\n\
         \x20               break 'exit_0;\n\
         \x20           }}"
    )
    .unwrap();

    if check_deferred {
        writeln!(
            code,
            "            if !nlua_is_deferred_safe() {{\n\
             \x20               return luaL_error(lstate, (&raw const e_fast_api_disabled).cast::<u8>(), c\"{api_name}\".as_ptr());\n\
             \x20           }}"
        )
        .unwrap();
    }
    if has_text_locked {
        code.push_str(
            "            if text_locked() {\n\
             \x20               api_set_error(&mut err, 0, c\"%s\".as_ptr().cast(), get_text_locked_msg());\n\
             \x20               break 'exit_0;\n\
             \x20           }\n",
        );
    } else if has_textlock_cmdwin {
        code.push_str(
            "            if textlock != 0 || expr_map_locked() {\n\
             \x20               api_set_error(&mut err, 0, c\"%s\".as_ptr().cast(), (&raw const e_textlock).cast::<u8>());\n\
             \x20               break 'exit_0;\n\
             \x20           }\n",
        );
    }

    // Declare slots for cleanup-needing args before popping, then pop inside a `'call` block
    // so any error breaks to cleanup of only the popped args!
    let mut cleanups: Vec<(usize, String)> = Vec::new();
    for p in &pops {
        match p {
            PopKind::KeyDict { idx, kty, table } => {
                writeln!(
                    code,
                    "            let mut arg{idx}: {kty} = core::mem::zeroed();\n\
                     \x20           let mut popped_{idx} = false;"
                )
                .unwrap();
                cleanups.push((
                    *idx,
                    format!(
                        "if popped_{idx} {{ api_luarefs_free_keydict((&raw mut arg{idx}).cast(), (&raw const {table}.0).cast::<Key>().cast_mut()); }}"
                    ),
                ));
            }
            PopKind::Scalar {
                idx,
                rust_ty,
                free_fn: Some(ffn),
                ..
            } => {
                writeln!(
                    code,
                    "            let mut arg{idx}: {rust_ty} = core::mem::zeroed();\n\
                     \x20           let mut popped_{idx} = false;"
                )
                .unwrap();
                cleanups.push((*idx, format!("if popped_{idx} {{ {ffn}(arg{idx}); }}")));
            }
            PopKind::Scalar { idx, rust_ty, .. } => {
                writeln!(
                    code,
                    "            let mut arg{idx}: {rust_ty} = core::mem::zeroed();"
                )
                .unwrap();
            }
        }
    }

    code.push_str("            'call: {\n");
    for p in &pops {
        match p {
            PopKind::KeyDict { idx, kty, .. } => {
                writeln!(
                    code,
                    "                popped_{idx} = true;\n\
                     \x20               nlua_pop_keydict(lstate, (&raw mut arg{idx}).cast(), {kty}_get_field, (&raw mut err_param).cast(), &mut arena, &mut err);\n\
                     \x20               if err.kind != -1 {{ break 'call; }}"
                )
                .unwrap();
            }
            PopKind::Scalar {
                idx,
                pop_fn,
                extra_bool,
                err_param,
                free_fn,
                ..
            } => {
                let extra_s = match extra_bool {
                    Some(true) => "true, ",
                    Some(false) => "false, ",
                    None => "",
                };
                writeln!(
                    code,
                    "                arg{idx} = {pop_fn}(lstate, {extra_s}&mut arena, &mut err);\n\
                     \x20               if err.kind != -1 {{\n\
                     \x20                   err_param = c\"{}\".as_ptr().cast();\n\
                     \x20                   break 'call;\n\
                     \x20               }}",
                    escape_rust_cstr(err_param)
                )
                .unwrap();
                if free_fn.is_some() {
                    writeln!(code, "                popped_{idx} = true;").unwrap();
                }
            }
        }
    }

    // Active Lua state + call + push
    code.push_str("                let save_active_lstate = active_lstate;\n");
    code.push_str("                active_lstate = lstate;\n");
    let call_expr = format!("{api_name}({})", rust_call_args.join(", "));
    if ret_rust_ty == "()" {
        writeln!(code, "                {call_expr};").unwrap();
        code.push_str("                active_lstate = save_active_lstate;\n");
    } else {
        writeln!(code, "                let mut ret = {call_expr};").unwrap();
        if let Some(pl) = push_line {
            let push_stmt = translate_nlua_push(pl);
            if has_lua_imp {
                writeln!(
                    code,
                    "                if lua_gettop(lstate) == 0 {{ {push_stmt} }}"
                )
                .unwrap();
            } else {
                writeln!(code, "                {push_stmt}").unwrap();
            }
        }
        code.push_str("                active_lstate = save_active_lstate;\n");
        if let Some(rfl) = ret_free_line {
            let ffn = rfl.strip_suffix("(ret);").unwrap();
            writeln!(code, "                {ffn}(ret);").unwrap();
        }
    }
    code.push_str("            }\n");

    // Free popped args in reverse pop order (i.e. ascending arg index, matching C goto fallthrough)
    for (_, stmt) in cleanups.iter().rev() {
        writeln!(code, "            {stmt}").unwrap();
    }

    let ret_count = if ret_rust_ty == "()" { 0 } else { 1 };
    writeln!(
        code,
        "        }}\n\
         \x20       arena_mem_free(arena_finish(&mut arena));\n\
         \x20       if err.kind != -1 {{\n\
         \x20           luaL_where(lstate, 1);\n\
         \x20           if !err_param.is_null() {{\n\
         \x20               lua_pushstring(lstate, c\"Invalid '\".as_ptr().cast());\n\
         \x20               lua_pushstring(lstate, err_param);\n\
         \x20               lua_pushstring(lstate, c\"': \".as_ptr().cast());\n\
         \x20           }}\n\
         \x20           lua_pushstring(lstate, err.message);\n\
         \x20           api_clear_error(&mut err);\n\
         \x20           lua_concat(lstate, if !err_param.is_null() {{ 5 }} else {{ 2 }});\n\
         \x20           return lua_error(lstate);\n\
         \x20       }}\n\
         \x20       {ret_count}\n\
         \x20   }}\n\
         }}\n"
    )
    .unwrap();
}

fn translate_nlua_push(line: &str) -> String {
    if let Some(rest) = line.strip_prefix("nlua_push_keydict(lstate, &ret, ") {
        let table = rest.strip_suffix(");").unwrap().trim();
        return format!(
            "nlua_push_keydict(lstate, (&raw mut ret).cast(), (&raw const {table}.0).cast::<Key>().cast_mut());"
        );
    }
    let paren = line.find('(').unwrap();
    let raw_fn = &line[..paren];
    let push_fn = match raw_fn {
        "nlua_push_Buffer" | "nlua_push_Window" | "nlua_push_Tabpage" => "nlua_push_handle",
        other => other,
    };
    let inner = &line[paren + 1..line.rfind(')').unwrap()];
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    let val_expr = if parts[1] == "&ret" {
        "&mut ret"
    } else {
        "ret"
    };
    let flags_expr = parts[2]
        .replace("kNluaPushSpecial", "1")
        .replace("kNluaPushFreeRefs", "2");
    format!("{push_fn}(lstate, {val_expr}, {flags_expr});")
}

fn split_top_level_commas(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut in_str = false;
    let bytes = s.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'"' if i == 0 || bytes[i - 1] != b'\\' => in_str = !in_str,
            b'(' if !in_str => depth += 1,
            b')' if !in_str => depth -= 1,
            b',' if !in_str && depth == 0 => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}

fn extract_between<'a>(s: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let i = s.find(start)? + start.len();
    let j = i + s[i..].find(end)?;
    Some(&s[i..j])
}

/// `#if` state: `Some(active)` for conditions the target decides, `None` when the condition
/// is not one of the platform macros below (definitions under it must not be used).
type Cond = Option<bool>;

fn cond_and(a: Cond, b: Cond) -> Cond {
    match (a, b) {
        (Some(false), _) | (_, Some(false)) => Some(false),
        (Some(true), Some(true)) => Some(true),
        _ => None,
    }
}

/// The platform macros the option headers test, as the C build defines them.
fn platform(name: &str) -> Cond {
    let os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let unix = env::var("CARGO_CFG_TARGET_FAMILY").is_ok_and(|f| f.split(',').any(|f| f == "unix"));
    let windows = os == "windows";
    Some(match name {
        "MSWIN" | "BACKSLASH_IN_FILENAME" | "USE_CRNL" => windows,
        "UNIX" => unix,
        "__APPLE__" => os == "macos",
        "__linux__" => os == "linux",
        "CASE_INSENSITIVE_FILENAME" => windows || os == "macos",
        _ => return None,
    })
}

/// Preprocessor conditional stack: `(parent, taken, current)` per open `#if`.
#[derive(Default)]
struct Conditionals(Vec<(Cond, Cond, Cond)>);

impl Conditionals {
    fn active(&self) -> Cond {
        self.0.last().map_or(Some(true), |frame| frame.2)
    }

    /// Applies a directive line; returns false for lines that are not conditionals.
    fn directive(&mut self, line: &str, defined: impl Fn(&str) -> Cond) -> bool {
        let line = line.trim_start_matches('#').trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        let test = |rest: &str| -> Cond {
            if let Some(name) = rest
                .strip_prefix("defined(")
                .and_then(|r| r.strip_suffix(')'))
            {
                defined(name)
            } else if let Some(name) = rest
                .strip_prefix("!defined(")
                .and_then(|r| r.strip_suffix(')'))
            {
                defined(name).map(|d| !d)
            } else {
                None
            }
        };
        match word {
            "if" | "ifdef" | "ifndef" => {
                let value = match word {
                    "ifdef" => defined(rest),
                    "ifndef" => defined(rest).map(|d| !d),
                    _ => test(rest),
                };
                let parent = self.active();
                self.0.push((parent, value, cond_and(parent, value)));
            }
            "elif" => {
                let (parent, taken, _) = self.0.pop().expect("#elif without #if");
                let value = test(rest);
                let current = cond_and(parent, cond_and(taken.map(|t| !t), value));
                let taken = match (taken, value) {
                    (Some(true), _) | (_, Some(true)) => Some(true),
                    (Some(false), Some(false)) => Some(false),
                    _ => None,
                };
                self.0.push((parent, taken, current));
            }
            "else" => {
                let (parent, taken, _) = self.0.pop().expect("#else without #if");
                self.0
                    .push((parent, Some(true), cond_and(parent, taken.map(|t| !t))));
            }
            "endif" => {
                self.0.pop().expect("#endif without #if");
            }
            _ => return false,
        }
        true
    }
}

/// Object-like `#define`s of the Native headers (continuations joined); `None` marks a
/// definition under a condition the target does not decide.
fn native_macros(headers: &[PathBuf]) -> std::collections::HashMap<String, Option<String>> {
    let mut macros = std::collections::HashMap::new();
    for path in headers {
        println!("cargo:rerun-if-changed={}", path.display());
        let text = fs::read_to_string(path)
            .expect("read Native header")
            .replace("\\\n", " ");
        let mut conditionals = Conditionals::default();
        for line in text.lines().map(str::trim) {
            if !line.starts_with('#') {
                continue;
            }
            let known = |name: &str| platform(name).or(Some(macros.contains_key(name)));
            if conditionals.directive(line, known) {
                continue;
            }
            let Some(rest) = line.trim_start_matches('#').trim().strip_prefix("define ") else {
                continue;
            };
            let rest = rest.trim_start();
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            let (name, value) = rest.split_at(end);
            if value.starts_with('(') || conditionals.active() == Some(false) {
                continue;
            }
            let value = (conditionals.active() == Some(true))
                .then(|| strip_comment(value).trim().to_owned());
            macros.entry(name.to_owned()).or_insert(value);
        }
    }
    macros
}

/// Drops a trailing `//` comment outside string and character literals.
fn strip_comment(text: &str) -> &str {
    let bytes = text.as_bytes();
    let (mut i, mut quote) = (0, None);
    while i < bytes.len() {
        match (quote, bytes[i]) {
            (Some(_), b'\\') => i += 1,
            (Some(q), c) if c == q => quote = None,
            (None, c @ (b'"' | b'\'')) => quote = Some(c),
            (None, b'/') if bytes.get(i + 1) == Some(&b'/') => return &text[..i],
            _ => {}
        }
        i += 1;
    }
    text
}

/// Decodes the C string literal at the start of `text`; returns its bytes and the rest.
fn c_literal(text: &str) -> (Vec<u8>, &str) {
    let (quote, body) = text.split_at(1);
    let quote = quote.as_bytes()[0];
    assert!(quote == b'"' || quote == b'\'', "C literal: {text}");
    let bytes = body.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while bytes[i] != quote {
        if bytes[i] != b'\\' {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        i += 1;
        let c = bytes[i];
        i += 1;
        out.push(match c {
            b'n' => b'\n',
            b't' => b'\t',
            b'r' => b'\r',
            b'\\' | b'"' | b'\'' | b'?' => c,
            b'0'..=b'7' => {
                let mut value = u32::from(c - b'0');
                for _ in 0..2 {
                    match bytes.get(i) {
                        Some(d @ b'0'..=b'7') => {
                            value = value * 8 + u32::from(d - b'0');
                            i += 1;
                        }
                        _ => break,
                    }
                }
                u8::try_from(value).expect("octal escape")
            }
            b'x' => {
                let end = i + body[i..]
                    .find(|c: char| !c.is_ascii_hexdigit())
                    .expect("hex escape");
                let value = u8::from_str_radix(&body[i..end], 16).expect("hex escape");
                i = end;
                value
            }
            _ => panic!("unsupported C escape \\{}", c as char),
        });
    }
    (out, &body[i + 1..])
}

/// Option-table evaluation context: enum constants and the Native object-like macros.
struct OptionNames {
    constants: std::collections::HashMap<String, i64>,
    macros: std::collections::HashMap<String, Option<String>>,
}

impl OptionNames {
    fn macro_text(&self, name: &str) -> &str {
        match self.macros.get(name) {
            Some(Some(value)) => value,
            Some(None) => panic!("macro {name} is defined under an undecided condition"),
            None => panic!("unknown macro {name}"),
        }
    }

    /// A string expression: adjacent literals and macros naming string literals.
    fn string(&self, text: &str) -> (Vec<u8>, String) {
        let mut out = Vec::new();
        let mut rest = text.trim_start();
        loop {
            if rest.starts_with('"') {
                let (bytes, tail) = c_literal(rest);
                out.extend(bytes);
                rest = tail.trim_start();
            } else if rest.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
                let end = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .unwrap_or(rest.len());
                let (bytes, tail) = self.string(self.macro_text(&rest[..end]));
                assert!(tail.is_empty(), "string macro {}", &rest[..end]);
                out.extend(bytes);
                rest = rest[end..].trim_start();
            } else {
                return (out, rest.to_owned());
            }
        }
    }

    /// An integer expression: literals, character literals, constants, macros, `-`, `|`, `<<`.
    fn number(&self, text: &str) -> i64 {
        let text = text.trim();
        let mut depth = 0;
        for (i, c) in text.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                '|' if depth == 0 => return self.number(&text[..i]) | self.number(&text[i + 1..]),
                _ => {}
            }
        }
        if let Some(inner) = text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
            return self.number(inner);
        }
        if let Some((a, b)) = text.split_once("<<") {
            return self.number(a) << self.number(b);
        }
        if let Some(rest) = text.strip_prefix('-') {
            return -self.number(rest);
        }
        if text.starts_with('\'') {
            let (bytes, tail) = c_literal(text);
            assert!(
                bytes.len() == 1 && tail.is_empty(),
                "character literal {text}"
            );
            return i64::from(bytes[0]);
        }
        if let Ok(value) = text.trim_end_matches('L').parse() {
            return value;
        }
        if let Some(value) = self.constants.get(text) {
            return *value;
        }
        self.number(self.macro_text(text))
    }

    /// Adds the members of `typedef enum { ... } Name;` in `text`.
    fn enumeration(&mut self, text: &str, name: &str) {
        let end = text.find(&format!("}} {name};")).expect("enum");
        let start =
            text[..end].rfind("typedef enum {").expect("enum start") + "typedef enum {".len();
        let mut next = 0;
        for item in text[start..end]
            .lines()
            .map(|l| strip_comment(l).trim())
            .filter(|l| !l.is_empty())
        {
            let item = item.trim_end_matches(',');
            let (member, value) = match item.split_once('=') {
                Some((member, value)) => (member.trim(), self.number(value)),
                None => (item, next),
            };
            self.constants.insert(member.to_owned(), value);
            next = value + 1;
        }
    }
}

/// Rust bytes literal expression for a NUL-terminated C string.
fn rust_cstr(bytes: &[u8]) -> String {
    let mut out = String::from("b\"");
    for &b in bytes {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            0x20..=0x7e => out.push(b as char),
            _ => write!(out, "\\x{b:02x}").unwrap(),
        }
    }
    out.push_str("\\0\".as_ptr().cast_mut()");
    out
}

/// Writes `options_table.rs`: extern declarations of the C symbols `options[]` names and
/// `OPTIONS`, the table, with the generated `#if defined(...)` branches resolved for the target
/// and macro-valued defaults resolved from the Native headers that define them.
fn options_table(out_dir: &Path) {
    let target = out_dir.join("options_table.rs");
    let Some(path) = env::var_os("REOVIM_OPTIONS") else {
        fs::write(
            target,
            "pub(super) static mut OPTIONS: [VimOption; 0] = [];\n",
        )
        .expect("write options_table.rs");
        return;
    };
    let path = PathBuf::from(path);
    let enum_path = path.with_file_name("options_enum.generated.h");
    for file in [&path, &enum_path] {
        println!("cargo:rerun-if-changed={}", file.display());
    }
    let native = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream/neovim/src/nvim");
    let headers: Vec<PathBuf> = [
        "option_vars.h",
        "globals.h",
        "ascii_defs.h",
        "buffer_defs.h",
    ]
    .iter()
    .map(|name| native.join(name))
    .collect();
    let mut names = OptionNames {
        constants: Default::default(),
        macros: native_macros(&headers),
    };
    for line in fs::read_to_string(&enum_path)
        .expect("read options_enum.generated.h")
        .lines()
    {
        if let Some((member, value)) = line.trim().trim_end_matches(',').split_once(" = ")
            && let Ok(value) = value.parse()
        {
            names.constants.insert(member.to_owned(), value);
        }
    }
    let defs_path = native.join("option_defs.h");
    println!("cargo:rerun-if-changed={}", defs_path.display());
    let defs = fs::read_to_string(&defs_path).expect("read option_defs.h");
    for name in ["OptFlags", "OptValType", "OptScope"] {
        names.enumeration(&defs, name);
    }
    let text = fs::read_to_string(&path).expect("read REOVIM_OPTIONS");
    let start = text
        .find("static vimoption_T options[] = {")
        .expect("options[]");
    let mut conditionals = Conditionals::default();
    let mut entries: Vec<std::collections::BTreeMap<String, String>> = Vec::new();
    let (mut variables, mut functions) = (
        std::collections::BTreeSet::new(),
        std::collections::BTreeMap::new(),
    );
    let mut scope = None;
    for line in text[start..].lines().skip(1).map(str::trim) {
        if line.starts_with('#') {
            assert!(
                conditionals.directive(line, platform),
                "options[] directive {line}"
            );
            continue;
        }
        assert!(
            conditionals.active().is_some(),
            "undecided condition in options[]"
        );
        if conditionals.active() == Some(false) || line.is_empty() {
            continue;
        }
        if line == "};" {
            break;
        }
        if let Some(index) = line.strip_prefix('[').and_then(|l| l.strip_suffix("]={")) {
            assert_eq!(index.parse::<usize>().expect("option index"), entries.len());
            entries.push(Default::default());
            continue;
        }
        let entry = entries.last_mut().expect("option entry");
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
            let (slot, value) = line
                .trim_end_matches(',')
                .split_once(" = ")
                .expect("scope_idx slot");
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
            .unwrap_or_else(|| panic!("options[] line {line}"));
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
                let place = value.strip_prefix('&').expect("variable address");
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
                let (kind, data) = value.split_once(',').expect("def_val");
                let kind =
                    names.number(kind.trim().strip_prefix(".type = ").expect("def_val type"));
                let data = data.trim();
                if let Some(text) = data.strip_prefix(".data.string = { .data = ") {
                    let (bytes, rest) = names.string(text);
                    assert!(rest.starts_with(", .size = sizeof("), "def_val size {rest}");
                    format!(
                        "OptionValue {{ kind: {kind}, data: OptionData {{ string: OptionString {{ data: {}, size: {} }} }} }}",
                        rust_cstr(&bytes),
                        bytes.len()
                    )
                } else {
                    let (member, number) = data.split_once(" = ").expect("def_val data");
                    let number = match number.trim() {
                        "true" => 1,
                        "false" => 0,
                        number => names.number(number),
                    };
                    let member = member.strip_prefix(".data.").expect("def_val member");
                    format!(
                        "OptionValue {{ kind: {kind}, data: OptionData {{ {member}: {number} }} }}"
                    )
                }
            }
            _ => panic!("options[] field {field}"),
        };
        assert!(
            entry.insert(field.to_owned(), rust).is_none(),
            "duplicate options[] field {field}"
        );
    }
    let mut code = String::from("#[allow(clashing_extern_declarations)]\nunsafe extern \"C\" {\n");
    for name in &variables {
        writeln!(code, "    static mut {name}: u8;").unwrap();
    }
    for (name, did_set) in &functions {
        if *did_set {
            writeln!(code, "    fn {name}(args: *mut OptionSet) -> *const u8;").unwrap();
        } else {
            writeln!(code, "    fn {name}(args: *mut c_void, count: *mut i32, matches: *mut *mut *mut u8) -> i32;").unwrap();
        }
    }
    code.push_str("}\n");
    writeln!(
        code,
        "pub(super) static mut OPTIONS: [VimOption; {}] = [",
        entries.len()
    )
    .unwrap();
    let defaults = [
        ("fullname", "ptr::null_mut()"),
        ("shortname", "ptr::null_mut()"),
        ("flags", "0"),
        ("type", "0"),
        ("scope_flags", "0"),
        ("var", "ptr::null_mut()"),
        ("flags_var", "ptr::null_mut()"),
        ("scope_idx", "[0, 0, 0]"),
        ("immutable", "false"),
        ("values", "ptr::null_mut()"),
        ("values_len", "0"),
        ("opt_did_set_cb", "None"),
        ("opt_expand_cb", "None"),
        (
            "def_val",
            "OptionValue { kind: 0, data: OptionData { number: 0 } }",
        ),
    ];
    for mut entry in entries {
        code.push_str("    VimOption {\n");
        for (field, default) in defaults {
            let value = entry.remove(field).unwrap_or_else(|| default.to_owned());
            let field = if field == "type" { "kind" } else { field };
            writeln!(code, "        {field}: {value},").unwrap();
        }
        assert!(entry.is_empty(), "unhandled options[] fields {entry:?}");
        code.push_str("        script_ctx: OptionContext { id: 0, sequence: 0, line: 0, channel: 0 },\n    },\n");
    }
    code.push_str("];\n");
    fs::write(target, code).expect("write options_table.rs");
}

/// Writes `eval_funcs.rs` from `funcs.generated.h`: `FUNCTIONS`, the `functions[]` table in
/// generated (hash) order ending with the NULL sentinel, the extern declarations of every
/// function and `float_func` it names, and the `REOVIM_RUST_CORE` lookup data
/// `POSITIONS` (`reovim_builtin_positions[]`) and `RANGES` (`reovim_builtin_ranges[][256][2]`).
fn eval_funcs(out_dir: &Path) {
    let mut entries = Vec::new();
    let mut positions = vec![255u8];
    let mut ranges = Vec::new();
    if let Some(text) = read_env_file("REOVIM_EVAL_FUNCS") {
        let table = section(&text, "static const EvalFuncDef functions[] = {", "};");
        // `  { "abs", 1, 1, 1, false, &f_abs, { .null = NULL } },`
        for line in table.lines().map(str::trim).filter(|line| !line.is_empty()) {
            let inner = line
                .strip_prefix("{ ")
                .and_then(|l| l.strip_suffix(" },"))
                .expect("function entry");
            if inner.starts_with("NULL, ") {
                assert_eq!(
                    inner,
                    "NULL, 0, 0, BASE_NONE, false, NULL, { .null = NULL }"
                );
                continue;
            }
            let (head, data) = inner.split_once(", { ").expect("function data");
            let fields: Vec<&str> = head.split(", ").collect();
            assert_eq!(fields.len(), 6, "function fields: {line}");
            let name = fields[0]
                .strip_prefix('"')
                .and_then(|n| n.strip_suffix('"'));
            let name = name.expect("function name").to_owned();
            assert!(name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
            let count = |v: &str| match v {
                "MAX_FUNC_ARGS" => "MAX_FUNC_ARGS".to_owned(),
                v => v.parse::<u8>().expect("argument count").to_string(),
            };
            let base = match fields[3] {
                "BASE_NONE" => "0".to_owned(),
                "BASE_LAST" => "u8::MAX".to_owned(),
                v => v.parse::<u8>().expect("method base").to_string(),
            };
            let fast = match fields[4] {
                "true" | "false" => fields[4].to_owned(),
                v => panic!("fast flag {v}"),
            };
            let function = fields[5]
                .strip_prefix('&')
                .expect("function address")
                .to_owned();
            assert!(
                function
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            );
            let data = data.strip_suffix(" }").expect("data end");
            let data = if data == ".null = NULL" {
                Data::Null
            } else if let Some(f) = data.strip_prefix(".float_func = &") {
                assert!(f.bytes().all(|b| b.is_ascii_alphanumeric()));
                Data::Float(f.to_owned())
            } else if let Some(i) = data
                .strip_prefix(".api_handler = &method_handlers[")
                .and_then(|i| i.strip_suffix(']'))
            {
                Data::Api(i.parse().expect("handler index"))
            } else {
                panic!("function data {data}")
            };
            let (min, max) = (count(fields[1]), count(fields[2]));
            entries.push((name, min, max, base, fast, function, data));
        }
        let rust = section(&text, "#else\n", "#endif");
        let list = section(
            rust,
            "static const uint8_t reovim_builtin_positions[] = {",
            "};",
        );
        positions = list
            .split(',')
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(|v| v.parse().expect("bucket position"))
            .collect();
        let head = "static const uint16_t reovim_builtin_ranges[";
        let width = section(rust, head, "]")
            .parse::<usize>()
            .expect("range rows");
        assert_eq!(width, positions.len(), "range rows");
        let body = &rust[rust.find(head).unwrap()..];
        let body = &body[body.find("= {").unwrap() + 3..body.rfind("};").expect("ranges end")];
        // `  [2] = {` opens a length, `    [105] = {0, 1},` is a bucket, `  },` closes it.
        let mut length = None;
        for line in body.lines().map(str::trim).filter(|line| !line.is_empty()) {
            if line == "}," {
                length = None;
            } else if let Some(row) = line.strip_suffix(" = {") {
                length = Some(index(row));
            } else {
                let (key, range) = line.split_once(" = {").expect("bucket");
                let range = range.strip_suffix("},").expect("bucket end");
                let (low, high) = range.split_once(", ").expect("bucket range");
                let low: u16 = low.parse().expect("bucket low");
                let high: u16 = high.parse().expect("bucket high");
                ranges.push((length.expect("bucket length"), index(key), low, high));
            }
        }
    }
    let mut code = String::new();
    code.push_str("#[allow(clashing_extern_declarations)]\nunsafe extern \"C\" {\n");
    let mut declared = BTreeSet::new();
    for (_, _, _, _, _, function, data) in &entries {
        if declared.insert(function.clone()) {
            writeln!(
                code,
                "    fn {function}(args: *mut Value, ret: *mut Value, data: Data);"
            )
            .unwrap();
        }
        if let Data::Float(f) = data
            && declared.insert(f.clone())
        {
            writeln!(code, "    fn {f}(x: f64) -> f64;").unwrap();
        }
    }
    code.push_str("    static method_handlers: [RequestHandler; 0];\n}\n");
    writeln!(
        code,
        "pub(super) static FUNCTIONS: Functions<{}> = Functions([",
        entries.len() + 1
    )
    .unwrap();
    for (name, min, max, base, fast, function, data) in &entries {
        let data = match data {
            Data::Null => "NULL_DATA".to_owned(),
            Data::Float(f) => format!("Data {{ float_func: {f} }}"),
            Data::Api(i) => format!("api({i})"),
        };
        writeln!(
            code,
            "    def(c\"{name}\", {min}, {max}, {base}, {fast}, {function}, {data}),"
        )
        .unwrap();
    }
    code.push_str("    SENTINEL,\n]);\n");
    let rows = positions.len();
    writeln!(code, "static POSITIONS: [u8; {rows}] = {positions:?};").unwrap();
    writeln!(code, "static RANGES: [[[u16; 2]; 256]; {rows}] = {{").unwrap();
    writeln!(code, "    let mut r = [[[0; 2]; 256]; {rows}];").unwrap();
    for (length, key, low, high) in &ranges {
        writeln!(code, "    r[{length}][{key}] = [{low}, {high}];").unwrap();
    }
    code.push_str("    r\n};\n");
    fs::write(out_dir.join("eval_funcs.rs"), code).expect("write eval_funcs.rs");
}

enum Data {
    Null,
    Float(String),
    Api(usize),
}

/// The text between the first `start` and the next `end` after it.
fn section<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let from = text.find(start).unwrap_or_else(|| panic!("{start}")) + start.len();
    &text[from..from + text[from..].find(end).unwrap_or_else(|| panic!("{end}"))]
}

/// `[105]` -> 105.
fn index(text: &str) -> usize {
    let inner = text.strip_prefix('[').and_then(|t| t.strip_suffix(']'));
    inner
        .expect("designator")
        .parse()
        .expect("designator index")
}
