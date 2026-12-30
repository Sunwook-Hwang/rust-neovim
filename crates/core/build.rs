//! Embeds Neovim's metadata, builtin Lua modules, Ex command definitions,
//! option ids, API keysets/dispatch wrappers, and Lua API C bindings into
//! the Rust core library.
//!
//! Pure-Rust codegen (reads directly from `spec/` and `runtime/lua/vim/`):
//! - `lua_modules.rs` + `lua_module_*.bin` <- `runtime/lua/vim/` (vendored, third_party/neovim/UPSTREAM.toml)
//!   (replaces `gen_char_blob.lua` / `REOVIM_LUA_MODULES`)
//! - `ex_cmds_defs.rs` <- `spec/ex_cmds.lua`
//!   (replaces `gen_ex_cmds.lua` / `REOVIM_EX_CMDS_DEFS`)
//! - `option_ids.rs` <- `spec/options.lua` + native headers in `spec/`
//!   (replaces `options_enum.generated.h`; the options crate writes the table)
//! - `api_keysets.rs` <- `spec/api/keysets_defs.h`
//! - `api_dispatch_wrappers.rs` + `lua_api_bindings.rs` <- `spec/api/*`
//!   (replaces `gen_api_dispatch.lua` / `REOVIM_API_DISPATCH_WRAPPERS` + `REOVIM_LUA_API_BINDINGS`)
//! - `builtin_definitions.rs` <- `spec/eval.lua` + API metadata
//!   (replaces `gen_eval.lua`)
//! - `api_metadata.bin` <- `spec/api/*` + `spec/version.txt`
//!   (replaces `gen_api_metadata.lua` / `REOVIM_API_METADATA`)
//!
//! When `spec/` is absent, falls back to `REOVIM_*` env vars; plain `cargo`
//! runs without either emit empty stubs for the generated tables.
mod build_codegen;

use std::{
    env, fs,
    path::{Path, PathBuf},
};

fn spec_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec")
}

/// rvi version for the intro screen: `RELEASE_TAG` (release workflow), else `git describe`,
/// else `dev`. Display only; `v:version`, `has('nvim')` and the API version stay Neovim's.
fn emit_rvi_version() {
    println!("cargo:rerun-if-env-changed=RELEASE_TAG");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .current_dir(&root)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .filter(|s| !s.is_empty())
    };
    if let Some(dir) = git(&["rev-parse", "--absolute-git-dir"]) {
        println!("cargo:rerun-if-changed={dir}/HEAD");
    }
    // The tags of a linked worktree are in the common directory; a missing path reruns every build.
    if let Some(dir) = git(&["rev-parse", "--path-format=absolute", "--git-common-dir"]) {
        println!("cargo:rerun-if-changed={dir}/refs/tags");
    }
    let version = env::var("RELEASE_TAG")
        .ok()
        .filter(|t| !t.is_empty())
        .or_else(|| git(&["describe", "--tags", "--match", "v[0-9]*", "--always"]))
        .unwrap_or_else(|| "dev".to_owned());
    println!("cargo:rustc-env=RVI_VERSION={version}");
}

fn main() {
    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let core_prefix = if manifest_dir.join("src/state.rs").is_file()
        || manifest_dir.join("src/lib.rs").is_file()
    {
        ""
    } else {
        "../core/"
    };
    let core_dir = if core_prefix.is_empty() {
        manifest_dir
    } else {
        manifest_dir.join("../core")
    };
    println!("cargo:rerun-if-changed={core_prefix}build.rs");
    // The symbol resolver scans `src/` to decide whether a generated table
    // `use`s a callback or declares it `extern "C"`. Rerun on any source change
    // so a dropped `no_mangle` never meets a stale table (#506 -> #510).
    println!("cargo:rerun-if-changed={core_prefix}src");
    emit_rvi_version();
    for sub in [
        "build_codegen/mod.rs",
        "build_codegen/api_dispatch.rs",
        "build_codegen/api_metadata.rs",
        "build_codegen/c_grammar.rs",
        "build_codegen/eval_funcs.rs",
        "build_codegen/ex_cmds.rs",
        "build_codegen/hashy.rs",
        "build_codegen/lua_modules.rs",
        "build_codegen/lua_value.rs",
        "build_codegen/options.rs",
        "build_codegen/symbol_resolver.rs",
        "../base/src/globals_retired.rs",
    ] {
        println!("cargo:rerun-if-changed={core_prefix}{sub}");
    }
    for var in [
        "REOVIM_API_METADATA",
        "REOVIM_LUA_MODULES",
        "REOVIM_COMPILE_LUA",
        "REOVIM_LUAJIT",
        "DEPS_PREFIX",
        "PREFIX_PATH",
        "HOMEBREW_PREFIX",
        "REOVIM_EX_CMDS_DEFS",
        "REOVIM_KEYSETS_DEFS",
        "REOVIM_API_DISPATCH_WRAPPERS",
        "REOVIM_LUA_API_BINDINGS",
    ] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    native_test_link_search();
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let src_dir = core_dir.join("src");
    let resolver = build_codegen::symbol_resolver::DirectSymbolIndex::scan(&src_dir);
    let api_dir = spec_dir().join("api");
    let api_model = if api_dir.is_dir() {
        let model = build_codegen::api_dispatch::load_api_dispatch_from_spec(&api_dir);
        for path in &model.watched_files {
            println!("cargo:rerun-if-changed={}", path.display());
        }
        Some(model)
    } else {
        None
    };

    nvim_version(&out_dir);
    api_metadata(&out_dir, api_model.as_ref());
    lua_modules(&out_dir);
    option_ids(&out_dir, &resolver);
    ex_cmds_defs(&out_dir);
    api_keysets(&out_dir, api_model.as_ref());
    eval_funcs(&out_dir, api_model.as_ref());
}

fn native_test_link_search() {
    // Match the standalone linker's configured prefix order. Cargo runs core
    // unit tests without rvi's build script or CMake's executable linker.
    for prefix in ["PREFIX_PATH", "DEPS_PREFIX", "HOMEBREW_PREFIX"]
        .into_iter()
        .filter_map(env::var_os)
        .map(PathBuf::from)
    {
        for dir in [prefix.join("lib"), prefix] {
            if dir.is_dir() {
                println!("cargo:rustc-link-search=native={}", dir.display());
            }
        }
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        for dir in ["/opt/homebrew/lib", "/usr/local/lib"] {
            if Path::new(dir).is_dir() {
                println!("cargo:rustc-link-search=native={dir}");
            }
        }
        #[cfg(target_os = "macos")]
        println!("cargo:rustc-link-lib=iconv");
    }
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

/// Writes `nvim_version.rs`, the emulated Neovim version as Rust constants.
fn nvim_version(out_dir: &Path) {
    let (version, path) = build_codegen::api_metadata::read_nvim_version(&spec_dir());
    println!("cargo:rerun-if-changed={}", path.display());
    let code = format!(
        "pub const NVIM_VERSION_MAJOR: i32 = {};\n\
         pub const NVIM_VERSION_MINOR: i32 = {};\n\
         pub const NVIM_VERSION_PATCH: i32 = {};\n\
         pub const NVIM_LONG_VERSION: &core::ffi::CStr = c\"NVIM {}\";\n",
        version.major, version.minor, version.patch, version.build
    );
    fs::write(out_dir.join("nvim_version.rs"), code).expect("write nvim_version.rs");
}

fn api_metadata(out_dir: &Path, api_model: Option<&build_codegen::api_dispatch::ApiDispatchModel>) {
    let bytes = if let Some(model) = api_model {
        let (bytes, watched) = build_codegen::api_metadata::generate_api_metadata_from_spec(
            &spec_dir(),
            &model.exported_functions,
        );
        for path in watched {
            println!("cargo:rerun-if-changed={}", path.display());
        }
        bytes
    } else {
        match read_env_file("REOVIM_API_METADATA") {
            Some(text) => {
                let start = text
                    .find("packed_api_metadata[] = {")
                    .expect("packed_api_metadata");
                let body = &text[start..];
                let body = &body[body.find('{').unwrap() + 1..body.find('}').expect("array end")];
                parse_bytes(body)
            }
            None => Vec::new(),
        }
    };
    fs::write(out_dir.join("api_metadata.bin"), bytes).expect("write api_metadata.bin");
}

/// Writes `lua_modules.rs`: one blob per builtin `vim.*` Lua module, in table order (each keeps
/// the trailing NUL byte counted by `sizeof`), and `BUILTIN_MODULES`, the `{name, data, size}`
/// table.
///
/// Generates directly from the vendored `runtime/lua/vim/` in pure Rust (replacing
/// `gen_char_blob.lua`), with fallback to `REOVIM_LUA_MODULES` when that directory is absent.
fn lua_modules(out_dir: &Path) {
    let runtime_lua_vim = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../runtime/lua/vim");
    let entries = if runtime_lua_vim.is_dir() {
        let (entries, watched) =
            build_codegen::lua_modules::load_builtin_lua_modules(&runtime_lua_vim);
        for path in watched {
            println!("cargo:rerun-if-changed={}", path.display());
        }
        entries
    } else if let Some(text) = read_env_file("REOVIM_LUA_MODULES") {
        let mut entries = Vec::new();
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
        entries
    } else {
        Vec::new()
    };
    build_codegen::lua_modules::write_lua_modules_rs(out_dir, &entries);
}

// ---------------------------------------------------------------------------
// 1. Ex command definitions (`ex_cmds.lua` -> `ex_cmds_defs.rs`)
// ---------------------------------------------------------------------------

fn ex_cmds_defs(out_dir: &Path) {
    let ex_cmds_lua = spec_dir().join("ex_cmds.lua");
    if ex_cmds_lua.is_file() {
        println!("cargo:rerun-if-changed={}", ex_cmds_lua.display());
        let src = fs::read_to_string(&ex_cmds_lua)
            .unwrap_or_else(|e| panic!("read {}: {e}", ex_cmds_lua.display()));
        let table = build_codegen::ex_cmds::parse_ex_cmds_lua(&src);
        let code = build_codegen::ex_cmds::render_ex_cmds_rs(&table);
        fs::write(out_dir.join("ex_cmds_defs.rs"), code).expect("write ex_cmds_defs.rs");
        return;
    }

    let Some(text) = read_env_file("REOVIM_EX_CMDS_DEFS") else {
        panic!("no spec/ex_cmds.lua and no REOVIM_EX_CMDS_DEFS");
    };

    // Fallback: parse `ex_cmds_defs.generated.h` when `spec/` is absent.
    let count_marker = "static const int command_count = ";
    let count_start = text.find(count_marker).expect("command_count") + count_marker.len();
    let count_end = count_start + text[count_start..].find(';').unwrap();
    let command_count: usize = text[count_start..count_end].trim().parse().unwrap();

    let table_start = text
        .find("static CommandDefinition cmdnames[")
        .expect("cmdnames");
    let table_brace = table_start + text[table_start..].find('{').unwrap() + 1;
    let table_end = table_brace + text[table_brace..].find("\n};").expect("cmdnames end");
    let table_body = &text[table_brace..table_end];

    let mut entries = Vec::with_capacity(command_count);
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
                func = v
                    .trim_end_matches(',')
                    .trim_start_matches("(ex_func_T)&")
                    .trim_start_matches('&')
                    .trim()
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
                let n = v.trim_end_matches(',').trim().trim_end_matches(['L', 'U']);
                argt = n.parse().unwrap_or_else(|e| panic!("cmd_argt {n}: {e}"));
            } else if let Some(v) = line.strip_prefix(".cmd_addr_type = ") {
                addr = build_codegen::ex_cmds::addr_type_value(v.trim_end_matches(',').trim());
            }
        }
        entries.push(build_codegen::ex_cmds::ExCmdEntry {
            name,
            func,
            preview,
            argt,
            addr,
        });
    }
    assert_eq!(entries.len(), command_count, "cmdnames count mismatch");

    let idx1_start = text
        .find("static const uint16_t cmdidxs1[26] = {")
        .expect("cmdidxs1");
    let idx1_brace = idx1_start + text[idx1_start..].find('{').unwrap() + 1;
    let idx1_end = idx1_brace + text[idx1_brace..].find("};").unwrap();
    let idx1_vec: Vec<u16> = strip_c_comments(&text[idx1_brace..idx1_end])
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<u16>().expect("cmdidxs1 item"))
        .collect();
    let cmdidxs1: [u16; 26] = idx1_vec.try_into().expect("cmdidxs1 len 26");

    let idx2_start = text
        .find("static const uint8_t cmdidxs2[26][26] = {")
        .expect("cmdidxs2");
    let idx2_brace = idx2_start + text[idx2_start..].find('{').unwrap() + 1;
    let idx2_end = idx2_brace + text[idx2_brace..].find("\n};").unwrap();
    let idx2_clean = strip_c_comments(&text[idx2_brace..idx2_end]);
    let mut cmdidxs2 = [[0u8; 26]; 26];
    let mut r2 = idx2_clean.as_str();
    let mut row_i = 0;
    while let Some(b) = r2.find('{') {
        let e = b + r2[b..].find('}').unwrap();
        let row: Vec<u8> = r2[b + 1..e]
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.parse::<u8>().expect("cmdidxs2 item"))
            .collect();
        cmdidxs2[row_i] = row.try_into().expect("cmdidxs2 row len 26");
        row_i += 1;
        r2 = &r2[e + 1..];
    }
    assert_eq!(row_i, 26);

    let table = build_codegen::ex_cmds::ExCmdsTable {
        entries,
        cmdidxs1,
        cmdidxs2,
    };
    let code = build_codegen::ex_cmds::render_ex_cmds_rs(&table);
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

// ---------------------------------------------------------------------------
// 2. API KeyDict structs (`keysets_defs.h` -> `api_keysets.rs`)
// ---------------------------------------------------------------------------

fn api_keysets(out_dir: &Path, api_model: Option<&build_codegen::api_dispatch::ApiDispatchModel>) {
    if let Some(model) = api_model {
        let code = build_codegen::api_dispatch::render_api_keysets_rs(&model.keysets);
        fs::write(out_dir.join("api_keysets.rs"), code).expect("write api_keysets.rs");
        let masks = build_codegen::api_dispatch::render_keydict_masks_rs(&model.keysets);
        fs::write(out_dir.join("keydict_masks.rs"), masks).expect("write keydict_masks.rs");
        return;
    }

    panic!("no spec/api: the option structs of the API are generated from it");
}

// ---------------------------------------------------------------------------
// 3. API dispatch wrappers (`dispatch_wrappers.generated.h` -> `api_dispatch_wrappers.rs`)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 4. Lua API bindings (`lua_api_c_bindings.generated.h` -> `lua_api_bindings.rs`)
// ---------------------------------------------------------------------------

/// Writes `option_ids.rs`, the index of every option, from `spec/options.lua`. The table itself
/// is written by the build script of the options crate.
fn option_ids(out_dir: &Path, resolver: &build_codegen::symbol_resolver::DirectSymbolIndex) {
    use build_codegen::options::{TargetPlatform, generate_options_from_lua_with_resolver};

    let native = spec_dir();
    let options_lua = native.join("options.lua");
    println!("cargo:rerun-if-changed={}", options_lua.display());
    let src = fs::read_to_string(&options_lua)
        .unwrap_or_else(|e| panic!("read {}: {e}", options_lua.display()));
    let (_, ids_code, watched) = generate_options_from_lua_with_resolver(
        &src,
        &native,
        TargetPlatform::from_env_or_host(),
        resolver,
    );
    for file in watched {
        println!("cargo:rerun-if-changed={}", file.display());
    }
    fs::write(out_dir.join("option_ids.rs"), ids_code).expect("write option_ids.rs");
}

/// Writes `builtin_definitions.rs` from `spec/eval.lua` and the API functions that Vimscript can call.
fn eval_funcs(out_dir: &Path, api_model: Option<&build_codegen::api_dispatch::ApiDispatchModel>) {
    let eval_lua = spec_dir().join("eval.lua");
    println!("cargo:rerun-if-changed={}", eval_lua.display());
    let src = fs::read_to_string(&eval_lua)
        .unwrap_or_else(|e| panic!("read {}: {e}", eval_lua.display()));
    let model = api_model.expect("spec/api");
    let table = build_codegen::eval_funcs::build_eval_funcs_table(&src, &model.functions);
    let code = build_codegen::eval_funcs::render_builtin_definitions_rs(&table);
    fs::write(out_dir.join("builtin_definitions.rs"), code).expect("write builtin_definitions.rs");
}
