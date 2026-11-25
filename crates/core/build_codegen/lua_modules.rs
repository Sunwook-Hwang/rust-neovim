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
