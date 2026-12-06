//! Option parsing borrows native strings, tables and option storage.
#[cfg(unix)]
use crate::ffi::libc_ext::getuid;
use crate::ffi::libc_ext::{fprintf, fputs, snprintf, strncmp};
use crate::typed_refs::{BufferRef, WindowRef, buf, win};
use crate::value::abi_types::PopupItem;
use core::ffi::{CStr, c_void};
use core::ptr;

use crate::autocmd::retired::reovim_autocmd_context_host;
use crate::autocmd::retired::reovim_autocmd_dispatch_host;
use crate::foundations::memory_retired::reovim_allocation_host;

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

pub use reovim_state::options_facade::ids;

#[repr(C)]
pub struct OptionHost(pub u8);

/// Single-threaded interior-mutable cell for main-thread option statics, replacing `static mut`.
///
/// Callers obtain raw pointers via [`Self::get`] and never form overlapping `&T`/`&mut T`.
#[repr(transparent)]
pub struct SyncCell<T>(core::cell::UnsafeCell<T>);

// SAFETY: Option statics in `reovim-options` are accessed exclusively on the main editor thread.
unsafe impl<T> Sync for SyncCell<T> {}

impl<T> SyncCell<T> {
    pub const fn new(value: T) -> Self {
        Self(core::cell::UnsafeCell::new(value))
    }

    #[inline(always)]
    pub const fn get(&self) -> *mut T {
        self.0.get()
    }
}

pub unsafe fn field<T>(object: *mut c_void, offset: usize) -> *mut T {
    unsafe { object.cast::<u8>().add(offset).cast() }
}
pub unsafe fn load<T: Copy>(object: *mut c_void, offset: usize) -> T {
    unsafe { field::<T>(object, offset).read() }
}
pub unsafe fn bytes<'a>(value: *const u8) -> &'a [u8] {
    unsafe { CStr::from_ptr(value.cast()).to_bytes() }
}
macro_rules! export {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Native arguments and host storage obey the original option contract.
        #[allow(non_snake_case)]
        pub unsafe extern "C" fn $name($($arg:$typ,)* host:*const OptionHost) -> $ret {
            unsafe {
                #[allow(unused_variables)]
                let $h = &*host;
                $body
            }
        }
    };
}
macro_rules! option_safe {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        #[allow(non_snake_case)]
        pub extern "C" fn $name($($arg:$typ,)*) -> $ret {
            // SAFETY: Main-thread option query/update against the static `REOVIM_OPTION_HOST`; no raw caller pointers.
            unsafe {
                #[allow(unused_variables)]
                let $h = &retired::REOVIM_OPTION_HOST.0;
                $body
            }
        }
    };
}
macro_rules! option_cb {
    ($(#[$meta:meta])* $name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Native arguments and host storage obey the original option callback contract.
        #[allow(non_snake_case)]
        $(#[$meta])*
        pub unsafe extern "C" fn $name($($arg:$typ,)*) -> $ret {
            // SAFETY: Option callbacks run on the main thread against the static `REOVIM_OPTION_HOST`.
            unsafe {
                #[allow(unused_variables)]
                let $h = &retired::REOVIM_OPTION_HOST.0;
                $body
            }
        }
    };
}

export!(reovim_illegal_char, (buffer:*mut u8, capacity:usize, character:i32) -> *mut u8, h, {
    if buffer.is_null() { return h.empty(); }
    snprintf(buffer, capacity, crate::options::retired::translate(c"E539: Illegal character <%s>".as_ptr().cast()), crate::options::retired::transchar(character));
    buffer
});
export!(reovim_illegal_char_after_chr, (buffer:*mut u8, capacity:usize, character:i32) -> *mut u8, h, {
    if buffer.is_null() { return h.empty(); }
    snprintf(buffer, capacity, crate::options::retired::translate(c"E535: Illegal character after <%c>".as_ptr().cast()), character);
    buffer
});
export!(reovim_field_value_err, (buffer:*mut u8, capacity:usize, format:*const u8, name:*const u8) -> *mut u8, h, {
    if buffer.is_null() { return h.empty(); }
    snprintf(buffer, capacity, crate::options::retired::translate(format), name);
    buffer
});

unsafe fn string_flags(
    value: *const u8,
    values: *const *const u8,
    output: *mut u32,
    list: bool,
) -> i32 {
    unsafe {
        let mut remaining = bytes(value);
        let iterate_empty = remaining.is_empty() && !list;
        let mut flags = 0;
        while !remaining.is_empty() || iterate_empty {
            let mut index = 0;
            loop {
                let entry = *values.add(index);
                if entry.is_null() {
                    return 0;
                }
                let expected = bytes(entry);
                if remaining.starts_with(expected) {
                    let separator = remaining.get(expected.len()).copied().unwrap_or(0);
                    if separator == 0 || (list && separator == b',') {
                        remaining = &remaining[expected.len() + usize::from(separator == b',')..];
                        debug_assert!(index < 32);
                        flags |= 1u32 << index;
                        break;
                    }
                }
                index += 1;
            }
            if iterate_empty {
                break;
            }
        }
        if !output.is_null() {
            *output = flags;
        }
        1
    }
}
export!(reovim_opt_strings_flags, (value:*const u8, values:*const *const u8, output:*mut u32, list:bool) -> i32, _h, {
    string_flags(value, values, output, list)
});
export!(reovim_did_set_opt_flags, (value:*const u8, values:*const *const u8, output:*mut u32, list:bool) -> *const u8, h, {
    if string_flags(value, values, output, list) == 0 { h.invalid_argument() } else { ptr::null() }
});
unsafe fn option_values(_h: &OptionHost, index: i32, length: *mut usize) -> *const *const u8 {
    unsafe {
        let index = if index == VIEW_INDEX {
            SESSION_INDEX
        } else if index == FILEFORMATS_INDEX {
            FILEFORMAT_INDEX
        } else {
            index
        };
        let option = lifecycle::reovim_get_option(index);
        if !length.is_null() {
            *length = load(option, OPTION_VALUES_LEN);
        }
        load(option, OPTION_VALUES)
    }
}
export!(reovim_opt_values, (index:i32, length:*mut usize) -> *const *const u8, h, {
    option_values(h, index, length)
});
export!(reovim_check_str_opt, (index:i32, value:*mut *mut u8) -> i32, h, {
    let mut value = value;
    let option = lifecycle::reovim_get_option(index);
    if value.is_null() { value = load(option, OPTION_VAR); }
    let list = load::<u32>(option, OPTION_FLAGS) & ((1 << 10) | (1 << 11)) != 0;
    string_flags(*value, option_values(h, index, ptr::null_mut()), load(option, OPTION_FLAGS_VAR), list)
});
export!(reovim_did_set_option_listflag, (value:*const u8, allowed:*const u8, buffer:*mut u8, capacity:usize) -> *const u8, h, {
    if let Some(character) = parse::first_illegal_listflag(bytes(value), bytes(allowed)) {
        return reovim_illegal_char(buffer, capacity, character as i32, h);
    }
    ptr::null()
});
export!(reovim_check_illegal_path_names, (value:*const u8, flags:u32) -> bool, _h, {
    parse::has_illegal_path_bytes(bytes(value), flags, *SECURE != 0)
});
export!(reovim_check_signcolumn, (value:*mut u8, window:*mut c_void) -> i32, h, {
    let win = WindowRef::from_raw(window);
    let value = if !value.is_null() { value }
        else if let Some(w) = win { w.read(win::SIGN_OPTION) } else { h.empty() };
    let text = bytes(value);
    let in_sign_values = string_flags(value, SIGN_VALUES, ptr::null_mut(), false) != 0;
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
export!(reovim_check_stl_option, (value:*const u8) -> *const u8, h, {
    match parse::validate_statusline(bytes(value), bytes(h.status_keys())) {
        Ok(()) => ptr::null(),
        Err(parse::StatuslineError::IllegalChar(ch)) => {
            reovim_illegal_char(STATUS_ERROR, STATUS_ERROR_CAPACITY, ch as i32, h)
        }
        Err(parse::StatuslineError::UnclosedExpression) => UNCLOSED_EXPRESSION,
        Err(parse::StatuslineError::UnbalancedGroups) => UNBALANCED_GROUPS,
    }
});

// OptionString, OptionData, OptionSet moved to reovim_base::options_consts.
unsafe fn option_text(args: *mut OptionSet) -> *mut u8 {
    unsafe { *(*args).variable.cast::<*mut u8>() }
}
pub unsafe fn free_option(h: &OptionHost, value: *mut u8) {
    unsafe {
        if value != h.empty() {
            crate::allocation::xfree(value.cast());
        }
    }
}
option_cb!(reovim_did_set_str_generic, (args:*mut OptionSet) -> *const u8, h, {
    if reovim_check_str_opt((*args).index, (*args).variable.cast(), h) == 0 {
        h.invalid_argument()
    } else { ptr::null() }
});
export!(reovim_clear_string_option, (value:*mut *mut u8) -> (), h, {
    free_option(h, *value);
    *value = h.empty();
});
export!(reovim_didset_string_options, () -> (), h, {
    for index in 0..STRING_OPTION_COUNT {
        reovim_check_str_opt(*STRING_OPTION_INDICES.add(index), ptr::null_mut(), h);
    }
});
option_cb!(reovim_did_set_backspace, (args:*mut OptionSet) -> *const u8, h, {
    if (**BACKSPACE).is_ascii_digit() {
        return if **BACKSPACE != b'2' { h.invalid_argument() } else { ptr::null() };
    }
    reovim_did_set_str_generic(args)
});
option_cb!(reovim_did_set_backupext_or_patchmode, (_args:*mut OptionSet) -> *const u8, h, {
    let backup = *BACKUP_EXTENSION;
    let patch = *PATCH_EXTENSION;
    let backup = if *backup == b'.' { backup.add(1) } else { backup };
    let patch = if *patch == b'.' { patch.add(1) } else { patch };
    if *backup == *patch && bytes(backup) == bytes(patch) { BACKUP_EQUAL_ERROR } else { ptr::null() }
});
option_cb!(reovim_did_set_breakat, (_args:*mut OptionSet) -> *const u8, h, {
    ptr::write_bytes(h.breakat_flags(), 0, 256);
    if !(*BREAKAT).is_null() {
        for &character in bytes(*BREAKAT) { *h.breakat_flags().add(character as usize) = 1; }
    }
    ptr::null()
});
option_cb!(reovim_did_set_breakindentopt, (args:*mut OptionSet) -> *const u8, h, {
    let window = (*args).window;
    let variable = (*args).variable.cast::<*mut u8>();
    let local = variable == WindowRef::from_raw_unchecked(window).field(win::BRIOPT);
    if !crate::upcalls_l5_edit::reovim_upcall_l5e_i_briopt_check(*variable, if local { window } else { ptr::null_mut() }) {
        return h.invalid_argument();
    }
    if local && WindowRef::from_raw_unchecked(window).read(win::BRIOPT_LIST) != 0 { h.all_redraw(40); }
    ptr::null()
});
option_cb!(reovim_did_set_comments, (args:*mut OptionSet) -> *const u8, h, {
    let mut text = option_text(args);
    while *text != 0 {
        let mut error = ptr::null();
        while *text != 0 && *text != b':' {
            if !b"nbsmexflrO".contains(&*text) && !(*text).is_ascii_digit() && *text != b'-' {
                error = reovim_illegal_char((*args).error, (*args).error_capacity, *text as i32, h);
                break;
            }
            text = text.add(1);
        }
        let previous = *text;
        text = text.add(1);
        if previous == 0 { error = c"E524: Missing colon".as_ptr().cast(); }
        else if matches!(*text, b',' | 0) { error = c"E525: Zero length string".as_ptr().cast(); }
        if !error.is_null() { return error; }
        for _ in 0..12 {
            if matches!(*text, 0 | b',') { break; }
            if *text == b'\\' && *text.add(1) != 0 { text = text.add(1); }
            text = text.add(1);
        }
        if !matches!(*text, 0 | b',') {
            let comma = crate::text_unicode::reovim_text_strchr(text, i32::from(b','));
            if comma.is_null() { return ptr::null(); }
            let mut escaped = comma;
            while escaped > text && *escaped.sub(1) == b'\\' { escaped = escaped.sub(1); }
            text = comma;
            if comma.offset_from(escaped) % 2 != 0 {
                text = comma.add(1);
                while *text != 0 && *text != b',' {
                    if *text == b'\\' && *text.add(1) != 0 { text = text.add(1); }
                    text = text.add(1);
                }
            }
        }
        if *text == b',' { text = text.add(1); }
        while *text == b' ' { text = text.add(1); }
    }
    ptr::null()
});
option_cb!(reovim_did_set_commentstring, (args:*mut OptionSet) -> *const u8, _h, {
    let value = option_text(args);
    if *value == 0 { return ptr::null(); }
    let percent = crate::text_unicode::reovim_text_strchr(value, i32::from(b'%'));
    if percent.is_null() || (*percent.add(1) != b's' && !bytes(percent.add(1)).windows(2).any(|part| part == b"%s")) {
        c"E537: 'commentstring' must be empty or contain %s".as_ptr().cast()
    } else { ptr::null() }
});
option_cb!(reovim_did_set_completeopt, (args:*mut OptionSet) -> *const u8, h, {
    let buffer = (*args).buffer;
    let mut value = *COMPLETE_OPTIONS;
    let mut flags = COMPLETE_FLAGS;
    if (*args).flags & 2 != 0 {
        value = BufferRef::from_raw_unchecked(buffer).read(buf::COMPLETE);
        flags = BufferRef::from_raw_unchecked(buffer).field(buf::COMPLETE_FLAGS);
    } else if (*args).flags & 1 == 0 { *BufferRef::from_raw_unchecked(buffer).field(buf::COMPLETE_FLAGS) = 0; }
    if string_flags(value, COMPLETE_VALUES, flags, true) == 0 { h.invalid_argument() } else { ptr::null() }
});
option_cb!(reovim_did_set_cursorlineopt, (args:*mut OptionSet) -> *const u8, h, {
    let value = option_text(args);
    if *value == 0 || reovim_fill_culopt_flags(value, (*args).window, h) == 0 {
        h.invalid_argument()
    } else { ptr::null() }
});
option_cb!(reovim_did_set_diffanchors, (args:*mut OptionSet) -> *const u8, h, {
    if crate::options::retired::diffanchors_changed((*args).flags & 2 != 0) == 0 { h.invalid_argument() } else { ptr::null() }
});
option_cb!(reovim_did_set_display, (args:*mut OptionSet) -> *const u8, h, {
    let error = reovim_did_set_str_generic(args);
    if !error.is_null() { return error; }
    crate::upcalls_l4_eval::reovim_upcall_l4e_t_buf_init_chartab(*(*h.windows()).current_buf(), true);
    crate::message::reovim_msg_grid_validate(h.messages());
    ptr::null()
});
option_cb!(reovim_did_set_eventignore, (args:*mut OptionSet) -> *const u8, h, {
    if crate::options::retired::check_ei(option_text(args)) == 0 { h.invalid_argument() } else { ptr::null() }
});
option_cb!(reovim_did_set_filetype_or_syntax, (args:*mut OptionSet) -> *const u8, h, {
    let value = option_text(args);
    if !parse::is_valid_option_name(bytes(value), b".-_") { return h.invalid_argument(); }
    (*args).value_changed = bytes((*args).old.string.data) != bytes(value);
    (*args).value_checked = true;
    ptr::null()
});
option_cb!(reovim_did_set_optexpr, (args:*mut OptionSet) -> *const u8, h, {
    let variable = (*args).variable.cast::<*mut u8>();
    let name = crate::upcalls_l4_eval::reovim_upcall_l4e_e_user_get_scriptlocal_funcname(*variable);
    if !name.is_null() {
        free_option(h, *variable);
        *variable = name;
    }
    ptr::null()
});
option_cb!(reovim_did_set_foldexpr, (args:*mut OptionSet) -> *const u8, h, {
    let window = (*args).window;
    reovim_did_set_optexpr(args);
    if crate::upcalls_l2::reovim_upcall_l2_fold_method_expr(window) { crate::upcalls_l2::reovim_upcall_l2_fold_update_all(window); }
    ptr::null()
});
option_cb!(reovim_did_set_foldignore, (args:*mut OptionSet) -> *const u8, h, {
    if crate::upcalls_l2::reovim_upcall_l2_fold_method_indent((*args).window) { crate::upcalls_l2::reovim_upcall_l2_fold_update_all((*args).window); }
    ptr::null()
});
option_cb!(reovim_did_set_foldmarker, (args:*mut OptionSet) -> *const u8, h, {
    let text = option_text(args);
    let comma = crate::text_unicode::reovim_text_strchr(text, i32::from(b','));
    if comma.is_null() { return COMMA_ERROR; }
    if comma == text || *comma.add(1) == 0 { return h.invalid_argument(); }
    if crate::upcalls_l2::reovim_upcall_l2_fold_method_marker((*args).window) { crate::upcalls_l2::reovim_upcall_l2_fold_update_all((*args).window); }
    ptr::null()
});
option_cb!(reovim_did_set_foldmethod, (args:*mut OptionSet) -> *const u8, h, {
    let error = reovim_did_set_str_generic(args);
    if !error.is_null() { return error; }
    let window = (*args).window;
    crate::upcalls_l2::reovim_upcall_l2_fold_update_all(window);
    if crate::upcalls_l2::reovim_upcall_l2_fold_method_diff(window) { crate::upcalls_l2::reovim_upcall_l2_fold_new_level(); }
    ptr::null()
});
option_cb!(reovim_did_set_helplang, (_args:*mut OptionSet) -> *const u8, h, {
    let value = bytes(*HELP_LANGUAGE);
    for (index, item) in value.chunks(3).enumerate() {
        let last = index * 3 + 3 >= value.len();
        if item.len() == 1 || (item.len() == 3 && (item[2] != b',' || last)) { return h.invalid_argument(); }
    }
    ptr::null()
});
option_cb!(reovim_did_set_highlight, (args:*mut OptionSet) -> *const u8, h, {
    if bytes(option_text(args)) != bytes(h.highlight_initial()) { h.unsupported_option() } else { ptr::null() }
});
option_cb!(reovim_did_set_inccommand, (args:*mut OptionSet) -> *const u8, h, {
    if *h.preview_active() { h.invalid_argument() } else { reovim_did_set_str_generic(args) }
});
option_cb!(reovim_did_set_isopt, (args:*mut OptionSet) -> *const u8, h, {
    if crate::upcalls_l4_eval::reovim_upcall_l4e_t_buf_init_chartab((*args).buffer, true) == 0 {
        (*args).restore_chartab = true;
        h.invalid_argument()
    } else { ptr::null() }
});
option_cb!(reovim_did_set_iskeyword, (args:*mut OptionSet) -> *const u8, h, {
    if (*args).variable == KEYWORD_GLOBAL.cast() {
        if crate::upcalls_l4_eval::reovim_upcall_l4e_t_parse_isopt(option_text(args), ptr::null_mut(), true) == 0 { return h.invalid_argument(); }
        ptr::null()
    } else { reovim_did_set_isopt(args) }
});
option_cb!(reovim_did_set_keymodel, (args:*mut OptionSet) -> *const u8, h, {
    let error = reovim_did_set_str_generic(args);
    if !error.is_null() { return error; }
    let value = bytes(*KEYMODEL);
    *KEYMODEL_STOP = value.contains(&b'o');
    *h.keymodel_start() = value.contains(&b'a');
    ptr::null()
});
option_cb!(reovim_did_set_lispoptions, (args:*mut OptionSet) -> *const u8, h, {
    let value = bytes(option_text(args));
    if !value.is_empty() && value != b"expr:0" && value != b"expr:1" { h.invalid_argument() } else { ptr::null() }
});
option_cb!(reovim_did_set_matchpairs, (args:*mut OptionSet) -> *const u8, h, {
    let mut value = option_text(args);
    while *value != 0 {
        if (*value).is_ascii() && *value.add(1) == b':' && *value.add(2) != 0
            && (*value.add(2)).is_ascii() && matches!(*value.add(3), 0 | b',') {
            if *value.add(3) == 0 { break; }
            value = value.add(4);
            continue;
        }
        let mut separator = -1;
        let mut following = -1;
        value = value.add(h.cluster_length(value) as usize);
        if *value != 0 { separator = *value as i32; value = value.add(1); }
        if *value != 0 {
            following = h.character(value);
            value = value.add(h.cluster_length(value) as usize);
        }
        if separator != b':' as i32 || following == -1 || (*value != 0 && *value != b',') { return h.invalid_argument(); }
        if *value == 0 { break; }
        value = value.add(1);
    }
    ptr::null()
});
option_cb!(reovim_did_set_messagesopt, (_args:*mut OptionSet) -> *const u8, h, {
    if crate::message::reovim_messagesopt_changed(h.messages()) == 0 { h.invalid_argument() } else { ptr::null() }
});
option_cb!(reovim_did_set_mkspellmem, (_args:*mut OptionSet) -> *const u8, h, {
    if crate::upcalls_l3::reovim_upcall_l3_spell_check_msm() == 0 { h.invalid_argument() } else { ptr::null() }
});
option_cb!(reovim_did_set_selection, (args:*mut OptionSet) -> *const u8, h, {
    let error = reovim_did_set_str_generic(args);
    if !error.is_null() { return error; }
    if *VISUAL_ACTIVE { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(20); }
    ptr::null()
});
option_cb!(reovim_did_set_shellpipe_redir, (args:*mut OptionSet) -> *const u8, h, {
    let mut seen = false;
    let mut text = (*args).new.string.data;
    if *text != 0 && *text != b'%' {
        text = crate::text_unicode::reovim_text_strchr(text, i32::from(b'%'));
        if text.is_null() { return ptr::null(); }
    }
    while *text != 0 {
        if *text != b'%' { text = text.add(1); continue; }
        match *text.add(1) {
            b'%' => { text = text.add(2); }
            b's' if !seen => { seen = true; text = text.add(2); }
            _ => return h.percent_error(),
        }
    }
    ptr::null()
});
option_cb!(reovim_did_set_showbreak, (args:*mut OptionSet) -> *const u8, h, {
    let mut text = option_text(args);
    while *text != 0 {
        if crate::options::retired::ptr2cells(text) != 1 { return SHOWBREAK_ERROR; }
        text = text.add(h.cluster_length(text) as usize);
    }
    ptr::null()
});
option_cb!(reovim_did_set_showcmdloc, (args:*mut OptionSet) -> *const u8, h, {
    let error = reovim_did_set_str_generic(args);
    if error.is_null() { crate::upcalls_l6_screen::reovim_upcall_l6s_comp_col(); }
    error
});
option_cb!(reovim_did_set_signcolumn, (args:*mut OptionSet) -> *const u8, h, {
    let window = (*args).window;
    let variable = (*args).variable.cast::<*mut u8>();
    let old = (*args).old.string.data;
    if reovim_check_signcolumn(*variable, if variable == WindowRef::from_raw_unchecked(window).field(win::SIGN_OPTION) { window } else { ptr::null_mut() }, h) == 0 { return h.invalid_argument(); }
    if (*old == b'n' && *old.add(1) == b'u') || WindowRef::from_raw_unchecked(window).read(win::MIN_SIGN_WIDTH) == -2 {
        *WindowRef::from_raw_unchecked(window).field(win::NRWIDTH_LINES) = 0;
    }
    ptr::null()
});
option_cb!(reovim_did_set_spellsuggest, (_args:*mut OptionSet) -> *const u8, h, {
    if crate::upcalls_l3::reovim_upcall_l3_spell_check_sps() == 0 { h.invalid_argument() } else { ptr::null() }
});
option_cb!(reovim_did_set_verbosefile, (_args:*mut OptionSet) -> *const u8, h, {
    crate::message::reovim_verbose_stop(h.messages());
    if **VERBOSE_FILE != 0 && crate::message::reovim_verbose_open(h.messages()) == 0 { h.invalid_argument() } else { ptr::null() }
});
option_cb!(reovim_did_set_wildmode, (_args:*mut OptionSet) -> *const u8, h, {
    if crate::upcalls_l4_eval::reovim_upcall_l4e_check_opt_wim() == 0 { h.invalid_argument() } else { ptr::null() }
});

export!(reovim_skip_to_option_part, (value:*const u8) -> *mut u8, _h, {
    let mut value = value;
    if *value == b',' { value = value.add(1); }
    while *value == b' ' { value = value.add(1); }
    value.cast_mut()
});
export!(reovim_copy_option_part, (option:*mut *mut u8, buffer:*mut u8, capacity:usize, separators:*mut u8) -> usize, h, {
    let value = *option;
    let (length, consumed) = parse::copy_option_part_bytes(
        bytes(value),
        bytes(separators),
        core::slice::from_raw_parts_mut(buffer, capacity),
    );
    *option = reovim_skip_to_option_part(value.add(consumed), h);
    length
});
export!(reovim_valid_name, (value:*const u8, allowed:*const u8) -> bool, _h, {
    parse::is_valid_option_name(bytes(value), bytes(allowed))
});
export!(reovim_fill_culopt_flags, (value:*mut u8, window:*mut c_void) -> i32, _h, {
    let win = WindowRef::from_raw_unchecked(window);
    let value = if value.is_null() { win.read(win::CURSORLINE_OPTION) } else { value };
    let Some(flags) = parse::parse_culopt_flags(bytes(value)) else { return 0; };
    win.write(win::CURSORLINE_FLAGS, flags);
    1
});
export!(reovim_magic_isset, () -> bool, h, {
    match *h.magic_override() { 1 => true, 2 => false, _ => *MAGIC != 0 }
});
option_safe!(reovim_can_bs, (kind:i32) -> bool, h, {
    if kind == b's' as i32 && crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_type(*(*h.windows()).current_buf(), 4) { return false; }
    if **BACKSPACE == b'2' { return kind != b'p' as i32; }
    kind != 0 && (0..=255).contains(&kind) && bytes(*BACKSPACE).contains(&(kind as u8))
});
export!(reovim_get_fileformat, (buffer:*const c_void) -> i32, h, {
    let buffer = buffer.cast_mut();
    let value = *BufferRef::from_raw_unchecked(buffer).read(buf::FORMAT);
    if BufferRef::from_raw_unchecked(buffer).read(buf::BINARY) != 0 || value == b'u' { 0 }
    else if value == b'm' { 2 } else { 1 }
});
export!(reovim_get_fileformat_force, (buffer:*const c_void, command:*const c_void) -> i32, h, {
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
option_safe!(reovim_default_fileformat, () -> i32, h, {
    match **h.fileformats() { b'm' => 2, b'd' => 1, _ => 0 }
});
option_safe!(reovim_set_fileformat, (style:i32, flags:i32) -> (), h, {
    let name = match style { 0 => c"unix".as_ptr(), 1 => c"dos".as_ptr(), 2 => c"mac".as_ptr(), _ => ptr::null() };
    if !name.is_null() {
        let s = name.cast::<u8>();
        let value = OptionValue { kind: 2, data: OptionData { string: OptionString { data: s.cast_mut(), size: bytes(s).len() } } };
        reovim_set_option_direct(FILEFORMAT_INDEX, value, flags, 0, h);
    }
    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_status_later(*(*h.windows()).current_buf());
    *h.tabline_redraw() = true;
    *NEED_TITLE = true;
});
export!(reovim_get_scrolloff_value, (window:*mut c_void) -> i64, h, {
    let buffer = WindowRef::from_raw_unchecked(window).read(win::BUFFER);
    if *h.state() & 0x80 != 0 && !BufferRef::from_raw_unchecked(buffer).read(buf::TERMINAL).is_null() { return 0; }
    let local = WindowRef::from_raw_unchecked(window).read(win::SCROLLOFF);
    if local < 0 { *h.global_scrolloff() } else { local }
});
export!(reovim_get_showbreak_value, (window:*mut c_void) -> *mut u8, h, {
    let value = WindowRef::from_raw_unchecked(window).read(win::SHOWBREAK);
    if value.is_null() || *value == 0 { return *SHOWBREAK; }
    // Short-circuit at the first mismatch or NUL; never scan a long prefix.
    if *value == b'N' && *value.add(1) == b'O' && *value.add(2) == b'N'
        && *value.add(3) == b'E' && *value.add(4) == 0 { h.empty() } else { value }
});
option_cb!(reovim_did_set_completeitemalign, (_args:*mut OptionSet) -> *const u8, h, {
    let mut value = *ITEMALIGN;
    let mut flags = 0;
    let mut seen = [false; 3];
    let mut count = 0;
    while *value != 0 {
        let mut part = [0u8;10];
        reovim_copy_option_part(&mut value, part.as_mut_ptr(), part.len(), c",".as_ptr().cast_mut().cast(), h);
        if count >= 3 { return h.invalid_argument(); }
        let kind = match bytes(part.as_ptr()) { b"abbr" => 0, b"kind" => 1, b"menu" => 2, _ => return h.invalid_argument() };
        if seen[kind] { return h.invalid_argument(); }
        flags = flags * 10 + kind as u32;
        seen[kind] = true;
        count += 1;
    }
    if flags == 0 || count != 3 { return h.invalid_argument(); }
    *ITEMALIGN_FLAGS = flags;
    ptr::null()
});
option_cb!(reovim_did_set_backupcopy, (args:*mut OptionSet) -> *const u8, h, {
    let buffer = (*args).buffer;
    let local = (*args).flags & 2 != 0;
    let (value, output) = if local { (BufferRef::from_raw_unchecked(buffer).read(buf::BACKUPCOPY),BufferRef::from_raw_unchecked(buffer).field(buf::BACKUP_FLAGS)) }
        else { (*BACKUPCOPY,BACKUP_FLAGS) };
    if !local && (*args).flags & 1 == 0 { *BufferRef::from_raw_unchecked(buffer).field(buf::BACKUP_FLAGS) = 0; }
    if local && *value == 0 { *output = 0; }
    else {
        if string_flags(value,BACKUP_VALUES,output,true) == 0 { return h.invalid_argument(); }
        if (*output & 7).count_ones() != 1 {
            string_flags((*args).old.string.data,BACKUP_VALUES,output,true);
            return h.invalid_argument();
        }
    }
    ptr::null()
});
option_cb!(reovim_did_set_tagcase, (args:*mut OptionSet) -> *const u8, h, {
    let local = (*args).flags & 2 != 0;
    let (value,output) = if local { (load::<*mut u8>((*args).buffer,BUFFER_TAGCASE),field::<u32>((*args).buffer,BUFFER_TAG_FLAGS)) }
        else { (*TAGCASE,TAG_FLAGS) };
    if local && *value == 0 { *output = 0; }
    else if string_flags(value,TAG_VALUES,output,false) == 0 { return h.invalid_argument(); }
    ptr::null()
});
option_cb!(reovim_did_set_sessionoptions, (args:*mut OptionSet) -> *const u8, h, {
    let error = reovim_did_set_str_generic(args);
    if !error.is_null() { return error; }
    if *SESSION_FLAGS & 0x1800 == 0x1800 {
        string_flags((*args).old.string.data,SESSION_VALUES,SESSION_FLAGS,true);
        return h.invalid_argument();
    }
    ptr::null()
});
option_cb!(reovim_did_set_spelloptions, (args:*mut OptionSet) -> *const u8, h, {
    let value = (*args).new.string.data;
    let flags = (*args).flags;
    if flags & 2 == 0 && string_flags(value,SPELL_VALUES,SPELL_FLAGS,true) == 0 { return h.invalid_argument(); }
    if flags & 1 == 0 {
        let block = load::<*mut c_void>((*args).window,crate::value::window::WIN_SYNTAX);
        if string_flags(value,SPELL_VALUES,field(block,SYNTAX_SPELL_FLAGS),true) == 0 { return h.invalid_argument(); }
    }
    ptr::null()
});
unsafe fn set_variable_tabstops(
    args: *mut OptionSet,
    h: &OptionHost,
    offset: usize,
    fold: bool,
) -> *const u8 {
    unsafe {
        let value = option_text(args);
        let slot = field::<*mut i32>((*args).buffer, offset);
        if *value == 0 || (*value == b'0' && *value.add(1) == 0) {
            crate::allocation::xfree((*slot).cast());
            *slot = ptr::null_mut();
            return ptr::null();
        }
        if !parse::validate_variable_tabstops(bytes(value)) {
            return h.invalid_argument();
        }
        let old = *slot;
        if !crate::upcalls_l3::reovim_upcall_l3_tabstop_set(value, slot) {
            return h.invalid_argument();
        }
        crate::allocation::xfree(old.cast());
        if fold && crate::upcalls_l2::reovim_upcall_l2_fold_method_indent((*args).window) {
            crate::upcalls_l2::reovim_upcall_l2_fold_update_all((*args).window);
        }
        ptr::null()
    }
}
option_cb!(reovim_did_set_varsofttabstop, (args:*mut OptionSet) -> *const u8, h, {
    set_variable_tabstops(args,h,BUFFER_SOFT_TABSTOPS,false)
});
option_cb!(reovim_did_set_vartabstop, (args:*mut OptionSet) -> *const u8, h, {
    set_variable_tabstops(args,h,BUFFER_TABSTOPS,true)
});
export!(reovim_did_set_titleiconstring, (args:*mut OptionSet, flag:i32) -> *const u8, h, {
    let value = option_text(args);
    if bytes(value).contains(&b'%') && reovim_check_stl_option(value,h).is_null() { *TITLE_SYNTAX |= flag; }
    else { *TITLE_SYNTAX &= !flag; }
    lifecycle::reovim_did_set_title();
    ptr::null()
});
export!(reovim_get_encoded_char_adv, (pointer:*mut *const u8) -> u32, h, {
    let text = *pointer;
    if *text == b'\\' && matches!(*text.add(1),b'x'|b'u'|b'U') {
        let count = match *text.add(1) { b'x'=>1,b'u'=>2,_=>4 };
        let mut number = 0i64;
        for _ in 0..count {
            *pointer = (*pointer).add(2);
            let value = crate::text::reovim_text_hexbyte(*pointer);
            if value < 0 { return 0; }
            number = number * 256 + value as i64;
        }
        *pointer = (*pointer).add(2);
        if h.char_cells(number as i32)>1 { 0 } else { crate::upcalls_l6_grid::reovim_upcall_l6g_schar_from_char(number as i32) }
    } else {
        let length = h.cluster_length(text);
        let mut first = 0;
        let glyph = crate::value::mbyte::retired::utfc_ptr2schar(text,&mut first);
        *pointer = (*pointer).add(length as usize);
        if (length==1 && first>127) || h.char_cells(first)>1 { 0 } else { glyph }
    }
});

// OptionValue moved to reovim_base::options_consts.
unsafe fn duplicate_option_text(_h: &OptionHost, text: &[u8]) -> *mut u8 {
    unsafe {
        let value = crate::allocation::xmalloc(text.len() + 1).cast::<u8>();
        ptr::copy_nonoverlapping(text.as_ptr(), value, text.len());
        *value.add(text.len()) = 0;
        value
    }
}
export!(reovim_optval_free, (value:OptionValue) -> (), h, {
    if value.kind==2 && value.data.string.data!=h.empty() {
        crate::allocation::xfree(value.data.string.data.cast());
    }
});
export!(reovim_optval_copy, (value:OptionValue) -> OptionValue, h, {
    if value.kind!=2 { return value; }
    let text=value.data.string;
    if text.data.is_null() {
        OptionValue{kind:2,data:OptionData{string:OptionString{data:ptr::null_mut(),size:0}}}
    } else {
        let source=core::slice::from_raw_parts(text.data,text.size);
        OptionValue{kind:2,data:OptionData{string:OptionString{data:duplicate_option_text(h,source),size:text.size}}}
    }
});
/// # Safety
/// String values borrow `size` readable bytes, as in the native `optval_equal` contract.
pub(crate) unsafe fn reovim_optval_equal(
    left: OptionValue,
    right: OptionValue,
    _host: *const OptionHost,
) -> bool {
    unsafe {
        if left.kind != right.kind {
            return false;
        }
        match left.kind {
            -1 => true,
            0 => left.data.boolean == right.data.boolean,
            1 => left.data.number == right.data.number,
            2 => {
                let a = left.data.string;
                let b = right.data.string;
                if a.size != b.size {
                    return false;
                }
                if a.data == b.data {
                    return true;
                }
                if a.size >= 256 {
                    // Avoid native dispatch for a mismatch or NUL at the first byte.
                    let first = *a.data;
                    if first != *b.data {
                        return false;
                    }
                    if first == 0 {
                        return true;
                    }
                    // Preserve first-NUL equality within the declared storage bound.
                    return strncmp(a.data.cast(), b.data.cast(), a.size) == 0;
                }
                let mut index = 0;
                if a.size >= 32 {
                    // String storage covers the declared size. Compare bounded words, but
                    // retain strncmp's first-NUL termination even if the suffix differs.
                    while a.size - index >= 8 {
                        let x = a.data.add(index).cast::<u64>().read_unaligned();
                        let y = b.data.add(index).cast::<u64>().read_unaligned();
                        if x != y {
                            break;
                        }
                        if x.wrapping_sub(0x0101_0101_0101_0101) & !x & 0x8080_8080_8080_8080 != 0 {
                            return true;
                        }
                        index += 8;
                    }
                }
                while index < a.size {
                    let x = *a.data.add(index);
                    let y = *b.data.add(index);
                    if x != y {
                        return false;
                    }
                    if x == 0 {
                        return true;
                    }
                    index += 1;
                }
                true
            }
            _ => core::hint::unreachable_unchecked(),
        }
    }
}
export!(reovim_optval_from_varp, (index:i32,variable:*mut c_void) -> OptionValue, h, {
    if variable==field(*(*h.windows()).current_buf(),BUFFER_CHANGED) {
        return OptionValue{kind:0,data:OptionData{boolean:i32::from(h.buffer_is_changed())}};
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
export!(reovim_set_option_varp, (index:i32,variable:*mut c_void,value:OptionValue,free_old:bool) -> (), h, {
    debug_assert_eq!(load::<i32>(lifecycle::reovim_get_option(index),OPTION_TYPE),value.kind);
    if free_old { reovim_optval_free(reovim_optval_from_varp(index,variable,h),h); }
    match value.kind {
        0=>*variable.cast::<i32>()=value.data.boolean,
        1=>*variable.cast::<i64>()=value.data.number,
        2=>*variable.cast::<*mut u8>()=value.data.string.data,
        _=>std::process::abort(),
    }
});
export!(reovim_optval_to_cstr, (value:OptionValue) -> *mut u8, h, {
    match value.kind {
        -1=>duplicate_option_text(h,b""),
        0=>duplicate_option_text(h,if value.data.boolean!=0 {b"true"}else{b"false"}),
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
export!(reovim_optval_as_object, (value:OptionValue) -> crate::script::api_object::ApiObject, _h, {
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
export!(reovim_object_as_optval, (value:crate::script::api_object::ApiObject,error:*mut bool) -> OptionValue, _h, {
    match value.kind {
        0=>OptionValue{kind:-1,data:OptionData{number:0}},
        1=>OptionValue{kind:0,data:OptionData{boolean:i32::from(value.data.boolean)}},
        2=>OptionValue{kind:1,data:OptionData{number:value.data.integer}},
        4=>OptionValue{kind:2,data:OptionData{string:OptionString{data:value.data.string.data,size:value.data.string.size}}},
        _=>{*error=true;OptionValue{kind:-1,data:OptionData{number:0}}},
    }
});
option_safe!(reovim_option_has_scope, (index:i32,scope:i32) -> bool, h, {
    debug_assert!((0..3).contains(&scope));
    load::<u8>(lifecycle::reovim_get_option(index),OPTION_SCOPES)&(1u8<<scope)!=0
});

option_cb!(reovim_did_set_binary, (args:*mut OptionSet) -> *const u8, h, {
    reovim_set_options_bin((*args).old.boolean,load((*args).buffer,crate::options::BUFFER_BINARY),(*args).flags);
    lifecycle::reovim_redraw_titles();
    ptr::null()
});
option_cb!(reovim_did_set_buflisted, (args:*mut OptionSet) -> *const u8, h, {
    let listed=load::<i32>((*args).buffer,BUFFER_LISTED);
    if (*args).old.boolean!=listed {
        crate::autocmd::dispatch::reovim_autocmd_apply(if listed!=0 { 0 } else { 2 }, ptr::null_mut(), ptr::null_mut(), true, (*args).buffer, &raw const reovim_autocmd_dispatch_host);
    }
    ptr::null()
});
option_cb!(reovim_did_set_diff, (args:*mut OptionSet) -> *const u8, h, {
    let window=(*args).window;
    crate::options::retired::diff_buf_adjust(window);
    if crate::upcalls_l2::reovim_upcall_l2_fold_method_diff(window) { crate::upcalls_l2::reovim_upcall_l2_fold_update_all(window); }
    ptr::null()
});
option_cb!(reovim_did_set_equalalways, (args:*mut OptionSet) -> *const u8, h, {
    if *EQUALALWAYS!=0 && (*args).old.boolean==0 { crate::value::window::reovim_win_equal((*args).window, false, 0, h.windows()); }
    ptr::null()
});
option_cb!(reovim_did_set_foldnestmax, (args:*mut OptionSet) -> *const u8, h, {
    let window=(*args).window;
    if crate::upcalls_l2::reovim_upcall_l2_fold_method_syntax(window) || crate::upcalls_l2::reovim_upcall_l2_fold_method_indent(window) { crate::upcalls_l2::reovim_upcall_l2_fold_update_all(window); }
    ptr::null()
});
option_cb!(reovim_did_set_helpheight, (_args:*mut OptionSet) -> *const u8, h, {
    let w=&*h.windows();
    if *w.first_win()!= *w.last_win() && BufferRef::from_raw_unchecked(*w.current_buf()).read(buf::HELP)
        && (WindowRef::from_raw_unchecked(*w.current_win()).read(win::HEIGHT) as i64)<*HELP_HEIGHT { crate::value::window::reovim_win_setheight_win(*HELP_HEIGHT as i32, *w.current_win(), h.windows()); }
    ptr::null()
});
option_cb!(reovim_did_set_ignorecase, (_args:*mut OptionSet) -> *const u8, h, {
    if *HIGHLIGHT_SEARCH!=0 { h.all_redraw(35); }
    ptr::null()
});
option_cb!(reovim_did_set_iminsert, (_args:*mut OptionSet) -> *const u8, h, {
    crate::upcalls_l6_screen::reovim_upcall_l6s_showmode();
    crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_curbuf();
    ptr::null()
});
option_cb!(reovim_did_set_modified, (args:*mut OptionSet) -> *const u8, h, {
    let buffer=(*args).buffer;
    if (*args).new.boolean==0 { crate::upcalls_l2_storage::reovim_upcall_l2s_change_save_format(buffer); }
    lifecycle::reovim_redraw_titles();
    *BufferRef::from_raw_unchecked(buffer).field(buf::MODIFIED_WAS_SET)=(*args).new.boolean!=0;
    ptr::null()
});
option_cb!(reovim_did_set_number_relativenumber, (args:*mut OptionSet) -> *const u8, h, {
    let window=(*args).window;
    if *WindowRef::from_raw_unchecked(window).read(win::STATUSCOLUMN)!=0 { *WindowRef::from_raw_unchecked(window).field(win::NRWIDTH_LINES)=0; }
    reovim_check_signcolumn(ptr::null_mut(),window,h);
    ptr::null()
});
option_cb!(reovim_did_set_numberwidth, (args:*mut OptionSet) -> *const u8, h, {
    *field::<i32>((*args).window,WINDOW_NRWIDTH_LINES)=0;
    ptr::null()
});
option_cb!(reovim_did_set_previewwindow, (args:*mut OptionSet) -> *const u8, h, {
    let window=(*args).window;
    if WindowRef::from_raw_unchecked(window).read(win::PREVIEW)==0 { return ptr::null(); }
    let w=&*h.windows();
    let mut other = *w.first_win();
    while !other.is_null() {
        if WindowRef::from_raw_unchecked(other).read(win::PREVIEW)!=0 && other!=window {
            *WindowRef::from_raw_unchecked(window).field(win::PREVIEW)=0;
            return h.preview_window_error();
        }
        other=WindowRef::from_raw_unchecked(other).read(win::NEXT);
    }
    ptr::null()
});
option_cb!(reovim_did_set_pumblend, (_args:*mut OptionSet) -> *const u8, h, {
    crate::upcalls_l2::reovim_upcall_l2_hl_invalidate_blends();
    if crate::upcalls_l6_grid::reovim_upcall_l6g_pum_drawn() { crate::options::retired::pum_redraw(); }
    ptr::null()
});
option_cb!(reovim_did_set_readonly, (args:*mut OptionSet) -> *const u8, h, {
    let buffer=(*args).buffer;
    let readonly=BufferRef::from_raw_unchecked(buffer).read(buf::READONLY)!=0;
    if !readonly && (*args).flags&2==0 { *READONLY_MODE=false; }
    if readonly { *BufferRef::from_raw_unchecked(buffer).field(buf::WARNED)=false; }
    lifecycle::reovim_redraw_titles();
    ptr::null()
});
option_cb!(reovim_did_set_scrollback, (args:*mut OptionSet) -> *const u8, h, {
    let terminal=load::<*mut c_void>((*args).buffer,BUFFER_TERMINAL);
    if !terminal.is_null() && (*args).new.number<(*args).old.number { crate::options::retired::on_scrollback_option_changed(terminal); }
    ptr::null()
});
option_cb!(reovim_did_set_scrollbind, (args:*mut OptionSet) -> *const u8, h, {
    let window=(*args).window;
    if WindowRef::from_raw_unchecked(window).read(win::SCROLLBIND)==0 { return ptr::null(); }
    crate::upcalls_l5_input::reovim_upcall_l5i_nm_do_check_scrollbind(false);
    *WindowRef::from_raw_unchecked(window).field(win::SCROLLBIND_POS)=crate::upcalls_l5_input::reovim_upcall_l5i_nm_get_vtopline(window);
    ptr::null()
});
option_cb!(reovim_did_set_shiftwidth_tabstop, (args:*mut OptionSet) -> *const u8, h, {
    let window=(*args).window;
    let buffer=(*args).buffer;
    if crate::upcalls_l2::reovim_upcall_l2_fold_method_indent(window) { crate::upcalls_l2::reovim_upcall_l2_fold_update_all(window); }
    if (*args).variable==BufferRef::from_raw_unchecked(buffer).field(buf::SHIFTWIDTH).cast() || BufferRef::from_raw_unchecked(buffer).read(buf::SHIFTWIDTH)==0 { crate::upcalls_l5_edit::reovim_upcall_l5e_ci_parse_cino(buffer); }
    ptr::null()
});
option_cb!(reovim_did_set_smoothscroll, (args:*mut OptionSet) -> *const u8, h, {
    let win = WindowRef::from_raw_unchecked((*args).window);
    if win.read(win::SMOOTHSCROLL)==0 { win.write(win::SKIPCOL, 0); }
    ptr::null()
});
option_cb!(reovim_did_set_spell, (args:*mut OptionSet) -> *const u8, h, {
    let win = WindowRef::from_raw_unchecked((*args).window);
    if win.read(win::SPELL)!=0 { crate::upcalls_l3::reovim_upcall_l3_spell_option_language(win.as_ptr()) } else { ptr::null() }
});
option_cb!(reovim_did_set_swapfile, (args:*mut OptionSet) -> *const u8, h, {
    if load::<i32>((*args).buffer,BUFFER_SWAPFILE)!=0 && *UPDATE_COUNT!=0 { crate::upcalls_l2_storage::reovim_upcall_l2s_storage_open_file((*args).buffer); }
    else { crate::upcalls_l2_storage::reovim_upcall_l2s_mf_close_file((*args).buffer,true); }
    ptr::null()
});
option_cb!(reovim_did_set_textwidth, (_args:*mut OptionSet) -> *const u8, h, {
    let w=&*h.windows();
    let mut tab = *w.first_tab();
    while !tab.is_null() {
        let mut window=if tab== *w.current_tab() { *w.first_win() } else { load(tab,crate::value::window::TAB_FIRST) };
        while !window.is_null() {
            let _ = crate::value::window::reovim_check_colorcolumn(core::ptr::null(), window, h.windows());
            window=WindowRef::from_raw_unchecked(window).read(win::NEXT);
        }
        tab=load(tab,crate::value::window::TAB_NEXT);
    }
    ptr::null()
});
option_cb!(reovim_did_set_titlelen, (args:*mut OptionSet) -> *const u8, h, {
    if *STARTUP!=2 && (*args).old.number!= *TITLE_LENGTH { *NEED_TITLE=true; }
    ptr::null()
});
export!(reovim_did_set_global_undolevels, (value:i64,old:i64) -> *const u8, h, {
    *UNDO_LEVELS=old;
    h.undo_sync(true);
    *UNDO_LEVELS=value;
    ptr::null()
});
export!(reovim_did_set_buflocal_undolevels, (buffer:*mut c_void,value:i64,old:i64) -> *const u8, h, {
    *BufferRef::from_raw_unchecked(buffer).field(buf::UNDOLEVELS)=old;
    h.undo_sync(true);
    *BufferRef::from_raw_unchecked(buffer).field(buf::UNDOLEVELS)=value;
    ptr::null()
});
option_cb!(reovim_did_set_undolevels, (args:*mut OptionSet) -> *const u8, h, {
    let variable=(*args).variable;
    if variable==UNDO_LEVELS.cast() { reovim_did_set_global_undolevels((*args).new.number,(*args).old.number,h); }
    else if variable==field((*args).buffer,BUFFER_UNDOLEVELS) { reovim_did_set_buflocal_undolevels((*args).buffer,(*args).new.number,(*args).old.number,h); }
    ptr::null()
});
option_cb!(reovim_did_set_updatecount, (args:*mut OptionSet) -> *const u8, h, {
    if *UPDATE_COUNT!=0 && (*args).old.number==0 { crate::upcalls_l2_storage::reovim_upcall_l2s_storage_all(0, false); }
    ptr::null()
});
option_cb!(reovim_did_set_wildchar, (args:*mut OptionSet) -> *const u8, h, {
    let character = *(*args).variable.cast::<i64>();
    if matches!(character,3|10|13) || character==KEY_ENTER as i64 { h.invalid_argument() } else { ptr::null() }
});
option_cb!(reovim_did_set_winblend, (args:*mut OptionSet) -> *const u8, h, {
    if (*args).new.number!=(*args).old.number {
        let window=(*args).window;
        *WindowRef::from_raw_unchecked(window).field(win::BLEND)=WindowRef::from_raw_unchecked(window).read(win::BLEND).clamp(0,100);
        *WindowRef::from_raw_unchecked(window).field(win::HIGHLIGHT_UPDATE)=1;
        lifecycle::reovim_check_blending(window);
    }
    ptr::null()
});
option_cb!(reovim_did_set_window, (_args:*mut OptionSet) -> *const u8, h, {
    if *WINDOW_LINES<1 || *WINDOW_LINES>= *SCREEN_ROWS as i64 { *WINDOW_LINES = *SCREEN_ROWS as i64-1; }
    ptr::null()
});
option_cb!(reovim_did_set_winheight, (_args:*mut OptionSet) -> *const u8, h, {
    let w=&*h.windows();
    if *w.first_win()!= *w.last_win() && (WindowRef::from_raw_unchecked(*w.current_win()).read(win::HEIGHT) as i64)<*DESIRED_HEIGHT { crate::value::window::reovim_win_setheight_win(*DESIRED_HEIGHT as i32, *w.current_win(), h.windows()); }
    ptr::null()
});
option_cb!(reovim_did_set_winwidth, (_args:*mut OptionSet) -> *const u8, h, {
    let w=&*h.windows();
    if *w.first_win()!= *w.last_win() && (WindowRef::from_raw_unchecked(*w.current_win()).read(win::WIDTH) as i64)<*DESIRED_WIDTH { crate::value::window::reovim_win_setwidth_win(*DESIRED_WIDTH as i32, *w.current_win(), h.windows()); }
    ptr::null()
});
option_cb!(reovim_did_set_wrap, (args:*mut OptionSet) -> *const u8, h, {
    let window=(*args).window;
    if WindowRef::from_raw_unchecked(window).read(win::WRAP)!=0 { *WindowRef::from_raw_unchecked(window).field(win::LEFTCOL)=0; }
    else { *WindowRef::from_raw_unchecked(window).field(win::SKIPCOL)=0; }
    ptr::null()
});

option_cb!(reovim_did_set_mousescroll, (_args:*mut OptionSet) -> *const u8, h, {
    let mut vertical = -1;
    let mut horizontal = -1;
    for part in bytes(*MOUSE_SCROLL).split(|&character|character==b',') {
        if part.len()<=4 { return h.invalid_argument(); }
        let output=if part.starts_with(b"ver:") { &mut vertical }
            else if part.starts_with(b"hor:") { &mut horizontal } else { return h.invalid_argument(); };
        if *output!= -1 { return h.invalid_argument(); }
        if part[4..].iter().any(|character|!character.is_ascii_digit()) { return c"E5080: Digit expected".as_ptr().cast(); }
        let mut number=0i32;
        for &character in &part[4..] {
            let Some(next)=number.checked_mul(10).and_then(|value|value.checked_add((character-b'0')as i32)) else { return h.invalid_argument(); };
            number=next;
        }
        *output=number as i64;
    }
    *MOUSE_VERTICAL=if vertical== -1 {3}else{vertical};
    *MOUSE_HORIZONTAL=if horizontal== -1 {6}else{horizontal};
    ptr::null()
});
option_cb!(reovim_did_set_complete, (args:*mut OptionSet) -> *const u8, h, {
    let mut value=option_text(args);
    let mut before=0;
    while *value!=0 {
        let mut part=[0u8;512];
        let mut length=0;
        let mut escape=false;
        while *value!=0 && (*value!=b',' || escape) && length<part.len()-1 {
            if *value==b'\\' && *value.add(1)==b',' { escape=true;value=value.add(1); }
            else { escape=false;part[length] = *value;length+=1; }
            value=value.add(1);
        }
        if part[0]==0 || !b".wbuksid]tUfFo".contains(&part[0]) {
            return reovim_illegal_char((*args).error,(*args).error_capacity,part[0] as i32,h);
        }
        if !b"ksF".contains(&part[0]) && part[1]!=0 && part[1]!=b'^' { before=part[0]; }
        else if let Some(caret)=part[..length].iter().position(|&character|character==b'^') {
            part[caret]=0;
            if caret+1==length || part[caret+1..length].iter().any(|character|!character.is_ascii_digit()) { before=b'^'; }
        }
        if before!=0 {
            return if (*args).error.is_null() { ptr::null() }
                else { reovim_illegal_char_after_chr((*args).error,(*args).error_capacity,before as i32,h) };
        }
        while matches!(*value,b','|b' ') { value=value.add(1); }
    }
    if crate::upcalls_l5_input::reovim_upcall_l5i_compl_set_cpt_callbacks((args).cast())==0 {
        return reovim_illegal_char_after_chr((*args).error,(*args).error_capacity,b'F' as i32,h);
    }
    ptr::null()
});
option_cb!(reovim_did_set_shada, (args:*mut OptionSet) -> *const u8, h, {
    let mut value = *SHADA;
    while *value!=0 {
        if !b"!\"%'/:<@cfhnrs".contains(&*value) {
            return reovim_illegal_char((*args).error,(*args).error_capacity,*value as i32,h);
        }
        match *value {
            b'n'=>break,
            b'r'=>{value=value.add(1);while *value!=0 && *value!=b',' {value=value.add(1);}},
            b'%'=>{value=value.add(1);while (*value).is_ascii_digit() {value=value.add(1);}},
            b'!'|b'h'|b'c'=>value=value.add(1),
            _=>{
                value=value.add(1);
                while (*value).is_ascii_digit() {value=value.add(1);}
                if !(*value.sub(1)).is_ascii_digit() {
                    if (*args).error.is_null() {return h.empty();}
                    snprintf((*args).error, (*args).error_capacity, crate::options::retired::translate(c"E526: Missing number after <%s>".as_ptr().cast()), h.completion_translate_byte(*value.sub(1) as i32));
                    return (*args).error;
                }
            }
        }
        if *value==b',' {value=value.add(1);}
        else if *value!=0 {return if (*args).error.is_null(){h.empty()}else{c"E527: Missing comma".as_ptr().cast()};}
    }
    if **SHADA!=0 && crate::options::retired::get_shada_parameter(b'\'' as i32)<0 { return c"E528: Must specify a ' value".as_ptr().cast(); }
    ptr::null()
});
option_safe!(reovim_check_chars_options, () -> *const u8, h, {
    let w=&*h.windows();
    if !reovim_set_chars_option(*w.current_win(),*LISTCHARS,1,false,ptr::null_mut(),0,h).is_null() {return LISTCHARS_CONFLICT;}
    if !reovim_set_chars_option(*w.current_win(),*FILLCHARS,0,false,ptr::null_mut(),0,h).is_null() {return FILLCHARS_CONFLICT;}
    let mut tab = *w.first_tab();
    while !tab.is_null() {
        let mut window=if tab== *w.current_tab(){*w.first_win()}else{load(tab,crate::value::window::TAB_FIRST)};
        while !window.is_null() {
            if !reovim_set_chars_option(window,WindowRef::from_raw_unchecked(window).read(win::LISTCHARS).cast_const(),1,true,ptr::null_mut(),0,h).is_null(){return LISTCHARS_CONFLICT;}
            if !reovim_set_chars_option(window,WindowRef::from_raw_unchecked(window).read(win::FILLCHARS).cast_const(),0,true,ptr::null_mut(),0,h).is_null(){return FILLCHARS_CONFLICT;}
            window=WindowRef::from_raw_unchecked(window).read(win::NEXT);
        }
        tab=load(tab,crate::value::window::TAB_NEXT);
    }
    ptr::null()
});
option_cb!(reovim_did_set_ambiwidth, (args:*mut OptionSet) -> *const u8, h, {
    let error=reovim_did_set_str_generic(args);
    if !error.is_null(){return error;}
    reovim_check_chars_options()
});
option_cb!(reovim_did_set_emoji, (_args:*mut OptionSet) -> *const u8, h, {
    if reovim_check_str_opt(AMBIWIDTH_INDEX,ptr::null_mut(),h)==0{return h.invalid_argument();}
    reovim_check_chars_options()
});
option_cb!(reovim_did_set_helpfile, (_args:*mut OptionSet) -> *const u8, h, {
    if *DIDSET_VIM { crate::options::retired::vim_unsetenv_ext(c"VIM".as_ptr().cast()); }
    if *DIDSET_RUNTIME { crate::options::retired::vim_unsetenv_ext(c"VIMRUNTIME".as_ptr().cast()); }
    ptr::null()
});
option_cb!(reovim_did_set_fileformat, (args:*mut OptionSet) -> *const u8, h, {
    let buffer=(*args).buffer;
    let old=(*args).old.string.data;
    if BufferRef::from_raw_unchecked(buffer).read(buf::MODIFIABLE)==0 && (*args).flags&1==0 {return h.modifiable_error();}
    let error=reovim_did_set_str_generic(args);
    if !error.is_null(){return error;}
    lifecycle::reovim_redraw_titles();
    crate::upcalls_l2_storage::reovim_upcall_l2s_storage_set_flags(buffer);
    if reovim_get_fileformat(buffer,h)==2 || *old==b'm'{crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_later(buffer,40);}
    ptr::null()
});
option_cb!(reovim_did_set_guicursor, (_args:*mut OptionSet) -> *const u8, h, {
    let error=crate::upcalls_l5_cursor::reovim_upcall_l5c_parse_shape_opt(2);
    if !error.is_null(){return error;}
    if *VISUAL_ACTIVE {
        let window = *(*h.windows()).current_win();
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_winline(window,load(window,(*h.windows()).win_cursor()));
    }
    ptr::null()
});
option_cb!(reovim_did_set_spellfile, (args:*mut OptionSet) -> *const u8, h, {
    if !crate::upcalls_l3::reovim_upcall_l3_spell_valid_file(option_text(args)){h.invalid_argument()}else{crate::upcalls_l3::reovim_upcall_l3_spell_option()}
});
option_cb!(reovim_did_set_spelllang, (args:*mut OptionSet) -> *const u8, h, {
    if !crate::upcalls_l3::reovim_upcall_l3_spell_valid_language(option_text(args)){h.invalid_argument()}else{crate::upcalls_l3::reovim_upcall_l3_spell_option()}
});
option_cb!(reovim_did_set_virtualedit, (args:*mut OptionSet) -> *const u8, h, {
    let window=(*args).window;
    let local=(*args).flags&2!=0;
    let (value,flags)=if local {(WindowRef::from_raw_unchecked(window).read(win::VIRTUALEDIT),WindowRef::from_raw_unchecked(window).field(win::VIRTUAL_FLAGS))}
        else{(*VIRTUALEDIT,VIRTUAL_FLAGS)};
    if local && *value==0{*flags=0;}
    else {
        if string_flags(value,VIRTUAL_VALUES,flags,true)==0{return h.invalid_argument();}
        if bytes(value)!=bytes((*args).old.string.data){
            (*h.windows()).validate_virtual_column(window);
            crate::upcalls_l5_cursor::reovim_upcall_l5c_coladvance(window,WindowRef::from_raw_unchecked(window).read(win::VIRTUAL_COLUMN));
        }
    }
    ptr::null()
});

// CharEntry, ListChars, FillChars moved to reovim_base::options_consts.

export!(reovim_set_chars_option, (window:*mut c_void, value:*const u8, what:i32, apply:bool, error:*mut u8, capacity:usize) -> *const u8, h, {
    let list = what == 1;
    let (table, count, local_offset, global) = if list {
        (LIST_CHAR_TABLE, LIST_CHAR_TABLE_COUNT, WINDOW_LISTCHARS, LISTCHARS)
    } else {
        (FILL_CHAR_TABLE, FILL_CHAR_TABLE_COUNT, WINDOW_FILLCHARS, FILLCHARS)
    };
    let value = if *load::<*const u8>(window, local_offset) == 0 { *global } else { value };
    let mut last_multi = [ptr::null(); 2];
    let mut lengths = [0usize; 2];
    for round in 0..=usize::from(apply) {
        let mut has_tab = false;
        let mut has_leadtab = false;
        if round != 0 {
            for index in 0..count {
                let entry = &*table.add(index);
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
            for index in 0..count {
                let entry = &*table.add(index);
                let name = core::slice::from_raw_parts(entry.name.data, entry.name.size);
                if !bounded_string_equal(position, name.as_ptr(), name.len()) || *position.add(name.len()) != b':' { continue; }
                let mut next = position.add(name.len() + 1);
                let multi = if list && name == b"multispace" { Some(0) }
                    else if list && name == b"leadmultispace" { Some(1) } else { None };
                if let Some(multi) = multi {
                    let mut length = 0;
                    while !matches!(*next, 0 | b',') {
                        let character = reovim_get_encoded_char_adv(&mut next, h);
                        if round == 0 && character == 0 {
                            return reovim_field_value_err(error, capacity, CHAR_WIDTH_ERROR, entry.name.data, h);
                        }
                        if round != 0 && position == last_multi[multi] {
                            let output = if multi == 0 { (*LIST_CHAR_STATE).multispace } else { (*LIST_CHAR_STATE).leadmultispace };
                            *output.add(length) = character;
                        }
                        length += 1;
                    }
                    if round == 0 {
                        if length == 0 { return reovim_field_value_err(error, capacity, CHAR_COUNT_ERROR, entry.name.data, h); }
                        lengths[multi] = length;
                        last_multi[multi] = position;
                    }
                } else {
                    if *next == 0 { return reovim_field_value_err(error, capacity, CHAR_COUNT_ERROR, entry.name.data, h); }
                    let first = reovim_get_encoded_char_adv(&mut next, h);
                    if first == 0 { return reovim_field_value_err(error, capacity, CHAR_WIDTH_ERROR, entry.name.data, h); }
                    let is_tab = entry.character == ptr::addr_of_mut!((*LIST_CHAR_STATE).tab2);
                    let is_leadtab = entry.character == ptr::addr_of_mut!((*LIST_CHAR_STATE).leadtab2);
                    let mut second = 0;
                    let mut third = 0;
                    if is_tab || is_leadtab {
                        if *next == 0 { return reovim_field_value_err(error, capacity, CHAR_COUNT_ERROR, entry.name.data, h); }
                        second = reovim_get_encoded_char_adv(&mut next, h);
                        if second == 0 { return reovim_field_value_err(error, capacity, CHAR_WIDTH_ERROR, entry.name.data, h); }
                        if !matches!(*next, 0 | b',') {
                            third = reovim_get_encoded_char_adv(&mut next, h);
                            if third == 0 { return reovim_field_value_err(error, capacity, CHAR_WIDTH_ERROR, entry.name.data, h); }
                        }
                        has_tab |= is_tab;
                        has_leadtab |= is_leadtab;
                    }
                    if !matches!(*next, 0 | b',') { return reovim_field_value_err(error, capacity, CHAR_COUNT_ERROR, entry.name.data, h); }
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
            if !matched { return h.invalid_argument(); }
            if *position == b',' { position = position.add(1); }
        }
        if list && has_leadtab && !has_tab { return h.leadtab_error(); }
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

export!(reovim_did_set_global_chars_option, (window:*mut c_void, value:*mut u8, what:i32, flags:i32, error:*mut u8, capacity:usize) -> *const u8, h, {
    let offset = if what == 1 { WINDOW_LISTCHARS } else { WINDOW_FILLCHARS };
    let local = field::<*mut u8>(window, offset);
    let result = reovim_set_chars_option(window, value, what, **local == 0 || flags & 1 == 0, error, capacity, h);
    if !result.is_null() { return result; }
    if flags & 1 == 0 { reovim_clear_string_option(local, h); }
    let w = &*h.windows();
    let mut tab = *w.first_tab();
    while !tab.is_null() {
        let mut window = if tab == *w.current_tab() { *w.first_win() } else { load(tab, crate::value::window::TAB_FIRST) };
        while !window.is_null() {
            let value: *mut u8 = load(window, offset);
            if *value == 0 { reovim_set_chars_option(window, value, what, true, error, capacity, h); }
            window = WindowRef::from_raw_unchecked(window).read(win::NEXT);
        }
        tab = load(tab, crate::value::window::TAB_NEXT);
    }
    h.all_redraw(40);
    ptr::null()
});

option_cb!(reovim_did_set_chars_option, (args:*mut OptionSet) -> *const u8, h, {
    let window = (*args).window;
    let variable = (*args).variable.cast::<*mut u8>();
    if variable == LISTCHARS || variable == FILLCHARS {
        reovim_did_set_global_chars_option(window, *variable, i32::from(variable == LISTCHARS), (*args).flags, (*args).error, (*args).error_capacity, h)
    } else if variable == WindowRef::from_raw_unchecked(window).field(win::LISTCHARS) || variable == WindowRef::from_raw_unchecked(window).field(win::FILLCHARS) {
        reovim_set_chars_option(window, *variable, i32::from(variable == WindowRef::from_raw_unchecked(window).field(win::LISTCHARS)), true, (*args).error, (*args).error_capacity, h)
    } else { ptr::null() }
});

export!(reovim_check_buf_options, (buffer:*mut c_void) -> (), h, {
    let buf_ref = BufferRef::from_raw_unchecked(buffer);
    for index in 0..BUFFER_STRINGS_BEFORE_CINO_COUNT {
        let value = buf_ref.raw_field::<*mut u8>(*BUFFER_STRINGS_BEFORE_CINO.add(index));
        if (*value).is_null() { *value = h.empty(); }
    }
    crate::upcalls_l5_edit::reovim_upcall_l5e_ci_parse_cino(buffer);
    for index in 0..BUFFER_STRINGS_AFTER_CINO_COUNT {
        let value = buf_ref.raw_field::<*mut u8>(*BUFFER_STRINGS_AFTER_CINO.add(index));
        if (*value).is_null() { *value = h.empty(); }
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

export!(reovim_find_dup_item, (original:*const u8, value:*const u8, length:usize, flags:u32) -> *const u8, _h, {
    if original.is_null() { return ptr::null(); }
    let mut position = original;
    let mut backslashes = 0;
    while *position != 0 {
        if (flags & OPTION_COMMA == 0 || position == original || (*position.sub(1) == b',' && backslashes & 1 == 0))
            && bounded_string_equal(position, value, length)
            && (flags & OPTION_COMMA == 0 || matches!(*position.add(length), 0 | b',')) { return position; }
        if (position.offset_from(original) > 1 && *position.sub(1) == b'\\' && *position.sub(2) != b',')
            || (position == original.add(1) && *position.sub(1) == b'\\') { backslashes += 1; }
        else { backslashes = 0; }
        position = position.add(1);
    }
    ptr::null()
});

unsafe fn bounded_string_equal(left: *const u8, right: *const u8, length: usize) -> bool {
    unsafe {
        if length == 0 {
            return true;
        }
        if *left != *right {
            return false;
        }
        if length >= 16 {
            return strncmp(left.cast(), right.cast(), length) == 0;
        }
        for index in 0..length {
            let byte = *left.add(index);
            if byte != *right.add(index) {
                return false;
            }
            if byte == 0 {
                break;
            }
        }
        true
    }
}
unsafe fn move_option_string(destination: *mut u8, source: *const u8) {
    unsafe {
        ptr::copy(source, destination, bytes(source).len() + 1);
    }
}

export!(reovim_stropt_copy_value, (original:*const u8, argument:*mut *mut u8, operation:i32, _flags:u32) -> *mut u8, h, {
    let mut source = *argument;
    let capacity = bytes(source).len() + 1 + if operation != 0 { bytes(original).len() + 1 } else { 0 };
    let result = crate::allocation::xmalloc(capacity).cast::<u8>();
    let mut destination = result;
    while !matches!(*source, 0 | b' ' | b'\t') {
        if *source == b'\\' && *source.add(1) != 0 { source = source.add(1); }
        let length = h.cluster_length(source).max(1) as usize;
        ptr::copy(source, destination, length);
        source = source.add(length);
        destination = destination.add(length);
    }
    *destination = 0;
    *argument = source;
    result
});

export!(reovim_option_expand, (index:i32, value:*const u8) -> *mut u8, h, {
    let option = lifecycle::reovim_get_option(index);
    let variable: *mut c_void = load(option, OPTION_VAR);
    let default = field::<OptionValue>(option, OPTION_DEFAULT);
    if load::<u32>(option, OPTION_FLAGS) & 1 == 0
        || (load::<bool>(option, OPTION_IMMUTABLE) && variable == ptr::addr_of_mut!((*default).data).cast()) { return ptr::null_mut(); }
    let value = if value.is_null() { *variable.cast::<*const u8>() } else { value };
    use crate::ffi::libc_ext::{strcmp, strnlen};
    if value.is_null() || strnlen(value.cast(), PATH_CAPACITY.saturating_add(1)) > PATH_CAPACITY {
        return ptr::null_mut();
    }
    let escape = variable == TAGS_GLOBAL.cast() || variable == PATH_GLOBAL.cast();
    let start = if variable == SPELL_SUGGEST_GLOBAL.cast() { c"file:".as_ptr().cast() } else { ptr::null() };
    crate::options::retired::expand_environment(value, h.name_buffer(), PATH_CAPACITY, escape, false, start);
    if strcmp(h.name_buffer(), value) == 0 { ptr::null_mut() } else { h.name_buffer() }
});

export!(reovim_stropt_expand_envvar, (index:i32, original:*const u8, value:*mut u8, operation:i32) -> *mut u8, h, {
    let expanded = reovim_option_expand(index, value, h);
    if expanded.is_null() { return value; }
    crate::allocation::xfree(value.cast());
    let mut capacity = (bytes(expanded).len() as u32).wrapping_add(1);
    if operation != 0 { capacity = capacity.wrapping_add(bytes(original).len() as u32).wrapping_add(1); }
    let result = crate::allocation::xmalloc(capacity as usize).cast::<u8>();
    move_option_string(result, expanded);
    result
});

export!(reovim_stropt_concat_with_comma, (original:*const u8, value:*mut u8, operation:i32, flags:u32) -> (), _h, {
    let comma = usize::from(flags & OPTION_COMMA != 0 && *original != 0 && *value != 0);
    let length;
    if operation == OP_ADD {
        let mut original_length = bytes(original).len();
        if comma != 0 && original_length > 1 && flags & OPTION_ONE_COMMA == OPTION_ONE_COMMA
            && *original.add(original_length - 1) == b',' && *original.add(original_length - 2) != b'\\' { original_length -= 1; }
        length = original_length;
        move_option_string(value.add(length + comma), value);
        ptr::copy(original, value, length);
    } else {
        length = bytes(value).len();
        move_option_string(value.add(length + comma), original);
    }
    if comma != 0 { *value.add(length) = b','; }
});

export!(reovim_stropt_remove_val, (original:*const u8, value:*mut u8, flags:u32, found:*const u8, length:i32) -> (), _h, {
    move_option_string(value, original);
    let mut found = found;
    let mut length = length as usize;
    if *found != 0 {
        if flags & OPTION_COMMA != 0 {
            if found == original { if *found.add(length) == b',' { length += 1; } }
            else { found = found.sub(1); length += 1; }
        }
        move_option_string(value.offset(found.offset_from(original)), found.add(length));
    }
});

export!(reovim_find_key_item, (source:*mut u8, key:*mut u8, key_length:isize, item_length:*mut isize) -> *mut u8, _h, {
    let mut position = source;
    while *position != 0 {
        let end = crate::text::reovim_text_find_nul(position, b',' as _);
        if bounded_string_equal(position, key, key_length as usize) {
            *item_length = end.offset_from(position);
            return position;
        }
        if *end == 0 { break; }
        position = end.add(1);
    }
    ptr::null_mut()
});

export!(reovim_remove_comma_item, (source:*const u8, item:*mut u8, length:isize) -> (), _h, {
    if *item.offset(length) == b',' { move_option_string(item, item.offset(length + 1)); }
    else if item.cast_const() > source && *item.sub(1) == b',' { move_option_string(item.sub(1), item.offset(length)); }
    else { *item = 0; }
});

export!(reovim_remove_key_item, (source:*mut u8, key:*mut u8, key_length:isize, skip:*const u8) -> (), h, {
    loop {
        let mut length = 0;
        let mut found = reovim_find_key_item(source, key, key_length, &mut length, h);
        if found.is_null() { break; }
        if found.cast_const() == skip {
            let mut next = found.offset(length);
            if *next == b',' { next = next.add(1); }
            found = reovim_find_key_item(next, key, key_length, &mut length, h);
            if found.is_null() { break; }
        }
        reovim_remove_comma_item(source, found, length, h);
    }
});

export!(reovim_append_item, (source:*mut u8, item:*mut u8, item_length:isize) -> (), _h, {
    let mut length = bytes(source).len();
    if length != 0 { *source.add(length) = b','; length += 1; }
    ptr::copy(item, source.add(length), item_length as usize);
    *source.add(length + item_length as usize) = 0;
});

export!(reovim_prepend_item, (source:*mut u8, item:*mut u8, item_length:isize) -> (), _h, {
    let length = bytes(source).len();
    let comma = usize::from(length != 0);
    ptr::copy(source, source.add(item_length as usize + comma), length + 1);
    ptr::copy(item, source, item_length as usize);
    if comma != 0 { *source.offset(item_length) = b','; }
});

export!(reovim_stropt_handle_keymatch, (original:*const u8, value:*mut u8, operation:i32, _flags:u32) -> bool, h, {
    if !bytes(value).iter().any(|&c| matches!(c, b':' | b',')) { return false; }
    let input = duplicate_option_text(h, bytes(value));
    move_option_string(value, original);
    let mut item = input;
    let mut remaining = bytes(input);
    loop {
        let separator = remaining.iter().position(|&c| c == b',');
        let length = separator.unwrap_or(remaining.len());
        if length != 0 {
            if let Some(colon) = remaining[..length].iter().position(|&c| c == b':') {
                let key_length = (colon + 1) as isize;
                if operation == OP_ADD || operation == OP_PREPEND {
                    let mut old_length = 0;
                    let found = reovim_find_key_item(value, item, key_length, &mut old_length, h);
                    if !found.is_null() && old_length == length as isize && bounded_string_equal(found, item, length) {
                        reovim_remove_key_item(value, item, key_length, found, h);
                    } else {
                        reovim_remove_key_item(value, item, key_length, ptr::null(), h);
                        if operation == OP_PREPEND { reovim_prepend_item(value, item, length as isize, h); }
                        else { reovim_append_item(value, item, length as isize, h); }
                    }
                } else if operation == OP_REMOVE { reovim_remove_key_item(value, item, key_length, ptr::null(), h); }
            } else if operation == OP_ADD || operation == OP_PREPEND {
                if reovim_find_dup_item(value, item, length, OPTION_COMMA, h).is_null() {
                    if operation == OP_PREPEND { reovim_prepend_item(value, item, length as isize, h); }
                    else { reovim_append_item(value, item, length as isize, h); }
                }
            } else if operation == OP_REMOVE {
                let found = reovim_find_dup_item(value, item, length, OPTION_COMMA, h).cast_mut();
                if !found.is_null() { reovim_remove_comma_item(value, found, length as isize, h); }
            }
        }
        let Some(separator) = separator else { break; };
        item = item.add(separator + 1);
        remaining = &remaining[separator + 1..];
    }
    crate::allocation::xfree(input.cast());
    true
});

export!(reovim_stropt_remove_dupflags, (value:*mut u8, flags:u32) -> (), _h, {
    if flags & OPTION_ONE_COMMA == 0 && bytes(value).is_ascii() {
        let length = bytes(value).len();
        let mut write = length;
        let mut seen = [0u64; 4];
        for read in (0..length).rev() {
            let flag = *value.add(read);
            let word = &mut seen[usize::from(flag / 64)];
            let mask = 1u64 << (flag % 64);
            if *word & mask == 0 {
                *word |= mask;
                write -= 1;
                *value.add(write) = flag;
            }
        }
        if write != 0 {
            ptr::copy(value.add(write), value, length - write + 1);
        }
        return;
    }
    // vim_strchr() takes a byte above 0x7f as a character, not as a byte.
    let skip = if flags & OPTION_ONE_COMMA != 0 { 2 } else { 1 };
    let mut position = value;
    while *position != 0 {
        if (skip == 1 || (*position != b',' && *position.add(1) == b','))
            && !crate::text_unicode::reovim_text_strchr(position.add(skip), i32::from(*position)).is_null() {
            move_option_string(position, position.add(skip));
        } else {
            position = position.add(1);
        }
    }
});

export!(reovim_stropt_get_newval, (_next:i32, index:i32, argument:*mut *mut u8, variable:*mut c_void, original:*const u8, operation:*mut i32, flags:u32) -> *mut u8, h, {
    let mut argument_value = (*argument).add(1);
    let mut op = *operation;
    let save = if variable == KEYWORD_PROGRAM.cast() && matches!(*argument_value, 0 | b' ') {
        let save = argument_value;
        argument_value = c":help".as_ptr().cast_mut().cast();
        save
    } else { ptr::null_mut() };
    let mut value = reovim_stropt_copy_value(original, &mut argument_value, op, flags, h);
    if op == 0 || flags & OPTION_COMMA != 0 { value = reovim_stropt_expand_envvar(index, original, value, op, h); }
    if !(flags & OPTION_COMMA != 0 && flags & OPTION_COLON != 0 && op != 0 && reovim_stropt_handle_keymatch(original, value, op, flags, h)) {
        let mut length = 0;
        let mut found = ptr::null();
        if op == OP_REMOVE || flags & OPTION_NO_DUP != 0 {
            length = bytes(value).len() as i32;
            found = reovim_find_dup_item(original, value, length as usize, flags, h);
            if (op == OP_ADD || op == OP_PREPEND) && !found.is_null() { op = 0; move_option_string(value, original); }
            if found.is_null() { found = original.add(bytes(original).len()); }
        }
        if op == OP_ADD || op == OP_PREPEND { reovim_stropt_concat_with_comma(original, value, op, flags, h); }
        else if op == OP_REMOVE { reovim_stropt_remove_val(original, value, flags, found, length, h); }
    }
    if flags & OPTION_FLAG_LIST != 0 { reovim_stropt_remove_dupflags(value, flags, h); }
    if !save.is_null() { argument_value = save; }
    *argument = argument_value;
    *operation = op;
    value
});

export!(reovim_get_op, (argument:*const u8) -> i32, _h, {
    if *argument != 0 && *argument.add(1) == b'=' {
        match *argument { b'+'=>OP_ADD, b'^'=>OP_PREPEND, b'-'=>OP_REMOVE, _=>0 }
    } else { 0 }
});
export!(reovim_get_option_prefix, (argument:*mut *mut u8) -> i32, _h, {
    let text = *argument;
    if *text == b'n' && *text.add(1) == b'o' { *argument = text.add(2); 0 }
    else if *text == b'i' && *text.add(1) == b'n' && *text.add(2) == b'v' { *argument = text.add(3); 2 }
    else { 1 }
});
export!(reovim_find_tty_option_end, (argument:*const u8) -> *const u8, _h, {
    let delimit = *argument == b'<';
    if !delimit && *argument != b't' { return ptr::null(); }
    if !delimit {
        if bounded_string_equal(argument, c"term".as_ptr().cast(), 5) { return argument.add(4); }
        if bounded_string_equal(argument, c"ttytype".as_ptr().cast(), 8) { return argument.add(7); }
    }
    let mut position = argument.add(usize::from(delimit));
    if *position == b't' && *position.add(1) == b'_' && *position.add(2) != 0 && *position.add(3) != 0 {
        position = position.add(4);
    } else if delimit {
        position = crate::text_unicode::reovim_text_strchr(position, i32::from(b'>'));
        if position.is_null() { return ptr::null(); }
    } else {
        return ptr::null();
    }
    if delimit {
        if *position != b'>' { return ptr::null(); }
        position = position.add(1);
    }
    position
});
export!(reovim_find_option_end, (argument:*const u8, index:*mut i32) -> *const u8, h, {
    let tty = reovim_find_tty_option_end(argument,h);
    if !tty.is_null() { *index = -1; return tty; }
    if !(*argument).is_ascii_alphabetic() { *index = -1; return ptr::null(); }
    let length = bytes(argument).iter().take_while(|c| c.is_ascii_alphabetic()).count();
    *index = crate::options::retired::find_option_len(argument,length);
    argument.add(length)
});

unsafe fn global_local_option(_h: &OptionHost, index: i32) -> bool {
    // SAFETY: Valid `index` selects a live entry in the static options table.
    unsafe {
        index != -1
            && !load::<u8>(lifecycle::reovim_get_option(index), OPTION_SCOPES).is_power_of_two()
    }
}
export!(reovim_get_option_unset_value, (index:i32) -> OptionValue, h, {
    debug_assert_ne!(index,-1);
    if global_local_option(h,index) {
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
    reovim_optval_from_varp(index,option_variable(h,index,1),h)
});
export!(reovim_is_option_local_value_unset, (index:i32) -> bool, h, {
    if !global_local_option(h,index) { return false; }
    let local = reovim_optval_from_varp(index,option_variable(h,index,2),h);
    reovim_optval_equal(local,reovim_get_option_unset_value(index,h),h)
});
option_safe!(reovim_get_option_default, (index:i32, flags:i32) -> OptionValue, h, {
    let option = lifecycle::reovim_get_option(index);
    if index == MODELINE_INDEX && { #[cfg(unix)] { getuid() } #[cfg(not(unix))] { 1u32 } } == 0 { return OptionValue{kind:0,data:OptionData{boolean:0}}; }
    if flags & 2 != 0 && global_local_option(h,index) { return reovim_get_option_unset_value(index,h); }
    let default = load::<OptionValue>(option,OPTION_DEFAULT);
    if default.kind == 2 && load::<u32>(option,OPTION_FLAGS) & 2 == 0 {
        let expanded = reovim_option_expand(index,default.data.string.data,h);
        if !expanded.is_null() { return OptionValue{kind:2,data:OptionData{string:OptionString{data:expanded,size:bytes(expanded).len()}}}; }
    }
    default
});

option_cb!(reovim_did_set_encoding, (args:*mut OptionSet) -> *const u8, h, {
    let buffer = (*args).buffer;
    let variable = (*args).variable.cast::<*mut u8>();
    let global = reovim_get_varp_scope_from(crate::options::retired::get_option((*args).index),1,buffer,ptr::null_mut(),h);
    if global == FILE_ENCODING.cast() {
        if BufferRef::from_raw_unchecked(buffer).read(buf::MODIFIABLE) == 0 && (*args).flags != 1 { return h.modifiable_error(); }
        if bytes(*variable).contains(&b',') { return h.invalid_argument(); }
        lifecycle::reovim_redraw_titles();
        crate::upcalls_l2_storage::reovim_upcall_l2s_storage_set_flags(buffer);
    }
    let canonical = crate::value::mbyte::reovim_enc_canonize(*variable, h.mbyte());
    crate::allocation::xfree((*variable).cast());
    *variable = canonical;
    if variable == ENCODING {
        if bytes(*ENCODING) != b"utf-8" { return h.unsupported_option(); }
        crate::upcalls_l3::reovim_upcall_l3_spell_reload();
    }
    ptr::null()
});

option_cb!(reovim_did_set_keymap, (args:*mut OptionSet) -> *const u8, h, {
    let buffer = (*args).buffer;
    let flags = (*args).flags;
    if !parse::is_valid_option_name(bytes(option_text(args)), b".-_") { return h.invalid_argument(); }
    let secure = *SECURE;
    *SECURE.cast_mut() = 0;
    let result = crate::upcalls_l5_input::reovim_upcall_l5i_dig_keymap_init();
    *SECURE.cast_mut() = secure;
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
        if flags & 2 == 0 { *h.insert_mode_global() = *insert; *h.search_mode_global() = *search; }
        crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_buf(buffer);
    }
    result
});

option_cb!(reovim_did_set_background, (args:*mut OptionSet) -> *const u8, h, {
    let result = reovim_did_set_str_generic(args);
    if !result.is_null() { return result; }
    if *(*args).old.string.data == **BACKGROUND { return ptr::null(); }
    let dark = **BACKGROUND == b'd';
    crate::upcalls_l2::reovim_upcall_l2_init_highlight(false,false);
    if dark != (**BACKGROUND == b'd') && !crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_var_value(c"g:colors_name".as_ptr().cast()).is_null() {
        crate::upcalls_l4_eval::reovim_upcall_l4e_p_do_unlet(c"g:colors_name".as_ptr().cast(),12,true);
        free_option(h,*BACKGROUND);
        *BACKGROUND = duplicate_option_text(h,if dark { b"dark" } else { b"light" });
        if (*BACKGROUND).is_null() { *BACKGROUND = h.empty(); }
        crate::upcalls_l2::reovim_upcall_l2_init_highlight(false,false);
    }
    let w = &*h.windows();
    let mut buffer = *w.first_buffer();
    while !buffer.is_null() {
        let terminal: *mut c_void = BufferRef::from_raw_unchecked(buffer).read(buf::TERMINAL);
        if !terminal.is_null() { crate::options::retired::terminal_notify_theme(terminal,dark); }
        buffer = BufferRef::from_raw_unchecked(buffer).read(buf::NEXT);
    }
    ptr::null()
});

option_cb!(reovim_did_set_winhighlight, (args:*mut OptionSet) -> *const u8, h, {
    let window = (*args).window;
    let target = if (*args).variable == WindowRef::from_raw_unchecked(window).field(win::HIGHLIGHT).cast() { window } else { ptr::null_mut() };
    if !reovim_parse_winhl_opt(option_text(args),target,h) { h.invalid_argument() } else { ptr::null() }
});

option_cb!(reovim_did_set_buftype, (args:*mut OptionSet) -> *const u8, h, {
    let buffer = (*args).buffer;
    let window = (*args).window;
    let value: *mut u8 = BufferRef::from_raw_unchecked(buffer).read(buf::TYPE);
    let terminal: *mut c_void = BufferRef::from_raw_unchecked(buffer).read(buf::TERMINAL);
    if terminal.is_null() != (*value != b't') || string_flags(value,BUFFER_TYPE_VALUES,ptr::null_mut(),false) != 1 { return h.invalid_argument(); }
    if *value == b'p' {
        let empty = OptionValue{kind:2,data:OptionData{string:OptionString{data:c"".as_ptr().cast_mut().cast(),size:0}}};
        reovim_set_option_direct(COMMENTS_INDEX,empty,2,crate::options::NO_SCRIPT_ID,h);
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
    if WindowRef::from_raw_unchecked(window).read(win::STATUS_HEIGHT) != 0 || crate::value::window::reovim_global_stl_height(h.windows()) != 0 {
        *WindowRef::from_raw_unchecked(window).field(win::REDR_STATUS) = true;
        crate::value::window::eval_retired::reovim_window_redraw_level(window,10);
    }
    *BufferRef::from_raw_unchecked(buffer).field(buf::HELP) = *BufferRef::from_raw_unchecked(buffer).read(buf::TYPE) == b'h';
    lifecycle::reovim_redraw_titles();
    ptr::null()
});

// OptionGetter moved to reovim_base::options_consts.
#[repr(C)]
pub struct OptionExpand {
    pub variable: *mut u8,
    pub index: i32,
    pub value: *mut u8,
    pub append: bool,
    pub include_original: bool,
    pub regex: *mut c_void,
    pub context: *mut c_void,
    pub set_argument: *mut u8,
}

export!(reovim_expand_set_opt_string, (args:*mut OptionExpand, values:*const *const u8, count:usize, matches_count:*mut i32, matches:*mut *mut *mut u8) -> i32, h, {
    let regex = (*args).regex;
    let include = (*args).include_original;
    let original = (*args).value;
    let output = crate::allocation::xmalloc((count+1)*size_of::<*mut u8>()).cast::<*mut u8>();
    *matches = output;
    let mut length = 0;
    if include && *original != 0 { *output.add(length) = duplicate_option_text(h,bytes(original)); length += 1; }
    let mut entry = values;
    while !(*entry).is_null() {
        let value = *entry;
        use crate::ffi::libc_ext::strcmp;
        if *value != 0 && !(include && *original != 0 && strcmp(value, original) == 0)
            && h.regex_execute(regex,value,0) != 0 {
            *output.add(length) = duplicate_option_text(h,bytes(value));
            length += 1;
        }
        entry = entry.add(1);
    }
    if length == 0 { crate::allocation::xfree(output.cast()); *matches = ptr::null_mut(); return 0; }
    *matches_count = length as i32;
    1
});
option_cb!(reovim_expand_set_opt_callback, (context:*mut c_void, index:i32) -> *mut u8, h, {
    if index == 0 {
        if (*COMPLETION_ORIGINAL).is_null() { c"".as_ptr().cast_mut().cast() } else { *COMPLETION_ORIGINAL }
    } else { (*COMPLETION_GETTER).unwrap()(context,index-1) }
});
export!(reovim_expand_set_opt_generic, (args:*mut OptionExpand, getter:OptionGetter, matches_count:*mut i32, matches:*mut *mut *mut u8) -> i32, h, {
    *COMPLETION_ORIGINAL = if (*args).include_original { (*args).value } else { ptr::null_mut() };
    *COMPLETION_GETTER = Some(getter);
    crate::upcalls_l4_eval::reovim_upcall_l4e_expand_generic(c"".as_ptr().cast(),(*args).context,(*args).regex.cast(),matches,matches_count,crate::options::retired::expand_set_opt_callback,false);
    *COMPLETION_ORIGINAL = ptr::null_mut();
    *COMPLETION_GETTER = None;
    1
});
export!(reovim_expand_set_opt_listflag, (args:*mut OptionExpand, flags:*mut u8, matches_count:*mut i32, matches:*mut *mut *mut u8) -> i32, h, {
    let original = (*args).value;
    let command = (*args).set_argument;
    let append = (*args).append;
    let include = (*args).include_original && *original != 0;
    let flags = bytes(flags);
    let command = bytes(command);
    let original_flags = if append || include { bytes(original) } else { &[] };
    let count = flags.len();
    let output = crate::allocation::xmalloc((count+1)*size_of::<*mut u8>()).cast::<*mut u8>();
    *matches = output;
    let mut length = 0;
    if include { *output.add(length) = duplicate_option_text(h,original_flags); length += 1; }
    for &flag in flags {
        if append && original_flags.contains(&flag) { continue; }
        if !command.contains(&flag) {
            if include && original_flags == [flag] { continue; }
            *output.add(length) = duplicate_option_text(h,&[flag]);
            length += 1;
        }
    }
    if length == 0 { crate::allocation::xfree(output.cast()); *matches = ptr::null_mut(); return 0; }
    *matches_count = length as i32;
    1
});
option_cb!(reovim_expand_set_chars_option, (args:*mut c_void, matches_count:*mut i32, matches:*mut *mut *mut u8) -> i32, h, {
    let args = args.cast::<OptionExpand>();
    let variable = (*args).variable.cast::<*mut u8>();
    let list = variable == LISTCHARS || variable == field::<*mut u8>(*(*h.windows()).current_win(),WINDOW_LISTCHARS);
    reovim_expand_set_opt_generic(args,if list { crate::options::retired::get_listchars_name } else { crate::options::retired::get_fillchars_name },matches_count,matches,h)
});
option_cb!(reovim_expand_set_diffopt, (args:*mut c_void, matches_count:*mut i32, matches:*mut *mut *mut u8) -> i32, h, {
    let args = args.cast::<OptionExpand>();
    let pattern = load::<*const u8>((*args).context,crate::options::EXPAND_PATTERN);
    let start = (*args).set_argument;
    if pattern > start.cast_const() && *pattern.sub(1) == b':' {
        let offset = pattern.offset_from(start);
        if offset >= 10 && core::slice::from_raw_parts(pattern.sub(10),10) == b"algorithm:" {
            return reovim_expand_set_opt_string(args,DIFF_ALGORITHM_VALUES,DIFF_ALGORITHM_VALUES_COUNT,matches_count,matches,h);
        }
        if offset >= 7 && core::slice::from_raw_parts(pattern.sub(7),7) == b"inline:" {
            return reovim_expand_set_opt_string(args,DIFF_INLINE_VALUES,DIFF_INLINE_VALUES_COUNT,matches_count,matches,h);
        }
        return 0;
    }
    strings::reovim_expand_set_str_generic(args.cast(),matches_count,matches)
});
option_cb!(reovim_get_eventignore_name, (context:*mut c_void, index:i32) -> *mut u8, h, {
    let subtract = *load::<*const u8>(context,crate::options::EXPAND_PATTERN) == b'-';
    if !subtract && index == 0 { return c"all".as_ptr().cast_mut().cast(); }
    let name = crate::autocmd::groups::reovim_autocmd_event_no_group(context,index-1+i32::from(subtract),*EXPAND_EIW,ptr::null());
    if name.is_null() { return ptr::null_mut(); }
    parse::format_event_name_into(core::slice::from_raw_parts_mut(h.io_buffer(),IO_CAPACITY),subtract,bytes(name));
    h.io_buffer()
});
export!(reovim_did_set_statustabline_rulerformat, (args:*mut OptionSet, ruler:bool, column:bool) -> *const u8, h, {
    let window = (*args).window;
    let variable = (*args).variable.cast::<*mut u8>();
    if ruler { *RULER_WIDTH = 0; }
    else if column { *WindowRef::from_raw_unchecked(window).field(win::NRWIDTH_LINES) = 0; }
    let mut result = ptr::null();
    let mut value = *variable;
    let statusline = (*args).index == STATUSLINE_INDEX;
    if statusline && ((*args).flags & 1 != 0 || (*args).flags & 2 == 0) && *value == 0 {
        crate::allocation::xfree((*variable).cast());
        let default = reovim_get_option_default((*args).index,(*args).flags);
        *variable = duplicate_option_text(h,bytes(default.data.string.data));
        value = *variable;
    }
    if statusline && !window.is_null() && WindowRef::from_raw_unchecked(window).read(win::FLOATING_WIN) {
        let win = WindowRef::from_raw_unchecked(window);
        crate::value::window::reovim_win_config_float(win.as_ptr(), win.field(win::CONFIG), h.windows());
    }
    if ruler && *value == b'%' {
        value = value.add(1);
        if *value == b'-' { value = value.add(1); }
        let width = h.digits_int(&mut value,true,0);
        if width != 0 && *value == b'(' {
            result = reovim_check_stl_option(*RULER_FORMAT,h);
            if result.is_null() { *RULER_WIDTH = width; }
            else if *(*variable).add(1) != b'!' { result = reovim_check_stl_option(*RULER_FORMAT,h); }
        } else if *(*variable).add(1) != b'!' { result = reovim_check_stl_option(*RULER_FORMAT,h); }
    } else if ruler || *value != b'%' || *value.add(1) != b'!' { result = reovim_check_stl_option(value,h); }
    if ruler && result.is_null() { crate::upcalls_l6_screen::reovim_upcall_l6s_comp_col(); }
    result
});
export!(reovim_parse_border_opt, (value:*mut u8) -> bool, h, {
    let mut config = core::mem::MaybeUninit::<crate::value::abi_types::Config>::uninit();
    crate::options::retired::init_window_config(config.as_mut_ptr().cast());
    let mut error = crate::script::api_object::ApiError{kind:-1,message:ptr::null_mut()};
    let result = crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_win_config_winborder(config.as_mut_ptr(),value,&mut error);
    h.clear_error(&mut error);
    result
});
option_cb!(reovim_did_set_winborder, (_args:*mut OptionSet) -> *const u8, h, {
    if reovim_parse_border_opt(*h.window_border(),h) { ptr::null() } else { h.invalid_argument() }
});
option_cb!(reovim_did_set_pumborder, (_args:*mut OptionSet) -> *const u8, h, {
    if reovim_parse_border_opt(*h.popup_border(),h) { ptr::null() } else { h.invalid_argument() }
});

#[repr(C)]
pub struct LocalOptionField {
    pub owner: u8,
    pub condition: u8,
    pub offset: usize,
}
unsafe fn option_index(_h: &OptionHost, option: *mut c_void) -> i32 {
    unsafe {
        (option
            .cast::<u8>()
            .offset_from(lifecycle::reovim_get_option(0).cast::<u8>())
            / OPTION_SIZE as isize) as i32
    }
}
pub unsafe fn option_variable(h: &OptionHost, index: i32, flags: i32) -> *mut c_void {
    unsafe {
        option_scope_variable(
            h,
            lifecycle::reovim_get_option(index),
            flags,
            *(*h.windows()).current_buf(),
            *(*h.windows()).current_win(),
            Some(index),
        )
    }
}
unsafe fn local_option_pointer(
    _h: &OptionHost,
    entry: &LocalOptionField,
    buffer: *mut c_void,
    window: *mut c_void,
) -> *mut c_void {
    unsafe {
        let object = match entry.owner {
            1 => buffer,
            2 => window,
            3 => WindowRef::from_raw_unchecked(window).read(win::SYNTAX),
            _ => return ptr::null_mut(),
        };
        field::<c_void>(object, entry.offset)
    }
}
unsafe fn option_single_scope(_h: &OptionHost, index: i32, scope: u8) -> bool {
    // SAFETY: Valid `index` selects a live entry in the static options table.
    unsafe {
        index != -1 && load::<u8>(lifecycle::reovim_get_option(index), OPTION_SCOPES) == 1 << scope
    }
}
// Indexed internal consumers retain their index; pointer ABI callers recover it lazily.
#[inline(always)]
unsafe fn option_effective_variable(
    h: &OptionHost,
    option: *mut c_void,
    buffer: *mut c_void,
    window: *mut c_void,
    known_index: Option<i32>,
) -> *mut c_void {
    unsafe {
        let global: *mut c_void = load(option, OPTION_VAR);
        let default = field::<OptionValue>(option, OPTION_DEFAULT);
        if (load::<bool>(option, OPTION_IMMUTABLE)
            && global == ptr::addr_of_mut!((*default).data).cast())
            || load::<u8>(option, OPTION_SCOPES) == 1
        {
            return global;
        }
        let index = known_index.unwrap_or_else(|| option_index(h, option));
        let entry = &*LOCAL_OPTION_FIELDS.add(index as usize);
        let local = local_option_pointer(h, entry, buffer, window);
        if local.is_null() {
            crate::message::reovim_iemsg(
                crate::options::retired::translate(c"E356: get_varp ERROR".as_ptr().cast()),
                h.messages(),
            );
            return BufferRef::from_raw_unchecked(buffer)
                .field(buf::WRAPMARGIN)
                .cast::<c_void>();
        }
        let set = match entry.condition {
            0 => true,
            1 => *local.cast::<*const u8>().read() != 0,
            2 => local.cast::<i32>().read() >= 0,
            3 => local.cast::<i64>().read() >= 0,
            4 => local.cast::<i64>().read() != -123456,
            _ => unreachable!(),
        };
        if set { local } else { global }
    }
}
#[inline(always)]
unsafe fn option_scope_variable(
    h: &OptionHost,
    option: *mut c_void,
    flags: i32,
    buffer: *mut c_void,
    window: *mut c_void,
    known_index: Option<i32>,
) -> *mut c_void {
    unsafe {
        let scopes = load::<u8>(option, OPTION_SCOPES);
        if flags & 1 != 0 && scopes != 1 {
            if scopes == 2 {
                return option_effective_variable(h, option, buffer, window, known_index)
                    .cast::<u8>()
                    .add(WINDOW_OPTIONS_SIZE)
                    .cast();
            }
            return load(option, OPTION_VAR);
        }
        if flags & 2 != 0 && !scopes.is_power_of_two() {
            let index = known_index.unwrap_or_else(|| option_index(h, option));
            let entry = &*FORCED_LOCAL_OPTION_FIELDS.add(index as usize);
            let local = local_option_pointer(h, entry, buffer, window);
            if local.is_null() {
                std::process::abort();
            }
            return local;
        }
        option_effective_variable(h, option, buffer, window, known_index)
    }
}
export!(reovim_get_varp_from, (option:*mut c_void, buffer:*mut c_void, window:*mut c_void) -> *mut c_void, h, {
    option_effective_variable(h,option,buffer,window,None)
});
export!(reovim_get_varp_scope_from, (option:*mut c_void, flags:i32, buffer:*mut c_void, window:*mut c_void) -> *mut c_void, h, {
    option_scope_variable(h,option,flags,buffer,window,None)
});
option_safe!(reovim_get_option_value, (index:i32, flags:i32) -> OptionValue, h, {
    if index == -1 { return OptionValue{kind:-1,data:OptionData{number:0}}; }
    let local = option_variable(h,index,flags);
    reovim_optval_copy(reovim_optval_from_varp(index,local,h),h)
});

export!(reovim_check_options, () -> (), h, {
    for index in 0..OPTION_COUNT {
        let option = lifecycle::reovim_get_option(index as i32);
        if load::<i32>(option,OPTION_TYPE) == 2 && !load::<*mut c_void>(option,OPTION_VAR).is_null() {
            let value = reovim_get_varp_from(option,*(*h.windows()).current_buf(),*(*h.windows()).current_win(),h).cast::<*mut u8>();
            if (*value).is_null() { *value = h.empty(); }
        }
    }
});
export!(reovim_validate_opt_idx, (window:*mut c_void, index:i32, option_flags:i32, flags:u32, prefix:i32, error:*mut *const u8) -> i32, h, {
    if load::<i32>(lifecycle::reovim_get_option(index),OPTION_TYPE) != 0 && prefix != 1 { *error = h.invalid_argument(); return 0; }
    let window_local = option_single_scope(h,index,1);
    if option_flags & 8 != 0 && !window_local { return 0; }
    if option_flags & 16 != 0 && window_local { return 0; }
    if option_flags & 4 != 0 {
        if flags & (1<<14) != 0 { *error = h.modeline_error(); return 0; }
        if flags & (1<<23) != 0 && *MODELINE_EXPRESSION == 0 { *error = h.modeline_expression_error(); return 0; }
        if WindowRef::from_raw_unchecked(window).read(win::DIFF) != 0 && (index == crate::options::FOLDMETHOD_INDEX || index == WRAP_INDEX) { return 0; }
    }
    if *SANDBOX != 0 && flags & (1<<14) != 0 { *error = h.sandbox_error(); return 0; }
    1
});
export!(reovim_check_redraw_for, (buffer:*mut c_void, window:*mut c_void, flags:u32) -> (), h, {
    let all = flags & ((1<<8)|(1<<9)) == ((1<<8)|(1<<9));
    let w = &*h.windows();
    if flags & (1<<7) != 0 || all { w.status_redraw_all(); }
    if flags & (1<<6) != 0 || all { *w.redraw_tabline() = true; }
    if flags & ((1<<8)|(1<<9)) != 0 || all {
        if flags & (1<<22) != 0 { crate::value::window::eval_retired::reovim_window_redraw_level(window,40); }
        else { crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(window); }
    }
    if flags & (1<<9) != 0 { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_later(buffer,40); }
    if all { h.all_redraw(40); }
});
export!(reovim_insecure_flag, (window:*mut c_void, index:i32, flags:i32) -> *mut u32, h, {
    let table = if flags & 2 != 0 { debug_assert!(!window.is_null()); INSECURE_LOCAL_FIELDS } else { INSECURE_GLOBAL_FIELDS };
    let entry = &*table.add(index as usize);
    if entry.owner == 0 { return field::<u32>(lifecycle::reovim_get_option(index),OPTION_FLAGS); }
    let buffer = if entry.owner == 1 { WindowRef::from_raw_unchecked(window).read(win::BUFFER) } else { ptr::null_mut() };
    local_option_pointer(h,entry,buffer,window).cast()
});
export!(reovim_didset_window_options, (window:*mut c_void, valid_cursor:bool) -> (), h, {
    if WindowRef::from_raw_unchecked(window).read(win::WRAP) != 0 { *WindowRef::from_raw_unchecked(window).field(win::LEFTCOL) = 0; }
    else { *WindowRef::from_raw_unchecked(window).field(win::SKIPCOL) = 0; }
    let _ = crate::value::window::reovim_check_colorcolumn(core::ptr::null(), window, h.windows());
    crate::upcalls_l5_edit::reovim_upcall_l5e_i_briopt_check(ptr::null_mut(),window);
    reovim_fill_culopt_flags(ptr::null_mut(),window,h);
    reovim_set_chars_option(window,WindowRef::from_raw_unchecked(window).read(win::FILLCHARS).cast_const(),0,true,ptr::null_mut(),0,h);
    reovim_set_chars_option(window,WindowRef::from_raw_unchecked(window).read(win::LISTCHARS).cast_const(),1,true,ptr::null_mut(),0,h);
    reovim_parse_winhl_opt(ptr::null(),window,h);
    lifecycle::reovim_check_blending(window);
    crate::value::window::reovim_set_winbar_win(window,false,valid_cursor,h.windows());
    reovim_check_signcolumn(ptr::null_mut(),window,h);
    *WindowRef::from_raw_unchecked(window).field(win::GRID_BLENDING) = WindowRef::from_raw_unchecked(window).read(win::BLEND) > 0;
});
export!(reovim_didset_options2, () -> (), h, {
    crate::upcalls_l2::reovim_upcall_l2_highlight_changed();
    let w = &*h.windows();
    reovim_set_chars_option(*w.current_win(),WindowRef::from_raw_unchecked(*w.current_win()).read(win::FILLCHARS).cast_const(),0,true,ptr::null_mut(),0,h);
    reovim_set_chars_option(*w.current_win(),WindowRef::from_raw_unchecked(*w.current_win()).read(win::LISTCHARS).cast_const(),1,true,ptr::null_mut(),0,h);
    crate::upcalls_l4_eval::reovim_upcall_l4e_check_opt_wim();
    let buffer = *w.current_buf();
    let soft = BufferRef::from_raw_unchecked(buffer).field(buf::SOFT_TABSTOPS);
    crate::allocation::xfree((*soft).cast());
    crate::upcalls_l3::reovim_upcall_l3_tabstop_set(BufferRef::from_raw_unchecked(buffer).read(buf::SOFT_TABSTOP_TEXT),soft);
    let buffer = *w.current_buf();
    let hard = BufferRef::from_raw_unchecked(buffer).field(buf::TABSTOPS);
    crate::allocation::xfree((*hard).cast());
    crate::upcalls_l3::reovim_upcall_l3_tabstop_set(BufferRef::from_raw_unchecked(buffer).read(buf::TABSTOP_TEXT),hard);
});

export!(reovim_parse_winhl_opt, (value:*const u8, window:*mut c_void) -> bool, h, {
    let position = if !value.is_null() { value }
        else if !window.is_null() { WindowRef::from_raw_unchecked(window).read(win::HIGHLIGHT) }
        else { h.empty().cast_const() };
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
        let group = if length != 0 { crate::upcalls_l2::reovim_upcall_l2_syn_check_group(highlight,length) } else { -1 };
        if group == 0 { return false; }
        let link = if colon != 0 { crate::upcalls_l2::reovim_upcall_l2_syn_check_group(remaining.as_ptr(),colon) } else { 0 };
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
export!(reovim_check_num_option_bounds, (index:i32, value:*mut i64, error:*mut u8, capacity:usize) -> *const u8, h, {
    let w = &*h.windows();
    let mut result = ptr::null();
    if index == LINES_INDEX {
        if *crate::value::window::FULL_SCREEN {
            let minimum = crate::value::window::reovim_min_rows_for_all_tabpages(h.windows());
            if *value < i64::from(minimum) {
                snprintf(error, capacity, crate::options::retired::translate(c"E593: Need at least %d lines".as_ptr().cast()), minimum);
                result = error;
                *value = i64::from(minimum);
            }
        }
        *value = (*value).min(i32::MAX as i64);
    } else if index == COLUMNS_INDEX {
        if *value < MIN_COLUMNS as i64 && *crate::value::window::FULL_SCREEN {
            snprintf(error, capacity, crate::options::retired::translate(c"E594: Need at least %d columns".as_ptr().cast()), MIN_COLUMNS);
            result = error;
            *value = MIN_COLUMNS as i64;
        }
        *value = (*value).min(i32::MAX as i64);
    } else if index == PUMBLEND_INDEX {
        *value = (*value).clamp(0,100);
    } else if index == SCROLLJUMP_INDEX {
        if (*value < -100 || *value >= *SCREEN_ROWS as i64) && *crate::value::window::FULL_SCREEN { result = h.scroll_error(); *value = 1; }
    } else if index == SCROLL_INDEX {
        let height = WindowRef::from_raw_unchecked(*w.current_win()).read(win::VIEW_HEIGHT) as i64;
        if (*value <= 0 || (*value > height && height > 0)) && *crate::value::window::FULL_SCREEN {
            if *value != 0 { result = h.scroll_error(); }
            *value = crate::value::window::control::default_scroll(&*h.windows(), *w.current_win());
        }
    }
    result
});
export!(reovim_validate_num_option, (index:i32, value:*mut i64, error:*mut u8, capacity:usize) -> *const u8, h, {
    let number = *value;
    if !(i32::MIN as i64..=i32::MAX as i64).contains(&number) { return h.invalid_argument(); }
    let rule = &*NUMBER_RULES.add(index as usize);
    match rule.kind {
        1=>{ if number < rule.minimum { return h.positive_error(); }
            if number > rule.maximum { return h.invalid_argument(); } },
        2=>{ if number < rule.minimum || number > rule.maximum { return h.invalid_argument(); } },
        3=>return h.invalid_argument(),
        4=>*value = rule.minimum,
        5=>{ if number == 0 { *value = 3; } else if number != 3 { return h.invalid_argument(); } },
        6=>{ if number < 0 && *crate::value::window::FULL_SCREEN { return h.positive_error(); } },
        7=>{ if number < rule.minimum { return h.quickfix_min_error(); }
            if number > rule.maximum { return h.quickfix_max_error(); } },
        8=>{ if number < 1 { return h.positive_error(); }
            if *MIN_HEIGHT > number { return h.height_error(); } },
        9=>{ if number < 0 { return h.positive_error(); }
            if number > *DESIRED_HEIGHT { return h.height_error(); } },
        10=>{ if number < 1 { return h.positive_error(); }
            if *MIN_WIDTH > number { return h.width_error(); } },
        11=>{ if number < 0 { return h.positive_error(); }
            if number > *DESIRED_WIDTH { return h.width_error(); } },
        _=>{},
    }
    reovim_check_num_option_bounds(index,value,error,capacity,h)
});

export!(reovim_find_key_len, (argument:*const u8, length:usize, has_left:bool) -> i32, h, {
    if length >= 4 && *argument == b't' && *argument.add(1) == b'_' {
        if !has_left || *argument.add(4) == b'>' { -(*argument.add(2) as i32 + ((*argument.add(3) as i32)<<8)) } else { 0 }
    } else if has_left {
        let mut source = argument.sub(1);
        let mut modifiers = 0;
        let key = crate::keycodes::reovim_find_special_key(&mut source,length+1,&mut modifiers,0x0b,ptr::null_mut(),h.keys());
        if modifiers != 0 { 0 } else { key }
    } else { 0 }
});
export!(reovim_string_to_key, (argument:*mut u8) -> i32, h, {
    if *argument == b'<' && *argument.add(1) != 0 { return reovim_find_key_len(argument.add(1),bytes(argument).len(),true,h); }
    if *argument == b'^' && *argument.add(1) != 0 {
        let key = ((*argument.add(1)).to_ascii_uppercase() ^ 0x40) as i32;
        return if key == 0 { ZERO_KEY } else { key };
    }
    *argument as i32
});
export!(reovim_get_option_newval, (index:i32, flags:i32, prefix:i32, argument:*mut *mut u8, next:i32, operation:i32, option_flags:u32, variable:*mut c_void, _error:*mut u8, _capacity:usize, error_message:*mut *const u8) -> OptionValue, h, {
    debug_assert!(!variable.is_null());
    let option = lifecycle::reovim_get_option(index);
    let previous = reovim_optval_from_varp(index,if global_local_option(h,index) && flags & 2 != 0 {
        reovim_get_varp_from(option,*(*h.windows()).current_buf(),*(*h.windows()).current_win(),h)
    } else { variable },h);
    let nil = OptionValue{kind:-1,data:OptionData{number:0}};
    if next == b'&' as i32 { return reovim_optval_copy(reovim_get_option_default(index,1),h); }
    if next == b'<' as i32 {
        if global_local_option(h,index) && flags & 2 == 0 { reovim_set_option_value(index,reovim_get_option_unset_value(index,h),2,h); }
        return reovim_get_option_value(index,1);
    }
    match previous.kind {
        -1=>std::process::abort(),
        0=>{
            let boolean = if next == b'!' as i32 {
                match previous.data.boolean { -1=>-1,0=>1,1=>0,_=>unreachable!() }
            } else if prefix == 2 { variable.cast::<i32>().read() ^ 1 }
            else { i32::from(prefix != 0) };
            OptionValue{kind:0,data:OptionData{boolean}}
        },
        1=>{
            let source = (*argument).add(1);
            let old = previous.data.number;
            let mut number = 0;
            if (variable == h.wild_character().cast() || variable == h.wild_character_mapping().cast())
                && (*source == b'<' || *source == b'^' || (*source != 0 && matches!(*source.add(1),0|b' '|b'\t') && !(*source).is_ascii_digit())) {
                number = reovim_string_to_key(source,h) as i64;
                if number == 0 { *error_message = h.invalid_argument(); return nil; }
            } else if *source == b'-' || (*source).is_ascii_digit() {
                let mut length = 0;
                crate::text::reovim_text_str2nr(source,ptr::null_mut(),&mut length,15,&mut number,ptr::null_mut(),0,true,ptr::null_mut());
                if length == 0 || !matches!(*source.add(length as usize),0|b' '|b'\t') { *error_message = h.number_required_error(); return nil; }
            } else { *error_message = h.number_required_error(); return nil; }
            number = match operation { OP_ADD=>old.wrapping_add(number), OP_PREPEND=>old.wrapping_mul(number), OP_REMOVE=>old.wrapping_sub(number), _=>number };
            OptionValue{kind:1,data:OptionData{number}}
        },
        2=>{
            let mut operation = operation;
            let text = reovim_stropt_get_newval(next,index,argument,variable,previous.data.string.data,&mut operation,option_flags,h);
            OptionValue{kind:2,data:OptionData{string:OptionString{data:text,size:bytes(text).len()}}}
        },
        _=>unreachable!(),
    }
});

// OptionContext moved to reovim_base::options_consts.
export!(reovim_set_option_sctx, (index:i32, flags:i32, context:OptionContext) -> (), h, {
    let mut context = context;
    let both = flags & 3 == 0;
    if flags & 4 == 0 {
        let stack = &raw const crate::value::abi_types::exestack;
        context.line = context.line.wrapping_add((*stack).data.add(((*stack).len - 1) as usize * 32).cast::<i32>().read());
    }
    crate::upcalls::reovim_lua_set_sctx((&raw mut context).cast(), crate::host_tables::lua_runtime());
    let option = lifecycle::reovim_get_option(index);
    if both || flags & 1 != 0 || option_single_scope(h,index,0) { field::<OptionContext>(option,OPTION_CONTEXT).write(context); }
    if both || flags & 2 != 0 {
        let scopes = load::<u8>(option,OPTION_SCOPES);
        let indices = field::<isize>(option,OPTION_SCOPE_INDICES);
        let w = &*h.windows();
        if scopes & 4 != 0 {
            BufferRef::from_raw_unchecked(*w.current_buf()).field(buf::SCRIPT_CONTEXTS).offset(*indices.add(2)).write(context);
        } else if scopes & 2 != 0 {
            let scope_index = *indices.add(1);
            WindowRef::from_raw_unchecked(*w.current_win()).field(win::SCRIPT_CONTEXTS).offset(scope_index).write(context);
            if both { WindowRef::from_raw_unchecked(*w.current_win()).field(win::ALL_SCRIPT_CONTEXTS).offset(scope_index).write(context); }
        }
    }
});
export!(reovim_didset_options_sctx, (flags:i32, indices:*mut i32) -> (), h, {
    let mut indices = indices;
    while *indices != -1 {
        reovim_set_option_sctx(*indices,flags,*h.current_context(),h);
        indices = indices.add(1);
    }
});
export!(reovim_do_syntax_autocmd, (buffer:*mut c_void, changed:bool) -> (), h, {
    *SYNTAX_RECURSION += 1;
    *BufferRef::from_raw_unchecked(buffer).field(buf::FLAGS) |= SYN_SET_FLAG;
    let name = BufferRef::from_raw_unchecked(buffer).read(buf::SYNTAX_OPTION);
    let filename = load(buffer,crate::value::window::BUF_FNAME);
    h.autocommands(SYNTAX_EVENT,name,filename,changed || *SYNTAX_RECURSION == 1,buffer);
    *SYNTAX_RECURSION -= 1;
});
export!(reovim_do_spelllang_source, (window:*mut c_void) -> (), h, {
    let syntax = WindowRef::from_raw_unchecked(window).read(win::SYNTAX);
    let mut name = load::<*mut u8>(syntax,crate::value::window::SYNTAX_SPELL_LANGUAGE);
    if bytes(name).starts_with(b"cjk,") { name = name.add(4); }
    let length = bytes(name).iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'-').count();
    if length != 0 {
        let mut output = [0u8;200];
        let mut position = 0;
        for part in [b"spell/".as_slice(),core::slice::from_raw_parts(name,length),b".*".as_slice()] {
            let copied = part.len().min(199-position);
            ptr::copy_nonoverlapping(part.as_ptr(),output.as_mut_ptr().add(position),copied);
            position += copied;
        }
        crate::upcalls_l4_eval::reovim_upcall_l4e_source_runtime_vim_lua(output.as_mut_ptr(), 1);
    }
});
export!(reovim_apply_optionset_autocmd, (index:i32, flags:i32, old:OptionValue, old_global:OptionValue, old_local:OptionValue, new:OptionValue, error:*const u8) -> (), h, {
    if *STARTUP != 0 || !error.is_null() || *crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_str(OPTION_TYPE_VAR) != 0 { return; }
    let mut old_tv = h.option_as_tv(old,false);
    let mut global_tv = h.option_as_tv(old_global,false);
    let mut local_tv = h.option_as_tv(old_local,false);
    let mut new_tv = h.option_as_tv(new,false);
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
    h.autocommands(OPTIONSET_EVENT,load(lifecycle::reovim_get_option(index),OPTION_NAME),ptr::null_mut(),false,ptr::null_mut());
    crate::upcalls_l4_eval::reovim_upcall_l4e_v_reset_options();
});
export!(reovim_validate_option_value, (index:i32, new:*mut OptionValue, flags:i32, error:*mut u8, capacity:usize) -> *const u8, h, {
    if global_local_option(h,index) && flags & 2 != 0 && reovim_optval_equal(*new,reovim_get_option_unset_value(index,h),h) { return ptr::null(); }
    if (*new).kind == -1 {
        if flags == 1 { return crate::options::retired::translate(c"Cannot unset global option value".as_ptr().cast()); }
        *new = reovim_optval_copy(reovim_get_option_unset_value(index,h),h);
    } else if load::<i32>(lifecycle::reovim_get_option(index),OPTION_TYPE) != (*new).kind {
        let representation = reovim_optval_to_cstr(*new,h);
        let option = lifecycle::reovim_get_option(index);
        let type_name = |kind: i32| -> *const u8 { match kind { -1 => c"nil".as_ptr().cast(), 0 => c"boolean".as_ptr().cast(), 1 => c"number".as_ptr().cast(), 2 => c"string".as_ptr().cast(), _ => unreachable!() } };
        snprintf(error, IO_CAPACITY, crate::options::retired::translate(c"Invalid value for option '%s': expected %s, got %s %s".as_ptr().cast()), load::<*const u8>(option,OPTION_NAME), type_name(load(option,OPTION_TYPE)), type_name((*new).kind), representation);
        crate::allocation::xfree(representation.cast());
        return error;
    } else if (*new).kind == 1 { return reovim_validate_num_option(index,ptr::addr_of_mut!((*new).data.number),error,capacity,h); }
    ptr::null()
});
export!(reovim_did_set_option, (index:i32, variable:*mut c_void, old:OptionValue, new:OptionValue, flags:i32, script_id:i32, direct:bool, replaced:bool, error:*mut u8, capacity:usize) -> *const u8, h, {
    let option = lifecycle::reovim_get_option(index);
    let mut new = new;
    let mut result = ptr::null();
    let mut restore_chartab = false;
    let mut changed = false;
    let mut checked = false;
    let w = &*h.windows();
    let mut args = OptionSet{variable,index,flags,old:old.data,new:new.data,value_checked:false,value_changed:false,restore_chartab:false,error,error_capacity:capacity,window:*w.current_win(),buffer:*w.current_buf()};
    if direct {} else if load::<bool>(option,OPTION_IMMUTABLE) && !reovim_optval_equal(old,new,h) { result = h.unsupported_option(); }
    else if (*SECURE != 0 || *SANDBOX != 0) && load::<u32>(option,OPTION_FLAGS) & (1<<14) != 0 { result = h.secure_error(); }
    else if new.kind == 2 && reovim_check_illegal_path_names(*variable.cast::<*mut u8>(),load(option,OPTION_FLAGS),h) { result = h.invalid_argument(); }
    else if let Some(callback) = load::<Option<unsafe extern "C" fn(*mut OptionSet)->*const u8>>(option,OPTION_SET_CALLBACK) {
        result = callback(&mut args);
        changed = args.value_changed;
        checked = args.value_checked;
        restore_chartab = args.restore_chartab;
    }
    if !result.is_null() {
        reovim_set_option_varp(index,variable,old,true,h);
        if restore_chartab { crate::upcalls_l4_eval::reovim_upcall_l4e_t_buf_init_chartab(*w.current_buf(),true); }
        return result;
    }
    new = reovim_optval_from_varp(index,variable,h);
    if script_id != crate::options::NO_SCRIPT_ID {
        let context = if script_id == 0 { *h.current_context() } else { OptionContext{id:script_id,sequence:0,line:0,channel:0} };
        reovim_set_option_sctx(index,flags,context,h);
    }
    reovim_optval_free(old,h);
    let both = flags & 3 == 0;
    if both {
        if global_local_option(h,index) {
            let local = option_variable(h,index,2);
            let unset = reovim_get_option_unset_value(index,h);
            reovim_set_option_varp(index,local,reovim_optval_copy(unset,h),true,h);
        } else {
            let global = option_variable(h,index,1);
            reovim_set_option_varp(index,global,reovim_optval_copy(new,h),true,h);
        }
    }
    if direct { return result; }
    if variable == BufferRef::from_raw_unchecked(*w.current_buf()).field(buf::SYNTAX_OPTION).cast() {
        reovim_do_syntax_autocmd(*w.current_buf(),changed,h);
    } else if variable == BufferRef::from_raw_unchecked(*w.current_buf()).field(buf::FILETYPE).cast() {
        if flags & 4 == 0 || changed { crate::options::retired::do_filetype_autocmd(*w.current_buf(),changed); }
    } else if variable == field::<*mut u8>(WindowRef::from_raw_unchecked(*w.current_win()).read(win::SYNTAX),crate::value::window::SYNTAX_SPELL_LANGUAGE).cast() {
        reovim_do_spelllang_source(*w.current_win(),h);
    }
    crate::upcalls_l6_screen::reovim_upcall_l6s_comp_col();
    if variable == MOUSE_OPTION.cast() { h.set_mouse(); }
    else if (variable == FORMATLIST_GLOBAL.cast() || variable == BufferRef::from_raw_unchecked(*w.current_buf()).field(buf::FORMATLIST).cast()) && WindowRef::from_raw_unchecked(*w.current_win()).read(win::BRIOPT_LIST) != 0 { h.all_redraw(40); }
    else if variable == h.winbar_global().cast() || variable == WindowRef::from_raw_unchecked(*w.current_win()).field(win::WINBAR).cast() { crate::value::window::reovim_set_winbar(true, h.windows()); }
    let option_flags = load::<u32>(option,OPTION_FLAGS);
    if WindowRef::from_raw_unchecked(*w.current_win()).read(win::CURSWANT) != MAX_COLUMN && option_flags & ((1<<20)|(1<<8)|(1<<9)) != 0 && option_flags & (1<<22) == 0 {
        *WindowRef::from_raw_unchecked(*w.current_win()).field(win::SET_CURSWANT) = true;
    }
    reovim_check_redraw_for(*w.current_buf(),*w.current_win(),option_flags,h);
    if result.is_null() {
        *field::<u32>(option,OPTION_FLAGS) |= 1<<3;
        let primary = reovim_insecure_flag(*w.current_win(),index,flags,h);
        let local = if both { reovim_insecure_flag(*w.current_win(),index,2,h) } else { ptr::null_mut() };
        if !checked && (*SECURE != 0 || *SANDBOX != 0 || flags & 4 != 0) {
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
export!(reovim_set_option, (index:i32, value:OptionValue, flags:i32, script_id:i32, direct:bool, replaced:bool, error:*mut u8, capacity:usize) -> *const u8, h, {
    debug_assert_ne!(index,-1);
    let mut value = value;
    if !direct {
        let result = reovim_validate_option_value(index,&mut value,flags,error,capacity,h);
        if !result.is_null() { reovim_optval_free(value,h); return result; }
    }
    let option = lifecycle::reovim_get_option(index);
    let both = flags & 3 == 0;
    let unset = reovim_is_option_local_value_unset(index,h);
    let variable = if both && global_local_option(h,index) { load(option,OPTION_VAR) } else { option_variable(h,index,flags) };
    let local = option_variable(h,index,2);
    let global = option_variable(h,index,1);
    let old = reovim_optval_from_varp(index,variable,h);
    let old_global = reovim_optval_from_varp(index,global,h);
    let old_local = if unset { old_global } else { reovim_optval_from_varp(index,local,h) };
    let used = if flags & 2 != 0 && unset { reovim_optval_from_varp(index,reovim_get_varp_from(option,*(*h.windows()).current_buf(),*(*h.windows()).current_win(),h),h) } else { old };
    // OptionSet (not while starting) reads the old values and the new one; a UI
    // option's `option_set` reads the new one. Copy only what one of them can read:
    // did_set_option frees the old values and may change the new one.
    let fires_optionset = !direct && *STARTUP == 0;
    let ui_option = load::<u32>(option,OPTION_FLAGS) & (1<<5) != 0;
    let saved_old = fires_optionset.then(|| [used,old_global,old_local].map(|v| reovim_optval_copy(v,h)));
    let saved_new = (fires_optionset || (!direct && ui_option)).then(|| reovim_optval_copy(value,h));
    SET_OPTION_SAVED_COPIES.fetch_add(
        if saved_old.is_some() { 3 } else { 0 } + u64::from(saved_new.is_some()),
        core::sync::atomic::Ordering::Relaxed,
    );
    let insecure = reovim_insecure_flag(*(*h.windows()).current_win(),index,flags,h);
    let saved_secure = *SECURE;
    if flags & 4 != 0 || *SANDBOX != 0 || (!replaced && *insecure & (1<<18) != 0) { *SECURE.cast_mut() = 1; }
    reovim_set_option_varp(index,variable,value,false,h);
    let result = reovim_did_set_option(index,variable,old,value,flags,script_id,direct,replaced,error,capacity,h);
    *SECURE.cast_mut() = saved_secure;
    if result.is_null() && let Some(new) = saved_new {
        if let Some([used,global,local]) = saved_old { reovim_apply_optionset_autocmd(index,flags,used,global,local,new,result,h); }
        if ui_option {
            let name = load::<*mut u8>(option,OPTION_NAME);
            crate::upcalls_l6_ui::reovim_upcall_l6u_c_option_set(crate::script::api_object::ApiString{data:name,size:bytes(name).len()},reovim_optval_as_object(new,h));
        }
    }
    for v in saved_old.into_iter().flatten().chain(saved_new) { reovim_optval_free(v,h); }
    result
});
export!(reovim_set_option_value, (index:i32, value:OptionValue, flags:i32) -> *const u8, h, {
    debug_assert_ne!(index,-1);
    if *SANDBOX > 0 && load::<u32>(lifecycle::reovim_get_option(index),OPTION_FLAGS) & (1<<14) != 0 { return crate::options::retired::translate(h.sandbox_error()); }
    reovim_set_option(index,reovim_optval_copy(value,h),flags,0,false,true,SET_VALUE_ERROR,IO_CAPACITY,h)
});
export!(reovim_set_option_direct, (index:i32, value:OptionValue, flags:i32, script_id:i32) -> (), h, {
    let option = lifecycle::reovim_get_option(index);
    let default = field::<OptionValue>(option,OPTION_DEFAULT);
    if load::<bool>(option,OPTION_IMMUTABLE) && load::<*mut c_void>(option,OPTION_VAR) == ptr::addr_of_mut!((*default).data).cast() { return; }
    let result = reovim_set_option(index,reovim_optval_copy(value,h),flags,script_id,true,true,SET_DIRECT_ERROR,IO_CAPACITY,h);
    debug_assert!(result.is_null());
});
export!(reovim_set_option_default, (index:i32, flags:i32) -> (), h, {
    let both=flags&3==0;
    let value=reovim_get_option_default(index,flags);
    reovim_set_option_direct(index,value,flags,(*h.current_context()).id,h);
    if index==SCROLL_INDEX {
        crate::value::window::reovim_win_comp_scroll(*(*h.windows()).current_win(),h.windows());
    }
    let flag=reovim_insecure_flag(*(*h.windows()).current_win(),index,flags,h);
    *flag &= !(1<<18);
    if both {
        let flag=reovim_insecure_flag(*(*h.windows()).current_win(),index,2,h);
        *flag &= !(1<<18);
    }
});
export!(reovim_set_options_default, (flags:i32) -> (), h, {
    for index in 0..OPTION_COUNT as i32 {
        if load::<u32>(lifecycle::reovim_get_option(index),OPTION_FLAGS)&(1<<2)==0 {
            reovim_set_option_default(index,flags,h);
        }
    }
    let w=&*h.windows();
    let mut tab= *w.first_tab();
    while !tab.is_null() {
        let mut window=if tab== *w.current_tab() { *w.first_win() }else{load(tab,crate::value::window::TAB_FIRST)};
        while !window.is_null() {
            crate::value::window::reovim_win_comp_scroll(window,h.windows());
            window=WindowRef::from_raw_unchecked(window).read(win::NEXT);
        }
        tab=load(tab,crate::value::window::TAB_NEXT);
    }
    crate::upcalls_l5_edit::reovim_upcall_l5e_ci_parse_cino(*w.current_buf());
});

export!(reovim_set_option_direct_for, (index:i32, value:OptionValue, flags:i32, script_id:i32, scope:i32, from:*mut c_void) -> (), h, {
    let w = &*h.windows();
    let saved_buffer = *w.current_buf();
    let saved_window = *w.current_win();
    match scope { 0=>{},1=>{ *w.current_win() = from; *w.current_buf() = WindowRef::from_raw_unchecked(from).read(win::BUFFER); },2=>*w.current_buf() = from,_=>unreachable!() }
    reovim_set_option_direct(index,value,flags,script_id,h);
    *w.current_win() = saved_window;
    *w.current_buf() = saved_buffer;
});
export!(reovim_set_option_value_handle_tty, (name:*const u8, index:i32, value:OptionValue, flags:i32) -> *const u8, h, {
    if index == -1 {
        if !reovim_find_tty_option_end(name, h).is_null() { return ptr::null(); }
        snprintf(SET_TTY_ERROR, IO_CAPACITY, crate::options::retired::translate(c"E355: Unknown option: %s".as_ptr().cast()), name);
        return SET_TTY_ERROR;
    }
    reovim_set_option_value(index,value,flags,h)
});
export!(reovim_set_option_value_give_err, (index:i32, value:OptionValue, flags:i32) -> (), h, {
    let error = reovim_set_option_value(index,value,flags,h);
    if !error.is_null() { crate::options::retired::error_message(error); }
});

#[repr(C)]
pub struct OptionCopyField {
    pub offset: usize,
    pub size: usize,
    pub kind: u8,
}
export!(reovim_copy_option_val, (value:*const u8) -> *mut u8, h, {
    if value.is_null() || value == h.empty().cast_const() { value.cast_mut() } else { duplicate_option_text(h,bytes(value)) }
});
export!(reovim_check_winopt, (options:*mut c_void) -> (), h, {
    for index in 0..WINDOW_STRING_COUNT {
        let value = field::<*mut u8>(options,*WINDOW_STRING_FIELDS.add(index));
        if (*value).is_null() { *value = h.empty(); }
    }
});
export!(reovim_clear_winopt, (options:*mut c_void) -> (), h, {
    for index in 0..WINDOW_STRING_COUNT { reovim_clear_string_option(field(options,*WINDOW_STRING_FIELDS.add(index)),h); }
});
export!(reovim_copy_winopt, (from:*mut c_void, to:*mut c_void) -> (), h, {
    for index in 0..WINDOW_COPY_COUNT {
        let entry = &*WINDOW_COPY_FIELDS.add(index);
        let source = field::<u8>(from,entry.offset);
        let destination = field::<u8>(to,entry.offset);
        match entry.kind {
            0=>ptr::copy(source,destination,entry.size),
            1=>destination.cast::<*mut u8>().write(reovim_copy_option_val(source.cast::<*const u8>().read(),h)),
            2=>{
                let value = if WindowRef::from_raw_unchecked(from).read(win::OPTION_DIFF_SAVED) != 0 {
                    let source = source.cast::<*const u8>().read();
                    if source.is_null() { ptr::null_mut() } else { duplicate_option_text(h,bytes(source)) }
                } else { h.empty() };
                destination.cast::<*mut u8>().write(value);
            },
            _=>unreachable!(),
        }
    }
    reovim_check_winopt(to,h);
});
export!(reovim_vimrc_found, (filename:*mut u8, environment:*mut u8) -> (), h, {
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
option_cb!(reovim_did_set_xhistory, (args:*mut OptionSet) -> *const u8, h, {
    let variable = (*args).variable.cast::<i64>();
    if variable == QUICKFIX_HISTORY { crate::upcalls_l3::reovim_upcall_l3_qf_resize_stack(*QUICKFIX_HISTORY as i32); }
    else { crate::upcalls_l3::reovim_upcall_l3_ll_resize_stack((*args).window,*variable as i32); }
    ptr::null()
});
export!(reovim_option_set_callback_func, (value:*mut u8, callback:*mut crate::value::Callback) -> i32, h, {

    if value.is_null() || *value == 0 { h.callback_free(callback); return 1; }
    let w = &*h.windows();
    let tv = if *value == b'{' || bytes(value).starts_with(b"function(") || bytes(value).starts_with(b"funcref(") {
        let tv = crate::upcalls_l4_eval::reovim_upcall_l4e_e_eval_expr(value.cast(), ptr::null_mut()).cast::<crate::value::Value>();
        if tv.is_null() { return 0; }
        tv
    } else {
        let tv = crate::allocation::xcalloc(1,size_of::<crate::value::Value>()).cast::<crate::value::Value>();
        (*tv).kind = 2;
        (*tv).data.string = duplicate_option_text(h,bytes(value));
        tv
    };
    let mut parsed = core::mem::MaybeUninit::<crate::value::Callback>::uninit();
    if !crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_from_tv(parsed.as_mut_ptr(),tv) || (*parsed.as_ptr()).kind == 0 {
        crate::value::reovim_tv_free(w.values(),tv);
        return 0;
    }
    h.callback_free(callback);
    callback.write(parsed.assume_init());
    crate::value::reovim_tv_free(w.values(),tv);
    1
});

option_cb!(reovim_did_set_laststatus, (args:*mut OptionSet) -> *const u8, h, {
    let old = (*args).old.number;
    let new = (*args).new.number;
    let w = &*h.windows();
    if new == 3 && old != 3 {
        crate::value::window::reovim_frame_new_height(*w.topframe(),load::<i32>(*w.topframe(),crate::value::window::FRAME_HEIGHT)-STATUS_HEIGHT,false,false,false,h.windows());
        crate::value::window::reovim_win_comp_pos(h.windows());
        *crate::value::window::CLEAR_CMDLINE = true;
    }
    if old == 3 && new != 3 {
        crate::value::window::reovim_frame_new_height(*w.topframe(),load::<i32>(*w.topframe(),crate::value::window::FRAME_HEIGHT)+STATUS_HEIGHT,false,false,false,h.windows());
        crate::value::window::reovim_win_comp_pos(h.windows());
    }
    crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_curbuf();
    crate::value::window::reovim_last_status(false,h.windows());
    crate::value::window::reovim_win_float_update_statusline(w);
    ptr::null()
});
option_cb!(reovim_did_set_cmdheight, (args:*mut OptionSet) -> *const u8, h, {
    let w = &*h.windows();
    let maximum = *w.rows() as i64 - crate::value::window::control::min_rows(&*h.windows(), *w.current_tab()) as i64 + 1;
    if *w.command_height() > maximum { *w.command_height().cast_mut() = *w.rows() as i64 - crate::value::window::control::min_rows(&*h.windows(), *w.current_tab()) as i64 + 1; }
    if (*w.command_height() != (*args).old.number
        || (crate::value::window::reovim_tabline_height(h.windows())+crate::value::window::reovim_global_stl_height(h.windows())+load::<i32>(*w.topframe(),crate::value::window::FRAME_HEIGHT)) as i64 != *w.rows() as i64 - *w.command_height())
        && *crate::value::window::FULL_SCREEN { crate::value::window::reovim_command_height(h.windows()); }
    ptr::null()
});
option_cb!(reovim_did_set_lines_or_columns, (args:*mut OptionSet) -> *const u8, h, {
    let w = &*h.windows();
    if *SCREEN_LINES != *w.rows() as i64 || *SCREEN_COLUMNS != *w.columns() as i64 {
        if *UPDATING_SCREEN {
            reovim_set_option_varp((*args).index,(*args).variable,OptionValue{kind:1,data:(*args).old},false,h);
        } else if *crate::value::window::FULL_SCREEN { crate::upcalls_l6_screen::reovim_upcall_l6s_screen_resize(*SCREEN_COLUMNS as i32,*SCREEN_LINES as i32); }
        else {
            *w.rows().cast_mut() = *SCREEN_LINES as i32;
            *w.columns().cast_mut() = *SCREEN_COLUMNS as i32;
            crate::upcalls_l6_screen::reovim_upcall_l6s_check_screensize();
            let new_row = (*w.rows() as i64 - (*w.command_height()).max(1)) as i32;
            if *w.cmdline_row() > new_row && *w.rows() as i64 > *w.command_height() {
                debug_assert!(*w.command_height() >= 0);
                *w.cmdline_row() = new_row;
            }
        }
        if *WINDOW_LINES >= *w.rows() as i64 || load::<u32>(lifecycle::reovim_get_option(WINDOW_INDEX),OPTION_FLAGS) & (1<<3) == 0 { *WINDOW_LINES = *w.rows() as i64 - 1; }
    }
    if *SCROLL_JUMP >= *w.rows() as i64 && *crate::value::window::FULL_SCREEN { *SCROLL_JUMP = (*w.rows() / 2) as i64; }
    ptr::null()
});
option_cb!(reovim_did_set_undofile, (args:*mut OptionSet) -> *const u8, h, {
    let buffer = (*args).buffer;
    if BufferRef::from_raw_unchecked(buffer).read(buf::UNDO_FILE) == 0 && *UNDO_FILE == 0 { return ptr::null(); }
    let w = &*h.windows();
    let mut hash = [0u8;32];
    let mut candidate = *w.first_buffer();
    while !candidate.is_null() {
        if (candidate == buffer || (*args).flags & 1 != 0 || (*args).flags == 0)
            && !crate::value::window::eval_retired::reovim_window_buffer_changed(candidate) && !BufferRef::from_raw_unchecked(candidate).read(buf::MEMFILE).is_null() {
            crate::upcalls_l2_storage::reovim_upcall_l2s_undo_hash(candidate,hash.as_mut_ptr());
            h.read_undo(ptr::null_mut(),hash.as_ptr(),load(candidate,crate::value::window::BUF_FNAME));
        }
        candidate = BufferRef::from_raw_unchecked(candidate).read(buf::NEXT);
    }
    ptr::null()
});

unsafe fn api_option_string_object(text: *const u8) -> crate::script::api_object::ApiObject {
    unsafe {
        crate::script::api_object::ApiObject {
            kind: 4,
            data: crate::script::api_object::ApiData {
                string: crate::script::api_object::ApiString {
                    data: text.cast_mut(),
                    size: if text.is_null() { 0 } else { bytes(text).len() },
                },
            },
        }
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
fn option_type_name(kind: i32) -> *const u8 {
    match kind {
        -1 => c"nil".as_ptr().cast(),
        0 => c"boolean".as_ptr().cast(),
        1 => c"number".as_ptr().cast(),
        2 => c"string".as_ptr().cast(),
        _ => unreachable!(),
    }
}
export!(reovim_vimoption2dict, (option:*mut c_void, flags:i32, buffer:*mut c_void, window:*mut c_void, arena:*mut c_void) -> crate::script::api_object::ApiDict, h, {
    let index = option_index(h,option);
    let mut dict = h.arena_dict(arena,13);
    let scopes = load::<u8>(option,OPTION_SCOPES);
    let scope = if scopes & 4 != 0 { c"buf".as_ptr().cast() } else if scopes & 2 != 0 { c"win".as_ptr().cast() } else { c"global".as_ptr().cast() };
    let option_flags = load::<u32>(option,OPTION_FLAGS);
    let mut context = OptionContext{id:0,sequence:0,line:0,channel:0};
    if flags == 1 { context = load(option,OPTION_CONTEXT); }
    else {
        let indices = field::<isize>(option,OPTION_SCOPE_INDICES);
        if scopes & 4 != 0 { context = BufferRef::from_raw_unchecked(buffer).field(buf::SCRIPT_CONTEXTS).offset(*indices.add(2)).read(); }
        if scopes & 2 != 0 { context = WindowRef::from_raw_unchecked(window).field(win::SCRIPT_CONTEXTS).offset(*indices.add(1)).read(); }
        if flags != 2 && context.id == 0 { context = load(option,OPTION_CONTEXT); }
    }
    let entries = [
        (c"name",api_option_string_object(load(option,OPTION_NAME))),
        (c"shortname",api_option_string_object(load(option,OPTION_SHORTNAME))),
        (c"scope",api_option_string_object(scope)),
        (c"global_local",api_option_bool(global_local_option(h,index))),
        (c"commalist",api_option_bool(option_flags & OPTION_COMMA != 0)),
        (c"flaglist",api_option_bool(option_flags & OPTION_FLAG_LIST != 0)),
        (c"was_set",api_option_bool(option_flags & (1<<3) != 0)),
        (c"last_set_sid",api_option_number(context.id as i64)),
        (c"last_set_linenr",api_option_number(context.line as i64)),
        (c"last_set_chan",api_option_number(context.channel as i64)),
        (c"type",api_option_string_object(option_type_name(load(option,OPTION_TYPE)))),
        (c"default",reovim_optval_as_object(load(option,OPTION_DEFAULT),h)),
        (c"allows_duplicates",api_option_bool(option_flags & OPTION_NO_DUP == 0)),
    ];
    debug_assert!(dict.capacity>=entries.len());
    for (index,(key,value)) in entries.into_iter().enumerate() {
        dict.items.add(index).write(crate::script::api_object::ApiPair{key:crate::script::api_object::ApiString{data:key.as_ptr().cast_mut().cast(),size:key.to_bytes().len()},value});
    }
    dict.size = 13;
    dict
});
export!(reovim_get_vimoption, (name:OptionString, flags:i32, buffer:*mut c_void, window:*mut c_void, arena:*mut c_void, error:*mut crate::script::api_object::ApiError) -> crate::script::api_object::ApiDict, h, {

    let index = crate::options::retired::find_option_len(name.data,name.size);
    if index == -1 { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_option_invalid_option_name(error,name.data); return crate::script::api_object::ApiDict{size:0,capacity:0,items:ptr::null_mut()}; }
    reovim_vimoption2dict(lifecycle::reovim_get_option(index),flags,buffer,window,arena,h)
});
export!(reovim_get_all_vimoptions, (arena:*mut c_void) -> crate::script::api_object::ApiDict, h, {
    let mut dict = h.arena_dict(arena,OPTION_COUNT);
    let w = &*h.windows();
    debug_assert!(dict.capacity>=OPTION_COUNT);
    for index in 0..OPTION_COUNT {
        let option = lifecycle::reovim_get_option(index as i32);
        let value = reovim_vimoption2dict(option,1,*w.current_buf(),*w.current_win(),arena,h);
        let name_ptr = load::<*mut u8>(option, OPTION_NAME);
        let key = crate::script::api_object::ApiString { data: name_ptr, size: if name_ptr.is_null() { 0 } else { bytes(name_ptr).len() } };
        dict.items.add(index).write(crate::script::api_object::ApiPair{key,value:crate::script::api_object::ApiObject{kind:6,data:crate::script::api_object::ApiData{dict:value}}});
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
        let h = &crate::options::retired::REOVIM_OPTION_HOST.0;
        for index in 0..OPTION_COUNT {
            let option = lifecycle::reovim_get_option(index as i32);
            let scopes = load::<u8>(option, OPTION_SCOPES);
            let scope_idx = if scopes & 4 != 0 {
                2
            } else if scopes & 2 != 0 {
                1
            } else {
                0
            };
            let option_flags = load::<u32>(option, OPTION_FLAGS);
            let context: OptionContext = load(option, OPTION_CONTEXT);
            let type_idx = match load::<i32>(option, OPTION_TYPE) {
                -1 => 0,
                0 => 1,
                1 => 2,
                _ => 3,
            };
            let view = OptionInfoView {
                name: load(option, OPTION_NAME),
                shortname: load(option, OPTION_SHORTNAME),
                scope_idx,
                global_local: global_local_option(h, index as i32),
                commalist: option_flags & OPTION_COMMA != 0,
                flaglist: option_flags & OPTION_FLAG_LIST != 0,
                was_set: option_flags & (1 << 3) != 0,
                last_set_sid: context.id as i64,
                last_set_linenr: context.line as i64,
                last_set_chan: context.channel as i64,
                type_idx,
                default: reovim_optval_as_object(load(option, OPTION_DEFAULT), h),
                allows_duplicates: option_flags & OPTION_NO_DUP == 0,
            };
            f(&view);
        }
    }
}
export!(reovim_optval_default, (index:i32, variable:*mut c_void) -> i32, h, {
    let option = lifecycle::reovim_get_option(index);
    let default = field::<OptionValue>(option,OPTION_DEFAULT);
    if load::<bool>(option,OPTION_IMMUTABLE) && load::<*mut c_void>(option,OPTION_VAR) == ptr::addr_of_mut!((*default).data).cast() { return 1; }
    i32::from(reovim_optval_equal(reovim_optval_from_varp(index,variable,h),*default,h))
});
option_safe!(reovim_ui_refresh_options, () -> (), h, {
    for index in 0..OPTION_COUNT {
        let option = lifecycle::reovim_get_option(index as i32);
        if load::<u32>(option,OPTION_FLAGS) & (1<<5) == 0 { continue; }
        let name = load::<*mut u8>(option,OPTION_NAME);
        let value = reovim_optval_as_object(reovim_optval_from_varp(index as i32,load(option,OPTION_VAR),h),h);
        crate::upcalls_l6_ui::reovim_upcall_l6u_c_option_set(crate::script::api_object::ApiString{data:name,size:bytes(name).len()},value);
    }
    if !(*MOUSE_OPTION).is_null() { h.set_mouse(); }
});
export!(reovim_wc_use_keyname, (variable:*const c_void, character:*mut i64) -> i32, h, {
    if variable == h.wild_character().cast() || variable == h.wild_character_mapping().cast() {
        *character = *variable.cast::<i64>();
        if *character<0 || crate::keycodes::reovim_find_special_key_in_table(*character as i32,h.keys())>=0 { return 1; }
    }
    0
});

option_safe!(reovim_get_winbuf_options, (buffer_options:i32) -> *mut crate::value::Dict, h, {
    let w = &*h.windows();
    let dict = crate::value::reovim_tv_dict_alloc(w.values());
    for index in 0..OPTION_COUNT {
        let option = lifecycle::reovim_get_option(index as i32);
        let scopes = load::<u8>(option,OPTION_SCOPES);
        if (buffer_options != 0 && scopes & 4 != 0) || (buffer_options == 0 && scopes & 2 != 0) {
            let variable = reovim_get_varp_from(option,*w.current_buf(),*w.current_win(),h);
            if !variable.is_null() {
                let value = h.option_as_tv(reovim_optval_from_varp(index as i32,variable,h),true);
                let name = load::<*mut u8>(option,OPTION_NAME);
                crate::value::reovim_tv_dict_add_tv(w.values(),dict,name,bytes(name).len(),&value);
            }
        }
    }
    dict
});

// OptionCompletionState moved to reovim_base::options_consts.
export!(reovim_escape_option_str_cmdline, (value:*mut u8) -> *mut u8, h, {
    crate::text_unicode::reovim_text_escape(value,*ESCAPE_CHARACTERS,92,false,crate::options::retired::rem_backslash,crate::options::retired::utf8proc_grapheme_break_stateful,*h.arabic_shape()!=0 && *h.terminal_bidi()==0,crate::options::retired::xmalloc)
});
unsafe fn copy_option_buffer(destination: *mut u8, source: *const u8, capacity: usize) {
    unsafe {
        if capacity == 0 {
            return;
        }
        let length = bytes(source).len().min(capacity - 1);
        ptr::copy(source, destination, length);
        *destination.add(length) = 0;
    }
}
export!(reovim_option_value2string, (option:*mut c_void, flags:i32) -> (), h, {
    let index = option_index(h,option);
    let variable = option_variable(h,index,flags);
    debug_assert!(!variable.is_null());
    if load::<i32>(option,OPTION_TYPE) == 1 {
        let mut character = 0;
        if reovim_wc_use_keyname(variable,&mut character,h) != 0 {
            let name = crate::keycodes::reovim_get_special_key_name(character as i32,0,h.keys());
            copy_option_buffer(h.name_buffer(),name,PATH_CAPACITY);
        } else if character != 0 {
            copy_option_buffer(h.name_buffer(),crate::options::retired::transchar(character as i32),PATH_CAPACITY);
        } else { parse::format_i64_into(core::slice::from_raw_parts_mut(h.name_buffer(),PATH_CAPACITY),*variable.cast::<i64>()); }
    } else {
        let value = *variable.cast::<*mut u8>();
        if load::<u32>(option,OPTION_FLAGS) & 1 != 0 { crate::environment::reovim_home_replace(false, value, h.name_buffer(), PATH_CAPACITY, false); }
        else { copy_option_buffer(h.name_buffer(),value,PATH_CAPACITY); }
    }
});
export!(reovim_ExpandOldSetting, (count:*mut i32, matches:*mut *mut *mut u8) -> i32, h, {
    *count = 0;
    *matches = crate::allocation::xmalloc(size_of::<*mut u8>()).cast();
    let state = &*crate::options::retired::reovim_option_completion_state();
    if *state.index == -1 { *state.index = crate::options::retired::find_option_len(state.name,bytes(state.name).len()); }
    let value = if *state.index != -1 {
        reovim_option_value2string(lifecycle::reovim_get_option(*state.index),*state.flags,h);
        h.name_buffer()
    } else { c"".as_ptr().cast_mut().cast() };
    **matches = reovim_escape_option_str_cmdline(value,h);
    *count = 1;
    1
});
export!(reovim_ExpandStringSetting, (context:*mut c_void, regex:*mut c_void, count:*mut i32, matches:*mut *mut *mut u8) -> i32, h, {
    let state = &*crate::options::retired::reovim_option_completion_state();
    if *state.index == -1 { return 0; }
    let option = lifecycle::reovim_get_option(*state.index);
    let callback = load::<Option<unsafe extern "C" fn(*mut OptionExpand,*mut i32,*mut *mut *mut u8)->i32>>(option,OPTION_EXPAND_CALLBACK);
    let Some(callback) = callback else { return 0; };
    let set_argument = load::<*mut u8>(context,EXPAND_LINE).offset(*state.start_column as isize);
    let mut args = OptionExpand{variable:option_variable(h,*state.index,*state.flags).cast(),index:*state.index,value:ptr::null_mut(),append:*state.append,include_original:!*state.append && *set_argument == 0,regex,context,set_argument};
    reovim_option_value2string(option,*state.flags,h);
    let value = reovim_escape_option_str_cmdline(h.name_buffer(),h);
    args.value = value;
    let result = callback(&mut args,count,matches);
    crate::allocation::xfree(value.cast());
    result
});
export!(reovim_ExpandSettingSubtract, (context:*mut c_void, regex:*mut c_void, count:*mut i32, matches:*mut *mut *mut u8) -> i32, h, {
    let state = &*crate::options::retired::reovim_option_completion_state();
    if *state.index == -1 { return reovim_ExpandOldSetting(count,matches,h); }
    let variable = option_variable(h,*state.index,*state.flags);
    let value = *variable.cast::<*mut u8>();
    let option = lifecycle::reovim_get_option(*state.index);
    let flags = load::<u32>(option,OPTION_FLAGS);
    if load::<i32>(option,OPTION_TYPE) == 1 { return reovim_ExpandOldSetting(count,matches,h); }
    if flags & OPTION_COMMA != 0 {
        if *value == 0 { return 0; }
        let copy = duplicate_option_text(h,bytes(value));
        let mut next = copy;
        let mut output = crate::garray::GArray{len:0,maxlen:0,itemsize:size_of::<*mut u8>() as i32,growsize:10,data:ptr::null_mut()};
        loop {
            let item = next;
            let mut comma = crate::text_unicode::entry_vim_strchr(next,b',' as i32);
            while !comma.is_null() && comma != next && *comma.sub(1) == b'\\' { comma = crate::text_unicode::entry_vim_strchr(comma.add(1),b',' as i32); }
            if !comma.is_null() { *comma = 0; next = comma.add(1); } else { next = ptr::null_mut(); }
            if *item != 0 && h.regex_execute(regex,item,0) != 0 {
                let item = reovim_escape_option_str_cmdline(item,h);
                crate::garray::reovim_ga_grow((*(*h.windows()).values()).array(),&mut output,1);
                output.data.cast::<*mut u8>().add(output.len as usize).write(item);
                output.len += 1;
            }
            if next.is_null() { break; }
        }
        crate::allocation::xfree(copy.cast());
        *matches = output.data.cast();
        *count = output.len;
        return 1;
    }
    if flags & OPTION_FLAG_LIST != 0 {
        if *load::<*const u8>(context,crate::options::EXPAND_PATTERN) != 0 { return 0; }
        let length = bytes(value).len();
        if length == 0 { return 0; }
        let output = crate::allocation::xmalloc((length+1)*size_of::<*mut u8>()).cast::<*mut u8>();
        *matches = output;
        *output = duplicate_option_text(h,core::slice::from_raw_parts(value,length));
        let mut written = 1;
        if length > 1 {
            for index in 0..length { *output.add(written) = duplicate_option_text(h,core::slice::from_raw_parts(value.add(index),1)); written += 1; }
        }
        *count = written as i32;
        return 1;
    }
    reovim_ExpandOldSetting(count,matches,h)
});
export!(reovim_shortmess, (character:i32) -> bool, h, {
    let value = *SHORT_MESSAGE;
    !value.is_null() && (!crate::text_unicode::entry_vim_strchr(value,character).is_null()
        || (!crate::text_unicode::entry_vim_strchr(value,b'a' as i32).is_null() && !crate::text_unicode::entry_vim_strchr(h.short_message_abbreviations(),character).is_null()))
});

#[repr(C)]
pub struct DependentOptionField {
    pub value: usize,
    pub saved: usize,
    pub size: usize,
    pub global: *mut c_void,
    pub saved_global: *mut c_void,
}
export!(reovim_switch_option_context, (state:*mut c_void, scope:i32, from:*mut c_void, error:*mut crate::script::api_object::ApiError) -> bool, h, {

    let w = &*h.windows();
    match scope {
        0 => false,
        1 => {
            if from == *w.current_win() { return false; }
            let tab = crate::value::window::reovim_win_find_tabpage(from,h.windows());
            if crate::value::window::reovim_switch_win_noblock(state.cast(),from,tab,true,h.windows()) == 0 {
                crate::value::window::reovim_restore_win_noblock(state.cast(),true,h.windows());
                if (*error).kind == -1 { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_option_api_error(error,c"Problem while switching windows".as_ptr().cast()); }
                false
            } else { true }
        }
        2 => {
            if from == *w.current_buf() { return false; }
            crate::autocmd::context::reovim_autocmd_prepare(state.cast(),from,&raw const reovim_autocmd_context_host);
            true
        }
        _ => unreachable!(),
    }
});
export!(reovim_restore_option_context, (state:*mut c_void, scope:i32) -> (), h, {
    match scope {
        0 => {},
        1 => crate::value::window::reovim_restore_win_noblock(state.cast(),true,h.windows()),
        2 => crate::autocmd::context::reovim_autocmd_restore(state.cast(),&raw const reovim_autocmd_context_host),
        _ => {},
    }
});
unsafe fn shown_in_current_tab(w: &crate::value::window::WindowHost, buffer: *mut c_void) -> bool {
    unsafe {
        let mut window = *w.first_win();
        while !window.is_null() {
            if WindowRef::from_raw_unchecked(window).read(win::BUFFER) == buffer {
                return true;
            }
            window = WindowRef::from_raw_unchecked(window).read(win::NEXT);
        }
        false
    }
}
/// Reads an option of a window or buffer that is not current without switching to it.
///
/// `reovim_get_option_value_for` used to enter the target first (`switch_win_noblock` for a
/// window, the full `aucmd_prepbuf`/`aucmd_restbuf` round trip for a buffer) and then read
/// `curbuf`/`curwin`. The value comes from the same option slot either way, so this resolves the
/// slot against the target directly. Returns `None` where the switch decides the answer and the
/// slow path must run:
/// - the target is already current (no switch happens anyway);
/// - buffer scope with an option that has a window-local slot, or a buffer option kept in the
///   window's syntax block ('spell*', owner 3): `aucmd_prepbuf` chooses which window is read;
/// - 'modified': only the current buffer's value goes through `buffer_is_changed()`;
/// - a buffer target whose switch would allocate the autocmd window (first use only): that takes
///   a window handle, and later handles must match;
/// - a buffer target no window in the current tab shows, read from a prompt buffer.
///
/// For a buffer target no window in the current tab shows, it keeps the global redraw flags the
/// autocmd window's `win_enter` sets. See docs/optimization/t2-option-get-direct.md.
unsafe fn get_option_value_direct(
    h: &OptionHost,
    index: i32,
    flags: i32,
    scope: i32,
    from: *mut c_void,
) -> Option<OptionValue> {
    unsafe {
        if index == -1 || from.is_null() {
            return None;
        }
        let w = &*h.windows();
        let option = lifecycle::reovim_get_option(index);
        let (buffer, window) = match scope {
            1 => {
                if from == *w.current_win() {
                    return None;
                }
                (WindowRef::from_raw_unchecked(from).read(win::BUFFER), from)
            }
            2 => {
                if from == *w.current_buf() {
                    return None;
                }
                let scopes = load::<u8>(option, OPTION_SCOPES);
                if scopes != 1 {
                    let owner = |table: *const LocalOptionField| (*table.add(index as usize)).owner;
                    if scopes & 2 != 0
                        || owner(LOCAL_OPTION_FIELDS) != 1
                        || (!scopes.is_power_of_two() && owner(FORCED_LOCAL_OPTION_FIELDS) != 1)
                    {
                        return None;
                    }
                }
                // Allocating the autocmd window takes a window handle: let the switching path do
                // it at the same moment as before, so later handles stay the same.
                if crate::autocmd::context::autocmd_window_needed(from) {
                    return None;
                }
                (from, ptr::null_mut())
            }
            _ => return None,
        };
        let variable = option_scope_variable(h, option, flags, buffer, window, Some(index));
        if variable
            == BufferRef::from_raw_unchecked(buffer)
                .field(buf::CHANGED)
                .cast::<c_void>()
        {
            return None;
        }
        if window.is_null() && !shown_in_current_tab(w, buffer) {
            // `aucmd_prepbuf` would `win_enter` the autocmd window. Leaving a prompt window
            // touches Insert mode state, so that case keeps the real switch.
            let current = *w.current_buf();
            if *BufferRef::from_raw_unchecked(current).read(buf::TYPE) == b'p' {
                return None;
            }
            // `win_enter_ext` leaves these behind; a cached 'tabline' relies on the redraw (#87).
            *WindowRef::from_raw_unchecked(*w.current_win()).field(win::REDR_STATUS) = true;
            *w.redraw_tabline() = true;
            *NEED_TITLE = true;
        }
        Some(reovim_optval_copy(
            reovim_optval_from_varp(index, variable, h),
            h,
        ))
    }
}
export!(reovim_get_option_value_for, (index:i32,flags:i32,scope:i32,from:*mut c_void,error:*mut crate::script::api_object::ApiError) -> OptionValue, h, {
    if let Some(value) = get_option_value_direct(h,index,flags,scope,from) { return value; }
    let mut storage = core::mem::MaybeUninit::<[usize;16]>::uninit();
    let state = if scope == 0 { ptr::null_mut() } else { storage.as_mut_ptr().cast() };
    let switched = reovim_switch_option_context(state,scope,from,error,h);
    if (*error).kind != -1 { return OptionValue{kind:-1,data:OptionData{number:0}}; }
    let value = reovim_get_option_value(index,flags);
    if switched { reovim_restore_option_context(state,scope,h); }
    value
});
export!(reovim_set_option_value_for, (name:*const u8,index:i32,value:OptionValue,flags:i32,scope:i32,from:*mut c_void,error:*mut crate::script::api_object::ApiError) -> (), h, {

    let mut storage = core::mem::MaybeUninit::<[usize;16]>::uninit();
    let state = if scope == 0 { ptr::null_mut() } else { storage.as_mut_ptr().cast() };
    let switched = reovim_switch_option_context(state,scope,from,error,h);
    if (*error).kind != -1 { return; }
    let message = reovim_set_option_value_handle_tty(name,index,value,flags,h);
    if !message.is_null() { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_option_api_error(error,message); }
    if switched { reovim_restore_option_context(state,scope,h); }
});
export!(reovim_get_tty_option, (name:*const u8) -> OptionValue, h, {
    let value = match bytes(name) {
        b"t_Co" => {
            if *TERMINAL_COLORS <= 1 { duplicate_option_text(h,b"") }
            else { duplicate_option_text(h,(*TERMINAL_COLORS).to_string().as_bytes()) }
        }
        b"term" => duplicate_option_text(h,if (*crate::options::retired::reovim_option_terminal_name(0)).is_null() { b"nvim" } else { bytes(*crate::options::retired::reovim_option_terminal_name(0)) }),
        b"ttytype" => duplicate_option_text(h,if (*crate::options::retired::reovim_option_terminal_name(1)).is_null() { b"nvim" } else { bytes(*crate::options::retired::reovim_option_terminal_name(1)) }),
        _ => if !reovim_find_tty_option_end(name, h).is_null() { duplicate_option_text(h,b"") } else { ptr::null_mut() },
    };
    if value.is_null() { OptionValue{kind:-1,data:OptionData{number:0}} }
    else { OptionValue{kind:2,data:OptionData{string:OptionString{data:value,size:bytes(value).len()}}} }
});
export!(reovim_set_tty_option, (name:*const u8,value:*mut u8) -> bool, h, {
    let slot = match bytes(name) {
        b"term" => crate::options::retired::reovim_option_terminal_name(0),
        b"ttytype" => crate::options::retired::reovim_option_terminal_name(1),
        _ => return false,
    };
    if !(*slot).is_null() { crate::allocation::xfree((*slot).cast()); }
    *slot = value;
    true
});
export!(reovim_didset_options, () -> (), h, {
    crate::upcalls_l4_eval::reovim_upcall_l4e_t_buf_init_chartab(*(*h.windows()).current_buf(), true);
    reovim_didset_string_options(h);
    crate::upcalls_l3::reovim_upcall_l3_spell_check_msm();
    crate::upcalls_l3::reovim_upcall_l3_spell_check_sps();
    crate::upcalls_l3::reovim_upcall_l3_spell_compile_cap(load(*(*h.windows()).current_win(),crate::value::window::WIN_SYNTAX));
    crate::upcalls_l3::reovim_upcall_l3_spell_option();
    reovim_did_set_cedit(ptr::null_mut(),h);
    reovim_did_set_breakat(ptr::null_mut());
    reovim_didset_window_options(*(*h.windows()).current_win(),true,h);
});
option_cb!(reovim_did_set_arabic, (args:*mut OptionSet) -> *const u8, h, {
    let window = (*args).window;
    let rightleft = field::<i32>(window,crate::options::RIGHTLEFT_WINDOW);
    if load::<i32>(window,ARABIC_WINDOW) != 0 {
        if *h.terminal_bidi() == 0 {
            if *rightleft == 0 { *rightleft = 1; crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(window); }
            if *h.arabic_shape() == 0 { *h.arabic_shape().cast_mut() = 1; h.all_redraw(40); }
        }
        if bytes(*ENCODING) != b"utf-8" {
            let warning = crate::options::retired::translate(c"W17: Arabic requires UTF-8, do ':set encoding=utf-8'".as_ptr().cast());
            let msgs = h.messages();
            crate::message::reovim_msg_source(26, msgs);
            crate::message::reovim_msg(warning, 26, msgs);
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(4, warning, -1);
        }
        *DELETE_COMBINE = 1;
        let value = OptionValue{kind:2,data:OptionData{string:OptionString{data:c"arabic".as_ptr().cast_mut().cast(),size:6}}};
        reovim_set_option_value(KEYMAP_INDEX,value,2,h)
    } else {
        if *h.terminal_bidi() == 0 && *rightleft != 0 {
            *rightleft = 0;
            crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(window);
        }
        let buffer = WindowRef::from_raw_unchecked(window).read(win::BUFFER);
        *BufferRef::from_raw_unchecked(buffer).field(buf::INSERT_MODE) = 0;
        *BufferRef::from_raw_unchecked(buffer).field(buf::SEARCH_MODE) = -1;
        ptr::null()
    }
});
option_safe!(reovim_set_options_bin, (old:i32,new:i32,flags:i32) -> (), h, {
    let buffer = *(*h.windows()).current_buf();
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
            *BINARY_GLOBAL = 1;
        }
    } else if old != 0 {
        if flags & 1 == 0 {
            for entry in entries { ptr::copy_nonoverlapping(field::<u8>(buffer,entry.saved),field::<u8>(buffer,entry.value),entry.size); }
        }
        if flags & 2 == 0 {
            for entry in entries { ptr::copy_nonoverlapping(entry.saved_global.cast::<u8>(),entry.global.cast(),entry.size); }
        }
    }
    reovim_didset_options_sctx(flags,crate::options::retired::reovim_dependent_option_indices(0),h);
});
static PASTE_STATE: [core::sync::atomic::AtomicI32; 5] =
    [const { core::sync::atomic::AtomicI32::new(0) }; 5];
option_cb!(reovim_did_set_paste, (_args:*mut OptionSet) -> *const u8, h, {
    use core::sync::atomic::Ordering;
    let globals = core::slice::from_raw_parts(PASTE_GLOBALS,5);
    let fields = core::slice::from_raw_parts(crate::options::retired::reovim_dependent_option_fields(1),5);
    let w = &*h.windows();
    let free = crate::allocation::xfree;
    if **globals.last().unwrap() != 0 {
        if PASTE_STATE[0].load(Ordering::Relaxed) == 0 {
            let mut buffer = *w.first_buffer();
            while !buffer.is_null() {
                for entry in fields { ptr::copy_nonoverlapping(field::<u8>(buffer,entry.value),field::<u8>(buffer,entry.saved),entry.size); }
                let saved = BufferRef::from_raw_unchecked(buffer).field(buf::SOFT_TABSTOP_SAVED);
                if !(*saved).is_null() { free((*saved).cast()); }
                let text = BufferRef::from_raw_unchecked(buffer).read(buf::SOFT_TABSTOP_TEXT);
                *saved = if !text.is_null() && text != h.empty() { duplicate_option_text(h,bytes(text)) } else { ptr::null_mut() };
                buffer = BufferRef::from_raw_unchecked(buffer).read(buf::NEXT);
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
            *saved = if !text.is_null() && text != h.empty() { duplicate_option_text(h,bytes(text)) } else { ptr::null_mut() };
        }
        let mut buffer = *w.first_buffer();
        while !buffer.is_null() {
            for entry in fields { ptr::write_bytes(field::<u8>(buffer,entry.value),0,entry.size); }
            let text = BufferRef::from_raw_unchecked(buffer).field(buf::SOFT_TABSTOP_TEXT);
            if !(*text).is_null() { free_option(h,*text); }
            *text = h.empty();
            let array = BufferRef::from_raw_unchecked(buffer).field(buf::SOFT_TABSTOPS);
            free((*array).cast());
            *array = ptr::null_mut();
            buffer = BufferRef::from_raw_unchecked(buffer).read(buf::NEXT);
        }
        *globals[0] = 0;
        *globals[1] = 0;
        if *globals[2] != 0 { w.status_redraw_all(); }
        *globals[2] = 0;
        *globals[3] = 0;
        for entry in fields { ptr::write_bytes(entry.global.cast::<u8>(),0,entry.size); }
        let text = crate::options::retired::reovim_paste_strings(0);
        if !(*text).is_null() { free_option(h,*text); }
        *text = h.empty();
    } else if PASTE_STATE[0].load(Ordering::Relaxed) != 0 {
        let mut buffer = *w.first_buffer();
        while !buffer.is_null() {
            for entry in fields { ptr::copy_nonoverlapping(field::<u8>(buffer,entry.saved),field::<u8>(buffer,entry.value),entry.size); }
            let text = BufferRef::from_raw_unchecked(buffer).field(buf::SOFT_TABSTOP_TEXT);
            if !(*text).is_null() { free_option(h,*text); }
            let saved = BufferRef::from_raw_unchecked(buffer).read(buf::SOFT_TABSTOP_SAVED);
            *text = if saved.is_null() { h.empty() } else { duplicate_option_text(h,bytes(saved)) };
            let array = BufferRef::from_raw_unchecked(buffer).field(buf::SOFT_TABSTOPS);
            free((*array).cast());
            if !(*text).is_null() && *text != h.empty() { crate::upcalls_l3::reovim_upcall_l3_tabstop_set(*text,array); }
            else { *array = ptr::null_mut(); }
            buffer = BufferRef::from_raw_unchecked(buffer).read(buf::NEXT);
        }
        *globals[0] = PASTE_STATE[1].load(Ordering::Relaxed);
        *globals[1] = PASTE_STATE[2].load(Ordering::Relaxed);
        if *globals[2] != PASTE_STATE[3].load(Ordering::Relaxed) { w.status_redraw_all(); }
        *globals[2] = PASTE_STATE[3].load(Ordering::Relaxed);
        *globals[3] = PASTE_STATE[4].load(Ordering::Relaxed);
        for index in [3,4,2,0,1] {
            let entry = &fields[index];
            ptr::copy_nonoverlapping(entry.saved_global.cast::<u8>(),entry.global.cast(),entry.size);
        }
        let text = crate::options::retired::reovim_paste_strings(0);
        if !(*text).is_null() { free_option(h,*text); }
        let saved = *crate::options::retired::reovim_paste_strings(1);
        *text = if saved.is_null() { h.empty() } else { duplicate_option_text(h,bytes(saved)) };
    }
    PASTE_STATE[0].store(*globals[4], Ordering::Relaxed);
    reovim_didset_options_sctx(3,crate::options::retired::reovim_dependent_option_indices(1),h);
    ptr::null()
});

export!(reovim_showoneopt, (option:*mut c_void,flags:i32) -> (), h, {
    let silent = *OPTION_SILENT;
    *OPTION_SILENT = false;
    *OPTION_INFO_MESSAGE = true;
    let w = &*h.windows();
    let variable = reovim_get_varp_scope_from(option,flags,*w.current_buf(),*w.current_win(),h);
    let boolean = load::<i32>(option,OPTION_TYPE) == 0;
    let prefix = if boolean && (if variable == BufferRef::from_raw_unchecked(*w.current_buf()).field(buf::CHANGED).cast::<c_void>() {
        !h.buffer_is_changed()
    } else { *variable.cast::<i32>() == 0 }) { c"no" }
        else if boolean && *variable.cast::<i32>() < 0 { c"--" } else { c"  " };
    crate::value::window::eval_retired::msg_puts(prefix.as_ptr().cast());
    crate::value::window::eval_retired::msg_puts(load(option,OPTION_NAME));
    if !boolean {
        h.message_character(61);
        reovim_option_value2string(option,flags,h);
        if *h.name_buffer() != 0 { h.message_text(h.name_buffer(),bytes(h.name_buffer()).len() as i32,0,false); }
    }
    *OPTION_SILENT = silent;
    *OPTION_INFO_MESSAGE = false;
});
export!(reovim_showoptions, (all:bool,flags:i32) -> (), h, {
    let w = &*h.windows();
    let mut items = Vec::with_capacity(OPTION_COUNT);
    crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast(), h.messages());
    let title = crate::options::retired::translate(if flags & 1 != 0 { c"\n--- Global option values ---".as_ptr().cast() } else if flags & 2 != 0 { c"\n--- Local option values ---".as_ptr().cast() } else { c"\n--- Options ---".as_ptr().cast() });
    crate::message::reovim_msg_puts_title(title, h.messages());
    for run in 1..=2 {
        if *w.buffer_interrupt() { break; }
        items.clear();
        for index in 0..OPTION_COUNT as i32 {
            let option = lifecycle::reovim_get_option(index);
            let name = load::<*mut u8>(option,OPTION_NAME);
            if w.list_message_filtered(name) { continue; }
            let variable = if flags & 3 != 0 {
                if option_single_scope(h,index,0) { ptr::null_mut() }
                else { reovim_get_varp_scope_from(option,flags,*w.current_buf(),*w.current_win(),h) }
            } else { reovim_get_varp_from(option,*w.current_buf(),*w.current_win(),h) };
            if variable.is_null() || (!all && reovim_optval_default(index,variable,h) != 0) { continue; }
            let length = if flags & 0x20 != 0 { *w.columns() }
                else if load::<i32>(option,OPTION_TYPE) == 0 { 1 }
                else {
                    reovim_option_value2string(option,flags,h);
                    let mut text = h.name_buffer();
                    let mut width = 0;
                    while *text != 0 { width += crate::options::retired::ptr2cells(text); text = text.add(h.cluster_length(text) as usize); }
                    bytes(name).len() as i32 + width + 1
                };
            if (length <= 17 && run == 1) || (length > 17 && run == 2) { items.push(option); }
        }
        let rows = if run == 1 {
            let columns = (*w.columns()/20).max(1);
            (items.len() as i32+columns-1)/columns
        } else { items.len() as i32 };
        for row in 0..rows {
            if *w.buffer_interrupt() { break; }
            h.message_character(10);
            if *w.buffer_interrupt() { break; }
            let mut column = 0;
            let mut index = row as usize;
            while index < items.len() {
                h.message_advance(column);
                reovim_showoneopt(items[index],flags,h);
                column += 20;
                index += rows as usize;
            }
            w.buffer_poll();
        }
    }
});
export!(reovim_do_one_set_option, (flags:i32,argument:*mut *mut u8,shown:*mut bool,error_buffer:*mut u8,capacity:usize,error:*mut *const u8) -> (), h, {
    let prefix = reovim_get_option_prefix(argument,h);
    let initial = *argument;
    let mut index = -1;
    let end = reovim_find_option_end(initial,&mut index,h);
    if index == -1 {
        if !!reovim_find_tty_option_end(initial, h).is_null() { *error = h.unknown_option_error(); }
        return;
    }
    let after = *end;
    let mut text = crate::text::reovim_text_skipwhite(end);
    let operation = reovim_get_op(text,h);
    if operation != 0 { text = text.add(1); }
    let next = *text;
    let option = lifecycle::reovim_get_option(index);
    let option_flags = load::<u32>(option,OPTION_FLAGS);
    let w = &*h.windows();
    let variable = reovim_get_varp_scope_from(option,flags,*w.current_buf(),*w.current_win(),h);
    if reovim_validate_opt_idx(*w.current_win(),index,flags,option_flags,prefix,error,h) == 0 { return; }
    if matches!(next,b'?' | b'=' | b':' | b'!' | b'&' | b'<') {
        *argument = text;
        if next == b'&' && bytes(text).get(1..3) == Some(b"vi") {
            *argument = text.add(if *text.add(3) == b'm' { 3 } else { 2 });
        }
        if matches!(next,b'?' | b'!' | b'&' | b'<') && *(*argument).add(1) != 0
            && !matches!(*(*argument).add(1),b' ' | b'\t') { *error = h.option_trailing_error(); return; }
    }
    let boolean = load::<i32>(option,OPTION_TYPE) == 0;
    if next == b'?' || (prefix == 1 && !matches!(next,b'=' | b':' | b'&' | b'<') && !boolean) {
        if *shown { h.message_character(10); }
        else { crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast(), h.messages()); crate::upcalls_l4_eval::reovim_upcall_l4e_gotocmdline(true); *shown = true; }
        reovim_showoneopt(option,flags,h);
        if *OPTION_VERBOSE > 0 {
            if variable == load::<*mut c_void>(option,OPTION_VAR) {
                crate::options::retired::last_set_msg(load(option,OPTION_CONTEXT));
            } else {
                let scopes = load::<u8>(option,OPTION_SCOPES);
                let indices = field::<isize>(option,OPTION_SCOPE_INDICES);
                if scopes & 2 != 0 {
                    crate::options::retired::last_set_msg(WindowRef::from_raw_unchecked(*w.current_win()).field(win::SCRIPT_CONTEXTS).offset(*indices.add(1)).read());
                } else if scopes & 4 != 0 {
                    crate::options::retired::last_set_msg(BufferRef::from_raw_unchecked(*w.current_buf()).field(buf::SCRIPT_CONTEXTS).offset(*indices.add(2)).read());
                }
            }
        }
        if next != b'?' && next != 0 && !matches!(after,b' ' | b'\t') { *error = h.option_trailing_error(); }
        return;
    }
    if boolean {
        if matches!(next,b'=' | b':') { *error = h.invalid_argument(); return; }
        if !matches!(next,b'!' | b'&' | b'<') && next != 0 && !matches!(after,b' ' | b'\t') {
            *error = h.option_trailing_error();
            return;
        }
    } else if !matches!(next,b'=' | b':' | b'&' | b'<') { *error = h.invalid_argument(); return; }
    let value = reovim_get_option_newval(index,flags,prefix,argument,next as i32,operation,option_flags,variable,error_buffer,capacity,error,h);
    if value.kind == -1 || !(*error).is_null() { return; }
    *error = reovim_set_option(index,value,flags,0,false,operation == 0,error_buffer,capacity,h);
});
export!(reovim_do_set, (argument:*mut u8,flags:i32) -> i32, h, {
    let mut argument=argument;
    let mut shown = false;
    if *argument == 0 { reovim_showoptions(false,flags,h); shown = true; }
    else {
        while *argument != 0 {
            if bytes(argument).starts_with(b"all") && !(*argument.add(3)).is_ascii_alphabetic() && flags & 4 == 0 {
                argument = argument.add(3);
                if *argument == b'&' {
                    argument = argument.add(1);
                    reovim_set_options_default(flags,h);
                    reovim_didset_options(h);
                    reovim_didset_options2(h);
                    reovim_ui_refresh_options();
                    h.all_redraw(50);
                } else { reovim_showoptions(true,flags,h); shown = true; }
            } else {
                let start = argument;
                let mut error = ptr::null();
                let mut buffer = [0u8;80];
                reovim_do_one_set_option(flags,&mut argument,&mut shown,buffer.as_mut_ptr(),buffer.len(),&mut error,h);
                for _ in 0..2 {
                    argument = argument.add(parse::skip_option_argument_bytes(bytes(argument)));
                    if *argument != b'=' { break; }
                }
                if !error.is_null() {
                    let offset = snprintf(h.io_buffer(), IO_CAPACITY, c"%s".as_ptr().cast(), crate::options::retired::translate(error)) as isize + 2;
                    let length = argument.offset_from(start);
                    if offset+length < IO_CAPACITY as isize {
                        *h.io_buffer().offset(offset-2) = b':';
                        *h.io_buffer().offset(offset-1) = b' ';
                        ptr::copy(start,h.io_buffer().offset(offset),length as usize);
                        *h.io_buffer().offset(offset+length) = 0;
                    }
                    crate::upcalls_l4_eval::reovim_upcall_l4e_t_trans_characters(h.io_buffer(),IO_CAPACITY as i32);
                    *(*h.windows()).no_wait_return() += 1;
                    crate::options::retired::error_message(h.io_buffer());
                    *(*h.windows()).no_wait_return() -= 1;
                    return 0;
                }
            }
            argument = crate::text::reovim_text_skipwhite(argument);
        }
    }
    if *OPTION_SILENT && shown {
        *OPTION_SILENT = false;
        *OPTION_INFO_MESSAGE = true;
        h.message_character(10);
        *OPTION_SILENT = true;
        *OPTION_INFO_MESSAGE = false;
    }
    1
});
option_cb!(#[unsafe(no_mangle)] ex_set, (command:*mut c_void) -> (), h, {
    let index = load::<i32>(command,EX_COMMAND_INDEX);
    let mut flags = if index == SETLOCAL_COMMAND { 2 } else if index == SETGLOBAL_COMMAND { 1 } else { 0 };
    if load::<i32>(command,crate::options::EX_FORCE) != 0 { flags |= 0x20; }
    reovim_do_set(load(command,crate::value::window::EX_ARGUMENT),flags,h);
});

export!(reovim_did_set_cedit, (_arguments:*mut OptionSet) -> *const u8, h, {
    let value = *CMDLINE_EDIT_OPTION;
    if *value == 0 { *crate::upcalls_l4_eval::reovim_upcall_l4e_cmdline_edit_key() = -1; }
    else {
        let key = reovim_string_to_key(value,h);
        if key == 0 || crate::options::retired::vim_isprintc(key) { return h.invalid_argument(); }
        *crate::upcalls_l4_eval::reovim_upcall_l4e_cmdline_edit_key() = key;
    }
    ptr::null()
});

// These short accessors support migrated option callers and are not counted as new bodies.
export!(reovim_was_set_insecurely, (window:*mut c_void,index:i32,flags:i32) -> i32, h, {
    debug_assert_ne!(index,-1);
    i32::from(*reovim_insecure_flag(window,index,flags,h) & (1<<18) != 0)
});
export!(reovim_option_is_global_only, (index:i32) -> bool, h, {
    index != -1 && load::<u8>(lifecycle::reovim_get_option(index),OPTION_SCOPES).is_power_of_two() && reovim_option_has_scope(index,0)
});
export!(reovim_option_is_window_local, (index:i32) -> bool, h, {
    index != -1 && load::<u8>(lifecycle::reovim_get_option(index),OPTION_SCOPES).is_power_of_two() && reovim_option_has_scope(index,1)
});
option_safe!(reovim_get_equalprg, () -> *mut u8, h, {
    let value = load::<*mut u8>(*(*h.windows()).current_buf(),BUFFER_EQUAL_PROGRAM);
    if *value == 0 { *EQUAL_PROGRAM_GLOBAL } else { value }
});
export!(reovim_get_findfunc, () -> *mut u8, h, {
    let value = load::<*mut u8>(*(*h.windows()).current_buf(),BUFFER_FIND_FUNCTION);
    if *value == 0 { *FIND_FUNCTION_GLOBAL } else { value }
});
export!(reovim_get_flp_value, (buffer:*mut c_void) -> *mut u8, h, {
    let value = BufferRef::from_raw_unchecked(buffer).read(buf::FORMATLIST);
    if value.is_null() || *value == 0 { *FORMATLIST_GLOBAL } else { value }
});

#[repr(C)]
pub struct OptionFoldField {
    pub index: i32,
    pub offset: usize,
}
export!(reovim_put_set, (stream:*mut c_void,command:*mut u8,index:i32,variable:*mut c_void) -> i32, h, {
    let value = reovim_optval_from_varp(index,variable,h);
    let option = lifecycle::reovim_get_option(index);
    let name = load::<*mut u8>(option,OPTION_NAME);
    let flags = load::<u32>(option,OPTION_FLAGS);
    if global_local_option(h,index) && variable != load::<*mut c_void>(option,OPTION_VAR)
        && reovim_optval_equal(value,reovim_get_option_unset_value(index,h),h) { return 1; }
    match value.kind {
        -1 => std::process::abort(),
        0 => {
            debug_assert_ne!(value.data.boolean,-1);
            let prefix = if value.data.boolean > 0 { c"" } else { c"no" };
            if h.option_write_header(stream,0,command,name,prefix.as_ptr().cast()) < 0 { return 0; }
        },
        1 => {
            if h.option_write_header(stream,1,command,name,ptr::null()) < 0 { return 0; }
            let mut character = 0;
            if reovim_wc_use_keyname(variable,&mut character,h) != 0 {
                let text = crate::keycodes::reovim_get_special_key_name(character as i32,0,h.keys());
                if fputs(text,stream) < 0 { return 0; }
            } else if { let mut _nbuf = [0u8; 32]; parse::format_i64_cstr(&mut _nbuf, value.data.number); fputs(_nbuf.as_ptr(), stream) } < 0 { return 0; }
        },
        2 => {
            if h.option_write_header(stream,1,command,name,ptr::null()) < 0 { return 0; }
            let text = value.data.string.data;
            if !text.is_null() {
                if flags & 1 != 0 {
                    let size = bytes(text).len()+1;
                    let buffer = crate::options::retired::xmalloc(size);
                    crate::environment::reovim_home_replace(false, text, buffer, size, false);
                    if size >= PATH_CAPACITY && flags & OPTION_COMMA != 0 && bytes(text).contains(&b',') {
                        let part = crate::options::retired::xmalloc(size);
                        let mut valid = crate::upcalls_l4_eval::reovim_upcall_l4e_put_eol(stream) != 0;
                        let mut next = buffer;
                        while valid && *next != 0 {
                            if h.option_write_header(stream,2,command,name,ptr::null()) < 0 { valid = false; break; }
                            reovim_copy_option_part(&mut next,part,size,c",".as_ptr().cast_mut().cast(),h);
                            valid = crate::upcalls_l5_input::reovim_upcall_l5i_map_put_escstr(stream,part,2) != 0 && crate::upcalls_l4_eval::reovim_upcall_l4e_put_eol(stream) != 0;
                        }
                        crate::allocation::xfree(buffer.cast());
                        crate::allocation::xfree(part.cast());
                        return i32::from(valid);
                    }
                    let valid = crate::upcalls_l5_input::reovim_upcall_l5i_map_put_escstr(stream,buffer,2) != 0;
                    crate::allocation::xfree(buffer.cast());
                    if !valid { return 0; }
                } else if crate::upcalls_l5_input::reovim_upcall_l5i_map_put_escstr(stream,text,2) == 0 { return 0; }
            }
        },
        _ => {},
    }
    i32::from(crate::upcalls_l4_eval::reovim_upcall_l4e_put_eol(stream) >= 0)
});
export!(reovim_makefoldset, (stream:*mut c_void) -> i32, h, {
    for entry in core::slice::from_raw_parts(OPTION_FOLD_FIELDS,8) {
        if reovim_put_set(stream,c"setlocal".as_ptr().cast_mut().cast(),entry.index,field(*(*h.windows()).current_win(),entry.offset),h) == 0 { return 0; }
    }
    1
});
export!(reovim_makeset, (stream:*mut c_void,flags:i32,local_only:i32) -> i32, h, {
    for priority in [true,false] {
        for index in 0..OPTION_COUNT as i32 {
            let option = lifecycle::reovim_get_option(index);
            let option_flags = load::<u32>(option,OPTION_FLAGS);
            if option_flags & (1<<4) != 0 || priority != (option_flags & (1<<19) != 0) { continue; }
            if reovim_option_is_global_only(index,h) && flags & 1 == 0 { continue; }
            if flags & 1 != 0 && option_flags & (1<<16) != 0 { continue; }
            let w = &*h.windows();
            let mut variable = reovim_get_varp_scope_from(option,flags,*w.current_buf(),*w.current_win(),h);
            if variable.is_null() || (flags & 1 != 0 && reovim_optval_default(index,variable,h) != 0) { continue; }
            let option_variable = load::<*const c_void>(option,OPTION_VAR);
            if flags & 0x80 != 0 && (option_variable == *h.option_completion_variables().add(7) || option_variable == *h.option_completion_variables().add(6)) { continue; }
            let mut round = 2;
            let mut local = ptr::null_mut();
            if reovim_option_is_window_local(index,h) {
                if flags & 2 == 0 { continue; }
                if flags & 1 == 0 && local_only == 0 {
                    let fresh = reovim_get_varp_scope_from(option,1,*w.current_buf(),*w.current_win(),h);
                    if reovim_optval_default(index,fresh,h) == 0 { round = 1; local = variable; variable = fresh; }
                }
            }
            while round <= 2 {
                let command = if round == 1 || flags & 1 != 0 { c"set" } else { c"setlocal" };
                let guarded = index == *OPTION_GUARD_INDICES || index == *OPTION_GUARD_INDICES.add(1);
                if guarded && (h.option_write_header(stream,3,ptr::null(),load(option,OPTION_NAME),*variable.cast::<*mut u8>()) < 0 || crate::upcalls_l4_eval::reovim_upcall_l4e_put_eol(stream)<0) { return 0; }
                if reovim_put_set(stream,command.as_ptr().cast_mut().cast(),index,variable,h) == 0 { return 0; }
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
unsafe fn buffer_option_context(_h: &OptionHost, buffer: *mut c_void, offset: usize, index: i32) {
    unsafe {
        *field::<OptionContext>(buffer, offset) =
            load(lifecycle::reovim_get_option(index), OPTION_CONTEXT);
    }
}
unsafe fn apply_buffer_option_operations(h: &OptionHost, buffer: *mut c_void) {
    unsafe {
        let mut count = 0;
        let operations = crate::options::retired::reovim_buffer_option_operations(&mut count);
        for operation in core::slice::from_raw_parts(operations, count) {
            let destination = field::<u8>(buffer, operation.offset);
            match operation.kind {
                0 => ptr::copy_nonoverlapping(
                    operation.source.cast::<u8>(),
                    destination,
                    operation.size,
                ),
                1 => {
                    *destination.cast::<*mut u8>() =
                        duplicate_option_text(h, bytes(*operation.source.cast::<*mut u8>()))
                }
                2 => buffer_option_context(h, buffer, operation.offset, operation.index),
                3 => *destination.cast::<*mut u8>() = h.empty(),
                4 => match operation.size {
                    1 => *destination = operation.constant as u8,
                    2 => *destination.cast::<i16>() = operation.constant as i16,
                    4 => *destination.cast::<i32>() = operation.constant as i32,
                    8 => *destination.cast::<i64>() = operation.constant,
                    _ => unreachable!(),
                },
                5 => crate::options::retired::reovim_buffer_option_callback(
                    operation.constant as i32,
                    buffer,
                ),
                6 => {
                    if *BUFFER_SWAP_FLAGS & BUFFER_NO_SWAP != 0 {
                        ptr::write_bytes(destination, 0, operation.size);
                    } else {
                        ptr::copy_nonoverlapping(
                            operation.source.cast::<u8>(),
                            destination,
                            operation.size,
                        );
                        buffer_option_context(h, buffer, BUFFER_SWAP_CONTEXT, operation.index);
                    }
                }
                7 => {
                    let value = *operation.source.cast::<*mut u8>();
                    if !value.is_null() && value != h.empty() {
                        crate::upcalls_l3::reovim_upcall_l3_tabstop_set(value, destination.cast());
                    } else {
                        *destination.cast::<*mut i32>() = ptr::null_mut();
                    }
                }
                8 => {
                    let value = *operation.source.cast::<*mut u8>();
                    *destination.cast::<*mut u8>() = if value.is_null() {
                        ptr::null_mut()
                    } else {
                        duplicate_option_text(h, bytes(value))
                    };
                }
                9 => *destination.cast::<i16>() |= operation.constant as i16,
                _ => unreachable!(),
            }
        }
    }
}
unsafe fn copy_buffer_tabstops(buffer: *mut c_void) {
    unsafe {
        let value = *VARIABLE_TABSTOPS_GLOBAL;
        let array = BufferRef::from_raw_unchecked(buffer).field(buf::TABSTOPS);
        if !value.is_null() && *value != 0 && (*array).is_null() {
            crate::upcalls_l3::reovim_upcall_l3_tabstop_set(value, array);
        } else {
            *array = ptr::null_mut();
        }
    }
}
export!(reovim_buf_copy_options, (buffer:*mut c_void,flags:i32) -> (), h, {
    let w = &*h.windows();
    let cpoptions = *w.buffer_cpoptions();
    let mut should_copy = true;
    let mut did_keyword = false;
    if !cpoptions.is_null() {
        let initialized = BufferRef::from_raw_unchecked(buffer).read(buf::OPTIONS_INITIALIZED);
        let cpo = bytes(cpoptions);
        if (!cpo.contains(&b'S') || flags & 1 == 0) && (initialized || (flags & 1 == 0 && cpo.contains(&b's'))) { should_copy = false; }
        if should_copy || flags & 2 != 0 {
            ptr::write_bytes(BufferRef::from_raw_unchecked(buffer).field(buf::SCRIPT_CONTEXTS).cast::<u8>(),0,BUFFER_CONTEXT_BYTES);
            let preserve_help = (flags & 4 != 0 && BufferRef::from_raw_unchecked(buffer).read(buf::HELP)) || initialized;
            let saved_keywords = if preserve_help {
                let slot = BufferRef::from_raw_unchecked(buffer).field(buf::KEYWORD_OPTION);
                let value = *slot; *slot = ptr::null_mut(); value
            } else { ptr::null_mut() };
            crate::value::window::reovim_free_buf_options(buffer,!initialized,h.windows());
            if !initialized {
                *BufferRef::from_raw_unchecked(buffer).field(buf::READONLY) = 0;
                *BufferRef::from_raw_unchecked(buffer).field(buf::ENCODING) = duplicate_option_text(h,bytes(*FILE_ENCODING));
                let format = match **h.fileformats() {
                    b'm' => c"mac".as_ptr().cast(),b'd' => c"dos".as_ptr().cast(),b'u' => c"unix".as_ptr().cast(),_ => *FILEFORMAT_GLOBAL,
                };
                *BufferRef::from_raw_unchecked(buffer).field(buf::FORMAT) = duplicate_option_text(h,bytes(format));
                *BufferRef::from_raw_unchecked(buffer).field(buf::HIDDEN) = h.empty();
                *BufferRef::from_raw_unchecked(buffer).field(buf::TYPE) = h.empty();
            }
            apply_buffer_option_operations(h,buffer);
            if preserve_help {
                *BufferRef::from_raw_unchecked(buffer).field(buf::KEYWORD_OPTION) = saved_keywords;
                copy_buffer_tabstops(buffer);
            } else {
                *BufferRef::from_raw_unchecked(buffer).field(buf::KEYWORD_OPTION) = duplicate_option_text(h,bytes(*KEYWORD_GLOBAL));
                buffer_option_context(h,buffer,*BUFFER_HELP_CONTEXTS,*BUFFER_HELP_INDICES);
                did_keyword = true;
                *BufferRef::from_raw_unchecked(buffer).field(buf::TABSTOP_VALUE) = *BUFFER_TABSTOP_GLOBAL;
                buffer_option_context(h,buffer,*BUFFER_HELP_CONTEXTS.add(1),*BUFFER_HELP_INDICES.add(1));
                *BufferRef::from_raw_unchecked(buffer).field(buf::TABSTOP_TEXT) = duplicate_option_text(h,bytes(*VARIABLE_TABSTOPS_GLOBAL));
                buffer_option_context(h,buffer,*BUFFER_HELP_CONTEXTS.add(2),*BUFFER_HELP_INDICES.add(2));
                copy_buffer_tabstops(buffer);
                *BufferRef::from_raw_unchecked(buffer).field(buf::HELP) = false;
                if *BufferRef::from_raw_unchecked(buffer).read(buf::TYPE) == b'h' { reovim_clear_string_option(BufferRef::from_raw_unchecked(buffer).field(buf::TYPE),h); }
                *BufferRef::from_raw_unchecked(buffer).field(buf::MODIFIABLE) = *MODIFIABLE_GLOBAL;
                buffer_option_context(h,buffer,*BUFFER_HELP_CONTEXTS.add(3),*BUFFER_HELP_INDICES.add(3));
            }
        }
        if should_copy { *BufferRef::from_raw_unchecked(buffer).field(buf::OPTIONS_INITIALIZED) = true; }
    }
    reovim_check_buf_options(buffer,h);
    if did_keyword { crate::upcalls_l4_eval::reovim_upcall_l4e_t_buf_init_chartab(buffer,false); }
});

pub use consts::*;
pub(crate) use refs::*;

impl OptionHost {
    #[inline]
    pub unsafe fn set_mouse(&self) {
        // SAFETY: Caller obeys L5 cursor `setmouse` contract.
        unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_setmouse() }
    }
    #[inline]
    pub unsafe fn search_cursor_character(&self) -> i32 {
        // SAFETY: Caller obeys L5 cursor `gchar_cursor` contract.
        unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_gchar_cursor() }
    }
    #[inline]
    pub unsafe fn search_cursor_text(&self) -> *mut u8 {
        // SAFETY: Caller obeys L5 cursor `get_cursor_pos_ptr` contract.
        unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_get_cursor_pos_ptr() }
    }
    #[inline]
    pub unsafe fn search_changed_line(&self, a0: *mut c_void) {
        // SAFETY: Caller obeys L5 cursor `changed_cline_bef_curs` contract.
        unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_cline_bef_curs(a0) }
    }
    pub unsafe fn search_column_advance(&self, a0: *mut c_void, a1: i32) -> i32 {
        // SAFETY: Caller obeys L5 cursor coladvance ABI contract.
        unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_coladvance(a0, a1) }
    }
    #[inline]
    pub unsafe fn cmdwin_valid_window(&self, a0: *mut c_void) -> bool {
        // SAFETY: Caller passes valid window pointer; `self.windows()` is process-lifetime.
        unsafe { crate::value::window::control::valid_window(&*self.windows(), a0) }
    }
    #[inline]
    pub unsafe fn cmdwin_last_window(&self, a0: *mut c_void) -> bool {
        // SAFETY: Caller passes valid window pointer; `self.windows()` is process-lifetime.
        unsafe { crate::value::window::control::last_window(&*self.windows(), a0) }
    }
}

/// An `OptionHost` with null tables and aborting callbacks, for kernels that read only the
/// fields a test fills (the C harnesses installed the same `forbidden` callbacks).
#[doc(hidden)]
pub fn inert_option_host() -> OptionHost {
    OptionHost(0)
}

/// Retired `tests/options_layout.c` (OptVal/String) and `tests/options_equal_bench.c` contracts.
#[cfg(test)]
mod optval_tests {
    use super::{OptionData, OptionString, OptionValue, reovim_optval_equal};

    /// The pinned `optval_equal` body of `option.c`, including `strnequal`'s first-NUL stop.
    fn pinned_equal(a: OptionValue, b: OptionValue) -> bool {
        unsafe {
            if a.kind != b.kind {
                return false;
            }
            match a.kind {
                -1 => true,
                0 => a.data.boolean == b.data.boolean,
                1 => a.data.number == b.data.number,
                _ => {
                    let (x, y) = (a.data.string, b.data.string);
                    if x.size != y.size {
                        return false;
                    }
                    if x.data == y.data {
                        return true;
                    }
                    for i in 0..x.size {
                        let (l, r) = (*x.data.add(i), *y.data.add(i));
                        if l != r {
                            return false;
                        }
                        if l == 0 {
                            return true;
                        }
                    }
                    true
                }
            }
        }
    }

    fn string(data: *const u8, size: usize) -> OptionValue {
        OptionValue {
            kind: 2,
            data: OptionData {
                string: OptionString {
                    data: data.cast_mut(),
                    size,
                },
            },
        }
    }

    fn compare(a: OptionValue, b: OptionValue) {
        let host = super::inert_option_host();
        assert_eq!(
            unsafe { reovim_optval_equal(a, b, &host) },
            pinned_equal(a, b)
        );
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
    fn scalar_values_match_pinned_body() {
        for kind in -1..=1 {
            for value in 0..2i64 {
                let x = OptionValue {
                    kind,
                    data: OptionData { number: value },
                };
                let y = OptionValue {
                    kind,
                    data: OptionData { number: 1 - value },
                };
                compare(x, y);
                compare(x, x);
                compare(x, string(c"".as_ptr().cast(), 0));
            }
        }
    }

    #[test]
    fn strings_match_pinned_body_with_early_nul() {
        let mut a = vec![b'a'; 300];
        let mut b = vec![b'a'; 300];
        compare(string(core::ptr::null(), 0), string(a.as_ptr(), 0));
        for len in 0..=160 {
            for end in 0..=len {
                a.fill(b'a');
                b.fill(b'a');
                a[end] = 0;
                b[end] = 0;
                for flip in 0..len {
                    b[flip] ^= 1;
                    compare(string(a.as_ptr(), len), string(b.as_ptr(), len));
                    b[flip] ^= 1;
                }
                compare(string(a.as_ptr(), len), string(b.as_ptr(), len));
                compare(string(a.as_ptr(), len), string(a.as_ptr(), len));
                compare(string(a.as_ptr(), len), string(b.as_ptr(), len + 1));
            }
        }
    }

    #[test]
    fn strings_stay_within_declared_size() {
        // Exact-size allocations stand in for the guard pages: nothing past `len` exists.
        for len in 1..=300 {
            let mut x = vec![b'a'; len];
            let mut y = vec![b'a'; len];
            compare(string(x.as_ptr(), len), string(y.as_ptr(), len));
            y[len - 1] = b'b';
            compare(string(x.as_ptr(), len), string(y.as_ptr(), len));
            x[0] = 0;
            y[0] = 0;
            compare(string(x.as_ptr(), len), string(y.as_ptr(), len));
        }
    }
}
