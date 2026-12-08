//! Parse 'diffopt' before committing changes to the editor's global diff state.
use super::{DiffTabs, diff_redraw};
use crate::options::{field, load};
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

pub(super) fn reovim_diffopt_changed(
    option: *const u8,
    tabs: &DiffTabs,
    context: *mut i32,
    foldcolumn: *mut i32,
) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated `'diffopt'` C string.
    let Some(values) = parse(unsafe { CStr::from_ptr(option.cast()) }.to_bytes()) else {
        return false;
    };
    // SAFETY: Main-thread tabpage list traversal and valid `context`/`foldcolumn` out-pointers.
    unsafe {
        if super::retired::diff_flags() != values.flags
            || super::retired::diff_algorithm() != values.algorithm
        {
            let mut tab = *crate::value::window::host::first_tab();
            while !tab.is_null() {
                *field::<i32>(tab, tabs.invalid) = 1;
                tab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                    .read(reovim_state::typed_refs::tab::NEXT)
                    .cast();
            }
        }
        super::retired::set_diff_flags(values.flags);
        *context = values.context;
        *foldcolumn = values.foldcolumn;
        super::retired::set_linematch_lines(values.linematch);
        super::retired::set_diff_algorithm(values.algorithm);
        diff_redraw(true);
        crate::upcalls_l5_input::reovim_upcall_l5i_nm_check_scrollbind(0, 0);
    }
    true
}

pub(super) extern "C" fn reovim_diffopt_horizontal(flags: i32) -> bool {
    flags & HORIZONTAL != 0
}
pub(super) extern "C" fn reovim_diffopt_hiddenoff(flags: i32) -> bool {
    flags & HIDDEN_OFF != 0
}
pub(super) extern "C" fn reovim_diffopt_closeoff(flags: i32) -> bool {
    flags & CLOSE_OFF != 0
}
pub(super) extern "C" fn reovim_diffopt_filler(flags: i32) -> bool {
    flags & FILLER != 0
}
pub(super) fn reovim_diff_internal(flags: i32, diffexpr: *const u8) -> bool {
    // SAFETY: `diffexpr` is a valid NUL-terminated `'diffexpr'` option string.
    flags & INTERNAL != 0 && unsafe { *diffexpr == 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_default_and_flag_combinations() {
        let opts = parse(b"internal,filler,closeoff,linematch:60,inline:char").unwrap();
        assert_ne!(opts.flags & INTERNAL, 0);
        assert_ne!(opts.flags & FILLER, 0);
        assert_ne!(opts.flags & CLOSE_OFF, 0);
        assert_ne!(opts.flags & LINEMATCH, 0);
        assert_ne!(opts.flags & INLINE_CHAR, 0);
        assert_eq!(opts.linematch, 60);
        assert_eq!(opts.context, 6);
        assert_eq!(opts.foldcolumn, 2);
    }

    #[test]
    fn parse_algorithms_and_indent_heuristic() {
        let opts = parse(b"algorithm:patience,indent-heuristic").unwrap();
        assert_eq!(opts.algorithm, (1 << 14) | (1 << 23));
        let hist = parse(b"algorithm:histogram").unwrap();
        assert_eq!(hist.algorithm, 1 << 15);
        assert!(parse(b"algorithm:unknown").is_none());
    }

    #[test]
    fn parse_rejects_horizontal_and_vertical_together() {
        assert!(parse(b"horizontal,vertical").is_none());
        assert!(parse(b"horizontal").is_some());
        assert!(parse(b"vertical").is_some());
    }

    #[test]
    fn parse_clamps_context_and_replaces_inline_mode() {
        let opts = parse(b"context:0,inline:simple,inline:word").unwrap();
        assert_eq!(opts.context, 1);
        assert_eq!(opts.flags & INLINE, INLINE_WORD);
    }

    #[test]
    fn number_handles_invalid_and_overflow_fallback() {
        assert_eq!(number(b"", 6), None);
        assert_eq!(number(b"12x", 6), None);
        assert_eq!(number(b"42", 6), Some(42));
        assert_eq!(number(b"999999999999999999", 7), Some(7));
    }
}
