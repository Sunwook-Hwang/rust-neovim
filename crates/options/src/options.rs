//! Option parsing borrows native strings, tables and option storage.
#[cfg(unix)]
use crate::ffi::libc_ext::getuid;
use crate::ffi::libc_ext::{fprintf, fputs, snprintf};
use crate::typed_refs::{BufferIter, BufferRef, LiveWindow, WindowIter, WindowRef, buf, win};
use crate::value::abi_types::PopupItem;
use core::ffi::{CStr, c_void};
use core::ptr;
use reovim_base::editor_globals::{
    BKC_FLAGS, CIA_FLAGS, COT_FLAGS, SPO_FLAGS, SSOP_FLAGS, TC_FLAGS, VE_FLAGS,
};
use reovim_base::expand::Expand;

// Module declarations stay at file depth 0 so the build-time symbol resolver
// (`build_codegen/symbol_resolver.rs`) reaches these submodules.
pub use reovim_base::options_consts as consts;
pub use reovim_base::options_consts::*;
mod direct;
pub mod initial;
pub mod lifecycle;
pub mod lookup;
pub mod option_retired;
mod parse;
mod refs;
pub mod retired;
pub mod startup;
pub mod strings;

pub use reovim_state::options_facade::{ids, restore_cpoptions};

pub use reovim_base::SyncCell;

/// # Safety
/// `object` must be valid for reads/writes at `offset` aligned for `T`.
pub fn field<T>(object: *mut c_void, offset: usize) -> *mut T {
    object.cast::<u8>().wrapping_add(offset).cast()
}
/// # Safety
/// `object` must be readable and properly aligned for `T` at `offset`.
pub unsafe fn load<T: Copy>(object: *mut c_void, offset: usize) -> T {
    // SAFETY: Caller guarantees `object + offset` points to an initialized `T`.
    unsafe { field::<T>(object, offset).read() }
}
/// # Safety
/// `value` must point to a valid NUL-terminated C string alive for `'a`.
pub unsafe fn bytes<'a>(value: *const u8) -> &'a [u8] {
    // SAFETY: Caller guarantees `value` is a valid NUL-terminated string for `'a`.
    unsafe { CStr::from_ptr(value.cast()).to_bytes() }
}
macro_rules! export {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Native arguments and host storage obey the original option contract.
        #[allow(non_snake_case)]
        pub unsafe extern "C" fn $name($($arg:$typ),*) -> $ret {
            // SAFETY: Native option FFI entry point; caller passes valid main-thread pointers.
            unsafe {
                $body
            }
        }
    };
}
macro_rules! option_safe {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $body:block) => {
        #[allow(non_snake_case)]
        pub extern "C" fn $name($($arg:$typ),*) -> $ret {
            // SAFETY: Main-thread option query/update; no raw caller pointers.
            unsafe {
                $body
            }
        }
    };
}
macro_rules! option_cb {
    ($(#[$meta:meta])* $name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $body:block) => {
        option_cb!(extern "C" $(#[$meta])* $name, ($($arg:$typ),*) -> $ret, $body);
    };
    // The getters of names that generic completion calls through `OptionGetter` may unwind.
    (extern $abi:literal $(#[$meta:meta])* $name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Native arguments and host storage obey the original option callback contract.
        #[allow(non_snake_case)]
        $(#[$meta])*
        pub unsafe extern $abi fn $name($($arg:$typ),*) -> $ret {
            // SAFETY: Option callbacks run on the main thread.
            unsafe {
                $body
            }
        }
    };
}
pub(crate) use option_cb;
pub(crate) use option_safe;

export!(reovim_illegal_char, (buffer:*mut u8, capacity:usize, character:i32) -> *mut u8, {
    if buffer.is_null() { return crate::options::host::empty(); }
    snprintf(buffer, capacity, crate::options::retired::translate(c"E539: Illegal character <%s>".as_ptr().cast()), crate::options::retired::transchar(character));
    buffer
});
export!(reovim_illegal_char_after_chr, (buffer:*mut u8, capacity:usize, character:i32) -> *mut u8, {
    if buffer.is_null() { return crate::options::host::empty(); }
    snprintf(buffer, capacity, crate::options::retired::translate(c"E535: Illegal character after <%c>".as_ptr().cast()), character);
    buffer
});
export!(reovim_field_value_err, (buffer:*mut u8, capacity:usize, format:*const u8, name:*const u8) -> *mut u8, {
    if buffer.is_null() { return crate::options::host::empty(); }
    snprintf(buffer, capacity, crate::options::retired::translate(format), name);
    buffer
});

fn parse_string_flags<'a>(
    mut remaining: &[u8],
    values: impl Iterator<Item = &'a [u8]> + Clone,
    list: bool,
) -> Option<u32> {
    let iterate_empty = remaining.is_empty() && !list;
    let mut flags = 0u32;
    while !remaining.is_empty() || iterate_empty {
        let mut matched = false;
        for (index, expected) in values.clone().enumerate() {
            if let Some(after) = remaining.strip_prefix(expected) {
                if after.is_empty() {
                    remaining = after;
                    debug_assert!(index < 32);
                    flags |= 1u32 << index;
                    matched = true;
                    break;
                }
                if list && after[0] == b',' {
                    remaining = &after[1..];
                    debug_assert!(index < 32);
                    flags |= 1u32 << index;
                    matched = true;
                    break;
                }
            }
        }
        if !matched {
            return None;
        }
        if iterate_empty {
            break;
        }
    }
    Some(flags)
}
export!(reovim_opt_strings_flags, (value:*const u8, values:*const *const u8, output:*mut u32, list:bool) -> i32, {
    let mut stack_entries = [&b""[..]; 32];
    let mut count = 0usize;
    let mut overflow = Vec::new();
    let mut index = 0usize;
    loop {
        let entry = *values.add(index);
        if entry.is_null() {
            break;
        }
        let entry_bytes = bytes(entry);
        if index < stack_entries.len() {
            stack_entries[index] = entry_bytes;
            count += 1;
        } else {
            if overflow.is_empty() {
                overflow.extend_from_slice(&stack_entries);
            }
            overflow.push(entry_bytes);
        }
        index += 1;
    }
    let slice = if overflow.is_empty() {
        &stack_entries[..count]
    } else {
        overflow.as_slice()
    };
    let Some(flags) = parse_string_flags(bytes(value), slice.iter().copied(), list) else { return 0; };
    if !output.is_null() { *output = flags; }
    1
});
/// `opt_strings_flags` over a typed values list: bit `i` is set when `value` names `names[i]`;
/// `None` when an item matches no name.
fn string_flags(value: &[u8], names: &[&CStr], list: bool) -> Option<u32> {
    parse_string_flags(value, names.iter().map(|name| name.to_bytes()), list)
}
fn values_option_index(index: i32) -> i32 {
    if index == VIEW_INDEX {
        SESSION_INDEX
    } else if index == FILEFORMATS_INDEX {
        FILEFORMAT_INDEX
    } else {
        index
    }
}
export!(reovim_check_str_opt, (index:i32, value:*mut *mut u8) -> i32, {
    let mut value = value;
    let option = lifecycle::reovim_get_option(index);
    if value.is_null() { value = load(option, OPTION_VAR); }
    let list = lifecycle::reovim_get_option_flags(index) & ((1 << 10) | (1 << 11)) != 0;
    let names = (*lifecycle::reovim_get_option(values_option_index(index)).cast::<option_retired::VimOption>()).values();
    let Some(flags) = string_flags(bytes(*value), names, list) else { return 0; };
    let word: Option<&'static reovim_base::editor_globals::OptionFlags> = load(option, OPTION_FLAGS_VAR);
    if let Some(word) = word { word.set(flags); }
    1
});
export!(reovim_did_set_option_listflag, (value:*const u8, allowed:*const u8, buffer:*mut u8, capacity:usize) -> *const u8, {
    if let Some(character) = parse::first_illegal_listflag(bytes(value), bytes(allowed)) {
        return reovim_illegal_char(buffer, capacity, character as i32);
    }
    ptr::null()
});
export!(reovim_check_illegal_path_names, (value:*const u8, flags:u32) -> bool, {
    parse::has_illegal_path_bytes(bytes(value), flags, reovim_base::editor_globals::secure() != 0)
});
export!(reovim_check_signcolumn, (value:*mut u8, window:*mut c_void) -> i32, {
    let win = WindowRef::from_raw(window);
    let value = if !value.is_null() { value }
        else if let Some(w) = win { w.read(win::SIGN_OPTION) } else { crate::options::host::empty() };
    let text = bytes(value);
    let in_sign_values = string_flags(text, SIGN_VALUES, false).is_some();
    let has_number = match win {
        Some(w) => w.read(win::NUMBER) != 0 || w.read(win::RELATIVENUMBER) != 0,
        None => false,
    };
    let Some((minimum, maximum)) = parse::parse_signcolumn_range(text, in_sign_values, has_number) else { return 0; };
    let Some(w) = win else { return 1; };
    w.write(win::MIN_SIGN_WIDTH, minimum);
    w.write(win::MAX_SIGN_WIDTH, maximum);
    let width = if minimum <= 0 { 0 } else { maximum.min(w.read(win::SIGN_WIDTH)) };
    w.write(win::SIGN_WIDTH, minimum.max(width));
    1
});
export!(reovim_check_stl_option, (value:*const u8) -> *const u8, {
    match parse::validate_statusline(bytes(value), bytes(crate::options::host::status_keys())) {
        Ok(()) => ptr::null(),
        Err(parse::StatuslineError::IllegalChar(ch)) => {
            reovim_illegal_char(STATUS_ERROR, STATUS_ERROR_CAPACITY, ch as i32)
        }
        Err(parse::StatuslineError::UnclosedExpression) => UNCLOSED_EXPRESSION,
        Err(parse::StatuslineError::UnbalancedGroups) => UNBALANCED_GROUPS,
    }
});

// OptionString, OptionData, OptionSet moved to reovim_base::options_consts.
unsafe fn option_text(args: *mut OptionSet) -> *mut u8 {
    // SAFETY: Caller guarantees `args` and `(*args).variable` point to a live string option slot.
    unsafe { *(*args).variable.cast::<*mut u8>() }
}
/// # Safety
/// `value` must be `empty_string_option` or an allocation owned by `xmalloc`.
pub unsafe fn free_option(value: *mut u8) {
    // SAFETY: Caller passes the last pointer to `value`; dropping it spares running readers.
    drop(unsafe { reovim_base::option_values::OptionText::from_raw(value) });
}
option_cb!(reovim_did_set_str_generic, (args:*mut OptionSet) -> *const u8, {
    if reovim_check_str_opt((*args).index, (*args).variable.cast()) == 0 {
        crate::options::host::invalid_argument()
    } else { ptr::null() }
});
export!(reovim_clear_string_option, (value:*mut *mut u8) -> (), {
    free_option(*value);
    *value = crate::options::host::empty();
});
export!(reovim_didset_string_options, () -> (), {
    for &index in &crate::options::retired::STRING_OPTION_INDICES {
        reovim_check_str_opt(index, ptr::null_mut());
    }
});
option_cb!(reovim_did_set_backspace, (args:*mut OptionSet) -> *const u8, {
    if (**BACKSPACE).is_ascii_digit() {
        return if **BACKSPACE != b'2' { crate::options::host::invalid_argument() } else { ptr::null() };
    }
    reovim_did_set_str_generic(args)
});
/// 'backupext' and 'patchmode' may not be equal.
pub extern "C" fn reovim_did_set_backupext_or_patchmode(_args: *mut OptionSet) -> *const u8 {
    if parse::backup_and_patch_equal(
        reovim_base::option_values::BACKUPEXT.read().to_bytes(),
        reovim_base::option_values::PATCHMODE.read().to_bytes(),
    ) {
        BACKUP_EQUAL_ERROR
    } else {
        ptr::null()
    }
}
option_cb!(reovim_did_set_breakat, (_args:*mut OptionSet) -> *const u8, {
    reovim_base::editor_globals::set_breakat(if (*BREAKAT).is_null() { &[] } else { bytes(*BREAKAT) });
    ptr::null()
});
option_cb!(reovim_did_set_breakindentopt, (args:*mut OptionSet) -> *const u8, {
    let window = (*args).window;
    let variable = (*args).variable.cast::<*mut u8>();
    let local = variable == WindowRef::from_raw_unchecked(window).field(win::BRIOPT);
    if !crate::upcalls_l5_edit::reovim_upcall_l5e_i_briopt_check(*variable, if local { window } else { ptr::null_mut() }) {
        return crate::options::host::invalid_argument();
    }
    if local && WindowRef::from_raw_unchecked(window).read(win::BRIOPT_LIST) != 0 { crate::options::host::all_redraw(40); }
    ptr::null()
});
option_cb!(reovim_did_set_comments, (args:*mut OptionSet) -> *const u8, {
    match parse::validate_comments(bytes(option_text(args))) {
        Ok(()) => ptr::null(),
        Err(parse::CommentsError::IllegalChar(ch)) => {
            reovim_illegal_char((*args).error, (*args).error_capacity, i32::from(ch))
        }
        Err(parse::CommentsError::MissingColon) => c"E524: Missing colon".as_ptr().cast(),
        Err(parse::CommentsError::ZeroLength) => c"E525: Zero length string".as_ptr().cast(),
    }
});
option_cb!(reovim_did_set_commentstring, (args:*mut OptionSet) -> *const u8, {
    if !parse::is_valid_commentstring(bytes(option_text(args))) {
        c"E537: 'commentstring' must be empty or contain %s".as_ptr().cast()
    } else { ptr::null() }
});
option_cb!(reovim_did_set_completeopt, (args:*mut OptionSet) -> *const u8, {
    let buffer = BufferRef::from_raw_unchecked((*args).buffer);
    let local = (*args).flags & 2 != 0;
    let value = if local { buffer.read(buf::COMPLETE) } else { *COMPLETE_OPTIONS };
    if !local && (*args).flags & 1 == 0 { buffer.write(buf::COMPLETE_FLAGS, 0); }
    let Some(parsed) = string_flags(bytes(value), COMPLETE_VALUES, true) else { return crate::options::host::invalid_argument(); };
    if local { buffer.write(buf::COMPLETE_FLAGS, parsed); } else { COT_FLAGS.set(parsed); }
    ptr::null()
});
option_cb!(reovim_did_set_cursorlineopt, (args:*mut OptionSet) -> *const u8, {
    let value = option_text(args);
    if *value == 0 || reovim_fill_culopt_flags(value, (*args).window) == 0 {
        crate::options::host::invalid_argument()
    } else { ptr::null() }
});
option_cb!(reovim_did_set_diffanchors, (args:*mut OptionSet) -> *const u8, {
    if crate::options::retired::diffanchors_changed((*args).flags & 2 != 0) == 0 { crate::options::host::invalid_argument() } else { ptr::null() }
});
option_cb!(reovim_did_set_display, (args:*mut OptionSet) -> *const u8, {
    let error = reovim_did_set_str_generic(args);
    if !error.is_null() { return error; }
    crate::upcalls_l4_eval::reovim_upcall_l4e_t_buf_init_chartab(*crate::value::window::host::current_buf(), true);
    crate::message::reovim_msg_grid_validate();
    ptr::null()
});
option_cb!(reovim_did_set_eventignore, (args:*mut OptionSet) -> *const u8, {
    if crate::options::retired::check_ei(option_text(args)) == 0 { crate::options::host::invalid_argument() } else { ptr::null() }
});
option_cb!(reovim_did_set_filetype_or_syntax, (args:*mut OptionSet) -> *const u8, {
    let value = option_text(args);
    if !parse::is_valid_option_name(bytes(value), b".-_") { return crate::options::host::invalid_argument(); }
    (*args).value_changed = bytes((*args).old.string.data) != bytes(value);
    (*args).value_checked = true;
    ptr::null()
});
option_cb!(reovim_did_set_optexpr, (args:*mut OptionSet) -> *const u8, {
    let variable = (*args).variable.cast::<*mut u8>();
    let name = crate::upcalls_l4_eval::reovim_upcall_l4e_e_user_get_scriptlocal_funcname(*variable);
    if !name.is_null() {
        free_option(*variable);
        *variable = name;
    }
    ptr::null()
});
option_cb!(reovim_did_set_foldexpr, (args:*mut OptionSet) -> *const u8, {
    let window = (*args).window;
    reovim_did_set_optexpr(args);
    if crate::upcalls_l2::reovim_upcall_l2_fold_method_expr(window) { crate::upcalls_l2::reovim_upcall_l2_fold_update_all(window); }
    ptr::null()
});
option_cb!(reovim_did_set_foldignore, (args:*mut OptionSet) -> *const u8, {
    if crate::upcalls_l2::reovim_upcall_l2_fold_method_indent((*args).window) { crate::upcalls_l2::reovim_upcall_l2_fold_update_all((*args).window); }
    ptr::null()
});
option_cb!(reovim_did_set_foldmarker, (args:*mut OptionSet) -> *const u8, {
    match parse::validate_foldmarker(bytes(option_text(args))) {
        Err(parse::FoldmarkerError::MissingComma) => return COMMA_ERROR,
        Err(parse::FoldmarkerError::InvalidArgument) => return crate::options::host::invalid_argument(),
        Ok(()) => {}
    }
    if crate::upcalls_l2::reovim_upcall_l2_fold_method_marker((*args).window) { crate::upcalls_l2::reovim_upcall_l2_fold_update_all((*args).window); }
    ptr::null()
});
option_cb!(reovim_did_set_foldmethod, (args:*mut OptionSet) -> *const u8, {
    let error = reovim_did_set_str_generic(args);
    if !error.is_null() { return error; }
    let window = (*args).window;
    crate::upcalls_l2::reovim_upcall_l2_fold_update_all(window);
    if crate::upcalls_l2::reovim_upcall_l2_fold_method_diff(window) { crate::upcalls_l2::reovim_upcall_l2_fold_new_level(); }
    ptr::null()
});
pub extern "C" fn reovim_did_set_helplang(_args: *mut OptionSet) -> *const u8 {
    if !parse::is_valid_helplang(reovim_base::option_values::HELPLANG.read().to_bytes()) {
        crate::options::host::invalid_argument()
    } else {
        ptr::null()
    }
}
option_cb!(reovim_did_set_highlight, (args:*mut OptionSet) -> *const u8, {
    if bytes(option_text(args)) != bytes(crate::options::host::highlight_initial()) { crate::options::host::unsupported_option() } else { ptr::null() }
});
option_cb!(reovim_did_set_inccommand, (args:*mut OptionSet) -> *const u8, {
    if *crate::options::host::preview_active() { crate::options::host::invalid_argument() } else { reovim_did_set_str_generic(args) }
});
option_cb!(reovim_did_set_isopt, (args:*mut OptionSet) -> *const u8, {
    if crate::upcalls_l4_eval::reovim_upcall_l4e_t_buf_init_chartab((*args).buffer, true) == 0 {
        (*args).restore_chartab = true;
        crate::options::host::invalid_argument()
    } else { ptr::null() }
});
option_cb!(reovim_did_set_iskeyword, (args:*mut OptionSet) -> *const u8, {
    if (*args).variable == reovim_base::option_values::ISKEYWORD.as_ptr().cast() {
        if crate::upcalls_l4_eval::reovim_upcall_l4e_t_parse_isopt(option_text(args), ptr::null_mut(), true) == 0 { return crate::options::host::invalid_argument(); }
        ptr::null()
    } else { reovim_did_set_isopt(args) }
});
option_cb!(reovim_did_set_keymodel, (args:*mut OptionSet) -> *const u8, {
    let error = reovim_did_set_str_generic(args);
    if !error.is_null() { return error; }
    let value = reovim_base::option_values::KEYMODEL.read();
    reovim_base::editor_globals::set_km_stopsel(value.to_bytes().contains(&b'o'));
    reovim_base::editor_globals::set_km_startsel(value.to_bytes().contains(&b'a'));
    ptr::null()
});
option_cb!(reovim_did_set_lispoptions, (args:*mut OptionSet) -> *const u8, {
    if !parse::is_valid_lispoptions(bytes(option_text(args))) { crate::options::host::invalid_argument() } else { ptr::null() }
});
fn validate_matchpairs_with(
    mut value: &[u8],
    mut cluster_len: impl FnMut(&[u8]) -> usize,
    mut first_char: impl FnMut(&[u8]) -> i32,
) -> bool {
    while !value.is_empty() {
        if value.len() >= 3
            && value[0].is_ascii()
            && value[1] == b':'
            && value[2].is_ascii()
            && matches!(value.get(3), None | Some(&b','))
        {
            if value.len() == 3 {
                break;
            }
            value = &value[4..];
            continue;
        }
        let open_len = cluster_len(value);
        value = value.get(open_len..).unwrap_or(&[]);
        let Some((&separator, rest)) = value.split_first() else {
            return false;
        };
        value = rest;
        let following = if !value.is_empty() {
            let ch = first_char(value);
            let close_len = cluster_len(value);
            value = value.get(close_len..).unwrap_or(&[]);
            ch
        } else {
            -1
        };
        if separator != b':' || following == -1 || (!value.is_empty() && value[0] != b',') {
            return false;
        }
        if value.is_empty() {
            break;
        }
        value = &value[1..];
    }
    true
}

fn every_cluster_single_cell_with(
    mut text: &[u8],
    mut cluster_cells_and_len: impl FnMut(&[u8]) -> (i32, usize),
) -> bool {
    while !text.is_empty() {
        let (cells, len) = cluster_cells_and_len(text);
        if cells != 1 || len == 0 {
            return false;
        }
        text = text.get(len..).unwrap_or(&[]);
    }
    true
}

fn display_width_with(
    mut text: &[u8],
    mut cluster_cells_and_len: impl FnMut(&[u8]) -> (i32, usize),
) -> i32 {
    let mut width = 0;
    while !text.is_empty() {
        let (cells, len) = cluster_cells_and_len(text);
        width += cells;
        if len == 0 {
            break;
        }
        text = text.get(len..).unwrap_or(&[]);
    }
    width
}

option_cb!(reovim_did_set_matchpairs, (args:*mut OptionSet) -> *const u8, {
    let valid = validate_matchpairs_with(
        bytes(option_text(args)),
        |slice| crate::options::host::cluster_length(slice.as_ptr()) as usize,
        |slice| crate::options::host::character(slice.as_ptr()),
    );
    if valid { ptr::null() } else { crate::options::host::invalid_argument() }
});
pub extern "C" fn reovim_did_set_messagesopt(_args: *mut OptionSet) -> *const u8 {
    if crate::message::reovim_messagesopt_changed() == 0 {
        crate::options::host::invalid_argument()
    } else {
        ptr::null()
    }
}
option_cb!(reovim_did_set_mkspellmem, (_args:*mut OptionSet) -> *const u8, {
    if crate::upcalls_l3::reovim_upcall_l3_spell_check_msm() == 0 { crate::options::host::invalid_argument() } else { ptr::null() }
});
option_cb!(reovim_did_set_selection, (args:*mut OptionSet) -> *const u8, {
    let error = reovim_did_set_str_generic(args);
    if !error.is_null() { return error; }
    if reovim_base::editor_globals::visual_active() { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(20); }
    ptr::null()
});
option_cb!(reovim_did_set_shellpipe_redir, (args:*mut OptionSet) -> *const u8, {
    if parse::is_valid_shellpipe_redir(bytes((*args).new.string.data)) {
        ptr::null()
    } else {
        crate::options::host::percent_error()
    }
});
option_cb!(reovim_did_set_showbreak, (args:*mut OptionSet) -> *const u8, {
    let ok = every_cluster_single_cell_with(bytes(option_text(args)), |slice| {
        (
            crate::options::retired::ptr2cells(slice.as_ptr()),
            crate::options::host::cluster_length(slice.as_ptr()) as usize,
        )
    });
    if ok { ptr::null() } else { SHOWBREAK_ERROR }
});
option_cb!(reovim_did_set_showcmdloc, (args:*mut OptionSet) -> *const u8, {
    let error = reovim_did_set_str_generic(args);
    if error.is_null() { crate::upcalls_l6_screen::reovim_upcall_l6s_comp_col(); }
    error
});
option_cb!(reovim_did_set_signcolumn, (args:*mut OptionSet) -> *const u8, {
    let window = (*args).window;
    let variable = (*args).variable.cast::<*mut u8>();
    let old = (*args).old.string.data;
    if reovim_check_signcolumn(*variable, if variable == WindowRef::from_raw_unchecked(window).field(win::SIGN_OPTION) { window } else { ptr::null_mut() }) == 0 { return crate::options::host::invalid_argument(); }
    if bytes(old).starts_with(b"nu") || WindowRef::from_raw_unchecked(window).read(win::MIN_SIGN_WIDTH) == -2 {
        *WindowRef::from_raw_unchecked(window).field(win::NRWIDTH_LINES) = 0;
    }
    ptr::null()
});
option_cb!(reovim_did_set_spellsuggest, (_args:*mut OptionSet) -> *const u8, {
    if crate::upcalls_l3::reovim_upcall_l3_spell_check_sps() == 0 { crate::options::host::invalid_argument() } else { ptr::null() }
});
pub extern "C" fn reovim_did_set_verbosefile(_args: *mut OptionSet) -> *const u8 {
    crate::message::reovim_verbose_stop();
    if reovim_base::option_values::VERBOSEFILE.first_byte() != 0
        && crate::message::reovim_verbose_open() == 0
    {
        crate::options::host::invalid_argument()
    } else {
        ptr::null()
    }
}
pub extern "C" fn reovim_did_set_wildmode(_args: *mut OptionSet) -> *const u8 {
    if crate::upcalls_l4_eval::reovim_upcall_l4e_check_opt_wim() == 0 {
        crate::options::host::invalid_argument()
    } else {
        ptr::null()
    }
}

export!(reovim_skip_to_option_part, (value:*const u8) -> *mut u8, {
    value.add(parse::skip_to_option_part_offset(bytes(value))).cast_mut()
});
export!(reovim_copy_option_part, (option:*mut *mut u8, buffer:*mut u8, capacity:usize, separators:*mut u8) -> usize, {
    let value = *option;
    let (length, consumed) = parse::copy_option_part_bytes(
        bytes(value),
        bytes(separators),
        core::slice::from_raw_parts_mut(buffer, capacity));
    *option = reovim_skip_to_option_part(value.add(consumed));
    length
});
export!(reovim_valid_name, (value:*const u8, allowed:*const u8) -> bool, {
    parse::is_valid_option_name(bytes(value), bytes(allowed))
});
export!(reovim_fill_culopt_flags, (value:*mut u8, window:*mut c_void) -> i32, {
    let win = WindowRef::from_raw_unchecked(window);
    let value = if value.is_null() { win.read(win::CURSORLINE_OPTION) } else { value };
    let Some(flags) = parse::parse_culopt_flags(bytes(value)) else { return 0; };
    win.write(win::CURSORLINE_FLAGS, flags);
    1
});
/// Whether 'magic' applies, after `:smagic`, `:snomagic` and the search offsets had their say.
pub extern "C" fn reovim_magic_isset() -> bool {
    match reovim_base::editor_globals::magic_overruled() {
        1 => true,
        2 => false,
        _ => reovim_base::option_values::MAGIC.get(),
    }
}
option_safe!(reovim_can_bs, (kind:i32) -> bool, {
    if kind == b's' as i32 && crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_type(*crate::value::window::host::current_buf(), 4) { return false; }
    if **BACKSPACE == b'2' { return kind != b'p' as i32; }
    kind != 0 && (0..=255).contains(&kind) && bytes(*BACKSPACE).contains(&(kind as u8))
});
export!(reovim_get_fileformat, (buffer:*const c_void) -> i32, {
    let buffer = buffer.cast_mut();
    let value = *BufferRef::from_raw_unchecked(buffer).read(buf::FORMAT);
    if BufferRef::from_raw_unchecked(buffer).read(buf::BINARY) != 0 || value == b'u' { 0 }
    else if value == b'm' { 2 } else { 1 }
});
export!(reovim_get_fileformat_force, (buffer:*const c_void, command:*const c_void) -> i32, {
    let buffer = buffer.cast_mut();
    let command = command.cast_mut();
    let character = if !command.is_null() && load::<i32>(command, COMMAND_FORCE_FORMAT) != 0 {
        load::<i32>(command, COMMAND_FORCE_FORMAT)
    } else {
        let binary = if !command.is_null() && load::<i32>(command, COMMAND_FORCE_BINARY) != 0 {
            load::<i32>(command, COMMAND_FORCE_BINARY) == 1
        } else { BufferRef::from_raw_unchecked(buffer).read(buf::BINARY) != 0 };
        if binary { return 0; }
        *BufferRef::from_raw_unchecked(buffer).read(buf::FORMAT) as i32
    };
    if character == b'u' as i32 { 0 } else if character == b'm' as i32 { 2 } else { 1 }
});
/// Index of the first entry of 'fileformats': 0 for unix, 1 for dos, 2 for mac.
pub extern "C" fn reovim_default_fileformat() -> i32 {
    match reovim_base::option_values::FILEFORMATS.first_byte() {
        b'm' => 2,
        b'd' => 1,
        _ => 0,
    }
}
option_safe!(reovim_set_fileformat, (style:i32, flags:i32) -> (), {
    let name = match style { 0 => c"unix".as_ptr(), 1 => c"dos".as_ptr(), 2 => c"mac".as_ptr(), _ => ptr::null() };
    if !name.is_null() {
        let s = name.cast::<u8>();
        let value = OptionValue { kind: 2, data: OptionData { string: OptionString { data: s.cast_mut(), size: bytes(s).len() } } };
        reovim_set_option_direct(FILEFORMAT_INDEX, value, flags, 0);
    }
    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_status_later(*crate::value::window::host::current_buf());
    reovim_base::editor_globals::set_redraw_tabline(true);
    reovim_base::editor_globals::set_need_maketitle(1);
});
export!(reovim_get_scrolloff_value, (window:*mut c_void) -> i64, {
    let buffer = WindowRef::from_raw_unchecked(window).read(win::BUFFER);
    if *crate::options::host::state() & 0x80 != 0 && !BufferRef::from_raw_unchecked(buffer).read(buf::TERMINAL).is_null() { return 0; }
    let local = WindowRef::from_raw_unchecked(window).read(win::SCROLLOFF);
    if local < 0 { reovim_base::option_values::SCROLLOFF.get() } else { local }
});
export!(reovim_get_showbreak_value, (window:*mut c_void) -> *mut u8, {
    let value = WindowRef::from_raw_unchecked(window).read(win::SHOWBREAK);
    if value.is_null() || *value == 0 { return *SHOWBREAK; }
    // Short-circuit at the first mismatch or NUL; never scan a long prefix.
    if *value == b'N' && *value.add(1) == b'O' && *value.add(2) == b'N'
        && *value.add(3) == b'E' && *value.add(4) == 0 { crate::options::host::empty() } else { value }
});
/// 'completeitemalign' was set: keep its parsed form for the popup menu.
pub extern "C" fn reovim_did_set_completeitemalign(_args: *mut OptionSet) -> *const u8 {
    let Some(flags) = parse::parse_completeitemalign(
        reovim_base::option_values::COMPLETEITEMALIGN
            .read()
            .to_bytes(),
    ) else {
        return crate::options::host::invalid_argument();
    };
    CIA_FLAGS.set(flags);
    ptr::null()
}
option_cb!(reovim_did_set_backupcopy, (args:*mut OptionSet) -> *const u8, {
    let buffer = BufferRef::from_raw_unchecked((*args).buffer);
    let local = (*args).flags & 2 != 0;
    let global = reovim_base::option_values::BACKUPCOPY.read();
    let value = if local { bytes(buffer.read(buf::BACKUPCOPY).cast_const()) } else { global.to_bytes() };
    let store = |flags: u32| if local { buffer.write(buf::BACKUP_FLAGS, flags) } else { BKC_FLAGS.set(flags) };
    if !local && (*args).flags & 1 == 0 { buffer.write(buf::BACKUP_FLAGS, 0); }
    if local && value.is_empty() { store(0); }
    else {
        let Some(parsed) = string_flags(value,BACKUP_VALUES,true) else { return crate::options::host::invalid_argument(); };
        store(parsed);
        if (parsed & 7).count_ones() != 1 {
            if let Some(old) = string_flags(bytes((*args).old.string.data),BACKUP_VALUES,true) { store(old); }
            return crate::options::host::invalid_argument();
        }
    }
    ptr::null()
});
option_cb!(reovim_did_set_tagcase, (args:*mut OptionSet) -> *const u8, {
    let buffer = BufferRef::from_raw_unchecked((*args).buffer);
    let local = (*args).flags & 2 != 0;
    let global = reovim_base::option_values::TAGCASE.read();
    let value = if local { bytes(buffer.read(buf::TAGCASE).cast_const()) } else { global.to_bytes() };
    let flags = if local && value.is_empty() { 0 }
    else {
        let Some(parsed) = string_flags(value,TAG_VALUES,false) else { return crate::options::host::invalid_argument(); };
        parsed
    };
    if local { buffer.write(buf::TAG_FLAGS, flags); } else { TC_FLAGS.set(flags); }
    ptr::null()
});
option_cb!(reovim_did_set_sessionoptions, (args:*mut OptionSet) -> *const u8, {
    let error = reovim_did_set_str_generic(args);
    if !error.is_null() { return error; }
    if SSOP_FLAGS.get() & 0x1800 == 0x1800 {
        if let Some(old) = string_flags(bytes((*args).old.string.data),SESSION_VALUES,true) { SSOP_FLAGS.set(old); }
        return crate::options::host::invalid_argument();
    }
    ptr::null()
});
option_cb!(reovim_did_set_spelloptions, (args:*mut OptionSet) -> *const u8, {
    let value = (*args).new.string.data;
    let flags = (*args).flags;
    if flags & 2 == 0 {
        let Some(parsed) = string_flags(bytes(value),SPELL_VALUES,true) else { return crate::options::host::invalid_argument(); };
        SPO_FLAGS.set(parsed);
    }
    if flags & 1 == 0 {
        let block = load::<*mut c_void>((*args).window,crate::value::window::WIN_SYNTAX);
        let Some(parsed) = string_flags(bytes(value),SPELL_VALUES,true) else { return crate::options::host::invalid_argument(); };
        *field::<u32>(block,SYNTAX_SPELL_FLAGS) = parsed;
    }
    ptr::null()
});
unsafe fn set_variable_tabstops(args: *mut OptionSet, offset: usize, fold: bool) -> *const u8 {
    // SAFETY: Caller guarantees `args` has valid `variable`, `buffer`, and `window` pointers.
    unsafe {
        let value = option_text(args);
        let slot = field::<*mut i32>((*args).buffer, offset);
        let value_bytes = bytes(value);
        if value_bytes.is_empty() || value_bytes == b"0" {
            crate::allocation::xfree((*slot).cast());
            *slot = ptr::null_mut();
            return ptr::null();
        }
        if !parse::validate_variable_tabstops(value_bytes) {
            return crate::options::host::invalid_argument();
        }
        let old = *slot;
        if !crate::upcalls_l3::reovim_upcall_l3_tabstop_set(value, slot) {
            return crate::options::host::invalid_argument();
        }
        crate::allocation::xfree(old.cast());
        if fold && crate::upcalls_l2::reovim_upcall_l2_fold_method_indent((*args).window) {
            crate::upcalls_l2::reovim_upcall_l2_fold_update_all((*args).window);
        }
        ptr::null()
    }
}
option_cb!(reovim_did_set_varsofttabstop, (args:*mut OptionSet) -> *const u8, {
    set_variable_tabstops(args,BUFFER_SOFT_TABSTOPS,false)
});
option_cb!(reovim_did_set_vartabstop, (args:*mut OptionSet) -> *const u8, {
    set_variable_tabstops(args,BUFFER_TABSTOPS,true)
});
export!(reovim_did_set_titleiconstring, (args:*mut OptionSet, flag:i32) -> *const u8, {
    let value = option_text(args);
    if bytes(value).contains(&b'%') && reovim_check_stl_option(value).is_null() { reovim_base::editor_globals::set_stl_syntax(reovim_base::editor_globals::stl_syntax() | flag); }
    else { reovim_base::editor_globals::set_stl_syntax(reovim_base::editor_globals::stl_syntax() & !flag); }
    lifecycle::reovim_did_set_title();
    ptr::null()
});
fn parse_hex_byte(pair: &[u8]) -> Option<u8> {
    if pair.len() < 2 {
        return None;
    }
    let hi = (pair[0] as char).to_digit(16)?;
    let lo = (pair[1] as char).to_digit(16)?;
    Some((hi * 16 + lo) as u8)
}

fn parse_encoded_hex_escape(input: &[u8]) -> Option<(Result<i32, ()>, usize)> {
    if input.len() < 2 || input[0] != b'\\' || !matches!(input[1], b'x' | b'u' | b'U') {
        return None;
    }
    let count = match input[1] {
        b'x' => 1,
        b'u' => 2,
        _ => 4,
    };
    let mut offset = 0usize;
    let mut number = 0i64;
    for _ in 0..count {
        offset += 2;
        let Some(byte) = input.get(offset..offset + 2).and_then(parse_hex_byte) else {
            return Some((Err(()), offset));
        };
        number = number * 256 + i64::from(byte);
    }
    offset += 2;
    Some((Ok(number as i32), offset))
}

export!(reovim_get_encoded_char_adv, (pointer:*mut *const u8) -> u32, {
    let text = *pointer;
    if *text == b'\\'
        && let Some((parsed, consumed)) = parse_encoded_hex_escape(bytes(text))
    {
        *pointer = text.add(consumed);
        let Ok(number) = parsed else { return 0; };
        if crate::options::host::char_cells(number) > 1 {
            0
        } else {
            crate::upcalls_l6_grid::reovim_upcall_l6g_schar_from_char(number)
        }
    } else {
        let length = crate::options::host::cluster_length(text);
        let mut first = 0;
        let glyph = crate::value::mbyte::retired::utfc_ptr2schar(text, &mut first);
        *pointer = text.add(length as usize);
        if (length == 1 && first > 127) || crate::options::host::char_cells(first) > 1 {
            0
        } else {
            glyph
        }
    }
});

// OptionValue moved to reovim_base::options_consts.
fn duplicate_option_text_with_capacity(text: &[u8], capacity: usize) -> *mut u8 {
    let alloc_size = capacity.max(text.len() + 1);
    // SAFETY: `xmalloc` allocates `alloc_size >= text.len() + 1` bytes for a NUL-terminated copy of `text`.
    unsafe {
        let value = crate::allocation::xmalloc(alloc_size).cast::<u8>();
        ptr::copy_nonoverlapping(text.as_ptr(), value, text.len());
        *value.add(text.len()) = 0;
        value
    }
}
fn duplicate_option_text(text: &[u8]) -> *mut u8 {
    duplicate_option_text_with_capacity(text, text.len() + 1)
}
export!(reovim_optval_free, (value:OptionValue) -> (), {
    if value.kind==2 { free_option(value.data.string.data); }
});
export!(reovim_optval_copy, (value:OptionValue) -> OptionValue, {
    if value.kind!=2 { return value; }
    let text=value.data.string;
    if text.data.is_null() {
        OptionValue{kind:2,data:OptionData{string:OptionString{data:ptr::null_mut(),size:0}}}
    } else {
        let source=core::slice::from_raw_parts(text.data,text.size);
        OptionValue{kind:2,data:OptionData{string:OptionString{data:duplicate_option_text(source),size:text.size}}}
    }
});
/// Compares two `OptionString` byte slices up to their declared lengths or first NUL byte.
pub(crate) fn optval_bytes_equal(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    if core::ptr::eq(left.as_ptr(), right.as_ptr()) || left.is_empty() {
        return true;
    }
    if left[0] != right[0] {
        return false;
    }
    if left[0] == 0 {
        return true;
    }
    let (left_chunks, left_rem) = left.as_chunks::<8>();
    let (right_chunks, right_rem) = right.as_chunks::<8>();
    for (lc, rc) in left_chunks.iter().zip(right_chunks.iter()) {
        let x = u64::from_ne_bytes(*lc);
        let y = u64::from_ne_bytes(*rc);
        if x != y {
            for (&a, &b) in lc.iter().zip(rc.iter()) {
                if a != b {
                    return false;
                }
                if a == 0 {
                    return true;
                }
            }
        }
        if x.wrapping_sub(0x0101_0101_0101_0101) & !x & 0x8080_8080_8080_8080 != 0 {
            return true;
        }
    }
    for (&x, &y) in left_rem.iter().zip(right_rem) {
        if x != y {
            return false;
        }
        if x == 0 {
            return true;
        }
    }
    true
}
/// # Safety
/// String values borrow `size` readable bytes, as in the native `optval_equal` contract.
pub(crate) unsafe fn reovim_optval_equal(left: OptionValue, right: OptionValue) -> bool {
    if left.kind != right.kind {
        return false;
    }
    // SAFETY: Caller guarantees active `OptionData` union variant matches `left.kind` and string buffers cover `size` bytes.
    unsafe {
        match left.kind {
            -1 => true,
            0 => left.data.boolean == right.data.boolean,
            1 => left.data.number == right.data.number,
            2 => {
                let (a, b) = (left.data.string, right.data.string);
                if a.size != b.size {
                    return false;
                }
                if a.data == b.data || a.size == 0 {
                    return true;
                }
                optval_bytes_equal(
                    core::slice::from_raw_parts(a.data, a.size),
                    core::slice::from_raw_parts(b.data, b.size),
                )
            }
            _ => false,
        }
    }
}
export!(reovim_optval_from_varp, (index:i32,variable:*mut c_void) -> OptionValue, {
    if crate::value::window::host::curbuf_live()
        .is_some_and(|b| variable == b.field_ptr(buf::CHANGED).cast())
    {
        return OptionValue{kind:0,data:OptionData{boolean:i32::from(crate::options::host::buffer_is_changed())}};
    }
    let kind=load::<i32>(lifecycle::reovim_get_option(index),OPTION_TYPE);
    let data=match kind {
        -1=>OptionData{number:0},
        0=>{let value = *variable.cast::<i32>();OptionData{boolean:if value==0 {0}else if value>=1 {1}else{-1}}},
        1=>OptionData{number:*variable.cast::<i64>()},
        2=>{let value = *variable.cast::<*mut u8>();OptionData{string:OptionString{data:value,size:if value.is_null(){0}else{bytes(value).len()}}}},
        _=>core::hint::unreachable_unchecked(),
    };
    OptionValue{kind,data}
});
export!(reovim_set_option_varp, (index:i32,variable:*mut c_void,value:OptionValue,free_old:bool) -> (), {
    debug_assert_eq!(load::<i32>(lifecycle::reovim_get_option(index),OPTION_TYPE),value.kind);
    match value.kind {
        0=>*variable.cast::<i32>()=value.data.boolean,
        1=>*variable.cast::<i64>()=value.data.number,
        2=>{
            let old=variable.cast::<*mut u8>().replace(value.data.string.data);
            if free_old { free_option(old); }
        }
        _=>std::process::abort(),
    }
});
export!(reovim_optval_to_cstr, (value:OptionValue) -> *mut u8, {
    match value.kind {
        -1=>duplicate_option_text(b""),
        0=>duplicate_option_text(if value.data.boolean!=0 {b"true"}else{b"false"}),
        1=>{
            let buffer=crate::allocation::xmalloc(65).cast::<u8>();
            parse::format_i64_into(core::slice::from_raw_parts_mut(buffer,65),value.data.number);
            buffer
        }
        2=>{
            let capacity=value.data.string.size+3;
            let buffer=crate::allocation::xmalloc(capacity).cast::<u8>();
            parse::format_quoted_into(core::slice::from_raw_parts_mut(buffer,capacity),bytes(value.data.string.data));
            buffer
        }
        _=>core::hint::unreachable_unchecked(),
    }
});
export!(reovim_optval_as_object, (value:OptionValue) -> crate::script::api_object::ApiObject, {
    use crate::script::api_object::{ApiObject,ApiData,ApiString};
    match value.kind {
        -1=>ApiObject{kind:0,data:ApiData{integer:0}},
        0=>if value.data.boolean== -1 { ApiObject{kind:0,data:ApiData{integer:0}} }
            else { ApiObject{kind:1,data:ApiData{boolean:value.data.boolean!=0}} },
        1=>ApiObject{kind:2,data:ApiData{integer:value.data.number}},
        2=>ApiObject{kind:4,data:ApiData{string:ApiString{data:value.data.string.data,size:value.data.string.size}}},
        _=>core::hint::unreachable_unchecked(),
    }
});
export!(reovim_object_as_optval, (value:crate::script::api_object::ApiObject,error:*mut bool) -> OptionValue, {
    match value.kind {
        0=>OptionValue{kind:-1,data:OptionData{number:0}},
        1=>OptionValue{kind:0,data:OptionData{boolean:i32::from(value.data.boolean)}},
        2=>OptionValue{kind:1,data:OptionData{number:value.data.integer}},
        4=>OptionValue{kind:2,data:OptionData{string:OptionString{data:value.data.string.data,size:value.data.string.size}}},
        _=>{*error=true;OptionValue{kind:-1,data:OptionData{number:0}}},
    }
});
option_safe!(reovim_option_has_scope, (index:i32,scope:i32) -> bool, {
    debug_assert!((0..3).contains(&scope));
    load::<u8>(lifecycle::reovim_get_option(index),OPTION_SCOPES)&(1u8<<scope)!=0
});

option_cb!(reovim_did_set_binary, (args:*mut OptionSet) -> *const u8, {
    reovim_set_options_bin((*args).old.boolean,BufferRef::from_raw_unchecked((*args).buffer).read(buf::BINARY),(*args).flags);
    lifecycle::reovim_redraw_titles();
    ptr::null()
});
option_cb!(reovim_did_set_buflisted, (args:*mut OptionSet) -> *const u8, {
    let listed=BufferRef::from_raw_unchecked((*args).buffer).read(buf::LISTED);
    if (*args).old.boolean!=listed {
        crate::autocmd::dispatch::reovim_autocmd_apply(if listed!=0 { 0 } else { 2 }, ptr::null_mut(), ptr::null_mut(), true, (*args).buffer);
    }
    ptr::null()
});
option_cb!(reovim_did_set_diff, (args:*mut OptionSet) -> *const u8, {
    let window=(*args).window;
    crate::options::retired::diff_buf_adjust(window);
    if crate::upcalls_l2::reovim_upcall_l2_fold_method_diff(window) { crate::upcalls_l2::reovim_upcall_l2_fold_update_all(window); }
    ptr::null()
});
option_cb!(reovim_did_set_equalalways, (args:*mut OptionSet) -> *const u8, {
    if reovim_base::option_values::EQUALALWAYS.get() && (*args).old.boolean==0 { crate::value::window::reovim_win_equal((*args).window, false, 0); }
    ptr::null()
});
option_cb!(reovim_did_set_foldnestmax, (args:*mut OptionSet) -> *const u8, {
    let window=(*args).window;
    if crate::upcalls_l2::reovim_upcall_l2_fold_method_syntax(window) || crate::upcalls_l2::reovim_upcall_l2_fold_method_indent(window) { crate::upcalls_l2::reovim_upcall_l2_fold_update_all(window); }
    ptr::null()
});
option_cb!(reovim_did_set_helpheight, (_args:*mut OptionSet) -> *const u8, {
    if *crate::value::window::host::first_win()!= *crate::value::window::host::last_win() && BufferRef::from_raw_unchecked(*crate::value::window::host::current_buf()).read(buf::HELP)
        && (WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(win::HEIGHT) as i64)<reovim_base::option_values::HELPHEIGHT.get() { crate::value::window::reovim_win_setheight_win(reovim_base::option_values::HELPHEIGHT.get() as i32, *crate::value::window::host::current_win()); }
    ptr::null()
});
pub extern "C" fn reovim_did_set_ignorecase(_args: *mut OptionSet) -> *const u8 {
    if reovim_base::option_values::HLSEARCH.get() {
        crate::options::host::all_redraw(35);
    }
    ptr::null()
}
pub extern "C" fn reovim_did_set_iminsert(_args: *mut OptionSet) -> *const u8 {
    crate::upcalls_l6_screen::reovim_upcall_l6s_showmode();
    crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_curbuf();
    ptr::null()
}
option_cb!(reovim_did_set_modified, (args:*mut OptionSet) -> *const u8, {
    let buffer=(*args).buffer;
    if (*args).new.boolean==0 { crate::upcalls_l2_storage::reovim_upcall_l2s_change_save_format(buffer); }
    lifecycle::reovim_redraw_titles();
    *BufferRef::from_raw_unchecked(buffer).field(buf::MODIFIED_WAS_SET)=(*args).new.boolean!=0;
    ptr::null()
});
option_cb!(reovim_did_set_number_relativenumber, (args:*mut OptionSet) -> *const u8, {
    let window=(*args).window;
    if *WindowRef::from_raw_unchecked(window).read(win::STATUSCOLUMN)!=0 { *WindowRef::from_raw_unchecked(window).field(win::NRWIDTH_LINES)=0; }
    reovim_check_signcolumn(ptr::null_mut(),window);
    ptr::null()
});
option_cb!(reovim_did_set_numberwidth, (args:*mut OptionSet) -> *const u8, {
    *field::<i32>((*args).window,WINDOW_NRWIDTH_LINES)=0;
    ptr::null()
});
option_cb!(reovim_did_set_previewwindow, (args:*mut OptionSet) -> *const u8, {
    let window=(*args).window;
    if WindowRef::from_raw_unchecked(window).read(win::PREVIEW)==0 { return ptr::null(); }
    for other in WindowIter::from_raw(*crate::value::window::host::first_win()) {
        if other.read(win::PREVIEW) != 0 && other.as_ptr() != window {
            *WindowRef::from_raw_unchecked(window).field(win::PREVIEW) = 0;
            return crate::options::host::preview_window_error();
        }
    }
    ptr::null()
});
option_cb!(reovim_did_set_pumblend, (_args:*mut OptionSet) -> *const u8, {
    crate::upcalls_l2::reovim_upcall_l2_hl_invalidate_blends();
    if crate::upcalls_l6_grid::reovim_upcall_l6g_pum_drawn() { crate::options::retired::pum_redraw(); }
    ptr::null()
});
option_cb!(reovim_did_set_readonly, (args:*mut OptionSet) -> *const u8, {
    let buffer=(*args).buffer;
    let readonly=BufferRef::from_raw_unchecked(buffer).read(buf::READONLY)!=0;
    if !readonly && (*args).flags&2==0 { reovim_base::editor_globals::set_readonlymode(false); }
    if readonly { *BufferRef::from_raw_unchecked(buffer).field(buf::WARNED)=false; }
    lifecycle::reovim_redraw_titles();
    ptr::null()
});
option_cb!(reovim_did_set_scrollback, (args:*mut OptionSet) -> *const u8, {
    let terminal=load::<*mut c_void>((*args).buffer,BUFFER_TERMINAL);
    if !terminal.is_null() && (*args).new.number<(*args).old.number { crate::options::retired::on_scrollback_option_changed(terminal); }
    ptr::null()
});
option_cb!(reovim_did_set_scrollbind, (args:*mut OptionSet) -> *const u8, {
    let window=(*args).window;
    if WindowRef::from_raw_unchecked(window).read(win::SCROLLBIND)==0 { return ptr::null(); }
    crate::upcalls_l5_input::reovim_upcall_l5i_nm_do_check_scrollbind(false);
    *WindowRef::from_raw_unchecked(window).field(win::SCROLLBIND_POS)=crate::upcalls_l5_input::reovim_upcall_l5i_nm_get_vtopline(window);
    ptr::null()
});
option_cb!(reovim_did_set_shiftwidth_tabstop, (args:*mut OptionSet) -> *const u8, {
    let window=(*args).window;
    let buffer=(*args).buffer;
    if crate::upcalls_l2::reovim_upcall_l2_fold_method_indent(window) { crate::upcalls_l2::reovim_upcall_l2_fold_update_all(window); }
    if (*args).variable==BufferRef::from_raw_unchecked(buffer).field(buf::SHIFTWIDTH).cast() || BufferRef::from_raw_unchecked(buffer).read(buf::SHIFTWIDTH)==0 { crate::upcalls_l5_edit::reovim_upcall_l5e_ci_parse_cino(buffer); }
    ptr::null()
});
option_cb!(reovim_did_set_smoothscroll, (args:*mut OptionSet) -> *const u8, {
    let win = WindowRef::from_raw_unchecked((*args).window);
    if win.read(win::SMOOTHSCROLL)==0 { win.write(win::SKIPCOL, 0); }
    ptr::null()
});
option_cb!(reovim_did_set_spell, (args:*mut OptionSet) -> *const u8, {
    let win = WindowRef::from_raw_unchecked((*args).window);
    if win.read(win::SPELL)!=0 { crate::upcalls_l3::reovim_upcall_l3_spell_option_language(win.as_ptr()) } else { ptr::null() }
});
option_cb!(reovim_did_set_swapfile, (args:*mut OptionSet) -> *const u8, {
    if load::<i32>((*args).buffer,BUFFER_SWAPFILE)!=0 && reovim_base::option_values::UPDATECOUNT.get()!=0 { crate::upcalls_l2_storage::reovim_upcall_l2s_storage_open_file((*args).buffer); }
    else { crate::upcalls_l2_storage::reovim_upcall_l2s_mf_close_file((*args).buffer,true); }
    ptr::null()
});
option_cb!(reovim_did_set_textwidth, (_args:*mut OptionSet) -> *const u8, {
    for window in reovim_base::live_state::all_windows() {
        let _ = crate::value::window::reovim_check_colorcolumn(core::ptr::null(), window.as_ptr());
    }
    ptr::null()
});
option_cb!(reovim_did_set_titlelen, (args:*mut OptionSet) -> *const u8, {
    if reovim_base::editor_globals::starting()!=2 && (*args).old.number!= reovim_base::option_values::TITLELEN.get() { reovim_base::editor_globals::set_need_maketitle(1); }
    ptr::null()
});
export!(reovim_did_set_global_undolevels, (value:i64,old:i64) -> *const u8, {
    reovim_base::option_values::UNDOLEVELS.set(old);
    crate::options::host::undo_sync(true);
    reovim_base::option_values::UNDOLEVELS.set(value);
    ptr::null()
});
export!(reovim_did_set_buflocal_undolevels, (buffer:*mut c_void,value:i64,old:i64) -> *const u8, {
    *BufferRef::from_raw_unchecked(buffer).field(buf::UNDOLEVELS)=old;
    crate::options::host::undo_sync(true);
    *BufferRef::from_raw_unchecked(buffer).field(buf::UNDOLEVELS)=value;
    ptr::null()
});
option_cb!(reovim_did_set_undolevels, (args:*mut OptionSet) -> *const u8, {
    let variable=(*args).variable;
    if variable==reovim_base::option_values::UNDOLEVELS.as_ptr().cast() { reovim_did_set_global_undolevels((*args).new.number,(*args).old.number); }
    else if variable==BufferRef::from_raw_unchecked((*args).buffer).field(buf::UNDOLEVELS).cast() { reovim_did_set_buflocal_undolevels((*args).buffer,(*args).new.number,(*args).old.number); }
    ptr::null()
});
option_cb!(reovim_did_set_updatecount, (args:*mut OptionSet) -> *const u8, {
    if reovim_base::option_values::UPDATECOUNT.get()!=0 && (*args).old.number==0 { crate::upcalls_l2_storage::reovim_upcall_l2s_storage_all(0, false); }
    ptr::null()
});
option_cb!(reovim_did_set_wildchar, (args:*mut OptionSet) -> *const u8, {
    let character = *(*args).variable.cast::<i64>();
    if matches!(character,3|10|13) || character==KEY_ENTER as i64 { crate::options::host::invalid_argument() } else { ptr::null() }
});
option_cb!(reovim_did_set_winblend, (args:*mut OptionSet) -> *const u8, {
    if (*args).new.number!=(*args).old.number {
        let window=(*args).window;
        *WindowRef::from_raw_unchecked(window).field(win::BLEND)=WindowRef::from_raw_unchecked(window).read(win::BLEND).clamp(0,100);
        *WindowRef::from_raw_unchecked(window).field(win::HIGHLIGHT_UPDATE)=1;
        lifecycle::reovim_check_blending(window);
    }
    ptr::null()
});
option_cb!(reovim_did_set_window, (_args:*mut OptionSet) -> *const u8, {
    if reovim_base::option_values::WINDOW.get()<1 || reovim_base::option_values::WINDOW.get()>= *SCREEN_ROWS as i64 { reovim_base::option_values::WINDOW.set(*SCREEN_ROWS as i64-1); }
    ptr::null()
});
option_cb!(reovim_did_set_winheight, (_args:*mut OptionSet) -> *const u8, {
    if *crate::value::window::host::first_win()!= *crate::value::window::host::last_win() && (WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(win::HEIGHT) as i64)<reovim_base::option_values::WINHEIGHT.get() { crate::value::window::reovim_win_setheight_win(reovim_base::option_values::WINHEIGHT.get() as i32, *crate::value::window::host::current_win()); }
    ptr::null()
});
option_cb!(reovim_did_set_winwidth, (_args:*mut OptionSet) -> *const u8, {
    if *crate::value::window::host::first_win()!= *crate::value::window::host::last_win() && (WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(win::WIDTH) as i64)<reovim_base::option_values::WINWIDTH.get() { crate::value::window::reovim_win_setwidth_win(reovim_base::option_values::WINWIDTH.get() as i32, *crate::value::window::host::current_win()); }
    ptr::null()
});
option_cb!(reovim_did_set_wrap, (args:*mut OptionSet) -> *const u8, {
    let window=(*args).window;
    if WindowRef::from_raw_unchecked(window).read(win::WRAP)!=0 { *WindowRef::from_raw_unchecked(window).field(win::LEFTCOL)=0; }
    else { *WindowRef::from_raw_unchecked(window).field(win::SKIPCOL)=0; }
    ptr::null()
});

option_cb!(reovim_did_set_mousescroll, (_args:*mut OptionSet) -> *const u8, {
    match parse::parse_mousescroll(reovim_base::option_values::MOUSESCROLL.read().to_bytes()) {
        Ok((vertical, horizontal)) => {
            *MOUSE_VERTICAL = vertical;
            *MOUSE_HORIZONTAL = horizontal;
            ptr::null()
        }
        Err(parse::MousescrollError::InvalidArgument) => crate::options::host::invalid_argument(),
        Err(parse::MousescrollError::DigitExpected) => c"E5080: Digit expected".as_ptr().cast(),
    }
});
option_cb!(reovim_did_set_complete, (args:*mut OptionSet) -> *const u8, {
    match parse::validate_complete(bytes(option_text(args))) {
        Ok(()) => {}
        Err(parse::CompleteError::IllegalChar(ch)) => {
            return reovim_illegal_char((*args).error, (*args).error_capacity, i32::from(ch));
        }
        Err(parse::CompleteError::IllegalAfter(ch)) => {
            return if (*args).error.is_null() {
                ptr::null()
            } else {
                reovim_illegal_char_after_chr((*args).error, (*args).error_capacity, i32::from(ch))
            };
        }
    }
    if crate::upcalls_l5_input::reovim_upcall_l5i_compl_set_cpt_callbacks((args).cast()) == 0 {
        return reovim_illegal_char_after_chr((*args).error, (*args).error_capacity, b'F' as i32);
    }
    ptr::null()
});
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShadaError {
    IllegalChar(u8),
    MissingNumber(u8),
    MissingComma,
}

fn validate_shada(value: &[u8]) -> Result<(), ShadaError> {
    let mut i = 0usize;
    while i < value.len() {
        let ch = value[i];
        if !b"!\"%'/:<@cfhnrs".contains(&ch) {
            return Err(ShadaError::IllegalChar(ch));
        }
        match ch {
            b'n' => break,
            b'r' => {
                i += 1;
                while i < value.len() && value[i] != b',' {
                    i += 1;
                }
            }
            b'%' => {
                i += 1;
                while i < value.len() && value[i].is_ascii_digit() {
                    i += 1;
                }
            }
            b'!' | b'h' | b'c' => {
                i += 1;
            }
            _ => {
                i += 1;
                let start = i;
                while i < value.len() && value[i].is_ascii_digit() {
                    i += 1;
                }
                if i == start {
                    return Err(ShadaError::MissingNumber(ch));
                }
            }
        }
        if i < value.len() {
            if value[i] == b',' {
                i += 1;
            } else {
                return Err(ShadaError::MissingComma);
            }
        }
    }
    Ok(())
}

option_cb!(reovim_did_set_shada, (args:*mut OptionSet) -> *const u8, {
    match validate_shada(reovim_base::option_values::SHADA.read().to_bytes()) {
        Ok(()) => {}
        Err(ShadaError::IllegalChar(ch)) => {
            return reovim_illegal_char((*args).error, (*args).error_capacity, i32::from(ch));
        }
        Err(ShadaError::MissingNumber(ch)) => {
            if (*args).error.is_null() {
                return crate::options::host::empty();
            }
            snprintf(
                (*args).error,
                (*args).error_capacity,
                crate::options::retired::translate(c"E526: Missing number after <%s>".as_ptr().cast()),
                crate::options::host::completion_translate_byte(i32::from(ch)),
            );
            return (*args).error;
        }
        Err(ShadaError::MissingComma) => {
            return if (*args).error.is_null() {
                crate::options::host::empty()
            } else {
                c"E527: Missing comma".as_ptr().cast()
            };
        }
    }
    if reovim_base::option_values::SHADA.first_byte()!=0 && crate::options::retired::get_shada_parameter(b'\'' as i32)<0 { return c"E528: Must specify a ' value".as_ptr().cast(); }
    ptr::null()
});
option_safe!(reovim_check_chars_options, () -> *const u8, {
    if !reovim_set_chars_option(*crate::value::window::host::current_win(),*LISTCHARS,1,false,ptr::null_mut(),0).is_null() {return LISTCHARS_CONFLICT;}
    if !reovim_set_chars_option(*crate::value::window::host::current_win(),*FILLCHARS,0,false,ptr::null_mut(),0).is_null() {return FILLCHARS_CONFLICT;}
    for window in reovim_base::live_state::all_windows() {
        if !reovim_set_chars_option(window.as_ptr(),window.read(win::LISTCHARS).cast_const(),1,true,ptr::null_mut(),0).is_null(){return LISTCHARS_CONFLICT;}
        if !reovim_set_chars_option(window.as_ptr(),window.read(win::FILLCHARS).cast_const(),0,true,ptr::null_mut(),0).is_null(){return FILLCHARS_CONFLICT;}
    }
    ptr::null()
});
option_cb!(reovim_did_set_ambiwidth, (args:*mut OptionSet) -> *const u8, {
    let error=reovim_did_set_str_generic(args);
    if !error.is_null(){return error;}
    reovim_check_chars_options()
});
option_cb!(reovim_did_set_emoji, (_args:*mut OptionSet) -> *const u8, {
    if reovim_check_str_opt(AMBIWIDTH_INDEX,ptr::null_mut())==0{return crate::options::host::invalid_argument();}
    reovim_check_chars_options()
});
option_cb!(reovim_did_set_helpfile, (_args:*mut OptionSet) -> *const u8, {
    if reovim_base::editor_globals::didset_vim() { crate::options::retired::vim_unsetenv_ext(c"VIM".as_ptr().cast()); }
    if reovim_base::editor_globals::didset_vimruntime() { crate::options::retired::vim_unsetenv_ext(c"VIMRUNTIME".as_ptr().cast()); }
    ptr::null()
});
option_cb!(reovim_did_set_fileformat, (args:*mut OptionSet) -> *const u8, {
    let buffer=(*args).buffer;
    let old=(*args).old.string.data;
    if BufferRef::from_raw_unchecked(buffer).read(buf::MODIFIABLE)==0 && (*args).flags&1==0 {return crate::options::host::modifiable_error();}
    let error=reovim_did_set_str_generic(args);
    if !error.is_null(){return error;}
    lifecycle::reovim_redraw_titles();
    crate::upcalls_l2_storage::reovim_upcall_l2s_storage_set_flags(buffer);
    if reovim_get_fileformat(buffer)==2 || *old==b'm'{crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_later(buffer,40);}
    ptr::null()
});
option_cb!(reovim_did_set_guicursor, (_args:*mut OptionSet) -> *const u8, {
    let error=crate::upcalls_l5_cursor::reovim_upcall_l5c_parse_shape_opt(2);
    if !error.is_null(){return error;}
    if reovim_base::editor_globals::visual_active()
        && let Some(cur_win) = crate::value::window::host::curwin_live()
    {
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_winline(
            cur_win.as_ptr(),
            cur_win.read(win::CURSOR).line,
        );
    }
    ptr::null()
});
option_cb!(reovim_did_set_spellfile, (args:*mut OptionSet) -> *const u8, {
    if !crate::upcalls_l3::reovim_upcall_l3_spell_valid_file(option_text(args)){crate::options::host::invalid_argument()}else{crate::upcalls_l3::reovim_upcall_l3_spell_option()}
});
option_cb!(reovim_did_set_spelllang, (args:*mut OptionSet) -> *const u8, {
    if !crate::upcalls_l3::reovim_upcall_l3_spell_valid_language(option_text(args)){crate::options::host::invalid_argument()}else{crate::upcalls_l3::reovim_upcall_l3_spell_option()}
});
option_cb!(reovim_did_set_virtualedit, (args:*mut OptionSet) -> *const u8, {
    let window=(*args).window;
    let local=(*args).flags&2!=0;
    let value=if local {WindowRef::from_raw_unchecked(window).read(win::VIRTUALEDIT)} else {*VIRTUALEDIT};
    let store=|flags:u32| if local {WindowRef::from_raw_unchecked(window).write(win::VIRTUAL_FLAGS,flags)} else {VE_FLAGS.set(flags)};
    if local && *value==0{store(0);}
    else {
        let Some(parsed)=string_flags(bytes(value),VIRTUAL_VALUES,true) else {return crate::options::host::invalid_argument();};
        store(parsed);
        if bytes(value)!=bytes((*args).old.string.data){
            crate::value::window::host::validate_virtual_column(window);
            crate::upcalls_l5_cursor::reovim_upcall_l5c_coladvance(window,WindowRef::from_raw_unchecked(window).read(win::VIRTUAL_COLUMN));
        }
    }
    ptr::null()
});

// CharEntry, ListChars, FillChars moved to reovim_base::options_consts.

export!(reovim_set_chars_option, (window:*mut c_void, value:*const u8, what:i32, apply:bool, error:*mut u8, capacity:usize) -> *const u8, {
    let list = what == 1;
    let (table, local_offset, global): (&[CharEntry], usize, *mut *mut u8) = if list {
        (&crate::options::retired::LCS_TAB.0, WINDOW_LISTCHARS, LISTCHARS)
    } else {
        (&crate::options::retired::FCS_TAB.0, WINDOW_FILLCHARS, FILLCHARS)
    };
    let value = if *load::<*const u8>(window, local_offset) == 0 { *global } else { value };
    let mut last_multi = [ptr::null(); 2];
    let mut lengths = [0usize; 2];
    for round in 0..=usize::from(apply) {
        let mut has_tab = false;
        let mut has_leadtab = false;
        if round != 0 {
            for entry in table {
                if !entry.character.is_null() {
                    let default = if !entry.default.is_null() && crate::options::retired::ptr2cells(entry.default) == 1 { entry.default } else { entry.fallback };
                    *entry.character = crate::upcalls_l6_grid::reovim_upcall_l6g_schar_from_str(default);
                }
            }
            if list {
                // Native storage owns these arrays after the window state is copied below.
                (*LIST_CHAR_STATE).tab1 = 0;
                (*LIST_CHAR_STATE).tab3 = 0;
                (*LIST_CHAR_STATE).leadtab1 = 0;
                (*LIST_CHAR_STATE).leadtab3 = 0;
                for (index, length) in lengths.iter().copied().enumerate() {
                    let array = if length == 0 { ptr::null_mut() } else {
                        let array = crate::allocation::xmalloc((length + 1) * size_of::<u32>()).cast::<u32>();
                        *array.add(length) = 0;
                        array
                    };
                    if index == 0 { (*LIST_CHAR_STATE).multispace = array; }
                    else { (*LIST_CHAR_STATE).leadmultispace = array; }
                }
            }
        }
        let mut position = value;
        while *position != 0 {
            let mut matched = false;
            let pos_bytes = bytes(position);
            for entry in table {
                let name = core::slice::from_raw_parts(entry.name.data, entry.name.size);
                if !pos_bytes.starts_with(name) || pos_bytes.get(name.len()) != Some(&b':') { continue; }
                let mut next = position.add(name.len() + 1);
                let multi = if list && name == b"multispace" { Some(0) }
                    else if list && name == b"leadmultispace" { Some(1) } else { None };
                if let Some(multi) = multi {
                    let mut length = 0;
                    while !matches!(*next, 0 | b',') {
                        let character = reovim_get_encoded_char_adv(&mut next);
                        if round == 0 && character == 0 {
                            return reovim_field_value_err(error, capacity, CHAR_WIDTH_ERROR, entry.name.data);
                        }
                        if round != 0 && position == last_multi[multi] {
                            let output = if multi == 0 { (*LIST_CHAR_STATE).multispace } else { (*LIST_CHAR_STATE).leadmultispace };
                            *output.add(length) = character;
                        }
                        length += 1;
                    }
                    if round == 0 {
                        if length == 0 { return reovim_field_value_err(error, capacity, CHAR_COUNT_ERROR, entry.name.data); }
                        lengths[multi] = length;
                        last_multi[multi] = position;
                    }
                } else {
                    if *next == 0 { return reovim_field_value_err(error, capacity, CHAR_COUNT_ERROR, entry.name.data); }
                    let first = reovim_get_encoded_char_adv(&mut next);
                    if first == 0 { return reovim_field_value_err(error, capacity, CHAR_WIDTH_ERROR, entry.name.data); }
                    let is_tab = entry.character == ptr::addr_of_mut!((*LIST_CHAR_STATE).tab2);
                    let is_leadtab = entry.character == ptr::addr_of_mut!((*LIST_CHAR_STATE).leadtab2);
                    let mut second = 0;
                    let mut third = 0;
                    if is_tab || is_leadtab {
                        if *next == 0 { return reovim_field_value_err(error, capacity, CHAR_COUNT_ERROR, entry.name.data); }
                        second = reovim_get_encoded_char_adv(&mut next);
                        if second == 0 { return reovim_field_value_err(error, capacity, CHAR_WIDTH_ERROR, entry.name.data); }
                        if !matches!(*next, 0 | b',') {
                            third = reovim_get_encoded_char_adv(&mut next);
                            if third == 0 { return reovim_field_value_err(error, capacity, CHAR_WIDTH_ERROR, entry.name.data); }
                        }
                        has_tab |= is_tab;
                        has_leadtab |= is_leadtab;
                    }
                    if !matches!(*next, 0 | b',') { return reovim_field_value_err(error, capacity, CHAR_COUNT_ERROR, entry.name.data); }
                    if round != 0 {
                        if is_tab {
                            (*LIST_CHAR_STATE).tab1 = first;
                            (*LIST_CHAR_STATE).tab2 = second;
                            (*LIST_CHAR_STATE).tab3 = third;
                        } else if is_leadtab {
                            (*LIST_CHAR_STATE).leadtab1 = first;
                            (*LIST_CHAR_STATE).leadtab2 = second;
                            (*LIST_CHAR_STATE).leadtab3 = third;
                        } else if !entry.character.is_null() { *entry.character = first; }
                    }
                }
                position = next;
                matched = true;
                break;
            }
            if !matched { return crate::options::host::invalid_argument(); }
            if *position == b',' { position = position.add(1); }
        }
        if list && has_leadtab && !has_tab { return crate::options::host::leadtab_error(); }
    }
    if apply {
        if list {
            let target = WindowRef::from_raw_unchecked(window).field(win::LIST_CHAR_STATE);
            let free = crate::allocation::xfree;
            free((*target).multispace.cast());
            free((*target).leadmultispace.cast());
            target.write(*LIST_CHAR_STATE);
        } else {
            WindowRef::from_raw_unchecked(window).field(win::FILL_CHAR_STATE).write(*FILL_CHAR_STATE);
        }
    }
    ptr::null()
});

export!(reovim_did_set_global_chars_option, (window:*mut c_void, value:*mut u8, what:i32, flags:i32, error:*mut u8, capacity:usize) -> *const u8, {
    let offset = if what == 1 { WINDOW_LISTCHARS } else { WINDOW_FILLCHARS };
    let local = field::<*mut u8>(window, offset);
    let result = reovim_set_chars_option(window, value, what, **local == 0 || flags & 1 == 0, error, capacity);
    if !result.is_null() { return result; }
    if flags & 1 == 0 { reovim_clear_string_option(local); }
    for window in reovim_base::live_state::all_windows().map(LiveWindow::raw) {
        let value: *mut u8 = window.read_raw(offset);
        if *value == 0 { reovim_set_chars_option(window.as_ptr(), value, what, true, error, capacity); }
    }
    crate::options::host::all_redraw(40);
    ptr::null()
});

option_cb!(reovim_did_set_chars_option, (args:*mut OptionSet) -> *const u8, {
    let window = (*args).window;
    let variable = (*args).variable.cast::<*mut u8>();
    if variable == LISTCHARS || variable == FILLCHARS {
        reovim_did_set_global_chars_option(window, *variable, i32::from(variable == LISTCHARS), (*args).flags, (*args).error, (*args).error_capacity)
    } else if variable == WindowRef::from_raw_unchecked(window).field(win::LISTCHARS) || variable == WindowRef::from_raw_unchecked(window).field(win::FILLCHARS) {
        reovim_set_chars_option(window, *variable, i32::from(variable == WindowRef::from_raw_unchecked(window).field(win::LISTCHARS)), true, (*args).error, (*args).error_capacity)
    } else { ptr::null() }
});

export!(reovim_check_buf_options, (buffer:*mut c_void) -> (), {
    let buf_ref = BufferRef::from_raw_unchecked(buffer);
    for &offset in &crate::options::retired::BUFFER_STRINGS_BEFORE_CINO {
        let value = buf_ref.raw_field::<*mut u8>(offset);
        if (*value).is_null() { *value = crate::options::host::empty(); }
    }
    crate::upcalls_l5_edit::reovim_upcall_l5e_ci_parse_cino(buffer);
    for &offset in &crate::options::retired::BUFFER_STRINGS_AFTER_CINO {
        let value = buf_ref.raw_field::<*mut u8>(offset);
        if (*value).is_null() { *value = crate::options::host::empty(); }
    }
});

const OPTION_COMMA: u32 = 1 << 10;
const OPTION_ONE_COMMA: u32 = (1 << 11) | OPTION_COMMA;
const OPTION_NO_DUP: u32 = 1 << 12;
const OPTION_FLAG_LIST: u32 = 1 << 13;
const OPTION_COLON: u32 = 1 << 25;
const OP_ADD: i32 = 1;
const OP_PREPEND: i32 = 2;
const OP_REMOVE: i32 = 3;

export!(reovim_find_dup_item, (original:*const u8, value:*const u8, length:usize, flags:u32) -> *const u8, {
    if original.is_null() { return ptr::null(); }
    let needle_len = crate::ffi::libc_ext::strnlen(value.cast(), length);
    let needle = core::slice::from_raw_parts(value, needle_len);
    match parse::find_dup_item(bytes(original), needle, flags & OPTION_COMMA != 0) {
        Some(offset) => original.add(offset),
        None => ptr::null(),
    }
});

/// Compares NUL-terminated `left` against `right` up to `right.len()` bytes (or first NUL).
fn cstr_prefix_equal(left: &[u8], right: &[u8]) -> bool {
    let r_end = right.iter().position(|&b| b == 0).unwrap_or(right.len());
    let prefix = &right[..r_end];
    if r_end < right.len() {
        left.len() == r_end && left == prefix
    } else {
        left.starts_with(prefix)
    }
}
fn copy_option_value_with(
    input: &[u8],
    mut cluster_len: impl FnMut(&[u8]) -> usize,
) -> (Vec<u8>, usize) {
    let mut out = Vec::with_capacity(input.len());
    let mut pos = 0usize;
    while let Some(&b) = input.get(pos) {
        if matches!(b, b' ' | b'\t') {
            break;
        }
        if b == b'\\' && pos + 1 < input.len() {
            pos += 1;
        }
        let len = cluster_len(&input[pos..]).max(1).min(input.len() - pos);
        out.extend_from_slice(&input[pos..pos + len]);
        pos += len;
    }
    (out, pos)
}

export!(reovim_stropt_copy_value, (original:*const u8, argument:*mut *mut u8, operation:i32, _flags:u32) -> *mut u8, {
    let source = *argument;
    let (copied, consumed) = copy_option_value_with(bytes(source), |slice| {
        crate::options::host::cluster_length(slice.as_ptr()).max(1) as usize
    });
    *argument = source.add(consumed);
    let extra = if operation != 0 { bytes(original).len() + 1 } else { 0 };
    duplicate_option_text_with_capacity(&copied, copied.len() + 1 + extra)
});

export!(reovim_option_expand, (index:i32, value:*const u8) -> *mut u8, {
    let option = lifecycle::reovim_get_option(index);
    let variable: *mut c_void = load(option, OPTION_VAR);
    let default = field::<OptionValue>(option, OPTION_DEFAULT);
    if load::<u32>(option, OPTION_FLAGS) & 1 == 0
        || (load::<bool>(option, OPTION_IMMUTABLE) && variable == ptr::addr_of_mut!((*default).data).cast()) { return ptr::null_mut(); }
    let value = if value.is_null() { *variable.cast::<*const u8>() } else { value };
    use crate::ffi::libc_ext::strnlen;
    if value.is_null() || strnlen(value.cast(), PATH_CAPACITY.saturating_add(1)) > PATH_CAPACITY {
        return ptr::null_mut();
    }
    let escape = variable == reovim_base::option_values::TAGS.as_ptr().cast() || variable == reovim_base::option_values::PATH.as_ptr().cast();
    let start = if variable == reovim_base::option_values::SPELLSUGGEST.as_ptr().cast() { c"file:".as_ptr().cast() } else { ptr::null() };
    crate::options::retired::expand_environment(value, crate::options::host::name_buffer(), PATH_CAPACITY, escape, false, start);
    if bytes(crate::options::host::name_buffer()) == bytes(value) { ptr::null_mut() } else { crate::options::host::name_buffer() }
});

export!(reovim_stropt_expand_envvar, (index:i32, original:*const u8, value:*mut u8, operation:i32) -> *mut u8, {
    let expanded = reovim_option_expand(index, value);
    if expanded.is_null() { return value; }
    crate::allocation::xfree(value.cast());
    let expanded_bytes = bytes(expanded);
    let mut capacity = (expanded_bytes.len() as u32).wrapping_add(1);
    if operation != 0 { capacity = capacity.wrapping_add(bytes(original).len() as u32).wrapping_add(1); }
    duplicate_option_text_with_capacity(expanded_bytes, capacity as usize)
});

fn stropt_concat_with_comma_bytes(
    original: &[u8],
    value: &[u8],
    operation: i32,
    flags: u32,
) -> Vec<u8> {
    let comma = flags & OPTION_COMMA != 0 && !original.is_empty() && !value.is_empty();
    let mut out = Vec::with_capacity(original.len() + usize::from(comma) + value.len());
    if operation == OP_ADD {
        let mut orig = original;
        if comma
            && orig.len() > 1
            && flags & OPTION_ONE_COMMA == OPTION_ONE_COMMA
            && orig[orig.len() - 1] == b','
            && orig[orig.len() - 2] != b'\\'
        {
            orig = &orig[..orig.len() - 1];
        }
        out.extend_from_slice(orig);
        if comma {
            out.push(b',');
        }
        out.extend_from_slice(value);
    } else {
        out.extend_from_slice(value);
        if comma {
            out.push(b',');
        }
        out.extend_from_slice(original);
    }
    out
}

export!(reovim_stropt_concat_with_comma, (original:*const u8, value:*mut u8, operation:i32, flags:u32) -> (), {
    let out = stropt_concat_with_comma_bytes(bytes(original), bytes(value), operation, flags);
    let buf = core::slice::from_raw_parts_mut(value, out.len() + 1);
    buf[..out.len()].copy_from_slice(&out);
    buf[out.len()] = 0;
});

fn stropt_remove_val_bytes(
    original: &[u8],
    flags: u32,
    found_offset: Option<usize>,
    match_len: usize,
) -> Vec<u8> {
    let mut out = original.to_vec();
    if let Some(mut start) = found_offset
        && start < original.len()
    {
        let mut len = match_len;
        if flags & OPTION_COMMA != 0 {
            if start == 0 {
                if original.get(len) == Some(&b',') {
                    len += 1;
                }
            } else {
                start -= 1;
                len += 1;
            }
        }
        let end = (start + len).min(out.len());
        out.drain(start..end);
    }
    out
}

export!(reovim_stropt_remove_val, (original:*const u8, value:*mut u8, flags:u32, found:*const u8, length:i32) -> (), {
    let orig_bytes = bytes(original);
    let found_off = (*found != 0).then(|| found.offset_from(original) as usize);
    let out = stropt_remove_val_bytes(orig_bytes, flags, found_off, length as usize);
    let buf = core::slice::from_raw_parts_mut(value, out.len() + 1);
    buf[..out.len()].copy_from_slice(&out);
    buf[out.len()] = 0;
});

fn find_key_item_range(source: &[u8], key: &[u8]) -> Option<(usize, usize)> {
    let mut pos = 0usize;
    while pos < source.len() {
        let len = source[pos..]
            .iter()
            .position(|&b| b == b',')
            .unwrap_or(source.len() - pos);
        if cstr_prefix_equal(&source[pos..], key) {
            return Some((pos, len));
        }
        if pos + len >= source.len() {
            break;
        }
        pos += len + 1;
    }
    None
}

export!(reovim_find_key_item, (source:*mut u8, key:*mut u8, key_length:isize, item_length:*mut isize) -> *mut u8, {
    let key_bytes = if key_length <= 0 {
        &[][..]
    } else {
        core::slice::from_raw_parts(key, key_length as usize)
    };
    match find_key_item_range(bytes(source), key_bytes) {
        Some((start, len)) => {
            *item_length = len as isize;
            source.add(start)
        }
        None => ptr::null_mut(),
    }
});

fn remove_comma_item_bytes(buf: &mut Vec<u8>, start: usize, len: usize) {
    if buf.get(start + len) == Some(&b',') {
        buf.drain(start..start + len + 1);
    } else if start > 0 && buf.get(start - 1) == Some(&b',') {
        buf.drain(start - 1..start + len);
    } else {
        buf.truncate(start);
    }
}

export!(reovim_remove_comma_item, (source:*const u8, item:*mut u8, length:isize) -> (), {
    let tail_len = bytes(item).len();
    let len = length as usize;
    let buf = core::slice::from_raw_parts_mut(item, tail_len + 1);
    if buf.get(len) == Some(&b',') {
        buf.copy_within(len + 1.., 0);
    } else if item.cast_const() > source && *item.sub(1) == b',' {
        let buf = core::slice::from_raw_parts_mut(item.sub(1), tail_len + 2);
        buf.copy_within(len + 1.., 0);
    } else {
        buf[0] = 0;
    }
});

fn remove_key_item_bytes(buf: &mut Vec<u8>, key: &[u8], skip: Option<usize>) {
    while let Some((mut start, mut len)) = find_key_item_range(buf, key) {
        if skip == Some(start) {
            let mut next = start + len;
            if buf.get(next) == Some(&b',') {
                next += 1;
            }
            let Some((rel_start, next_len)) = find_key_item_range(&buf[next..], key) else {
                break;
            };
            start = next + rel_start;
            len = next_len;
        }
        remove_comma_item_bytes(buf, start, len);
    }
}

export!(reovim_remove_key_item, (source:*mut u8, key:*mut u8, key_length:isize, skip:*const u8) -> (), {
    let key_bytes = if key_length <= 0 {
        &[][..]
    } else {
        core::slice::from_raw_parts(key, key_length as usize)
    };
    let source_bytes = bytes(source);
    let skip_off = (!skip.is_null())
        .then(|| skip.offset_from(source))
        .and_then(|off| usize::try_from(off).ok())
        .filter(|&off| off <= source_bytes.len());
    let mut vec = source_bytes.to_vec();
    remove_key_item_bytes(&mut vec, key_bytes, skip_off);
    let buf = core::slice::from_raw_parts_mut(source, vec.len() + 1);
    buf[..vec.len()].copy_from_slice(&vec);
    buf[vec.len()] = 0;
});

fn append_item_bytes(buf: &mut Vec<u8>, item: &[u8]) {
    if !buf.is_empty() {
        buf.push(b',');
    }
    buf.extend_from_slice(item);
}

fn prepend_item_bytes(buf: &mut Vec<u8>, item: &[u8]) {
    if !buf.is_empty() {
        let mut prefixed = Vec::with_capacity(item.len() + 1 + buf.len());
        prefixed.extend_from_slice(item);
        prefixed.push(b',');
        prefixed.extend_from_slice(buf);
        *buf = prefixed;
    } else {
        buf.extend_from_slice(item);
    }
}

export!(reovim_append_item, (source:*mut u8, item:*mut u8, item_length:isize) -> (), {
    let source_len = bytes(source).len();
    let item_len = item_length.max(0) as usize;
    let item_slice = core::slice::from_raw_parts(item, item_len);
    let comma = usize::from(source_len != 0);
    let buf = core::slice::from_raw_parts_mut(source, source_len + comma + item_len + 1);
    if comma != 0 {
        buf[source_len] = b',';
    }
    buf[source_len + comma..source_len + comma + item_len].copy_from_slice(item_slice);
    buf[source_len + comma + item_len] = 0;
});

export!(reovim_prepend_item, (source:*mut u8, item:*mut u8, item_length:isize) -> (), {
    let source_len = bytes(source).len();
    let item_len = item_length.max(0) as usize;
    let item_slice = core::slice::from_raw_parts(item, item_len);
    let comma = usize::from(source_len != 0);
    let buf = core::slice::from_raw_parts_mut(source, item_len + comma + source_len + 1);
    buf.copy_within(..source_len + 1, item_len + comma);
    buf[..item_len].copy_from_slice(item_slice);
    if comma != 0 {
        buf[item_len] = b',';
    }
});

fn stropt_handle_keymatch_bytes(original: &[u8], value: &[u8], operation: i32) -> Option<Vec<u8>> {
    if !value.iter().any(|&c| matches!(c, b':' | b',')) {
        return None;
    }
    let mut out = original.to_vec();
    for part in value.split(|&c| c == b',') {
        if part.is_empty() {
            continue;
        }
        if let Some(colon) = part.iter().position(|&c| c == b':') {
            let key = &part[..colon + 1];
            if operation == OP_ADD || operation == OP_PREPEND {
                if let Some((start, old_len)) = find_key_item_range(&out, key)
                    && old_len == part.len()
                    && &out[start..start + old_len] == part
                {
                    remove_key_item_bytes(&mut out, key, Some(start));
                } else {
                    remove_key_item_bytes(&mut out, key, None);
                    if operation == OP_PREPEND {
                        prepend_item_bytes(&mut out, part);
                    } else {
                        append_item_bytes(&mut out, part);
                    }
                }
            } else if operation == OP_REMOVE {
                remove_key_item_bytes(&mut out, key, None);
            }
        } else if operation == OP_ADD || operation == OP_PREPEND {
            if parse::find_dup_item(&out, part, true).is_none() {
                if operation == OP_PREPEND {
                    prepend_item_bytes(&mut out, part);
                } else {
                    append_item_bytes(&mut out, part);
                }
            }
        } else if operation == OP_REMOVE
            && let Some(start) = parse::find_dup_item(&out, part, true)
        {
            remove_comma_item_bytes(&mut out, start, part.len());
        }
    }
    Some(out)
}

export!(reovim_stropt_handle_keymatch, (original:*const u8, value:*mut u8, operation:i32, _flags:u32) -> bool, {
    let Some(out) = stropt_handle_keymatch_bytes(bytes(original), bytes(value), operation) else {
        return false;
    };
    let buf = core::slice::from_raw_parts_mut(value, out.len() + 1);
    buf[..out.len()].copy_from_slice(&out);
    buf[out.len()] = 0;
    true
});

fn remove_dup_ascii_flags_len(buf: &mut [u8]) -> usize {
    let length = buf.len();
    let mut write = length;
    let mut seen = [0u64; 4];
    for read in (0..length).rev() {
        let flag = buf[read];
        let word = &mut seen[usize::from(flag / 64)];
        let mask = 1u64 << (flag % 64);
        if *word & mask == 0 {
            *word |= mask;
            write -= 1;
            buf[write] = flag;
        }
    }
    if write != 0 {
        buf.copy_within(write.., 0);
    }
    length - write
}

fn remove_dup_ascii_flags(buf: &mut [u8]) {
    let new_len = remove_dup_ascii_flags_len(buf);
    if new_len < buf.len() {
        buf[new_len] = 0;
    }
}

fn remove_dup_flags_slice(buf: &mut [u8], flags: u32) -> usize {
    if flags & OPTION_ONE_COMMA == 0 && buf.is_ascii() {
        return remove_dup_ascii_flags_len(buf);
    }
    // find_char_offset() takes a byte above 0x7f as a character, not as a byte.
    let skip = if flags & OPTION_ONE_COMMA != 0 { 2 } else { 1 };
    let mut len = buf.len();
    let mut pos = 0usize;
    while pos < len {
        let sep_ok = skip == 1 || (buf[pos] != b',' && pos + 1 < len && buf[pos + 1] == b',');
        if sep_ok
            && let Some(tail) = buf.get(pos + skip..len)
            && reovim_base::text_unicode::find_char_offset(tail, i32::from(buf[pos])).is_some()
        {
            buf.copy_within(pos + skip..len, pos);
            len -= skip;
        } else {
            pos += 1;
        }
    }
    len
}

fn remove_dup_flags_vec(buf: &mut Vec<u8>, flags: u32) {
    let new_len = remove_dup_flags_slice(buf, flags);
    buf.truncate(new_len);
}

export!(reovim_stropt_remove_dupflags, (value:*mut u8, flags:u32) -> (), {
    let len = bytes(value).len();
    let buf = core::slice::from_raw_parts_mut(value, len + 1);
    let new_len = remove_dup_flags_slice(&mut buf[..len], flags);
    buf[new_len] = 0;
});

export!(reovim_stropt_get_newval, (_next:i32, index:i32, argument:*mut *mut u8, variable:*mut c_void, original:*const u8, operation:*mut i32, flags:u32) -> *mut u8, {
    let mut argument_value = (*argument).add(1);
    let mut op = *operation;
    let save = if variable == reovim_base::option_values::KEYWORDPRG.as_ptr().cast() && matches!(*argument_value, 0 | b' ') {
        let save = argument_value;
        argument_value = c":help".as_ptr().cast_mut().cast();
        save
    } else { ptr::null_mut() };
    let (mut value_vec, consumed) = copy_option_value_with(bytes(argument_value), |slice| {
        crate::options::host::cluster_length(slice.as_ptr()).max(1) as usize
    });
    argument_value = argument_value.add(consumed);
    if op == 0 || flags & OPTION_COMMA != 0 {
        value_vec.push(0);
        let expanded = reovim_option_expand(index, value_vec.as_ptr());
        value_vec.pop();
        if !expanded.is_null() {
            value_vec = bytes(expanded).to_vec();
        }
    }
    let orig_bytes = bytes(original);
    let handled_keymatch = if flags & OPTION_COMMA != 0 && flags & OPTION_COLON != 0 && op != 0 {
        if let Some(updated) = stropt_handle_keymatch_bytes(orig_bytes, &value_vec, op) {
            value_vec = updated;
            true
        } else {
            false
        }
    } else {
        false
    };
    if !handled_keymatch {
        let mut found = None;
        if op == OP_REMOVE || flags & OPTION_NO_DUP != 0 {
            found = parse::find_dup_item(orig_bytes, &value_vec, flags & OPTION_COMMA != 0);
            if (op == OP_ADD || op == OP_PREPEND) && found.is_some() {
                op = 0;
                value_vec = orig_bytes.to_vec();
            }
        }
        if op == OP_ADD || op == OP_PREPEND {
            value_vec = stropt_concat_with_comma_bytes(orig_bytes, &value_vec, op, flags);
        } else if op == OP_REMOVE {
            value_vec = stropt_remove_val_bytes(orig_bytes, flags, found, value_vec.len());
        }
    }
    if flags & OPTION_FLAG_LIST != 0 {
        remove_dup_flags_vec(&mut value_vec, flags);
    }
    let value = duplicate_option_text(&value_vec);
    if !save.is_null() { argument_value = save; }
    *argument = argument_value;
    *operation = op;
    value
});

fn parse_option_op(arg: &[u8]) -> i32 {
    if arg.len() >= 2 && arg[1] == b'=' {
        match arg[0] {
            b'+' => OP_ADD,
            b'^' => OP_PREPEND,
            b'-' => OP_REMOVE,
            _ => 0,
        }
    } else {
        0
    }
}

fn parse_option_prefix(arg: &[u8]) -> (i32, usize) {
    if arg.starts_with(b"no") {
        (0, 2)
    } else if arg.starts_with(b"inv") {
        (2, 3)
    } else {
        (1, 0)
    }
}

fn find_tty_option_end_offset(arg: &[u8]) -> Option<usize> {
    let delimit = arg.first() == Some(&b'<');
    if !delimit && arg.first() != Some(&b't') {
        return None;
    }
    if !delimit {
        if arg == b"term" {
            return Some(4);
        }
        if arg == b"ttytype" {
            return Some(7);
        }
    }
    let mut pos = usize::from(delimit);
    let tail = &arg[pos..];
    if tail.len() >= 4 && tail[0] == b't' && tail[1] == b'_' {
        pos += 4;
    } else if delimit {
        pos += reovim_base::text_unicode::find_char_offset(tail, i32::from(b'>'))?;
    } else {
        return None;
    }
    if delimit {
        if arg.get(pos) != Some(&b'>') {
            return None;
        }
        pos += 1;
    }
    Some(pos)
}

export!(reovim_get_op, (argument:*const u8) -> i32, {
    if *argument == 0 {
        0
    } else {
        parse_option_op(core::slice::from_raw_parts(argument, 2))
    }
});
export!(reovim_get_option_prefix, (argument:*mut *mut u8) -> i32, {
    let (prefix, advance) = parse_option_prefix(bytes(*argument));
    *argument = (*argument).add(advance);
    prefix
});
export!(reovim_find_tty_option_end, (argument:*const u8) -> *const u8, {
    if !matches!(*argument, b'<' | b't') {
        return ptr::null();
    }
    match find_tty_option_end_offset(bytes(argument)) {
        Some(offset) => argument.add(offset),
        None => ptr::null(),
    }
});
export!(reovim_find_option_end, (argument:*const u8, index:*mut i32) -> *const u8, {
    let tty = reovim_find_tty_option_end(argument);
    if !tty.is_null() { *index = -1; return tty; }
    if !(*argument).is_ascii_alphabetic() { *index = -1; return ptr::null(); }
    let length = bytes(argument).iter().take_while(|c| c.is_ascii_alphabetic()).count();
    *index = crate::options::retired::find_option_len(argument,length);
    argument.add(length)
});

fn global_local_option(index: i32) -> bool {
    lifecycle::reovim_option_is_global_local(index)
}
export!(reovim_get_option_unset_value, (index:i32) -> OptionValue, {
    debug_assert_ne!(index,-1);
    if global_local_option(index) {
        if load::<i32>(lifecycle::reovim_get_option(index),OPTION_TYPE) == 2 {
            return OptionValue{kind:2,data:OptionData{string:OptionString{data:c"".as_ptr().cast_mut().cast(),size:0}}};
        }
        if [AUTOCOMPLETE_INDEX,AUTOREAD_INDEX,FSYNC_INDEX].contains(&index) {
            return OptionValue{kind:0,data:OptionData{boolean:-1}};
        }
        let number = if index == SCROLLOFF_INDEX || index == SIDESCROLLOFF_INDEX { -1 }
            else if index == UNDOLEVELS_INDEX { -123456 }
            else { std::process::abort() };
        return OptionValue{kind:1,data:OptionData{number}};
    }
    reovim_optval_from_varp(index,option_variable(index,1))
});
export!(reovim_is_option_local_value_unset, (index:i32) -> bool, {
    if !global_local_option(index) { return false; }
    let local = reovim_optval_from_varp(index,option_variable(index,2));
    reovim_optval_equal(local,reovim_get_option_unset_value(index))
});
option_safe!(reovim_get_option_default, (index:i32, flags:i32) -> OptionValue, {
    let option = lifecycle::reovim_get_option(index);
    if index == MODELINE_INDEX && { #[cfg(unix)] { getuid() } #[cfg(not(unix))] { 1u32 } } == 0 { return OptionValue{kind:0,data:OptionData{boolean:0}}; }
    if flags & 2 != 0 && global_local_option(index) { return reovim_get_option_unset_value(index); }
    let default = load::<OptionValue>(option,OPTION_DEFAULT);
    if default.kind == 2 && load::<u32>(option,OPTION_FLAGS) & 2 == 0 {
        let expanded = reovim_option_expand(index,default.data.string.data);
        if !expanded.is_null() { return OptionValue{kind:2,data:OptionData{string:OptionString{data:expanded,size:bytes(expanded).len()}}}; }
    }
    default
});

option_cb!(reovim_did_set_encoding, (args:*mut OptionSet) -> *const u8, {
    let buffer = (*args).buffer;
    let variable = (*args).variable.cast::<*mut u8>();
    let global = reovim_get_varp_scope_from(crate::options::retired::get_option((*args).index),1,buffer,ptr::null_mut());
    if global == reovim_base::option_values::FILEENCODING.as_ptr().cast() {
        if BufferRef::from_raw_unchecked(buffer).read(buf::MODIFIABLE) == 0 && (*args).flags != 1 { return crate::options::host::modifiable_error(); }
        if bytes(*variable).contains(&b',') { return crate::options::host::invalid_argument(); }
        lifecycle::reovim_redraw_titles();
        crate::upcalls_l2_storage::reovim_upcall_l2s_storage_set_flags(buffer);
    }
    let canonical = crate::value::mbyte::reovim_enc_canonize(*variable);
    free_option(*variable);
    *variable = canonical;
    if variable == reovim_base::option_values::ENCODING.as_ptr() {
        if reovim_base::option_values::ENCODING.read().to_bytes() != b"utf-8" { return crate::options::host::unsupported_option(); }
        crate::upcalls_l3::reovim_upcall_l3_spell_reload();
    }
    ptr::null()
});

option_cb!(reovim_did_set_keymap, (args:*mut OptionSet) -> *const u8, {
    let buffer = (*args).buffer;
    let flags = (*args).flags;
    if !parse::is_valid_option_name(bytes(option_text(args)), b".-_") { return crate::options::host::invalid_argument(); }
    let secure = reovim_base::editor_globals::secure();
    reovim_base::editor_globals::set_secure(0);
    let result = crate::upcalls_l5_input::reovim_upcall_l5i_dig_keymap_init();
    reovim_base::editor_globals::set_secure(secure);
    (*args).value_checked = true;
    if result.is_null() {
        let insert = BufferRef::from_raw_unchecked(buffer).field(buf::INSERT_MODE);
        let search = BufferRef::from_raw_unchecked(buffer).field(buf::SEARCH_MODE);
        if *BufferRef::from_raw_unchecked(buffer).read(buf::KEYMAP) != 0 {
            *insert = 1;
            if *search != -1 { *search = 1; }
        } else {
            if *insert == 1 { *insert = 0; }
            if *search == 1 { *search = -1; }
        }
        if flags & 2 == 0 { reovim_base::option_values::IMINSERT.set(*insert); reovim_base::option_values::IMSEARCH.set(*search); }
        crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_buf(buffer);
    }
    result
});

option_cb!(reovim_did_set_background, (args:*mut OptionSet) -> *const u8, {
    let result = reovim_did_set_str_generic(args);
    if !result.is_null() { return result; }
    if *(*args).old.string.data == reovim_base::option_values::BACKGROUND.first_byte() { return ptr::null(); }
    let dark = reovim_base::option_values::BACKGROUND.first_byte() == b'd';
    crate::upcalls_l4_display::reovim_upcall_l4d_hg_init(false,false);
    if dark != (reovim_base::option_values::BACKGROUND.first_byte() == b'd') && !crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_var_value(c"g:colors_name".as_ptr().cast()).is_null() {
        crate::upcalls_l4_eval::reovim_upcall_l4e_p_do_unlet(c"g:colors_name".as_ptr().cast(),12,true);
        reovim_base::option_values::BACKGROUND.set(if dark { b"dark" } else { b"light" });
        crate::upcalls_l4_display::reovim_upcall_l4d_hg_init(false,false);
    }
    for buffer in BufferIter::from_raw(*crate::value::window::host::first_buffer()) {
        let terminal: *mut c_void = buffer.read(buf::TERMINAL);
        if !terminal.is_null() { crate::options::retired::terminal_notify_theme(terminal,dark); }
    }
    ptr::null()
});

option_cb!(reovim_did_set_winhighlight, (args:*mut OptionSet) -> *const u8, {
    let window = (*args).window;
    let target = if (*args).variable == WindowRef::from_raw_unchecked(window).field(win::HIGHLIGHT).cast() { window } else { ptr::null_mut() };
    if !reovim_parse_winhl_opt(option_text(args),target) { crate::options::host::invalid_argument() } else { ptr::null() }
});

option_cb!(reovim_did_set_buftype, (args:*mut OptionSet) -> *const u8, {
    let buffer = (*args).buffer;
    let window = (*args).window;
    let value: *mut u8 = BufferRef::from_raw_unchecked(buffer).read(buf::TYPE);
    let terminal: *mut c_void = BufferRef::from_raw_unchecked(buffer).read(buf::TERMINAL);
    if terminal.is_null() != (*value != b't') || string_flags(bytes(value), BUFFER_TYPE_VALUES, false).is_none() { return crate::options::host::invalid_argument(); }
    if *value == b'p' {
        let empty = OptionValue{kind:2,data:OptionData{string:OptionString{data:c"".as_ptr().cast_mut().cast(),size:0}}};
        reovim_set_option_direct(COMMENTS_INDEX,empty,2,crate::options::NO_SCRIPT_ID);
        let mark = BufferRef::from_raw_unchecked(buffer).field(buf::PROMPT_MARK);
        let line = load::<i32>(buffer,crate::value::window::BUF_LINES);
        let column = load::<i32>(mark,MARK_COLUMN);
        crate::upcalls_l5_edit::reovim_upcall_l5e_m_free_fmark(ptr::read(mark.cast::<crate::value::abi_types::Mark>()));
        *field::<i32>(mark,MARK_LINE) = line;
        *field::<i32>(mark,MARK_COLUMN) = column;
        *field::<i32>(mark,MARK_COLUMN_ADD) = 0;
        *field::<i32>(mark,MARK_NUMBER) = 0;
        *field::<u64>(mark,MARK_TIMESTAMP) = crate::value::window::eval_retired::reovim_buffer_current_time() as u64;
        *field::<i32>(mark,MARK_VIEW_TOP) = MAX_LINE;
        *field::<i32>(mark,MARK_VIEW_SKIP) = 0;
        *field::<*mut c_void>(mark,MARK_ADDITIONAL) = ptr::null_mut();
    }
    if WindowRef::from_raw_unchecked(window).read(win::STATUS_HEIGHT) != 0 || crate::value::window::reovim_global_stl_height() != 0 {
        *WindowRef::from_raw_unchecked(window).field(win::REDR_STATUS) = true;
        crate::value::window::eval_retired::reovim_window_redraw_level(window,10);
    }
    *BufferRef::from_raw_unchecked(buffer).field(buf::HELP) = *BufferRef::from_raw_unchecked(buffer).read(buf::TYPE) == b'h';
    lifecycle::reovim_redraw_titles();
    ptr::null()
});

// OptionGetter moved to reovim_base::options_consts.
#[repr(C)]
pub struct OptionExpand<'a> {
    pub variable: *mut u8,
    pub index: i32,
    pub value: *mut u8,
    pub append: bool,
    pub include_original: bool,
    pub regex: *mut c_void,
    pub context: &'a Expand,
    pub set_argument: *mut u8,
}

export!(reovim_expand_set_opt_string, (args:*mut OptionExpand, values:*const &'static CStr, count:usize, matches_count:*mut i32, matches:*mut *mut *mut u8) -> i32, {
    let values = core::slice::from_raw_parts(values, count);
    let regex = (*args).regex;
    let original_bytes = ((*args).include_original && *(*args).value != 0).then(|| bytes((*args).value));
    let output_ptr = crate::allocation::xmalloc((count+1)*size_of::<*mut u8>()).cast::<*mut u8>();
    let output = core::slice::from_raw_parts_mut(output_ptr, count + 1);
    *matches = output_ptr;
    let mut length = 0;
    if let Some(orig) = original_bytes {
        output[length] = duplicate_option_text(orig);
        length += 1;
    }
    for value in values {
        let value_bytes = value.to_bytes();
        if !value_bytes.is_empty()
            && Some(value_bytes) != original_bytes
            && crate::options::host::regex_execute(regex, value.as_ptr().cast(), 0) != 0
        {
            output[length] = duplicate_option_text(value_bytes);
            length += 1;
        }
    }
    if length == 0 { crate::allocation::xfree(output_ptr.cast()); *matches = ptr::null_mut(); return 0; }
    *matches_count = length as i32;
    1
});
option_cb!(extern "C-unwind" reovim_expand_set_opt_callback, (context:&reovim_base::expand::Expand, index:i32) -> *mut u8, {
    if index == 0 {
        if (*COMPLETION_ORIGINAL).is_null() { c"".as_ptr().cast_mut().cast() } else { *COMPLETION_ORIGINAL }
    } else { (*COMPLETION_GETTER).unwrap()(context,index-1) }
});
export!(reovim_expand_set_opt_generic, (args:*mut OptionExpand, getter:OptionGetter, matches_count:*mut i32, matches:*mut *mut *mut u8) -> i32, {
    *COMPLETION_ORIGINAL = if (*args).include_original { (*args).value } else { ptr::null_mut() };
    *COMPLETION_GETTER = Some(getter);
    crate::upcalls_features::reovim_upcall_feat_cmp_expand_generic(c"".as_ptr().cast(),(*args).context,(*args).regex.cast(),matches,matches_count,crate::options::retired::expand_set_opt_callback,false);
    *COMPLETION_ORIGINAL = ptr::null_mut();
    *COMPLETION_GETTER = None;
    1
});
export!(reovim_expand_set_opt_listflag, (args:*mut OptionExpand, flags:*mut u8, matches_count:*mut i32, matches:*mut *mut *mut u8) -> i32, {
    let original = (*args).value;
    let command = (*args).set_argument;
    let append = (*args).append;
    let include = (*args).include_original && *original != 0;
    let flags = bytes(flags);
    let command = bytes(command);
    let original_flags = if append || include { bytes(original) } else { &[] };
    let count = flags.len();
    let output_ptr = crate::allocation::xmalloc((count+1)*size_of::<*mut u8>()).cast::<*mut u8>();
    let output = core::slice::from_raw_parts_mut(output_ptr, count + 1);
    *matches = output_ptr;
    let mut length = 0;
    if include { output[length] = duplicate_option_text(original_flags); length += 1; }
    for &flag in flags {
        if append && original_flags.contains(&flag) { continue; }
        if !command.contains(&flag) {
            if include && original_flags == [flag] { continue; }
            output[length] = duplicate_option_text(&[flag]);
            length += 1;
        }
    }
    if length == 0 { crate::allocation::xfree(output_ptr.cast()); *matches = ptr::null_mut(); return 0; }
    *matches_count = length as i32;
    1
});
option_cb!(reovim_expand_set_chars_option, (args:*mut c_void, matches_count:*mut i32, matches:*mut *mut *mut u8) -> i32, {
    let args = args.cast::<OptionExpand>();
    let variable = (*args).variable.cast::<*mut u8>();
    let list = variable == LISTCHARS || variable == field::<*mut u8>(*crate::value::window::host::current_win(),WINDOW_LISTCHARS);
    reovim_expand_set_opt_generic(args,if list { crate::options::retired::get_listchars_name } else { crate::options::retired::get_fillchars_name },matches_count,matches)
});
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DiffoptSuboption {
    Algorithm,
    Inline,
    UnknownColon,
    Generic,
}

fn diffopt_suboption_kind(prefix: &[u8]) -> DiffoptSuboption {
    if !prefix.ends_with(b":") {
        DiffoptSuboption::Generic
    } else if prefix.ends_with(b"algorithm:") {
        DiffoptSuboption::Algorithm
    } else if prefix.ends_with(b"inline:") {
        DiffoptSuboption::Inline
    } else {
        DiffoptSuboption::UnknownColon
    }
}

option_cb!(reovim_expand_set_diffopt, (args:*mut c_void, matches_count:*mut i32, matches:*mut *mut *mut u8) -> i32, {
    let args = args.cast::<OptionExpand>();
    let pattern = (*args).context.pattern.get();
    let start = (*args).set_argument.cast_const();
    let prefix = if pattern > start {
        core::slice::from_raw_parts(start, pattern.offset_from(start) as usize)
    } else {
        &[]
    };
    match diffopt_suboption_kind(prefix) {
        DiffoptSuboption::Algorithm => {
            reovim_expand_set_opt_string(args, DIFF_ALGORITHM_VALUES.as_ptr(), DIFF_ALGORITHM_VALUES.len(), matches_count, matches)
        }
        DiffoptSuboption::Inline => {
            reovim_expand_set_opt_string(args, DIFF_INLINE_VALUES.as_ptr(), DIFF_INLINE_VALUES.len(), matches_count, matches)
        }
        DiffoptSuboption::UnknownColon => 0,
        DiffoptSuboption::Generic => strings::reovim_expand_set_str_generic(args.cast(), matches_count, matches),
    }
});
option_cb!(extern "C-unwind" reovim_get_eventignore_name, (context:&reovim_base::expand::Expand, index:i32) -> *mut u8, {
    let subtract = *context.pattern.get() == b'-';
    if !subtract && index == 0 { return c"all".as_ptr().cast_mut().cast(); }
    let name = crate::autocmd::groups::reovim_autocmd_event_no_group(context.as_raw(),index-1+i32::from(subtract),*EXPAND_EIW,ptr::null());
    if name.is_null() { return ptr::null_mut(); }
    parse::format_event_name_into(core::slice::from_raw_parts_mut(crate::options::host::io_buffer(),IO_CAPACITY),subtract,bytes(name));
    crate::options::host::io_buffer()
});
fn parse_rulerformat_width(text: &[u8]) -> Option<i32> {
    let mut rest = text.strip_prefix(b"%")?;
    rest = rest.strip_prefix(b"-").unwrap_or(rest);
    let (width, consumed) = reovim_base::text::getdigits_i32_bytes(rest, true, 0);
    (width != 0 && rest.get(consumed) == Some(&b'(')).then_some(width)
}

export!(reovim_did_set_statustabline_rulerformat, (args:*mut OptionSet, ruler:bool, column:bool) -> *const u8, {
    let window = (*args).window;
    let variable = (*args).variable.cast::<*mut u8>();
    if ruler { reovim_base::editor_globals::set_ru_wid(0); }
    else if column { *WindowRef::from_raw_unchecked(window).field(win::NRWIDTH_LINES) = 0; }
    let mut result = ptr::null();
    let mut value = *variable;
    let statusline = (*args).index == STATUSLINE_INDEX;
    if statusline && ((*args).flags & 1 != 0 || (*args).flags & 2 == 0) && *value == 0 {
        free_option(*variable);
        let default = reovim_get_option_default((*args).index,(*args).flags);
        *variable = duplicate_option_text(bytes(default.data.string.data));
        value = *variable;
    }
    if statusline && !window.is_null() && WindowRef::from_raw_unchecked(window).read(win::FLOATING_WIN) {
        let win = WindowRef::from_raw_unchecked(window);
        crate::value::window::reovim_win_config_float(win.as_ptr(), win.field(win::CONFIG));
    }
    let val_bytes = bytes(value);
    if ruler && val_bytes.starts_with(b"%") {
        if let Some(width) = parse_rulerformat_width(val_bytes) {
            result = reovim_check_stl_option(reovim_base::option_values::RULERFORMAT.read().as_ptr().cast());
            if result.is_null() { reovim_base::editor_globals::set_ru_wid(width); }
            else if !bytes(*variable).starts_with(b"%!") { result = reovim_check_stl_option(reovim_base::option_values::RULERFORMAT.read().as_ptr().cast()); }
        } else if !bytes(*variable).starts_with(b"%!") { result = reovim_check_stl_option(reovim_base::option_values::RULERFORMAT.read().as_ptr().cast()); }
    } else if ruler || !val_bytes.starts_with(b"%!") { result = reovim_check_stl_option(value); }
    if ruler && result.is_null() { crate::upcalls_l6_screen::reovim_upcall_l6s_comp_col(); }
    result
});
export!(reovim_parse_border_opt, (value:*mut u8) -> bool, {
    let mut config = core::mem::MaybeUninit::<crate::value::abi_types::Config>::uninit();
    crate::options::retired::init_window_config(config.as_mut_ptr().cast());
    let mut error = crate::script::api_object::ApiError{kind:-1,message:ptr::null_mut()};
    let result = crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_win_config_winborder(config.as_mut_ptr(),value,&mut error);
    crate::options::host::clear_error(&mut error);
    result
});
option_cb!(reovim_did_set_winborder, (_args:*mut OptionSet) -> *const u8, {
    if reovim_parse_border_opt(reovim_base::option_values::WINBORDER.read().as_ptr().cast_mut().cast()) { ptr::null() } else { crate::options::host::invalid_argument() }
});
option_cb!(reovim_did_set_pumborder, (_args:*mut OptionSet) -> *const u8, {
    if reovim_parse_border_opt(reovim_base::option_values::PUMBORDER.read().as_ptr().cast_mut().cast()) { ptr::null() } else { crate::options::host::invalid_argument() }
});

#[repr(C)]
pub struct LocalOptionField {
    pub owner: u8,
    pub condition: u8,
    pub offset: usize,
}
/// # Safety
/// `index` must be a valid option index and current buffer/window state must be live.
pub unsafe fn option_variable(index: i32, flags: i32) -> *mut c_void {
    // SAFETY: Caller guarantees `index` is valid and current buffer/window globals are initialized.
    unsafe {
        option_scope_variable(
            lifecycle::reovim_get_option(index),
            flags,
            *crate::value::window::host::current_buf(),
            *crate::value::window::host::current_win(),
            Some(index),
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LocalOptionOwner {
    Buffer,
    Window,
    WindowSyntax,
}

impl LocalOptionOwner {
    fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            1 => Some(Self::Buffer),
            2 => Some(Self::Window),
            3 => Some(Self::WindowSyntax),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LocalOptionCondition {
    Always,
    NonEmptyString,
    NonNegativeI32,
    NonNegativeI64,
    NotUnsetUndoLevels,
}

impl LocalOptionCondition {
    fn from_raw(raw: u8) -> Self {
        match raw {
            0 => Self::Always,
            1 => Self::NonEmptyString,
            2 => Self::NonNegativeI32,
            3 => Self::NonNegativeI64,
            4 => Self::NotUnsetUndoLevels,
            _ => unreachable!(),
        }
    }
}

unsafe fn local_option_pointer(
    entry: &LocalOptionField,
    buffer: *mut c_void,
    window: *mut c_void,
) -> *mut c_void {
    // SAFETY: Caller guarantees `buffer` or `window` matches `entry.owner` and is live.
    unsafe {
        let Some(owner) = LocalOptionOwner::from_raw(entry.owner) else {
            return ptr::null_mut();
        };
        let object = match owner {
            LocalOptionOwner::Buffer => buffer,
            LocalOptionOwner::Window => window,
            LocalOptionOwner::WindowSyntax => {
                WindowRef::from_raw_unchecked(window).read(win::SYNTAX)
            }
        };
        field::<c_void>(object, entry.offset)
    }
}
fn option_single_scope(index: i32, scope: u8) -> bool {
    index != -1
        && !lifecycle::reovim_option_is_global_local(index)
        && reovim_option_has_scope(index, i32::from(scope))
}
// Indexed internal consumers retain their index; pointer ABI callers recover it lazily.
#[inline(always)]
unsafe fn option_effective_variable(
    option: *mut c_void,
    buffer: *mut c_void,
    window: *mut c_void,
    known_index: Option<i32>,
) -> *mut c_void {
    // SAFETY: Caller guarantees `option` is a table entry and `buffer`/`window` are valid for the option's scope.
    unsafe {
        let global: *mut c_void = load(option, OPTION_VAR);
        let default = field::<OptionValue>(option, OPTION_DEFAULT);
        if (load::<bool>(option, OPTION_IMMUTABLE)
            && global == ptr::addr_of_mut!((*default).data).cast())
            || load::<u8>(option, OPTION_SCOPES) == 1
        {
            return global;
        }
        let index = known_index.unwrap_or_else(|| lifecycle::reovim_get_opt_idx(option));
        let entry = &crate::options::retired::LOCAL_OPTION_FIELDS[index as usize];
        let local = local_option_pointer(entry, buffer, window);
        if local.is_null() {
            crate::message::reovim_iemsg(crate::options::retired::translate(
                c"E356: get_varp ERROR".as_ptr().cast(),
            ));
            return BufferRef::from_raw_unchecked(buffer)
                .field(buf::WRAPMARGIN)
                .cast::<c_void>();
        }
        let set = match LocalOptionCondition::from_raw(entry.condition) {
            LocalOptionCondition::Always => true,
            LocalOptionCondition::NonEmptyString => *local.cast::<*const u8>().read() != 0,
            LocalOptionCondition::NonNegativeI32 => local.cast::<i32>().read() >= 0,
            LocalOptionCondition::NonNegativeI64 => local.cast::<i64>().read() >= 0,
            LocalOptionCondition::NotUnsetUndoLevels => local.cast::<i64>().read() != -123456,
        };
        if set { local } else { global }
    }
}
#[inline(always)]
unsafe fn option_scope_variable(
    option: *mut c_void,
    flags: i32,
    buffer: *mut c_void,
    window: *mut c_void,
    known_index: Option<i32>,
) -> *mut c_void {
    // SAFETY: Caller guarantees `option` is a table entry and `buffer`/`window` are live when local scope applies.
    unsafe {
        let scopes = load::<u8>(option, OPTION_SCOPES);
        if flags & 1 != 0 && scopes != 1 {
            if scopes == 2 {
                return option_effective_variable(option, buffer, window, known_index)
                    .cast::<u8>()
                    .add(WINDOW_OPTIONS_SIZE)
                    .cast();
            }
            return load(option, OPTION_VAR);
        }
        if flags & 2 != 0 && !scopes.is_power_of_two() {
            let index = known_index.unwrap_or_else(|| lifecycle::reovim_get_opt_idx(option));
            let entry = &crate::options::retired::FORCED_LOCAL_OPTION_FIELDS[index as usize];
            let local = local_option_pointer(entry, buffer, window);
            if local.is_null() {
                std::process::abort();
            }
            return local;
        }
        option_effective_variable(option, buffer, window, known_index)
    }
}
export!(reovim_get_varp_from, (option:*mut c_void, buffer:*mut c_void, window:*mut c_void) -> *mut c_void, {
    option_effective_variable(option,buffer,window,None)
});
export!(reovim_get_varp_scope_from, (option:*mut c_void, flags:i32, buffer:*mut c_void, window:*mut c_void) -> *mut c_void, {
    option_scope_variable(option,flags,buffer,window,None)
});
option_safe!(reovim_get_option_value, (index:i32, flags:i32) -> OptionValue, {
    if index == -1 { return OptionValue{kind:-1,data:OptionData{number:0}}; }
    let local = option_variable(index,flags);
    reovim_optval_copy(reovim_optval_from_varp(index,local))
});

export!(reovim_check_options, () -> (), {
    for index in 0..OPTION_COUNT {
        let option = lifecycle::reovim_get_option(index as i32);
        if load::<i32>(option,OPTION_TYPE) == 2 && !load::<*mut c_void>(option,OPTION_VAR).is_null() {
            let value = reovim_get_varp_from(option,*crate::value::window::host::current_buf(),*crate::value::window::host::current_win()).cast::<*mut u8>();
            if (*value).is_null() { *value = crate::options::host::empty(); }
        }
    }
});
export!(reovim_validate_opt_idx, (window:*mut c_void, index:i32, option_flags:i32, flags:u32, prefix:i32, error:*mut *const u8) -> i32, {
    if load::<i32>(lifecycle::reovim_get_option(index),OPTION_TYPE) != 0 && prefix != 1 { *error = crate::options::host::invalid_argument(); return 0; }
    let window_local = option_single_scope(index,1);
    if option_flags & 8 != 0 && !window_local { return 0; }
    if option_flags & 16 != 0 && window_local { return 0; }
    if option_flags & 4 != 0 {
        if flags & (1<<14) != 0 { *error = crate::options::host::modeline_error(); return 0; }
        if flags & (1<<23) != 0 && !reovim_base::option_values::MODELINEEXPR.get() { *error = crate::options::host::modeline_expression_error(); return 0; }
        if WindowRef::from_raw_unchecked(window).read(win::DIFF) != 0 && (index == crate::options::FOLDMETHOD_INDEX || index == WRAP_INDEX) { return 0; }
    }
    if reovim_base::editor_globals::sandbox() != 0 && flags & (1<<14) != 0 { *error = crate::options::host::sandbox_error(); return 0; }
    1
});
export!(reovim_check_redraw_for, (buffer:*mut c_void, window:*mut c_void, flags:u32) -> (), {
    let all = flags & ((1<<8)|(1<<9)) == ((1<<8)|(1<<9));
    if flags & (1<<7) != 0 || all { crate::value::window::host::status_redraw_all(); }
    if flags & (1<<6) != 0 || all { reovim_base::editor_globals::set_redraw_tabline(true); }
    if flags & ((1<<8)|(1<<9)) != 0 || all {
        if flags & (1<<22) != 0 { crate::value::window::eval_retired::reovim_window_redraw_level(window,40); }
        else { crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(window); }
    }
    if flags & (1<<9) != 0 { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_later(buffer,40); }
    if all { crate::options::host::all_redraw(40); }
});
export!(reovim_insecure_flag, (window:*mut c_void, index:i32, flags:i32) -> *mut u32, {
    let table = if flags & 2 != 0 {
        debug_assert!(!window.is_null());
        &crate::options::retired::INSECURE_LOCAL_FIELDS
    } else {
        &crate::options::retired::INSECURE_GLOBAL_FIELDS
    };
    let entry = &table[index as usize];
    if entry.owner == 0 { return field::<u32>(lifecycle::reovim_get_option(index),OPTION_FLAGS); }
    let buffer = if entry.owner == 1 { WindowRef::from_raw_unchecked(window).read(win::BUFFER) } else { ptr::null_mut() };
    local_option_pointer(entry,buffer,window).cast()
});
export!(reovim_didset_window_options, (window:*mut c_void, valid_cursor:bool) -> (), {
    if WindowRef::from_raw_unchecked(window).read(win::WRAP) != 0 { *WindowRef::from_raw_unchecked(window).field(win::LEFTCOL) = 0; }
    else { *WindowRef::from_raw_unchecked(window).field(win::SKIPCOL) = 0; }
    let _ = crate::value::window::reovim_check_colorcolumn(core::ptr::null(), window);
    crate::upcalls_l5_edit::reovim_upcall_l5e_i_briopt_check(ptr::null_mut(),window);
    reovim_fill_culopt_flags(ptr::null_mut(),window);
    reovim_set_chars_option(window,WindowRef::from_raw_unchecked(window).read(win::FILLCHARS).cast_const(),0,true,ptr::null_mut(),0);
    reovim_set_chars_option(window,WindowRef::from_raw_unchecked(window).read(win::LISTCHARS).cast_const(),1,true,ptr::null_mut(),0);
    reovim_parse_winhl_opt(ptr::null(),window);
    lifecycle::reovim_check_blending(window);
    crate::value::window::reovim_set_winbar_win(window,false,valid_cursor);
    reovim_check_signcolumn(ptr::null_mut(),window);
    *WindowRef::from_raw_unchecked(window).field(win::GRID_BLENDING) = WindowRef::from_raw_unchecked(window).read(win::BLEND) > 0;
});
export!(reovim_didset_options2, () -> (), {
    crate::upcalls_l4_display::reovim_upcall_l4d_hg_changed();
    reovim_set_chars_option(*crate::value::window::host::current_win(),WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(win::FILLCHARS).cast_const(),0,true,ptr::null_mut(),0);
    reovim_set_chars_option(*crate::value::window::host::current_win(),WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(win::LISTCHARS).cast_const(),1,true,ptr::null_mut(),0);
    crate::upcalls_l4_eval::reovim_upcall_l4e_check_opt_wim();
    let buffer = *crate::value::window::host::current_buf();
    let soft = BufferRef::from_raw_unchecked(buffer).field(buf::SOFT_TABSTOPS);
    crate::allocation::xfree((*soft).cast());
    crate::upcalls_l3::reovim_upcall_l3_tabstop_set(BufferRef::from_raw_unchecked(buffer).read(buf::SOFT_TABSTOP_TEXT),soft);
    let buffer = *crate::value::window::host::current_buf();
    let hard = BufferRef::from_raw_unchecked(buffer).field(buf::TABSTOPS);
    crate::allocation::xfree((*hard).cast());
    crate::upcalls_l3::reovim_upcall_l3_tabstop_set(BufferRef::from_raw_unchecked(buffer).read(buf::TABSTOP_TEXT),hard);
});

export!(reovim_parse_winhl_opt, (value:*const u8, window:*mut c_void) -> bool, {
    let position = if !value.is_null() { value }
        else if !window.is_null() { WindowRef::from_raw_unchecked(window).read(win::HIGHLIGHT) }
        else { crate::options::host::empty().cast_const() };
    if *position == 0 {
        if !window.is_null() && WindowRef::from_raw_unchecked(window).read(win::WINHL_NAMESPACE)>0
            && WindowRef::from_raw_unchecked(window).read(win::HIGHLIGHT_NAMESPACE) == WindowRef::from_raw_unchecked(window).read(win::WINHL_NAMESPACE) {
            *WindowRef::from_raw_unchecked(window).field(win::HIGHLIGHT_NAMESPACE) = 0;
            *WindowRef::from_raw_unchecked(window).field(win::HIGHLIGHT_DIRTY) = true;
        }
        return true;
    }
    let mut namespace = 0;
    if !window.is_null() {
        if WindowRef::from_raw_unchecked(window).read(win::WINHL_NAMESPACE) == 0 {
            *WindowRef::from_raw_unchecked(window).field(win::WINHL_NAMESPACE) = crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_create_anonymous_namespace_native();
        } else {
            crate::upcalls_l2::reovim_upcall_l2_bump_decor_provider_hl_valid(WindowRef::from_raw_unchecked(window).read(win::WINHL_NAMESPACE));
        }
        namespace = WindowRef::from_raw_unchecked(window).read(win::WINHL_NAMESPACE);
        if WindowRef::from_raw_unchecked(window).read(win::HIGHLIGHT_NAMESPACE) <= 0 { *WindowRef::from_raw_unchecked(window).field(win::HIGHLIGHT_NAMESPACE) = namespace; }
    }
    let mut remaining = bytes(position);
    while !remaining.is_empty() {
        let Some(colon) = remaining.iter().position(|&c| c == b':') else { return false; };
        let targets = &remaining[colon+1..];
        let highlight = targets.as_ptr();
        let length = targets.iter().position(|&c| c == b',').unwrap_or(targets.len());
        let group = if length != 0 { crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_check_group(highlight,length) } else { -1 };
        if group == 0 { return false; }
        let link = if colon != 0 { crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_check_group(remaining.as_ptr(),colon) } else { 0 };
        if link == 0 { return false; }
        if !window.is_null() {
            let attributes = crate::script::api_object::HlAttrs { rgb_ae_attr:0x4000,cterm_ae_attr:0,rgb_fg_color:-1,rgb_bg_color:-1,rgb_sp_color:-1,cterm_fg_color:0,cterm_bg_color:0,hl_blend:-1,url:-1 };
            crate::upcalls_l2::reovim_upcall_l2_ns_hl_def(namespace,link,attributes,group,ptr::null_mut());
        }
        remaining = targets.get(length+1..).unwrap_or_default();
    }
    if !window.is_null() { *WindowRef::from_raw_unchecked(window).field(win::HIGHLIGHT_DIRTY) = true; }
    true
});

#[repr(C)]
pub struct NumberRule {
    pub kind: u8,
    pub minimum: i64,
    pub maximum: i64,
}
export!(reovim_check_num_option_bounds, (index:i32, value:*mut i64, error:*mut u8, capacity:usize) -> *const u8, {
    let mut result = ptr::null();
    if index == LINES_INDEX {
        if reovim_base::editor_globals::full_screen() {
            let minimum = crate::value::window::reovim_min_rows_for_all_tabpages();
            if *value < i64::from(minimum) {
                snprintf(error, capacity, crate::options::retired::translate(c"E593: Need at least %d lines".as_ptr().cast()), minimum);
                result = error;
                *value = i64::from(minimum);
            }
        }
        *value = (*value).min(i32::MAX as i64);
    } else if index == COLUMNS_INDEX {
        if *value < MIN_COLUMNS as i64 && reovim_base::editor_globals::full_screen() {
            snprintf(error, capacity, crate::options::retired::translate(c"E594: Need at least %d columns".as_ptr().cast()), MIN_COLUMNS);
            result = error;
            *value = MIN_COLUMNS as i64;
        }
        *value = (*value).min(i32::MAX as i64);
    } else if index == PUMBLEND_INDEX {
        *value = (*value).clamp(0,100);
    } else if index == SCROLLJUMP_INDEX {
        if (*value < -100 || *value >= *SCREEN_ROWS as i64) && reovim_base::editor_globals::full_screen() { result = crate::options::host::scroll_error(); *value = 1; }
    } else if index == SCROLL_INDEX {
        let height = WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(win::VIEW_HEIGHT) as i64;
        if (*value <= 0 || (*value > height && height > 0)) && reovim_base::editor_globals::full_screen() {
            if *value != 0 { result = crate::options::host::scroll_error(); }
            *value = crate::value::window::control::curwin_default_scroll();
        }
    }
    result
});
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NumberRuleKind {
    None,
    PositiveRange,
    Range,
    AlwaysInvalid,
    ClampConstant,
    ZeroBecomesThree,
    NonNegativeFullscreen,
    QuickfixRange,
    MinHeight,
    DesiredHeight,
    MinWidth,
    DesiredWidth,
}

impl NumberRuleKind {
    fn from_raw(raw: u8) -> Self {
        match raw {
            1 => Self::PositiveRange,
            2 => Self::Range,
            3 => Self::AlwaysInvalid,
            4 => Self::ClampConstant,
            5 => Self::ZeroBecomesThree,
            6 => Self::NonNegativeFullscreen,
            7 => Self::QuickfixRange,
            8 => Self::MinHeight,
            9 => Self::DesiredHeight,
            10 => Self::MinWidth,
            11 => Self::DesiredWidth,
            _ => Self::None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NumberRuleError {
    Positive,
    InvalidArgument,
    QuickfixMin,
    QuickfixMax,
    Height,
    Width,
}

#[derive(Clone, Copy, Debug)]
struct NumberRuleContext {
    full_screen: bool,
    min_height: i64,
    desired_height: i64,
    min_width: i64,
    desired_width: i64,
}

fn validate_number_rule(
    number: i64,
    rule: &NumberRule,
    ctx: NumberRuleContext,
) -> Result<i64, NumberRuleError> {
    if !(i64::from(i32::MIN)..=i64::from(i32::MAX)).contains(&number) {
        return Err(NumberRuleError::InvalidArgument);
    }
    match NumberRuleKind::from_raw(rule.kind) {
        NumberRuleKind::PositiveRange => {
            if number < rule.minimum {
                return Err(NumberRuleError::Positive);
            }
            if number > rule.maximum {
                return Err(NumberRuleError::InvalidArgument);
            }
            Ok(number)
        }
        NumberRuleKind::Range => {
            if number < rule.minimum || number > rule.maximum {
                Err(NumberRuleError::InvalidArgument)
            } else {
                Ok(number)
            }
        }
        NumberRuleKind::AlwaysInvalid => Err(NumberRuleError::InvalidArgument),
        NumberRuleKind::ClampConstant => Ok(rule.minimum),
        NumberRuleKind::ZeroBecomesThree => {
            if number == 0 {
                Ok(3)
            } else if number == 3 {
                Ok(number)
            } else {
                Err(NumberRuleError::InvalidArgument)
            }
        }
        NumberRuleKind::NonNegativeFullscreen => {
            if number < 0 && ctx.full_screen {
                Err(NumberRuleError::Positive)
            } else {
                Ok(number)
            }
        }
        NumberRuleKind::QuickfixRange => {
            if number < rule.minimum {
                Err(NumberRuleError::QuickfixMin)
            } else if number > rule.maximum {
                Err(NumberRuleError::QuickfixMax)
            } else {
                Ok(number)
            }
        }
        NumberRuleKind::MinHeight => {
            if number < 1 {
                Err(NumberRuleError::Positive)
            } else if ctx.min_height > number {
                Err(NumberRuleError::Height)
            } else {
                Ok(number)
            }
        }
        NumberRuleKind::DesiredHeight => {
            if number < 0 {
                Err(NumberRuleError::Positive)
            } else if number > ctx.desired_height {
                Err(NumberRuleError::Height)
            } else {
                Ok(number)
            }
        }
        NumberRuleKind::MinWidth => {
            if number < 1 {
                Err(NumberRuleError::Positive)
            } else if ctx.min_width > number {
                Err(NumberRuleError::Width)
            } else {
                Ok(number)
            }
        }
        NumberRuleKind::DesiredWidth => {
            if number < 0 {
                Err(NumberRuleError::Positive)
            } else if number > ctx.desired_width {
                Err(NumberRuleError::Width)
            } else {
                Ok(number)
            }
        }
        NumberRuleKind::None => Ok(number),
    }
}

export!(reovim_validate_num_option, (index:i32, value:*mut i64, error:*mut u8, capacity:usize) -> *const u8, {
    let rule = &crate::options::retired::OPTION_NUMBER_RULES[index as usize];
    let ctx = NumberRuleContext {
        full_screen: reovim_base::editor_globals::full_screen(),
        min_height: reovim_base::option_values::WINMINHEIGHT.get(),
        desired_height: reovim_base::option_values::WINHEIGHT.get(),
        min_width: reovim_base::option_values::WINMINWIDTH.get(),
        desired_width: reovim_base::option_values::WINWIDTH.get(),
    };
    match validate_number_rule(*value, rule, ctx) {
        Ok(validated) => *value = validated,
        Err(NumberRuleError::Positive) => return crate::options::host::positive_error(),
        Err(NumberRuleError::InvalidArgument) => return crate::options::host::invalid_argument(),
        Err(NumberRuleError::QuickfixMin) => return crate::options::host::quickfix_min_error(),
        Err(NumberRuleError::QuickfixMax) => return crate::options::host::quickfix_max_error(),
        Err(NumberRuleError::Height) => return crate::options::host::height_error(),
        Err(NumberRuleError::Width) => return crate::options::host::width_error(),
    }
    reovim_check_num_option_bounds(index,value,error,capacity)
});

fn parse_termcode_key(arg: &[u8], has_left: bool) -> Option<i32> {
    if arg.len() >= 4 && arg[0] == b't' && arg[1] == b'_' {
        let valid = !has_left || arg.get(4) == Some(&b'>');
        Some(if valid {
            -(i32::from(arg[2]) + (i32::from(arg[3]) << 8))
        } else {
            0
        })
    } else {
        None
    }
}

export!(reovim_find_key_len, (argument:*const u8, length:usize, has_left:bool) -> i32, {
    let slice_len = if has_left && length == 4 && *argument == b't' { 5 } else { length };
    if let Some(key) = parse_termcode_key(core::slice::from_raw_parts(argument, slice_len), has_left) {
        key
    } else if has_left {
        let mut source = argument.sub(1);
        let mut modifiers = 0;
        let key = crate::keycodes::reovim_find_special_key(&mut source,length+1,&mut modifiers,0x0b,ptr::null_mut());
        if modifiers != 0 { 0 } else { key }
    } else { 0 }
});
fn parse_ctrl_or_single_key(arg: &[u8]) -> i32 {
    if arg.len() >= 2 && arg[0] == b'^' {
        let key = i32::from(arg[1].to_ascii_uppercase() ^ 0x40);
        if key == 0 { ZERO_KEY } else { key }
    } else {
        i32::from(arg.first().copied().unwrap_or(0))
    }
}

export!(reovim_string_to_key, (argument:*mut u8) -> i32, {
    let arg_bytes = bytes(argument);
    if arg_bytes.len() >= 2 && arg_bytes[0] == b'<' {
        return reovim_find_key_len(argument.add(1), arg_bytes.len(), true);
    }
    parse_ctrl_or_single_key(arg_bytes)
});
fn resolve_boolean_option_value(previous: i32, current: i32, next: i32, prefix: i32) -> i32 {
    if next == i32::from(b'!') {
        match previous {
            -1 => -1,
            0 => 1,
            1 => 0,
            _ => unreachable!(),
        }
    } else if prefix == 2 {
        current ^ 1
    } else {
        i32::from(prefix != 0)
    }
}

fn is_wildchar_key_literal(source: &[u8]) -> bool {
    matches!(source.first(), Some(b'<' | b'^'))
        || (source.first().is_some_and(|b| !b.is_ascii_digit())
            && matches!(source.get(1), None | Some(b' ' | b'\t')))
}

fn apply_number_option_op(old: i64, number: i64, operation: i32) -> i64 {
    match operation {
        OP_ADD => old.wrapping_add(number),
        OP_PREPEND => old.wrapping_mul(number),
        OP_REMOVE => old.wrapping_sub(number),
        _ => number,
    }
}

export!(reovim_get_option_newval, (index:i32, flags:i32, prefix:i32, argument:*mut *mut u8, next:i32, operation:i32, option_flags:u32, variable:*mut c_void, _error:*mut u8, _capacity:usize, error_message:*mut *const u8) -> OptionValue, {
    debug_assert!(!variable.is_null());
    let option = lifecycle::reovim_get_option(index);
    let previous = reovim_optval_from_varp(index,if global_local_option(index) && flags & 2 != 0 {
        reovim_get_varp_from(option,*crate::value::window::host::current_buf(),*crate::value::window::host::current_win())
    } else { variable });
    let nil = OptionValue{kind:-1,data:OptionData{number:0}};
    if next == b'&' as i32 { return reovim_optval_copy(reovim_get_option_default(index,1)); }
    if next == b'<' as i32 {
        if global_local_option(index) && flags & 2 == 0 { reovim_set_option_value(index,reovim_get_option_unset_value(index),2); }
        return reovim_get_option_value(index,1);
    }
    match previous.kind {
        -1=>std::process::abort(),
        0=>{
            let boolean = resolve_boolean_option_value(previous.data.boolean, variable.cast::<i32>().read(), next, prefix);
            OptionValue{kind:0,data:OptionData{boolean}}
        },
        1=>{
            let source = (*argument).add(1);
            let source_bytes = bytes(source);
            let old = previous.data.number;
            let mut number = 0;
            if (variable == reovim_base::option_values::WILDCHAR.as_ptr().cast() || variable == reovim_base::option_values::WILDCHARM.as_ptr().cast())
                && is_wildchar_key_literal(source_bytes) {
                number = reovim_string_to_key(source) as i64;
                if number == 0 { *error_message = crate::options::host::invalid_argument(); return nil; }
            } else if matches!(source_bytes.first(), Some(b'-')) || source_bytes.first().is_some_and(u8::is_ascii_digit) {
                let mut length = 0;
                crate::text::reovim_text_str2nr(source,ptr::null_mut(),&mut length,15,&mut number,ptr::null_mut(),0,true,ptr::null_mut());
                if length == 0 || !matches!(source_bytes.get(length as usize), None | Some(b' ' | b'\t')) {
                    *error_message = crate::options::host::number_required_error();
                    return nil;
                }
            } else { *error_message = crate::options::host::number_required_error(); return nil; }
            number = apply_number_option_op(old, number, operation);
            OptionValue{kind:1,data:OptionData{number}}
        },
        2=>{
            let mut operation = operation;
            let text = reovim_stropt_get_newval(next,index,argument,variable,previous.data.string.data,&mut operation,option_flags);
            OptionValue{kind:2,data:OptionData{string:OptionString{data:text,size:bytes(text).len()}}}
        },
        _=>unreachable!(),
    }
});

// OptionContext moved to reovim_base::options_consts.
export!(reovim_set_option_sctx, (index:i32, flags:i32, context:OptionContext) -> (), {
    let mut context = context;
    let both = flags & 3 == 0;
    if flags & 4 == 0 {
        let stack = crate::value::abi_types::exestack.get().cast_const();
        context.line = context.line.wrapping_add((*stack).data.add(((*stack).len - 1) as usize * 32).cast::<i32>().read());
    }
    crate::upcalls::reovim_lua_set_sctx((&raw mut context).cast());
    let option = lifecycle::reovim_get_option(index);
    if both || flags & 1 != 0 || option_single_scope(index,0) { field::<OptionContext>(option,OPTION_CONTEXT).write(context); }
    if both || flags & 2 != 0 {
        let scopes = load::<u8>(option,OPTION_SCOPES);
        let indices = field::<isize>(option,OPTION_SCOPE_INDICES);
        if scopes & 4 != 0 {
            BufferRef::from_raw_unchecked(*crate::value::window::host::current_buf()).field(buf::SCRIPT_CONTEXTS).offset(*indices.add(2)).write(context);
        } else if scopes & 2 != 0 {
            let scope_index = *indices.add(1);
            WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).field(win::SCRIPT_CONTEXTS).offset(scope_index).write(context);
            if both { WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).field(win::ALL_SCRIPT_CONTEXTS).offset(scope_index).write(context); }
        }
    }
});
export!(reovim_didset_options_sctx, (flags:i32, indices:*mut i32) -> (), {
    let mut indices = indices;
    while *indices != -1 {
        reovim_set_option_sctx(*indices,flags,*crate::options::host::current_context());
        indices = indices.add(1);
    }
});
export!(reovim_do_syntax_autocmd, (buffer:*mut c_void, changed:bool) -> (), {
    *SYNTAX_RECURSION += 1;
    *BufferRef::from_raw_unchecked(buffer).field(buf::FLAGS) |= SYN_SET_FLAG;
    let name = BufferRef::from_raw_unchecked(buffer).read(buf::SYNTAX_OPTION);
    let filename = BufferRef::from_raw_unchecked(buffer).read(buf::FNAME);
    crate::options::host::autocommands(SYNTAX_EVENT,name,filename,changed || *SYNTAX_RECURSION == 1,buffer);
    *SYNTAX_RECURSION -= 1;
});
fn format_spelllang_runtime_glob(name: &[u8]) -> Option<[u8; 200]> {
    let name = name.strip_prefix(b"cjk,").unwrap_or(name);
    let length = name
        .iter()
        .take_while(|c| c.is_ascii_alphanumeric() || **c == b'-')
        .count();
    if length == 0 {
        return None;
    }
    let mut output = [0u8; 200];
    let mut position = 0usize;
    for part in [b"spell/".as_slice(), &name[..length], b".*".as_slice()] {
        let copied = part.len().min(199 - position);
        output[position..position + copied].copy_from_slice(&part[..copied]);
        position += copied;
    }
    Some(output)
}

export!(reovim_do_spelllang_source, (window:*mut c_void) -> (), {
    let syntax = WindowRef::from_raw_unchecked(window).read(win::SYNTAX);
    let name = reovim_base::typed_refs::LiveSynBlock::from_raw(syntax)
        .expect("live synblock")
        .read(reovim_base::typed_refs::synblock::SPELL_LANGUAGE);
    if let Some(mut output) = format_spelllang_runtime_glob(bytes(name)) {
        crate::upcalls_runtime::reovim_upcall_rt_source_runtime_vim_lua(output.as_mut_ptr(), 1);
    }
});
export!(reovim_apply_optionset_autocmd, (index:i32, flags:i32, old:OptionValue, old_global:OptionValue, old_local:OptionValue, new:OptionValue, error:*const u8) -> (), {
    if reovim_base::editor_globals::starting() != 0 || !error.is_null() || *crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_str(OPTION_TYPE_VAR) != 0 { return; }
    let mut old_tv = crate::options::host::option_as_tv(old,false);
    let mut global_tv = crate::options::host::option_as_tv(old_global,false);
    let mut local_tv = crate::options::host::option_as_tv(old_local,false);
    let mut new_tv = crate::options::host::option_as_tv(new,false);
    crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_tv(OPTION_OLD_VAR,&mut old_tv);
    crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_tv(OPTION_NEW_VAR,&mut new_tv);
    let kind = if flags & 2 != 0 { b"local".as_slice() } else { b"global".as_slice() };
    crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(OPTION_TYPE_VAR,kind.as_ptr(),kind.len() as isize);
    if flags & 2 != 0 {
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(OPTION_COMMAND_VAR,c"setlocal".as_ptr().cast(),8);
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_tv(OPTION_OLD_LOCAL_VAR,&mut old_tv);
    }
    if flags & 1 != 0 {
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(OPTION_COMMAND_VAR,c"setglobal".as_ptr().cast(),9);
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_tv(OPTION_OLD_GLOBAL_VAR,&mut old_tv);
    }
    if flags & 3 == 0 {
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(OPTION_COMMAND_VAR,c"set".as_ptr().cast(),3);
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_tv(OPTION_OLD_LOCAL_VAR,&mut local_tv);
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_tv(OPTION_OLD_GLOBAL_VAR,&mut global_tv);
    }
    if flags & 4 != 0 {
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(OPTION_COMMAND_VAR,c"modeline".as_ptr().cast(),8);
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_tv(OPTION_OLD_LOCAL_VAR,&mut old_tv);
    }
    crate::options::host::autocommands(OPTIONSET_EVENT,load(lifecycle::reovim_get_option(index),OPTION_NAME),ptr::null_mut(),false,ptr::null_mut());
    crate::upcalls_l4_eval::reovim_upcall_l4e_v_reset_options();
});
export!(reovim_validate_option_value, (index:i32, new:*mut OptionValue, flags:i32, error:*mut u8, capacity:usize) -> *const u8, {
    if global_local_option(index) && flags & 2 != 0 && reovim_optval_equal(*new,reovim_get_option_unset_value(index)) { return ptr::null(); }
    if (*new).kind == -1 {
        if flags == 1 { return crate::options::retired::translate(c"Cannot unset global option value".as_ptr().cast()); }
        *new = reovim_optval_copy(reovim_get_option_unset_value(index));
    } else if lifecycle::reovim_option_get_type(index) != (*new).kind {
        let representation = reovim_optval_to_cstr(*new);
        let option = lifecycle::reovim_get_option(index);
        snprintf(error, IO_CAPACITY, crate::options::retired::translate(c"Invalid value for option '%s': expected %s, got %s %s".as_ptr().cast()), load::<*const u8>(option,OPTION_NAME), option_type_name(lifecycle::reovim_option_get_type(index)), option_type_name((*new).kind), representation);
        crate::allocation::xfree(representation.cast());
        return error;
    } else if (*new).kind == 1 { return reovim_validate_num_option(index,ptr::addr_of_mut!((*new).data.number),error,capacity); }
    ptr::null()
});
export!(reovim_did_set_option, (index:i32, variable:*mut c_void, old:OptionValue, new:OptionValue, flags:i32, script_id:i32, direct:bool, replaced:bool, error:*mut u8, capacity:usize) -> *const u8, {
    let option = lifecycle::reovim_get_option(index);
    let mut new = new;
    let mut result = ptr::null();
    let mut restore_chartab = false;
    let mut changed = false;
    let mut checked = false;
    let mut args = OptionSet{variable,index,flags,old:old.data,new:new.data,value_checked:false,value_changed:false,restore_chartab:false,error,error_capacity:capacity,window:*crate::value::window::host::current_win(),buffer:*crate::value::window::host::current_buf()};
    if direct {} else if load::<bool>(option,OPTION_IMMUTABLE) && !reovim_optval_equal(old,new) { result = crate::options::host::unsupported_option(); }
    else if (reovim_base::editor_globals::secure() != 0 || reovim_base::editor_globals::sandbox() != 0) && load::<u32>(option,OPTION_FLAGS) & (1<<14) != 0 { result = crate::options::host::secure_error(); }
    else if new.kind == 2 && reovim_check_illegal_path_names(*variable.cast::<*mut u8>(),load(option,OPTION_FLAGS)) { result = crate::options::host::invalid_argument(); }
    else if let Some(callback) = load::<Option<unsafe extern "C" fn(*mut OptionSet)->*const u8>>(option,OPTION_SET_CALLBACK) {
        result = callback(&mut args);
        changed = args.value_changed;
        checked = args.value_checked;
        restore_chartab = args.restore_chartab;
    }
    if !result.is_null() {
        reovim_set_option_varp(index,variable,old,true);
        if restore_chartab { crate::upcalls_l4_eval::reovim_upcall_l4e_t_buf_init_chartab(*crate::value::window::host::current_buf(),true); }
        return result;
    }
    new = reovim_optval_from_varp(index,variable);
    if script_id != crate::options::NO_SCRIPT_ID {
        let context = if script_id == 0 { *crate::options::host::current_context() } else { OptionContext{id:script_id,sequence:0,line:0,channel:0} };
        reovim_set_option_sctx(index,flags,context);
    }
    reovim_optval_free(old);
    let both = flags & 3 == 0;
    if both {
        if global_local_option(index) {
            let local = option_variable(index,2);
            let unset = reovim_get_option_unset_value(index);
            reovim_set_option_varp(index,local,reovim_optval_copy(unset),true);
        } else {
            let global = option_variable(index,1);
            // An option without a local value has one variable, which holds the new value already.
            if global != variable { reovim_set_option_varp(index,global,reovim_optval_copy(new),true); }
        }
    }
    if direct { return result; }
    if variable == BufferRef::from_raw_unchecked(*crate::value::window::host::current_buf()).field(buf::SYNTAX_OPTION).cast() {
        reovim_do_syntax_autocmd(*crate::value::window::host::current_buf(),changed);
    } else if variable == BufferRef::from_raw_unchecked(*crate::value::window::host::current_buf()).field(buf::FILETYPE).cast() {
        if flags & 4 == 0 || changed { crate::options::retired::do_filetype_autocmd(*crate::value::window::host::current_buf(),changed); }
    } else if variable == field::<*mut u8>(WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(win::SYNTAX),crate::value::window::SYNTAX_SPELL_LANGUAGE).cast() {
        reovim_do_spelllang_source(*crate::value::window::host::current_win());
    }
    crate::upcalls_l6_screen::reovim_upcall_l6s_comp_col();
    if variable == MOUSE_OPTION.cast() { crate::options::host::set_mouse(); }
    else if (variable == reovim_base::option_values::FORMATLISTPAT.as_ptr().cast() || variable == BufferRef::from_raw_unchecked(*crate::value::window::host::current_buf()).field(buf::FORMATLIST).cast()) && WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(win::BRIOPT_LIST) != 0 { crate::options::host::all_redraw(40); }
    else if variable == reovim_base::option_values::WINBAR.as_ptr().cast() || variable == WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).field(win::WINBAR).cast() { crate::value::window::reovim_set_winbar(true); }
    let option_flags = load::<u32>(option,OPTION_FLAGS);
    if WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(win::CURSWANT) != MAX_COLUMN && option_flags & ((1<<20)|(1<<8)|(1<<9)) != 0 && option_flags & (1<<22) == 0 {
        *WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).field(win::SET_CURSWANT) = 1;
    }
    reovim_check_redraw_for(*crate::value::window::host::current_buf(),*crate::value::window::host::current_win(),option_flags);
    if result.is_null() {
        *field::<u32>(option,OPTION_FLAGS) |= 1<<3;
        let primary = reovim_insecure_flag(*crate::value::window::host::current_win(),index,flags);
        let local = if both { reovim_insecure_flag(*crate::value::window::host::current_win(),index,2) } else { ptr::null_mut() };
        if !checked && (reovim_base::editor_globals::secure() != 0 || reovim_base::editor_globals::sandbox() != 0 || flags & 4 != 0) {
            *primary |= 1<<18;
            if !local.is_null() { *local |= 1<<18; }
        } else if replaced {
            *primary &= !(1<<18);
            if !local.is_null() { *local &= !(1<<18); }
        }
    }
    result
});
/// Old/new option values `set_option` copied for OptionSet and UI `option_set`.
static SET_OPTION_SAVED_COPIES: core::sync::atomic::AtomicU64 =
    core::sync::atomic::AtomicU64::new(0);

/// Writes the saved-copy total to `RVI_SET_OPTION_COPY_STATS` at exit (test hook).
pub fn dump_set_option_copy_stats() {
    if let Ok(path) = std::env::var("RVI_SET_OPTION_COPY_STATS")
        && !path.is_empty()
    {
        let count = SET_OPTION_SAVED_COPIES.load(core::sync::atomic::Ordering::Relaxed);
        let _ = std::fs::write(&path, format!("{{\"saved_copies\":{count}}}\n"));
    }
}
export!(reovim_set_option, (index:i32, value:OptionValue, flags:i32, script_id:i32, direct:bool, replaced:bool, error:*mut u8, capacity:usize) -> *const u8, {
    debug_assert_ne!(index,-1);
    let mut value = value;
    if !direct {
        let result = reovim_validate_option_value(index,&mut value,flags,error,capacity);
        if !result.is_null() { reovim_optval_free(value); return result; }
    }
    let option = lifecycle::reovim_get_option(index);
    let both = flags & 3 == 0;
    let unset = reovim_is_option_local_value_unset(index);
    let variable = if both && global_local_option(index) { load(option,OPTION_VAR) } else { option_variable(index,flags) };
    let local = option_variable(index,2);
    let global = option_variable(index,1);
    let old = reovim_optval_from_varp(index,variable);
    let old_global = reovim_optval_from_varp(index,global);
    let old_local = if unset { old_global } else { reovim_optval_from_varp(index,local) };
    let used = if flags & 2 != 0 && unset { reovim_optval_from_varp(index,reovim_get_varp_from(option,*crate::value::window::host::current_buf(),*crate::value::window::host::current_win())) } else { old };
    // OptionSet (not while starting) reads the old values and the new one; a UI
    // option's `option_set` reads the new one. Copy only what one of them can read:
    // did_set_option frees the old values and may change the new one.
    let fires_optionset = !direct && reovim_base::editor_globals::starting() == 0;
    let ui_option = load::<u32>(option,OPTION_FLAGS) & (1<<5) != 0;
    let saved_old = fires_optionset.then(|| [used,old_global,old_local].map(|v| reovim_optval_copy(v)));
    let saved_new = (fires_optionset || (!direct && ui_option)).then(|| reovim_optval_copy(value));
    SET_OPTION_SAVED_COPIES.fetch_add(
        if saved_old.is_some() { 3 } else { 0 } + u64::from(saved_new.is_some()),
        core::sync::atomic::Ordering::Relaxed);
    let insecure = reovim_insecure_flag(*crate::value::window::host::current_win(),index,flags);
    let saved_secure = reovim_base::editor_globals::secure();
    if flags & 4 != 0 || reovim_base::editor_globals::sandbox() != 0 || (!replaced && *insecure & (1<<18) != 0) { reovim_base::editor_globals::set_secure(1); }
    reovim_set_option_varp(index,variable,value,false);
    let result = reovim_did_set_option(index,variable,old,value,flags,script_id,direct,replaced,error,capacity);
    reovim_base::editor_globals::set_secure(saved_secure);
    if result.is_null() && let Some(new) = saved_new {
        if let Some([used,global,local]) = saved_old { reovim_apply_optionset_autocmd(index,flags,used,global,local,new,result); }
        if ui_option {
            let name = load::<*mut u8>(option,OPTION_NAME);
            crate::upcalls_l6_ui::reovim_upcall_l6u_c_option_set(crate::script::api_object::ApiString{data:name,size:bytes(name).len()},reovim_optval_as_object(new));
        }
    }
    for v in saved_old.into_iter().flatten().chain(saved_new) { reovim_optval_free(v); }
    result
});
export!(reovim_set_option_value, (index:i32, value:OptionValue, flags:i32) -> *const u8, {
    debug_assert_ne!(index,-1);
    if reovim_base::editor_globals::sandbox() > 0 && load::<u32>(lifecycle::reovim_get_option(index),OPTION_FLAGS) & (1<<14) != 0 { return crate::options::retired::translate(crate::options::host::sandbox_error()); }
    reovim_set_option(index,reovim_optval_copy(value),flags,0,false,true,SET_VALUE_ERROR,IO_CAPACITY)
});
export!(reovim_set_option_direct, (index:i32, value:OptionValue, flags:i32, script_id:i32) -> (), {
    let option = lifecycle::reovim_get_option(index);
    let default = field::<OptionValue>(option,OPTION_DEFAULT);
    if load::<bool>(option,OPTION_IMMUTABLE) && load::<*mut c_void>(option,OPTION_VAR) == ptr::addr_of_mut!((*default).data).cast() { return; }
    let result = reovim_set_option(index,reovim_optval_copy(value),flags,script_id,true,true,SET_DIRECT_ERROR,IO_CAPACITY);
    debug_assert!(result.is_null());
});
export!(reovim_set_option_default, (index:i32, flags:i32) -> (), {
    let both=flags&3==0;
    let value=reovim_get_option_default(index,flags);
    reovim_set_option_direct(index,value,flags,(*crate::options::host::current_context()).id);
    if index==SCROLL_INDEX {
        crate::value::window::reovim_win_comp_scroll(*crate::value::window::host::current_win());
    }
    let flag=reovim_insecure_flag(*crate::value::window::host::current_win(),index,flags);
    *flag &= !(1<<18);
    if both {
        let flag=reovim_insecure_flag(*crate::value::window::host::current_win(),index,2);
        *flag &= !(1<<18);
    }
});
export!(reovim_set_options_default, (flags:i32) -> (), {
    for index in 0..OPTION_COUNT as i32 {
        if load::<u32>(lifecycle::reovim_get_option(index),OPTION_FLAGS)&(1<<2)==0 {
            reovim_set_option_default(index,flags);
        }
    }
    for window in reovim_base::live_state::all_windows() {
        crate::value::window::reovim_win_comp_scroll(window.as_ptr());
    }
    crate::upcalls_l5_edit::reovim_upcall_l5e_ci_parse_cino(*crate::value::window::host::current_buf());
});

export!(reovim_set_option_direct_for, (index:i32, value:OptionValue, flags:i32, script_id:i32, scope:i32, from:*mut c_void) -> (), {
    let saved_buffer = *crate::value::window::host::current_buf();
    let saved_window = *crate::value::window::host::current_win();
    match scope { 0=>{},1=>{ *crate::value::window::host::current_win() = from; *crate::value::window::host::current_buf() = WindowRef::from_raw_unchecked(from).read(win::BUFFER); },2=>*crate::value::window::host::current_buf() = from,_=>unreachable!() }
    reovim_set_option_direct(index,value,flags,script_id);
    *crate::value::window::host::current_win() = saved_window;
    *crate::value::window::host::current_buf() = saved_buffer;
});
export!(reovim_set_option_value_handle_tty, (name:*const u8, index:i32, value:OptionValue, flags:i32) -> *const u8, {
    if index == -1 {
        if !reovim_find_tty_option_end(name).is_null() { return ptr::null(); }
        snprintf(SET_TTY_ERROR, IO_CAPACITY, crate::options::retired::translate(c"E355: Unknown option: %s".as_ptr().cast()), name);
        return SET_TTY_ERROR;
    }
    reovim_set_option_value(index,value,flags)
});
export!(reovim_set_option_value_give_err, (index:i32, value:OptionValue, flags:i32) -> (), {
    let error = reovim_set_option_value(index,value,flags);
    if !error.is_null() { crate::options::retired::error_message(error); }
});

#[repr(C)]
pub struct OptionCopyField {
    pub offset: usize,
    pub size: usize,
    pub kind: u8,
}
export!(reovim_copy_option_val, (value:*const u8) -> *mut u8, {
    if value.is_null() || value == crate::options::host::empty().cast_const() { value.cast_mut() } else { duplicate_option_text(bytes(value)) }
});
export!(reovim_check_winopt, (options:*mut c_void) -> (), {
    for &offset in &crate::options::retired::WINDOW_OPTION_STRING_FIELDS {
        let value = field::<*mut u8>(options, offset);
        if (*value).is_null() { *value = crate::options::host::empty(); }
    }
});
export!(reovim_clear_winopt, (options:*mut c_void) -> (), {
    for &offset in &crate::options::retired::WINDOW_OPTION_STRING_FIELDS {
        reovim_clear_string_option(field(options, offset));
    }
});
export!(reovim_copy_winopt, (from:*mut c_void, to:*mut c_void) -> (), {
    for entry in &crate::options::retired::WINDOW_OPTION_COPY_FIELDS {
        let source = field::<u8>(from,entry.offset);
        let destination = field::<u8>(to,entry.offset);
        match entry.kind {
            0=>ptr::copy(source,destination,entry.size),
            1=>destination.cast::<*mut u8>().write(reovim_copy_option_val(source.cast::<*const u8>().read())),
            2=>{
                let value = if WindowRef::from_raw_unchecked(from).read(win::OPTION_DIFF_SAVED) != 0 {
                    let source = source.cast::<*const u8>().read();
                    if source.is_null() { ptr::null_mut() } else { duplicate_option_text(bytes(source)) }
                } else { crate::options::host::empty() };
                destination.cast::<*mut u8>().write(value);
            },
            _=>unreachable!(),
        }
    }
    reovim_check_winopt(to);
});
export!(reovim_vimrc_found, (filename:*mut u8, environment:*mut u8) -> (), {
    if filename.is_null() || environment.is_null() { return; }
    let value = crate::options::retired::vim_getenv(environment);
    if value.is_null() {
        let name = crate::paths::retired::entry_full_name_save(filename,false);
        if !name.is_null() {
            crate::environment::reovim_os_setenv(environment,name,1);
            crate::allocation::xfree(name.cast());
        }
    } else { crate::allocation::xfree(value.cast()); }
});
option_cb!(reovim_did_set_xhistory, (args:*mut OptionSet) -> *const u8, {
    let variable = (*args).variable.cast::<i64>();
    if variable == reovim_base::option_values::CHISTORY.as_ptr() { crate::upcalls_features::reovim_upcall_feat_qf_resize_stack(reovim_base::option_values::CHISTORY.get() as i32); }
    else { crate::upcalls_features::reovim_upcall_feat_qf_ll_resize_stack((*args).window,*variable as i32); }
    ptr::null()
});
export!(reovim_option_set_callback_func, (value:*mut u8, callback:*mut crate::value::Callback) -> i32, {

    if value.is_null() || *value == 0 { crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(&mut *callback); return 1; }
    let tv = if *value == b'{' || bytes(value).starts_with(b"function(") || bytes(value).starts_with(b"funcref(") {
        let tv = crate::upcalls_l4_eval::reovim_upcall_l4e_e_eval_expr(value.cast(), ptr::null_mut()).cast::<crate::value::Value>();
        if tv.is_null() { return 0; }
        tv
    } else {
        let tv = crate::allocation::xcalloc(1,size_of::<crate::value::Value>()).cast::<crate::value::Value>();
        (*tv).kind = 2;
        (*tv).data.string = duplicate_option_text(bytes(value));
        tv
    };
    let Some(parsed) = crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_from_tv(&*tv).filter(|parsed| !parsed.is_none()) else {
        crate::value::reovim_tv_free(tv);
        return 0;
    };
    crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(&mut *callback);
    callback.write(parsed);
    crate::value::reovim_tv_free(tv);
    1
});

option_cb!(reovim_did_set_laststatus, (args:*mut OptionSet) -> *const u8, {
    let old = (*args).old.number;
    let new = (*args).new.number;
    if new == 3 && old != 3 {
        if let Some(top) = reovim_base::frame_store::topframe() {
            crate::value::window::frame_new_height_live(top, top.height() - STATUS_HEIGHT, false, false, false);
        }
        crate::value::window::reovim_win_comp_pos();
        reovim_base::editor_globals::set_clear_cmdline(true);
    }
    if old == 3 && new != 3 {
        if let Some(top) = reovim_base::frame_store::topframe() {
            crate::value::window::frame_new_height_live(top, top.height() + STATUS_HEIGHT, false, false, false);
        }
        crate::value::window::reovim_win_comp_pos();
    }
    crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_curbuf();
    crate::value::window::reovim_last_status(false);
    crate::value::window::reovim_win_float_update_statusline();
    ptr::null()
});
option_cb!(reovim_did_set_cmdheight, (args:*mut OptionSet) -> *const u8, {
    let maximum = *crate::value::window::host::rows() as i64 - crate::value::window::control::current_min_rows() as i64 + 1;
    if reovim_base::option_values::CMDHEIGHT.get() > maximum { reovim_base::option_values::CMDHEIGHT.set(*crate::value::window::host::rows() as i64 - crate::value::window::control::current_min_rows() as i64 + 1); }
    if (reovim_base::option_values::CMDHEIGHT.get() != (*args).old.number
        || (crate::value::window::reovim_tabline_height()+crate::value::window::reovim_global_stl_height()+reovim_base::frame_store::topframe().map_or(0, reovim_base::arena::FrameId::height)) as i64 != *crate::value::window::host::rows() as i64 - reovim_base::option_values::CMDHEIGHT.get())
        && reovim_base::editor_globals::full_screen() { crate::value::window::reovim_command_height(); }
    ptr::null()
});
option_cb!(reovim_did_set_lines_or_columns, (args:*mut OptionSet) -> *const u8, {
    if reovim_base::option_values::LINES.get() != *crate::value::window::host::rows() as i64 || reovim_base::option_values::COLUMNS.get() != *crate::value::window::host::columns() as i64 {
        if reovim_base::editor_globals::updating_screen() {
            reovim_set_option_varp((*args).index,(*args).variable,OptionValue{kind:1,data:(*args).old},false);
        } else if reovim_base::editor_globals::full_screen() { crate::upcalls_l6_screen::reovim_upcall_l6s_screen_resize(reovim_base::option_values::COLUMNS.get() as i32,reovim_base::option_values::LINES.get() as i32); }
        else {
            *crate::value::window::host::rows().cast_mut() = reovim_base::option_values::LINES.get() as i32;
            *crate::value::window::host::columns().cast_mut() = reovim_base::option_values::COLUMNS.get() as i32;
            crate::upcalls_l6_screen::reovim_upcall_l6s_check_screensize();
            let new_row = (*crate::value::window::host::rows() as i64 - reovim_base::option_values::CMDHEIGHT.get().max(1)) as i32;
            if reovim_base::editor_globals::cmdline_row() > new_row && *crate::value::window::host::rows() as i64 > reovim_base::option_values::CMDHEIGHT.get() {
                debug_assert!(reovim_base::option_values::CMDHEIGHT.get() >= 0);
                reovim_base::editor_globals::set_cmdline_row(new_row);
            }
        }
        if reovim_base::option_values::WINDOW.get() >= *crate::value::window::host::rows() as i64 || load::<u32>(lifecycle::reovim_get_option(WINDOW_INDEX),OPTION_FLAGS) & (1<<3) == 0 { reovim_base::option_values::WINDOW.set(*crate::value::window::host::rows() as i64 - 1); }
    }
    if reovim_base::option_values::SCROLLJUMP.get() >= *crate::value::window::host::rows() as i64 && reovim_base::editor_globals::full_screen() { reovim_base::option_values::SCROLLJUMP.set((*crate::value::window::host::rows() / 2) as i64); }
    ptr::null()
});
option_cb!(reovim_did_set_undofile, (args:*mut OptionSet) -> *const u8, {
    let buffer = (*args).buffer;
    if BufferRef::from_raw_unchecked(buffer).read(buf::UNDO_FILE) == 0 && !reovim_base::option_values::UNDOFILE.get() { return ptr::null(); }
    let mut hash = [0u8;32];
    for candidate in BufferIter::from_raw(*crate::value::window::host::first_buffer()) {
        if (candidate.as_ptr() == buffer || (*args).flags & 1 != 0 || (*args).flags == 0)
            && !crate::value::window::eval_retired::reovim_window_buffer_changed(candidate.as_ptr()) && !candidate.read(buf::MEMFILE).is_null() {
            crate::upcalls_l2_storage::reovim_upcall_l2s_undo_hash(candidate.as_ptr(),hash.as_mut_ptr());
            crate::options::host::read_undo(ptr::null_mut(),hash.as_ptr(),candidate.read(buf::FNAME).cast_const());
        }
    }
    ptr::null()
});

fn api_option_string(text: Option<&[u8]>) -> crate::script::api_object::ApiString {
    match text {
        Some(slice) => crate::script::api_object::ApiString {
            data: slice.as_ptr().cast_mut(),
            size: slice.len(),
        },
        None => crate::script::api_object::ApiString {
            data: ptr::null_mut(),
            size: 0,
        },
    }
}
fn api_option_string_object(text: Option<&[u8]>) -> crate::script::api_object::ApiObject {
    crate::script::api_object::ApiObject {
        kind: 4,
        data: crate::script::api_object::ApiData {
            string: api_option_string(text),
        },
    }
}
fn api_option_cstr(text: &'static CStr) -> crate::script::api_object::ApiObject {
    crate::script::api_object::ApiObject {
        kind: 4,
        data: crate::script::api_object::ApiData {
            string: crate::script::api_object::ApiString {
                data: text.as_ptr().cast_mut().cast(),
                size: text.to_bytes().len(),
            },
        },
    }
}
fn api_option_bool(value: bool) -> crate::script::api_object::ApiObject {
    crate::script::api_object::ApiObject {
        kind: 1,
        data: crate::script::api_object::ApiData { boolean: value },
    }
}
fn api_option_number(value: i64) -> crate::script::api_object::ApiObject {
    crate::script::api_object::ApiObject {
        kind: 2,
        data: crate::script::api_object::ApiData { integer: value },
    }
}
fn option_type_cstr(kind: i32) -> &'static CStr {
    match kind {
        -1 => c"nil",
        0 => c"boolean",
        1 => c"number",
        2 => c"string",
        _ => unreachable!(),
    }
}
fn option_type_name(kind: i32) -> *const u8 {
    option_type_cstr(kind).as_ptr().cast()
}
export!(reovim_vimoption2dict, (option:*mut c_void, flags:i32, buffer:*mut c_void, window:*mut c_void, arena:*mut c_void) -> crate::script::api_object::ApiDict, {
    let index = lifecycle::reovim_get_opt_idx(option);
    let mut dict = crate::options::host::arena_dict(arena,13);
    let scopes = load::<u8>(option,OPTION_SCOPES);
    let scope = if scopes & 4 != 0 { c"buf" } else if scopes & 2 != 0 { c"win" } else { c"global" };
    let option_flags = lifecycle::reovim_get_option_flags(index);
    let mut context = OptionContext{id:0,sequence:0,line:0,channel:0};
    if flags == 1 { context = load(option,OPTION_CONTEXT); }
    else {
        let indices = field::<isize>(option,OPTION_SCOPE_INDICES);
        if scopes & 4 != 0 { context = BufferRef::from_raw_unchecked(buffer).field(buf::SCRIPT_CONTEXTS).offset(*indices.add(2)).read(); }
        if scopes & 2 != 0 { context = WindowRef::from_raw_unchecked(window).field(win::SCRIPT_CONTEXTS).offset(*indices.add(1)).read(); }
        if flags != 2 && context.id == 0 { context = load(option,OPTION_CONTEXT); }
    }
    let name_ptr: *const u8 = load(option, OPTION_NAME);
    let short_ptr: *const u8 = load(option, OPTION_SHORTNAME);
    let entries = [
        (c"name", api_option_string_object((!name_ptr.is_null()).then(|| bytes(name_ptr)))),
        (c"shortname", api_option_string_object((!short_ptr.is_null()).then(|| bytes(short_ptr)))),
        (c"scope",api_option_cstr(scope)),
        (c"global_local",api_option_bool(global_local_option(index))),
        (c"commalist",api_option_bool(option_flags & OPTION_COMMA != 0)),
        (c"flaglist",api_option_bool(option_flags & OPTION_FLAG_LIST != 0)),
        (c"was_set",api_option_bool(option_flags & (1<<3) != 0)),
        (c"last_set_sid",api_option_number(context.id as i64)),
        (c"last_set_linenr",api_option_number(context.line as i64)),
        (c"last_set_chan",api_option_number(context.channel as i64)),
        (c"type",api_option_cstr(option_type_cstr(lifecycle::reovim_option_get_type(index)))),
        (c"default",reovim_optval_as_object(load(option,OPTION_DEFAULT))),
        (c"allows_duplicates",api_option_bool(option_flags & OPTION_NO_DUP == 0)),
    ];
    debug_assert!(dict.capacity>=entries.len());
    let items = core::slice::from_raw_parts_mut(dict.items, entries.len());
    for (index,(key,value)) in entries.into_iter().enumerate() {
        items[index] = crate::script::api_object::ApiPair{key:crate::script::api_object::ApiString{data:key.as_ptr().cast_mut().cast(),size:key.to_bytes().len()},value};
    }
    dict.size = 13;
    dict
});
export!(reovim_get_vimoption, (name:OptionString, flags:i32, buffer:*mut c_void, window:*mut c_void, arena:*mut c_void, error:*mut crate::script::api_object::ApiError) -> crate::script::api_object::ApiDict, {

    let index = crate::options::retired::find_option_len(name.data,name.size);
    if index == -1 { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_option_invalid_option_name(error,name.data); return crate::script::api_object::ApiDict{size:0,capacity:0,items:ptr::null_mut()}; }
    reovim_vimoption2dict(lifecycle::reovim_get_option(index),flags,buffer,window,arena)
});
export!(reovim_get_all_vimoptions, (arena:*mut c_void) -> crate::script::api_object::ApiDict, {
    let mut dict = crate::options::host::arena_dict(arena,OPTION_COUNT);
    debug_assert!(dict.capacity>=OPTION_COUNT);
    let items = core::slice::from_raw_parts_mut(dict.items, OPTION_COUNT);
    for (index, slot) in items.iter_mut().enumerate() {
        let option = lifecycle::reovim_get_option(index as i32);
        let value = reovim_vimoption2dict(option,1,*crate::value::window::host::current_buf(),*crate::value::window::host::current_win(),arena);
        let name_ptr = load::<*const u8>(option, OPTION_NAME);
        let key = api_option_string((!name_ptr.is_null()).then(|| bytes(name_ptr)));
        *slot = crate::script::api_object::ApiPair{key,value:crate::script::api_object::ApiObject{kind:6,data:crate::script::api_object::ApiData{dict:value}}};
    }
    dict.size = OPTION_COUNT;
    dict
});
/// Total number of Vim options (for pre-sizing Lua tables).
pub const OPTION_INFO_COUNT: usize = OPTION_COUNT;
/// Borrowed metadata view of one Vim option for zero-Arena Lua table construction.
pub struct OptionInfoView {
    pub name: *const u8,
    pub shortname: *const u8,
    /// 0 = global, 1 = win, 2 = buf
    pub scope_idx: u8,
    pub global_local: bool,
    pub commalist: bool,
    pub flaglist: bool,
    pub was_set: bool,
    pub last_set_sid: i64,
    pub last_set_linenr: i64,
    pub last_set_chan: i64,
    /// 0 = nil, 1 = boolean, 2 = number, 3 = string
    pub type_idx: u8,
    pub default: crate::script::api_object::ApiObject,
    pub allows_duplicates: bool,
}
/// # Safety
/// Iterates all static Vim option descriptors on the main thread without Arena allocation.
pub unsafe fn for_each_option_info(mut f: impl FnMut(&OptionInfoView)) {
    // SAFETY: `REOVIM_OPTION_HOST` and its option table are initialized for the editor lifetime.
    unsafe {
        for index in 0..OPTION_COUNT {
            let idx = index as i32;
            let option = lifecycle::reovim_get_option(idx);
            let scope_idx = if reovim_option_has_scope(idx, 2) {
                2
            } else if reovim_option_has_scope(idx, 1) {
                1
            } else {
                0
            };
            let option_flags = lifecycle::reovim_get_option_flags(idx);
            let context: OptionContext = load(option, OPTION_CONTEXT);
            let type_idx = match lifecycle::reovim_option_get_type(idx) {
                -1 => 0,
                0 => 1,
                1 => 2,
                _ => 3,
            };
            let view = OptionInfoView {
                name: load(option, OPTION_NAME),
                shortname: load(option, OPTION_SHORTNAME),
                scope_idx,
                global_local: global_local_option(idx),
                commalist: option_flags & OPTION_COMMA != 0,
                flaglist: option_flags & OPTION_FLAG_LIST != 0,
                was_set: option_flags & (1 << 3) != 0,
                last_set_sid: context.id as i64,
                last_set_linenr: context.line as i64,
                last_set_chan: context.channel as i64,
                type_idx,
                default: reovim_optval_as_object(load(option, OPTION_DEFAULT)),
                allows_duplicates: option_flags & OPTION_NO_DUP == 0,
            };
            f(&view);
        }
    }
}
export!(reovim_optval_default, (index:i32, variable:*mut c_void) -> i32, {
    let option = lifecycle::reovim_get_option(index);
    let default = field::<OptionValue>(option,OPTION_DEFAULT);
    if load::<bool>(option,OPTION_IMMUTABLE) && load::<*mut c_void>(option,OPTION_VAR) == ptr::addr_of_mut!((*default).data).cast() { return 1; }
    i32::from(reovim_optval_equal(reovim_optval_from_varp(index,variable),*default))
});
option_safe!(reovim_ui_refresh_options, () -> (), {
    for index in 0..OPTION_COUNT {
        let option = lifecycle::reovim_get_option(index as i32);
        if load::<u32>(option,OPTION_FLAGS) & (1<<5) == 0 { continue; }
        let name = load::<*mut u8>(option,OPTION_NAME);
        let value = reovim_optval_as_object(reovim_optval_from_varp(index as i32,load(option,OPTION_VAR)));
        crate::upcalls_l6_ui::reovim_upcall_l6u_c_option_set(crate::script::api_object::ApiString{data:name,size:bytes(name).len()},value);
    }
    if !(*MOUSE_OPTION).is_null() { crate::options::host::set_mouse(); }
});
export!(reovim_wc_use_keyname, (variable:*const c_void, character:*mut i64) -> i32, {
    if variable == reovim_base::option_values::WILDCHAR.as_ptr().cast() || variable == reovim_base::option_values::WILDCHARM.as_ptr().cast() {
        *character = *variable.cast::<i64>();
        if *character<0 || crate::keycodes::reovim_find_special_key_in_table(*character as i32)>=0 { return 1; }
    }
    0
});

option_safe!(reovim_get_winbuf_options, (buffer_options:i32) -> *mut crate::value::Dict, {
    let dict = crate::value::reovim_tv_dict_alloc();
    for index in 0..OPTION_COUNT {
        let option = lifecycle::reovim_get_option(index as i32);
        let scopes = load::<u8>(option,OPTION_SCOPES);
        if (buffer_options != 0 && scopes & 4 != 0) || (buffer_options == 0 && scopes & 2 != 0) {
            let variable = reovim_get_varp_from(option,*crate::value::window::host::current_buf(),*crate::value::window::host::current_win());
            if !variable.is_null() {
                let value = crate::options::host::option_as_tv(reovim_optval_from_varp(index as i32,variable),true);
                let name = load::<*mut u8>(option,OPTION_NAME);
                crate::value::reovim_tv_dict_add_tv(dict,name,bytes(name).len(),&value);
            }
        }
    }
    dict
});

// OptionCompletionState moved to reovim_base::options_consts.
export!(reovim_escape_option_str_cmdline, (value:*mut u8) -> *mut u8, {
    crate::text_unicode::reovim_text_escape(value,reovim_base::editor_globals::ESCAPE_CHARS.as_ptr().cast(),92,false,crate::options::retired::rem_backslash,crate::options::retired::utf8proc_grapheme_break_stateful,reovim_base::live_state::arabic_shaping(),crate::options::retired::xmalloc)
});
export!(reovim_option_value2string, (option:*mut c_void, flags:i32) -> (), {
    let index = lifecycle::reovim_get_opt_idx(option);
    let variable = option_variable(index,flags);
    debug_assert!(!variable.is_null());
    let name_buf = core::slice::from_raw_parts_mut(crate::options::host::name_buffer(), PATH_CAPACITY);
    if load::<i32>(option,OPTION_TYPE) == 1 {
        let mut character = 0;
        if reovim_wc_use_keyname(variable,&mut character) != 0 {
            let name = crate::keycodes::reovim_get_special_key_name(character as i32,0);
            parse::copy_cstr_into(name_buf, bytes(name));
        } else if character != 0 {
            parse::copy_cstr_into(name_buf, bytes(crate::options::retired::transchar(character as i32)));
        } else { parse::format_i64_into(name_buf, *variable.cast::<i64>()); }
    } else {
        let value = *variable.cast::<*mut u8>();
        if load::<u32>(option,OPTION_FLAGS) & 1 != 0 { crate::environment::reovim_home_replace(false, value, crate::options::host::name_buffer(), PATH_CAPACITY, false); }
        else { parse::copy_cstr_into(name_buf, bytes(value)); }
    }
});
export!(reovim_ExpandOldSetting, (count:*mut i32, matches:*mut *mut *mut u8) -> i32, {
    *count = 0;
    *matches = crate::allocation::xmalloc(size_of::<*mut u8>()).cast();
    let state = &*crate::options::retired::reovim_option_completion_state();
    if *state.index == -1 { *state.index = crate::options::retired::find_option_len(state.name,bytes(state.name).len()); }
    let value = if *state.index != -1 {
        reovim_option_value2string(lifecycle::reovim_get_option(*state.index),*state.flags);
        crate::options::host::name_buffer()
    } else { c"".as_ptr().cast_mut().cast() };
    **matches = reovim_escape_option_str_cmdline(value);
    *count = 1;
    1
});
export!(reovim_ExpandStringSetting, (context:&Expand, regex:*mut c_void, count:*mut i32, matches:*mut *mut *mut u8) -> i32, {
    let state = &*crate::options::retired::reovim_option_completion_state();
    if *state.index == -1 { return 0; }
    let option = lifecycle::reovim_get_option(*state.index);
    let callback = load::<Option<unsafe extern "C" fn(*mut OptionExpand,*mut i32,*mut *mut *mut u8)->i32>>(option,OPTION_EXPAND_CALLBACK);
    let Some(callback) = callback else { return 0; };
    let set_argument = context.line.get().offset(*state.start_column as isize).cast_mut();
    let mut args = OptionExpand{variable:option_variable(*state.index,*state.flags).cast(),index:*state.index,value:ptr::null_mut(),append:*state.append,include_original:!*state.append && *set_argument == 0,regex,context,set_argument};
    reovim_option_value2string(option,*state.flags);
    let value = reovim_escape_option_str_cmdline(crate::options::host::name_buffer());
    args.value = value;
    let result = callback(&mut args,count,matches);
    crate::allocation::xfree(value.cast());
    result
});
fn for_each_escaped_comma_item(input: &[u8], mut f: impl FnMut(&[u8])) {
    let mut start = 0usize;
    while start < input.len() {
        let mut search = start;
        let end = loop {
            let Some(rel) =
                reovim_base::text_unicode::find_char_offset(&input[search..], i32::from(b','))
            else {
                break input.len();
            };
            let comma = search + rel;
            if comma > start && input[comma - 1] == b'\\' {
                search = comma + 1;
            } else {
                break comma;
            }
        };
        f(&input[start..end]);
        if end >= input.len() {
            break;
        }
        start = end + 1;
    }
}

fn has_shortmess_flag(value: &[u8], abbrevs: &[u8], ch: i32) -> bool {
    reovim_base::text_unicode::find_char_offset(value, ch).is_some()
        || (reovim_base::text_unicode::find_char_offset(value, i32::from(b'a')).is_some()
            && reovim_base::text_unicode::find_char_offset(abbrevs, ch).is_some())
}

export!(reovim_ExpandSettingSubtract, (context:&Expand, regex:*mut c_void, count:*mut i32, matches:*mut *mut *mut u8) -> i32, {
    let state = &*crate::options::retired::reovim_option_completion_state();
    if *state.index == -1 { return reovim_ExpandOldSetting(count,matches); }
    let variable = option_variable(*state.index,*state.flags);
    let value = *variable.cast::<*mut u8>();
    let option = lifecycle::reovim_get_option(*state.index);
    let flags = load::<u32>(option,OPTION_FLAGS);
    if load::<i32>(option,OPTION_TYPE) == 1 { return reovim_ExpandOldSetting(count,matches); }
    if flags & OPTION_COMMA != 0 {
        let value_bytes = bytes(value);
        if value_bytes.is_empty() { return 0; }
        let mut output = crate::garray::GArray{len:0,maxlen:0,itemsize:size_of::<*mut u8>() as i32,growsize:10,data:ptr::null_mut()};
        let mut scratch = Vec::new();
        for_each_escaped_comma_item(value_bytes, |item| {
            if item.is_empty() {
                return;
            }
            scratch.clear();
            scratch.extend_from_slice(item);
            scratch.push(0);
            if crate::options::host::regex_execute(regex, scratch.as_ptr(), 0) != 0 {
                let escaped = reovim_escape_option_str_cmdline(scratch.as_mut_ptr());
                crate::garray::reovim_ga_grow(&mut output, 1);
                output.data.cast::<*mut u8>().add(output.len as usize).write(escaped);
                output.len += 1;
            }
        });
        *matches = output.data.cast();
        *count = output.len;
        return 1;
    }
    if flags & OPTION_FLAG_LIST != 0 {
        if *context.pattern.get() != 0 { return 0; }
        let value_bytes = bytes(value);
        if value_bytes.is_empty() { return 0; }
        let output_ptr = crate::allocation::xmalloc((value_bytes.len() + 1) * size_of::<*mut u8>()).cast::<*mut u8>();
        let output = core::slice::from_raw_parts_mut(output_ptr, value_bytes.len() + 1);
        *matches = output_ptr;
        output[0] = duplicate_option_text(value_bytes);
        let mut written = 1usize;
        if value_bytes.len() > 1 {
            for &ch in value_bytes {
                output[written] = duplicate_option_text(&[ch]);
                written += 1;
            }
        }
        *count = written as i32;
        return 1;
    }
    reovim_ExpandOldSetting(count,matches)
});
export!(reovim_shortmess, (character:i32) -> bool, {
    let value = *SHORT_MESSAGE;
    !value.is_null()
        && has_shortmess_flag(
            bytes(value),
            bytes(crate::options::host::short_message_abbreviations()),
            character,
        )
});

#[repr(C)]
pub struct DependentOptionField {
    pub value: usize,
    pub saved: usize,
    pub size: usize,
    pub global: *mut c_void,
    pub saved_global: *mut c_void,
}
export!(reovim_switch_option_context, (state:*mut c_void, scope:i32, from:*mut c_void, error:*mut crate::script::api_object::ApiError) -> bool, {

    match scope {
        0 => false,
        1 => {
            if from == *crate::value::window::host::current_win() { return false; }
            let saved = &mut *state.cast::<crate::value::window::SwitchWin>();
            let window = reovim_base::typed_refs::WindowRef::from_raw(from);
            let tab = window.and_then(crate::value::window::win_find_tabpage);
            if crate::value::window::switch_win_noblock(saved,window,tab,true) == 0 {
                crate::value::window::restore_win_noblock(saved,true);
                if (*error).kind == -1 { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_option_api_error(error,c"Problem while switching windows".as_ptr().cast()); }
                false
            } else { true }
        }
        2 => {
            if from == *crate::value::window::host::current_buf() { return false; }
            crate::autocmd::context::reovim_autocmd_prepare(state.cast(),from);
            true
        }
        _ => unreachable!(),
    }
});
export!(reovim_restore_option_context, (state:*mut c_void, scope:i32) -> (), {
    match scope {
        0 => {},
        1 => crate::value::window::restore_win_noblock(&mut *state.cast(),true),
        2 => crate::autocmd::context::reovim_autocmd_restore(state.cast()),
        _ => {},
    }
});
/// Whether `buf_copy_options()` gives a buffer the global values: always for a buffer without
/// values, unless 'cpoptions' has "s" and it is not entered, and at every entry when it has "S".
fn copies_buffer_options(initialized: bool, entering: bool) -> bool {
    let cpoptions = &reovim_base::option_values::CPOPTIONS;
    if entering {
        !initialized || cpoptions.has_flag(b'S')
    } else {
        !initialized && !cpoptions.has_flag(b's')
    }
}
export!(reovim_get_option_value_for, (index:i32,flags:i32,scope:i32,from:*mut c_void,error:*mut crate::script::api_object::ApiError) -> OptionValue, {
    // Fast path: resolve the option slot directly without switching windows/buffers when the
    // switch does not decide the answer (see docs/optimization/t2-option-get-direct.md).
    let direct: Option<OptionValue> = (|| {
        if index == -1 || from.is_null() {
            return None;
        }
        let option = lifecycle::reovim_get_option(index);
        let (buffer, window) = match scope {
            1 => {
                if from == *crate::value::window::host::current_win() {
                    return None;
                }
                (WindowRef::from_raw_unchecked(from).read(win::BUFFER), from)
            }
            2 => {
                if from == *crate::value::window::host::current_buf() {
                    return None;
                }
                let scopes = load::<u8>(option, OPTION_SCOPES);
                if scopes != 1 {
                    let owner = |table: &[LocalOptionField]| table[index as usize].owner;
                    if scopes & 2 != 0
                        || owner(&crate::options::retired::LOCAL_OPTION_FIELDS) != 1
                        || (!scopes.is_power_of_two() && owner(&crate::options::retired::FORCED_LOCAL_OPTION_FIELDS) != 1)
                    {
                        return None;
                    }
                }
                let initialized = BufferRef::from_raw_unchecked(from).read(buf::OPTIONS_INITIALIZED);
                if copies_buffer_options(initialized, true)
                    || crate::autocmd::context::autocmd_window_needed(from)
                {
                    return None;
                }
                (from, ptr::null_mut())
            }
            _ => return None,
        };
        let variable = option_scope_variable(option, flags, buffer, window, Some(index));
        if variable
            == BufferRef::from_raw_unchecked(buffer)
                .field(buf::CHANGED)
                .cast::<c_void>()
        {
            return None;
        }
        let shown = window.is_null()
            && WindowIter::from_raw(*crate::value::window::host::first_win()).any(|win_cur| win_cur.read(win::BUFFER) == buffer);
        if window.is_null() && !shown {
            let current = *crate::value::window::host::current_buf();
            if *BufferRef::from_raw_unchecked(current).read(buf::TYPE) == b'p' {
                return None;
            }
            if reovim_base::option_values::SPLITKEEP.first_byte() == b'c' {
                crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(*crate::value::window::host::current_win());
            }
            *WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).field(win::REDR_STATUS) = true;
            reovim_base::editor_globals::set_redraw_tabline(true);
            reovim_base::editor_globals::set_need_maketitle(1);
        }
        Some(reovim_optval_copy(
            reovim_optval_from_varp(index, variable)))
    })();
    if let Some(value) = direct { return value; }
    let mut storage = core::mem::MaybeUninit::<[usize;16]>::uninit();
    let state = if scope == 0 { ptr::null_mut() } else { storage.as_mut_ptr().cast() };
    let switched = reovim_switch_option_context(state,scope,from,error);
    if (*error).kind != -1 { return OptionValue{kind:-1,data:OptionData{number:0}}; }
    let value = reovim_get_option_value(index,flags);
    if switched { reovim_restore_option_context(state,scope); }
    value
});
export!(reovim_set_option_value_for, (name:*const u8,index:i32,value:OptionValue,flags:i32,scope:i32,from:*mut c_void,error:*mut crate::script::api_object::ApiError) -> (), {

    let mut storage = core::mem::MaybeUninit::<[usize;16]>::uninit();
    let state = if scope == 0 { ptr::null_mut() } else { storage.as_mut_ptr().cast() };
    let switched = reovim_switch_option_context(state,scope,from,error);
    if (*error).kind != -1 { return; }
    let message = reovim_set_option_value_handle_tty(name,index,value,flags);
    if !message.is_null() { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_option_api_error(error,message); }
    if switched { reovim_restore_option_context(state,scope); }
});
export!(reovim_get_tty_option, (name:*const u8) -> OptionValue, {
    let value = match bytes(name) {
        b"t_Co" => {
            if reovim_base::editor_globals::t_colors() <= 1 { duplicate_option_text(b"") }
            else { duplicate_option_text((reovim_base::editor_globals::t_colors()).to_string().as_bytes()) }
        }
        b"term" => duplicate_option_text(if (*crate::options::retired::reovim_option_terminal_name(0)).is_null() { b"nvim" } else { bytes(*crate::options::retired::reovim_option_terminal_name(0)) }),
        b"ttytype" => duplicate_option_text(if (*crate::options::retired::reovim_option_terminal_name(1)).is_null() { b"nvim" } else { bytes(*crate::options::retired::reovim_option_terminal_name(1)) }),
        _ => if !reovim_find_tty_option_end(name).is_null() { duplicate_option_text(b"") } else { ptr::null_mut() },
    };
    if value.is_null() { OptionValue{kind:-1,data:OptionData{number:0}} }
    else { OptionValue{kind:2,data:OptionData{string:OptionString{data:value,size:bytes(value).len()}}} }
});
export!(reovim_set_tty_option, (name:*const u8,value:*mut u8) -> bool, {
    let slot = match bytes(name) {
        b"term" => crate::options::retired::reovim_option_terminal_name(0),
        b"ttytype" => crate::options::retired::reovim_option_terminal_name(1),
        _ => return false,
    };
    if !(*slot).is_null() { crate::allocation::xfree((*slot).cast()); }
    *slot = value;
    true
});
export!(reovim_didset_options, () -> (), {
    crate::upcalls_l4_eval::reovim_upcall_l4e_t_buf_init_chartab(*crate::value::window::host::current_buf(), true);
    reovim_didset_string_options();
    crate::upcalls_l3::reovim_upcall_l3_spell_check_msm();
    crate::upcalls_l3::reovim_upcall_l3_spell_check_sps();
    crate::upcalls_l3::reovim_upcall_l3_spell_compile_cap(load(*crate::value::window::host::current_win(),crate::value::window::WIN_SYNTAX));
    crate::upcalls_l3::reovim_upcall_l3_spell_option();
    reovim_did_set_cedit(ptr::null_mut());
    reovim_did_set_breakat(ptr::null_mut());
    reovim_didset_window_options(*crate::value::window::host::current_win(),true);
});
option_cb!(reovim_did_set_arabic, (args:*mut OptionSet) -> *const u8, {
    let window = (*args).window;
    let rightleft = field::<i32>(window,crate::options::RIGHTLEFT_WINDOW);
    if load::<i32>(window,ARABIC_WINDOW) != 0 {
        if !reovim_base::option_values::TERMBIDI.get() {
            if *rightleft == 0 { *rightleft = 1; crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(window); }
            if !reovim_base::option_values::ARABICSHAPE.get() { reovim_base::option_values::ARABICSHAPE.set(true); crate::options::host::all_redraw(40); }
        }
        if reovim_base::option_values::ENCODING.read().to_bytes() != b"utf-8" {
            let warning = crate::options::retired::translate(c"W17: Arabic requires UTF-8, do ':set encoding=utf-8'".as_ptr().cast());
            crate::message::reovim_msg_source(26);
            crate::message::reovim_msg(warning, 26);
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(4, warning, -1);
        }
        reovim_base::option_values::DELCOMBINE.set(true);
        let value = OptionValue{kind:2,data:OptionData{string:OptionString{data:c"arabic".as_ptr().cast_mut().cast(),size:6}}};
        reovim_set_option_value(KEYMAP_INDEX,value,2)
    } else {
        if !reovim_base::option_values::TERMBIDI.get() && *rightleft != 0 {
            *rightleft = 0;
            crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(window);
        }
        let buffer = WindowRef::from_raw_unchecked(window).read(win::BUFFER);
        *BufferRef::from_raw_unchecked(buffer).field(buf::INSERT_MODE) = 0;
        *BufferRef::from_raw_unchecked(buffer).field(buf::SEARCH_MODE) = -1;
        ptr::null()
    }
});
option_safe!(reovim_set_options_bin, (old:i32,new:i32,flags:i32) -> (), {
    let buffer = *crate::value::window::host::current_buf();
    let entries = core::slice::from_raw_parts(crate::options::retired::reovim_dependent_option_fields(0),4);
    if new != 0 {
        if old == 0 {
            if flags & 1 == 0 {
                for entry in entries { ptr::copy_nonoverlapping(field::<u8>(buffer,entry.value),field::<u8>(buffer,entry.saved),entry.size); }
            }
            if flags & 2 == 0 {
                for entry in entries { ptr::copy_nonoverlapping(entry.global.cast::<u8>(),entry.saved_global.cast(),entry.size); }
            }
        }
        if flags & 1 == 0 {
            for entry in entries { ptr::write_bytes(field::<u8>(buffer,entry.value),0,entry.size); }
        }
        if flags & 2 == 0 {
            for entry in entries { ptr::write_bytes(entry.global.cast::<u8>(),0,entry.size); }
            reovim_base::option_values::BINARY.set(true);
        }
    } else if old != 0 {
        if flags & 1 == 0 {
            for entry in entries { ptr::copy_nonoverlapping(field::<u8>(buffer,entry.saved),field::<u8>(buffer,entry.value),entry.size); }
        }
        if flags & 2 == 0 {
            for entry in entries { ptr::copy_nonoverlapping(entry.saved_global.cast::<u8>(),entry.global.cast(),entry.size); }
        }
    }
    reovim_didset_options_sctx(flags,crate::options::retired::reovim_dependent_option_indices(0));
});
static PASTE_STATE: [core::sync::atomic::AtomicI32; 5] =
    [const { core::sync::atomic::AtomicI32::new(0) }; 5];
option_cb!(reovim_did_set_paste, (_args:*mut OptionSet) -> *const u8, {
    use core::sync::atomic::Ordering;
    let globals = &crate::options::retired::PASTE_GLOBALS.0;
    let fields = core::slice::from_raw_parts(crate::options::retired::reovim_dependent_option_fields(1),5);
    let free = crate::allocation::xfree;
    if **globals.last().unwrap() != 0 {
        if PASTE_STATE[0].load(Ordering::Relaxed) == 0 {
            for buffer in BufferIter::from_raw(*crate::value::window::host::first_buffer()) {
                for entry in fields { ptr::copy_nonoverlapping(buffer.raw_field::<u8>(entry.value),buffer.raw_field::<u8>(entry.saved),entry.size); }
                let saved = buffer.field(buf::SOFT_TABSTOP_SAVED);
                if !(*saved).is_null() { free((*saved).cast()); }
                let text = buffer.read(buf::SOFT_TABSTOP_TEXT);
                *saved = if !text.is_null() && text != crate::options::host::empty() { duplicate_option_text(bytes(text)) } else { ptr::null_mut() };
            }
            for (index,global) in globals[..4].iter().enumerate() {
                PASTE_STATE[index + 1].store(**global, Ordering::Relaxed);
            }
            // Keep the original global save order: autoindent, expandtab, softtabstop, textwidth, wrapmargin.
            for index in [3,4,2,0,1] {
                let entry = &fields[index];
                ptr::copy_nonoverlapping(entry.global.cast::<u8>(),entry.saved_global.cast(),entry.size);
            }
            let saved = crate::options::retired::reovim_paste_strings(1);
            if !(*saved).is_null() { free((*saved).cast()); }
            let text = *crate::options::retired::reovim_paste_strings(0);
            *saved = if !text.is_null() && text != crate::options::host::empty() { duplicate_option_text(bytes(text)) } else { ptr::null_mut() };
        }
        for buffer in BufferIter::from_raw(*crate::value::window::host::first_buffer()) {
            for entry in fields { ptr::write_bytes(buffer.raw_field::<u8>(entry.value),0,entry.size); }
            let text = buffer.field(buf::SOFT_TABSTOP_TEXT);
            if !(*text).is_null() { free_option(*text); }
            *text = crate::options::host::empty();
            let array = buffer.field(buf::SOFT_TABSTOPS);
            free((*array).cast());
            *array = ptr::null_mut();
        }
        *globals[0] = 0;
        *globals[1] = 0;
        if *globals[2] != 0 { crate::value::window::host::status_redraw_all(); }
        *globals[2] = 0;
        *globals[3] = 0;
        for entry in fields { ptr::write_bytes(entry.global.cast::<u8>(),0,entry.size); }
        let text = crate::options::retired::reovim_paste_strings(0);
        if !(*text).is_null() { free_option(*text); }
        *text = crate::options::host::empty();
    } else if PASTE_STATE[0].load(Ordering::Relaxed) != 0 {
        for buffer in BufferIter::from_raw(*crate::value::window::host::first_buffer()) {
            for entry in fields { ptr::copy_nonoverlapping(buffer.raw_field::<u8>(entry.saved),buffer.raw_field::<u8>(entry.value),entry.size); }
            let text = buffer.field(buf::SOFT_TABSTOP_TEXT);
            if !(*text).is_null() { free_option(*text); }
            let saved = buffer.read(buf::SOFT_TABSTOP_SAVED);
            *text = if saved.is_null() { crate::options::host::empty() } else { duplicate_option_text(bytes(saved)) };
            let array = buffer.field(buf::SOFT_TABSTOPS);
            free((*array).cast());
            if !(*text).is_null() && *text != crate::options::host::empty() { crate::upcalls_l3::reovim_upcall_l3_tabstop_set(*text,array); }
            else { *array = ptr::null_mut(); }
        }
        *globals[0] = PASTE_STATE[1].load(Ordering::Relaxed);
        *globals[1] = PASTE_STATE[2].load(Ordering::Relaxed);
        if *globals[2] != PASTE_STATE[3].load(Ordering::Relaxed) { crate::value::window::host::status_redraw_all(); }
        *globals[2] = PASTE_STATE[3].load(Ordering::Relaxed);
        *globals[3] = PASTE_STATE[4].load(Ordering::Relaxed);
        for index in [3,4,2,0,1] {
            let entry = &fields[index];
            ptr::copy_nonoverlapping(entry.saved_global.cast::<u8>(),entry.global.cast(),entry.size);
        }
        let text = crate::options::retired::reovim_paste_strings(0);
        if !(*text).is_null() { free_option(*text); }
        let saved = *crate::options::retired::reovim_paste_strings(1);
        *text = if saved.is_null() { crate::options::host::empty() } else { duplicate_option_text(bytes(saved)) };
    }
    PASTE_STATE[0].store(*globals[4], Ordering::Relaxed);
    reovim_didset_options_sctx(3,crate::options::retired::reovim_dependent_option_indices(1));
    ptr::null()
});

export!(reovim_showoneopt, (option:*mut c_void,flags:i32) -> (), {
    let silent = reovim_base::editor_globals::silent_mode();
    reovim_base::editor_globals::set_silent_mode(false);
    reovim_base::editor_globals::set_info_message(true);
    let variable = reovim_get_varp_scope_from(option,flags,*crate::value::window::host::current_buf(),*crate::value::window::host::current_win());
    let boolean = load::<i32>(option,OPTION_TYPE) == 0;
    let prefix = if boolean && (if variable == BufferRef::from_raw_unchecked(*crate::value::window::host::current_buf()).field(buf::CHANGED).cast::<c_void>() {
        !crate::options::host::buffer_is_changed()
    } else { *variable.cast::<i32>() == 0 }) { c"no" }
        else if boolean && *variable.cast::<i32>() < 0 { c"--" } else { c"  " };
    crate::value::window::eval_retired::msg_puts(prefix.as_ptr().cast());
    crate::value::window::eval_retired::msg_puts(load(option,OPTION_NAME));
    if !boolean {
        crate::message::reovim_msg_putchar(61);
        reovim_option_value2string(option,flags);
        if *crate::options::host::name_buffer() != 0 { crate::options::host::message_text(crate::options::host::name_buffer(),bytes(crate::options::host::name_buffer()).len() as i32,0,false); }
    }
    reovim_base::editor_globals::set_silent_mode(silent);
    reovim_base::editor_globals::set_info_message(false);
});
export!(reovim_showoptions, (all:bool,flags:i32) -> (), {
    let mut items = Vec::with_capacity(OPTION_COUNT);
    crate::message::reovim_msg_ext_set_kind(reovim_base::message_kind::MessageKind::ListCmd);
    let title = crate::options::retired::translate(if flags & 1 != 0 { c"\n--- Global option values ---".as_ptr().cast() } else if flags & 2 != 0 { c"\n--- Local option values ---".as_ptr().cast() } else { c"\n--- Options ---".as_ptr().cast() });
    crate::message::reovim_msg_puts_title(title);
    for run in 1..=2 {
        if reovim_base::editor_globals::got_int() { break; }
        items.clear();
        for index in 0..OPTION_COUNT as i32 {
            let option = lifecycle::reovim_get_option(index);
            let name = load::<*mut u8>(option,OPTION_NAME);
            if crate::value::window::host::list_message_filtered(name) { continue; }
            let variable = if flags & 3 != 0 {
                if option_single_scope(index,0) { ptr::null_mut() }
                else { reovim_get_varp_scope_from(option,flags,*crate::value::window::host::current_buf(),*crate::value::window::host::current_win()) }
            } else { reovim_get_varp_from(option,*crate::value::window::host::current_buf(),*crate::value::window::host::current_win()) };
            if variable.is_null() || (!all && reovim_optval_default(index,variable) != 0) { continue; }
            let length = if flags & 0x20 != 0 { *crate::value::window::host::columns() }
                else if load::<i32>(option,OPTION_TYPE) == 0 { 1 }
                else {
                    reovim_option_value2string(option,flags);
                    let width = display_width_with(bytes(crate::options::host::name_buffer()), |slice| {
                        (
                            crate::options::retired::ptr2cells(slice.as_ptr()),
                            crate::options::host::cluster_length(slice.as_ptr()) as usize,
                        )
                    });
                    bytes(name).len() as i32 + width + 1
                };
            if (length <= 17 && run == 1) || (length > 17 && run == 2) { items.push(option); }
        }
        let rows = if run == 1 {
            let columns = (*crate::value::window::host::columns()/20).max(1);
            (items.len() as i32+columns-1)/columns
        } else { items.len() as i32 };
        for row in 0..rows {
            if reovim_base::editor_globals::got_int() { break; }
            crate::message::reovim_msg_putchar(10);
            if reovim_base::editor_globals::got_int() { break; }
            let mut column = 0;
            let mut index = row as usize;
            while index < items.len() {
                crate::message::reovim_msg_advance(column);
                reovim_showoneopt(items[index],flags);
                column += 20;
                index += rows as usize;
            }
            crate::value::window::host::buffer_poll();
        }
    }
});
fn advance_set_operator_tail(text: &[u8]) -> (usize, bool) {
    let advance = if text.starts_with(b"&vim") {
        3
    } else if text.starts_with(b"&vi") {
        2
    } else {
        0
    };
    let trailing_error = matches!(text.first(), Some(b'?' | b'!' | b'&' | b'<'))
        && !matches!(text.get(advance + 1), None | Some(b' ' | b'\t'));
    (advance, trailing_error)
}

fn is_set_all_keyword(arg: &[u8], flags: i32) -> bool {
    flags & 4 == 0 && arg.starts_with(b"all") && !arg.get(3).is_some_and(u8::is_ascii_alphabetic)
}

export!(reovim_do_one_set_option, (flags:i32,argument:*mut *mut u8,shown:*mut bool,error_buffer:*mut u8,capacity:usize,error:*mut *const u8) -> (), {
    let prefix = reovim_get_option_prefix(argument);
    let initial = *argument;
    let mut index = -1;
    let end = reovim_find_option_end(initial,&mut index);
    if index == -1 {
        if reovim_find_tty_option_end(initial).is_null() { *error = crate::options::host::unknown_option_error(); }
        return;
    }
    let after = *end;
    let mut text = crate::text::reovim_text_skipwhite(end);
    let operation = reovim_get_op(text);
    if operation != 0 { text = text.add(1); }
    let next = *text;
    let option = lifecycle::reovim_get_option(index);
    let option_flags = load::<u32>(option,OPTION_FLAGS);
    let variable = reovim_get_varp_scope_from(option,flags,*crate::value::window::host::current_buf(),*crate::value::window::host::current_win());
    if reovim_validate_opt_idx(*crate::value::window::host::current_win(),index,flags,option_flags,prefix,error) == 0 { return; }
    if matches!(next,b'?' | b'=' | b':' | b'!' | b'&' | b'<') {
        let (advance, trailing_error) = advance_set_operator_tail(bytes(text));
        *argument = text.add(advance);
        if trailing_error { *error = crate::options::host::option_trailing_error(); return; }
    }
    let boolean = load::<i32>(option,OPTION_TYPE) == 0;
    if next == b'?' || (prefix == 1 && !matches!(next,b'=' | b':' | b'&' | b'<') && !boolean) {
        if *shown { crate::message::reovim_msg_putchar(10); }
        else { crate::message::reovim_msg_ext_set_kind(reovim_base::message_kind::MessageKind::ListCmd); crate::upcalls_features::reovim_upcall_feat_cmp_gotocmdline(true); *shown = true; }
        reovim_showoneopt(option,flags);
        if reovim_base::option_values::VERBOSE.get() > 0 {
            if variable == load::<*mut c_void>(option,OPTION_VAR) {
                crate::options::retired::last_set_msg(load(option,OPTION_CONTEXT));
            } else {
                let scopes = load::<u8>(option,OPTION_SCOPES);
                let indices = field::<isize>(option,OPTION_SCOPE_INDICES);
                if scopes & 2 != 0 {
                    crate::options::retired::last_set_msg(WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).field(win::SCRIPT_CONTEXTS).offset(*indices.add(1)).read());
                } else if scopes & 4 != 0 {
                    crate::options::retired::last_set_msg(BufferRef::from_raw_unchecked(*crate::value::window::host::current_buf()).field(buf::SCRIPT_CONTEXTS).offset(*indices.add(2)).read());
                }
            }
        }
        if next != b'?' && next != 0 && !matches!(after,b' ' | b'\t') { *error = crate::options::host::option_trailing_error(); }
        return;
    }
    if boolean {
        if matches!(next,b'=' | b':') { *error = crate::options::host::invalid_argument(); return; }
        if !matches!(next,b'!' | b'&' | b'<') && next != 0 && !matches!(after,b' ' | b'\t') {
            *error = crate::options::host::option_trailing_error();
            return;
        }
    } else if !matches!(next,b'=' | b':' | b'&' | b'<') { *error = crate::options::host::invalid_argument(); return; }
    let value = reovim_get_option_newval(index,flags,prefix,argument,next as i32,operation,option_flags,variable,error_buffer,capacity,error);
    if value.kind == -1 || !(*error).is_null() { return; }
    *error = reovim_set_option(index,value,flags,0,false,operation == 0,error_buffer,capacity);
});
fn format_set_error_into(out: &mut [u8], translated_err: &[u8], arg_span: &[u8]) {
    if out.is_empty() {
        return;
    }
    let err_len = translated_err.len().min(out.len() - 1);
    out[..err_len].copy_from_slice(&translated_err[..err_len]);
    out[err_len] = 0;
    let offset = err_len + 2;
    if offset + arg_span.len() < out.len() {
        out[offset - 2] = b':';
        out[offset - 1] = b' ';
        out[offset..offset + arg_span.len()].copy_from_slice(arg_span);
        out[offset + arg_span.len()] = 0;
    }
}

export!(reovim_do_set, (argument:*mut u8,flags:i32) -> i32, {
    let mut argument=argument;
    let mut shown = false;
    if *argument == 0 { reovim_showoptions(false,flags); shown = true; }
    else {
        while *argument != 0 {
            if is_set_all_keyword(bytes(argument), flags) {
                argument = argument.add(3);
                if *argument == b'&' {
                    argument = argument.add(1);
                    reovim_set_options_default(flags);
                    reovim_didset_options();
                    reovim_didset_options2();
                    reovim_ui_refresh_options();
                    crate::options::host::all_redraw(50);
                } else { reovim_showoptions(true,flags); shown = true; }
            } else {
                let start = argument;
                let mut error = ptr::null();
                let mut buffer = [0u8;80];
                reovim_do_one_set_option(flags,&mut argument,&mut shown,buffer.as_mut_ptr(),buffer.len(),&mut error);
                for _ in 0..2 {
                    argument = argument.add(parse::skip_option_argument_bytes(bytes(argument)));
                    if *argument != b'=' { break; }
                }
                if !error.is_null() {
                    let translated = bytes(crate::options::retired::translate(error));
                    let length = argument.offset_from(start) as usize;
                    let arg_span = core::slice::from_raw_parts(start, length);
                    let io_buf = core::slice::from_raw_parts_mut(crate::options::host::io_buffer(), IO_CAPACITY);
                    format_set_error_into(io_buf, translated, arg_span);
                    crate::upcalls_l4_eval::reovim_upcall_l4e_t_trans_characters(crate::options::host::io_buffer(),IO_CAPACITY as i32);
                    reovim_base::editor_globals::adjust_no_wait_return(1);
                    crate::options::retired::error_message(crate::options::host::io_buffer());
                    reovim_base::editor_globals::adjust_no_wait_return(-1);
                    return 0;
                }
            }
            argument = crate::text::reovim_text_skipwhite(argument);
        }
    }
    if reovim_base::editor_globals::silent_mode() && shown {
        reovim_base::editor_globals::set_silent_mode(false);
        reovim_base::editor_globals::set_info_message(true);
        crate::message::reovim_msg_putchar(10);
        reovim_base::editor_globals::set_silent_mode(true);
        reovim_base::editor_globals::set_info_message(false);
    }
    1
});
option_cb!(extern "C-unwind" #[unsafe(no_mangle)] ex_set, (command:*mut crate::value::abi_types::Exarg) -> (), {
    let command = command.cast::<c_void>();
    let index = load::<i32>(command,EX_COMMAND_INDEX);
    let mut flags = if index == SETLOCAL_COMMAND { 2 } else if index == SETGLOBAL_COMMAND { 1 } else { 0 };
    if load::<i32>(command,crate::options::EX_FORCE) != 0 { flags |= 0x20; }
    reovim_do_set(load(command,crate::value::window::EX_ARGUMENT),flags);
});

export!(reovim_did_set_cedit, (_arguments:*mut OptionSet) -> *const u8, {
    let cedit = reovim_base::option_values::CEDIT.read();    let value = cedit.as_ptr().cast_mut().cast::<u8>();
    if *value == 0 { *crate::upcalls_l4_eval::reovim_upcall_l4e_cmdline_edit_key() = -1; }
    else {
        let key = reovim_string_to_key(value);
        if key == 0 || crate::options::retired::vim_isprintc(key) { return crate::options::host::invalid_argument(); }
        *crate::upcalls_l4_eval::reovim_upcall_l4e_cmdline_edit_key() = key;
    }
    ptr::null()
});

// These short accessors support migrated option callers and are not counted as new bodies.
export!(reovim_was_set_insecurely, (window:*mut c_void,index:i32,flags:i32) -> i32, {
    debug_assert_ne!(index,-1);
    i32::from(*reovim_insecure_flag(window,index,flags) & (1<<18) != 0)
});
#[allow(non_snake_case)]
pub extern "C" fn reovim_option_is_global_only(index: i32) -> bool {
    option_single_scope(index, 0)
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_option_is_window_local(index: i32) -> bool {
    option_single_scope(index, 1)
}
export!(reovim_get_flp_value, (buffer:*mut c_void) -> *mut u8, {
    let value = BufferRef::from_raw_unchecked(buffer).read(buf::FORMATLIST);
    if value.is_null() || *value == 0 { *reovim_base::option_values::FORMATLISTPAT.as_ptr() } else { value }
});

#[repr(C)]
pub struct OptionFoldField {
    pub index: i32,
    pub offset: usize,
}
export!(reovim_put_set, (stream:*mut c_void,command:*mut u8,index:i32,variable:*mut c_void) -> i32, {
    let value = reovim_optval_from_varp(index,variable);
    let option = lifecycle::reovim_get_option(index);
    let name = load::<*mut u8>(option,OPTION_NAME);
    let flags = load::<u32>(option,OPTION_FLAGS);
    if global_local_option(index) && variable != load::<*mut c_void>(option,OPTION_VAR)
        && reovim_optval_equal(value,reovim_get_option_unset_value(index)) { return 1; }
    match value.kind {
        -1 => std::process::abort(),
        0 => {
            debug_assert_ne!(value.data.boolean,-1);
            let prefix = if value.data.boolean > 0 { c"" } else { c"no" };
            if crate::options::host::option_write_header(stream,0,command,name,prefix.as_ptr().cast()) < 0 { return 0; }
        },
        1 => {
            if crate::options::host::option_write_header(stream,1,command,name,ptr::null()) < 0 { return 0; }
            let mut character = 0;
            if reovim_wc_use_keyname(variable,&mut character) != 0 {
                let text = crate::keycodes::reovim_get_special_key_name(character as i32,0);
                if fputs(text,stream) < 0 { return 0; }
            } else if { let mut _nbuf = [0u8; 32]; parse::format_i64_cstr(&mut _nbuf, value.data.number); fputs(_nbuf.as_ptr(), stream) } < 0 { return 0; }
        },
        2 => {
            if crate::options::host::option_write_header(stream,1,command,name,ptr::null()) < 0 { return 0; }
            let text = value.data.string.data;
            if !text.is_null() {
                if flags & 1 != 0 {
                    let size = bytes(text).len()+1;
                    let mut buffer = vec![0u8; size];
                    crate::environment::reovim_home_replace(false, text, buffer.as_mut_ptr(), size, false);
                    if size >= PATH_CAPACITY && flags & OPTION_COMMA != 0 && bytes(text).contains(&b',') {
                        if crate::upcalls_l4_eval::reovim_upcall_l4e_put_eol(stream) == 0 { return 0; }
                        let end = buffer.iter().position(|&byte| byte == 0).unwrap_or(size);
                        for part in reovim_base::text::option_parts(&buffer[..end]) {
                            let mut part = part.into_owned();
                            part.push(0);
                            if crate::options::host::option_write_header(stream,2,command,name,ptr::null()) < 0
                                || crate::upcalls_l5_input::reovim_upcall_l5i_map_put_escstr(stream,part.as_mut_ptr(),2) == 0
                                || crate::upcalls_l4_eval::reovim_upcall_l4e_put_eol(stream) == 0
                            {
                                return 0;
                            }
                        }
                        return 1;
                    }
                    let valid = crate::upcalls_l5_input::reovim_upcall_l5i_map_put_escstr(stream,buffer.as_mut_ptr(),2) != 0;
                    if !valid { return 0; }
                } else if crate::upcalls_l5_input::reovim_upcall_l5i_map_put_escstr(stream,text,2) == 0 { return 0; }
            }
        },
        _ => {},
    }
    i32::from(crate::upcalls_l4_eval::reovim_upcall_l4e_put_eol(stream) >= 0)
});
export!(reovim_makefoldset, (stream:*mut c_void) -> i32, {
    for entry in &crate::options::retired::OPTION_FOLD_FIELDS {
        if reovim_put_set(stream,c"setlocal".as_ptr().cast_mut().cast(),entry.index,field(*crate::value::window::host::current_win(),entry.offset)) == 0 { return 0; }
    }
    1
});
export!(reovim_makeset, (stream:*mut c_void,flags:i32,local_only:i32) -> i32, {
    for priority in [true,false] {
        for index in 0..OPTION_COUNT as i32 {
            let option = lifecycle::reovim_get_option(index);
            let option_flags = load::<u32>(option,OPTION_FLAGS);
            if option_flags & (1<<4) != 0 || priority != (option_flags & (1<<19) != 0) { continue; }
            if reovim_option_is_global_only(index) && flags & 1 == 0 { continue; }
            if flags & 1 != 0 && option_flags & (1<<16) != 0 { continue; }
            let mut variable = reovim_get_varp_scope_from(option,flags,*crate::value::window::host::current_buf(),*crate::value::window::host::current_win());
            if variable.is_null() || (flags & 1 != 0 && reovim_optval_default(index,variable) != 0) { continue; }
            let option_variable = load::<*const c_void>(option,OPTION_VAR);
            if flags & 0x80 != 0 && (option_variable == *crate::options::host::option_completion_variables().add(7) || option_variable == *crate::options::host::option_completion_variables().add(6)) { continue; }
            let mut round = 2;
            let mut local = ptr::null_mut();
            if reovim_option_is_window_local(index) {
                if flags & 2 == 0 { continue; }
                if flags & 1 == 0 && local_only == 0 {
                    let fresh = reovim_get_varp_scope_from(option,1,*crate::value::window::host::current_buf(),*crate::value::window::host::current_win());
                    if reovim_optval_default(index,fresh) == 0 { round = 1; local = variable; variable = fresh; }
                }
            }
            while round <= 2 {
                let command = if round == 1 || flags & 1 != 0 { c"set" } else { c"setlocal" };
                let guarded = crate::options::retired::OPTION_GUARD_INDICES.contains(&index);
                if guarded && (crate::options::host::option_write_header(stream,3,ptr::null(),load(option,OPTION_NAME),*variable.cast::<*mut u8>()) < 0 || crate::upcalls_l4_eval::reovim_upcall_l4e_put_eol(stream)<0) { return 0; }
                if reovim_put_set(stream,command.as_ptr().cast_mut().cast(),index,variable) == 0 { return 0; }
                if guarded && crate::upcalls_l4_eval::reovim_upcall_l4e_put_line(stream,c"endif".as_ptr().cast_mut().cast()) == 0 { return 0; }
                variable = local; round += 1;
            }
        }
    }
    1
});

#[repr(C)]
pub struct BufferOptionOperation {
    pub kind: i32,
    pub index: i32,
    pub offset: usize,
    pub size: usize,
    pub source: *const c_void,
    pub constant: i64,
}
unsafe fn buffer_option_context(buffer: *mut c_void, offset: usize, index: i32) {
    // SAFETY: Caller guarantees `buffer` is valid for writes of `OptionContext` at `offset` and `index` is valid.
    unsafe {
        *field::<OptionContext>(buffer, offset) =
            load(lifecycle::reovim_get_option(index), OPTION_CONTEXT);
    }
}
unsafe fn copy_buffer_tabstops(buffer: *mut c_void) {
    // SAFETY: Caller guarantees `buffer` is a live `buf_T`.
    unsafe {
        let vartabstop = reovim_base::option_values::VARTABSTOP.read();
        let value = vartabstop.as_ptr().cast_mut().cast::<u8>();
        let array = BufferRef::from_raw_unchecked(buffer).field(buf::TABSTOPS);
        if !value.is_null() && *value != 0 && (*array).is_null() {
            crate::upcalls_l3::reovim_upcall_l3_tabstop_set(value, array);
        } else {
            *array = ptr::null_mut();
        }
    }
}
export!(reovim_buf_copy_options, (buffer:*mut c_void,flags:i32) -> (), {

    let mut did_keyword = false;
    if reovim_base::option_values::CPOPTIONS.is_initialized() {
        let initialized = BufferRef::from_raw_unchecked(buffer).read(buf::OPTIONS_INITIALIZED);
        let should_copy = copies_buffer_options(initialized, flags & 1 != 0);
        if should_copy || flags & 2 != 0 {
            ptr::write_bytes(BufferRef::from_raw_unchecked(buffer).field(buf::SCRIPT_CONTEXTS).cast::<u8>(),0,BUFFER_CONTEXT_BYTES);
            let preserve_help = (flags & 4 != 0 && BufferRef::from_raw_unchecked(buffer).read(buf::HELP)) || initialized;
            let saved_keywords = if preserve_help {
                let slot = BufferRef::from_raw_unchecked(buffer).field(buf::ISKEYWORD);
                let value = *slot; *slot = ptr::null_mut(); value
            } else { ptr::null_mut() };
            crate::value::window::reovim_free_buf_options(buffer,!initialized);
            if !initialized {
                *BufferRef::from_raw_unchecked(buffer).field(buf::READONLY) = 0;
                *BufferRef::from_raw_unchecked(buffer).field(buf::FILEENCODING) = duplicate_option_text(reovim_base::option_values::FILEENCODING.read().to_bytes());
                let global_format = reovim_base::option_values::FILEFORMAT.read();
                let format: &[u8] = match reovim_base::option_values::FILEFORMATS.first_byte() {
                    b'm' => b"mac",b'd' => b"dos",b'u' => b"unix",_ => global_format.to_bytes(),
                };
                *BufferRef::from_raw_unchecked(buffer).field(buf::FORMAT) = duplicate_option_text(format);
                *BufferRef::from_raw_unchecked(buffer).field(buf::HIDDEN) = crate::options::host::empty();
                *BufferRef::from_raw_unchecked(buffer).field(buf::TYPE) = crate::options::host::empty();
            }
            for operation in crate::options::retired::buffer_option_operations() {
                let destination = field::<u8>(buffer, operation.offset);
                match operation.kind {
                    0 => ptr::copy_nonoverlapping(operation.source.cast::<u8>(), destination, operation.size),
                    1 => *destination.cast::<*mut u8>() = duplicate_option_text(bytes(*operation.source.cast::<*mut u8>())),
                    2 => buffer_option_context(buffer, operation.offset, operation.index),
                    3 => *destination.cast::<*mut u8>() = crate::options::host::empty(),
                    4 => match operation.size {
                        1 => *destination = operation.constant as u8,
                        2 => *destination.cast::<i16>() = operation.constant as i16,
                        4 => *destination.cast::<i32>() = operation.constant as i32,
                        8 => *destination.cast::<i64>() = operation.constant,
                        _ => unreachable!(),
                    },
                    5 => crate::options::retired::reovim_buffer_option_callback(operation.constant as i32, buffer),
                    6 => {
                        if *BUFFER_SWAP_FLAGS & BUFFER_NO_SWAP != 0 {
                            ptr::write_bytes(destination, 0, operation.size);
                        } else {
                            ptr::copy_nonoverlapping(operation.source.cast::<u8>(), destination, operation.size);
                            buffer_option_context(buffer, BUFFER_SWAP_CONTEXT, operation.index);
                        }
                    }
                    7 => {
                        let value = *operation.source.cast::<*mut u8>();
                        if !value.is_null() && value != crate::options::host::empty() {
                            crate::upcalls_l3::reovim_upcall_l3_tabstop_set(value, destination.cast());
                        } else {
                            *destination.cast::<*mut i32>() = ptr::null_mut();
                        }
                    }
                    8 => {
                        let value = *operation.source.cast::<*mut u8>();
                        *destination.cast::<*mut u8>() = if value.is_null() { ptr::null_mut() } else { duplicate_option_text(bytes(value)) };
                    }
                    9 => *destination.cast::<i16>() |= operation.constant as i16,
                    _ => unreachable!(),
                }
            }
            if preserve_help {
                *BufferRef::from_raw_unchecked(buffer).field(buf::ISKEYWORD) = saved_keywords;
                copy_buffer_tabstops(buffer);
            } else {
                *BufferRef::from_raw_unchecked(buffer).field(buf::ISKEYWORD) = duplicate_option_text(reovim_base::option_values::ISKEYWORD.read().to_bytes());
                buffer_option_context(buffer,crate::options::retired::BUFFER_HELP_CONTEXTS[0],crate::options::retired::BUFFER_HELP_INDICES[0]);
                did_keyword = true;
                *BufferRef::from_raw_unchecked(buffer).field(buf::TABSTOP_VALUE) = reovim_base::option_values::TABSTOP.get();
                buffer_option_context(buffer,crate::options::retired::BUFFER_HELP_CONTEXTS[1],crate::options::retired::BUFFER_HELP_INDICES[1]);
                *BufferRef::from_raw_unchecked(buffer).field(buf::TABSTOP_TEXT) = duplicate_option_text(reovim_base::option_values::VARTABSTOP.read().to_bytes());
                buffer_option_context(buffer,crate::options::retired::BUFFER_HELP_CONTEXTS[2],crate::options::retired::BUFFER_HELP_INDICES[2]);
                copy_buffer_tabstops(buffer);
                *BufferRef::from_raw_unchecked(buffer).field(buf::HELP) = false;
                if *BufferRef::from_raw_unchecked(buffer).read(buf::TYPE) == b'h' { reovim_clear_string_option(BufferRef::from_raw_unchecked(buffer).field(buf::TYPE)); }
                *BufferRef::from_raw_unchecked(buffer).field(buf::MODIFIABLE) = i32::from(reovim_base::option_values::MODIFIABLE.get());
                buffer_option_context(buffer,crate::options::retired::BUFFER_HELP_CONTEXTS[3],crate::options::retired::BUFFER_HELP_INDICES[3]);
            }
        }
        if should_copy { *BufferRef::from_raw_unchecked(buffer).field(buf::OPTIONS_INITIALIZED) = true; }
    }
    reovim_check_buf_options(buffer);
    if did_keyword { crate::upcalls_l4_eval::reovim_upcall_l4e_t_buf_init_chartab(buffer,false); }
});

pub use consts::*;
pub(crate) use refs::*;

pub mod host {
    pub use super::direct::host_fns::*;
    pub use super::retired::host_fns::*;
    use super::*;

    #[inline]
    pub fn cmdwin_valid_window(a0: *mut c_void) -> bool {
        crate::value::window::control::valid_window(a0)
    }
    #[inline]
    pub fn cmdwin_last_window(a0: *mut c_void) -> bool {
        crate::value::window::control::last_window(a0)
    }
}

/// Retired `tests/options_layout.c` (OptVal/String) and `tests/options_equal_bench.c` contracts.
#[cfg(test)]
mod optval_tests {
    use super::{
        DiffoptSuboption, LocalOptionCondition, LocalOptionOwner, NumberRule, NumberRuleContext,
        NumberRuleError, OP_ADD, OP_PREPEND, OP_REMOVE, OPTION_COMMA, OPTION_FLAG_LIST,
        OPTION_ONE_COMMA, OptionString, OptionValue, ShadaError, ZERO_KEY,
        advance_set_operator_tail, api_option_string, api_option_string_object, append_item_bytes,
        apply_number_option_op, copy_option_value_with, cstr_prefix_equal, diffopt_suboption_kind,
        display_width_with, every_cluster_single_cell_with, find_key_item_range,
        find_tty_option_end_offset, for_each_escaped_comma_item, format_set_error_into,
        format_spelllang_runtime_glob, has_shortmess_flag, is_set_all_keyword,
        is_wildchar_key_literal, optval_bytes_equal, parse_ctrl_or_single_key,
        parse_encoded_hex_escape, parse_option_op, parse_option_prefix, parse_rulerformat_width,
        parse_termcode_key, prepend_item_bytes, remove_comma_item_bytes, remove_dup_ascii_flags,
        remove_dup_flags_vec, remove_key_item_bytes, resolve_boolean_option_value, string_flags,
        stropt_concat_with_comma_bytes, stropt_handle_keymatch_bytes, stropt_remove_val_bytes,
        validate_matchpairs_with, validate_number_rule, validate_shada, values_option_index,
    };

    fn expected_bytes_equal(a: &[u8], b: &[u8]) -> bool {
        if a.len() != b.len() {
            return false;
        }
        for (&l, &r) in a.iter().zip(b.iter()) {
            if l != r {
                return false;
            }
            if l == 0 {
                return true;
            }
        }
        true
    }

    fn compare_bytes(a: &[u8], b: &[u8]) {
        assert_eq!(optval_bytes_equal(a, b), expected_bytes_equal(a, b));
    }

    #[test]
    fn native_value_layout() {
        // sizeof/_Alignof of the native OptVal and String.
        assert_eq!(core::mem::size_of::<OptionValue>(), 24);
        assert_eq!(core::mem::align_of::<OptionValue>(), 8);
        assert_eq!(core::mem::size_of::<OptionString>(), 16);
        assert_eq!(core::mem::align_of::<OptionString>(), 8);
    }

    #[test]
    fn strings_match_pinned_body_with_early_nul() {
        let mut a = vec![b'a'; 300];
        let mut b = vec![b'a'; 300];
        compare_bytes(&[], &[]);
        for len in 0..=160 {
            for end in 0..=len {
                a.fill(b'a');
                b.fill(b'a');
                a[end] = 0;
                b[end] = 0;
                for flip in 0..len {
                    b[flip] ^= 1;
                    compare_bytes(&a[..len], &b[..len]);
                    b[flip] ^= 1;
                }
                compare_bytes(&a[..len], &b[..len]);
                compare_bytes(&a[..len], &a[..len]);
                compare_bytes(&a[..len], &b[..len + 1]);
            }
        }
    }

    #[test]
    fn strings_stay_within_declared_size() {
        for len in 1..=300 {
            let mut x = vec![b'a'; len];
            let mut y = vec![b'a'; len];
            compare_bytes(&x, &y);
            y[len - 1] = b'b';
            compare_bytes(&x, &y);
            x[0] = 0;
            y[0] = 0;
            compare_bytes(&x, &y);
        }
    }

    #[test]
    fn safe_option_helpers_cover_flags_prefixes_dups_and_shada() {
        let opts = [c"alpha", c"beta", c"gamma"];
        assert_eq!(string_flags(b"beta", &opts, false), Some(2));
        assert_eq!(string_flags(b"alpha,gamma", &opts, true), Some(5));
        assert_eq!(string_flags(b"alpha,gamma", &opts, false), None);
        assert_eq!(string_flags(b"unknown", &opts, true), None);
        // Empty value: a list matches nothing (0), a single value must name an item.
        assert_eq!(string_flags(b"", &opts, true), Some(0));
        assert_eq!(string_flags(b"", &[c"", c"x"], false), Some(1));
        assert_eq!(string_flags(b"", &opts, false), None);

        assert!(cstr_prefix_equal(b"foo:bar", b"foo:"));
        assert!(!cstr_prefix_equal(b"fo", b"foo:"));
        assert!(cstr_prefix_equal(b"foo", b"foo\0extra"));

        let mut dup = *b"abacaba";
        remove_dup_ascii_flags(&mut dup);
        let end = dup.iter().position(|&b| b == 0).unwrap_or(dup.len());
        assert_eq!(&dup[..end], b"cba");

        assert_eq!(validate_shada(b"!,'50,<100,s10,h"), Ok(()));
        assert_eq!(validate_shada(b"n/tmp/shada"), Ok(()));
        assert_eq!(validate_shada(b"z10"), Err(ShadaError::IllegalChar(b'z')));
        assert_eq!(validate_shada(b"'"), Err(ShadaError::MissingNumber(b'\'')));
        assert_eq!(validate_shada(b"!h"), Err(ShadaError::MissingComma));

        let empty_str = api_option_string(None);
        assert!(empty_str.data.is_null());
        assert_eq!(empty_str.size, 0);
        let non_empty = api_option_string_object(Some(b"number"));
        assert_eq!(non_empty.kind, 4);
        let s = api_option_string(Some(b"nu"));
        assert_eq!(s.size, 2);
        assert!(!s.data.is_null());
    }

    #[test]
    fn safe_stropt_and_keymatch_helpers() {
        let (copied, consumed) = copy_option_value_with(b"foo\\ bar baz", |_| 1);
        assert_eq!(copied, b"foo bar");
        assert_eq!(consumed, 8);

        assert_eq!(
            stropt_concat_with_comma_bytes(b"a,", b"b", OP_ADD, OPTION_ONE_COMMA),
            b"a,b"
        );
        assert_eq!(
            stropt_concat_with_comma_bytes(b"a\\,", b"b", OP_ADD, OPTION_ONE_COMMA),
            b"a\\,,b"
        );
        assert_eq!(
            stropt_concat_with_comma_bytes(b"a,b", b"c", OP_PREPEND, OPTION_COMMA),
            b"c,a,b"
        );

        assert_eq!(
            stropt_remove_val_bytes(b"a,b,c", OPTION_COMMA, Some(0), 1),
            b"b,c"
        );
        assert_eq!(
            stropt_remove_val_bytes(b"a,b,c", OPTION_COMMA, Some(2), 1),
            b"a,c"
        );
        assert_eq!(
            stropt_remove_val_bytes(b"a,b,c", OPTION_COMMA, Some(4), 1),
            b"a,b"
        );

        assert_eq!(find_key_item_range(b"foo:1,bar:2", b"bar:"), Some((6, 5)));
        assert_eq!(find_key_item_range(b"foo:1,bar:2", b"baz:"), None);

        let mut list = b"k:1,m:2,k:3".to_vec();
        remove_key_item_bytes(&mut list, b"k:", Some(0));
        assert_eq!(list, b"k:1,m:2");
        append_item_bytes(&mut list, b"n:4");
        assert_eq!(list, b"k:1,m:2,n:4");
        prepend_item_bytes(&mut list, b"z:0");
        assert_eq!(list, b"z:0,k:1,m:2,n:4");
        remove_comma_item_bytes(&mut list, 4, 3);
        assert_eq!(list, b"z:0,m:2,n:4");

        assert_eq!(
            stropt_handle_keymatch_bytes(b"tab:>-,trail:.", b"tab:>>,eol:$", OP_ADD),
            Some(b"trail:.,tab:>>,eol:$".to_vec())
        );
        assert_eq!(
            stropt_handle_keymatch_bytes(b"tab:>-,trail:.", b"tab:", OP_REMOVE),
            Some(b"trail:.".to_vec())
        );
        assert_eq!(stropt_handle_keymatch_bytes(b"a", b"b", OP_ADD), None);

        let mut flags = b"a,b,a,c".to_vec();
        remove_dup_flags_vec(&mut flags, OPTION_ONE_COMMA | OPTION_FLAG_LIST);
        assert_eq!(flags, b"b,a,c");
    }

    #[test]
    fn safe_option_parsing_and_formatting_helpers() {
        let utf8_len = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|u| u.chars().next())
                .map_or(1, char::len_utf8)
        };
        let utf8_ch = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|u| u.chars().next())
                .map_or(-1, |c| c as i32)
        };
        assert!(validate_matchpairs_with(b"(:),{:},[:]", utf8_len, utf8_ch));
        assert!(validate_matchpairs_with(
            "«:»".as_bytes(),
            utf8_len,
            utf8_ch
        ));
        assert!(!validate_matchpairs_with(b"(:", utf8_len, utf8_ch));
        assert!(!validate_matchpairs_with(b"a:b:c", utf8_len, utf8_ch));

        assert!(every_cluster_single_cell_with(b">>", |_| (1, 1)));
        assert!(!every_cluster_single_cell_with(b"\t", |_| (2, 1)));
        assert_eq!(display_width_with(b"abc", |_| (1, 1)), 3);

        assert_eq!(parse_encoded_hex_escape(b"\\x41z"), Some((Ok(0x41), 4)));
        assert_eq!(parse_encoded_hex_escape(b"\\u00e9"), Some((Ok(0xe9), 6)));
        assert_eq!(
            parse_encoded_hex_escape(b"\\U0001f600"),
            Some((Ok(0x1f600), 10))
        );
        assert_eq!(parse_encoded_hex_escape(b"\\xzz"), Some((Err(()), 2)));
        assert_eq!(parse_encoded_hex_escape(b"plain"), None);

        assert_eq!(parse_option_op(b"+=foo"), OP_ADD);
        assert_eq!(parse_option_op(b"^=foo"), OP_PREPEND);
        assert_eq!(parse_option_op(b"-=foo"), OP_REMOVE);
        assert_eq!(parse_option_op(b"=foo"), 0);
        assert_eq!(parse_option_prefix(b"nonumber"), (0, 2));
        assert_eq!(parse_option_prefix(b"invnumber"), (2, 3));
        assert_eq!(parse_option_prefix(b"number"), (1, 0));

        assert_eq!(find_tty_option_end_offset(b"term"), Some(4));
        assert_eq!(find_tty_option_end_offset(b"ttytype"), Some(7));
        assert_eq!(find_tty_option_end_offset(b"<t_Co>"), Some(6));
        assert_eq!(find_tty_option_end_offset(b"t_Co"), Some(4));
        assert_eq!(find_tty_option_end_offset(b"textwidth"), None);

        assert_eq!(
            diffopt_suboption_kind(b"algorithm:"),
            DiffoptSuboption::Algorithm
        );
        assert_eq!(diffopt_suboption_kind(b"inline:"), DiffoptSuboption::Inline);
        assert_eq!(
            diffopt_suboption_kind(b"other:"),
            DiffoptSuboption::UnknownColon
        );
        assert_eq!(
            diffopt_suboption_kind(b"internal"),
            DiffoptSuboption::Generic
        );

        assert_eq!(parse_rulerformat_width(b"%15(%l,%c%)"), Some(15));
        assert_eq!(parse_rulerformat_width(b"%-20(%f%)"), Some(20));
        assert_eq!(parse_rulerformat_width(b"%!v:foo"), None);

        assert_eq!(parse_ctrl_or_single_key(b"^I"), 9);
        assert_eq!(parse_ctrl_or_single_key(b"^@"), ZERO_KEY);
        assert_eq!(parse_ctrl_or_single_key(b"x"), i32::from(b'x'));

        let glob = format_spelllang_runtime_glob(b"cjk,en_us,de").unwrap();
        let end = glob.iter().position(|&b| b == 0).unwrap();
        assert_eq!(&glob[..end], b"spell/en.*");
        assert_eq!(format_spelllang_runtime_glob(b",en"), None);

        let mut items = Vec::new();
        for_each_escaped_comma_item(b"a\\,b,c,", |item| items.push(item.to_vec()));
        assert_eq!(items, vec![b"a\\,b".to_vec(), b"c".to_vec()]);

        assert!(has_shortmess_flag(
            b"filnxtToOF",
            b"filnxt",
            i32::from(b'T')
        ));
        assert!(has_shortmess_flag(b"a", b"filnxt", i32::from(b'f')));
        assert!(!has_shortmess_flag(b"f", b"filnxt", i32::from(b'T')));

        let mut err_buf = [0u8; 64];
        format_set_error_into(&mut err_buf, b"E518: Unknown option", b"foo");
        let end = err_buf.iter().position(|&b| b == 0).unwrap();
        assert_eq!(&err_buf[..end], b"E518: Unknown option: foo");
    }

    #[test]
    fn safe_domain_enums_validation_and_set_parsing() {
        assert_eq!(values_option_index(super::VIEW_INDEX), super::SESSION_INDEX);
        assert_eq!(
            values_option_index(super::FILEFORMATS_INDEX),
            super::FILEFORMAT_INDEX
        );
        assert_eq!(values_option_index(0), 0);

        assert_eq!(
            LocalOptionOwner::from_raw(1),
            Some(LocalOptionOwner::Buffer)
        );
        assert_eq!(
            LocalOptionOwner::from_raw(2),
            Some(LocalOptionOwner::Window)
        );
        assert_eq!(
            LocalOptionOwner::from_raw(3),
            Some(LocalOptionOwner::WindowSyntax)
        );
        assert_eq!(LocalOptionOwner::from_raw(0), None);

        assert_eq!(
            LocalOptionCondition::from_raw(0),
            LocalOptionCondition::Always
        );
        assert_eq!(
            LocalOptionCondition::from_raw(4),
            LocalOptionCondition::NotUnsetUndoLevels
        );

        let ctx = NumberRuleContext {
            full_screen: true,
            min_height: 2,
            desired_height: 10,
            min_width: 3,
            desired_width: 20,
        };
        let range_rule = NumberRule {
            kind: 1,
            minimum: 1,
            maximum: 5,
        };
        assert_eq!(validate_number_rule(3, &range_rule, ctx), Ok(3));
        assert_eq!(
            validate_number_rule(0, &range_rule, ctx),
            Err(NumberRuleError::Positive)
        );
        assert_eq!(
            validate_number_rule(6, &range_rule, ctx),
            Err(NumberRuleError::InvalidArgument)
        );
        assert_eq!(
            validate_number_rule(
                i64::MAX,
                &NumberRule {
                    kind: 0,
                    minimum: 0,
                    maximum: 0
                },
                ctx
            ),
            Err(NumberRuleError::InvalidArgument)
        );
        assert_eq!(
            validate_number_rule(
                0,
                &NumberRule {
                    kind: 5,
                    minimum: 0,
                    maximum: 0
                },
                ctx
            ),
            Ok(3)
        );
        assert_eq!(
            validate_number_rule(
                1,
                &NumberRule {
                    kind: 8,
                    minimum: 0,
                    maximum: 0
                },
                ctx
            ),
            Err(NumberRuleError::Height)
        );
        assert_eq!(
            validate_number_rule(
                25,
                &NumberRule {
                    kind: 11,
                    minimum: 0,
                    maximum: 0
                },
                ctx
            ),
            Err(NumberRuleError::Width)
        );

        assert_eq!(
            parse_termcode_key(b"t_kl>", true),
            Some(-(i32::from(b'k') + (i32::from(b'l') << 8)))
        );
        assert_eq!(parse_termcode_key(b"t_klx", true), Some(0));
        assert_eq!(
            parse_termcode_key(b"t_kl", false),
            Some(-(i32::from(b'k') + (i32::from(b'l') << 8)))
        );
        assert_eq!(parse_termcode_key(b"Esc>", true), None);

        assert_eq!(resolve_boolean_option_value(1, 1, i32::from(b'!'), 1), 0);
        assert_eq!(resolve_boolean_option_value(-1, -1, i32::from(b'!'), 1), -1);
        assert_eq!(resolve_boolean_option_value(0, 1, 0, 2), 0);
        assert!(is_wildchar_key_literal(b"<Tab>"));
        assert!(is_wildchar_key_literal(b"^I"));
        assert!(is_wildchar_key_literal(b"x "));
        assert!(!is_wildchar_key_literal(b"9"));
        assert_eq!(apply_number_option_op(10, 3, OP_ADD), 13);
        assert_eq!(apply_number_option_op(10, 3, OP_PREPEND), 30);
        assert_eq!(apply_number_option_op(10, 3, OP_REMOVE), 7);
        assert_eq!(apply_number_option_op(10, 3, 0), 3);

        assert_eq!(advance_set_operator_tail(b"&vim"), (3, false));
        assert_eq!(advance_set_operator_tail(b"&vi "), (2, false));
        assert_eq!(advance_set_operator_tail(b"&vimx"), (3, true));
        assert_eq!(advance_set_operator_tail(b"=foo"), (0, false));
        assert_eq!(advance_set_operator_tail(b"?x"), (0, true));

        assert!(is_set_all_keyword(b"all", 0));
        assert!(is_set_all_keyword(b"all&", 0));
        assert!(!is_set_all_keyword(b"all", 4));
        assert!(!is_set_all_keyword(b"allcaps", 0));
    }
}
