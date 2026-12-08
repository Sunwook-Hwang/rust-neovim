#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]
//! Retired `version.c` (`REOVIM_RUST_CORE`): C data globals (`Versions`,
//! `longVersion`, `version_buildtype`) and C entry points (`has_nvim_version`,
//! `min_vim_version`, `highest_patch`, `has_vim_patch`, `ex_version`,
//! `list_in_columns`, `list_lua_version`, `list_version`, `may_show_intro`,
//! `intro_message`, `ex_intro`).

use super::display::{self, IntroInfo, VersionInfo};
use core::{
    ffi::{CStr, c_char, c_int, c_void},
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
use crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_start as grid_line_start;

pub use crate::value::abi_types::{Versions, longVersion};

pub static version_buildtype: SyncCell<*mut u8> =
    SyncCell::new(c"Build type: Release".as_ptr().cast_mut().cast());

/// `rvim <version>` (from build.rs). Display only: `v:version`, `has('nvim')` and the API
/// version stay Neovim's for plugin compatibility.
const RVI_INTRO_VERSION: &CStr = match CStr::from_bytes_until_nul(crate::RVI_VERSION_CSTR) {
    Ok(s) => s,
    Err(_) => c"rvim",
};

// rvim intro (`:intro`, empty start): rvim name/version and help entry points; the first
// three entries are the logo rows (left empty: no Neovim logo).
static INTRO_LINES: [&CStr; 18] = [
    c"",
    c"",
    c"",
    c"",
    RVI_INTRO_VERSION,
    c"────────────────────────────────────────────",
    c"Neovim 0.12 compatible, with a Rust core",
    c"Config: init.lua, as in Neovim",
    c"────────────────────────────────────────────",
    c"type  :help rvim<Enter>     for rvim notes  ",
    c"type  :help nvim<Enter>     if you are new! ",
    c"type  :q<Enter>             to exit         ",
    c"type  :help<Enter>          for help        ",
    c"────────────────────────────────────────────",
    c"type  :help news<Enter>     for v%s.%s notes ",
    c"────────────────────────────────────────────",
    c"Help poor children in Uganda!",
    c"type  :help Kuwasha<Enter>  for information ",
];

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
    let grid = if window_grid {
        crate::value::window::host::firstwin_live()
            .map_or(ptr::null_mut(), |w| w.field_ptr(win::GRIDVIEW))
    } else {
        globals_retired::default_gridview.get().cast()
    };
    // SAFETY: `grid` is either the live `firstwin` gridview or `default_gridview` on the main thread.
    unsafe {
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

fn do_intro_line(row: i32, mesg: &CStr, colon: bool, is_logo: bool) {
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
    let live_ex = unsafe { LiveExarg::from_raw(eap) };
    let empty_args = live_ex.is_some_and(|ex| ex.read_cstr_bytes(exarg::ARGUMENT).is_empty());
    display::reovim_ex_version(empty_args, K_UI_MESSAGES);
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
    let (long, build_type, versions, vim_dir, runtime_dir) = unsafe {
        let ver_ptrs = *Versions.get();
        let versions = [
            CStr::from_ptr(ver_ptrs[0].cast()),
            CStr::from_ptr(ver_ptrs[1].cast()),
            CStr::from_ptr(ver_ptrs[2].cast()),
            CStr::from_ptr(ver_ptrs[3].cast()),
            CStr::from_ptr(ver_ptrs[4].cast()),
        ];
        let vim_ptr = *globals_retired::default_vim_dir
            .get()
            .cast_const()
            .cast::<*const u8>();
        let runtime_ptr = *globals_retired::default_vimruntime_dir
            .get()
            .cast_const()
            .cast::<*const u8>();
        let vim_dir = if vim_ptr.is_null() {
            None
        } else {
            Some(CStr::from_ptr(vim_ptr.cast()))
        };
        let runtime_dir = if runtime_ptr.is_null() {
            None
        } else {
            Some(CStr::from_ptr(runtime_ptr.cast()))
        };
        (
            CStr::from_ptr((*longVersion.get()).cast()),
            CStr::from_ptr((*version_buildtype.get()).cast()),
            versions,
            vim_dir,
            runtime_dir,
        )
    };
    let info = VersionInfo {
        long,
        build_type,
        versions,
        cflags: None,
        sys_vimrc: Some(c"$VIM/sysinit.vim"),
        vim_dir,
        runtime_dir,
    };
    display::reovim_list_version(&info);
}

pub unsafe extern "C" fn may_show_intro() -> bool {
    let live_buf = crate::value::window::host::curbuf_live();
    let live_win = crate::value::window::host::curwin_live();
    let buf_empty = live_buf.is_some_and(crate::value::window::host::is_buffer_empty);
    let single_window = live_win.is_some_and(|w| {
        crate::value::window::host::firstwin_live() == Some(w)
            && w.next().is_none_or(LiveWindow::is_floating)
    });
    let named = live_buf.is_some_and(|b| !b.read(buf::FNAME).is_null());
    let buf_handle = live_buf.map_or(0, LiveBuffer::number);
    let win_handle = live_win.map_or(0, LiveWindow::handle);
    // SAFETY: `p_shm` is a live NUL-terminated option string (or null) on the main thread.
    let shortmess = unsafe {
        let p_shm = *globals_retired::p_shm
            .get()
            .cast_const()
            .cast::<*const c_char>();
        if p_shm.is_null() {
            &[]
        } else {
            CStr::from_ptr(p_shm).to_bytes()
        }
    };
    display::should_show_intro(
        buf_empty,
        named,
        buf_handle,
        win_handle == LOWEST_WIN_ID,
        single_window,
        shortmess,
        SHM_INTRO,
    )
}

pub unsafe extern "C-unwind" fn intro_message(colon: bool) {
    let laststatus = crate::value::window::host::last_status_val();
    let frame_height = if laststatus > 1 {
        crate::value::window::host::topframe_live().map_or(0, LiveFrame::height)
    } else {
        0
    };
    let info = IntroInfo {
        lines: &INTRO_LINES,
        laststatus,
        frame_height,
        major: b"0",
        minor: b"12",
        line: do_intro_line,
    };
    display::reovim_intro_message(colon, &info);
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
