//! Pure-Rust replacement for Neovim's `src/gen/gen_api_dispatch.lua`.
//!
//! Parses `upstream/neovim/src/nvim/api/*.h`, `upstream/neovim/src/nvim/api/*.c`,
//! and `upstream/neovim/src/nvim/api/dispatch_deprecated.lua` directly to produce:
//! - `api_keysets.rs` (`KeyDict_*` structs)
//! - `api_dispatch_wrappers.rs` (`*_table`, `*_hash`, `KeyDict_*_get_field`, `handle_*`,
//!   `method_handlers`, `reovim_api_dispatch_host`)
//! - `lua_api_bindings.rs` (`nlua_api_*`, `nlua_add_api_functions`)
//! - Exported function metadata (consumed by `api_metadata.rs`)
//! - Eval function metadata (consumed by `eval_funcs.rs`)

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use super::c_grammar::{CItem, Keyset, Proto, parse_c_file, real_type};
use super::hashy::hashy_order;
use super::lua_value::{LuaParser, LuaValue};
use super::symbol_resolver::DirectSymbolIndex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeysetDef {
    pub name: String,
    pub fields: Vec<(String, String)>, // (c_ty, c_field_name) in struct declaration order
    pub keys: Vec<String>,             // dict keys in declaration order (excluding is_set__)
    pub c_names: BTreeMap<String, String>,
    pub types: BTreeMap<String, String>,
    pub has_optional: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiFunction {
    pub name: String,
    pub return_type: String,
    pub parameters: Vec<(String, String)>,
    pub method: bool,
    pub since: Option<i64>,
    pub deprecated_since: Option<i64>,
    pub fast: bool,
    pub ret_alloc: bool,
    pub textlock: bool,
    pub textlock_allow_cmdwin: bool,
    pub receives_array_args: bool,
    pub receives_channel_id: bool,
    pub can_fail: bool,
    pub has_lua_imp: bool,
    pub receives_arena: bool,
    pub impl_name: Option<String>,
    pub remote: bool,
    pub lua: bool,
    pub eval: bool,
    pub handler_id: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MethodHandler {
    pub name: String,
    pub impl_name: String,
    pub fast: bool,
    pub ret_alloc: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportedFunction {
    pub name: String,
    pub method: bool,
    pub since: i64,
    pub deprecated_since: Option<i64>,
    pub parameters: Vec<(String, String)>,
    pub return_type: String,
}

#[derive(Debug, Clone)]
pub struct ApiDispatchModel {
    pub keysets: Vec<KeysetDef>,
    pub functions: Vec<ApiFunction>,
    pub method_handlers: Vec<MethodHandler>,
    pub method_positions: Vec<u8>,
    pub method_ranges: Vec<[[u16; 2]; 128]>,
    pub exported_functions: Vec<ExportedFunction>,
    pub watched_files: Vec<PathBuf>,
}

pub fn parse_deprecated_aliases(src: &str) -> BTreeMap<String, String> {
    let start = src
        .find("local deprecated_aliases = {")
        .map(|i| i + "local deprecated_aliases = ".len())
        .or_else(|| src.find('{'))
        .expect("deprecated_aliases table");
    let mut parser = LuaParser::new_at(src, start);
    let table = parser.parse_table();
    let mut out = BTreeMap::new();
    for (k, v) in table.map {
        match v {
            LuaValue::Str(bytes) => {
                out.insert(k, String::from_utf8(bytes).expect("utf8 alias"));
            }
            other => panic!("unexpected deprecated alias value for {k}: {other:?}"),
        }
    }
    out
}

fn add_keyset(ks: Keyset) -> KeysetDef {
    let mut fields = Vec::with_capacity(ks.fields.len());
    let mut keys = Vec::new();
    let mut types = BTreeMap::new();
    let mut c_names = BTreeMap::new();
    let is_set_name = format!("is_set__{}_", ks.keyset_name);
    let mut has_optional = false;

    for (i, field) in ks.fields.into_iter().enumerate() {
        fields.push((field.ty.clone(), field.name.clone()));
        let dict_key = field.dict_key.unwrap_or_else(|| field.name.clone());
        if field.ty != "Object" {
            types.insert(dict_key.clone(), field.ty.clone());
        }
        if field.name != is_set_name && field.ty != "OptionalKeys" {
            if dict_key != field.name {
                c_names.insert(dict_key.clone(), field.name);
            }
            keys.push(dict_key);
        } else {
            assert_eq!(i, 0, "'is_set__{{type}}_' must be first if present");
            assert_eq!(
                field.name, is_set_name,
                "{}: name of first key should be {is_set_name}",
                ks.keyset_name
            );
            assert_eq!(
                field.ty, "OptionalKeys",
                "'{is_set_name}' must have type 'OptionalKeys'"
            );
            has_optional = true;
        }
    }

    KeysetDef {
        name: ks.keyset_name,
        fields,
        keys,
        c_names,
        types,
        has_optional,
    }
}

fn proto_to_api_function(proto: Proto) -> Option<ApiFunction> {
    let public = proto.name.starts_with("nvim_") || proto.deprecated_since.is_some();
    if !public || proto.noexport {
        return None;
    }
    let mut params = proto.parameters;
    let mut receives_array_args = false;
    let mut receives_channel_id = false;
    let mut can_fail = false;
    let mut has_lua_imp = false;
    let mut receives_arena = false;

    if params.len() >= 2 && params[1].0 == "Array" && params[1].1 == "uidata" {
        receives_array_args = true;
        params.remove(1);
    }
    if !params.is_empty() && params[0].1 == "channel_id" {
        receives_channel_id = true;
        params.remove(0);
    }
    if params.last().is_some_and(|p| p.0 == "error") {
        can_fail = true;
        params.pop();
    }
    if params.last().is_some_and(|p| p.0 == "lstate") {
        has_lua_imp = true;
        params.pop();
    }
    if params.last().is_some_and(|p| p.0 == "arena") {
        receives_arena = true;
        params.pop();
    }

    let (remote, lua, eval) = if proto.name.starts_with("nvim_") {
        (
            proto.remote_only || !proto.lua_only,
            proto.lua_only || !proto.remote_only,
            !proto.lua_only && !proto.remote_only,
        )
    } else {
        (true, false, false)
    };

    Some(ApiFunction {
        name: proto.name,
        return_type: proto.return_type,
        parameters: params,
        method: false,
        since: proto.since,
        deprecated_since: proto.deprecated_since,
        fast: proto.fast,
        ret_alloc: proto.ret_alloc,
        textlock: proto.textlock,
        textlock_allow_cmdwin: proto.textlock_allow_cmdwin,
        receives_array_args,
        receives_channel_id,
        can_fail,
        has_lua_imp,
        receives_arena,
        impl_name: None,
        remote,
        lua,
        eval,
        handler_id: None,
    })
}

/// Synthetic API metadata overlay for rvi's `nvim_exec_steel` extension.
/// Injected only when the `steel` feature is enabled so default builds keep
/// byte-identical upstream RPC/Lua/metadata output.
pub fn nvim_exec_steel_overlay() -> ApiFunction {
    ApiFunction {
        name: "nvim_exec_steel".to_owned(),
        return_type: "Object".to_owned(),
        parameters: vec![
            ("String".to_owned(), "code".to_owned()),
            ("Array".to_owned(), "args".to_owned()),
        ],
        method: false,
        since: Some(12),
        deprecated_since: None,
        fast: false,
        ret_alloc: false,
        textlock: false,
        textlock_allow_cmdwin: false,
        receives_array_args: false,
        receives_channel_id: false,
        can_fail: true,
        has_lua_imp: false,
        receives_arena: true,
        impl_name: None,
        remote: true,
        lua: true,
        eval: false,
        handler_id: None,
    }
}

/// Loads all API definitions directly from `upstream/neovim/src/nvim/api`.
#[allow(dead_code)]
pub fn load_api_dispatch_from_upstream(api_dir: &Path) -> ApiDispatchModel {
    load_api_dispatch_from_upstream_with_steel(api_dir, false)
}

/// Loads all API definitions from `upstream/neovim/src/nvim/api`, optionally
/// appending the `nvim_exec_steel` overlay when the `steel` feature is enabled.
pub fn load_api_dispatch_from_upstream_with_steel(
    api_dir: &Path,
    include_steel_overlay: bool,
) -> ApiDispatchModel {
    let mut watched_files = Vec::new();
    let mut headers = Vec::new();
    let mut sources = Vec::new();

    for entry in fs::read_dir(api_dir)
        .unwrap_or_else(|e| panic!("read_dir {}: {e}", api_dir.display()))
        .filter_map(Result::ok)
    {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if fname.ends_with(".h") && fname != "ui_events.in.h" {
            headers.push(path);
        } else if fname.ends_with(".c") && fname != "helpers.c" {
            sources.push(path);
        }
    }
    headers.sort();
    sources.sort();

    let mut keysets = Vec::new();
    let mut functions = Vec::new();
    let mut function_names = BTreeSet::new();

    // Exact CMake order: first `api/*.h` (excluding `ui_events.in.h`), then `api/*.c` (non-static).
    for path in headers {
        watched_files.push(path.clone());
        let text =
            fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        for item in parse_c_file(&text) {
            match item {
                CItem::Keyset(ks) => keysets.push(add_keyset(ks)),
                CItem::Proto(p) => {
                    if let Some(af) = proto_to_api_function(p) {
                        function_names.insert(af.name.clone());
                        functions.push(af);
                    }
                }
            }
        }
    }
    for path in sources {
        watched_files.push(path.clone());
        let text =
            fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        for item in parse_c_file(&text) {
            if let CItem::Proto(p) = item
                && !p.is_static
                && let Some(af) = proto_to_api_function(p)
            {
                function_names.insert(af.name.clone());
                functions.push(af);
            }
        }
    }

    let deprecated_path = api_dir.join("dispatch_deprecated.lua");
    watched_files.push(deprecated_path.clone());
    let deprecated_src = fs::read_to_string(&deprecated_path)
        .unwrap_or_else(|e| panic!("read {}: {e}", deprecated_path.display()));
    let deprecated_aliases = parse_deprecated_aliases(&deprecated_src);

    let orig_len = functions.len();
    let mut aliases_to_add = Vec::new();
    for f in &mut functions[..orig_len] {
        let mut ismethod = false;
        if f.name.starts_with("nvim_") {
            if f.name.starts_with("nvim__") || f.name == "nvim_error_event" {
                f.since = Some(-1);
            } else {
                assert!(f.since.is_some(), "Function {} lacks since field", f.name);
            }
            if f.name.starts_with("nvim_buf_")
                || f.name.starts_with("nvim_win_")
                || f.name.starts_with("nvim_tabpage_")
            {
                ismethod = true;
            }
        } else {
            assert_eq!(f.deprecated_since, Some(1));
            f.remote = true;
            f.since = Some(0);
        }
        f.method = ismethod;
        if let Some(newname) = deprecated_aliases.get(&f.name) {
            assert!(
                !function_names.contains(newname),
                "Function {} has deprecated alias {newname} with separate implementation",
                f.name
            );
            let mut newf = f.clone();
            newf.name = newname.clone();
            if newname == "ui_try_resize" {
                newf.return_type = "Object".to_owned();
            }
            newf.impl_name = Some(f.name.clone());
            newf.lua = false;
            newf.eval = false;
            newf.since = Some(0);
            newf.deprecated_since = Some(1);
            aliases_to_add.push(newf);
        }
    }
    functions.extend(aliases_to_add);
    if include_steel_overlay {
        functions.push(nvim_exec_steel_overlay());
    }

    build_model_from_parts(keysets, functions, watched_files)
}

pub fn build_model_from_parts(
    keysets: Vec<KeysetDef>,
    mut functions: Vec<ApiFunction>,
    watched_files: Vec<PathBuf>,
) -> ApiDispatchModel {
    // Build exported_functions (before handler_id assignment; order matches `functions`).
    let mut exported_functions = Vec::new();
    for f in &functions {
        if !(f.name.starts_with("nvim__") || f.name == "nvim_error_event" || f.name == "redraw") {
            let parameters = f
                .parameters
                .iter()
                .map(|(ty, name)| (real_type(ty, true), name.clone()))
                .collect();
            exported_functions.push(ExportedFunction {
                name: f.name.clone(),
                method: f.method,
                since: f.since.unwrap_or(0),
                deprecated_since: f.deprecated_since,
                parameters,
                return_type: real_type(&f.return_type, true),
            });
        }
    }

    // Build `remote_fns` + synthetic `redraw` entry, sorted by name, then hashy_order.
    let mut remote_map: BTreeMap<String, Option<usize>> = BTreeMap::new();
    for (idx, f) in functions.iter().enumerate() {
        if f.remote {
            remote_map.insert(f.name.clone(), Some(idx));
        }
    }
    remote_map.insert("redraw".to_owned(), None);

    let names: Vec<String> = remote_map.keys().cloned().collect();
    let (hashorder, ph) = hashy_order(&names);

    let mut method_handlers = Vec::with_capacity(hashorder.len());
    let mut method_index: BTreeMap<String, usize> = BTreeMap::new();
    for (n, name) in hashorder.iter().enumerate() {
        method_index.insert(name.clone(), n);
        match remote_map[name] {
            Some(idx) => {
                functions[idx].handler_id = Some(n);
                let f = &functions[idx];
                method_handlers.push(MethodHandler {
                    name: name.clone(),
                    impl_name: f.impl_name.clone().unwrap_or_else(|| f.name.clone()),
                    fast: f.fast,
                    ret_alloc: f.ret_alloc,
                });
            }
            None => {
                // Synthetic `redraw`
                method_handlers.push(MethodHandler {
                    name: "redraw".to_owned(),
                    impl_name: "ui_client_redraw".to_owned(),
                    fast: true,
                    ret_alloc: false,
                });
            }
        }
    }

    let pos_len = ph.maxlen + 1;
    let mut method_positions = vec![0u8; pos_len];
    let mut method_ranges = vec![[[0u16; 2]; 128]; pos_len];
    for len in 1..=ph.maxlen {
        if let Some((best_pos, posbuck)) = ph.buckets.get(&len) {
            method_positions[len] = u8::try_from(*best_pos).expect("method pos u8");
            for (&ch, bucket) in posbuck {
                let low = method_index[&bucket[0]];
                let high = low + bucket.len();
                assert!(ch < 128 && high <= 65535);
                for (i, bname) in bucket.iter().enumerate() {
                    assert_eq!(method_index[bname], low + i);
                }
                method_ranges[len][ch as usize] = [low as u16, high as u16];
            }
        }
    }

    ApiDispatchModel {
        keysets,
        functions,
        method_handlers,
        method_positions,
        method_ranges,
        exported_functions,
        watched_files,
    }
}

// ============================================================================
// Renderers (`api_keysets.rs`, `api_dispatch_wrappers.rs`, `lua_api_bindings.rs`)
// ============================================================================

pub fn escape_rust_cstr(s: &str) -> String {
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

pub fn rust_ident(name: &str) -> String {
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

pub fn c_api_type_to_rust(c_ty: &str) -> String {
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

fn keyset_typename_const(ty: Option<&str>) -> i32 {
    match ty {
        Some("HLGroupID") => 2, // kObjectTypeInteger
        None => 0,              // kObjectTypeNil
        Some(t) if t.starts_with("Union") => 0,
        Some("StringArray") => -1, // kUnpackTypeStringArray
        Some(t) => match real_type(t, false).as_str() {
            "Nil" => 0,
            "Boolean" => 1,
            "Integer" => 2,
            "Float" => 3,
            "String" => 4,
            "Array" => 5,
            "Dict" => 6,
            "LuaRef" => 7,
            "Buffer" => 8,
            "Window" => 9,
            "Tabpage" => 10,
            other => panic!("unknown keyset field type: {other} (from {t})"),
        },
    }
}

pub fn render_api_keysets_rs(keysets: &[KeysetDef]) -> String {
    let mut code = String::new();
    for ks in keysets {
        writeln!(
            code,
            "#[repr(C)]\n#[allow(non_camel_case_types, non_snake_case, dead_code)]\npub struct KeyDict_{} {{",
            ks.name
        )
        .unwrap();
        for (ty, fname) in &ks.fields {
            let rust_ty = c_api_type_to_rust(ty);
            let ident = rust_ident(fname);
            writeln!(code, "    pub {ident}: {rust_ty},").unwrap();
        }
        code.push_str("}\n");
    }
    code
}

/// Renders `OUT_DIR/keydict_masks.rs`: one module per keyset with optional keys,
/// exporting `BIT_<UPPER_KEY>: u64 = 1u64 << <optional_idx>` derived from the
/// exact same `hashy_order(&ks.keys)` order used to build `*_table`.
pub fn render_keydict_masks_rs(keysets: &[KeysetDef]) -> String {
    let mut code = String::new();
    for ks in keysets {
        if !ks.has_optional {
            continue;
        }
        let (neworder, _) = hashy_order(&ks.keys);
        writeln!(
            code,
            "#[allow(dead_code, non_snake_case)]\npub mod {} {{",
            rust_ident(&ks.name)
        )
        .unwrap();
        for (i, key) in neworder.iter().enumerate() {
            let const_name: String = key
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_ascii_uppercase()
                    } else {
                        '_'
                    }
                })
                .collect();
            let bit = i + 1;
            writeln!(code, "    pub const BIT_{const_name}: u64 = 1u64 << {bit};").unwrap();
        }
        code.push_str("}\n");
    }
    code
}

#[allow(dead_code)]
pub fn render_api_dispatch_wrappers_rs(model: &ApiDispatchModel) -> String {
    render_api_dispatch_wrappers_rs_with_resolver(model, &DirectSymbolIndex::empty())
}

pub fn render_api_dispatch_wrappers_rs_with_resolver(
    model: &ApiDispatchModel,
    resolver: &DirectSymbolIndex,
) -> String {
    let mut code = String::new();
    let mut extern_fns: BTreeMap<String, (Vec<String>, String)> = BTreeMap::new();

    // 1. KeySetLink tables + `*_hash` + `KeyDict_*_get_field`
    for ks in &model.keysets {
        let (neworder, _) = hashy_order(&ks.keys);
        let n = neworder.len() + 1;
        writeln!(
            code,
            "#[unsafe(no_mangle)]\npub static {}_table: SyncKeyTable<{n}> = SyncKeyTable([",
            ks.name
        )
        .unwrap();
        for (i, key) in neworder.iter().enumerate() {
            let opt_idx: i32 = if ks.has_optional { (i + 1) as i32 } else { -1 };
            let c_field = ks.c_names.get(key).unwrap_or(key);
            let rust_fld = rust_ident(c_field);
            let ty_opt = ks.types.get(key).map(String::as_str);
            let kind = keyset_typename_const(ty_opt);
            let is_hl = ty_opt == Some("HLGroupID");
            writeln!(
                code,
                "    Key {{ name: c\"{}\".as_ptr().cast(), offset: core::mem::offset_of!(KeyDict_{}, {rust_fld}), kind: {kind}, optional: {opt_idx}, highlight: {is_hl} }},",
                escape_rust_cstr(key),
                ks.name
            )
            .unwrap();
        }
        code.push_str(
            "    Key { name: core::ptr::null(), offset: 0, kind: 0, optional: -1, highlight: false },\n]);\n",
        );

        writeln!(
            code,
            "#[unsafe(no_mangle)]\npub unsafe extern \"C\" fn {}_hash(text: *const u8, len: usize) -> i32 {{",
            ks.name
        )
        .unwrap();
        if neworder.is_empty() {
            code.push_str("    let _ = (text, len);\n    -1\n}\n");
        } else {
            code.push_str("    if text.is_null() { return -1; }\n");
            code.push_str("    let slice = unsafe { core::slice::from_raw_parts(text, len) };\n");
            code.push_str("    match slice {\n");
            for (idx, key) in neworder.iter().enumerate() {
                writeln!(code, "        b\"{}\" => {idx},", escape_rust_cstr(key)).unwrap();
            }
            code.push_str("        _ => -1,\n    }\n}\n");
        }

        writeln!(
            code,
            "#[unsafe(no_mangle)]\npub unsafe extern \"C\" fn KeyDict_{name}_get_field(text: *const u8, len: usize) -> *mut Key {{\n\
             \x20   let hash = unsafe {{ {name}_hash(text, len) }};\n\
             \x20   if hash < 0 {{ core::ptr::null_mut() }} else {{ unsafe {{ (&raw const {name}_table.0).cast::<Key>().add(hash as usize).cast_mut() }} }}\n\
             }}\n",
            name = ks.name
        )
        .unwrap();
    }

    // 2. `handle_<name>` functions
    for f in &model.functions {
        if f.impl_name.is_some() || !f.remote {
            continue;
        }
        emit_handle_fn(&mut code, f, &mut extern_fns);
    }

    // 3. `method_handlers`, `REOVIM_API_METHOD_POSITIONS`, `REOVIM_API_METHOD_RANGES`, `reovim_api_dispatch_host`
    let mh_len = model.method_handlers.len();
    writeln!(
        code,
        "#[unsafe(no_mangle)]\npub static method_handlers: SyncHandlers<{mh_len}> = SyncHandlers(["
    )
    .unwrap();
    for h in &model.method_handlers {
        writeln!(
            code,
            "    Handler {{ name: c\"{}\".as_ptr().cast(), function: Some(handle_{}), fast: {}, allocated: {} }},",
            escape_rust_cstr(&h.name),
            h.impl_name,
            h.fast,
            h.ret_alloc
        )
        .unwrap();
    }
    code.push_str("]);\n");

    let pos_len = model.method_positions.len();
    write!(
        code,
        "pub(super) static REOVIM_API_METHOD_POSITIONS: [u8; {pos_len}] = ["
    )
    .unwrap();
    for p in &model.method_positions {
        write!(code, "{p}, ").unwrap();
    }
    code.push_str("];\n");
    writeln!(
        code,
        "pub(super) static REOVIM_API_METHOD_RANGES: [[[u16; 2]; 128]; {pos_len}] = ["
    )
    .unwrap();
    for table in &model.method_ranges {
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
         pub static reovim_api_dispatch_host: Host = 0;"
    )
    .unwrap();

    let header = render_extern_header_with_resolver(&extern_fns, resolver);
    format!("{header}{code}")
}

fn emit_handle_fn(
    code: &mut String,
    f: &ApiFunction,
    extern_fns: &mut BTreeMap<String, (Vec<String>, String)>,
) {
    let api_name = &f.name;
    let handle_name = format!("handle_{api_name}");
    let nargs = f.parameters.len();

    let mut extern_params = Vec::new();
    let mut rust_call_args = Vec::new();

    if f.receives_channel_id {
        extern_params.push("u64".to_owned());
        rust_call_args.push("channel_id".to_owned());
    }
    if f.receives_array_args {
        extern_params.push("ApiArray".to_owned());
        rust_call_args.push("args".to_owned());
    }
    for (i, (raw_ty, _)) in f.parameters.iter().enumerate() {
        let j = i + 1;
        let rt = real_type(raw_ty, false);
        if rt.starts_with("KeyDict_") {
            extern_params.push(format!("*mut {rt}"));
            rust_call_args.push(format!("&mut arg_{j}"));
        } else {
            extern_params.push(c_api_type_to_rust(&rt));
            rust_call_args.push(format!("arg_{j}"));
        }
    }
    if f.receives_arena {
        extern_params.push("*mut Arena".to_owned());
        rust_call_args.push("arena".to_owned());
    }
    if f.has_lua_imp {
        extern_params.push("*mut core::ffi::c_void".to_owned());
        rust_call_args.push("core::ptr::null_mut()".to_owned());
    }
    if f.can_fail {
        extern_params.push("*mut ApiError".to_owned());
        rust_call_args.push("error".to_owned());
    }

    let ret_rust_ty = c_api_type_to_rust(&f.return_type);
    extern_fns
        .entry(api_name.clone())
        .or_insert((extern_params, ret_rust_ty.clone()));

    writeln!(
        code,
        "#[unsafe(no_mangle)]\n\
         #[allow(unused_variables, unused_mut)]\n\
         pub unsafe extern \"C\" fn {handle_name}(channel_id: u64, args: ApiArray, arena: *mut Arena, error: *mut ApiError) -> ApiObject {{\n\
         \x20   unsafe {{"
    )
    .unwrap();

    if !f.receives_array_args {
        writeln!(
            code,
            "        if args.size != {nargs} {{\n\
             \x20           return handle_arity_err(error, {nargs}, args.size);\n\
             \x20       }}"
        )
        .unwrap();
    }

    for (i, (raw_ty, _)) in f.parameters.iter().enumerate() {
        let j = i + 1;
        let aty = real_type(raw_ty, false);
        let exp = escape_rust_cstr(raw_ty);
        let err_stmt = format!(
            "return handle_arg_type_err(error, {j}, c\"{api_name}\".as_ptr().cast(), c\"{exp}\".as_ptr().cast());"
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

    if f.textlock {
        code.push_str(
            "        if handle_check_textlock(error, false) {\n\
             \x20           return nil_object();\n\
             \x20       }\n",
        );
    } else if f.textlock_allow_cmdwin {
        code.push_str(
            "        if handle_check_textlock(error, true) {\n\
             \x20           return nil_object();\n\
             \x20       }\n",
        );
    }

    let call_expr = format!("{api_name}({})", rust_call_args.join(", "));
    let ret_rt = real_type(&f.return_type, false);
    if ret_rust_ty == "()" {
        writeln!(code, "        {call_expr};").unwrap();
        if f.can_fail {
            code.push_str("        if (*error).kind != -1 { return nil_object(); }\n");
        }
        code.push_str("        nil_object()\n");
    } else if ret_rt == "Object" && !f.can_fail {
        writeln!(code, "        {call_expr}").unwrap();
    } else {
        writeln!(code, "        let mut rv = {call_expr};").unwrap();
        if f.can_fail {
            code.push_str("        if (*error).kind != -1 { return nil_object(); }\n");
        }
        if let Some(kname) = ret_rt.strip_prefix("KeyDict_") {
            writeln!(
                code,
                "        let d = api_keydict_to_dict((&raw mut rv).cast(), (&raw const {kname}_table.0).cast::<Key>().cast_mut(), {kname}_table.0.len(), arena);\n\
                 \x20       ApiObject {{ kind: 6, data: ApiData {{ dict: d }} }}"
            )
            .unwrap();
        } else {
            let wrap = match ret_rt.as_str() {
                "Boolean" => "ApiObject { kind: 1, data: ApiData { boolean: rv } }",
                "Integer" | "HLGroupID" => "ApiObject { kind: 2, data: ApiData { integer: rv } }",
                "Float" => "ApiObject { kind: 3, data: ApiData { floating: rv } }",
                "String" => "ApiObject { kind: 4, data: ApiData { string: rv } }",
                "Array" => "ApiObject { kind: 5, data: ApiData { array: rv } }",
                "Dict" => "ApiObject { kind: 6, data: ApiData { dict: rv } }",
                "LuaRef" => "ApiObject { kind: 7, data: ApiData { lua_ref: rv } }",
                "Buffer" => "ApiObject { kind: 8, data: ApiData { integer: rv as i64 } }",
                "Window" => "ApiObject { kind: 9, data: ApiData { integer: rv as i64 } }",
                "Tabpage" => "ApiObject { kind: 10, data: ApiData { integer: rv as i64 } }",
                "Object" => "rv",
                other => panic!("unexpected return type {other} in {handle_name}"),
            };
            writeln!(code, "        {wrap}").unwrap();
        }
    }
    code.push_str("    }\n}\n");
}

#[allow(dead_code)]
pub fn render_lua_api_bindings_rs(model: &ApiDispatchModel) -> String {
    render_lua_api_bindings_rs_with_resolver(model, &DirectSymbolIndex::empty())
}

pub fn render_lua_api_bindings_rs_with_resolver(
    model: &ApiDispatchModel,
    resolver: &DirectSymbolIndex,
) -> String {
    let mut code = String::new();
    let mut extern_fns: BTreeMap<String, (Vec<String>, String)> = BTreeMap::new();
    let mut registered: Vec<(String, String)> = Vec::new();

    let mut keyset_luaref_mask: BTreeMap<String, Option<u64>> = BTreeMap::new();
    for ks in &model.keysets {
        let mut mask: u64 = 0;
        let mut always = false;
        let (ordered, _) = hashy_order(&ks.keys);
        for (i, key) in ordered.iter().enumerate() {
            let raw_ty = ks.types.get(key).map(String::as_str).unwrap_or("Object");
            let rt = real_type(raw_ty, false);
            if matches!(rt.as_str(), "Object" | "Dict" | "LuaRef") {
                if ks.has_optional {
                    mask |= 1u64 << (i + 1);
                } else {
                    always = true;
                }
            }
        }
        let entry = if always {
            Some(u64::MAX)
        } else if mask != 0 {
            Some(mask)
        } else {
            None
        };
        keyset_luaref_mask.insert(ks.name.clone(), entry);
    }

    for f in &model.functions {
        if !(f.lua || f.name.starts_with("_vim")) {
            continue;
        }
        let fn_name = format!("nlua_api_{}", f.name);
        registered.push((fn_name.clone(), f.name.clone()));
        emit_lua_api_fn(&mut code, &fn_name, f, &keyset_luaref_mask, &mut extern_fns);
    }

    writeln!(
        code,
        "#[unsafe(no_mangle)]\n\
         pub unsafe extern \"C-unwind\" fn nlua_add_api_functions(lstate: *mut State) {{\n\
         \x20   const DEFS: &[(&core::ffi::CStr, unsafe extern \"C-unwind\" fn(*mut State) -> i32)] = &["
    )
    .unwrap();
    for (binding, api) in &registered {
        writeln!(code, "        (c\"{api}\", {binding}),").unwrap();
    }
    writeln!(
        code,
        "    ];\n\
         \x20   // SAFETY: Caller passes a valid Lua state with the `vim` table on top of the stack.\n\
         \x20   unsafe {{\n\
         \x20       lua_createtable(lstate, 0, {});\n\
         \x20       for &(name, func) in DEFS {{\n\
         \x20           lua_pushcclosure(lstate, func, 0);\n\
         \x20           lua_setfield(lstate, -2, name.as_ptr().cast());\n\
         \x20       }}\n\
         \x20       lua_setfield(lstate, -2, c\"api\".as_ptr().cast());\n\
         \x20   }}\n\
         }}\n",
        registered.len()
    )
    .unwrap();

    let header = render_extern_header_with_resolver(&extern_fns, resolver);
    format!("{header}{code}")
}

fn emit_lua_api_fn(
    code: &mut String,
    fn_name: &str,
    f: &ApiFunction,
    keyset_luaref_mask: &BTreeMap<String, Option<u64>>,
    extern_fns: &mut BTreeMap<String, (Vec<String>, String)>,
) {
    let api_name = &f.name;
    let nargs = f.parameters.len();

    // Build pop descriptors in reverse parameter order (N down to 1), matching Lua stack order.
    enum PopKind {
        KeyDict {
            idx: usize,
            kty: String,
            table: String,
            luaref_mask: Option<u64>,
        },
        Scalar {
            idx: usize,
            rust_ty: String,
            pop_fn: String,
            direct_read_fn: Option<&'static str>,
            extra_bool: Option<bool>,
            err_param: String,
            free_fn: Option<&'static str>,
        },
    }

    let mut pops = Vec::with_capacity(nargs);
    for j in (1..=nargs).rev() {
        let (raw_ty, param_name) = &f.parameters[j - 1];
        let pt = real_type(raw_ty, false);
        if let Some(kname) = pt.strip_prefix("KeyDict_") {
            pops.push(PopKind::KeyDict {
                idx: j,
                kty: pt.clone(),
                table: format!("{kname}_table"),
                luaref_mask: keyset_luaref_mask.get(kname).copied().flatten(),
            });
        } else {
            let pop_fn = match pt.as_str() {
                "Buffer" | "Window" | "Tabpage" => "nlua_pop_handle".to_owned(),
                other => format!("nlua_pop_{other}"),
            };
            let direct_read_fn = match pt.as_str() {
                "Buffer" | "Window" | "Tabpage" => Some("nlua_read_handle"),
                "Integer" => Some("nlua_read_Integer"),
                "Boolean" => Some("nlua_read_Boolean"),
                "Float" => Some("nlua_read_Float"),
                // Borrowed Lua stack strings stay GC-rooted for the entire C call unless
                // `has_lua_imp` clears the stack before invoking the C implementation.
                "String" if !f.has_lua_imp => Some("nlua_read_String"),
                _ => None,
            };
            let (extra_bool, free_fn) = if pt == "Object" {
                (Some(true), Some("api_luarefs_free_object"))
            } else if raw_ty == "DictOf(LuaRef)" {
                (Some(true), Some("api_luarefs_free_dict"))
            } else if raw_ty == "LuaRef" {
                (None, Some("api_free_luaref"))
            } else if pt == "Dict" {
                (Some(false), None)
            } else {
                (None, None)
            };
            pops.push(PopKind::Scalar {
                idx: j,
                rust_ty: c_api_type_to_rust(raw_ty),
                pop_fn,
                direct_read_fn,
                extra_bool,
                err_param: param_name.clone(),
                free_fn,
            });
        }
    }

    // Parameters at indices 1..=direct_prefix can be read directly by stack index (no `lua_pop`
    // and no `arena_memdupz` copy) once any trailing complex params (e.g. KeyDict) are popped.
    let mut direct_prefix = 0usize;
    for p in pops.iter().rev() {
        if matches!(
            p,
            PopKind::Scalar {
                direct_read_fn: Some(_),
                ..
            }
        ) {
            direct_prefix += 1;
        } else {
            break;
        }
    }

    // Build extern call signature & Rust call args
    let mut extern_params = Vec::new();
    let mut rust_call_args = Vec::new();
    if f.receives_channel_id {
        extern_params.push("u64".to_owned());
        rust_call_args.push("LUA_INTERNAL_CALL".to_owned());
    }
    for (i, (raw_ty, _)) in f.parameters.iter().enumerate() {
        let j = i + 1;
        let pt = real_type(raw_ty, false);
        if pt.starts_with("KeyDict_") {
            extern_params.push(format!("*mut {pt}"));
            rust_call_args.push(format!("&mut arg{j}"));
        } else {
            extern_params.push(c_api_type_to_rust(raw_ty));
            rust_call_args.push(format!("arg{j}"));
        }
    }
    if f.receives_arena {
        extern_params.push("*mut Arena".to_owned());
        rust_call_args.push("&mut arena".to_owned());
    }
    if f.has_lua_imp {
        extern_params.push("*mut State".to_owned());
        rust_call_args.push("lstate".to_owned());
    }
    if f.can_fail {
        extern_params.push("*mut ApiError".to_owned());
        rust_call_args.push("&mut err".to_owned());
    }

    let ret_rust_ty = c_api_type_to_rust(&f.return_type);
    extern_fns
        .entry(api_name.clone())
        .or_insert((extern_params, ret_rust_ty.clone()));

    let prologue_flags: u8 =
        u8::from(!f.fast) | (u8::from(f.textlock) << 1) | (u8::from(f.textlock_allow_cmdwin) << 2);
    writeln!(
        code,
        "#[allow(unused_variables, unused_mut, unused_assignments, unused_labels)]\n\
         unsafe extern \"C-unwind\" fn {fn_name}(lstate: *mut State) -> i32 {{\n\
         \x20   unsafe {{\n\
         \x20       let mut err = ApiError {{ kind: -1, message: core::ptr::null_mut() }};\n\
         \x20       let mut arena = Arena {{ block: core::ptr::null_mut(), position: 0, size: 0 }};\n\
         \x20       let mut err_param: *const u8 = core::ptr::null();\n\
         \x20       'exit_0: {{\n\
         \x20           if !nlua_api_prologue(lstate, {nargs}, c\"{api_name}\".as_ptr().cast(), {prologue_flags}, &mut err) {{\n\
         \x20               break 'exit_0;\n\
         \x20           }}"
    )
    .unwrap();

    let mut cleanups: Vec<(usize, String)> = Vec::new();
    for p in &pops {
        match p {
            PopKind::KeyDict {
                idx,
                kty,
                table,
                luaref_mask,
            } => {
                if let Some(mask) = *luaref_mask {
                    writeln!(
                        code,
                        "            let mut arg{idx}: {kty} = core::mem::zeroed();\n\
                         \x20           let mut popped_{idx} = false;"
                    )
                    .unwrap();
                    let cond = if mask == u64::MAX {
                        format!("popped_{idx}")
                    } else {
                        format!(
                            "popped_{idx} && (*(&raw const arg{idx}).cast::<u64>() & 0x{mask:x}u64) != 0"
                        )
                    };
                    cleanups.push((
                        *idx,
                        format!(
                            "if {cond} {{ api_luarefs_free_keydict((&raw mut arg{idx}).cast(), (&raw const {table}.0).cast::<Key>().cast_mut()); }}"
                        ),
                    ));
                } else {
                    writeln!(
                        code,
                        "            let mut arg{idx}: {kty} = core::mem::zeroed();"
                    )
                    .unwrap();
                }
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
            PopKind::KeyDict {
                idx,
                kty,
                luaref_mask,
                ..
            } => {
                if luaref_mask.is_some() {
                    writeln!(code, "                popped_{idx} = true;").unwrap();
                }
                writeln!(
                    code,
                    "                nlua_pop_keydict(lstate, (&raw mut arg{idx}).cast(), {kty}_get_field, (&raw mut err_param).cast(), &mut arena, &mut err);\n\
                     \x20               if err.kind != -1 {{ break 'call; }}"
                )
                .unwrap();
            }
            PopKind::Scalar {
                idx,
                pop_fn,
                direct_read_fn,
                extra_bool,
                err_param,
                free_fn,
                ..
            } => {
                if *idx <= direct_prefix
                    && let Some(read_fn) = direct_read_fn
                {
                    if *read_fn == "nlua_read_Boolean" {
                        writeln!(code, "                arg{idx} = {read_fn}(lstate, {idx});")
                            .unwrap();
                    } else {
                        writeln!(
                            code,
                            "                arg{idx} = {read_fn}(lstate, {idx}, &mut err);\n\
                             \x20               if err.kind != -1 {{\n\
                             \x20                   err_param = c\"{}\".as_ptr().cast();\n\
                             \x20                   break 'call;\n\
                             \x20               }}",
                            escape_rust_cstr(err_param)
                        )
                        .unwrap();
                    }
                } else {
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
    }
    if f.has_lua_imp && direct_prefix > 0 {
        code.push_str("                lua_settop(lstate, 0);\n");
    }

    code.push_str("                let save_active_lstate = active_lstate;\n");
    code.push_str("                active_lstate = lstate;\n");
    let call_expr = format!("{api_name}({})", rust_call_args.join(", "));
    if ret_rust_ty == "()" {
        writeln!(code, "                {call_expr};").unwrap();
        code.push_str("                active_lstate = save_active_lstate;\n");
    } else {
        writeln!(code, "                let mut ret = {call_expr};").unwrap();
        let ret_rt = real_type(&f.return_type, false);
        let val_expr = if ret_rt == "Object" {
            "&mut ret"
        } else {
            "ret"
        };
        let push_fn = match ret_rt.as_str() {
            "Buffer" | "Window" | "Tabpage" => "nlua_push_handle".to_owned(),
            other => format!("nlua_push_{other}"),
        };
        if f.has_lua_imp {
            writeln!(
                code,
                "                if lua_gettop(lstate) == 0 {{ {push_fn}(lstate, {val_expr}, 3); }}"
            )
            .unwrap();
        } else if let Some(kname) = ret_rt.strip_prefix("KeyDict_") {
            writeln!(
                code,
                "                nlua_push_keydict(lstate, (&raw mut ret).cast(), (&raw const {kname}_table.0).cast::<Key>().cast_mut());"
            )
            .unwrap();
        } else {
            let special = f.since.is_some_and(|s| s < 11);
            let flags = if special { 3 } else { 2 };
            writeln!(
                code,
                "                {push_fn}(lstate, {val_expr}, {flags});"
            )
            .unwrap();
        }
        code.push_str("                active_lstate = save_active_lstate;\n");
        if f.ret_alloc {
            writeln!(
                code,
                "                api_free_{}(ret);",
                ret_rt.to_ascii_lowercase()
            )
            .unwrap();
        }
    }
    code.push_str("            }\n");

    for (_, stmt) in cleanups.iter().rev() {
        writeln!(code, "            {stmt}").unwrap();
    }

    let ret_count = if ret_rust_ty == "()" { 0 } else { 1 };
    writeln!(
        code,
        "        }}\n\
         \x20       nlua_api_finish(lstate, &mut arena, &mut err, err_param, {ret_count})\n\
         \x20   }}\n\
         }}\n"
    )
    .unwrap();
}

pub(super) fn render_extern_header_with_resolver(
    extern_fns: &BTreeMap<String, (Vec<String>, String)>,
    resolver: &DirectSymbolIndex,
) -> String {
    let mut direct = String::new();
    let mut unresolved: Vec<(&String, &(Vec<String>, String))> = Vec::new();

    for (fname, sig @ (params, ret)) in extern_fns {
        if fname == "nvim_exec_steel" {
            writeln!(
                direct,
                "#[inline(always)]\n\
                 unsafe fn nvim_exec_steel(a0: ApiString, a1: ApiArray, a2: *mut Arena, a3: *mut ApiError) -> ApiObject {{\n\
                 \x20   // SAFETY: Caller upholds the Neovim API dispatch contract.\n\
                 \x20   unsafe {{ crate::upcalls_l8_l9::nvim_exec_steel(a0, a1, a2, a3) }}\n\
                 }}"
            )
            .unwrap();
            continue;
        }
        if let Some(sym) = resolver.resolve_any_fn(fname)
            && (sym.mod_path.starts_with("crate::api") || sym.mod_path.starts_with("crate::steel"))
        {
            let pstr = params
                .iter()
                .enumerate()
                .map(|(i, t)| format!("a{i}: {t}"))
                .collect::<Vec<_>>()
                .join(", ");
            let ptypes = params.join(", ");
            let args = (0..params.len())
                .map(|i| format!("a{i}"))
                .collect::<Vec<_>>()
                .join(", ");
            let ret_sig = if ret == "()" {
                String::new()
            } else {
                format!(" -> {ret}")
            };
            writeln!(
                direct,
                "#[inline(always)]\n\
                 #[allow(clippy::too_many_arguments)]\n\
                 unsafe fn {fname}({pstr}){ret_sig} {{\n\
                 \x20   let f: unsafe extern \"{abi}\" fn({ptypes}){ret_sig} =\n\
                 \x20       unsafe {{ core::mem::transmute({mod_path}::{rust_name} as *const ()) }};\n\
                 \x20   unsafe {{ f({args}) }}\n\
                 }}",
                abi = sym.abi,
                mod_path = sym.mod_path,
                rust_name = sym.rust_name,
            )
            .unwrap();
        } else {
            unresolved.push((fname, sig));
        }
    }

    let mut header = direct;
    if !unresolved.is_empty() {
        header.push_str("#[allow(clashing_extern_declarations)]\nunsafe extern \"C-unwind\" {\n");
        for (fname, (params, ret)) in unresolved {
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
    }
    header
}
