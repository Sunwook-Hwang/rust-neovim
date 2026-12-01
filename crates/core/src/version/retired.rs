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
use std::ffi::CString;

const NVIM_VERSION_MAJOR: c_int = 0;
const NVIM_VERSION_MINOR: c_int = 12;
const NVIM_VERSION_PATCH: c_int = 5;

const K_UI_MESSAGES: i32 = 4;
const K_UI_MULTIGRID: i32 = 6;
const HLF_8: usize = 1;
const LOWEST_WIN_ID: i32 = 1000;
const SHM_INTRO: u8 = b'I';

const EXARG_ARG_OFFSET: usize = 0;
const BUF_HANDLE_OFFSET: usize = 0;
const BUF_FNAME_OFFSET: usize = 176;
const WIN_HANDLE_OFFSET: usize = 0;
const WIN_GRID_OFFSET: usize = 10304;
const FRAME_HEIGHT_OFFSET: usize = 12;

use crate::grid::retired::entry_grid_line_start as grid_line_start;
use crate::startup::globals_retired;
use crate::text::strings_retired::reovim_text_gettext;

#[unsafe(no_mangle)]
pub static mut Versions: [*mut u8; 5] = [
    c"8.1".as_ptr().cast_mut().cast(),
    c"8.2".as_ptr().cast_mut().cast(),
    c"9.0".as_ptr().cast_mut().cast(),
    c"9.1".as_ptr().cast_mut().cast(),
    c"9.2".as_ptr().cast_mut().cast(),
];

#[unsafe(no_mangle)]
pub static mut longVersion: *mut u8 = c"NVIM v0.12.5".as_ptr().cast_mut().cast();

#[unsafe(no_mangle)]
pub static mut version_buildtype: *mut u8 = c"Build type: Release".as_ptr().cast_mut().cast();

#[repr(transparent)]
struct IntroLines([*const u8; 18]);
// SAFETY: points only to immutable static C string literals.
unsafe impl Sync for IntroLines {}

/// `rvim <version>` (from build.rs). Display only: `v:version`, `has('nvim')` and the API
/// version stay Neovim's for plugin compatibility.
static RVI_INTRO_VERSION: &[u8] = concat!("rvim ", env!("RVI_VERSION"), "\0").as_bytes();

// rvim intro (`:intro`, empty start): rvim name/version and Steel help entry points; the first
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
    c"Config: init.lua (Lua) or init.scm (Steel)"
        .as_ptr()
        .cast(),
    c"────────────────────────────────────────────"
        .as_ptr()
        .cast(),
    c"type  :help rvim<Enter>     for rvim, Steel "
        .as_ptr()
        .cast(),
    c"type  :help init.scm<Enter> to set up Steel "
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
/// state without running Lua code, so Steel mode's `:version` never enters Lua.
unsafe fn lua_version() -> CString {
    use crate::ffi::luajit::{
        lua_gettop, lua_pushstring, lua_rawget, lua_settop, lua_tolstring, lua_type,
    };
    // SAFETY: the editor owns the global Lua state on this thread; every push is popped by
    // `lua_settop(top)`, and the string is copied before that pop. Raw gets run no
    // metamethods, so a user `__index` on `_G` or `jit` cannot raise through this frame.
    unsafe {
        let state = crate::lua::converter::executor::reovim_lua_get_global(
            crate::host_tables::lua_runtime(),
        );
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
    unsafe {
        let grid = if window_grid {
            let firstwin = *(&raw const globals_retired::firstwin).cast::<*mut c_void>();
            firstwin.cast::<u8>().add(WIN_GRID_OFFSET).cast()
        } else {
            (&raw mut globals_retired::default_gridview).cast()
        };
        grid_line_start(grid, row);
    }
}

unsafe extern "C" fn reovim_intro_special_key() -> i32 {
    unsafe {
        let hl_attr_active = *(&raw const globals_retired::hl_attr_active).cast::<*const i32>();
        *hl_attr_active.add(HLF_8)
    }
}

unsafe extern "C" fn do_intro_line(row: i32, mesg: *const u8, colon: bool, is_logo: bool) {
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
    unsafe {
        super::reovim_has_nvim_version(
            version_str,
            NVIM_VERSION_MAJOR,
            NVIM_VERSION_MINOR,
            NVIM_VERSION_PATCH,
        )
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn min_vim_version() -> c_int {
    super::reovim_min_vim_version()
}

#[unsafe(no_mangle)]
pub extern "C" fn highest_patch() -> c_int {
    super::reovim_highest_patch()
}

pub extern "C" fn has_vim_patch(n: c_int, major_minor_version: c_int) -> bool {
    super::reovim_has_vim_patch(n, major_minor_version)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_version(eap: *mut c_void) {
    unsafe {
        let arg = *eap.cast::<u8>().add(EXARG_ARG_OFFSET).cast::<*const u8>();
        display::reovim_ex_version(arg, K_UI_MESSAGES);
    }
}

pub unsafe extern "C-unwind" fn list_in_columns(
    items: *const *const u8,
    size: c_int,
    current: c_int,
) {
    unsafe {
        display::reovim_list_in_columns(items, size, current);
    }
}

pub unsafe extern "C-unwind" fn list_lua_version() {
    unsafe {
        let version = lua_version();
        display::reovim_list_lua_version(version.as_ptr().cast());
    }
}

pub unsafe extern "C-unwind" fn list_version() {
    unsafe {
        let info = VersionInfo {
            long: longVersion.cast_const(),
            build_type: version_buildtype.cast_const(),
            versions: (&raw const Versions).cast(),
            count: 5,
            cflags: ptr::null(),
            sys_vimrc: c"$VIM/sysinit.vim".as_ptr().cast(),
            vim_dir: *(&raw const globals_retired::default_vim_dir).cast::<*const u8>(),
            runtime_dir: *(&raw const globals_retired::default_vimruntime_dir).cast::<*const u8>(),
            translate: reovim_text_gettext,
        };
        display::reovim_list_version(&info);
    }
}

pub unsafe extern "C" fn may_show_intro() -> bool {
    unsafe {
        let buf = *(&raw const globals_retired::curbuf).cast::<*mut c_void>();
        let win = *(&raw const globals_retired::curwin).cast::<*mut c_void>();
        let p_shm = *(&raw const globals_retired::p_shm).cast::<*const c_char>();
        let fname = *buf.cast::<u8>().add(BUF_FNAME_OFFSET).cast::<*const u8>();
        let buf_handle = *buf.cast::<u8>().add(BUF_HANDLE_OFFSET).cast::<i32>();
        let win_handle = *win.cast::<u8>().add(WIN_HANDLE_OFFSET).cast::<i32>();
        display::reovim_may_show_intro(
            buf,
            !fname.is_null(),
            buf_handle,
            win_handle == LOWEST_WIN_ID,
            win,
            p_shm,
            SHM_INTRO,
        )
    }
}

pub unsafe extern "C-unwind" fn intro_message(colon: bool) {
    unsafe {
        let p_ls = *(&raw const globals_retired::p_ls).cast::<i64>();
        let frame_height = if p_ls > 1 {
            let topframe = *(&raw const globals_retired::topframe).cast::<*mut c_void>();
            *topframe.cast::<u8>().add(FRAME_HEIGHT_OFFSET).cast::<i32>()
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
    unsafe {
        display::reovim_ex_intro();
    }
}
