#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]
//! Retired `version.c` (`REOVIM_RUST_CORE`): C data globals (`Versions`,
//! `longVersion`, `version_buildtype`) and C entry points (`has_nvim_version`,
//! `min_vim_version`, `highest_patch`, `has_vim_patch`, `ex_version`,
//! `list_in_columns`, `list_lua_version`, `list_version`, `may_show_intro`,
//! `intro_message`, `ex_intro`).

use super::display::{self, IntroInfo, VersionInfo};
use core::{
    ffi::{c_char, c_int, c_void},
    ptr,
};
use reovim_base::SyncCell;
use reovim_base::typed_refs::{LiveBuffer, LiveExarg, LiveFrame, LiveWindow, buf, exarg, win};
use std::ffi::CString;

const NVIM_VERSION_MAJOR: c_int = 0;
const NVIM_VERSION_MINOR: c_int = 12;
const NVIM_VERSION_PATCH: c_int = 5;

const K_UI_MESSAGES: i32 = 4;
const K_UI_MULTIGRID: i32 = 6;
const HLF_8: usize = 1;
const LOWEST_WIN_ID: i32 = 1000;
const SHM_INTRO: u8 = b'I';

use crate::startup::globals_retired;
use crate::text::strings_retired::reovim_text_gettext;
use crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_start as grid_line_start;

pub use crate::value::abi_types::{Versions, longVersion};

pub static version_buildtype: SyncCell<*mut u8> =
    SyncCell::new(c"Build type: Release".as_ptr().cast_mut().cast());

#[repr(transparent)]
struct IntroLines([*const u8; 18]);
// SAFETY: points only to immutable static C string literals.
unsafe impl Sync for IntroLines {}

/// `rvim <version>` (from build.rs). Display only: `v:version`, `has('nvim')` and the API
/// version stay Neovim's for plugin compatibility.
static RVI_INTRO_VERSION: &[u8] = crate::RVI_VERSION_CSTR;

// rvim intro (`:intro`, empty start): rvim name/version and help entry points; the first
// three entries are the logo rows (left empty: no Neovim logo).
static INTRO_LINES: IntroLines = IntroLines([
    c"".as_ptr().cast(),
    c"".as_ptr().cast(),
    c"".as_ptr().cast(),
    c"".as_ptr().cast(),
    RVI_INTRO_VERSION.as_ptr(),
    c"────────────────────────────────────────────"
        .as_ptr()
        .cast(),
    c"Neovim 0.12 compatible, with a Rust core".as_ptr().cast(),
    c"Config: init.lua, as in Neovim".as_ptr().cast(),
    c"────────────────────────────────────────────"
        .as_ptr()
        .cast(),
    c"type  :help rvim<Enter>     for rvim notes  "
        .as_ptr()
        .cast(),
    c"type  :help nvim<Enter>     if you are new! "
        .as_ptr()
        .cast(),
    c"type  :q<Enter>             to exit         "
        .as_ptr()
        .cast(),
    c"type  :help<Enter>          for help        "
        .as_ptr()
        .cast(),
    c"────────────────────────────────────────────"
        .as_ptr()
        .cast(),
    c"type  :help news<Enter>     for v%s.%s notes "
        .as_ptr()
        .cast(),
    c"────────────────────────────────────────────"
        .as_ptr()
        .cast(),
    c"Help poor children in Uganda!".as_ptr().cast(),
    c"type  :help Kuwasha<Enter>  for information "
        .as_ptr()
        .cast(),
]);

/// `LUA_GLOBALSINDEX` and `LUA_TTABLE`/`LUA_TSTRING` (lua.h).
const LUA_GLOBALSINDEX: i32 = -10002;
const LUA_TTABLE: i32 = 5;
const LUA_TSTRING: i32 = 4;

/// `(jit and jit.version) and jit.version or _VERSION`, read as fields of the editor's Lua
/// state without running Lua code.
unsafe fn lua_version() -> CString {
    use crate::ffi::luajit::{
        lua_gettop, lua_pushstring, lua_rawget, lua_settop, lua_tolstring, lua_type,
    };
    // SAFETY: the editor owns the global Lua state on this thread; every push is popped by
    // `lua_settop(top)`, and the string is copied before that pop. Raw gets run no
    // metamethods, so a user `__index` on `_G` or `jit` cannot raise through this frame.
    unsafe {
        let state = crate::upcalls::reovim_lua_get_global();
        if state.is_null() {
            return CString::default();
        }
        let top = lua_gettop(state);
        lua_pushstring(state, c"jit".as_ptr().cast());
        lua_rawget(state, LUA_GLOBALSINDEX);
        let mut found = false;
        if lua_type(state, -1) == LUA_TTABLE {
            lua_pushstring(state, c"version".as_ptr().cast());
            lua_rawget(state, -2);
            found = lua_type(state, -1) == LUA_TSTRING;
        }
        if !found {
            lua_pushstring(state, c"_VERSION".as_ptr().cast());
            lua_rawget(state, LUA_GLOBALSINDEX);
        }
        let mut len = 0;
        let text = if lua_type(state, -1) == LUA_TSTRING {
            lua_tolstring(state, -1, &mut len)
        } else {
            core::ptr::null()
        };
        let version = if text.is_null() {
            CString::default()
        } else {
            CString::new(core::slice::from_raw_parts(text, len)).unwrap_or_default()
        };
        lua_settop(state, top);
        version
    }
}

unsafe extern "C" fn reovim_intro_grid_start(window_grid: bool, row: i32) {
    // SAFETY: `firstwin` or `default_gridview` is a live main-thread grid for `grid_line_start`.
    unsafe {
        let grid = if window_grid {
            let firstwin = *globals_retired::firstwin
                .get()
                .cast_const()
                .cast::<*mut c_void>();
            LiveWindow::from_raw(firstwin)
                .map_or(ptr::null_mut(), |w| w.field_ptr(win::GRIDVIEW))
        } else {
            globals_retired::default_gridview.get().cast()
        };
        grid_line_start(grid.cast(), row);
    }
}

unsafe extern "C" fn reovim_intro_special_key() -> i32 {
    // SAFETY: `hl_attr_active` points to the live highlight attribute table on the main thread.
    unsafe {
        let hl_attr_active = *globals_retired::hl_attr_active
            .get()
            .cast_const()
            .cast::<*const i32>();
        core::slice::from_raw_parts(hl_attr_active, HLF_8 + 1)[HLF_8]
    }
}

unsafe extern "C" fn do_intro_line(row: i32, mesg: *const u8, colon: bool, is_logo: bool) {
    // SAFETY: Caller supplies a live screen grid and NUL-terminated `mesg`.
    unsafe {
        display::reovim_do_intro_line(
            row,
            mesg,
            colon,
            is_logo,
            K_UI_MULTIGRID,
            reovim_intro_grid_start,
            reovim_intro_special_key,
        );
    }
}

pub unsafe extern "C" fn has_nvim_version(version_str: *const c_char) -> bool {
    // SAFETY: Caller guarantees `version_str` is a valid NUL-terminated C string.
    unsafe {
        super::reovim_has_nvim_version(
            version_str,
            NVIM_VERSION_MAJOR,
            NVIM_VERSION_MINOR,
            NVIM_VERSION_PATCH,
        )
    }
}

pub extern "C" fn min_vim_version() -> c_int {
    super::reovim_min_vim_version()
}

pub extern "C" fn highest_patch() -> c_int {
    super::reovim_highest_patch()
}

pub extern "C" fn has_vim_patch(n: c_int, major_minor_version: c_int) -> bool {
    super::reovim_has_vim_patch(n, major_minor_version)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_version(eap: *mut c_void) {
    // SAFETY: Caller guarantees `eap` points to a valid `exarg_T` on the main thread.
    unsafe {
        let arg = LiveExarg::from_raw(eap)
            .map_or(ptr::null(), |ex| ex.read(exarg::ARGUMENT).cast_const());
        display::reovim_ex_version(arg, K_UI_MESSAGES);
    }
}

pub use display::reovim_list_in_columns as list_in_columns;

pub unsafe extern "C-unwind" fn list_lua_version() {
    // SAFETY: `lua_version()` reads the main-thread Lua state and returns an owned NUL-terminated `CString`.
    unsafe {
        let version = lua_version();
        crate::message::reovim_msg_puts(version.as_ptr().cast());
    }
}

pub unsafe extern "C-unwind" fn list_version() {
    // SAFETY: Version strings and default path globals remain live static C strings on the main thread.
    unsafe {
        let info = VersionInfo {
            long: (*longVersion.get()).cast_const(),
            build_type: (*version_buildtype.get()).cast_const(),
            versions: Versions.get().cast_const().cast(),
            count: 5,
            cflags: ptr::null(),
            sys_vimrc: c"$VIM/sysinit.vim".as_ptr().cast(),
            vim_dir: *globals_retired::default_vim_dir
                .get()
                .cast_const()
                .cast::<*const u8>(),
            runtime_dir: *globals_retired::default_vimruntime_dir
                .get()
                .cast_const()
                .cast::<*const u8>(),
            translate: reovim_text_gettext,
        };
        display::reovim_list_version(&info);
    }
}

pub unsafe extern "C" fn may_show_intro() -> bool {
    // SAFETY: `curbuf`, `curwin`, and `p_shm` are live editor globals on the main thread.
    let (live_buf, live_win, buf_empty, one_win, shortmess) = unsafe {
        let buf = *globals_retired::curbuf
            .get()
            .cast_const()
            .cast::<*mut c_void>();
        let win = *globals_retired::curwin
            .get()
            .cast_const()
            .cast::<*mut c_void>();
        let p_shm = *globals_retired::p_shm
            .get()
            .cast_const()
            .cast::<*const c_char>();
        let shortmess = if p_shm.is_null() {
            &[]
        } else {
            core::ffi::CStr::from_ptr(p_shm).to_bytes()
        };
        (
            LiveBuffer::from_raw(buf),
            LiveWindow::from_raw(win),
            crate::storage::buffer::is_empty(buf),
            crate::value::window::one_window_native(win, ptr::null_mut()),
            shortmess,
        )
    };
    let named = live_buf.is_some_and(|b| !b.read(buf::FNAME).is_null());
    let buf_handle = live_buf.map_or(0, LiveBuffer::number);
    let win_handle = live_win.map_or(0, LiveWindow::handle);
    display::should_show_intro(
        buf_empty,
        named,
        buf_handle,
        win_handle == LOWEST_WIN_ID,
        one_win,
        shortmess,
        SHM_INTRO,
    )
}

pub unsafe extern "C-unwind" fn intro_message(colon: bool) {
    // SAFETY: `p_ls` and `topframe` are live main-thread globals; `info` pointers are static.
    unsafe {
        let p_ls = *globals_retired::p_ls.get().cast_const().cast::<i64>();
        let frame_height = if p_ls > 1 {
            let topframe = *globals_retired::topframe
                .get()
                .cast_const()
                .cast::<*mut c_void>();
            LiveFrame::from_raw(topframe).map_or(0, LiveFrame::height)
        } else {
            0
        };
        let info = IntroInfo {
            lines: INTRO_LINES.0.as_ptr(),
            count: INTRO_LINES.0.len(),
            laststatus: p_ls,
            frame_height,
            major: c"0".as_ptr().cast(),
            minor: c"12".as_ptr().cast(),
            translate: reovim_text_gettext,
            line: do_intro_line,
        };
        display::reovim_intro_message(colon, &info);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_intro(_eap: *mut c_void) {
    // SAFETY: Screen clear, intro display, and input upcalls run on the initialized editor main thread.
    unsafe {
        crate::upcalls_l6_screen::reovim_upcall_l6s_clear();
        intro_message(true);
        crate::upcalls_l5_input::reovim_upcall_l5i_buf_plain_vgetc();
    }
}
