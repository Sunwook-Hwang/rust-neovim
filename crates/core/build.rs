//! Embeds Neovim's generated msgpack API metadata, formerly compiled into `api/private/helpers.c`,
//! and the builtin Lua module blobs, formerly compiled into `lua/executor.c`.
//!
//! CMake passes `REOVIM_API_METADATA` (the generated `api_metadata.generated.h`, a
//! `packed_api_metadata[]` byte array) and `REOVIM_LUA_MODULES` (the generated
//! `lua/vim_module.generated.h`: the module byte arrays and the `builtin_modules[]` table).
//! Plain `cargo` runs without them embed no metadata and no modules.
use std::{
    env,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=REOVIM_API_METADATA");
    println!("cargo:rerun-if-env-changed=REOVIM_LUA_MODULES");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let out = out_dir.join("api_metadata.bin");
    let bytes = match env::var_os("REOVIM_API_METADATA") {
        Some(path) => {
            let path = PathBuf::from(path);
            println!("cargo:rerun-if-changed={}", path.display());
            let text = fs::read_to_string(&path).expect("read REOVIM_API_METADATA");
            let start = text
                .find("packed_api_metadata[] = {")
                .expect("packed_api_metadata");
            let body = &text[start..];
            let body = &body[body.find('{').unwrap() + 1..body.find('}').expect("array end")];
            parse_bytes(body)
        }
        None => Vec::new(),
    };
    fs::write(out, bytes).expect("write api_metadata.bin");
    lua_modules(&out_dir);
}

fn parse_bytes(body: &str) -> Vec<u8> {
    body.split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(|item| item.parse::<u8>().expect("blob byte"))
        .collect()
}

/// Writes `lua_modules.rs`: one blob per `builtin_modules[]` entry, in table order (each keeps
/// the trailing NUL the generator appends, which `sizeof` counted), and `BUILTIN_MODULES`, the
/// `{name, data, size}` table.
fn lua_modules(out_dir: &Path) {
    let mut entries = Vec::new();
    if let Some(path) = env::var_os("REOVIM_LUA_MODULES") {
        let path = PathBuf::from(path);
        println!("cargo:rerun-if-changed={}", path.display());
        let text = fs::read_to_string(&path).expect("read REOVIM_LUA_MODULES");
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
