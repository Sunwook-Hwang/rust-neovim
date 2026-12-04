//! Pure-Rust replacement for `upstream/neovim/src/gen/gen_char_blob.lua`.
//!
//! Packs Neovim's builtin `vim.*` Lua modules directly from
//! `upstream/neovim/runtime/lua/vim/` into NUL-terminated blobs and emits
//! `OUT_DIR/lua_modules.rs` + `OUT_DIR/lua_module_{i}.bin`.

use std::{
    collections::BTreeSet,
    env,
    fmt::Write as _,
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const LUAJIT_BYTECODE_MAGIC: &[u8; 3] = b"\x1bLJ";

const LUAJIT_COMPILE_SCRIPT: &str = r#"
local ignorelist = {
  ['vim._core.editor'] = true,
  ['vim._core.options'] = true,
  ['vim.keymap'] = true,
}
local i = 1
while i <= #arg do
  local modname = arg[i]
  local srcpath = arg[i + 1]
  local f = assert(io.open(srcpath, 'rb'))
  local src = f:read('*a')
  f:close()
  local prefix = ignorelist[modname] and '' or '@'
  local relpath = modname:gsub('%.', '/')
  local bc = string.dump(assert((loadstring or load)(src, prefix .. relpath)), false)
  local n = #bc
  local b0 = n % 256
  local b1 = math.floor(n / 256) % 256
  local b2 = math.floor(n / 65536) % 256
  local b3 = math.floor(n / 16777216) % 256
  io.stdout:write(string.char(b0, b1, b2, b3), bc)
  i = i + 2
end
"#;

/// Locates a `luajit` executable for pre-compiling builtin Lua modules into
/// LuaJIT bytecode (matching upstream Neovim's `COMPILE_LUA` / `gen_char_blob -c`).
/// Returns `None` when disabled via `REOVIM_COMPILE_LUA=0|OFF|false`, on Windows,
/// or when no `luajit` binary is installed in the build environment.
pub fn find_luajit() -> Option<PathBuf> {
    if cfg!(windows) {
        return None;
    }
    if let Some(flag) = env::var_os("REOVIM_COMPILE_LUA") {
        let s = flag.to_string_lossy();
        if s.eq_ignore_ascii_case("0")
            || s.eq_ignore_ascii_case("off")
            || s.eq_ignore_ascii_case("false")
        {
            return None;
        }
    }
    if let Some(explicit) = env::var_os("REOVIM_LUAJIT")
        && !explicit.is_empty()
    {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
    }
    for var in ["PREFIX_PATH", "DEPS_PREFIX", "HOMEBREW_PREFIX"] {
        if let Some(prefix) = env::var_os(var)
            && !prefix.is_empty()
        {
            let candidate = PathBuf::from(prefix).join("bin/luajit");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join("luajit");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    for fallback in ["/opt/homebrew/bin/luajit", "/usr/local/bin/luajit"] {
        let candidate = PathBuf::from(fallback);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Compiles `modules` into NUL-terminated LuaJIT bytecode blobs using `luajit`,
/// preserving chunk names and debug info (`string.dump(..., false)`) in the
/// exact format of `upstream/neovim/src/gen/gen_char_blob.lua -c`.
pub fn compile_lua_modules_with_luajit(
    luajit: &Path,
    modules: &[(String, PathBuf)],
) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut cmd = Command::new(luajit);
    cmd.arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, path) in modules {
        cmd.arg(name).arg(path);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to run {}: {e}", luajit.display()))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(LUAJIT_COMPILE_SCRIPT.as_bytes())
            .map_err(|e| format!("failed to write luajit compile script: {e}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("failed to wait for {}: {e}", luajit.display()))?;
    if !output.status.success() {
        return Err(format!(
            "luajit bytecode compilation failed (status {}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let buf = output.stdout;
    let mut pos = 0usize;
    let mut entries = Vec::with_capacity(modules.len());
    for (name, _) in modules {
        if pos + 4 > buf.len() {
            return Err(format!("truncated bytecode length header for {name}"));
        }
        let len = u32::from_le_bytes(buf[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 4;
        if pos + len > buf.len() {
            return Err(format!("truncated bytecode payload for {name}"));
        }
        let payload = &buf[pos..pos + len];
        pos += len;
        if !payload.starts_with(LUAJIT_BYTECODE_MAGIC) {
            return Err(format!(
                "compiled payload for {name} does not start with LuaJIT bytecode magic"
            ));
        }
        let mut blob = Vec::with_capacity(len + 1);
        blob.extend_from_slice(payload);
        // Match gen_char_blob.lua's trailing NUL byte counted by `sizeof`.
        blob.push(0);
        entries.push((name.clone(), blob));
    }
    if pos != buf.len() {
        return Err(format!(
            "unexpected trailing bytes ({}) in luajit bytecode stream",
            buf.len() - pos
        ));
    }
    Ok(entries)
}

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

/// Loads builtin Lua modules from `runtime_lua_vim` as NUL-terminated blobs.
/// Pre-compiles them into LuaJIT bytecode (preserving chunk names and debug info)
/// when `luajit` is available, falling back to raw Lua source otherwise.
/// Also returns the discovered file paths so `build.rs` can emit `rerun-if-changed`.
pub fn load_builtin_lua_modules(runtime_lua_vim: &Path) -> (Vec<(String, Vec<u8>)>, Vec<PathBuf>) {
    let discovered = discover_builtin_lua_modules(runtime_lua_vim);
    let mut seen = BTreeSet::new();
    let mut watched = Vec::with_capacity(discovered.len() + 1);
    watched.push(runtime_lua_vim.join("_core"));

    for (name, path) in &discovered {
        assert!(
            seen.insert(name.clone()),
            "duplicate builtin Lua module name: {name}"
        );
        watched.push(path.clone());
    }

    if let Some(luajit) = find_luajit() {
        watched.push(luajit.clone());
        let entries =
            compile_lua_modules_with_luajit(&luajit, &discovered).unwrap_or_else(|e| panic!("{e}"));
        return (entries, watched);
    }

    let mut entries = Vec::with_capacity(discovered.len());
    for (name, path) in discovered {
        let mut bytes =
            fs::read(&path).unwrap_or_else(|e| panic!("read Lua module {}: {e}", path.display()));
        // Match gen_char_blob.lua's trailing NUL byte counted by `sizeof`.
        bytes.push(0);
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

/// Discovers hot `$VIMRUNTIME` Lua stdlib & startup files (`filetype.lua`, `plugin/*.lua`,
/// `lua/vim/diagnostic.lua`, `lua/vim/lsp*.lua`, `lua/vim/treesitter*.lua`, `lua/vim/filetype/*.lua`,
/// and core `lua/vim/*.lua` helpers) as `(rel_path, full_path)` sorted by `rel_path`.
#[allow(dead_code)]
pub fn discover_embedded_stdlib_modules(runtime_dir: &Path) -> Vec<(String, PathBuf)> {
    let mut modules: Vec<(String, PathBuf)> = Vec::new();
    let add_file = |modules: &mut Vec<(String, PathBuf)>, rel: &str| {
        let full = runtime_dir.join(rel);
        if full.is_file() {
            modules.push((rel.to_owned(), full));
        }
    };
    let add_dir = |modules: &mut Vec<(String, PathBuf)>, rel_dir: &str| {
        let dir = runtime_dir.join(rel_dir);
        if let Ok(rd) = fs::read_dir(&dir) {
            for entry in rd.filter_map(Result::ok) {
                let p = entry.path();
                if p.is_file()
                    && p.extension().is_some_and(|e| e == "lua")
                    && let Some(fname) = p.file_name().and_then(|s| s.to_str())
                {
                    modules.push((format!("{rel_dir}/{fname}"), p));
                }
            }
        }
    };

    add_file(&mut modules, "filetype.lua");
    add_dir(&mut modules, "plugin");
    for name in [
        "diagnostic.lua",
        "lsp.lua",
        "treesitter.lua",
        "hl.lua",
        "ui.lua",
        "uri.lua",
        "glob.lua",
        "iter.lua",
        "version.lua",
        "snippet.lua",
        "re.lua",
        "provider.lua",
        "net.lua",
        "func.lua",
    ] {
        add_file(&mut modules, &format!("lua/vim/{name}"));
    }
    add_dir(&mut modules, "lua/vim/lsp");
    add_dir(&mut modules, "lua/vim/treesitter");
    add_dir(&mut modules, "lua/vim/filetype");

    modules.sort_by(|a, b| a.0.cmp(&b.0));
    modules.dedup_by(|a, b| a.0 == b.0);
    modules
}

#[allow(dead_code)]
fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

#[allow(dead_code)]
pub type StdlibModuleEntry = (String, usize, u64, Vec<u8>);

/// Pre-compiles hot `$VIMRUNTIME` Lua modules into LuaJIT bytecode blobs along with
/// their exact on-disk source lengths and FNV-1a 64-bit hashes (used at runtime to detect
/// any local disk edit, including same-length edits or unreadable files).
/// Returns an empty list if `luajit` is unavailable.
#[allow(dead_code)]
pub fn load_embedded_stdlib_modules(runtime_dir: &Path) -> (Vec<StdlibModuleEntry>, Vec<PathBuf>) {
    let discovered = discover_embedded_stdlib_modules(runtime_dir);
    let mut watched = Vec::with_capacity(discovered.len() + 5);
    for d in [
        "plugin",
        "lua/vim/lsp",
        "lua/vim/treesitter",
        "lua/vim/filetype",
    ] {
        let p = runtime_dir.join(d);
        if p.is_dir() {
            watched.push(p);
        }
    }
    for (_, path) in &discovered {
        watched.push(path.clone());
    }
    let Some(luajit) = find_luajit() else {
        return (Vec::new(), watched);
    };
    watched.push(luajit.clone());
    let src_meta: Vec<(usize, u64)> = discovered
        .iter()
        .map(|(_, p)| {
            let bytes =
                fs::read(p).unwrap_or_else(|e| panic!("read Lua stdlib {}: {e}", p.display()));
            (bytes.len(), fnv1a_64(&bytes))
        })
        .collect();
    let compile_inputs: Vec<(String, PathBuf)> = discovered
        .iter()
        .map(|(rel, path)| {
            let chunk_key = rel
                .strip_prefix("lua/")
                .unwrap_or(rel)
                .strip_suffix(".lua")
                .unwrap_or(rel)
                .replace('/', ".");
            (chunk_key, path.clone())
        })
        .collect();
    let compiled =
        compile_lua_modules_with_luajit(&luajit, &compile_inputs).unwrap_or_else(|e| panic!("{e}"));
    let entries = discovered
        .into_iter()
        .zip(src_meta)
        .zip(compiled)
        .map(|(((rel, _), (src_len, src_hash)), (_, mut blob))| {
            // Strip the trailing NUL added by compile_lua_modules_with_luajit; luaL_loadbuffer
            // takes an explicit byte length.
            if blob.last() == Some(&0) {
                blob.pop();
            }
            (rel, src_len, src_hash, blob)
        })
        .collect();
    (entries, watched)
}

/// Writes `stdlib_module_{i}.bin` blobs and `embedded_stdlib.rs` into `out_dir`.
#[allow(dead_code)]
pub fn write_embedded_stdlib_rs(out_dir: &Path, entries: &[StdlibModuleEntry]) {
    let mut code = String::new();
    code.push_str(
        "pub(crate) struct EmbeddedStdlibEntry {\n\
         \x20   pub(crate) rel_path: &'static str,\n\
         \x20   pub(crate) src_len: usize,\n\
         \x20   pub(crate) src_hash: u64,\n\
         \x20   pub(crate) bytecode: &'static [u8],\n\
         }\n",
    );
    for (i, (_, _, _, bytes)) in entries.iter().enumerate() {
        let file = out_dir.join(format!("stdlib_module_{i}.bin"));
        fs::write(&file, bytes).expect("write stdlib bytecode blob");
        writeln!(
            code,
            "static STDLIB_MOD_{i}: [u8; {}] = *include_bytes!({:?});",
            bytes.len(),
            file.display().to_string()
        )
        .unwrap();
    }
    code.push_str("pub(crate) static EMBEDDED_STDLIB: &[EmbeddedStdlibEntry] = &[\n");
    for (i, (rel, src_len, src_hash, _)) in entries.iter().enumerate() {
        writeln!(
            code,
            "    EmbeddedStdlibEntry {{ rel_path: {rel:?}, src_len: {src_len}, src_hash: {src_hash}_u64, bytecode: &STDLIB_MOD_{i} }},",
        )
        .unwrap();
    }
    code.push_str("];\n");
    fs::write(out_dir.join("embedded_stdlib.rs"), code).expect("write embedded_stdlib.rs");
}
