//! Parse 'diffopt' before committing changes to the editor's global diff state.
use super::{DiffTabs, diff_redraw};
use crate::options::{field, load};
use crate::value::normal_mode::{NormalHost, reovim_check_scrollbind};
use core::ffi::CStr;

const FILLER: i32 = 0x001;
const HORIZONTAL: i32 = 0x040;
const VERTICAL: i32 = 0x080;
const HIDDEN_OFF: i32 = 0x100;
const INTERNAL: i32 = 0x200;
const CLOSE_OFF: i32 = 0x400;
const LINEMATCH: i32 = 0x1000;
const INLINE_NONE: i32 = 0x2000;
const INLINE_SIMPLE: i32 = 0x4000;
const INLINE_CHAR: i32 = 0x8000;
const INLINE_WORD: i32 = 0x10000;
const INLINE: i32 = INLINE_NONE | INLINE_SIMPLE | INLINE_CHAR | INLINE_WORD;

struct Options {
    flags: i32,
    context: i32,
    foldcolumn: i32,
    linematch: i32,
    algorithm: i32,
}

// Values above INT_MAX fall back to the current setting, as in getdigits_int.
fn number(digits: &[u8], previous: i32) -> Option<i32> {
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some(
        digits
            .iter()
            .try_fold(0i32, |n, b| {
                n.checked_mul(10)?.checked_add(i32::from(b - b'0'))
            })
            .unwrap_or(previous),
    )
}

fn parse(option: &[u8]) -> Option<Options> {
    let mut values = Options {
        flags: 0,
        context: 6,
        foldcolumn: 2,
        linematch: 0,
        algorithm: 0,
    };
    let mut indent_heuristic = 0;
    for item in option.split(|&c| c == b',') {
        values.flags |= match item {
            b"" => 0,
            b"filler" => FILLER,
            b"anchor" => 0x20000,
            b"iblank" => 0x002,
            b"icase" => 0x004,
            b"iwhite" => 0x008,
            b"iwhiteall" => 0x010,
            b"iwhiteeol" => 0x020,
            b"horizontal" => HORIZONTAL,
            b"vertical" => VERTICAL,
            b"hiddenoff" => HIDDEN_OFF,
            b"closeoff" => CLOSE_OFF,
            b"followwrap" => 0x800,
            b"internal" => INTERNAL,
            b"indent-heuristic" => {
                indent_heuristic = 1 << 23;
                0
            }
            _ => {
                let separator = item.iter().position(|&b| b == b':')?;
                let value = &item[separator + 1..];
                match &item[..separator] {
                    b"context" => values.context = number(value, values.context)?,
                    b"foldcolumn" => values.foldcolumn = number(value, values.foldcolumn)?,
                    b"linematch" => {
                        values.linematch = number(value, values.linematch)?;
                        values.flags |= LINEMATCH | FILLER;
                    }
                    b"algorithm" => {
                        values.algorithm = match value {
                            b"myers" => 0,
                            b"minimal" => 1,
                            b"patience" => 1 << 14,
                            b"histogram" => 1 << 15,
                            _ => return None,
                        }
                    }
                    b"inline" => {
                        values.flags = (values.flags & !INLINE)
                            | match value {
                                b"none" => INLINE_NONE,
                                b"simple" => INLINE_SIMPLE,
                                b"char" => INLINE_CHAR,
                                b"word" => INLINE_WORD,
                                _ => return None,
                            };
                    }
                    _ => return None,
                }
                continue;
            }
        };
    }
    if values.flags & HORIZONTAL != 0 && values.flags & VERTICAL != 0 {
        return None;
    }
    values.context = values.context.max(1);
    values.algorithm |= indent_heuristic;
    Some(values)
}

unsafe extern "C" {
    static reovim_normal_mode_host: NormalHost;
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_diffopt_changed(
    option: *const u8,
    tabs: &DiffTabs,
    context: *mut i32,
    foldcolumn: *mut i32,
    linematch: *mut i32,
    algorithm: *mut i32,
) -> bool {
    let Some(values) = parse(unsafe { CStr::from_ptr(option.cast()) }.to_bytes()) else {
        return false;
    };
    unsafe {
        if *tabs.flags != values.flags || *algorithm != values.algorithm {
            let w = tabs.windows();
            let mut tab = *w.first_tab;
            while !tab.is_null() {
                *field::<i32>(tab, tabs.invalid) = 1;
                tab = load(tab, w.tab_next);
            }
        }
        *tabs.flags = values.flags;
        *context = values.context;
        *foldcolumn = values.foldcolumn;
        *linematch = values.linematch;
        *algorithm = values.algorithm;
        diff_redraw(true);
        reovim_check_scrollbind(0, 0, &raw const reovim_normal_mode_host);
    }
    true
}

#[unsafe(no_mangle)]
extern "C" fn reovim_diffopt_horizontal(flags: i32) -> bool {
    flags & HORIZONTAL != 0
}
#[unsafe(no_mangle)]
extern "C" fn reovim_diffopt_hiddenoff(flags: i32) -> bool {
    flags & HIDDEN_OFF != 0
}
#[unsafe(no_mangle)]
extern "C" fn reovim_diffopt_closeoff(flags: i32) -> bool {
    flags & CLOSE_OFF != 0
}
#[unsafe(no_mangle)]
extern "C" fn reovim_diffopt_filler(flags: i32) -> bool {
    flags & FILLER != 0
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_diff_internal(flags: i32, diffexpr: *const u8) -> bool {
    flags & INTERNAL != 0 && unsafe { *diffexpr == 0 }
}
