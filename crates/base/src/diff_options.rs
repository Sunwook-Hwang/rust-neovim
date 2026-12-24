//! What 'diffopt' says, and what it asks of the windows in diff mode.

use core::ffi::CStr;

pub const FILLER: i32 = 0x001;
pub const HORIZONTAL: i32 = 0x040;
pub const VERTICAL: i32 = 0x080;
pub const HIDDEN_OFF: i32 = 0x100;
pub const INTERNAL: i32 = 0x200;
pub const CLOSE_OFF: i32 = 0x400;
pub const LINEMATCH: i32 = 0x1000;
pub const INLINE_NONE: i32 = 0x2000;
pub const INLINE_SIMPLE: i32 = 0x4000;
pub const INLINE_CHAR: i32 = 0x8000;
pub const INLINE_WORD: i32 = 0x10000;
pub const INLINE: i32 = INLINE_NONE | INLINE_SIMPLE | INLINE_CHAR | INLINE_WORD;
pub const FOLLOW_WRAP: i32 = 0x800;

pub struct Options {
    pub flags: i32,
    pub context: i32,
    pub foldcolumn: i32,
    pub linematch: i32,
    pub algorithm: i32,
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

pub fn parse(option: &[u8]) -> Option<Options> {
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

pub fn horizontal_scroll_command(sbo: &[u8], enable: bool) -> Option<&'static CStr> {
    if sbo.contains(&b'h') == enable {
        return None;
    }
    Some(if enable {
        c"set sbo+=hor"
    } else {
        c"set sbo-=hor"
    })
}

pub fn should_restore_wrap(diff_flags: i32, current_wrap: i32, saved_wrap: i32) -> bool {
    diff_flags & FOLLOW_WRAP == 0 && current_wrap == 0 && saved_wrap != 0
}

pub fn restored_fold_enabled(
    current_enabled: i32,
    is_manual: bool,
    saved_enabled: i32,
) -> Option<i32> {
    if current_enabled == 0 {
        return None;
    }
    Some(if is_manual { 0 } else { saved_enabled })
}

pub fn diff_split_flags(diff_flags: i32) -> i32 {
    if diff_flags & 0x080 != 0 { 2 } else { 0 }
}

/// Matches Neovim's `vim_snprintf(buf, 2, "%d", diff_foldcolumn)`:
/// emits the leading byte of the decimal representation of `value` followed by NUL.
pub fn format_diff_foldcolumn(value: i32) -> [u8; 2] {
    if value < 0 {
        return [b'-', 0];
    }
    let mut n = value as u32;
    while n >= 10 {
        n /= 10;
    }
    [b'0' + n as u8, 0]
}

#[cfg(test)]
mod option_tests {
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

#[cfg(test)]
mod window_tests {
    use super::*;

    #[test]
    fn format_diff_foldcolumn_emits_leading_byte_like_snprintf_len_2() {
        assert_eq!(format_diff_foldcolumn(0), *b"0\0");
        assert_eq!(format_diff_foldcolumn(2), *b"2\0");
        assert_eq!(format_diff_foldcolumn(9), *b"9\0");
        assert_eq!(format_diff_foldcolumn(12), *b"1\0");
        assert_eq!(format_diff_foldcolumn(456), *b"4\0");
        assert_eq!(format_diff_foldcolumn(-1), *b"-\0");
        assert_eq!(format_diff_foldcolumn(i32::MIN), *b"-\0");
    }

    #[test]
    fn horizontal_scroll_command_toggles_only_when_state_differs() {
        assert_eq!(
            horizontal_scroll_command(b"ver,jump", true),
            Some(c"set sbo+=hor")
        );
        assert_eq!(horizontal_scroll_command(b"ver,hor", true), None);
        assert_eq!(
            horizontal_scroll_command(b"ver,hor", false),
            Some(c"set sbo-=hor")
        );
        assert_eq!(horizontal_scroll_command(b"ver,jump", false), None);
    }

    #[test]
    fn should_restore_wrap_checks_follow_wrap_and_saved_flag() {
        assert!(should_restore_wrap(0, 0, 1));
        assert!(!should_restore_wrap(FOLLOW_WRAP, 0, 1));
        assert!(!should_restore_wrap(0, 1, 1));
        assert!(!should_restore_wrap(0, 0, 0));
    }

    #[test]
    fn restored_fold_enabled_clears_when_manual_and_preserves_otherwise() {
        assert_eq!(restored_fold_enabled(0, false, 1), None);
        assert_eq!(restored_fold_enabled(1, true, 1), Some(0));
        assert_eq!(restored_fold_enabled(1, false, 1), Some(1));
        assert_eq!(restored_fold_enabled(1, false, 0), Some(0));
    }

    #[test]
    fn diff_split_flags_maps_vertical_bit() {
        assert_eq!(diff_split_flags(0), 0);
        assert_eq!(diff_split_flags(0x080), 2);
        assert_eq!(diff_split_flags(0x0ff), 2);
    }
}
