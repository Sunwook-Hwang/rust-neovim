//! Retired `highlight_group.c` (`REOVIM_RUST_CORE`): all 31 non-static C entry points,
//! `color_name_table`, `highlight_arena`, `highlight_unames`, `highlight_init_cmdline`,
//! `reovim_highlight_group_host`, `reovim_highlight_group_boundary_host`, and the file-scope
//! statics and static callbacks previously owned by `highlight_group.c`.
#![allow(non_upper_case_globals, non_snake_case)]

use super::{
    ColorName, GroupHost,
    boundary::{
        reovim_group_get_highlight_name, reovim_group_highlight_exists,
        reovim_group_highlight_group_name, reovim_group_highlight_link_id,
        reovim_group_highlight_num_groups, reovim_group_syn_get_final_id, reovim_group_syn_id2attr,
        reovim_group_syn_id2name, reovim_group_syn_init_cmdline_highlight,
        reovim_group_syn_name2attr, reovim_group_syn_name2id,
    },
    reovim_coloridx_to_name, reovim_do_highlight, reovim_get_highlight_name_ext,
    reovim_highlight_attr_set_all, reovim_highlight_changed, reovim_highlight_color,
    reovim_highlight_has_attr, reovim_init_highlight, reovim_load_colors, reovim_name_to_color,
    reovim_name_to_ctermcolor, reovim_ns_get_hl_defs, reovim_restore_cterm_colors,
    reovim_set_context_in_highlight_cmd, reovim_set_hl_group, reovim_syn_check_group,
    reovim_syn_list_header, reovim_syn_name2id_len, reovim_syn_ns_get_final_id,
    reovim_syn_ns_id2attr,
};
use crate::upcalls_l6_api::{
    reovim_upcall_l6a_reovim_api_direct_arena_dict as reovim_api_direct_arena_dict,
    reovim_upcall_l6a_reovim_api_indirect_reovim_highlight_id_error as reovim_api_indirect_reovim_highlight_id_error,
};
use crate::{
    allocation::Arena,
    autocmd::apply_autocmds,
    decoration::{ApiDict, ApiError, ApiString},
    garray::{ArrayHost, GArray},
    highlight::HlAttrs,
    script::api_object::UiArena,
    startup::globals_retired,
    upcalls_l4_eval::reovim_upcall_l4e_source_runtime_vim_lua as c_source_runtime_vim_lua,
    upcalls_l6_ui::reovim_upcall_l6u_c_hl_group_set as ui_call_hl_group_set,
    value::abi_types::exestack,
    value::{abi_types::ScriptContext, window::eval_retired::REOVIM_WINDOW_HOST},
};
use core::{
    cell::{Cell, RefCell, UnsafeCell},
    ffi::{CStr, c_long, c_void},
    ptr, slice,
};
use std::collections::HashMap;

pub(super) use crate::os_time::entry_os_delay as os_delay;

use crate::ffi::libc_ext::atoi;
use crate::foundations::garray_retired::reovim_array_host;

pub(crate) use crate::ffi::libc_ext::strcasecmp;
use crate::ffi::libc_ext::strncasecmp;

// Verified offsets and constants (from C build headers).
use crate::options::ids::K_OPT_BACKGROUND;
const EVENT_COLORSCHEME: i32 = 32;
const EVENT_COLORSCHEMEPRE: i32 = 33;
const DIP_START: i32 = 8;
const DIP_OPT: i32 = 16;

const HL_INVERSE: i32 = 1;
const HL_BOLD: i32 = 2;
const HL_ITALIC: i32 = 4;
const HL_UNDERLINE: i32 = 8;
const HL_UNDERCURL: i32 = 16;
const HL_UNDERDOUBLE: i32 = 24;
const HL_UNDERDOTTED: i32 = 32;
const HL_UNDERDASHED: i32 = 40;
const HL_STANDOUT: i32 = 64;
const HL_STRIKETHROUGH: i32 = 128;
const HL_ALTFONT: i32 = 256;
const HL_DIM: i32 = 512;
const HL_NOCOMBINE: i32 = 1024;
const HL_BLINK: i32 = 32768;
const HL_CONCEALED: i32 = 65536;
const HL_OVERLINE: i32 = 131072;

const HLF_D: i32 = 5;
const HLF_S: i32 = 19;
const HLF_SNC: i32 = 20;
const HLF_INACTIVE: i32 = 60;
const HLF_MSG: i32 = 63;
const HLF_COUNT: i32 = 76;

const EXPAND_NOTHING: i32 = 0;
const EXPAND_HIGHLIGHT: i32 = 13;
const HLATTRS_DICT_SIZE: usize = 24;

const BUF_FNAME: usize = 176;
const SCTX_SID: usize = 0;
const SCTX_LNUM: usize = 8;
const XP_PATTERN: usize = 0;
const XP_CONTEXT: usize = 8;
const WIN_NS_HL_ACTIVE: usize = 32;
const MSG_GRID_BLENDING: usize = 58;
const ESTACK_SIZE: usize = 32;
const ESTACK_LNUM: usize = 0;
const ESTACK_NAME: usize = 8;

#[repr(transparent)]
pub struct SyncConstPtr(*const u8);
// SAFETY: points to immutable static C string literals.
unsafe impl Sync for SyncConstPtr {}

// SAFETY: `ColorName` only holds immutable static C string pointers and RGB integers.
unsafe impl Sync for ColorName {}

const fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

// Thread-local highlight-group state previously held in `static mut` globals.

thread_local! {
    static HIGHLIGHT_ARENA: UnsafeCell<Arena> = const {
        UnsafeCell::new(Arena {
            block: ptr::null_mut(),
            position: 0,
            size: 0,
        })
    };
    static HIGHLIGHT_UNAMES: RefCell<HashMap<Box<[u8]>, i32>> = RefCell::new(HashMap::new());
    static HIGHLIGHT_GA: UnsafeCell<GArray> = const {
        UnsafeCell::new(GArray {
            len: 0,
            maxlen: 0,
            itemsize: 0,
            growsize: 0,
            data: ptr::null_mut(),
        })
    };
    static COLOR_SCRATCH: UnsafeCell<[u8; 20]> = const { UnsafeCell::new([0; 20]) };
    static HAD_BOTH: Cell<bool> = const { Cell::new(false) };
    static LOADING_COLORS: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn highlight_arena_ptr() -> *mut Arena {
    HIGHLIGHT_ARENA.with(UnsafeCell::get)
}

pub(super) fn highlight_ga_ptr() -> *mut GArray {
    HIGHLIGHT_GA.with(UnsafeCell::get)
}

pub(super) fn clear_highlight_unames() {
    HIGHLIGHT_UNAMES.with(|map| {
        let mut map = map.borrow_mut();
        map.clear();
        map.shrink_to_fit();
    });
}

fn color_scratch_ptr() -> *mut u8 {
    COLOR_SCRATCH.with(|buf| buf.get().cast::<u8>())
}

pub static color_name_table: [ColorName; 708] = [
    ColorName {
        name: s(c"AliceBlue"),
        color: 0xf0f8ff,
    },
    ColorName {
        name: s(c"AntiqueWhite"),
        color: 0xfaebd7,
    },
    ColorName {
        name: s(c"AntiqueWhite1"),
        color: 0xffefdb,
    },
    ColorName {
        name: s(c"AntiqueWhite2"),
        color: 0xeedfcc,
    },
    ColorName {
        name: s(c"AntiqueWhite3"),
        color: 0xcdc0b0,
    },
    ColorName {
        name: s(c"AntiqueWhite4"),
        color: 0x8b8378,
    },
    ColorName {
        name: s(c"Aqua"),
        color: 0x00ffff,
    },
    ColorName {
        name: s(c"Aquamarine"),
        color: 0x7fffd4,
    },
    ColorName {
        name: s(c"Aquamarine1"),
        color: 0x7fffd4,
    },
    ColorName {
        name: s(c"Aquamarine2"),
        color: 0x76eec6,
    },
    ColorName {
        name: s(c"Aquamarine3"),
        color: 0x66cdaa,
    },
    ColorName {
        name: s(c"Aquamarine4"),
        color: 0x458b74,
    },
    ColorName {
        name: s(c"Azure"),
        color: 0xf0ffff,
    },
    ColorName {
        name: s(c"Azure1"),
        color: 0xf0ffff,
    },
    ColorName {
        name: s(c"Azure2"),
        color: 0xe0eeee,
    },
    ColorName {
        name: s(c"Azure3"),
        color: 0xc1cdcd,
    },
    ColorName {
        name: s(c"Azure4"),
        color: 0x838b8b,
    },
    ColorName {
        name: s(c"Beige"),
        color: 0xf5f5dc,
    },
    ColorName {
        name: s(c"Bisque"),
        color: 0xffe4c4,
    },
    ColorName {
        name: s(c"Bisque1"),
        color: 0xffe4c4,
    },
    ColorName {
        name: s(c"Bisque2"),
        color: 0xeed5b7,
    },
    ColorName {
        name: s(c"Bisque3"),
        color: 0xcdb79e,
    },
    ColorName {
        name: s(c"Bisque4"),
        color: 0x8b7d6b,
    },
    ColorName {
        name: s(c"Black"),
        color: 0x000000,
    },
    ColorName {
        name: s(c"BlanchedAlmond"),
        color: 0xffebcd,
    },
    ColorName {
        name: s(c"Blue"),
        color: 0x0000ff,
    },
    ColorName {
        name: s(c"Blue1"),
        color: 0x0000ff,
    },
    ColorName {
        name: s(c"Blue2"),
        color: 0x0000ee,
    },
    ColorName {
        name: s(c"Blue3"),
        color: 0x0000cd,
    },
    ColorName {
        name: s(c"Blue4"),
        color: 0x00008b,
    },
    ColorName {
        name: s(c"BlueViolet"),
        color: 0x8a2be2,
    },
    ColorName {
        name: s(c"Brown"),
        color: 0xa52a2a,
    },
    ColorName {
        name: s(c"Brown1"),
        color: 0xff4040,
    },
    ColorName {
        name: s(c"Brown2"),
        color: 0xee3b3b,
    },
    ColorName {
        name: s(c"Brown3"),
        color: 0xcd3333,
    },
    ColorName {
        name: s(c"Brown4"),
        color: 0x8b2323,
    },
    ColorName {
        name: s(c"BurlyWood"),
        color: 0xdeb887,
    },
    ColorName {
        name: s(c"Burlywood1"),
        color: 0xffd39b,
    },
    ColorName {
        name: s(c"Burlywood2"),
        color: 0xeec591,
    },
    ColorName {
        name: s(c"Burlywood3"),
        color: 0xcdaa7d,
    },
    ColorName {
        name: s(c"Burlywood4"),
        color: 0x8b7355,
    },
    ColorName {
        name: s(c"CadetBlue"),
        color: 0x5f9ea0,
    },
    ColorName {
        name: s(c"CadetBlue1"),
        color: 0x98f5ff,
    },
    ColorName {
        name: s(c"CadetBlue2"),
        color: 0x8ee5ee,
    },
    ColorName {
        name: s(c"CadetBlue3"),
        color: 0x7ac5cd,
    },
    ColorName {
        name: s(c"CadetBlue4"),
        color: 0x53868b,
    },
    ColorName {
        name: s(c"ChartReuse"),
        color: 0x7fff00,
    },
    ColorName {
        name: s(c"Chartreuse1"),
        color: 0x7fff00,
    },
    ColorName {
        name: s(c"Chartreuse2"),
        color: 0x76ee00,
    },
    ColorName {
        name: s(c"Chartreuse3"),
        color: 0x66cd00,
    },
    ColorName {
        name: s(c"Chartreuse4"),
        color: 0x458b00,
    },
    ColorName {
        name: s(c"Chocolate"),
        color: 0xd2691e,
    },
    ColorName {
        name: s(c"Chocolate1"),
        color: 0xff7f24,
    },
    ColorName {
        name: s(c"Chocolate2"),
        color: 0xee7621,
    },
    ColorName {
        name: s(c"Chocolate3"),
        color: 0xcd661d,
    },
    ColorName {
        name: s(c"Chocolate4"),
        color: 0x8b4513,
    },
    ColorName {
        name: s(c"Coral"),
        color: 0xff7f50,
    },
    ColorName {
        name: s(c"Coral1"),
        color: 0xff7256,
    },
    ColorName {
        name: s(c"Coral2"),
        color: 0xee6a50,
    },
    ColorName {
        name: s(c"Coral3"),
        color: 0xcd5b45,
    },
    ColorName {
        name: s(c"Coral4"),
        color: 0x8b3e2f,
    },
    ColorName {
        name: s(c"CornFlowerBlue"),
        color: 0x6495ed,
    },
    ColorName {
        name: s(c"Cornsilk"),
        color: 0xfff8dc,
    },
    ColorName {
        name: s(c"Cornsilk1"),
        color: 0xfff8dc,
    },
    ColorName {
        name: s(c"Cornsilk2"),
        color: 0xeee8cd,
    },
    ColorName {
        name: s(c"Cornsilk3"),
        color: 0xcdc8b1,
    },
    ColorName {
        name: s(c"Cornsilk4"),
        color: 0x8b8878,
    },
    ColorName {
        name: s(c"Crimson"),
        color: 0xdc143c,
    },
    ColorName {
        name: s(c"Cyan"),
        color: 0x00ffff,
    },
    ColorName {
        name: s(c"Cyan1"),
        color: 0x00ffff,
    },
    ColorName {
        name: s(c"Cyan2"),
        color: 0x00eeee,
    },
    ColorName {
        name: s(c"Cyan3"),
        color: 0x00cdcd,
    },
    ColorName {
        name: s(c"Cyan4"),
        color: 0x008b8b,
    },
    ColorName {
        name: s(c"DarkBlue"),
        color: 0x00008b,
    },
    ColorName {
        name: s(c"DarkCyan"),
        color: 0x008b8b,
    },
    ColorName {
        name: s(c"DarkGoldenrod"),
        color: 0xb8860b,
    },
    ColorName {
        name: s(c"DarkGoldenrod1"),
        color: 0xffb90f,
    },
    ColorName {
        name: s(c"DarkGoldenrod2"),
        color: 0xeead0e,
    },
    ColorName {
        name: s(c"DarkGoldenrod3"),
        color: 0xcd950c,
    },
    ColorName {
        name: s(c"DarkGoldenrod4"),
        color: 0x8b6508,
    },
    ColorName {
        name: s(c"DarkGray"),
        color: 0xa9a9a9,
    },
    ColorName {
        name: s(c"DarkGreen"),
        color: 0x006400,
    },
    ColorName {
        name: s(c"DarkGrey"),
        color: 0xa9a9a9,
    },
    ColorName {
        name: s(c"DarkKhaki"),
        color: 0xbdb76b,
    },
    ColorName {
        name: s(c"DarkMagenta"),
        color: 0x8b008b,
    },
    ColorName {
        name: s(c"DarkOliveGreen"),
        color: 0x556b2f,
    },
    ColorName {
        name: s(c"DarkOliveGreen1"),
        color: 0xcaff70,
    },
    ColorName {
        name: s(c"DarkOliveGreen2"),
        color: 0xbcee68,
    },
    ColorName {
        name: s(c"DarkOliveGreen3"),
        color: 0xa2cd5a,
    },
    ColorName {
        name: s(c"DarkOliveGreen4"),
        color: 0x6e8b3d,
    },
    ColorName {
        name: s(c"DarkOrange"),
        color: 0xff8c00,
    },
    ColorName {
        name: s(c"DarkOrange1"),
        color: 0xff7f00,
    },
    ColorName {
        name: s(c"DarkOrange2"),
        color: 0xee7600,
    },
    ColorName {
        name: s(c"DarkOrange3"),
        color: 0xcd6600,
    },
    ColorName {
        name: s(c"DarkOrange4"),
        color: 0x8b4500,
    },
    ColorName {
        name: s(c"DarkOrchid"),
        color: 0x9932cc,
    },
    ColorName {
        name: s(c"DarkOrchid1"),
        color: 0xbf3eff,
    },
    ColorName {
        name: s(c"DarkOrchid2"),
        color: 0xb23aee,
    },
    ColorName {
        name: s(c"DarkOrchid3"),
        color: 0x9a32cd,
    },
    ColorName {
        name: s(c"DarkOrchid4"),
        color: 0x68228b,
    },
    ColorName {
        name: s(c"DarkRed"),
        color: 0x8b0000,
    },
    ColorName {
        name: s(c"DarkSalmon"),
        color: 0xe9967a,
    },
    ColorName {
        name: s(c"DarkSeaGreen"),
        color: 0x8fbc8f,
    },
    ColorName {
        name: s(c"DarkSeaGreen1"),
        color: 0xc1ffc1,
    },
    ColorName {
        name: s(c"DarkSeaGreen2"),
        color: 0xb4eeb4,
    },
    ColorName {
        name: s(c"DarkSeaGreen3"),
        color: 0x9bcd9b,
    },
    ColorName {
        name: s(c"DarkSeaGreen4"),
        color: 0x698b69,
    },
    ColorName {
        name: s(c"DarkSlateBlue"),
        color: 0x483d8b,
    },
    ColorName {
        name: s(c"DarkSlateGray"),
        color: 0x2f4f4f,
    },
    ColorName {
        name: s(c"DarkSlateGray1"),
        color: 0x97ffff,
    },
    ColorName {
        name: s(c"DarkSlateGray2"),
        color: 0x8deeee,
    },
    ColorName {
        name: s(c"DarkSlateGray3"),
        color: 0x79cdcd,
    },
    ColorName {
        name: s(c"DarkSlateGray4"),
        color: 0x528b8b,
    },
    ColorName {
        name: s(c"DarkSlateGrey"),
        color: 0x2f4f4f,
    },
    ColorName {
        name: s(c"DarkTurquoise"),
        color: 0x00ced1,
    },
    ColorName {
        name: s(c"DarkViolet"),
        color: 0x9400d3,
    },
    ColorName {
        name: s(c"DarkYellow"),
        color: 0xbbbb00,
    },
    ColorName {
        name: s(c"DeepPink"),
        color: 0xff1493,
    },
    ColorName {
        name: s(c"DeepPink1"),
        color: 0xff1493,
    },
    ColorName {
        name: s(c"DeepPink2"),
        color: 0xee1289,
    },
    ColorName {
        name: s(c"DeepPink3"),
        color: 0xcd1076,
    },
    ColorName {
        name: s(c"DeepPink4"),
        color: 0x8b0a50,
    },
    ColorName {
        name: s(c"DeepSkyBlue"),
        color: 0x00bfff,
    },
    ColorName {
        name: s(c"DeepSkyBlue1"),
        color: 0x00bfff,
    },
    ColorName {
        name: s(c"DeepSkyBlue2"),
        color: 0x00b2ee,
    },
    ColorName {
        name: s(c"DeepSkyBlue3"),
        color: 0x009acd,
    },
    ColorName {
        name: s(c"DeepSkyBlue4"),
        color: 0x00688b,
    },
    ColorName {
        name: s(c"DimGray"),
        color: 0x696969,
    },
    ColorName {
        name: s(c"DimGrey"),
        color: 0x696969,
    },
    ColorName {
        name: s(c"DodgerBlue"),
        color: 0x1e90ff,
    },
    ColorName {
        name: s(c"DodgerBlue1"),
        color: 0x1e90ff,
    },
    ColorName {
        name: s(c"DodgerBlue2"),
        color: 0x1c86ee,
    },
    ColorName {
        name: s(c"DodgerBlue3"),
        color: 0x1874cd,
    },
    ColorName {
        name: s(c"DodgerBlue4"),
        color: 0x104e8b,
    },
    ColorName {
        name: s(c"Firebrick"),
        color: 0xb22222,
    },
    ColorName {
        name: s(c"Firebrick1"),
        color: 0xff3030,
    },
    ColorName {
        name: s(c"Firebrick2"),
        color: 0xee2c2c,
    },
    ColorName {
        name: s(c"Firebrick3"),
        color: 0xcd2626,
    },
    ColorName {
        name: s(c"Firebrick4"),
        color: 0x8b1a1a,
    },
    ColorName {
        name: s(c"FloralWhite"),
        color: 0xfffaf0,
    },
    ColorName {
        name: s(c"ForestGreen"),
        color: 0x228b22,
    },
    ColorName {
        name: s(c"Fuchsia"),
        color: 0xff00ff,
    },
    ColorName {
        name: s(c"Gainsboro"),
        color: 0xdcdcdc,
    },
    ColorName {
        name: s(c"GhostWhite"),
        color: 0xf8f8ff,
    },
    ColorName {
        name: s(c"Gold"),
        color: 0xffd700,
    },
    ColorName {
        name: s(c"Gold1"),
        color: 0xffd700,
    },
    ColorName {
        name: s(c"Gold2"),
        color: 0xeec900,
    },
    ColorName {
        name: s(c"Gold3"),
        color: 0xcdad00,
    },
    ColorName {
        name: s(c"Gold4"),
        color: 0x8b7500,
    },
    ColorName {
        name: s(c"Goldenrod"),
        color: 0xdaa520,
    },
    ColorName {
        name: s(c"Goldenrod1"),
        color: 0xffc125,
    },
    ColorName {
        name: s(c"Goldenrod2"),
        color: 0xeeb422,
    },
    ColorName {
        name: s(c"Goldenrod3"),
        color: 0xcd9b1d,
    },
    ColorName {
        name: s(c"Goldenrod4"),
        color: 0x8b6914,
    },
    ColorName {
        name: s(c"Gray"),
        color: 0x808080,
    },
    ColorName {
        name: s(c"Gray0"),
        color: 0x000000,
    },
    ColorName {
        name: s(c"Gray1"),
        color: 0x030303,
    },
    ColorName {
        name: s(c"Gray10"),
        color: 0x1a1a1a,
    },
    ColorName {
        name: s(c"Gray100"),
        color: 0xffffff,
    },
    ColorName {
        name: s(c"Gray11"),
        color: 0x1c1c1c,
    },
    ColorName {
        name: s(c"Gray12"),
        color: 0x1f1f1f,
    },
    ColorName {
        name: s(c"Gray13"),
        color: 0x212121,
    },
    ColorName {
        name: s(c"Gray14"),
        color: 0x242424,
    },
    ColorName {
        name: s(c"Gray15"),
        color: 0x262626,
    },
    ColorName {
        name: s(c"Gray16"),
        color: 0x292929,
    },
    ColorName {
        name: s(c"Gray17"),
        color: 0x2b2b2b,
    },
    ColorName {
        name: s(c"Gray18"),
        color: 0x2e2e2e,
    },
    ColorName {
        name: s(c"Gray19"),
        color: 0x303030,
    },
    ColorName {
        name: s(c"Gray2"),
        color: 0x050505,
    },
    ColorName {
        name: s(c"Gray20"),
        color: 0x333333,
    },
    ColorName {
        name: s(c"Gray21"),
        color: 0x363636,
    },
    ColorName {
        name: s(c"Gray22"),
        color: 0x383838,
    },
    ColorName {
        name: s(c"Gray23"),
        color: 0x3b3b3b,
    },
    ColorName {
        name: s(c"Gray24"),
        color: 0x3d3d3d,
    },
    ColorName {
        name: s(c"Gray25"),
        color: 0x404040,
    },
    ColorName {
        name: s(c"Gray26"),
        color: 0x424242,
    },
    ColorName {
        name: s(c"Gray27"),
        color: 0x454545,
    },
    ColorName {
        name: s(c"Gray28"),
        color: 0x474747,
    },
    ColorName {
        name: s(c"Gray29"),
        color: 0x4a4a4a,
    },
    ColorName {
        name: s(c"Gray3"),
        color: 0x080808,
    },
    ColorName {
        name: s(c"Gray30"),
        color: 0x4d4d4d,
    },
    ColorName {
        name: s(c"Gray31"),
        color: 0x4f4f4f,
    },
    ColorName {
        name: s(c"Gray32"),
        color: 0x525252,
    },
    ColorName {
        name: s(c"Gray33"),
        color: 0x545454,
    },
    ColorName {
        name: s(c"Gray34"),
        color: 0x575757,
    },
    ColorName {
        name: s(c"Gray35"),
        color: 0x595959,
    },
    ColorName {
        name: s(c"Gray36"),
        color: 0x5c5c5c,
    },
    ColorName {
        name: s(c"Gray37"),
        color: 0x5e5e5e,
    },
    ColorName {
        name: s(c"Gray38"),
        color: 0x616161,
    },
    ColorName {
        name: s(c"Gray39"),
        color: 0x636363,
    },
    ColorName {
        name: s(c"Gray4"),
        color: 0x0a0a0a,
    },
    ColorName {
        name: s(c"Gray40"),
        color: 0x666666,
    },
    ColorName {
        name: s(c"Gray41"),
        color: 0x696969,
    },
    ColorName {
        name: s(c"Gray42"),
        color: 0x6b6b6b,
    },
    ColorName {
        name: s(c"Gray43"),
        color: 0x6e6e6e,
    },
    ColorName {
        name: s(c"Gray44"),
        color: 0x707070,
    },
    ColorName {
        name: s(c"Gray45"),
        color: 0x737373,
    },
    ColorName {
        name: s(c"Gray46"),
        color: 0x757575,
    },
    ColorName {
        name: s(c"Gray47"),
        color: 0x787878,
    },
    ColorName {
        name: s(c"Gray48"),
        color: 0x7a7a7a,
    },
    ColorName {
        name: s(c"Gray49"),
        color: 0x7d7d7d,
    },
    ColorName {
        name: s(c"Gray5"),
        color: 0x0d0d0d,
    },
    ColorName {
        name: s(c"Gray50"),
        color: 0x7f7f7f,
    },
    ColorName {
        name: s(c"Gray51"),
        color: 0x828282,
    },
    ColorName {
        name: s(c"Gray52"),
        color: 0x858585,
    },
    ColorName {
        name: s(c"Gray53"),
        color: 0x878787,
    },
    ColorName {
        name: s(c"Gray54"),
        color: 0x8a8a8a,
    },
    ColorName {
        name: s(c"Gray55"),
        color: 0x8c8c8c,
    },
    ColorName {
        name: s(c"Gray56"),
        color: 0x8f8f8f,
    },
    ColorName {
        name: s(c"Gray57"),
        color: 0x919191,
    },
    ColorName {
        name: s(c"Gray58"),
        color: 0x949494,
    },
    ColorName {
        name: s(c"Gray59"),
        color: 0x969696,
    },
    ColorName {
        name: s(c"Gray6"),
        color: 0x0f0f0f,
    },
    ColorName {
        name: s(c"Gray60"),
        color: 0x999999,
    },
    ColorName {
        name: s(c"Gray61"),
        color: 0x9c9c9c,
    },
    ColorName {
        name: s(c"Gray62"),
        color: 0x9e9e9e,
    },
    ColorName {
        name: s(c"Gray63"),
        color: 0xa1a1a1,
    },
    ColorName {
        name: s(c"Gray64"),
        color: 0xa3a3a3,
    },
    ColorName {
        name: s(c"Gray65"),
        color: 0xa6a6a6,
    },
    ColorName {
        name: s(c"Gray66"),
        color: 0xa8a8a8,
    },
    ColorName {
        name: s(c"Gray67"),
        color: 0xababab,
    },
    ColorName {
        name: s(c"Gray68"),
        color: 0xadadad,
    },
    ColorName {
        name: s(c"Gray69"),
        color: 0xb0b0b0,
    },
    ColorName {
        name: s(c"Gray7"),
        color: 0x121212,
    },
    ColorName {
        name: s(c"Gray70"),
        color: 0xb3b3b3,
    },
    ColorName {
        name: s(c"Gray71"),
        color: 0xb5b5b5,
    },
    ColorName {
        name: s(c"Gray72"),
        color: 0xb8b8b8,
    },
    ColorName {
        name: s(c"Gray73"),
        color: 0xbababa,
    },
    ColorName {
        name: s(c"Gray74"),
        color: 0xbdbdbd,
    },
    ColorName {
        name: s(c"Gray75"),
        color: 0xbfbfbf,
    },
    ColorName {
        name: s(c"Gray76"),
        color: 0xc2c2c2,
    },
    ColorName {
        name: s(c"Gray77"),
        color: 0xc4c4c4,
    },
    ColorName {
        name: s(c"Gray78"),
        color: 0xc7c7c7,
    },
    ColorName {
        name: s(c"Gray79"),
        color: 0xc9c9c9,
    },
    ColorName {
        name: s(c"Gray8"),
        color: 0x141414,
    },
    ColorName {
        name: s(c"Gray80"),
        color: 0xcccccc,
    },
    ColorName {
        name: s(c"Gray81"),
        color: 0xcfcfcf,
    },
    ColorName {
        name: s(c"Gray82"),
        color: 0xd1d1d1,
    },
    ColorName {
        name: s(c"Gray83"),
        color: 0xd4d4d4,
    },
    ColorName {
        name: s(c"Gray84"),
        color: 0xd6d6d6,
    },
    ColorName {
        name: s(c"Gray85"),
        color: 0xd9d9d9,
    },
    ColorName {
        name: s(c"Gray86"),
        color: 0xdbdbdb,
    },
    ColorName {
        name: s(c"Gray87"),
        color: 0xdedede,
    },
    ColorName {
        name: s(c"Gray88"),
        color: 0xe0e0e0,
    },
    ColorName {
        name: s(c"Gray89"),
        color: 0xe3e3e3,
    },
    ColorName {
        name: s(c"Gray9"),
        color: 0x171717,
    },
    ColorName {
        name: s(c"Gray90"),
        color: 0xe5e5e5,
    },
    ColorName {
        name: s(c"Gray91"),
        color: 0xe8e8e8,
    },
    ColorName {
        name: s(c"Gray92"),
        color: 0xebebeb,
    },
    ColorName {
        name: s(c"Gray93"),
        color: 0xededed,
    },
    ColorName {
        name: s(c"Gray94"),
        color: 0xf0f0f0,
    },
    ColorName {
        name: s(c"Gray95"),
        color: 0xf2f2f2,
    },
    ColorName {
        name: s(c"Gray96"),
        color: 0xf5f5f5,
    },
    ColorName {
        name: s(c"Gray97"),
        color: 0xf7f7f7,
    },
    ColorName {
        name: s(c"Gray98"),
        color: 0xfafafa,
    },
    ColorName {
        name: s(c"Gray99"),
        color: 0xfcfcfc,
    },
    ColorName {
        name: s(c"Green"),
        color: 0x008000,
    },
    ColorName {
        name: s(c"Green1"),
        color: 0x00ff00,
    },
    ColorName {
        name: s(c"Green2"),
        color: 0x00ee00,
    },
    ColorName {
        name: s(c"Green3"),
        color: 0x00cd00,
    },
    ColorName {
        name: s(c"Green4"),
        color: 0x008b00,
    },
    ColorName {
        name: s(c"GreenYellow"),
        color: 0xadff2f,
    },
    ColorName {
        name: s(c"Grey"),
        color: 0x808080,
    },
    ColorName {
        name: s(c"Grey0"),
        color: 0x000000,
    },
    ColorName {
        name: s(c"Grey1"),
        color: 0x030303,
    },
    ColorName {
        name: s(c"Grey10"),
        color: 0x1a1a1a,
    },
    ColorName {
        name: s(c"Grey100"),
        color: 0xffffff,
    },
    ColorName {
        name: s(c"Grey11"),
        color: 0x1c1c1c,
    },
    ColorName {
        name: s(c"Grey12"),
        color: 0x1f1f1f,
    },
    ColorName {
        name: s(c"Grey13"),
        color: 0x212121,
    },
    ColorName {
        name: s(c"Grey14"),
        color: 0x242424,
    },
    ColorName {
        name: s(c"Grey15"),
        color: 0x262626,
    },
    ColorName {
        name: s(c"Grey16"),
        color: 0x292929,
    },
    ColorName {
        name: s(c"Grey17"),
        color: 0x2b2b2b,
    },
    ColorName {
        name: s(c"Grey18"),
        color: 0x2e2e2e,
    },
    ColorName {
        name: s(c"Grey19"),
        color: 0x303030,
    },
    ColorName {
        name: s(c"Grey2"),
        color: 0x050505,
    },
    ColorName {
        name: s(c"Grey20"),
        color: 0x333333,
    },
    ColorName {
        name: s(c"Grey21"),
        color: 0x363636,
    },
    ColorName {
        name: s(c"Grey22"),
        color: 0x383838,
    },
    ColorName {
        name: s(c"Grey23"),
        color: 0x3b3b3b,
    },
    ColorName {
        name: s(c"Grey24"),
        color: 0x3d3d3d,
    },
    ColorName {
        name: s(c"Grey25"),
        color: 0x404040,
    },
    ColorName {
        name: s(c"Grey26"),
        color: 0x424242,
    },
    ColorName {
        name: s(c"Grey27"),
        color: 0x454545,
    },
    ColorName {
        name: s(c"Grey28"),
        color: 0x474747,
    },
    ColorName {
        name: s(c"Grey29"),
        color: 0x4a4a4a,
    },
    ColorName {
        name: s(c"Grey3"),
        color: 0x080808,
    },
    ColorName {
        name: s(c"Grey30"),
        color: 0x4d4d4d,
    },
    ColorName {
        name: s(c"Grey31"),
        color: 0x4f4f4f,
    },
    ColorName {
        name: s(c"Grey32"),
        color: 0x525252,
    },
    ColorName {
        name: s(c"Grey33"),
        color: 0x545454,
    },
    ColorName {
        name: s(c"Grey34"),
        color: 0x575757,
    },
    ColorName {
        name: s(c"Grey35"),
        color: 0x595959,
    },
    ColorName {
        name: s(c"Grey36"),
        color: 0x5c5c5c,
    },
    ColorName {
        name: s(c"Grey37"),
        color: 0x5e5e5e,
    },
    ColorName {
        name: s(c"Grey38"),
        color: 0x616161,
    },
    ColorName {
        name: s(c"Grey39"),
        color: 0x636363,
    },
    ColorName {
        name: s(c"Grey4"),
        color: 0x0a0a0a,
    },
    ColorName {
        name: s(c"Grey40"),
        color: 0x666666,
    },
    ColorName {
        name: s(c"Grey41"),
        color: 0x696969,
    },
    ColorName {
        name: s(c"Grey42"),
        color: 0x6b6b6b,
    },
    ColorName {
        name: s(c"Grey43"),
        color: 0x6e6e6e,
    },
    ColorName {
        name: s(c"Grey44"),
        color: 0x707070,
    },
    ColorName {
        name: s(c"Grey45"),
        color: 0x737373,
    },
    ColorName {
        name: s(c"Grey46"),
        color: 0x757575,
    },
    ColorName {
        name: s(c"Grey47"),
        color: 0x787878,
    },
    ColorName {
        name: s(c"Grey48"),
        color: 0x7a7a7a,
    },
    ColorName {
        name: s(c"Grey49"),
        color: 0x7d7d7d,
    },
    ColorName {
        name: s(c"Grey5"),
        color: 0x0d0d0d,
    },
    ColorName {
        name: s(c"Grey50"),
        color: 0x7f7f7f,
    },
    ColorName {
        name: s(c"Grey51"),
        color: 0x828282,
    },
    ColorName {
        name: s(c"Grey52"),
        color: 0x858585,
    },
    ColorName {
        name: s(c"Grey53"),
        color: 0x878787,
    },
    ColorName {
        name: s(c"Grey54"),
        color: 0x8a8a8a,
    },
    ColorName {
        name: s(c"Grey55"),
        color: 0x8c8c8c,
    },
    ColorName {
        name: s(c"Grey56"),
        color: 0x8f8f8f,
    },
    ColorName {
        name: s(c"Grey57"),
        color: 0x919191,
    },
    ColorName {
        name: s(c"Grey58"),
        color: 0x949494,
    },
    ColorName {
        name: s(c"Grey59"),
        color: 0x969696,
    },
    ColorName {
        name: s(c"Grey6"),
        color: 0x0f0f0f,
    },
    ColorName {
        name: s(c"Grey60"),
        color: 0x999999,
    },
    ColorName {
        name: s(c"Grey61"),
        color: 0x9c9c9c,
    },
    ColorName {
        name: s(c"Grey62"),
        color: 0x9e9e9e,
    },
    ColorName {
        name: s(c"Grey63"),
        color: 0xa1a1a1,
    },
    ColorName {
        name: s(c"Grey64"),
        color: 0xa3a3a3,
    },
    ColorName {
        name: s(c"Grey65"),
        color: 0xa6a6a6,
    },
    ColorName {
        name: s(c"Grey66"),
        color: 0xa8a8a8,
    },
    ColorName {
        name: s(c"Grey67"),
        color: 0xababab,
    },
    ColorName {
        name: s(c"Grey68"),
        color: 0xadadad,
    },
    ColorName {
        name: s(c"Grey69"),
        color: 0xb0b0b0,
    },
    ColorName {
        name: s(c"Grey7"),
        color: 0x121212,
    },
    ColorName {
        name: s(c"Grey70"),
        color: 0xb3b3b3,
    },
    ColorName {
        name: s(c"Grey71"),
        color: 0xb5b5b5,
    },
    ColorName {
        name: s(c"Grey72"),
        color: 0xb8b8b8,
    },
    ColorName {
        name: s(c"Grey73"),
        color: 0xbababa,
    },
    ColorName {
        name: s(c"Grey74"),
        color: 0xbdbdbd,
    },
    ColorName {
        name: s(c"Grey75"),
        color: 0xbfbfbf,
    },
    ColorName {
        name: s(c"Grey76"),
        color: 0xc2c2c2,
    },
    ColorName {
        name: s(c"Grey77"),
        color: 0xc4c4c4,
    },
    ColorName {
        name: s(c"Grey78"),
        color: 0xc7c7c7,
    },
    ColorName {
        name: s(c"Grey79"),
        color: 0xc9c9c9,
    },
    ColorName {
        name: s(c"Grey8"),
        color: 0x141414,
    },
    ColorName {
        name: s(c"Grey80"),
        color: 0xcccccc,
    },
    ColorName {
        name: s(c"Grey81"),
        color: 0xcfcfcf,
    },
    ColorName {
        name: s(c"Grey82"),
        color: 0xd1d1d1,
    },
    ColorName {
        name: s(c"Grey83"),
        color: 0xd4d4d4,
    },
    ColorName {
        name: s(c"Grey84"),
        color: 0xd6d6d6,
    },
    ColorName {
        name: s(c"Grey85"),
        color: 0xd9d9d9,
    },
    ColorName {
        name: s(c"Grey86"),
        color: 0xdbdbdb,
    },
    ColorName {
        name: s(c"Grey87"),
        color: 0xdedede,
    },
    ColorName {
        name: s(c"Grey88"),
        color: 0xe0e0e0,
    },
    ColorName {
        name: s(c"Grey89"),
        color: 0xe3e3e3,
    },
    ColorName {
        name: s(c"Grey9"),
        color: 0x171717,
    },
    ColorName {
        name: s(c"Grey90"),
        color: 0xe5e5e5,
    },
    ColorName {
        name: s(c"Grey91"),
        color: 0xe8e8e8,
    },
    ColorName {
        name: s(c"Grey92"),
        color: 0xebebeb,
    },
    ColorName {
        name: s(c"Grey93"),
        color: 0xededed,
    },
    ColorName {
        name: s(c"Grey94"),
        color: 0xf0f0f0,
    },
    ColorName {
        name: s(c"Grey95"),
        color: 0xf2f2f2,
    },
    ColorName {
        name: s(c"Grey96"),
        color: 0xf5f5f5,
    },
    ColorName {
        name: s(c"Grey97"),
        color: 0xf7f7f7,
    },
    ColorName {
        name: s(c"Grey98"),
        color: 0xfafafa,
    },
    ColorName {
        name: s(c"Grey99"),
        color: 0xfcfcfc,
    },
    ColorName {
        name: s(c"Honeydew"),
        color: 0xf0fff0,
    },
    ColorName {
        name: s(c"Honeydew1"),
        color: 0xf0fff0,
    },
    ColorName {
        name: s(c"Honeydew2"),
        color: 0xe0eee0,
    },
    ColorName {
        name: s(c"Honeydew3"),
        color: 0xc1cdc1,
    },
    ColorName {
        name: s(c"Honeydew4"),
        color: 0x838b83,
    },
    ColorName {
        name: s(c"HotPink"),
        color: 0xff69b4,
    },
    ColorName {
        name: s(c"HotPink1"),
        color: 0xff6eb4,
    },
    ColorName {
        name: s(c"HotPink2"),
        color: 0xee6aa7,
    },
    ColorName {
        name: s(c"HotPink3"),
        color: 0xcd6090,
    },
    ColorName {
        name: s(c"HotPink4"),
        color: 0x8b3a62,
    },
    ColorName {
        name: s(c"IndianRed"),
        color: 0xcd5c5c,
    },
    ColorName {
        name: s(c"IndianRed1"),
        color: 0xff6a6a,
    },
    ColorName {
        name: s(c"IndianRed2"),
        color: 0xee6363,
    },
    ColorName {
        name: s(c"IndianRed3"),
        color: 0xcd5555,
    },
    ColorName {
        name: s(c"IndianRed4"),
        color: 0x8b3a3a,
    },
    ColorName {
        name: s(c"Indigo"),
        color: 0x4b0082,
    },
    ColorName {
        name: s(c"Ivory"),
        color: 0xfffff0,
    },
    ColorName {
        name: s(c"Ivory1"),
        color: 0xfffff0,
    },
    ColorName {
        name: s(c"Ivory2"),
        color: 0xeeeee0,
    },
    ColorName {
        name: s(c"Ivory3"),
        color: 0xcdcdc1,
    },
    ColorName {
        name: s(c"Ivory4"),
        color: 0x8b8b83,
    },
    ColorName {
        name: s(c"Khaki"),
        color: 0xf0e68c,
    },
    ColorName {
        name: s(c"Khaki1"),
        color: 0xfff68f,
    },
    ColorName {
        name: s(c"Khaki2"),
        color: 0xeee685,
    },
    ColorName {
        name: s(c"Khaki3"),
        color: 0xcdc673,
    },
    ColorName {
        name: s(c"Khaki4"),
        color: 0x8b864e,
    },
    ColorName {
        name: s(c"Lavender"),
        color: 0xe6e6fa,
    },
    ColorName {
        name: s(c"LavenderBlush"),
        color: 0xfff0f5,
    },
    ColorName {
        name: s(c"LavenderBlush1"),
        color: 0xfff0f5,
    },
    ColorName {
        name: s(c"LavenderBlush2"),
        color: 0xeee0e5,
    },
    ColorName {
        name: s(c"LavenderBlush3"),
        color: 0xcdc1c5,
    },
    ColorName {
        name: s(c"LavenderBlush4"),
        color: 0x8b8386,
    },
    ColorName {
        name: s(c"LawnGreen"),
        color: 0x7cfc00,
    },
    ColorName {
        name: s(c"LemonChiffon"),
        color: 0xfffacd,
    },
    ColorName {
        name: s(c"LemonChiffon1"),
        color: 0xfffacd,
    },
    ColorName {
        name: s(c"LemonChiffon2"),
        color: 0xeee9bf,
    },
    ColorName {
        name: s(c"LemonChiffon3"),
        color: 0xcdc9a5,
    },
    ColorName {
        name: s(c"LemonChiffon4"),
        color: 0x8b8970,
    },
    ColorName {
        name: s(c"LightBlue"),
        color: 0xadd8e6,
    },
    ColorName {
        name: s(c"LightBlue1"),
        color: 0xbfefff,
    },
    ColorName {
        name: s(c"LightBlue2"),
        color: 0xb2dfee,
    },
    ColorName {
        name: s(c"LightBlue3"),
        color: 0x9ac0cd,
    },
    ColorName {
        name: s(c"LightBlue4"),
        color: 0x68838b,
    },
    ColorName {
        name: s(c"LightCoral"),
        color: 0xf08080,
    },
    ColorName {
        name: s(c"LightCyan"),
        color: 0xe0ffff,
    },
    ColorName {
        name: s(c"LightCyan1"),
        color: 0xe0ffff,
    },
    ColorName {
        name: s(c"LightCyan2"),
        color: 0xd1eeee,
    },
    ColorName {
        name: s(c"LightCyan3"),
        color: 0xb4cdcd,
    },
    ColorName {
        name: s(c"LightCyan4"),
        color: 0x7a8b8b,
    },
    ColorName {
        name: s(c"LightGoldenrod"),
        color: 0xeedd82,
    },
    ColorName {
        name: s(c"LightGoldenrod1"),
        color: 0xffec8b,
    },
    ColorName {
        name: s(c"LightGoldenrod2"),
        color: 0xeedc82,
    },
    ColorName {
        name: s(c"LightGoldenrod3"),
        color: 0xcdbe70,
    },
    ColorName {
        name: s(c"LightGoldenrod4"),
        color: 0x8b814c,
    },
    ColorName {
        name: s(c"LightGoldenrodYellow"),
        color: 0xfafad2,
    },
    ColorName {
        name: s(c"LightGray"),
        color: 0xd3d3d3,
    },
    ColorName {
        name: s(c"LightGreen"),
        color: 0x90ee90,
    },
    ColorName {
        name: s(c"LightGrey"),
        color: 0xd3d3d3,
    },
    ColorName {
        name: s(c"LightMagenta"),
        color: 0xffbbff,
    },
    ColorName {
        name: s(c"LightPink"),
        color: 0xffb6c1,
    },
    ColorName {
        name: s(c"LightPink1"),
        color: 0xffaeb9,
    },
    ColorName {
        name: s(c"LightPink2"),
        color: 0xeea2ad,
    },
    ColorName {
        name: s(c"LightPink3"),
        color: 0xcd8c95,
    },
    ColorName {
        name: s(c"LightPink4"),
        color: 0x8b5f65,
    },
    ColorName {
        name: s(c"LightRed"),
        color: 0xffbbbb,
    },
    ColorName {
        name: s(c"LightSalmon"),
        color: 0xffa07a,
    },
    ColorName {
        name: s(c"LightSalmon1"),
        color: 0xffa07a,
    },
    ColorName {
        name: s(c"LightSalmon2"),
        color: 0xee9572,
    },
    ColorName {
        name: s(c"LightSalmon3"),
        color: 0xcd8162,
    },
    ColorName {
        name: s(c"LightSalmon4"),
        color: 0x8b5742,
    },
    ColorName {
        name: s(c"LightSeaGreen"),
        color: 0x20b2aa,
    },
    ColorName {
        name: s(c"LightSkyBlue"),
        color: 0x87cefa,
    },
    ColorName {
        name: s(c"LightSkyBlue1"),
        color: 0xb0e2ff,
    },
    ColorName {
        name: s(c"LightSkyBlue2"),
        color: 0xa4d3ee,
    },
    ColorName {
        name: s(c"LightSkyBlue3"),
        color: 0x8db6cd,
    },
    ColorName {
        name: s(c"LightSkyBlue4"),
        color: 0x607b8b,
    },
    ColorName {
        name: s(c"LightSlateBlue"),
        color: 0x8470ff,
    },
    ColorName {
        name: s(c"LightSlateGray"),
        color: 0x778899,
    },
    ColorName {
        name: s(c"LightSlateGrey"),
        color: 0x778899,
    },
    ColorName {
        name: s(c"LightSteelBlue"),
        color: 0xb0c4de,
    },
    ColorName {
        name: s(c"LightSteelBlue1"),
        color: 0xcae1ff,
    },
    ColorName {
        name: s(c"LightSteelBlue2"),
        color: 0xbcd2ee,
    },
    ColorName {
        name: s(c"LightSteelBlue3"),
        color: 0xa2b5cd,
    },
    ColorName {
        name: s(c"LightSteelBlue4"),
        color: 0x6e7b8b,
    },
    ColorName {
        name: s(c"LightYellow"),
        color: 0xffffe0,
    },
    ColorName {
        name: s(c"LightYellow1"),
        color: 0xffffe0,
    },
    ColorName {
        name: s(c"LightYellow2"),
        color: 0xeeeed1,
    },
    ColorName {
        name: s(c"LightYellow3"),
        color: 0xcdcdb4,
    },
    ColorName {
        name: s(c"LightYellow4"),
        color: 0x8b8b7a,
    },
    ColorName {
        name: s(c"Lime"),
        color: 0x00ff00,
    },
    ColorName {
        name: s(c"LimeGreen"),
        color: 0x32cd32,
    },
    ColorName {
        name: s(c"Linen"),
        color: 0xfaf0e6,
    },
    ColorName {
        name: s(c"Magenta"),
        color: 0xff00ff,
    },
    ColorName {
        name: s(c"Magenta1"),
        color: 0xff00ff,
    },
    ColorName {
        name: s(c"Magenta2"),
        color: 0xee00ee,
    },
    ColorName {
        name: s(c"Magenta3"),
        color: 0xcd00cd,
    },
    ColorName {
        name: s(c"Magenta4"),
        color: 0x8b008b,
    },
    ColorName {
        name: s(c"Maroon"),
        color: 0x800000,
    },
    ColorName {
        name: s(c"Maroon1"),
        color: 0xff34b3,
    },
    ColorName {
        name: s(c"Maroon2"),
        color: 0xee30a7,
    },
    ColorName {
        name: s(c"Maroon3"),
        color: 0xcd2990,
    },
    ColorName {
        name: s(c"Maroon4"),
        color: 0x8b1c62,
    },
    ColorName {
        name: s(c"MediumAquamarine"),
        color: 0x66cdaa,
    },
    ColorName {
        name: s(c"MediumBlue"),
        color: 0x0000cd,
    },
    ColorName {
        name: s(c"MediumOrchid"),
        color: 0xba55d3,
    },
    ColorName {
        name: s(c"MediumOrchid1"),
        color: 0xe066ff,
    },
    ColorName {
        name: s(c"MediumOrchid2"),
        color: 0xd15fee,
    },
    ColorName {
        name: s(c"MediumOrchid3"),
        color: 0xb452cd,
    },
    ColorName {
        name: s(c"MediumOrchid4"),
        color: 0x7a378b,
    },
    ColorName {
        name: s(c"MediumPurple"),
        color: 0x9370db,
    },
    ColorName {
        name: s(c"MediumPurple1"),
        color: 0xab82ff,
    },
    ColorName {
        name: s(c"MediumPurple2"),
        color: 0x9f79ee,
    },
    ColorName {
        name: s(c"MediumPurple3"),
        color: 0x8968cd,
    },
    ColorName {
        name: s(c"MediumPurple4"),
        color: 0x5d478b,
    },
    ColorName {
        name: s(c"MediumSeaGreen"),
        color: 0x3cb371,
    },
    ColorName {
        name: s(c"MediumSlateBlue"),
        color: 0x7b68ee,
    },
    ColorName {
        name: s(c"MediumSpringGreen"),
        color: 0x00fa9a,
    },
    ColorName {
        name: s(c"MediumTurquoise"),
        color: 0x48d1cc,
    },
    ColorName {
        name: s(c"MediumVioletRed"),
        color: 0xc71585,
    },
    ColorName {
        name: s(c"MidnightBlue"),
        color: 0x191970,
    },
    ColorName {
        name: s(c"MintCream"),
        color: 0xf5fffa,
    },
    ColorName {
        name: s(c"MistyRose"),
        color: 0xffe4e1,
    },
    ColorName {
        name: s(c"MistyRose1"),
        color: 0xffe4e1,
    },
    ColorName {
        name: s(c"MistyRose2"),
        color: 0xeed5d2,
    },
    ColorName {
        name: s(c"MistyRose3"),
        color: 0xcdb7b5,
    },
    ColorName {
        name: s(c"MistyRose4"),
        color: 0x8b7d7b,
    },
    ColorName {
        name: s(c"Moccasin"),
        color: 0xffe4b5,
    },
    ColorName {
        name: s(c"NavajoWhite"),
        color: 0xffdead,
    },
    ColorName {
        name: s(c"NavajoWhite1"),
        color: 0xffdead,
    },
    ColorName {
        name: s(c"NavajoWhite2"),
        color: 0xeecfa1,
    },
    ColorName {
        name: s(c"NavajoWhite3"),
        color: 0xcdb38b,
    },
    ColorName {
        name: s(c"NavajoWhite4"),
        color: 0x8b795e,
    },
    ColorName {
        name: s(c"Navy"),
        color: 0x000080,
    },
    ColorName {
        name: s(c"NavyBlue"),
        color: 0x000080,
    },
    ColorName {
        name: s(c"NvimDarkBlue"),
        color: 0x004c73,
    },
    ColorName {
        name: s(c"NvimDarkCyan"),
        color: 0x007373,
    },
    ColorName {
        name: s(c"NvimDarkGray1"),
        color: 0x07080d,
    },
    ColorName {
        name: s(c"NvimDarkGray2"),
        color: 0x14161b,
    },
    ColorName {
        name: s(c"NvimDarkGray3"),
        color: 0x2c2e33,
    },
    ColorName {
        name: s(c"NvimDarkGray4"),
        color: 0x4f5258,
    },
    ColorName {
        name: s(c"NvimDarkGreen"),
        color: 0x005523,
    },
    ColorName {
        name: s(c"NvimDarkGrey1"),
        color: 0x07080d,
    },
    ColorName {
        name: s(c"NvimDarkGrey2"),
        color: 0x14161b,
    },
    ColorName {
        name: s(c"NvimDarkGrey3"),
        color: 0x2c2e33,
    },
    ColorName {
        name: s(c"NvimDarkGrey4"),
        color: 0x4f5258,
    },
    ColorName {
        name: s(c"NvimDarkMagenta"),
        color: 0x470045,
    },
    ColorName {
        name: s(c"NvimDarkRed"),
        color: 0x590008,
    },
    ColorName {
        name: s(c"NvimDarkYellow"),
        color: 0x6b5300,
    },
    ColorName {
        name: s(c"NvimLightBlue"),
        color: 0xa6dbff,
    },
    ColorName {
        name: s(c"NvimLightCyan"),
        color: 0x8cf8f7,
    },
    ColorName {
        name: s(c"NvimLightGray1"),
        color: 0xeef1f8,
    },
    ColorName {
        name: s(c"NvimLightGray2"),
        color: 0xe0e2ea,
    },
    ColorName {
        name: s(c"NvimLightGray3"),
        color: 0xc4c6cd,
    },
    ColorName {
        name: s(c"NvimLightGray4"),
        color: 0x9b9ea4,
    },
    ColorName {
        name: s(c"NvimLightGreen"),
        color: 0xb3f6c0,
    },
    ColorName {
        name: s(c"NvimLightGrey1"),
        color: 0xeef1f8,
    },
    ColorName {
        name: s(c"NvimLightGrey2"),
        color: 0xe0e2ea,
    },
    ColorName {
        name: s(c"NvimLightGrey3"),
        color: 0xc4c6cd,
    },
    ColorName {
        name: s(c"NvimLightGrey4"),
        color: 0x9b9ea4,
    },
    ColorName {
        name: s(c"NvimLightMagenta"),
        color: 0xffcaff,
    },
    ColorName {
        name: s(c"NvimLightRed"),
        color: 0xffc0b9,
    },
    ColorName {
        name: s(c"NvimLightYellow"),
        color: 0xfce094,
    },
    ColorName {
        name: s(c"OldLace"),
        color: 0xfdf5e6,
    },
    ColorName {
        name: s(c"Olive"),
        color: 0x808000,
    },
    ColorName {
        name: s(c"OliveDrab"),
        color: 0x6b8e23,
    },
    ColorName {
        name: s(c"OliveDrab1"),
        color: 0xc0ff3e,
    },
    ColorName {
        name: s(c"OliveDrab2"),
        color: 0xb3ee3a,
    },
    ColorName {
        name: s(c"OliveDrab3"),
        color: 0x9acd32,
    },
    ColorName {
        name: s(c"OliveDrab4"),
        color: 0x698b22,
    },
    ColorName {
        name: s(c"Orange"),
        color: 0xffa500,
    },
    ColorName {
        name: s(c"Orange1"),
        color: 0xffa500,
    },
    ColorName {
        name: s(c"Orange2"),
        color: 0xee9a00,
    },
    ColorName {
        name: s(c"Orange3"),
        color: 0xcd8500,
    },
    ColorName {
        name: s(c"Orange4"),
        color: 0x8b5a00,
    },
    ColorName {
        name: s(c"OrangeRed"),
        color: 0xff4500,
    },
    ColorName {
        name: s(c"OrangeRed1"),
        color: 0xff4500,
    },
    ColorName {
        name: s(c"OrangeRed2"),
        color: 0xee4000,
    },
    ColorName {
        name: s(c"OrangeRed3"),
        color: 0xcd3700,
    },
    ColorName {
        name: s(c"OrangeRed4"),
        color: 0x8b2500,
    },
    ColorName {
        name: s(c"Orchid"),
        color: 0xda70d6,
    },
    ColorName {
        name: s(c"Orchid1"),
        color: 0xff83fa,
    },
    ColorName {
        name: s(c"Orchid2"),
        color: 0xee7ae9,
    },
    ColorName {
        name: s(c"Orchid3"),
        color: 0xcd69c9,
    },
    ColorName {
        name: s(c"Orchid4"),
        color: 0x8b4789,
    },
    ColorName {
        name: s(c"PaleGoldenrod"),
        color: 0xeee8aa,
    },
    ColorName {
        name: s(c"PaleGreen"),
        color: 0x98fb98,
    },
    ColorName {
        name: s(c"PaleGreen1"),
        color: 0x9aff9a,
    },
    ColorName {
        name: s(c"PaleGreen2"),
        color: 0x90ee90,
    },
    ColorName {
        name: s(c"PaleGreen3"),
        color: 0x7ccd7c,
    },
    ColorName {
        name: s(c"PaleGreen4"),
        color: 0x548b54,
    },
    ColorName {
        name: s(c"PaleTurquoise"),
        color: 0xafeeee,
    },
    ColorName {
        name: s(c"PaleTurquoise1"),
        color: 0xbbffff,
    },
    ColorName {
        name: s(c"PaleTurquoise2"),
        color: 0xaeeeee,
    },
    ColorName {
        name: s(c"PaleTurquoise3"),
        color: 0x96cdcd,
    },
    ColorName {
        name: s(c"PaleTurquoise4"),
        color: 0x668b8b,
    },
    ColorName {
        name: s(c"PaleVioletRed"),
        color: 0xdb7093,
    },
    ColorName {
        name: s(c"PaleVioletRed1"),
        color: 0xff82ab,
    },
    ColorName {
        name: s(c"PaleVioletRed2"),
        color: 0xee799f,
    },
    ColorName {
        name: s(c"PaleVioletRed3"),
        color: 0xcd6889,
    },
    ColorName {
        name: s(c"PaleVioletRed4"),
        color: 0x8b475d,
    },
    ColorName {
        name: s(c"PapayaWhip"),
        color: 0xffefd5,
    },
    ColorName {
        name: s(c"PeachPuff"),
        color: 0xffdab9,
    },
    ColorName {
        name: s(c"PeachPuff1"),
        color: 0xffdab9,
    },
    ColorName {
        name: s(c"PeachPuff2"),
        color: 0xeecbad,
    },
    ColorName {
        name: s(c"PeachPuff3"),
        color: 0xcdaf95,
    },
    ColorName {
        name: s(c"PeachPuff4"),
        color: 0x8b7765,
    },
    ColorName {
        name: s(c"Peru"),
        color: 0xcd853f,
    },
    ColorName {
        name: s(c"Pink"),
        color: 0xffc0cb,
    },
    ColorName {
        name: s(c"Pink1"),
        color: 0xffb5c5,
    },
    ColorName {
        name: s(c"Pink2"),
        color: 0xeea9b8,
    },
    ColorName {
        name: s(c"Pink3"),
        color: 0xcd919e,
    },
    ColorName {
        name: s(c"Pink4"),
        color: 0x8b636c,
    },
    ColorName {
        name: s(c"Plum"),
        color: 0xdda0dd,
    },
    ColorName {
        name: s(c"Plum1"),
        color: 0xffbbff,
    },
    ColorName {
        name: s(c"Plum2"),
        color: 0xeeaeee,
    },
    ColorName {
        name: s(c"Plum3"),
        color: 0xcd96cd,
    },
    ColorName {
        name: s(c"Plum4"),
        color: 0x8b668b,
    },
    ColorName {
        name: s(c"PowderBlue"),
        color: 0xb0e0e6,
    },
    ColorName {
        name: s(c"Purple"),
        color: 0x800080,
    },
    ColorName {
        name: s(c"Purple1"),
        color: 0x9b30ff,
    },
    ColorName {
        name: s(c"Purple2"),
        color: 0x912cee,
    },
    ColorName {
        name: s(c"Purple3"),
        color: 0x7d26cd,
    },
    ColorName {
        name: s(c"Purple4"),
        color: 0x551a8b,
    },
    ColorName {
        name: s(c"RebeccaPurple"),
        color: 0x663399,
    },
    ColorName {
        name: s(c"Red"),
        color: 0xff0000,
    },
    ColorName {
        name: s(c"Red1"),
        color: 0xff0000,
    },
    ColorName {
        name: s(c"Red2"),
        color: 0xee0000,
    },
    ColorName {
        name: s(c"Red3"),
        color: 0xcd0000,
    },
    ColorName {
        name: s(c"Red4"),
        color: 0x8b0000,
    },
    ColorName {
        name: s(c"RosyBrown"),
        color: 0xbc8f8f,
    },
    ColorName {
        name: s(c"RosyBrown1"),
        color: 0xffc1c1,
    },
    ColorName {
        name: s(c"RosyBrown2"),
        color: 0xeeb4b4,
    },
    ColorName {
        name: s(c"RosyBrown3"),
        color: 0xcd9b9b,
    },
    ColorName {
        name: s(c"RosyBrown4"),
        color: 0x8b6969,
    },
    ColorName {
        name: s(c"RoyalBlue"),
        color: 0x4169e1,
    },
    ColorName {
        name: s(c"RoyalBlue1"),
        color: 0x4876ff,
    },
    ColorName {
        name: s(c"RoyalBlue2"),
        color: 0x436eee,
    },
    ColorName {
        name: s(c"RoyalBlue3"),
        color: 0x3a5fcd,
    },
    ColorName {
        name: s(c"RoyalBlue4"),
        color: 0x27408b,
    },
    ColorName {
        name: s(c"SaddleBrown"),
        color: 0x8b4513,
    },
    ColorName {
        name: s(c"Salmon"),
        color: 0xfa8072,
    },
    ColorName {
        name: s(c"Salmon1"),
        color: 0xff8c69,
    },
    ColorName {
        name: s(c"Salmon2"),
        color: 0xee8262,
    },
    ColorName {
        name: s(c"Salmon3"),
        color: 0xcd7054,
    },
    ColorName {
        name: s(c"Salmon4"),
        color: 0x8b4c39,
    },
    ColorName {
        name: s(c"SandyBrown"),
        color: 0xf4a460,
    },
    ColorName {
        name: s(c"SeaGreen"),
        color: 0x2e8b57,
    },
    ColorName {
        name: s(c"SeaGreen1"),
        color: 0x54ff9f,
    },
    ColorName {
        name: s(c"SeaGreen2"),
        color: 0x4eee94,
    },
    ColorName {
        name: s(c"SeaGreen3"),
        color: 0x43cd80,
    },
    ColorName {
        name: s(c"SeaGreen4"),
        color: 0x2e8b57,
    },
    ColorName {
        name: s(c"SeaShell"),
        color: 0xfff5ee,
    },
    ColorName {
        name: s(c"Seashell1"),
        color: 0xfff5ee,
    },
    ColorName {
        name: s(c"Seashell2"),
        color: 0xeee5de,
    },
    ColorName {
        name: s(c"Seashell3"),
        color: 0xcdc5bf,
    },
    ColorName {
        name: s(c"Seashell4"),
        color: 0x8b8682,
    },
    ColorName {
        name: s(c"Sienna"),
        color: 0xa0522d,
    },
    ColorName {
        name: s(c"Sienna1"),
        color: 0xff8247,
    },
    ColorName {
        name: s(c"Sienna2"),
        color: 0xee7942,
    },
    ColorName {
        name: s(c"Sienna3"),
        color: 0xcd6839,
    },
    ColorName {
        name: s(c"Sienna4"),
        color: 0x8b4726,
    },
    ColorName {
        name: s(c"Silver"),
        color: 0xc0c0c0,
    },
    ColorName {
        name: s(c"SkyBlue"),
        color: 0x87ceeb,
    },
    ColorName {
        name: s(c"SkyBlue1"),
        color: 0x87ceff,
    },
    ColorName {
        name: s(c"SkyBlue2"),
        color: 0x7ec0ee,
    },
    ColorName {
        name: s(c"SkyBlue3"),
        color: 0x6ca6cd,
    },
    ColorName {
        name: s(c"SkyBlue4"),
        color: 0x4a708b,
    },
    ColorName {
        name: s(c"SlateBlue"),
        color: 0x6a5acd,
    },
    ColorName {
        name: s(c"SlateBlue1"),
        color: 0x836fff,
    },
    ColorName {
        name: s(c"SlateBlue2"),
        color: 0x7a67ee,
    },
    ColorName {
        name: s(c"SlateBlue3"),
        color: 0x6959cd,
    },
    ColorName {
        name: s(c"SlateBlue4"),
        color: 0x473c8b,
    },
    ColorName {
        name: s(c"SlateGray"),
        color: 0x708090,
    },
    ColorName {
        name: s(c"SlateGray1"),
        color: 0xc6e2ff,
    },
    ColorName {
        name: s(c"SlateGray2"),
        color: 0xb9d3ee,
    },
    ColorName {
        name: s(c"SlateGray3"),
        color: 0x9fb6cd,
    },
    ColorName {
        name: s(c"SlateGray4"),
        color: 0x6c7b8b,
    },
    ColorName {
        name: s(c"SlateGrey"),
        color: 0x708090,
    },
    ColorName {
        name: s(c"Snow"),
        color: 0xfffafa,
    },
    ColorName {
        name: s(c"Snow1"),
        color: 0xfffafa,
    },
    ColorName {
        name: s(c"Snow2"),
        color: 0xeee9e9,
    },
    ColorName {
        name: s(c"Snow3"),
        color: 0xcdc9c9,
    },
    ColorName {
        name: s(c"Snow4"),
        color: 0x8b8989,
    },
    ColorName {
        name: s(c"SpringGreen"),
        color: 0x00ff7f,
    },
    ColorName {
        name: s(c"SpringGreen1"),
        color: 0x00ff7f,
    },
    ColorName {
        name: s(c"SpringGreen2"),
        color: 0x00ee76,
    },
    ColorName {
        name: s(c"SpringGreen3"),
        color: 0x00cd66,
    },
    ColorName {
        name: s(c"SpringGreen4"),
        color: 0x008b45,
    },
    ColorName {
        name: s(c"SteelBlue"),
        color: 0x4682b4,
    },
    ColorName {
        name: s(c"SteelBlue1"),
        color: 0x63b8ff,
    },
    ColorName {
        name: s(c"SteelBlue2"),
        color: 0x5cacee,
    },
    ColorName {
        name: s(c"SteelBlue3"),
        color: 0x4f94cd,
    },
    ColorName {
        name: s(c"SteelBlue4"),
        color: 0x36648b,
    },
    ColorName {
        name: s(c"Tan"),
        color: 0xd2b48c,
    },
    ColorName {
        name: s(c"Tan1"),
        color: 0xffa54f,
    },
    ColorName {
        name: s(c"Tan2"),
        color: 0xee9a49,
    },
    ColorName {
        name: s(c"Tan3"),
        color: 0xcd853f,
    },
    ColorName {
        name: s(c"Tan4"),
        color: 0x8b5a2b,
    },
    ColorName {
        name: s(c"Teal"),
        color: 0x008080,
    },
    ColorName {
        name: s(c"Thistle"),
        color: 0xd8bfd8,
    },
    ColorName {
        name: s(c"Thistle1"),
        color: 0xffe1ff,
    },
    ColorName {
        name: s(c"Thistle2"),
        color: 0xeed2ee,
    },
    ColorName {
        name: s(c"Thistle3"),
        color: 0xcdb5cd,
    },
    ColorName {
        name: s(c"Thistle4"),
        color: 0x8b7b8b,
    },
    ColorName {
        name: s(c"Tomato"),
        color: 0xff6347,
    },
    ColorName {
        name: s(c"Tomato1"),
        color: 0xff6347,
    },
    ColorName {
        name: s(c"Tomato2"),
        color: 0xee5c42,
    },
    ColorName {
        name: s(c"Tomato3"),
        color: 0xcd4f39,
    },
    ColorName {
        name: s(c"Tomato4"),
        color: 0x8b3626,
    },
    ColorName {
        name: s(c"Turquoise"),
        color: 0x40e0d0,
    },
    ColorName {
        name: s(c"Turquoise1"),
        color: 0x00f5ff,
    },
    ColorName {
        name: s(c"Turquoise2"),
        color: 0x00e5ee,
    },
    ColorName {
        name: s(c"Turquoise3"),
        color: 0x00c5cd,
    },
    ColorName {
        name: s(c"Turquoise4"),
        color: 0x00868b,
    },
    ColorName {
        name: s(c"Violet"),
        color: 0xee82ee,
    },
    ColorName {
        name: s(c"VioletRed"),
        color: 0xd02090,
    },
    ColorName {
        name: s(c"VioletRed1"),
        color: 0xff3e96,
    },
    ColorName {
        name: s(c"VioletRed2"),
        color: 0xee3a8c,
    },
    ColorName {
        name: s(c"VioletRed3"),
        color: 0xcd3278,
    },
    ColorName {
        name: s(c"VioletRed4"),
        color: 0x8b2252,
    },
    ColorName {
        name: s(c"WebGray"),
        color: 0x808080,
    },
    ColorName {
        name: s(c"WebGreen"),
        color: 0x008000,
    },
    ColorName {
        name: s(c"WebGrey"),
        color: 0x808080,
    },
    ColorName {
        name: s(c"WebMaroon"),
        color: 0x800000,
    },
    ColorName {
        name: s(c"WebPurple"),
        color: 0x800080,
    },
    ColorName {
        name: s(c"Wheat"),
        color: 0xf5deb3,
    },
    ColorName {
        name: s(c"Wheat1"),
        color: 0xffe7ba,
    },
    ColorName {
        name: s(c"Wheat2"),
        color: 0xeed8ae,
    },
    ColorName {
        name: s(c"Wheat3"),
        color: 0xcdba96,
    },
    ColorName {
        name: s(c"Wheat4"),
        color: 0x8b7e66,
    },
    ColorName {
        name: s(c"White"),
        color: 0xffffff,
    },
    ColorName {
        name: s(c"WhiteSmoke"),
        color: 0xf5f5f5,
    },
    ColorName {
        name: s(c"X11Gray"),
        color: 0xbebebe,
    },
    ColorName {
        name: s(c"X11Green"),
        color: 0x00ff00,
    },
    ColorName {
        name: s(c"X11Grey"),
        color: 0xbebebe,
    },
    ColorName {
        name: s(c"X11Maroon"),
        color: 0xb03060,
    },
    ColorName {
        name: s(c"X11Purple"),
        color: 0xa020f0,
    },
    ColorName {
        name: s(c"Yellow"),
        color: 0xffff00,
    },
    ColorName {
        name: s(c"Yellow1"),
        color: 0xffff00,
    },
    ColorName {
        name: s(c"Yellow2"),
        color: 0xeeee00,
    },
    ColorName {
        name: s(c"Yellow3"),
        color: 0xcdcd00,
    },
    ColorName {
        name: s(c"Yellow4"),
        color: 0x8b8b00,
    },
    ColorName {
        name: s(c"YellowGreen"),
        color: 0x9acd32,
    },
    ColorName {
        name: ptr::null(),
        color: 0,
    },
];

// Lookup tables and safe helpers previously owned by `highlight_group.c`.

static hl_name_table: [SyncConstPtr; 18] = [
    SyncConstPtr(s(c"bold")),
    SyncConstPtr(s(c"standout")),
    SyncConstPtr(s(c"underline")),
    SyncConstPtr(s(c"undercurl")),
    SyncConstPtr(s(c"underdouble")),
    SyncConstPtr(s(c"underdotted")),
    SyncConstPtr(s(c"underdashed")),
    SyncConstPtr(s(c"italic")),
    SyncConstPtr(s(c"reverse")),
    SyncConstPtr(s(c"inverse")),
    SyncConstPtr(s(c"strikethrough")),
    SyncConstPtr(s(c"altfont")),
    SyncConstPtr(s(c"dim")),
    SyncConstPtr(s(c"blink")),
    SyncConstPtr(s(c"conceal")),
    SyncConstPtr(s(c"overline")),
    SyncConstPtr(s(c"nocombine")),
    SyncConstPtr(s(c"NONE")),
];

static hl_attr_table: [i32; 18] = [
    HL_BOLD,
    HL_STANDOUT,
    HL_UNDERLINE,
    HL_UNDERCURL,
    HL_UNDERDOUBLE,
    HL_UNDERDOTTED,
    HL_UNDERDASHED,
    HL_ITALIC,
    HL_INVERSE,
    HL_INVERSE,
    HL_STRIKETHROUGH,
    HL_ALTFONT,
    HL_DIM,
    HL_BLINK,
    HL_CONCEALED,
    HL_OVERLINE,
    HL_NOCOMBINE,
    0,
];

static color_names: [SyncConstPtr; 28] = [
    SyncConstPtr(s(c"Black")),
    SyncConstPtr(s(c"DarkBlue")),
    SyncConstPtr(s(c"DarkGreen")),
    SyncConstPtr(s(c"DarkCyan")),
    SyncConstPtr(s(c"DarkRed")),
    SyncConstPtr(s(c"DarkMagenta")),
    SyncConstPtr(s(c"Brown")),
    SyncConstPtr(s(c"DarkYellow")),
    SyncConstPtr(s(c"Gray")),
    SyncConstPtr(s(c"Grey")),
    SyncConstPtr(s(c"LightGray")),
    SyncConstPtr(s(c"LightGrey")),
    SyncConstPtr(s(c"DarkGray")),
    SyncConstPtr(s(c"DarkGrey")),
    SyncConstPtr(s(c"Blue")),
    SyncConstPtr(s(c"LightBlue")),
    SyncConstPtr(s(c"Green")),
    SyncConstPtr(s(c"LightGreen")),
    SyncConstPtr(s(c"Cyan")),
    SyncConstPtr(s(c"LightCyan")),
    SyncConstPtr(s(c"Red")),
    SyncConstPtr(s(c"LightRed")),
    SyncConstPtr(s(c"Magenta")),
    SyncConstPtr(s(c"LightMagenta")),
    SyncConstPtr(s(c"Yellow")),
    SyncConstPtr(s(c"LightYellow")),
    SyncConstPtr(s(c"White")),
    SyncConstPtr(s(c"NONE")),
];

static color_numbers_16: [i32; 28] = [
    0, 1, 2, 3, 4, 5, 6, 6, 7, 7, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13, 14, 14, 15, -1,
];

static color_numbers_88: [i32; 28] = [
    0, 4, 2, 6, 1, 5, 32, 72, 84, 84, 7, 7, 82, 82, 12, 43, 10, 61, 14, 63, 9, 74, 13, 75, 11, 78,
    15, -1,
];

static color_numbers_256: [i32; 28] = [
    0, 4, 2, 6, 1, 5, 130, 3, 248, 248, 7, 7, 242, 242, 12, 81, 10, 121, 14, 159, 9, 224, 13, 225,
    11, 229, 15, -1,
];

static color_numbers_8: [i32; 28] = [
    0, 4, 2, 6, 1, 5, 3, 3, 7, 7, 7, 7, 8, 8, 12, 12, 10, 10, 14, 14, 9, 9, 13, 13, 11, 11, 15, -1,
];

static reovim_highlight_error_texts: [SyncConstPtr; 4] = [
    SyncConstPtr(s(c"E669: Unprintable character in group name")),
    SyncConstPtr((&raw const globals_retired::e_highlight_group_name_invalid_char).cast()),
    SyncConstPtr(s(c"E849: Too many highlight and syntax groups")),
    SyncConstPtr((&raw const globals_retired::e_highlight_group_name_too_long).cast()),
];

static reovim_highlight_command_error_texts: [SyncConstPtr; 14] = [
    SyncConstPtr(s(c"E411: Highlight group not found: %s")),
    SyncConstPtr(s(c"E412: Not enough arguments: \":highlight link %s\"")),
    SyncConstPtr(s(c"E413: Too many arguments: \":highlight link %s\"")),
    SyncConstPtr(s(c"E414: Group has settings, highlight link ignored")),
    SyncConstPtr(s(c"E415: Unexpected equal sign: %s")),
    SyncConstPtr(s(c"E423: Illegal argument")),
    SyncConstPtr(s(c"E416: Missing equal sign: %s")),
    SyncConstPtr((&raw const globals_retired::e_invarg2).cast()),
    SyncConstPtr(s(c"E417: Missing argument: %s")),
    SyncConstPtr(s(c"E418: Illegal value: %s")),
    SyncConstPtr(s(c"E419: FG color unknown")),
    SyncConstPtr(s(c"E420: BG color unknown")),
    SyncConstPtr(s(c"E421: Color name or number not recognized: %s")),
    SyncConstPtr(s(c"E423: Illegal argument: %s")),
];

// Internal helpers previously owned by `highlight_group.c`.

fn format_hex_bytes(color: i32) -> [u8; 8] {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let v = color as u32;
    [
        b'#',
        HEX[((v >> 20) & 0xf) as usize],
        HEX[((v >> 16) & 0xf) as usize],
        HEX[((v >> 12) & 0xf) as usize],
        HEX[((v >> 8) & 0xf) as usize],
        HEX[((v >> 4) & 0xf) as usize],
        HEX[(v & 0xf) as usize],
        0,
    ]
}

fn format_number_bytes(color: i32, out: &mut [u8; 20]) -> usize {
    let mut digits = [0u8; 16];
    let mut len = 0usize;
    let negative = color < 0;
    let mut n = color.unsigned_abs();
    loop {
        digits[len] = b'0' + (n % 10) as u8;
        len += 1;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    let mut pos = 0usize;
    if negative {
        out[0] = b'-';
        pos = 1;
    }
    while len > 0 {
        len -= 1;
        out[pos] = digits[len];
        pos += 1;
    }
    out[pos] = 0;
    pos + 1
}

fn parse_leading_long(bytes: &[u8]) -> c_long {
    let mut i = 0;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        i += 1;
    }
    let negative = match bytes.get(i) {
        Some(b'-') => {
            i += 1;
            true
        }
        Some(b'+') => {
            i += 1;
            false
        }
        _ => false,
    };
    let mut acc: u64 = 0;
    let mut overflow = false;
    let limit = if negative {
        (c_long::MAX as u64) + 1
    } else {
        c_long::MAX as u64
    };
    while let Some(&b) = bytes.get(i) {
        if !b.is_ascii_digit() {
            break;
        }
        let digit = u64::from(b - b'0');
        match acc.checked_mul(10).and_then(|v| v.checked_add(digit)) {
            Some(next) if next <= limit => acc = next,
            _ => overflow = true,
        }
        i += 1;
    }
    if overflow {
        return if negative { c_long::MIN } else { c_long::MAX };
    }
    if negative {
        if acc == (c_long::MAX as u64) + 1 {
            c_long::MIN
        } else {
            -(acc as c_long)
        }
    } else {
        acc as c_long
    }
}

fn lookup_uname_slice(name: &[u8]) -> i32 {
    HIGHLIGHT_UNAMES.with(|map| map.borrow().get(name).copied().unwrap_or(0))
}

fn put_uname_slice(name: &[u8], id: i32) {
    HIGHLIGHT_UNAMES.with(|map| {
        map.borrow_mut().insert(Box::from(name), id);
    });
}

unsafe fn reovim_highlight_lookup(name: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated uppercase group name.
    let bytes = unsafe { CStr::from_ptr(name.cast()) }.to_bytes();
    lookup_uname_slice(bytes)
}

unsafe fn reovim_highlight_put(name: *const u8, id: i32) {
    // SAFETY: Caller passes a valid NUL-terminated uppercase group name.
    let bytes = unsafe { CStr::from_ptr(name.cast()) }.to_bytes();
    put_uname_slice(bytes, id);
}

unsafe fn reovim_highlight_format_hex(buffer: *mut u8, color: i32) {
    let encoded = format_hex_bytes(color);
    // SAFETY: Caller provides at least 8 writable bytes for `#rrggbb\0`.
    let out = unsafe { slice::from_raw_parts_mut(buffer, encoded.len()) };
    out.copy_from_slice(&encoded);
}

unsafe fn reovim_highlight_format_number(buffer: *mut u8, color: i32) {
    let mut scratch = [0u8; 20];
    let len = format_number_bytes(color, &mut scratch);
    // SAFETY: Caller provides at least 20 writable bytes for decimal i32 plus NUL.
    let out = unsafe { slice::from_raw_parts_mut(buffer, len) };
    out.copy_from_slice(&scratch[..len]);
}

unsafe fn reovim_highlight_source_line() -> i32 {
    // SAFETY: `exestack` is a live global grow-array with at least one entry when queried.
    unsafe {
        let es = &raw const exestack;
        (*es)
            .data
            .add(((*es).len as usize - 1) * ESTACK_SIZE + ESTACK_LNUM)
            .cast::<i32>()
            .read()
    }
}

unsafe fn reovim_highlight_sourcing_named() -> bool {
    // SAFETY: `exestack` is a live global grow-array with at least one entry when queried.
    unsafe {
        let es = &raw const exestack;
        !(*es)
            .data
            .add(((*es).len as usize - 1) * ESTACK_SIZE + ESTACK_NAME)
            .cast::<*const u8>()
            .read()
            .is_null()
    }
}

unsafe fn reovim_highlight_colors_autocmd(
    before: bool,
    name: *mut u8,
    file: *mut u8,
    buffer: *mut c_void,
) -> bool {
    // SAFETY: Caller passes valid colorscheme name, filename, and buffer pointer.
    unsafe {
        apply_autocmds(
            if before {
                EVENT_COLORSCHEMEPRE
            } else {
                EVENT_COLORSCHEME
            },
            name.cast_const(),
            file.cast_const(),
            false,
            buffer,
        )
    }
}

unsafe fn reovim_highlight_source_colors(pattern: *mut u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated runtime glob pattern.
    unsafe { c_source_runtime_vim_lua(pattern.cast(), DIP_START + DIP_OPT) }
}

unsafe fn reovim_highlight_parse_long(arg: *const u8) -> c_long {
    // SAFETY: Caller passes a valid NUL-terminated string.
    let bytes = unsafe { CStr::from_ptr(arg.cast()) }.to_bytes();
    parse_leading_long(bytes)
}

unsafe fn reovim_highlight_group_event(name: ApiString, attribute: i32) {
    // SAFETY: Caller passes a valid `ApiString` highlight group name.
    unsafe { ui_call_hl_group_set(name, i64::from(attribute)) };
}

// SAFETY: both host tables are immutable and their pointers name process-lifetime objects.

#[unsafe(no_mangle)]
pub static reovim_highlight_group_host: GroupHost = GroupHost(0);

impl GroupHost {
    #[inline(always)]
    pub(crate) fn array(&self) -> *const ArrayHost {
        &raw const reovim_array_host
    }
    #[inline(always)]
    pub(crate) fn color_names(&self) -> *const *const u8 {
        color_names.as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn color_names_count(&self) -> usize {
        color_names.len()
    }
    #[inline(always)]
    pub(crate) unsafe fn lookup_name(&self, a0: *const u8) -> i32 {
        // SAFETY: Caller passes a valid NUL-terminated uppercase group name.
        unsafe { reovim_highlight_lookup(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn put_name(&self, a0: *const u8, a1: i32) {
        // SAFETY: Caller passes a valid NUL-terminated uppercase group name.
        unsafe { reovim_highlight_put(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn format_hex(&self, a0: *mut u8, a1: i32) {
        // SAFETY: Caller provides at least 8 writable bytes.
        unsafe { reovim_highlight_format_hex(a0, a1) }
    }
    #[inline(always)]
    pub(crate) fn terminal_colors(&self) -> *const i32 {
        (&raw const globals_retired::t_colors).cast()
    }
    #[inline(always)]
    pub(crate) fn numbers_8(&self) -> *const i32 {
        color_numbers_8.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn numbers_16(&self) -> *const i32 {
        color_numbers_16.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn numbers_88(&self) -> *const i32 {
        color_numbers_88.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn numbers_256(&self) -> *const i32 {
        color_numbers_256.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn color_scratch(&self) -> *mut u8 {
        color_scratch_ptr()
    }
    #[inline(always)]
    pub(crate) unsafe fn format_number(&self, a0: *mut u8, a1: i32) {
        // SAFETY: Caller provides at least 20 writable bytes.
        unsafe { reovim_highlight_format_number(a0, a1) }
    }
    #[inline(always)]
    pub(crate) fn highlight_attrs(&self) -> *const i32 {
        (&raw const globals_retired::highlight_attr).cast()
    }
    #[inline(always)]
    pub(crate) fn dict_fields(&self) -> [usize; 8] {
        [346, 347, 88, 152, 280, 56, 120, 248]
    }
    #[inline(always)]
    pub(crate) fn dict_masks(&self) -> [u64; 4] {
        [1u64 << 13, 1u64 << 2, 1u64 << 1, 1u64 << 3]
    }
    #[inline(always)]
    pub(crate) fn dict_keys(&self) -> usize {
        0
    }
    #[inline(always)]
    pub(crate) fn script_context(&self) -> *const ScriptContext {
        (&raw const globals_retired::current_sctx).cast()
    }
    #[inline(always)]
    pub(crate) fn script_line(&self) -> usize {
        SCTX_LNUM
    }
    #[inline(always)]
    pub(crate) unsafe fn source_line(&self) -> i32 {
        // SAFETY: Caller invokes only while an active execution stack entry exists.
        unsafe { reovim_highlight_source_line() }
    }
    #[inline(always)]
    pub(crate) fn normal_fg_mut(&self) -> *mut i32 {
        (&raw mut globals_retired::normal_fg).cast()
    }
    #[inline(always)]
    pub(crate) fn normal_bg_mut(&self) -> *mut i32 {
        (&raw mut globals_retired::normal_bg).cast()
    }
    #[inline(always)]
    pub(crate) fn normal_cterm_fg(&self) -> *mut i32 {
        (&raw mut globals_retired::cterm_normal_fg_color).cast()
    }
    #[inline(always)]
    pub(crate) fn updating_screen(&self) -> *const bool {
        (&raw const globals_retired::updating_screen).cast()
    }
    #[inline(always)]
    pub(crate) fn windows(&self) -> *const crate::value::window::WindowHost {
        &raw const REOVIM_WINDOW_HOST
    }
    #[inline(always)]
    pub(crate) fn buffer_name(&self) -> usize {
        BUF_FNAME
    }
    #[inline(always)]
    pub(crate) fn had_both(&self) -> bool {
        HAD_BOTH.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_had_both(&self, value: bool) {
        HAD_BOTH.with(|flag| flag.set(value));
    }
    #[inline(always)]
    pub(crate) fn loading_colors(&self) -> bool {
        LOADING_COLORS.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_loading_colors(&self, value: bool) {
        LOADING_COLORS.with(|flag| flag.set(value));
    }
    #[inline(always)]
    pub(crate) unsafe fn colors_autocmd(
        &self,
        a0: bool,
        a1: *mut u8,
        a2: *mut u8,
        a3: *mut c_void,
    ) -> bool {
        // SAFETY: Caller passes valid colorscheme name, filename, and buffer pointer.
        unsafe { reovim_highlight_colors_autocmd(a0, a1, a2, a3) }
    }
    #[inline(always)]
    pub(crate) unsafe fn source_colors(&self, a0: *mut u8) -> i32 {
        // SAFETY: Caller passes a valid NUL-terminated runtime glob pattern.
        unsafe { reovim_highlight_source_colors(a0) }
    }
    #[inline(always)]
    pub(crate) fn builtin_names(&self) -> *const *const u8 {
        (&raw const globals_retired::hlf_names).cast()
    }
    #[inline(always)]
    pub(crate) fn previous_attributes(&self) -> *mut i32 {
        (&raw mut globals_retired::highlight_attr_last).cast()
    }
    #[inline(always)]
    pub(crate) fn builtin_count(&self) -> i32 {
        HLF_COUNT
    }
    #[inline(always)]
    pub(crate) fn status_group(&self) -> i32 {
        HLF_S
    }
    #[inline(always)]
    pub(crate) fn inactive_status_group(&self) -> i32 {
        HLF_SNC
    }
    #[inline(always)]
    pub(crate) fn inactive_group(&self) -> i32 {
        HLF_INACTIVE
    }
    #[inline(always)]
    pub(crate) fn message_group(&self) -> i32 {
        HLF_MSG
    }
    #[inline(always)]
    pub(crate) fn clear_commandline(&self) -> *mut bool {
        (&raw mut globals_retired::clear_cmdline).cast()
    }
    #[inline(always)]
    pub(crate) fn message_blending(&self) -> *mut bool {
        (&raw mut globals_retired::msg_grid)
            .cast::<u8>()
            .wrapping_add(MSG_GRID_BLENDING)
            .cast()
    }
    #[inline(always)]
    pub(crate) unsafe fn group_event(&self, a0: crate::decoration::ApiString, a1: i32) {
        // SAFETY: Caller passes a valid `ApiString` highlight group name.
        unsafe { reovim_highlight_group_event(a0, a1) }
    }
    #[inline(always)]
    pub(crate) fn completion_context(&self) -> usize {
        XP_CONTEXT
    }
    #[inline(always)]
    pub(crate) fn completion_pattern(&self) -> usize {
        XP_PATTERN
    }
    #[inline(always)]
    pub(crate) fn expand_highlight(&self) -> i32 {
        EXPAND_HIGHLIGHT
    }
    #[inline(always)]
    pub(crate) fn expand_nothing(&self) -> i32 {
        EXPAND_NOTHING
    }
    #[inline(always)]
    pub(crate) fn display_highlight(&self) -> i32 {
        HLF_D
    }
    #[inline(always)]
    pub(crate) fn interrupted(&self) -> *const bool {
        (&raw const globals_retired::got_int).cast()
    }
    #[inline(always)]
    pub(crate) fn verbose(&self) -> *const i64 {
        (&raw const globals_retired::p_verbose).cast()
    }
    #[inline(always)]
    pub(crate) fn message_column(&self) -> *mut i32 {
        (&raw mut globals_retired::msg_col).cast()
    }
    #[inline(always)]
    pub(crate) fn message_silent(&self) -> *const i32 {
        (&raw const globals_retired::msg_silent).cast()
    }
    #[inline(always)]
    pub(crate) fn columns(&self) -> *const i32 {
        (&raw const globals_retired::Columns).cast()
    }
    #[inline(always)]
    pub(crate) fn attribute_flags(&self) -> *const i32 {
        hl_attr_table.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn attribute_names(&self) -> *const *const u8 {
        hl_name_table.as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn get_fields(&self) -> [usize; 4] {
        [32, 33, 16, 8]
    }
    #[inline(always)]
    pub(crate) fn get_keys(&self) -> usize {
        0
    }
    #[inline(always)]
    pub(crate) fn get_masks(&self) -> [u64; 4] {
        [1u64 << 2, 1u64 << 4, 1u64 << 3, 1u64 << 1]
    }
    #[inline(always)]
    pub(crate) fn active_namespace(&self) -> usize {
        WIN_NS_HL_ACTIVE
    }
    #[inline(always)]
    pub(crate) fn attribute_dict_size(&self) -> usize {
        HLATTRS_DICT_SIZE
    }
    #[inline(always)]
    pub(crate) unsafe fn make_dict(
        &self,
        a0: *mut crate::script::api_object::UiArena,
        a1: usize,
    ) -> crate::decoration::ApiDict {
        // SAFETY: Caller passes a valid `UiArena` pointer and initial capacity.
        unsafe { reovim_api_direct_arena_dict(a0.cast(), a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn id_error(&self, a0: *mut crate::decoration::ApiError) {
        // SAFETY: Caller passes a valid writable `ApiError` pointer.
        unsafe { reovim_api_indirect_reovim_highlight_id_error(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn sourcing_named(&self) -> bool {
        // SAFETY: Caller invokes only while an active execution stack entry exists.
        unsafe { reovim_highlight_sourcing_named() }
    }
    #[inline(always)]
    pub(crate) fn script_id(&self) -> usize {
        SCTX_SID
    }
    #[inline(always)]
    pub(crate) fn attribute_count(&self) -> usize {
        hl_attr_table.len()
    }
    #[inline(always)]
    pub(crate) unsafe fn compare_n(&self, a0: *const u8, a1: *const u8, a2: usize) -> i32 {
        // SAFETY: Caller passes valid readable byte pointers for up to `a2` bytes.
        unsafe { strncasecmp(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) unsafe fn parse_integer(&self, a0: *const u8) -> i32 {
        // SAFETY: Caller passes a valid NUL-terminated string.
        unsafe { atoi(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn parse_long(&self, a0: *const u8) -> core::ffi::c_long {
        // SAFETY: Caller passes a valid NUL-terminated string.
        unsafe { reovim_highlight_parse_long(a0) }
    }
    #[inline(always)]
    pub(crate) fn background_index(&self) -> i32 {
        K_OPT_BACKGROUND
    }
    #[inline(always)]
    pub(crate) fn starting(&self) -> *const i32 {
        (&raw const globals_retired::starting).cast()
    }
    #[inline(always)]
    pub(crate) fn name_arena(&self) -> *mut crate::allocation::Arena {
        highlight_arena_ptr()
    }
    #[inline(always)]
    pub(crate) fn error_texts(&self) -> *const *const u8 {
        reovim_highlight_error_texts.as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn command_error_texts(&self) -> *const *const u8 {
        reovim_highlight_command_error_texts.as_ptr().cast()
    }
}

// All 31 non-static C entry points of `highlight_group.c`.

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn highlight_num_groups() -> i32 {
    // SAFETY: Caller satisfies the highlight group array lifetime contract.
    unsafe { reovim_group_highlight_num_groups() }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn highlight_group_name(id: i32) -> *mut u8 {
    // SAFETY: Caller passes a valid zero-based highlight table index.
    unsafe { reovim_group_highlight_group_name(id) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn highlight_link_id(id: i32) -> i32 {
    // SAFETY: Caller passes a valid zero-based highlight table index.
    unsafe { reovim_group_highlight_link_id(id) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn syn_init_cmdline_highlight(reset: bool, init: bool) {
    // SAFETY: Caller invokes with live editor command execution services.
    unsafe {
        reovim_group_syn_init_cmdline_highlight(reset, init);
    }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn init_highlight(both: bool, reset: bool) {
    // SAFETY: Caller invokes with live highlight host and editor state.
    unsafe { reovim_init_highlight(both, reset, &raw const reovim_highlight_group_host) };
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn load_colors(name: *mut u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated colorscheme name.
    unsafe { reovim_load_colors(name, &raw const reovim_highlight_group_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn set_hl_group(id: i32, attrs: HlAttrs, dict: *const u8, link_id: i32) {
    // SAFETY: Caller passes a valid group ID and optional dict pointer.
    unsafe {
        reovim_set_hl_group(
            id,
            attrs,
            dict,
            link_id,
            &raw const reovim_highlight_group_host,
        );
    }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn do_highlight(line: *const u8, forceit: bool, init: bool) {
    // SAFETY: Caller passes a valid NUL-terminated `:highlight` command line.
    unsafe { reovim_do_highlight(line, forceit, init, &raw const reovim_highlight_group_host) };
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn restore_cterm_colors() {
    // SAFETY: Caller invokes with live highlight host and terminal color state.
    unsafe { reovim_restore_cterm_colors(&raw const reovim_highlight_group_host) };
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn ns_get_hl_defs(
    ns_id: i32,
    opts: *const u8,
    arena: *mut UiArena,
    err: *mut ApiError,
) -> ApiDict {
    // SAFETY: Caller passes valid options, arena, and error pointers.
    unsafe {
        reovim_ns_get_hl_defs(
            ns_id,
            opts,
            arena,
            err,
            &raw const reovim_highlight_group_host,
        )
    }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn highlight_has_attr(id: i32, flag: i32, modec: i32) -> *const u8 {
    // SAFETY: Caller invokes with live highlight group host state.
    unsafe { reovim_highlight_has_attr(id, flag, modec, &raw const reovim_highlight_group_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn highlight_color(id: i32, what: *const u8, modec: i32) -> *const u8 {
    // SAFETY: Caller passes a valid NUL-terminated color query string.
    unsafe { reovim_highlight_color(id, what, modec, &raw const reovim_highlight_group_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn syn_list_header(
    did_header: bool,
    outlen: i32,
    id: i32,
    force_newline: bool,
) -> bool {
    // SAFETY: Caller invokes with live highlight group host and message services.
    unsafe {
        reovim_syn_list_header(
            did_header,
            outlen,
            id,
            force_newline,
            &raw const reovim_highlight_group_host,
        )
    }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn syn_name2id(name: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated highlight group name.
    unsafe { reovim_group_syn_name2id(name) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn syn_name2id_len(name: *const u8, len: usize) -> i32 {
    // SAFETY: Caller passes a readable byte range of length `len`.
    unsafe { reovim_syn_name2id_len(name, len, &raw const reovim_highlight_group_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn syn_name2attr(name: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated highlight group name.
    unsafe { reovim_group_syn_name2attr(name) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn highlight_exists(name: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated highlight group name.
    unsafe { reovim_group_highlight_exists(name) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn syn_id2name(id: i32) -> *mut u8 {
    // SAFETY: Caller invokes with live highlight group table.
    unsafe { reovim_group_syn_id2name(id) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn syn_check_group(name: *const u8, len: usize) -> i32 {
    // SAFETY: Caller passes a readable byte range of length `len`.
    unsafe { reovim_syn_check_group(name, len, &raw const reovim_highlight_group_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn syn_id2attr(hl_id: i32) -> i32 {
    // SAFETY: Caller invokes with live highlight group and namespace state.
    unsafe { reovim_group_syn_id2attr(hl_id) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn syn_ns_id2attr(ns_id: i32, hl_id: i32, optional: *mut bool) -> i32 {
    // SAFETY: Caller passes a valid optional output flag pointer (or null).
    unsafe {
        reovim_syn_ns_id2attr(
            ns_id,
            hl_id,
            optional,
            &raw const reovim_highlight_group_host,
        )
    }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn syn_get_final_id(hl_id: i32) -> i32 {
    // SAFETY: Caller invokes with live highlight group and namespace state.
    unsafe { reovim_group_syn_get_final_id(hl_id) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn syn_ns_get_final_id(ns_id: *mut i32, hl_idp: *mut i32) -> bool {
    // SAFETY: Caller passes valid writable namespace and highlight ID pointers.
    unsafe { reovim_syn_ns_get_final_id(ns_id, hl_idp, &raw const reovim_highlight_group_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn highlight_attr_set_all() {
    // SAFETY: Caller invokes with live highlight group host state.
    unsafe { reovim_highlight_attr_set_all(&raw const reovim_highlight_group_host) };
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn highlight_changed() {
    // SAFETY: Caller invokes with live highlight group host state.
    unsafe { reovim_highlight_changed(&raw const reovim_highlight_group_host) };
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn set_context_in_highlight_cmd(xp: *mut u8, arg: *const u8) {
    // SAFETY: Caller passes valid `expand_T` and NUL-terminated command argument pointers.
    unsafe {
        reovim_set_context_in_highlight_cmd(xp, arg, &raw const reovim_highlight_group_host);
    }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn get_highlight_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    // SAFETY: Caller passes a valid `expand_T` pointer.
    unsafe { reovim_group_get_highlight_name(xp, idx) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn get_highlight_name_ext(
    xp: *mut c_void,
    idx: i32,
    skip_cleared: bool,
) -> *const u8 {
    // SAFETY: Caller passes a valid `expand_T` pointer.
    unsafe {
        reovim_get_highlight_name_ext(
            xp,
            idx,
            skip_cleared,
            &raw const reovim_highlight_group_host,
        )
    }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn name_to_color(name: *const u8, idx: *mut i32) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated color name and optional index pointer.
    unsafe { reovim_name_to_color(name, idx, &raw const reovim_highlight_group_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn coloridx_to_name(idx: i32, val: i32, hexbuf: *mut u8) -> *const u8 {
    // SAFETY: Caller passes a valid writable hex buffer of at least 8 bytes.
    unsafe { reovim_coloridx_to_name(idx, val, hexbuf, &raw const reovim_highlight_group_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
pub unsafe extern "C" fn name_to_ctermcolor(name: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated cterm color name.
    unsafe { reovim_name_to_ctermcolor(name, &raw const reovim_highlight_group_host) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_hex_encodes_rgb_lowercase() {
        assert_eq!(&format_hex_bytes(0x00ab_cd12), b"#abcd12\0");
        assert_eq!(&format_hex_bytes(0), b"#000000\0");
        assert_eq!(&format_hex_bytes(0x00ff_ffff), b"#ffffff\0");
    }

    #[test]
    fn format_number_encodes_signed_decimal() {
        let mut buf = [0u8; 20];
        let n = format_number_bytes(0, &mut buf);
        assert_eq!(&buf[..n], b"0\0");
        let n = format_number_bytes(255, &mut buf);
        assert_eq!(&buf[..n], b"255\0");
        let n = format_number_bytes(-42, &mut buf);
        assert_eq!(&buf[..n], b"-42\0");
        let n = format_number_bytes(i32::MIN, &mut buf);
        assert_eq!(&buf[..n], b"-2147483648\0");
    }

    #[test]
    fn parse_leading_long_matches_strtol_base10() {
        assert_eq!(parse_leading_long(b"  42px"), 42);
        assert_eq!(parse_leading_long(b"\t-123abc"), -123);
        assert_eq!(parse_leading_long(b"+7"), 7);
        assert_eq!(parse_leading_long(b"none"), 0);
        assert_eq!(parse_leading_long(b"999999999999999999999999"), c_long::MAX);
        assert_eq!(
            parse_leading_long(b"-999999999999999999999999"),
            c_long::MIN
        );
    }

    #[test]
    fn highlight_unames_roundtrip_and_clear() {
        clear_highlight_unames();
        assert_eq!(lookup_uname_slice(b"NORMAL"), 0);
        put_uname_slice(b"NORMAL", 1);
        put_uname_slice(b"COMMENT", 2);
        assert_eq!(lookup_uname_slice(b"NORMAL"), 1);
        assert_eq!(lookup_uname_slice(b"COMMENT"), 2);
        clear_highlight_unames();
        assert_eq!(lookup_uname_slice(b"NORMAL"), 0);
    }
}
