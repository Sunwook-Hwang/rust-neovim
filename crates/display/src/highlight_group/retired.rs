//! Retired `highlight_group.c` (`REOVIM_RUST_CORE`): all 31 non-static C entry points,
//! `color_name_table`, `highlight_unames`, `highlight_init_cmdline`,
//! `reovim_highlight_group_host`, `reovim_highlight_group_boundary_host`, and the file-scope
//! statics and static callbacks previously owned by `highlight_group.c`.
#![allow(non_upper_case_globals, non_snake_case)]

use super::{ColorName, Group};
use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_arena_dict as reovim_api_direct_arena_dict;
use crate::{
    autocmd::apply_autocmds, decoration::ApiString, startup::globals_retired,
    upcalls_l6_ui::reovim_upcall_l6u_c_hl_group_set as ui_call_hl_group_set,
    upcalls_runtime::reovim_upcall_rt_source_runtime_vim_lua as c_source_runtime_vim_lua,
    value::abi_types::ScriptContext, value::abi_types::exestack,
};
use core::{
    cell::{Cell, RefCell, UnsafeCell},
    ffi::{c_long, c_void},
    slice,
};
use std::collections::HashMap;

pub(super) use crate::os_time::entry_os_delay as os_delay;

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

const XP_PATTERN: usize = 0;
const XP_CONTEXT: usize = 8;
const WIN_NS_HL_ACTIVE: usize = 32;
const MSG_GRID_BLENDING: usize = 58;
const ESTACK_SIZE: usize = 32;
const ESTACK_LNUM: usize = 0;
const ESTACK_NAME: usize = 8;

// Thread-local highlight-group state previously held in `static mut` globals.

#[derive(Clone, Copy)]
pub(crate) struct NameSpan {
    block: usize,
    start: usize,
    len: usize,
}

impl NameSpan {
    pub(super) const fn empty() -> Self {
        Self {
            block: 0,
            start: 0,
            len: 0,
        }
    }
}

#[derive(Clone, Copy)]
struct GroupSlot {
    group: Group,
    name_span: NameSpan,
}

impl GroupSlot {
    const fn zeroed() -> Self {
        Self {
            group: Group::zeroed(),
            name_span: NameSpan::empty(),
        }
    }
}

thread_local! {
    /// Blocks of NUL-terminated names. A block never grows, so its names stay in place.
    static HIGHLIGHT_NAMES: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
    static HIGHLIGHT_UNAMES: RefCell<HashMap<Box<[u8]>, i32>> = RefCell::new(HashMap::new());
    static HIGHLIGHT_GROUPS: RefCell<Vec<GroupSlot>> = const { RefCell::new(Vec::new()) };
    static COLOR_SCRATCH: UnsafeCell<[u8; 20]> = const { UnsafeCell::new([0; 20]) };
    static HAD_BOTH: Cell<bool> = const { Cell::new(false) };
    static LOADING_COLORS: Cell<bool> = const { Cell::new(false) };
}

const NAME_BLOCK_SIZE: usize = 4096;

/// Stores a copy of `bytes` with a NUL behind it until `clear_highlight_names`,
/// returning both the stable C pointer and its safe `NameSpan` index.
pub(super) fn alloc_name_span(bytes: &[u8]) -> (*mut u8, NameSpan) {
    let size = bytes.len() + 1;
    HIGHLIGHT_NAMES.with_borrow_mut(|blocks| {
        if blocks
            .last()
            .is_none_or(|block| block.capacity() - block.len() < size)
        {
            blocks.push(Vec::with_capacity(size.max(NAME_BLOCK_SIZE)));
        }
        let block_idx = blocks.len() - 1;
        let block = blocks.last_mut().expect("a block was just added");
        let start = block.len();
        block.extend_from_slice(bytes);
        block.push(0);
        (
            block.as_mut_ptr().wrapping_add(start),
            NameSpan {
                block: block_idx,
                start,
                len: bytes.len(),
            },
        )
    })
}

/// Stores a copy of `bytes` with a NUL behind it until `clear_highlight_names`.
pub(super) fn alloc_name_bytes(bytes: &[u8]) -> *mut u8 {
    alloc_name_span(bytes).0
}

pub(super) fn clear_highlight_names() {
    HIGHLIGHT_NAMES.take();
}

pub(super) fn groups_len() -> i32 {
    HIGHLIGHT_GROUPS.with(|g| g.borrow().len() as i32)
}

pub(super) fn get_group(index: i32) -> Group {
    HIGHLIGHT_GROUPS.with(|g| g.borrow()[index as usize].group)
}

pub(super) fn group_name_ptr_len(index: i32) -> (*mut u8, usize) {
    HIGHLIGHT_GROUPS.with(|g| {
        let slot = g.borrow()[index as usize];
        (slot.group.name, slot.name_span.len)
    })
}

/// Copies group `index`'s name into `buf` (highlight names are capped at 200 bytes),
/// releasing all thread-local borrows before returning so callers can invoke callbacks safely.
pub(super) fn copy_group_name(index: i32, buf: &mut [u8; 200]) -> &[u8] {
    let span = HIGHLIGHT_GROUPS.with(|g| g.borrow()[index as usize].name_span);
    if span.len == 0 {
        return &[];
    }
    let len = span.len.min(buf.len());
    HIGHLIGHT_NAMES.with_borrow(|blocks| {
        buf[..len].copy_from_slice(&blocks[span.block][span.start..span.start + len]);
    });
    &buf[..len]
}

pub(super) fn set_group(index: i32, value: Group) {
    HIGHLIGHT_GROUPS.with(|g| {
        g.borrow_mut()[index as usize].group = value;
    });
}

pub(super) fn update_group<R>(index: i32, f: impl FnOnce(&mut Group) -> R) -> R {
    HIGHLIGHT_GROUPS.with(|g| f(&mut g.borrow_mut()[index as usize].group))
}

pub(super) fn push_group_with_name_span(value: Group, name_span: NameSpan) -> i32 {
    HIGHLIGHT_GROUPS.with(|g| {
        let mut groups = g.borrow_mut();
        if groups.is_empty() {
            groups.reserve(450);
        }
        groups.push(GroupSlot {
            group: value,
            name_span,
        });
        groups.len() as i32
    })
}

pub(super) fn ensure_group_len(min_len: usize) {
    HIGHLIGHT_GROUPS.with(|g| {
        let mut groups = g.borrow_mut();
        if groups.len() < min_len {
            groups.resize(min_len, GroupSlot::zeroed());
        }
    });
}

pub(super) fn truncate_groups(len: usize) {
    HIGHLIGHT_GROUPS.with(|g| {
        g.borrow_mut().truncate(len);
    });
}

pub(super) fn clear_groups() {
    HIGHLIGHT_GROUPS.with(|g| {
        let mut groups = g.borrow_mut();
        groups.clear();
        groups.shrink_to_fit();
    });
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

pub static color_name_table: [ColorName; 707] = [
    ColorName {
        name: c"AliceBlue",
        color: 0xf0f8ff,
    },
    ColorName {
        name: c"AntiqueWhite",
        color: 0xfaebd7,
    },
    ColorName {
        name: c"AntiqueWhite1",
        color: 0xffefdb,
    },
    ColorName {
        name: c"AntiqueWhite2",
        color: 0xeedfcc,
    },
    ColorName {
        name: c"AntiqueWhite3",
        color: 0xcdc0b0,
    },
    ColorName {
        name: c"AntiqueWhite4",
        color: 0x8b8378,
    },
    ColorName {
        name: c"Aqua",
        color: 0x00ffff,
    },
    ColorName {
        name: c"Aquamarine",
        color: 0x7fffd4,
    },
    ColorName {
        name: c"Aquamarine1",
        color: 0x7fffd4,
    },
    ColorName {
        name: c"Aquamarine2",
        color: 0x76eec6,
    },
    ColorName {
        name: c"Aquamarine3",
        color: 0x66cdaa,
    },
    ColorName {
        name: c"Aquamarine4",
        color: 0x458b74,
    },
    ColorName {
        name: c"Azure",
        color: 0xf0ffff,
    },
    ColorName {
        name: c"Azure1",
        color: 0xf0ffff,
    },
    ColorName {
        name: c"Azure2",
        color: 0xe0eeee,
    },
    ColorName {
        name: c"Azure3",
        color: 0xc1cdcd,
    },
    ColorName {
        name: c"Azure4",
        color: 0x838b8b,
    },
    ColorName {
        name: c"Beige",
        color: 0xf5f5dc,
    },
    ColorName {
        name: c"Bisque",
        color: 0xffe4c4,
    },
    ColorName {
        name: c"Bisque1",
        color: 0xffe4c4,
    },
    ColorName {
        name: c"Bisque2",
        color: 0xeed5b7,
    },
    ColorName {
        name: c"Bisque3",
        color: 0xcdb79e,
    },
    ColorName {
        name: c"Bisque4",
        color: 0x8b7d6b,
    },
    ColorName {
        name: c"Black",
        color: 0x000000,
    },
    ColorName {
        name: c"BlanchedAlmond",
        color: 0xffebcd,
    },
    ColorName {
        name: c"Blue",
        color: 0x0000ff,
    },
    ColorName {
        name: c"Blue1",
        color: 0x0000ff,
    },
    ColorName {
        name: c"Blue2",
        color: 0x0000ee,
    },
    ColorName {
        name: c"Blue3",
        color: 0x0000cd,
    },
    ColorName {
        name: c"Blue4",
        color: 0x00008b,
    },
    ColorName {
        name: c"BlueViolet",
        color: 0x8a2be2,
    },
    ColorName {
        name: c"Brown",
        color: 0xa52a2a,
    },
    ColorName {
        name: c"Brown1",
        color: 0xff4040,
    },
    ColorName {
        name: c"Brown2",
        color: 0xee3b3b,
    },
    ColorName {
        name: c"Brown3",
        color: 0xcd3333,
    },
    ColorName {
        name: c"Brown4",
        color: 0x8b2323,
    },
    ColorName {
        name: c"BurlyWood",
        color: 0xdeb887,
    },
    ColorName {
        name: c"Burlywood1",
        color: 0xffd39b,
    },
    ColorName {
        name: c"Burlywood2",
        color: 0xeec591,
    },
    ColorName {
        name: c"Burlywood3",
        color: 0xcdaa7d,
    },
    ColorName {
        name: c"Burlywood4",
        color: 0x8b7355,
    },
    ColorName {
        name: c"CadetBlue",
        color: 0x5f9ea0,
    },
    ColorName {
        name: c"CadetBlue1",
        color: 0x98f5ff,
    },
    ColorName {
        name: c"CadetBlue2",
        color: 0x8ee5ee,
    },
    ColorName {
        name: c"CadetBlue3",
        color: 0x7ac5cd,
    },
    ColorName {
        name: c"CadetBlue4",
        color: 0x53868b,
    },
    ColorName {
        name: c"ChartReuse",
        color: 0x7fff00,
    },
    ColorName {
        name: c"Chartreuse1",
        color: 0x7fff00,
    },
    ColorName {
        name: c"Chartreuse2",
        color: 0x76ee00,
    },
    ColorName {
        name: c"Chartreuse3",
        color: 0x66cd00,
    },
    ColorName {
        name: c"Chartreuse4",
        color: 0x458b00,
    },
    ColorName {
        name: c"Chocolate",
        color: 0xd2691e,
    },
    ColorName {
        name: c"Chocolate1",
        color: 0xff7f24,
    },
    ColorName {
        name: c"Chocolate2",
        color: 0xee7621,
    },
    ColorName {
        name: c"Chocolate3",
        color: 0xcd661d,
    },
    ColorName {
        name: c"Chocolate4",
        color: 0x8b4513,
    },
    ColorName {
        name: c"Coral",
        color: 0xff7f50,
    },
    ColorName {
        name: c"Coral1",
        color: 0xff7256,
    },
    ColorName {
        name: c"Coral2",
        color: 0xee6a50,
    },
    ColorName {
        name: c"Coral3",
        color: 0xcd5b45,
    },
    ColorName {
        name: c"Coral4",
        color: 0x8b3e2f,
    },
    ColorName {
        name: c"CornFlowerBlue",
        color: 0x6495ed,
    },
    ColorName {
        name: c"Cornsilk",
        color: 0xfff8dc,
    },
    ColorName {
        name: c"Cornsilk1",
        color: 0xfff8dc,
    },
    ColorName {
        name: c"Cornsilk2",
        color: 0xeee8cd,
    },
    ColorName {
        name: c"Cornsilk3",
        color: 0xcdc8b1,
    },
    ColorName {
        name: c"Cornsilk4",
        color: 0x8b8878,
    },
    ColorName {
        name: c"Crimson",
        color: 0xdc143c,
    },
    ColorName {
        name: c"Cyan",
        color: 0x00ffff,
    },
    ColorName {
        name: c"Cyan1",
        color: 0x00ffff,
    },
    ColorName {
        name: c"Cyan2",
        color: 0x00eeee,
    },
    ColorName {
        name: c"Cyan3",
        color: 0x00cdcd,
    },
    ColorName {
        name: c"Cyan4",
        color: 0x008b8b,
    },
    ColorName {
        name: c"DarkBlue",
        color: 0x00008b,
    },
    ColorName {
        name: c"DarkCyan",
        color: 0x008b8b,
    },
    ColorName {
        name: c"DarkGoldenrod",
        color: 0xb8860b,
    },
    ColorName {
        name: c"DarkGoldenrod1",
        color: 0xffb90f,
    },
    ColorName {
        name: c"DarkGoldenrod2",
        color: 0xeead0e,
    },
    ColorName {
        name: c"DarkGoldenrod3",
        color: 0xcd950c,
    },
    ColorName {
        name: c"DarkGoldenrod4",
        color: 0x8b6508,
    },
    ColorName {
        name: c"DarkGray",
        color: 0xa9a9a9,
    },
    ColorName {
        name: c"DarkGreen",
        color: 0x006400,
    },
    ColorName {
        name: c"DarkGrey",
        color: 0xa9a9a9,
    },
    ColorName {
        name: c"DarkKhaki",
        color: 0xbdb76b,
    },
    ColorName {
        name: c"DarkMagenta",
        color: 0x8b008b,
    },
    ColorName {
        name: c"DarkOliveGreen",
        color: 0x556b2f,
    },
    ColorName {
        name: c"DarkOliveGreen1",
        color: 0xcaff70,
    },
    ColorName {
        name: c"DarkOliveGreen2",
        color: 0xbcee68,
    },
    ColorName {
        name: c"DarkOliveGreen3",
        color: 0xa2cd5a,
    },
    ColorName {
        name: c"DarkOliveGreen4",
        color: 0x6e8b3d,
    },
    ColorName {
        name: c"DarkOrange",
        color: 0xff8c00,
    },
    ColorName {
        name: c"DarkOrange1",
        color: 0xff7f00,
    },
    ColorName {
        name: c"DarkOrange2",
        color: 0xee7600,
    },
    ColorName {
        name: c"DarkOrange3",
        color: 0xcd6600,
    },
    ColorName {
        name: c"DarkOrange4",
        color: 0x8b4500,
    },
    ColorName {
        name: c"DarkOrchid",
        color: 0x9932cc,
    },
    ColorName {
        name: c"DarkOrchid1",
        color: 0xbf3eff,
    },
    ColorName {
        name: c"DarkOrchid2",
        color: 0xb23aee,
    },
    ColorName {
        name: c"DarkOrchid3",
        color: 0x9a32cd,
    },
    ColorName {
        name: c"DarkOrchid4",
        color: 0x68228b,
    },
    ColorName {
        name: c"DarkRed",
        color: 0x8b0000,
    },
    ColorName {
        name: c"DarkSalmon",
        color: 0xe9967a,
    },
    ColorName {
        name: c"DarkSeaGreen",
        color: 0x8fbc8f,
    },
    ColorName {
        name: c"DarkSeaGreen1",
        color: 0xc1ffc1,
    },
    ColorName {
        name: c"DarkSeaGreen2",
        color: 0xb4eeb4,
    },
    ColorName {
        name: c"DarkSeaGreen3",
        color: 0x9bcd9b,
    },
    ColorName {
        name: c"DarkSeaGreen4",
        color: 0x698b69,
    },
    ColorName {
        name: c"DarkSlateBlue",
        color: 0x483d8b,
    },
    ColorName {
        name: c"DarkSlateGray",
        color: 0x2f4f4f,
    },
    ColorName {
        name: c"DarkSlateGray1",
        color: 0x97ffff,
    },
    ColorName {
        name: c"DarkSlateGray2",
        color: 0x8deeee,
    },
    ColorName {
        name: c"DarkSlateGray3",
        color: 0x79cdcd,
    },
    ColorName {
        name: c"DarkSlateGray4",
        color: 0x528b8b,
    },
    ColorName {
        name: c"DarkSlateGrey",
        color: 0x2f4f4f,
    },
    ColorName {
        name: c"DarkTurquoise",
        color: 0x00ced1,
    },
    ColorName {
        name: c"DarkViolet",
        color: 0x9400d3,
    },
    ColorName {
        name: c"DarkYellow",
        color: 0xbbbb00,
    },
    ColorName {
        name: c"DeepPink",
        color: 0xff1493,
    },
    ColorName {
        name: c"DeepPink1",
        color: 0xff1493,
    },
    ColorName {
        name: c"DeepPink2",
        color: 0xee1289,
    },
    ColorName {
        name: c"DeepPink3",
        color: 0xcd1076,
    },
    ColorName {
        name: c"DeepPink4",
        color: 0x8b0a50,
    },
    ColorName {
        name: c"DeepSkyBlue",
        color: 0x00bfff,
    },
    ColorName {
        name: c"DeepSkyBlue1",
        color: 0x00bfff,
    },
    ColorName {
        name: c"DeepSkyBlue2",
        color: 0x00b2ee,
    },
    ColorName {
        name: c"DeepSkyBlue3",
        color: 0x009acd,
    },
    ColorName {
        name: c"DeepSkyBlue4",
        color: 0x00688b,
    },
    ColorName {
        name: c"DimGray",
        color: 0x696969,
    },
    ColorName {
        name: c"DimGrey",
        color: 0x696969,
    },
    ColorName {
        name: c"DodgerBlue",
        color: 0x1e90ff,
    },
    ColorName {
        name: c"DodgerBlue1",
        color: 0x1e90ff,
    },
    ColorName {
        name: c"DodgerBlue2",
        color: 0x1c86ee,
    },
    ColorName {
        name: c"DodgerBlue3",
        color: 0x1874cd,
    },
    ColorName {
        name: c"DodgerBlue4",
        color: 0x104e8b,
    },
    ColorName {
        name: c"Firebrick",
        color: 0xb22222,
    },
    ColorName {
        name: c"Firebrick1",
        color: 0xff3030,
    },
    ColorName {
        name: c"Firebrick2",
        color: 0xee2c2c,
    },
    ColorName {
        name: c"Firebrick3",
        color: 0xcd2626,
    },
    ColorName {
        name: c"Firebrick4",
        color: 0x8b1a1a,
    },
    ColorName {
        name: c"FloralWhite",
        color: 0xfffaf0,
    },
    ColorName {
        name: c"ForestGreen",
        color: 0x228b22,
    },
    ColorName {
        name: c"Fuchsia",
        color: 0xff00ff,
    },
    ColorName {
        name: c"Gainsboro",
        color: 0xdcdcdc,
    },
    ColorName {
        name: c"GhostWhite",
        color: 0xf8f8ff,
    },
    ColorName {
        name: c"Gold",
        color: 0xffd700,
    },
    ColorName {
        name: c"Gold1",
        color: 0xffd700,
    },
    ColorName {
        name: c"Gold2",
        color: 0xeec900,
    },
    ColorName {
        name: c"Gold3",
        color: 0xcdad00,
    },
    ColorName {
        name: c"Gold4",
        color: 0x8b7500,
    },
    ColorName {
        name: c"Goldenrod",
        color: 0xdaa520,
    },
    ColorName {
        name: c"Goldenrod1",
        color: 0xffc125,
    },
    ColorName {
        name: c"Goldenrod2",
        color: 0xeeb422,
    },
    ColorName {
        name: c"Goldenrod3",
        color: 0xcd9b1d,
    },
    ColorName {
        name: c"Goldenrod4",
        color: 0x8b6914,
    },
    ColorName {
        name: c"Gray",
        color: 0x808080,
    },
    ColorName {
        name: c"Gray0",
        color: 0x000000,
    },
    ColorName {
        name: c"Gray1",
        color: 0x030303,
    },
    ColorName {
        name: c"Gray10",
        color: 0x1a1a1a,
    },
    ColorName {
        name: c"Gray100",
        color: 0xffffff,
    },
    ColorName {
        name: c"Gray11",
        color: 0x1c1c1c,
    },
    ColorName {
        name: c"Gray12",
        color: 0x1f1f1f,
    },
    ColorName {
        name: c"Gray13",
        color: 0x212121,
    },
    ColorName {
        name: c"Gray14",
        color: 0x242424,
    },
    ColorName {
        name: c"Gray15",
        color: 0x262626,
    },
    ColorName {
        name: c"Gray16",
        color: 0x292929,
    },
    ColorName {
        name: c"Gray17",
        color: 0x2b2b2b,
    },
    ColorName {
        name: c"Gray18",
        color: 0x2e2e2e,
    },
    ColorName {
        name: c"Gray19",
        color: 0x303030,
    },
    ColorName {
        name: c"Gray2",
        color: 0x050505,
    },
    ColorName {
        name: c"Gray20",
        color: 0x333333,
    },
    ColorName {
        name: c"Gray21",
        color: 0x363636,
    },
    ColorName {
        name: c"Gray22",
        color: 0x383838,
    },
    ColorName {
        name: c"Gray23",
        color: 0x3b3b3b,
    },
    ColorName {
        name: c"Gray24",
        color: 0x3d3d3d,
    },
    ColorName {
        name: c"Gray25",
        color: 0x404040,
    },
    ColorName {
        name: c"Gray26",
        color: 0x424242,
    },
    ColorName {
        name: c"Gray27",
        color: 0x454545,
    },
    ColorName {
        name: c"Gray28",
        color: 0x474747,
    },
    ColorName {
        name: c"Gray29",
        color: 0x4a4a4a,
    },
    ColorName {
        name: c"Gray3",
        color: 0x080808,
    },
    ColorName {
        name: c"Gray30",
        color: 0x4d4d4d,
    },
    ColorName {
        name: c"Gray31",
        color: 0x4f4f4f,
    },
    ColorName {
        name: c"Gray32",
        color: 0x525252,
    },
    ColorName {
        name: c"Gray33",
        color: 0x545454,
    },
    ColorName {
        name: c"Gray34",
        color: 0x575757,
    },
    ColorName {
        name: c"Gray35",
        color: 0x595959,
    },
    ColorName {
        name: c"Gray36",
        color: 0x5c5c5c,
    },
    ColorName {
        name: c"Gray37",
        color: 0x5e5e5e,
    },
    ColorName {
        name: c"Gray38",
        color: 0x616161,
    },
    ColorName {
        name: c"Gray39",
        color: 0x636363,
    },
    ColorName {
        name: c"Gray4",
        color: 0x0a0a0a,
    },
    ColorName {
        name: c"Gray40",
        color: 0x666666,
    },
    ColorName {
        name: c"Gray41",
        color: 0x696969,
    },
    ColorName {
        name: c"Gray42",
        color: 0x6b6b6b,
    },
    ColorName {
        name: c"Gray43",
        color: 0x6e6e6e,
    },
    ColorName {
        name: c"Gray44",
        color: 0x707070,
    },
    ColorName {
        name: c"Gray45",
        color: 0x737373,
    },
    ColorName {
        name: c"Gray46",
        color: 0x757575,
    },
    ColorName {
        name: c"Gray47",
        color: 0x787878,
    },
    ColorName {
        name: c"Gray48",
        color: 0x7a7a7a,
    },
    ColorName {
        name: c"Gray49",
        color: 0x7d7d7d,
    },
    ColorName {
        name: c"Gray5",
        color: 0x0d0d0d,
    },
    ColorName {
        name: c"Gray50",
        color: 0x7f7f7f,
    },
    ColorName {
        name: c"Gray51",
        color: 0x828282,
    },
    ColorName {
        name: c"Gray52",
        color: 0x858585,
    },
    ColorName {
        name: c"Gray53",
        color: 0x878787,
    },
    ColorName {
        name: c"Gray54",
        color: 0x8a8a8a,
    },
    ColorName {
        name: c"Gray55",
        color: 0x8c8c8c,
    },
    ColorName {
        name: c"Gray56",
        color: 0x8f8f8f,
    },
    ColorName {
        name: c"Gray57",
        color: 0x919191,
    },
    ColorName {
        name: c"Gray58",
        color: 0x949494,
    },
    ColorName {
        name: c"Gray59",
        color: 0x969696,
    },
    ColorName {
        name: c"Gray6",
        color: 0x0f0f0f,
    },
    ColorName {
        name: c"Gray60",
        color: 0x999999,
    },
    ColorName {
        name: c"Gray61",
        color: 0x9c9c9c,
    },
    ColorName {
        name: c"Gray62",
        color: 0x9e9e9e,
    },
    ColorName {
        name: c"Gray63",
        color: 0xa1a1a1,
    },
    ColorName {
        name: c"Gray64",
        color: 0xa3a3a3,
    },
    ColorName {
        name: c"Gray65",
        color: 0xa6a6a6,
    },
    ColorName {
        name: c"Gray66",
        color: 0xa8a8a8,
    },
    ColorName {
        name: c"Gray67",
        color: 0xababab,
    },
    ColorName {
        name: c"Gray68",
        color: 0xadadad,
    },
    ColorName {
        name: c"Gray69",
        color: 0xb0b0b0,
    },
    ColorName {
        name: c"Gray7",
        color: 0x121212,
    },
    ColorName {
        name: c"Gray70",
        color: 0xb3b3b3,
    },
    ColorName {
        name: c"Gray71",
        color: 0xb5b5b5,
    },
    ColorName {
        name: c"Gray72",
        color: 0xb8b8b8,
    },
    ColorName {
        name: c"Gray73",
        color: 0xbababa,
    },
    ColorName {
        name: c"Gray74",
        color: 0xbdbdbd,
    },
    ColorName {
        name: c"Gray75",
        color: 0xbfbfbf,
    },
    ColorName {
        name: c"Gray76",
        color: 0xc2c2c2,
    },
    ColorName {
        name: c"Gray77",
        color: 0xc4c4c4,
    },
    ColorName {
        name: c"Gray78",
        color: 0xc7c7c7,
    },
    ColorName {
        name: c"Gray79",
        color: 0xc9c9c9,
    },
    ColorName {
        name: c"Gray8",
        color: 0x141414,
    },
    ColorName {
        name: c"Gray80",
        color: 0xcccccc,
    },
    ColorName {
        name: c"Gray81",
        color: 0xcfcfcf,
    },
    ColorName {
        name: c"Gray82",
        color: 0xd1d1d1,
    },
    ColorName {
        name: c"Gray83",
        color: 0xd4d4d4,
    },
    ColorName {
        name: c"Gray84",
        color: 0xd6d6d6,
    },
    ColorName {
        name: c"Gray85",
        color: 0xd9d9d9,
    },
    ColorName {
        name: c"Gray86",
        color: 0xdbdbdb,
    },
    ColorName {
        name: c"Gray87",
        color: 0xdedede,
    },
    ColorName {
        name: c"Gray88",
        color: 0xe0e0e0,
    },
    ColorName {
        name: c"Gray89",
        color: 0xe3e3e3,
    },
    ColorName {
        name: c"Gray9",
        color: 0x171717,
    },
    ColorName {
        name: c"Gray90",
        color: 0xe5e5e5,
    },
    ColorName {
        name: c"Gray91",
        color: 0xe8e8e8,
    },
    ColorName {
        name: c"Gray92",
        color: 0xebebeb,
    },
    ColorName {
        name: c"Gray93",
        color: 0xededed,
    },
    ColorName {
        name: c"Gray94",
        color: 0xf0f0f0,
    },
    ColorName {
        name: c"Gray95",
        color: 0xf2f2f2,
    },
    ColorName {
        name: c"Gray96",
        color: 0xf5f5f5,
    },
    ColorName {
        name: c"Gray97",
        color: 0xf7f7f7,
    },
    ColorName {
        name: c"Gray98",
        color: 0xfafafa,
    },
    ColorName {
        name: c"Gray99",
        color: 0xfcfcfc,
    },
    ColorName {
        name: c"Green",
        color: 0x008000,
    },
    ColorName {
        name: c"Green1",
        color: 0x00ff00,
    },
    ColorName {
        name: c"Green2",
        color: 0x00ee00,
    },
    ColorName {
        name: c"Green3",
        color: 0x00cd00,
    },
    ColorName {
        name: c"Green4",
        color: 0x008b00,
    },
    ColorName {
        name: c"GreenYellow",
        color: 0xadff2f,
    },
    ColorName {
        name: c"Grey",
        color: 0x808080,
    },
    ColorName {
        name: c"Grey0",
        color: 0x000000,
    },
    ColorName {
        name: c"Grey1",
        color: 0x030303,
    },
    ColorName {
        name: c"Grey10",
        color: 0x1a1a1a,
    },
    ColorName {
        name: c"Grey100",
        color: 0xffffff,
    },
    ColorName {
        name: c"Grey11",
        color: 0x1c1c1c,
    },
    ColorName {
        name: c"Grey12",
        color: 0x1f1f1f,
    },
    ColorName {
        name: c"Grey13",
        color: 0x212121,
    },
    ColorName {
        name: c"Grey14",
        color: 0x242424,
    },
    ColorName {
        name: c"Grey15",
        color: 0x262626,
    },
    ColorName {
        name: c"Grey16",
        color: 0x292929,
    },
    ColorName {
        name: c"Grey17",
        color: 0x2b2b2b,
    },
    ColorName {
        name: c"Grey18",
        color: 0x2e2e2e,
    },
    ColorName {
        name: c"Grey19",
        color: 0x303030,
    },
    ColorName {
        name: c"Grey2",
        color: 0x050505,
    },
    ColorName {
        name: c"Grey20",
        color: 0x333333,
    },
    ColorName {
        name: c"Grey21",
        color: 0x363636,
    },
    ColorName {
        name: c"Grey22",
        color: 0x383838,
    },
    ColorName {
        name: c"Grey23",
        color: 0x3b3b3b,
    },
    ColorName {
        name: c"Grey24",
        color: 0x3d3d3d,
    },
    ColorName {
        name: c"Grey25",
        color: 0x404040,
    },
    ColorName {
        name: c"Grey26",
        color: 0x424242,
    },
    ColorName {
        name: c"Grey27",
        color: 0x454545,
    },
    ColorName {
        name: c"Grey28",
        color: 0x474747,
    },
    ColorName {
        name: c"Grey29",
        color: 0x4a4a4a,
    },
    ColorName {
        name: c"Grey3",
        color: 0x080808,
    },
    ColorName {
        name: c"Grey30",
        color: 0x4d4d4d,
    },
    ColorName {
        name: c"Grey31",
        color: 0x4f4f4f,
    },
    ColorName {
        name: c"Grey32",
        color: 0x525252,
    },
    ColorName {
        name: c"Grey33",
        color: 0x545454,
    },
    ColorName {
        name: c"Grey34",
        color: 0x575757,
    },
    ColorName {
        name: c"Grey35",
        color: 0x595959,
    },
    ColorName {
        name: c"Grey36",
        color: 0x5c5c5c,
    },
    ColorName {
        name: c"Grey37",
        color: 0x5e5e5e,
    },
    ColorName {
        name: c"Grey38",
        color: 0x616161,
    },
    ColorName {
        name: c"Grey39",
        color: 0x636363,
    },
    ColorName {
        name: c"Grey4",
        color: 0x0a0a0a,
    },
    ColorName {
        name: c"Grey40",
        color: 0x666666,
    },
    ColorName {
        name: c"Grey41",
        color: 0x696969,
    },
    ColorName {
        name: c"Grey42",
        color: 0x6b6b6b,
    },
    ColorName {
        name: c"Grey43",
        color: 0x6e6e6e,
    },
    ColorName {
        name: c"Grey44",
        color: 0x707070,
    },
    ColorName {
        name: c"Grey45",
        color: 0x737373,
    },
    ColorName {
        name: c"Grey46",
        color: 0x757575,
    },
    ColorName {
        name: c"Grey47",
        color: 0x787878,
    },
    ColorName {
        name: c"Grey48",
        color: 0x7a7a7a,
    },
    ColorName {
        name: c"Grey49",
        color: 0x7d7d7d,
    },
    ColorName {
        name: c"Grey5",
        color: 0x0d0d0d,
    },
    ColorName {
        name: c"Grey50",
        color: 0x7f7f7f,
    },
    ColorName {
        name: c"Grey51",
        color: 0x828282,
    },
    ColorName {
        name: c"Grey52",
        color: 0x858585,
    },
    ColorName {
        name: c"Grey53",
        color: 0x878787,
    },
    ColorName {
        name: c"Grey54",
        color: 0x8a8a8a,
    },
    ColorName {
        name: c"Grey55",
        color: 0x8c8c8c,
    },
    ColorName {
        name: c"Grey56",
        color: 0x8f8f8f,
    },
    ColorName {
        name: c"Grey57",
        color: 0x919191,
    },
    ColorName {
        name: c"Grey58",
        color: 0x949494,
    },
    ColorName {
        name: c"Grey59",
        color: 0x969696,
    },
    ColorName {
        name: c"Grey6",
        color: 0x0f0f0f,
    },
    ColorName {
        name: c"Grey60",
        color: 0x999999,
    },
    ColorName {
        name: c"Grey61",
        color: 0x9c9c9c,
    },
    ColorName {
        name: c"Grey62",
        color: 0x9e9e9e,
    },
    ColorName {
        name: c"Grey63",
        color: 0xa1a1a1,
    },
    ColorName {
        name: c"Grey64",
        color: 0xa3a3a3,
    },
    ColorName {
        name: c"Grey65",
        color: 0xa6a6a6,
    },
    ColorName {
        name: c"Grey66",
        color: 0xa8a8a8,
    },
    ColorName {
        name: c"Grey67",
        color: 0xababab,
    },
    ColorName {
        name: c"Grey68",
        color: 0xadadad,
    },
    ColorName {
        name: c"Grey69",
        color: 0xb0b0b0,
    },
    ColorName {
        name: c"Grey7",
        color: 0x121212,
    },
    ColorName {
        name: c"Grey70",
        color: 0xb3b3b3,
    },
    ColorName {
        name: c"Grey71",
        color: 0xb5b5b5,
    },
    ColorName {
        name: c"Grey72",
        color: 0xb8b8b8,
    },
    ColorName {
        name: c"Grey73",
        color: 0xbababa,
    },
    ColorName {
        name: c"Grey74",
        color: 0xbdbdbd,
    },
    ColorName {
        name: c"Grey75",
        color: 0xbfbfbf,
    },
    ColorName {
        name: c"Grey76",
        color: 0xc2c2c2,
    },
    ColorName {
        name: c"Grey77",
        color: 0xc4c4c4,
    },
    ColorName {
        name: c"Grey78",
        color: 0xc7c7c7,
    },
    ColorName {
        name: c"Grey79",
        color: 0xc9c9c9,
    },
    ColorName {
        name: c"Grey8",
        color: 0x141414,
    },
    ColorName {
        name: c"Grey80",
        color: 0xcccccc,
    },
    ColorName {
        name: c"Grey81",
        color: 0xcfcfcf,
    },
    ColorName {
        name: c"Grey82",
        color: 0xd1d1d1,
    },
    ColorName {
        name: c"Grey83",
        color: 0xd4d4d4,
    },
    ColorName {
        name: c"Grey84",
        color: 0xd6d6d6,
    },
    ColorName {
        name: c"Grey85",
        color: 0xd9d9d9,
    },
    ColorName {
        name: c"Grey86",
        color: 0xdbdbdb,
    },
    ColorName {
        name: c"Grey87",
        color: 0xdedede,
    },
    ColorName {
        name: c"Grey88",
        color: 0xe0e0e0,
    },
    ColorName {
        name: c"Grey89",
        color: 0xe3e3e3,
    },
    ColorName {
        name: c"Grey9",
        color: 0x171717,
    },
    ColorName {
        name: c"Grey90",
        color: 0xe5e5e5,
    },
    ColorName {
        name: c"Grey91",
        color: 0xe8e8e8,
    },
    ColorName {
        name: c"Grey92",
        color: 0xebebeb,
    },
    ColorName {
        name: c"Grey93",
        color: 0xededed,
    },
    ColorName {
        name: c"Grey94",
        color: 0xf0f0f0,
    },
    ColorName {
        name: c"Grey95",
        color: 0xf2f2f2,
    },
    ColorName {
        name: c"Grey96",
        color: 0xf5f5f5,
    },
    ColorName {
        name: c"Grey97",
        color: 0xf7f7f7,
    },
    ColorName {
        name: c"Grey98",
        color: 0xfafafa,
    },
    ColorName {
        name: c"Grey99",
        color: 0xfcfcfc,
    },
    ColorName {
        name: c"Honeydew",
        color: 0xf0fff0,
    },
    ColorName {
        name: c"Honeydew1",
        color: 0xf0fff0,
    },
    ColorName {
        name: c"Honeydew2",
        color: 0xe0eee0,
    },
    ColorName {
        name: c"Honeydew3",
        color: 0xc1cdc1,
    },
    ColorName {
        name: c"Honeydew4",
        color: 0x838b83,
    },
    ColorName {
        name: c"HotPink",
        color: 0xff69b4,
    },
    ColorName {
        name: c"HotPink1",
        color: 0xff6eb4,
    },
    ColorName {
        name: c"HotPink2",
        color: 0xee6aa7,
    },
    ColorName {
        name: c"HotPink3",
        color: 0xcd6090,
    },
    ColorName {
        name: c"HotPink4",
        color: 0x8b3a62,
    },
    ColorName {
        name: c"IndianRed",
        color: 0xcd5c5c,
    },
    ColorName {
        name: c"IndianRed1",
        color: 0xff6a6a,
    },
    ColorName {
        name: c"IndianRed2",
        color: 0xee6363,
    },
    ColorName {
        name: c"IndianRed3",
        color: 0xcd5555,
    },
    ColorName {
        name: c"IndianRed4",
        color: 0x8b3a3a,
    },
    ColorName {
        name: c"Indigo",
        color: 0x4b0082,
    },
    ColorName {
        name: c"Ivory",
        color: 0xfffff0,
    },
    ColorName {
        name: c"Ivory1",
        color: 0xfffff0,
    },
    ColorName {
        name: c"Ivory2",
        color: 0xeeeee0,
    },
    ColorName {
        name: c"Ivory3",
        color: 0xcdcdc1,
    },
    ColorName {
        name: c"Ivory4",
        color: 0x8b8b83,
    },
    ColorName {
        name: c"Khaki",
        color: 0xf0e68c,
    },
    ColorName {
        name: c"Khaki1",
        color: 0xfff68f,
    },
    ColorName {
        name: c"Khaki2",
        color: 0xeee685,
    },
    ColorName {
        name: c"Khaki3",
        color: 0xcdc673,
    },
    ColorName {
        name: c"Khaki4",
        color: 0x8b864e,
    },
    ColorName {
        name: c"Lavender",
        color: 0xe6e6fa,
    },
    ColorName {
        name: c"LavenderBlush",
        color: 0xfff0f5,
    },
    ColorName {
        name: c"LavenderBlush1",
        color: 0xfff0f5,
    },
    ColorName {
        name: c"LavenderBlush2",
        color: 0xeee0e5,
    },
    ColorName {
        name: c"LavenderBlush3",
        color: 0xcdc1c5,
    },
    ColorName {
        name: c"LavenderBlush4",
        color: 0x8b8386,
    },
    ColorName {
        name: c"LawnGreen",
        color: 0x7cfc00,
    },
    ColorName {
        name: c"LemonChiffon",
        color: 0xfffacd,
    },
    ColorName {
        name: c"LemonChiffon1",
        color: 0xfffacd,
    },
    ColorName {
        name: c"LemonChiffon2",
        color: 0xeee9bf,
    },
    ColorName {
        name: c"LemonChiffon3",
        color: 0xcdc9a5,
    },
    ColorName {
        name: c"LemonChiffon4",
        color: 0x8b8970,
    },
    ColorName {
        name: c"LightBlue",
        color: 0xadd8e6,
    },
    ColorName {
        name: c"LightBlue1",
        color: 0xbfefff,
    },
    ColorName {
        name: c"LightBlue2",
        color: 0xb2dfee,
    },
    ColorName {
        name: c"LightBlue3",
        color: 0x9ac0cd,
    },
    ColorName {
        name: c"LightBlue4",
        color: 0x68838b,
    },
    ColorName {
        name: c"LightCoral",
        color: 0xf08080,
    },
    ColorName {
        name: c"LightCyan",
        color: 0xe0ffff,
    },
    ColorName {
        name: c"LightCyan1",
        color: 0xe0ffff,
    },
    ColorName {
        name: c"LightCyan2",
        color: 0xd1eeee,
    },
    ColorName {
        name: c"LightCyan3",
        color: 0xb4cdcd,
    },
    ColorName {
        name: c"LightCyan4",
        color: 0x7a8b8b,
    },
    ColorName {
        name: c"LightGoldenrod",
        color: 0xeedd82,
    },
    ColorName {
        name: c"LightGoldenrod1",
        color: 0xffec8b,
    },
    ColorName {
        name: c"LightGoldenrod2",
        color: 0xeedc82,
    },
    ColorName {
        name: c"LightGoldenrod3",
        color: 0xcdbe70,
    },
    ColorName {
        name: c"LightGoldenrod4",
        color: 0x8b814c,
    },
    ColorName {
        name: c"LightGoldenrodYellow",
        color: 0xfafad2,
    },
    ColorName {
        name: c"LightGray",
        color: 0xd3d3d3,
    },
    ColorName {
        name: c"LightGreen",
        color: 0x90ee90,
    },
    ColorName {
        name: c"LightGrey",
        color: 0xd3d3d3,
    },
    ColorName {
        name: c"LightMagenta",
        color: 0xffbbff,
    },
    ColorName {
        name: c"LightPink",
        color: 0xffb6c1,
    },
    ColorName {
        name: c"LightPink1",
        color: 0xffaeb9,
    },
    ColorName {
        name: c"LightPink2",
        color: 0xeea2ad,
    },
    ColorName {
        name: c"LightPink3",
        color: 0xcd8c95,
    },
    ColorName {
        name: c"LightPink4",
        color: 0x8b5f65,
    },
    ColorName {
        name: c"LightRed",
        color: 0xffbbbb,
    },
    ColorName {
        name: c"LightSalmon",
        color: 0xffa07a,
    },
    ColorName {
        name: c"LightSalmon1",
        color: 0xffa07a,
    },
    ColorName {
        name: c"LightSalmon2",
        color: 0xee9572,
    },
    ColorName {
        name: c"LightSalmon3",
        color: 0xcd8162,
    },
    ColorName {
        name: c"LightSalmon4",
        color: 0x8b5742,
    },
    ColorName {
        name: c"LightSeaGreen",
        color: 0x20b2aa,
    },
    ColorName {
        name: c"LightSkyBlue",
        color: 0x87cefa,
    },
    ColorName {
        name: c"LightSkyBlue1",
        color: 0xb0e2ff,
    },
    ColorName {
        name: c"LightSkyBlue2",
        color: 0xa4d3ee,
    },
    ColorName {
        name: c"LightSkyBlue3",
        color: 0x8db6cd,
    },
    ColorName {
        name: c"LightSkyBlue4",
        color: 0x607b8b,
    },
    ColorName {
        name: c"LightSlateBlue",
        color: 0x8470ff,
    },
    ColorName {
        name: c"LightSlateGray",
        color: 0x778899,
    },
    ColorName {
        name: c"LightSlateGrey",
        color: 0x778899,
    },
    ColorName {
        name: c"LightSteelBlue",
        color: 0xb0c4de,
    },
    ColorName {
        name: c"LightSteelBlue1",
        color: 0xcae1ff,
    },
    ColorName {
        name: c"LightSteelBlue2",
        color: 0xbcd2ee,
    },
    ColorName {
        name: c"LightSteelBlue3",
        color: 0xa2b5cd,
    },
    ColorName {
        name: c"LightSteelBlue4",
        color: 0x6e7b8b,
    },
    ColorName {
        name: c"LightYellow",
        color: 0xffffe0,
    },
    ColorName {
        name: c"LightYellow1",
        color: 0xffffe0,
    },
    ColorName {
        name: c"LightYellow2",
        color: 0xeeeed1,
    },
    ColorName {
        name: c"LightYellow3",
        color: 0xcdcdb4,
    },
    ColorName {
        name: c"LightYellow4",
        color: 0x8b8b7a,
    },
    ColorName {
        name: c"Lime",
        color: 0x00ff00,
    },
    ColorName {
        name: c"LimeGreen",
        color: 0x32cd32,
    },
    ColorName {
        name: c"Linen",
        color: 0xfaf0e6,
    },
    ColorName {
        name: c"Magenta",
        color: 0xff00ff,
    },
    ColorName {
        name: c"Magenta1",
        color: 0xff00ff,
    },
    ColorName {
        name: c"Magenta2",
        color: 0xee00ee,
    },
    ColorName {
        name: c"Magenta3",
        color: 0xcd00cd,
    },
    ColorName {
        name: c"Magenta4",
        color: 0x8b008b,
    },
    ColorName {
        name: c"Maroon",
        color: 0x800000,
    },
    ColorName {
        name: c"Maroon1",
        color: 0xff34b3,
    },
    ColorName {
        name: c"Maroon2",
        color: 0xee30a7,
    },
    ColorName {
        name: c"Maroon3",
        color: 0xcd2990,
    },
    ColorName {
        name: c"Maroon4",
        color: 0x8b1c62,
    },
    ColorName {
        name: c"MediumAquamarine",
        color: 0x66cdaa,
    },
    ColorName {
        name: c"MediumBlue",
        color: 0x0000cd,
    },
    ColorName {
        name: c"MediumOrchid",
        color: 0xba55d3,
    },
    ColorName {
        name: c"MediumOrchid1",
        color: 0xe066ff,
    },
    ColorName {
        name: c"MediumOrchid2",
        color: 0xd15fee,
    },
    ColorName {
        name: c"MediumOrchid3",
        color: 0xb452cd,
    },
    ColorName {
        name: c"MediumOrchid4",
        color: 0x7a378b,
    },
    ColorName {
        name: c"MediumPurple",
        color: 0x9370db,
    },
    ColorName {
        name: c"MediumPurple1",
        color: 0xab82ff,
    },
    ColorName {
        name: c"MediumPurple2",
        color: 0x9f79ee,
    },
    ColorName {
        name: c"MediumPurple3",
        color: 0x8968cd,
    },
    ColorName {
        name: c"MediumPurple4",
        color: 0x5d478b,
    },
    ColorName {
        name: c"MediumSeaGreen",
        color: 0x3cb371,
    },
    ColorName {
        name: c"MediumSlateBlue",
        color: 0x7b68ee,
    },
    ColorName {
        name: c"MediumSpringGreen",
        color: 0x00fa9a,
    },
    ColorName {
        name: c"MediumTurquoise",
        color: 0x48d1cc,
    },
    ColorName {
        name: c"MediumVioletRed",
        color: 0xc71585,
    },
    ColorName {
        name: c"MidnightBlue",
        color: 0x191970,
    },
    ColorName {
        name: c"MintCream",
        color: 0xf5fffa,
    },
    ColorName {
        name: c"MistyRose",
        color: 0xffe4e1,
    },
    ColorName {
        name: c"MistyRose1",
        color: 0xffe4e1,
    },
    ColorName {
        name: c"MistyRose2",
        color: 0xeed5d2,
    },
    ColorName {
        name: c"MistyRose3",
        color: 0xcdb7b5,
    },
    ColorName {
        name: c"MistyRose4",
        color: 0x8b7d7b,
    },
    ColorName {
        name: c"Moccasin",
        color: 0xffe4b5,
    },
    ColorName {
        name: c"NavajoWhite",
        color: 0xffdead,
    },
    ColorName {
        name: c"NavajoWhite1",
        color: 0xffdead,
    },
    ColorName {
        name: c"NavajoWhite2",
        color: 0xeecfa1,
    },
    ColorName {
        name: c"NavajoWhite3",
        color: 0xcdb38b,
    },
    ColorName {
        name: c"NavajoWhite4",
        color: 0x8b795e,
    },
    ColorName {
        name: c"Navy",
        color: 0x000080,
    },
    ColorName {
        name: c"NavyBlue",
        color: 0x000080,
    },
    ColorName {
        name: c"NvimDarkBlue",
        color: 0x004c73,
    },
    ColorName {
        name: c"NvimDarkCyan",
        color: 0x007373,
    },
    ColorName {
        name: c"NvimDarkGray1",
        color: 0x07080d,
    },
    ColorName {
        name: c"NvimDarkGray2",
        color: 0x14161b,
    },
    ColorName {
        name: c"NvimDarkGray3",
        color: 0x2c2e33,
    },
    ColorName {
        name: c"NvimDarkGray4",
        color: 0x4f5258,
    },
    ColorName {
        name: c"NvimDarkGreen",
        color: 0x005523,
    },
    ColorName {
        name: c"NvimDarkGrey1",
        color: 0x07080d,
    },
    ColorName {
        name: c"NvimDarkGrey2",
        color: 0x14161b,
    },
    ColorName {
        name: c"NvimDarkGrey3",
        color: 0x2c2e33,
    },
    ColorName {
        name: c"NvimDarkGrey4",
        color: 0x4f5258,
    },
    ColorName {
        name: c"NvimDarkMagenta",
        color: 0x470045,
    },
    ColorName {
        name: c"NvimDarkRed",
        color: 0x590008,
    },
    ColorName {
        name: c"NvimDarkYellow",
        color: 0x6b5300,
    },
    ColorName {
        name: c"NvimLightBlue",
        color: 0xa6dbff,
    },
    ColorName {
        name: c"NvimLightCyan",
        color: 0x8cf8f7,
    },
    ColorName {
        name: c"NvimLightGray1",
        color: 0xeef1f8,
    },
    ColorName {
        name: c"NvimLightGray2",
        color: 0xe0e2ea,
    },
    ColorName {
        name: c"NvimLightGray3",
        color: 0xc4c6cd,
    },
    ColorName {
        name: c"NvimLightGray4",
        color: 0x9b9ea4,
    },
    ColorName {
        name: c"NvimLightGreen",
        color: 0xb3f6c0,
    },
    ColorName {
        name: c"NvimLightGrey1",
        color: 0xeef1f8,
    },
    ColorName {
        name: c"NvimLightGrey2",
        color: 0xe0e2ea,
    },
    ColorName {
        name: c"NvimLightGrey3",
        color: 0xc4c6cd,
    },
    ColorName {
        name: c"NvimLightGrey4",
        color: 0x9b9ea4,
    },
    ColorName {
        name: c"NvimLightMagenta",
        color: 0xffcaff,
    },
    ColorName {
        name: c"NvimLightRed",
        color: 0xffc0b9,
    },
    ColorName {
        name: c"NvimLightYellow",
        color: 0xfce094,
    },
    ColorName {
        name: c"OldLace",
        color: 0xfdf5e6,
    },
    ColorName {
        name: c"Olive",
        color: 0x808000,
    },
    ColorName {
        name: c"OliveDrab",
        color: 0x6b8e23,
    },
    ColorName {
        name: c"OliveDrab1",
        color: 0xc0ff3e,
    },
    ColorName {
        name: c"OliveDrab2",
        color: 0xb3ee3a,
    },
    ColorName {
        name: c"OliveDrab3",
        color: 0x9acd32,
    },
    ColorName {
        name: c"OliveDrab4",
        color: 0x698b22,
    },
    ColorName {
        name: c"Orange",
        color: 0xffa500,
    },
    ColorName {
        name: c"Orange1",
        color: 0xffa500,
    },
    ColorName {
        name: c"Orange2",
        color: 0xee9a00,
    },
    ColorName {
        name: c"Orange3",
        color: 0xcd8500,
    },
    ColorName {
        name: c"Orange4",
        color: 0x8b5a00,
    },
    ColorName {
        name: c"OrangeRed",
        color: 0xff4500,
    },
    ColorName {
        name: c"OrangeRed1",
        color: 0xff4500,
    },
    ColorName {
        name: c"OrangeRed2",
        color: 0xee4000,
    },
    ColorName {
        name: c"OrangeRed3",
        color: 0xcd3700,
    },
    ColorName {
        name: c"OrangeRed4",
        color: 0x8b2500,
    },
    ColorName {
        name: c"Orchid",
        color: 0xda70d6,
    },
    ColorName {
        name: c"Orchid1",
        color: 0xff83fa,
    },
    ColorName {
        name: c"Orchid2",
        color: 0xee7ae9,
    },
    ColorName {
        name: c"Orchid3",
        color: 0xcd69c9,
    },
    ColorName {
        name: c"Orchid4",
        color: 0x8b4789,
    },
    ColorName {
        name: c"PaleGoldenrod",
        color: 0xeee8aa,
    },
    ColorName {
        name: c"PaleGreen",
        color: 0x98fb98,
    },
    ColorName {
        name: c"PaleGreen1",
        color: 0x9aff9a,
    },
    ColorName {
        name: c"PaleGreen2",
        color: 0x90ee90,
    },
    ColorName {
        name: c"PaleGreen3",
        color: 0x7ccd7c,
    },
    ColorName {
        name: c"PaleGreen4",
        color: 0x548b54,
    },
    ColorName {
        name: c"PaleTurquoise",
        color: 0xafeeee,
    },
    ColorName {
        name: c"PaleTurquoise1",
        color: 0xbbffff,
    },
    ColorName {
        name: c"PaleTurquoise2",
        color: 0xaeeeee,
    },
    ColorName {
        name: c"PaleTurquoise3",
        color: 0x96cdcd,
    },
    ColorName {
        name: c"PaleTurquoise4",
        color: 0x668b8b,
    },
    ColorName {
        name: c"PaleVioletRed",
        color: 0xdb7093,
    },
    ColorName {
        name: c"PaleVioletRed1",
        color: 0xff82ab,
    },
    ColorName {
        name: c"PaleVioletRed2",
        color: 0xee799f,
    },
    ColorName {
        name: c"PaleVioletRed3",
        color: 0xcd6889,
    },
    ColorName {
        name: c"PaleVioletRed4",
        color: 0x8b475d,
    },
    ColorName {
        name: c"PapayaWhip",
        color: 0xffefd5,
    },
    ColorName {
        name: c"PeachPuff",
        color: 0xffdab9,
    },
    ColorName {
        name: c"PeachPuff1",
        color: 0xffdab9,
    },
    ColorName {
        name: c"PeachPuff2",
        color: 0xeecbad,
    },
    ColorName {
        name: c"PeachPuff3",
        color: 0xcdaf95,
    },
    ColorName {
        name: c"PeachPuff4",
        color: 0x8b7765,
    },
    ColorName {
        name: c"Peru",
        color: 0xcd853f,
    },
    ColorName {
        name: c"Pink",
        color: 0xffc0cb,
    },
    ColorName {
        name: c"Pink1",
        color: 0xffb5c5,
    },
    ColorName {
        name: c"Pink2",
        color: 0xeea9b8,
    },
    ColorName {
        name: c"Pink3",
        color: 0xcd919e,
    },
    ColorName {
        name: c"Pink4",
        color: 0x8b636c,
    },
    ColorName {
        name: c"Plum",
        color: 0xdda0dd,
    },
    ColorName {
        name: c"Plum1",
        color: 0xffbbff,
    },
    ColorName {
        name: c"Plum2",
        color: 0xeeaeee,
    },
    ColorName {
        name: c"Plum3",
        color: 0xcd96cd,
    },
    ColorName {
        name: c"Plum4",
        color: 0x8b668b,
    },
    ColorName {
        name: c"PowderBlue",
        color: 0xb0e0e6,
    },
    ColorName {
        name: c"Purple",
        color: 0x800080,
    },
    ColorName {
        name: c"Purple1",
        color: 0x9b30ff,
    },
    ColorName {
        name: c"Purple2",
        color: 0x912cee,
    },
    ColorName {
        name: c"Purple3",
        color: 0x7d26cd,
    },
    ColorName {
        name: c"Purple4",
        color: 0x551a8b,
    },
    ColorName {
        name: c"RebeccaPurple",
        color: 0x663399,
    },
    ColorName {
        name: c"Red",
        color: 0xff0000,
    },
    ColorName {
        name: c"Red1",
        color: 0xff0000,
    },
    ColorName {
        name: c"Red2",
        color: 0xee0000,
    },
    ColorName {
        name: c"Red3",
        color: 0xcd0000,
    },
    ColorName {
        name: c"Red4",
        color: 0x8b0000,
    },
    ColorName {
        name: c"RosyBrown",
        color: 0xbc8f8f,
    },
    ColorName {
        name: c"RosyBrown1",
        color: 0xffc1c1,
    },
    ColorName {
        name: c"RosyBrown2",
        color: 0xeeb4b4,
    },
    ColorName {
        name: c"RosyBrown3",
        color: 0xcd9b9b,
    },
    ColorName {
        name: c"RosyBrown4",
        color: 0x8b6969,
    },
    ColorName {
        name: c"RoyalBlue",
        color: 0x4169e1,
    },
    ColorName {
        name: c"RoyalBlue1",
        color: 0x4876ff,
    },
    ColorName {
        name: c"RoyalBlue2",
        color: 0x436eee,
    },
    ColorName {
        name: c"RoyalBlue3",
        color: 0x3a5fcd,
    },
    ColorName {
        name: c"RoyalBlue4",
        color: 0x27408b,
    },
    ColorName {
        name: c"SaddleBrown",
        color: 0x8b4513,
    },
    ColorName {
        name: c"Salmon",
        color: 0xfa8072,
    },
    ColorName {
        name: c"Salmon1",
        color: 0xff8c69,
    },
    ColorName {
        name: c"Salmon2",
        color: 0xee8262,
    },
    ColorName {
        name: c"Salmon3",
        color: 0xcd7054,
    },
    ColorName {
        name: c"Salmon4",
        color: 0x8b4c39,
    },
    ColorName {
        name: c"SandyBrown",
        color: 0xf4a460,
    },
    ColorName {
        name: c"SeaGreen",
        color: 0x2e8b57,
    },
    ColorName {
        name: c"SeaGreen1",
        color: 0x54ff9f,
    },
    ColorName {
        name: c"SeaGreen2",
        color: 0x4eee94,
    },
    ColorName {
        name: c"SeaGreen3",
        color: 0x43cd80,
    },
    ColorName {
        name: c"SeaGreen4",
        color: 0x2e8b57,
    },
    ColorName {
        name: c"SeaShell",
        color: 0xfff5ee,
    },
    ColorName {
        name: c"Seashell1",
        color: 0xfff5ee,
    },
    ColorName {
        name: c"Seashell2",
        color: 0xeee5de,
    },
    ColorName {
        name: c"Seashell3",
        color: 0xcdc5bf,
    },
    ColorName {
        name: c"Seashell4",
        color: 0x8b8682,
    },
    ColorName {
        name: c"Sienna",
        color: 0xa0522d,
    },
    ColorName {
        name: c"Sienna1",
        color: 0xff8247,
    },
    ColorName {
        name: c"Sienna2",
        color: 0xee7942,
    },
    ColorName {
        name: c"Sienna3",
        color: 0xcd6839,
    },
    ColorName {
        name: c"Sienna4",
        color: 0x8b4726,
    },
    ColorName {
        name: c"Silver",
        color: 0xc0c0c0,
    },
    ColorName {
        name: c"SkyBlue",
        color: 0x87ceeb,
    },
    ColorName {
        name: c"SkyBlue1",
        color: 0x87ceff,
    },
    ColorName {
        name: c"SkyBlue2",
        color: 0x7ec0ee,
    },
    ColorName {
        name: c"SkyBlue3",
        color: 0x6ca6cd,
    },
    ColorName {
        name: c"SkyBlue4",
        color: 0x4a708b,
    },
    ColorName {
        name: c"SlateBlue",
        color: 0x6a5acd,
    },
    ColorName {
        name: c"SlateBlue1",
        color: 0x836fff,
    },
    ColorName {
        name: c"SlateBlue2",
        color: 0x7a67ee,
    },
    ColorName {
        name: c"SlateBlue3",
        color: 0x6959cd,
    },
    ColorName {
        name: c"SlateBlue4",
        color: 0x473c8b,
    },
    ColorName {
        name: c"SlateGray",
        color: 0x708090,
    },
    ColorName {
        name: c"SlateGray1",
        color: 0xc6e2ff,
    },
    ColorName {
        name: c"SlateGray2",
        color: 0xb9d3ee,
    },
    ColorName {
        name: c"SlateGray3",
        color: 0x9fb6cd,
    },
    ColorName {
        name: c"SlateGray4",
        color: 0x6c7b8b,
    },
    ColorName {
        name: c"SlateGrey",
        color: 0x708090,
    },
    ColorName {
        name: c"Snow",
        color: 0xfffafa,
    },
    ColorName {
        name: c"Snow1",
        color: 0xfffafa,
    },
    ColorName {
        name: c"Snow2",
        color: 0xeee9e9,
    },
    ColorName {
        name: c"Snow3",
        color: 0xcdc9c9,
    },
    ColorName {
        name: c"Snow4",
        color: 0x8b8989,
    },
    ColorName {
        name: c"SpringGreen",
        color: 0x00ff7f,
    },
    ColorName {
        name: c"SpringGreen1",
        color: 0x00ff7f,
    },
    ColorName {
        name: c"SpringGreen2",
        color: 0x00ee76,
    },
    ColorName {
        name: c"SpringGreen3",
        color: 0x00cd66,
    },
    ColorName {
        name: c"SpringGreen4",
        color: 0x008b45,
    },
    ColorName {
        name: c"SteelBlue",
        color: 0x4682b4,
    },
    ColorName {
        name: c"SteelBlue1",
        color: 0x63b8ff,
    },
    ColorName {
        name: c"SteelBlue2",
        color: 0x5cacee,
    },
    ColorName {
        name: c"SteelBlue3",
        color: 0x4f94cd,
    },
    ColorName {
        name: c"SteelBlue4",
        color: 0x36648b,
    },
    ColorName {
        name: c"Tan",
        color: 0xd2b48c,
    },
    ColorName {
        name: c"Tan1",
        color: 0xffa54f,
    },
    ColorName {
        name: c"Tan2",
        color: 0xee9a49,
    },
    ColorName {
        name: c"Tan3",
        color: 0xcd853f,
    },
    ColorName {
        name: c"Tan4",
        color: 0x8b5a2b,
    },
    ColorName {
        name: c"Teal",
        color: 0x008080,
    },
    ColorName {
        name: c"Thistle",
        color: 0xd8bfd8,
    },
    ColorName {
        name: c"Thistle1",
        color: 0xffe1ff,
    },
    ColorName {
        name: c"Thistle2",
        color: 0xeed2ee,
    },
    ColorName {
        name: c"Thistle3",
        color: 0xcdb5cd,
    },
    ColorName {
        name: c"Thistle4",
        color: 0x8b7b8b,
    },
    ColorName {
        name: c"Tomato",
        color: 0xff6347,
    },
    ColorName {
        name: c"Tomato1",
        color: 0xff6347,
    },
    ColorName {
        name: c"Tomato2",
        color: 0xee5c42,
    },
    ColorName {
        name: c"Tomato3",
        color: 0xcd4f39,
    },
    ColorName {
        name: c"Tomato4",
        color: 0x8b3626,
    },
    ColorName {
        name: c"Turquoise",
        color: 0x40e0d0,
    },
    ColorName {
        name: c"Turquoise1",
        color: 0x00f5ff,
    },
    ColorName {
        name: c"Turquoise2",
        color: 0x00e5ee,
    },
    ColorName {
        name: c"Turquoise3",
        color: 0x00c5cd,
    },
    ColorName {
        name: c"Turquoise4",
        color: 0x00868b,
    },
    ColorName {
        name: c"Violet",
        color: 0xee82ee,
    },
    ColorName {
        name: c"VioletRed",
        color: 0xd02090,
    },
    ColorName {
        name: c"VioletRed1",
        color: 0xff3e96,
    },
    ColorName {
        name: c"VioletRed2",
        color: 0xee3a8c,
    },
    ColorName {
        name: c"VioletRed3",
        color: 0xcd3278,
    },
    ColorName {
        name: c"VioletRed4",
        color: 0x8b2252,
    },
    ColorName {
        name: c"WebGray",
        color: 0x808080,
    },
    ColorName {
        name: c"WebGreen",
        color: 0x008000,
    },
    ColorName {
        name: c"WebGrey",
        color: 0x808080,
    },
    ColorName {
        name: c"WebMaroon",
        color: 0x800000,
    },
    ColorName {
        name: c"WebPurple",
        color: 0x800080,
    },
    ColorName {
        name: c"Wheat",
        color: 0xf5deb3,
    },
    ColorName {
        name: c"Wheat1",
        color: 0xffe7ba,
    },
    ColorName {
        name: c"Wheat2",
        color: 0xeed8ae,
    },
    ColorName {
        name: c"Wheat3",
        color: 0xcdba96,
    },
    ColorName {
        name: c"Wheat4",
        color: 0x8b7e66,
    },
    ColorName {
        name: c"White",
        color: 0xffffff,
    },
    ColorName {
        name: c"WhiteSmoke",
        color: 0xf5f5f5,
    },
    ColorName {
        name: c"X11Gray",
        color: 0xbebebe,
    },
    ColorName {
        name: c"X11Green",
        color: 0x00ff00,
    },
    ColorName {
        name: c"X11Grey",
        color: 0xbebebe,
    },
    ColorName {
        name: c"X11Maroon",
        color: 0xb03060,
    },
    ColorName {
        name: c"X11Purple",
        color: 0xa020f0,
    },
    ColorName {
        name: c"Yellow",
        color: 0xffff00,
    },
    ColorName {
        name: c"Yellow1",
        color: 0xffff00,
    },
    ColorName {
        name: c"Yellow2",
        color: 0xeeee00,
    },
    ColorName {
        name: c"Yellow3",
        color: 0xcdcd00,
    },
    ColorName {
        name: c"Yellow4",
        color: 0x8b8b00,
    },
    ColorName {
        name: c"YellowGreen",
        color: 0x9acd32,
    },
];

// Lookup tables and safe helpers previously owned by `highlight_group.c`.

pub(super) const HL_ATTR_ENTRIES: [(&[u8], i32); 18] = [
    (b"bold", HL_BOLD),
    (b"standout", HL_STANDOUT),
    (b"underline", HL_UNDERLINE),
    (b"undercurl", HL_UNDERCURL),
    (b"underdouble", HL_UNDERDOUBLE),
    (b"underdotted", HL_UNDERDOTTED),
    (b"underdashed", HL_UNDERDASHED),
    (b"italic", HL_ITALIC),
    (b"reverse", HL_INVERSE),
    (b"inverse", HL_INVERSE),
    (b"strikethrough", HL_STRIKETHROUGH),
    (b"altfont", HL_ALTFONT),
    (b"dim", HL_DIM),
    (b"blink", HL_BLINK),
    (b"conceal", HL_CONCEALED),
    (b"overline", HL_OVERLINE),
    (b"nocombine", HL_NOCOMBINE),
    (b"NONE", 0),
];

pub(super) const CTERM_COLOR_NAMES: [&[u8]; 28] = [
    b"Black",
    b"DarkBlue",
    b"DarkGreen",
    b"DarkCyan",
    b"DarkRed",
    b"DarkMagenta",
    b"Brown",
    b"DarkYellow",
    b"Gray",
    b"Grey",
    b"LightGray",
    b"LightGrey",
    b"DarkGray",
    b"DarkGrey",
    b"Blue",
    b"LightBlue",
    b"Green",
    b"LightGreen",
    b"Cyan",
    b"LightCyan",
    b"Red",
    b"LightRed",
    b"Magenta",
    b"LightMagenta",
    b"Yellow",
    b"LightYellow",
    b"White",
    b"NONE",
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

pub(super) static reovim_highlight_error_texts: [&core::ffi::CStr; 4] = [
    c"E669: Unprintable character in group name",
    reovim_base::errors::E_HIGHLIGHT_GROUP_NAME_INVALID_CHAR,
    c"E849: Too many highlight and syntax groups",
    reovim_base::errors::E_HIGHLIGHT_GROUP_NAME_TOO_LONG,
];

pub(super) static reovim_highlight_command_error_texts: [&core::ffi::CStr; 14] = [
    c"E411: Highlight group not found: %s",
    c"E412: Not enough arguments: \":highlight link %s\"",
    c"E413: Too many arguments: \":highlight link %s\"",
    c"E414: Group has settings, highlight link ignored",
    c"E415: Unexpected equal sign: %s",
    c"E423: Illegal argument",
    c"E416: Missing equal sign: %s",
    reovim_base::errors::E_INVARG2,
    c"E417: Missing argument: %s",
    c"E418: Illegal value: %s",
    c"E419: FG color unknown",
    c"E420: BG color unknown",
    c"E421: Color name or number not recognized: %s",
    c"E423: Illegal argument: %s",
];

// Internal helpers previously owned by `highlight_group.c`.

pub(crate) fn format_hex_bytes(color: i32) -> [u8; 8] {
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

pub(crate) fn format_number_bytes(color: i32, out: &mut [u8; 20]) -> usize {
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

pub(crate) fn parse_leading_long(bytes: &[u8]) -> c_long {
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

pub(crate) fn lookup_uname_slice(name: &[u8]) -> i32 {
    HIGHLIGHT_UNAMES.with(|map| map.borrow().get(name).copied().unwrap_or(0))
}

pub(crate) fn put_uname_slice(name: impl Into<Box<[u8]>>, id: i32) {
    HIGHLIGHT_UNAMES.with(|map| {
        map.borrow_mut().insert(name.into(), id);
    });
}

#[repr(C)]
#[derive(Clone, Copy)]
struct EstackFrame {
    lnum: i32,
    _pad: u32,
    name: *const u8,
    _rest: [u8; ESTACK_SIZE - 8 - core::mem::size_of::<*const u8>()],
}

const _: () = assert!(core::mem::size_of::<EstackFrame>() == ESTACK_SIZE);
const _: () = assert!(core::mem::offset_of!(EstackFrame, lnum) == ESTACK_LNUM);
const _: () = assert!(core::mem::offset_of!(EstackFrame, name) == ESTACK_NAME);

fn top_estack_frame() -> Option<EstackFrame> {
    // SAFETY: `exestack` is a live global grow-array of `EstackFrame` entries.
    unsafe {
        let es = &*exestack.get().cast_const();
        let len = usize::try_from(es.len).ok()?;
        if len == 0 || es.data.is_null() {
            return None;
        }
        slice::from_raw_parts(es.data.cast::<EstackFrame>(), len)
            .last()
            .copied()
    }
}

pub(crate) fn reovim_highlight_source_line() -> i32 {
    top_estack_frame().map_or(0, |frame| frame.lnum)
}

pub(crate) fn reovim_highlight_sourcing_named() -> bool {
    top_estack_frame().is_some_and(|frame| !frame.name.is_null())
}

pub(crate) fn reovim_highlight_colors_autocmd(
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

pub(crate) fn reovim_highlight_source_colors(pattern: *mut u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated runtime glob pattern.
    unsafe { c_source_runtime_vim_lua(pattern.cast(), DIP_START + DIP_OPT) }
}

pub(crate) fn reovim_highlight_group_event(name: ApiString, attribute: i32) {
    // SAFETY: Caller passes a valid `ApiString` highlight group name.
    unsafe { ui_call_hl_group_set(name, i64::from(attribute)) };
}

// SAFETY: both host tables are immutable and their pointers name process-lifetime objects.

pub(super) mod host_fns {
    use super::*;

    pub(crate) use super::{
        format_hex_bytes, format_number_bytes, lookup_uname_slice as lookup_name,
        parse_leading_long as parse_long, put_uname_slice as put_name,
        reovim_highlight_colors_autocmd as colors_autocmd,
        reovim_highlight_group_event as group_event,
        reovim_highlight_source_colors as source_colors,
        reovim_highlight_source_line as source_line,
        reovim_highlight_sourcing_named as sourcing_named,
    };
    pub(crate) use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_highlight_id_error as id_error;
    #[inline(always)]
    pub(crate) fn numbers_8() -> &'static [i32] {
        &color_numbers_8
    }
    #[inline(always)]
    pub(crate) fn numbers_16() -> &'static [i32] {
        &color_numbers_16
    }
    #[inline(always)]
    pub(crate) fn numbers_88() -> &'static [i32] {
        &color_numbers_88
    }
    #[inline(always)]
    pub(crate) fn numbers_256() -> &'static [i32] {
        &color_numbers_256
    }
    #[inline(always)]
    pub(crate) fn color_scratch() -> *mut u8 {
        color_scratch_ptr()
    }
    #[inline(always)]
    pub(crate) fn highlight_attrs() -> *const i32 {
        globals_retired::highlight_attr.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn dict_fields() -> [usize; 8] {
        [346, 347, 88, 152, 280, 56, 120, 248]
    }
    #[inline(always)]
    pub(crate) fn dict_masks() -> [u64; 4] {
        [1u64 << 13, 1u64 << 2, 1u64 << 1, 1u64 << 3]
    }
    #[inline(always)]
    pub(crate) fn dict_keys() -> usize {
        0
    }
    #[inline(always)]
    pub(crate) fn script_context() -> *const ScriptContext {
        globals_retired::current_sctx.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn had_both() -> bool {
        HAD_BOTH.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_had_both(value: bool) {
        HAD_BOTH.with(|flag| flag.set(value));
    }
    #[inline(always)]
    pub(crate) fn loading_colors() -> bool {
        LOADING_COLORS.with(Cell::get)
    }
    #[inline(always)]
    pub(crate) fn set_loading_colors(value: bool) {
        LOADING_COLORS.with(|flag| flag.set(value));
    }
    #[inline(always)]
    pub(crate) fn previous_attributes() -> *mut i32 {
        globals_retired::highlight_attr_last.get().cast()
    }
    #[inline(always)]
    pub(crate) fn builtin_count() -> i32 {
        HLF_COUNT
    }
    #[inline(always)]
    pub(crate) fn status_group() -> i32 {
        HLF_S
    }
    #[inline(always)]
    pub(crate) fn inactive_status_group() -> i32 {
        HLF_SNC
    }
    #[inline(always)]
    pub(crate) fn inactive_group() -> i32 {
        HLF_INACTIVE
    }
    #[inline(always)]
    pub(crate) fn message_group() -> i32 {
        HLF_MSG
    }
    #[inline(always)]
    pub(crate) fn message_blending() -> *mut bool {
        globals_retired::msg_grid
            .get()
            .cast::<u8>()
            .wrapping_add(MSG_GRID_BLENDING)
            .cast()
    }
    #[inline(always)]
    pub(crate) fn completion_context() -> usize {
        XP_CONTEXT
    }
    #[inline(always)]
    pub(crate) fn completion_pattern() -> usize {
        XP_PATTERN
    }
    #[inline(always)]
    pub(crate) fn expand_highlight() -> i32 {
        EXPAND_HIGHLIGHT
    }
    #[inline(always)]
    pub(crate) fn expand_nothing() -> i32 {
        EXPAND_NOTHING
    }
    #[inline(always)]
    pub(crate) fn display_highlight() -> i32 {
        HLF_D
    }
    #[inline(always)]
    pub(crate) fn columns() -> *const i32 {
        globals_retired::Columns.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn get_fields() -> [usize; 4] {
        [32, 33, 16, 8]
    }
    #[inline(always)]
    pub(crate) fn get_keys() -> usize {
        0
    }
    #[inline(always)]
    pub(crate) fn get_masks() -> [u64; 4] {
        [1u64 << 2, 1u64 << 4, 1u64 << 3, 1u64 << 1]
    }
    #[inline(always)]
    pub(crate) fn active_namespace() -> usize {
        WIN_NS_HL_ACTIVE
    }
    #[inline(always)]
    pub(crate) fn attribute_dict_size() -> usize {
        HLATTRS_DICT_SIZE
    }
    #[inline(always)]
    pub(crate) fn make_dict(
        a0: *mut crate::script::api_object::UiArena,
        a1: usize,
    ) -> crate::decoration::ApiDict {
        // SAFETY: Caller passes a valid `UiArena` pointer and initial capacity.
        unsafe { reovim_api_direct_arena_dict(a0.cast(), a1) }
    }
    #[inline(always)]
    pub(crate) fn background_index() -> i32 {
        K_OPT_BACKGROUND
    }
    #[inline(always)]
    pub(crate) fn alloc_name_bytes(bytes: &[u8]) -> *mut u8 {
        super::alloc_name_bytes(bytes)
    }
    #[inline(always)]
    pub(crate) fn alloc_name_span(bytes: &[u8]) -> (*mut u8, super::NameSpan) {
        super::alloc_name_span(bytes)
    }
    #[inline(always)]
    pub(crate) fn group_name_ptr_len(index: i32) -> (*mut u8, usize) {
        super::group_name_ptr_len(index)
    }
    #[inline(always)]
    pub(crate) fn copy_group_name(index: i32, buf: &mut [u8; 200]) -> &[u8] {
        super::copy_group_name(index, buf)
    }
}

// Live C entry points of `highlight_group.c` re-exported for cross-module callers.
pub use super::{
    boundary::{
        reovim_group_get_highlight_name as get_highlight_name,
        reovim_group_highlight_exists as highlight_exists,
        reovim_group_syn_get_final_id as syn_get_final_id,
    },
    name_to_ctermcolor_bytes, reovim_do_highlight as do_highlight,
    reovim_get_highlight_name_ext as get_highlight_name_ext,
    reovim_highlight_attr_set_all as highlight_attr_set_all,
    reovim_highlight_changed as highlight_changed, reovim_highlight_color as highlight_color,
    reovim_highlight_has_attr as highlight_has_attr, reovim_load_colors as load_colors,
    reovim_name_to_color as name_to_color,
    reovim_set_context_in_highlight_cmd as set_context_in_highlight_cmd,
    reovim_set_hl_group as set_hl_group, reovim_syn_check_group as syn_check_group,
    reovim_syn_name2id_len as syn_name2id_len, reovim_syn_ns_id2attr as syn_ns_id2attr,
};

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
        put_uname_slice(&b"NORMAL"[..], 1);
        put_uname_slice(&b"COMMENT"[..], 2);
        assert_eq!(lookup_uname_slice(b"NORMAL"), 1);
        assert_eq!(lookup_uname_slice(b"COMMENT"), 2);
        clear_highlight_unames();
        assert_eq!(lookup_uname_slice(b"NORMAL"), 0);
    }

    #[test]
    fn highlight_names_and_group_slots_track_lengths_and_clear() {
        clear_groups();
        clear_highlight_names();
        let mut g = Group::zeroed();
        let (ptr_in, span) = alloc_name_span(b"Comment");
        g.name = ptr_in;
        let id = push_group_with_name_span(g, span);
        assert_eq!(id, 1);
        let (ptr, len) = group_name_ptr_len(0);
        assert_eq!(ptr, g.name);
        assert_eq!(len, 7);
        let mut name_buf = [0u8; 200];
        assert_eq!(copy_group_name(0, &mut name_buf), b"Comment");
        clear_groups();
        clear_highlight_names();
        assert_eq!(groups_len(), 0);
    }
}
