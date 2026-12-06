//! User-command modifier serialization with Native masks and borrowed state.
use super::user_context::usercmd_retired as retired;
use super::*;

#[repr(C)]
pub struct CommandModifiers {
    pub flags: i32,
    pub split: i32,
    pub tab: i32,
    pub verbose: i32,
}

#[inline]
unsafe fn current_tab_index() -> i32 {
    // SAFETY: Caller runs on the editor thread where `current_tab` is initialized.
    unsafe {
        crate::value::window::reovim_tabpage_index(*crate::value::window::host::current_tab())
    }
}

/// Appends a single modifier word to `out`, inserting a space if `multiple` is already set.
pub(crate) fn append_modifier(out: &mut Vec<u8>, text: &[u8], multiple: &mut bool) {
    if *multiple {
        out.push(b' ');
    }
    out.extend_from_slice(text);
    *multiple = true;
}

/// Appends a numbered modifier (`<number><suffix>`) to `out`.
pub(crate) fn append_numbered_modifier(
    out: &mut Vec<u8>,
    number: i32,
    suffix: &[u8],
    multiple: &mut bool,
) {
    let mut digits = [0u8; 10];
    let mut start = digits.len();
    let mut n = number as u32;
    loop {
        start -= 1;
        digits[start] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    let mut text = [0u8; 20];
    let count = digits.len() - start;
    text[..count].copy_from_slice(&digits[start..]);
    text[count..count + suffix.len()].copy_from_slice(suffix);
    append_modifier(out, &text[..count + suffix.len()], multiple);
}

/// Formats window-splitting and tabpage command modifiers into `out`.
pub(crate) fn format_window_modifiers(
    state: &CommandModifiers,
    current_tab: Option<i32>,
    multiple: &mut bool,
    out: &mut Vec<u8>,
) {
    for (mask, text) in retired::MODIFIER_SPLITS[..3].iter().zip([
        b"aboveleft".as_slice(),
        b"belowright",
        b"botright",
    ]) {
        if state.split & mask != 0 {
            append_modifier(out, text, multiple);
        }
    }
    if state.tab > 0 {
        let number = state.tab - 1;
        if current_tab == Some(number) {
            append_modifier(out, b"tab", multiple);
        } else {
            append_numbered_modifier(out, number, b"tab", multiple);
        }
    }
    for (mask, text) in retired::MODIFIER_SPLITS[3..].iter().zip([
        b"topleft".as_slice(),
        b"vertical",
        b"horizontal",
    ]) {
        if state.split & mask != 0 {
            append_modifier(out, text, multiple);
        }
    }
}

/// Formats full user-command modifiers (`<mods>` / `<q-mods>`) into a byte vector.
pub(crate) fn format_uc_modifiers(
    state: &CommandModifiers,
    current_tab: Option<i32>,
    quote: bool,
) -> Vec<u8> {
    let mut out = Vec::new();
    if quote {
        out.push(b'"');
    }
    if state.flags == 0 && state.split == 0 && state.tab <= 0 && state.verbose <= 0 {
        if quote {
            out.push(b'"');
        }
        return out;
    }
    let mut multiple = false;
    for (mask, name) in retired::MODIFIER_FLAGS[..12].iter().zip([
        b"browse".as_slice(),
        b"confirm",
        b"hide",
        b"keepalt",
        b"keepjumps",
        b"keepmarks",
        b"keeppatterns",
        b"lockmarks",
        b"noswapfile",
        b"unsilent",
        b"noautocmd",
        b"sandbox",
    ]) {
        if state.flags & mask != 0 {
            append_modifier(&mut out, name, &mut multiple);
        }
    }
    if state.flags & retired::MODIFIER_FLAGS[12] != 0 {
        append_modifier(
            &mut out,
            if state.flags & retired::MODIFIER_FLAGS[13] != 0 {
                b"silent!"
            } else {
                b"silent"
            },
            &mut multiple,
        );
    }
    if state.verbose > 0 {
        let number = state.verbose - 1;
        if number == 1 {
            append_modifier(&mut out, b"verbose", &mut multiple);
        } else {
            append_numbered_modifier(&mut out, number, b"verbose", &mut multiple);
        }
    }
    format_window_modifiers(state, current_tab, &mut multiple, &mut out);
    if quote {
        out.push(b'"');
    }
    out
}

/// # Safety
/// Output is NULL or a writable NUL string with sufficient capacity; text and flag are valid.
pub unsafe extern "C" fn reovim_add_cmd_modifier(
    output: *mut u8,
    text: *const u8,
    multiple: *mut bool,
) -> usize {
    // SAFETY: Caller passes valid `text` and `multiple` pointers, and either NULL or a writable
    // NUL-terminated `output` buffer with sufficient capacity.
    unsafe {
        let slice = bytes(text);
        let mut out = Vec::with_capacity(slice.len() + 1);
        append_modifier(&mut out, slice, &mut *multiple);
        if !output.is_null() {
            let pos = bytes(output).len();
            ptr::copy_nonoverlapping(out.as_ptr(), output.add(pos), out.len());
            *output.add(pos + out.len()) = 0;
        }
        out.len()
    }
}

/// # Safety
/// Output is NULL or a writable NUL string with sufficient capacity; state and flag are valid.
pub unsafe extern "C" fn reovim_add_win_cmd_modifiers(
    output: *mut u8,
    state: *const CommandModifiers,
    multiple: *mut bool,
) -> usize {
    // SAFETY: Caller passes valid `state` and `multiple` pointers, and either NULL or a writable
    // NUL-terminated `output` buffer with sufficient capacity.
    unsafe {
        let state = &*state;
        let current_tab = if state.tab > 0 {
            Some(current_tab_index())
        } else {
            None
        };
        let mut out = Vec::new();
        format_window_modifiers(state, current_tab, &mut *multiple, &mut out);
        if !output.is_null() {
            let pos = bytes(output).len();
            ptr::copy_nonoverlapping(out.as_ptr(), output.add(pos), out.len());
            *output.add(pos + out.len()) = 0;
        }
        out.len()
    }
}

/// # Safety
/// Output is NULL or has capacity for all modifier bytes plus the original terminator contract.
/// State and Native masks/services are valid. Quoted output has no trailing NUL, matching C.
pub unsafe extern "C" fn reovim_uc_mods(
    output: *mut u8,
    state: *const CommandModifiers,
    quote: bool,
) -> usize {
    // SAFETY: Caller passes a valid `state` pointer and either NULL or a writable `output` buffer
    // with sufficient capacity.
    unsafe {
        let state = &*state;
        let current_tab = if state.tab > 0 {
            Some(current_tab_index())
        } else {
            None
        };
        let out = format_uc_modifiers(state, current_tab, quote);
        if !output.is_null() {
            ptr::copy_nonoverlapping(out.as_ptr(), output, out.len());
            if !quote {
                *output.add(out.len()) = 0;
            }
        }
        out.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_mods() -> CommandModifiers {
        CommandModifiers {
            flags: 0,
            split: 0,
            tab: 0,
            verbose: 0,
        }
    }

    #[test]
    fn format_uc_modifiers_empty_plain_and_quoted() {
        let state = empty_mods();
        assert_eq!(format_uc_modifiers(&state, None, false), b"");
        assert_eq!(format_uc_modifiers(&state, None, true), b"\"\"");
    }

    #[test]
    fn format_uc_modifiers_flags_silent_and_verbose() {
        let state = CommandModifiers {
            flags: retired::MODIFIER_FLAGS[0]
                | retired::MODIFIER_FLAGS[12]
                | retired::MODIFIER_FLAGS[13],
            split: 0,
            tab: 0,
            verbose: 4,
        };
        assert_eq!(
            format_uc_modifiers(&state, None, false),
            b"browse silent! 3verbose"
        );
        assert_eq!(
            format_uc_modifiers(&state, None, true),
            b"\"browse silent! 3verbose\""
        );
    }

    #[test]
    fn format_uc_modifiers_verbose_one_omits_number() {
        let state = CommandModifiers {
            flags: retired::MODIFIER_FLAGS[12],
            split: 0,
            tab: 0,
            verbose: 2,
        };
        assert_eq!(format_uc_modifiers(&state, None, false), b"silent verbose");
    }

    #[test]
    fn format_window_modifiers_handles_splits_and_tab_numbers() {
        let state = CommandModifiers {
            flags: 0,
            split: retired::MODIFIER_SPLITS[0] | retired::MODIFIER_SPLITS[4],
            tab: 3,
            verbose: 0,
        };
        let mut out = Vec::new();
        let mut multiple = false;
        format_window_modifiers(&state, Some(2), &mut multiple, &mut out);
        assert_eq!(out, b"aboveleft tab vertical");
        assert!(multiple);

        out.clear();
        multiple = false;
        format_window_modifiers(&state, Some(0), &mut multiple, &mut out);
        assert_eq!(out, b"aboveleft 2tab vertical");
    }
}
