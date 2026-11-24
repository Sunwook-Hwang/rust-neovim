//! Pure-Rust replacement for `upstream/neovim/src/gen/gen_char_blob.lua`.
//!
//! Packs Neovim's builtin `vim.*` Lua modules directly from
//! `upstream/neovim/runtime/lua/vim/` into NUL-terminated blobs and emits
//! `OUT_DIR/lua_modules.rs` + `OUT_DIR/lua_module_{i}.bin`.

use std::{
    collections::BTreeSet,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

/// Discovers builtin `vim.*` Lua modules in the exact order required by
/// `upstream/neovim/src/nvim/CMakeLists.txt` (`vim._init_packages` first,
/// `vim.inspect` second for `--luamod-dev`).
pub fn discover_builtin_lua_modules(runtime_lua_vim: &Path) -> Vec<(String, PathBuf)> {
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

/// Loads builtin Lua modules from `runtime_lua_vim` as NUL-terminated UTF-8 blobs.
/// Also returns the discovered file paths so `build.rs` can emit `rerun-if-changed`.
pub fn load_builtin_lua_modules(runtime_lua_vim: &Path) -> (Vec<(String, Vec<u8>)>, Vec<PathBuf>) {
    let discovered = discover_builtin_lua_modules(runtime_lua_vim);
    let mut seen = BTreeSet::new();
    let mut entries = Vec::with_capacity(discovered.len());
    let mut watched = Vec::with_capacity(discovered.len() + 1);
    watched.push(runtime_lua_vim.join("_core"));

    for (name, path) in discovered {
        assert!(
            seen.insert(name.clone()),
            "duplicate builtin Lua module name: {name}"
        );
        let mut bytes =
            fs::read(&path).unwrap_or_else(|e| panic!("read Lua module {}: {e}", path.display()));
        // Match gen_char_blob.lua's trailing NUL byte counted by `sizeof`.
        bytes.push(0);
        watched.push(path);
        entries.push((name, bytes));
    }
    (entries, watched)
}

/// Writes `lua_module_{i}.bin` blobs and `lua_modules.rs` into `out_dir`.
pub fn write_lua_modules_rs(out_dir: &Path, entries: &[(String, Vec<u8>)]) {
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
