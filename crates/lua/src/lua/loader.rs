//! Native LuaJIT file loader and runtime Lua searcher for Steel's loader controls.

use std::cell::RefCell;
use std::ffi::{CString, c_void};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::ffi::luajit::*;
use crate::script::Object;

const GLOBALS: i32 = -10002;
const REGISTRY: i32 = -10000;
const ORIGINAL: i32 = GLOBALS - 1;
const FUNCTION: i32 = 6;
const STRING: i32 = 4;
const TABLE: i32 = 5;
const MULTRET: i32 = -1;

#[derive(Clone, Copy)]
struct Hooks {
    table: i32,
    searcher: i32,
    original: i32,
    wrapper: i32,
}

struct Installed {
    state: *mut State,
    hooks: Hooks,
    cache: PathBuf,
}

thread_local! {
    static LOADER: RefCell<Option<Installed>> = const { RefCell::new(None) };
}
static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

/// Returns whether the native loader is installed, without starting Lua.
pub fn loader_enabled() -> bool {
    LOADER.with_borrow(Option::is_some)
}

/// Installs or removes the loader on the editor thread.
///
/// # Safety
/// Call only on the editor thread that owns the main Lua state.
pub unsafe fn set_loader_enabled(enable: bool, path: &str) -> bool {
    if !enable {
        let Some(current) = LOADER.with_borrow_mut(Option::take) else {
            return true;
        };
        let mut hooks = current.hooks;
        // SAFETY: the stored state is the editor's Lua state. The protected call
        // owns only a pointer to the stack-local registry references.
        let removed = unsafe { protected(current.state, uninstall, &raw mut hooks) };
        if !removed {
            LOADER.with_borrow_mut(|loader| *loader = Some(current));
        }
        return removed;
    }

    if path.is_empty() {
        return false;
    }
    let Ok(cache) = std::path::absolute(path) else {
        return false;
    };
    if fs::create_dir_all(&cache).is_err() {
        return false;
    }
    if LOADER.with_borrow_mut(|loader| {
        if let Some(loaded) = loader {
            loaded.cache.clone_from(&cache);
            true
        } else {
            false
        }
    }) {
        return true;
    }

    // SAFETY: this starts the main Lua state when Steel deferred startup.
    let state = unsafe { super::converter::executor::retired::get_global_lstate() };
    if state.is_null() {
        return false;
    }
    let mut hooks: Option<Hooks> = None;
    // SAFETY: the protected callback runs synchronously and writes into `hooks`.
    if !unsafe { protected(state, install, &raw mut hooks) } {
        return false;
    }
    let Some(hooks) = hooks else { return false };
    LOADER.with_borrow_mut(|loader| {
        *loader = Some(Installed {
            state,
            hooks,
            cache,
        })
    });
    true
}

unsafe fn protected<T>(
    state: *mut State,
    f: unsafe extern "C-unwind" fn(*mut State) -> i32,
    data: *mut T,
) -> bool {
    // SAFETY: the callback runs synchronously on the live state. Its error is
    // left on the stack by LuaJIT, so balance the stack in both cases.
    unsafe {
        let top = lua_gettop(state);
        let status = lua_cpcall(state, f, data.cast());
        lua_settop(state, top);
        status == 0
    }
}

unsafe extern "C-unwind" fn install(state: *mut State) -> i32 {
    // SAFETY: called by lua_cpcall, with a live Option<Hooks> as its argument.
    unsafe {
        let out = lua_touserdata(state, 1).cast::<Option<Hooks>>();
        lua_getfield(state, GLOBALS, c"package".as_ptr().cast());
        if lua_type(state, -1) != TABLE {
            return 0;
        }
        lua_getfield(state, -1, c"loaders".as_ptr().cast());
        let table = lua_gettop(state);
        if lua_type(state, table) != TABLE {
            return 0;
        }
        lua_getfield(state, GLOBALS, c"loadfile".as_ptr().cast());
        let original = lua_gettop(state);
        if lua_type(state, original) != FUNCTION {
            return 0;
        }

        lua_getfield(state, GLOBALS, c"vim".as_ptr().cast());
        if lua_type(state, -1) != TABLE {
            return 0;
        }
        lua_getfield(state, -1, c"_load_package".as_ptr().cast());
        let runtime = lua_gettop(state);
        let count = lua_objlen(state, table) as i32;
        let mut index = 2.min(count + 1);
        for i in 1..=count {
            lua_rawgeti(state, table, i);
            let same =
                lua_type(state, runtime) == FUNCTION && lua_rawequal(state, -1, runtime) != 0;
            lua_settop(state, -2);
            if same {
                index = i;
                break;
            }
        }

        lua_pushvalue(state, table);
        let table_ref = luaL_ref(state, REGISTRY);
        lua_pushvalue(state, original);
        let original_ref = luaL_ref(state, REGISTRY);
        lua_pushvalue(state, original);
        lua_pushcclosure(state, cached_loadfile, 1);
        let wrapper = luaL_ref(state, REGISTRY);
        lua_pushcclosure(state, cached_searcher, 0);
        let searcher = luaL_ref(state, REGISTRY);

        for i in (index..=count).rev() {
            lua_rawgeti(state, table, i);
            lua_rawseti(state, table, i + 1);
        }
        lua_rawgeti(state, REGISTRY, searcher);
        lua_rawseti(state, table, index);
        lua_rawgeti(state, REGISTRY, wrapper);
        lua_setfield(state, GLOBALS, c"loadfile".as_ptr().cast());
        *out = Some(Hooks {
            table: table_ref,
            original: original_ref,
            searcher,
            wrapper,
        });
    }
    0
}

unsafe extern "C-unwind" fn uninstall(state: *mut State) -> i32 {
    // SAFETY: called by lua_cpcall, with the live Hooks as its argument.
    unsafe {
        let hooks = *lua_touserdata(state, 1).cast::<Hooks>();
        lua_rawgeti(state, REGISTRY, hooks.table);
        let table = lua_gettop(state);
        lua_rawgeti(state, REGISTRY, hooks.searcher);
        let searcher = lua_gettop(state);
        let count = lua_objlen(state, table) as i32;
        for i in 1..=count {
            lua_rawgeti(state, table, i);
            let same = lua_rawequal(state, searcher, -1) != 0;
            lua_settop(state, -2);
            if same {
                for j in i..count {
                    lua_rawgeti(state, table, j + 1);
                    lua_rawseti(state, table, j);
                }
                lua_pushnil(state);
                lua_rawseti(state, table, count);
                break;
            }
        }

        lua_getfield(state, GLOBALS, c"loadfile".as_ptr().cast());
        lua_rawgeti(state, REGISTRY, hooks.wrapper);
        if lua_rawequal(state, -1, -2) != 0 {
            lua_rawgeti(state, REGISTRY, hooks.original);
            lua_setfield(state, GLOBALS, c"loadfile".as_ptr().cast());
        }
        for reference in [hooks.table, hooks.searcher, hooks.original, hooks.wrapper] {
            luaL_unref(state, REGISTRY, reference);
        }
    }
    0
}

fn runtime_file(name: &str) -> Option<String> {
    let base = name.replace('.', "/");
    let file = Object::Str(format!("lua/{base}.lua"));
    let init = Object::Str(format!("lua/{base}/init.lua"));
    let candidates = if base.contains('/') {
        vec![file, init]
    } else {
        vec![init, file]
    };
    let Object::Array(found) = crate::api::native_call::call(
        "nvim__get_runtime",
        &[
            Object::Array(candidates),
            Object::Bool(false),
            Object::Dict(vec![("is_lua".into(), Object::Bool(true))]),
        ],
    )
    .ok()?
    else {
        return None;
    };
    found.into_iter().find_map(|value| match value {
        Object::Str(path) => Some(path),
        _ => None,
    })
}

unsafe extern "C-unwind" fn call_loadfile(state: *mut State) -> i32 {
    // SAFETY: cached_searcher passes a borrowed path to this protected callback.
    unsafe {
        let path = &*lua_touserdata(state, 1).cast::<String>();
        lua_getfield(state, GLOBALS, c"loadfile".as_ptr().cast());
        lua_pushlstring(state, path.as_ptr(), path.len());
        lua_call(state, 1, 2);
    }
    2
}

unsafe extern "C-unwind" fn cached_searcher(state: *mut State) -> i32 {
    // SAFETY: Lua invoked this searcher with its live state. No results let any
    // later plugin, native library, or package.path searcher continue normally.
    unsafe {
        if !loader_enabled() {
            return 0;
        }
        let mut len = 0;
        let name = lua_tolstring(state, 1, &raw mut len);
        if name.is_null() {
            return 0;
        }
        let Ok(name) = str::from_utf8(core::slice::from_raw_parts(name, len)) else {
            return 0;
        };
        lua_pushcclosure(state, call_loadfile, 0);
        let Some(mut path) = runtime_file(name) else {
            return 0;
        };
        lua_pushlightuserdata(state, (&raw mut path).cast());
        let status = lua_pcall(state, 1, 2, 0);
        drop(path);
        if status != 0 || lua_type(state, -2) != FUNCTION {
            return lua_error(state);
        }
        lua_settop(state, -2);
        1
    }
}

struct CacheEntry {
    source: PathBuf,
    file: PathBuf,
    header: Vec<u8>,
    chunk_name: CString,
}

impl CacheEntry {
    fn new(filename: &str) -> Option<Self> {
        let root =
            LOADER.with_borrow(|loader| loader.as_ref().map(|loaded| loaded.cache.clone()))?;
        let source = std::path::absolute(filename).ok()?;
        let chunk_name = CString::new(format!("@{filename}")).ok()?;
        // Both spellings identify a cache entry: relative paths can point to different
        // files, and the original spelling is embedded in the loaded function.
        let key = format!("{source:?}\0{filename:?}\0");
        let mut hash = DefaultHasher::new();
        key.hash(&mut hash);
        let file = root.join(format!("{:016x}.luac", hash.finish()));
        let header = source_stamp(&source, &key)?;
        Some(Self {
            source,
            file,
            header,
            chunk_name,
        })
    }

    fn read(&self) -> Option<Vec<u8>> {
        let mut data = fs::read(&self.file).ok()?;
        if !data.starts_with(&self.header) {
            return None;
        }
        let chunk = data.split_off(self.header.len());
        chunk.starts_with(b"\x1bLJ").then_some(chunk)
    }

    fn write(&self, chunk: &[u8], filename: &str) {
        let key = format!("{:?}\0{filename:?}\0", self.source);
        if source_stamp(&self.source, &key).as_ref() != Some(&self.header) {
            return;
        }
        let serial = NEXT_FILE.fetch_add(1, Ordering::Relaxed);
        let tmp = self
            .file
            .with_extension(format!("{}.{}.tmp", std::process::id(), serial));
        if let Ok(mut file) = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            let saved = file
                .write_all(&self.header)
                .and_then(|()| file.write_all(chunk));
            drop(file);
            if saved.is_err() || fs::rename(&tmp, &self.file).is_err() {
                let _ = fs::remove_file(&tmp);
            }
        }
    }
}

fn source_stamp(path: &Path, key: &str) -> Option<Vec<u8>> {
    let stat = fs::metadata(path).ok()?;
    if !stat.is_file() {
        return None;
    }
    let mut stamp = format!(
        "rvi-luac-1\0{key}{}\0{:?}\0",
        stat.len(),
        stat.modified().ok()?
    );
    #[cfg(unix)]
    {
        use std::fmt::Write as _;
        use std::os::unix::fs::MetadataExt as _;
        let _ = write!(
            stamp,
            "{}:{}:{}:{}\0",
            stat.dev(),
            stat.ino(),
            stat.ctime(),
            stat.ctime_nsec()
        );
    }
    Some(stamp.into_bytes())
}

unsafe extern "C" fn dump_bytes(
    _state: *mut State,
    source: *const c_void,
    len: usize,
    out: *mut c_void,
) -> i32 {
    if len != 0 {
        // SAFETY: Lua supplies a readable chunk and our callback's Vec.
        unsafe {
            (*out.cast::<Vec<u8>>())
                .extend_from_slice(core::slice::from_raw_parts(source.cast(), len));
        }
    }
    0
}

unsafe extern "C-unwind" fn cached_loadfile(state: *mut State) -> i32 {
    // SAFETY: invoked by Lua with the original function in upvalue 1. The original
    // call is protected and its error is rethrown after dropping Rust allocations.
    unsafe {
        let nargs = lua_gettop(state);
        let cache = if lua_type(state, 1) == STRING
            && lua_type(state, 2) <= 0
            && lua_type(state, 3) <= 0
            && lua_iscfunction(state, ORIGINAL) != 0
        {
            let mut len = 0;
            let name = lua_tolstring(state, 1, &raw mut len);
            let bytes = core::slice::from_raw_parts(name, len);
            str::from_utf8(bytes)
                .ok()
                .and_then(|name| CacheEntry::new(name).map(|entry| (entry, name.to_owned())))
        } else {
            None
        };
        if let Some((entry, _)) = &cache
            && let Some(chunk) = entry.read()
        {
            if luaL_loadbuffer(
                state,
                chunk.as_ptr(),
                chunk.len(),
                entry.chunk_name.as_ptr().cast(),
            ) == 0
            {
                return 1;
            }
            lua_settop(state, nargs);
        }

        lua_pushvalue(state, ORIGINAL);
        lua_insert(state, 1);
        if lua_pcall(state, nargs, MULTRET, 0) != 0 {
            drop(cache);
            return lua_error(state);
        }
        let results = lua_gettop(state);
        if let Some((entry, name)) = cache
            && lua_type(state, 1) == FUNCTION
        {
            lua_pushvalue(state, 1);
            let mut bytes: Vec<u8> = Vec::new();
            let status = lua_dump(state, dump_bytes, (&raw mut bytes).cast());
            lua_settop(state, results);
            if status == 0 {
                entry.write(&bytes, &name);
            }
        }
        results
    }
}
