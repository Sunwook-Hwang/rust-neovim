//! Completion context parsing and display borrow the native expansion state.
pub mod ex_getln_retired;
pub mod retired;
use crate::options::{OptionHost, bytes, field, load};
use core::{ffi::c_void, ptr};
use std::cell::RefCell;

// Match only the requested prefix; stop before any read beyond the first NUL.
unsafe fn has_prefix(text: *const u8, prefix: &[u8]) -> bool {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        for (index, &expected) in prefix.iter().enumerate() {
            let actual = *text.add(index);
            if actual == 0 || actual != expected {
                return false;
            }
        }
        true
    }
}

macro_rules! internal {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Arguments and host storage must obey the original completion contract.
        pub unsafe extern "C" fn $name($($arg:$typ,)* host:*const OptionHost) -> $ret {
            // SAFETY: Caller upholds the C ABI completion host and argument invariants.
            unsafe {
                #[allow(unused_variables)]
                let $h = &*host;
                $body
            }
        }
    };
}
macro_rules! export {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Arguments and host storage must obey the original completion contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg:$typ,)* host:*const OptionHost) -> $ret {
            // SAFETY: Caller upholds the C ABI completion host and argument invariants.
            unsafe {
                #[allow(unused_variables)]
                let $h = &*host;
                $body
            }
        }
    };
}
unsafe fn context(h: &OptionHost, index: usize) -> i32 {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe { *h.completion_contexts().add(index) }
}
unsafe fn skipwhite(value: *const u8) -> *const u8 {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe { crate::text::reovim_text_skipwhite(value) }
}

export!(reovim_cmdline_fuzzy_completion_supported, (xp:*const c_void) -> bool, h, {
    let current = load::<i32>(xp.cast_mut(),crate::options::EXPAND_CONTEXT);
    let blocked = core::slice::from_raw_parts(h.fuzzy_blocked_contexts(),crate::options::FUZZY_BLOCKED_COUNT);
    !blocked.contains(&current) && *h.wildoption_flags() & crate::options::WILDOPTION_FUZZY != 0
});
export!(reovim_cmdline_fuzzy_complete, (text:*const u8) -> bool, h, {
    *h.wildoption_flags() & crate::options::WILDOPTION_FUZZY != 0 && *text != 0
});
export!(reovim_sort_func_compare, (left:*const c_void,right:*const c_void) -> i32, _h, {
    let left_byte = **left.cast::<*const u8>();
    let right_byte = **right.cast::<*const u8>();
    if left_byte != b'<' && right_byte == b'<' { return -1; }
    if left_byte == b'<' && right_byte != b'<' { return 1; }
    crate::text::reovim_sort_compare(left, right).signum()
});
export!(reovim_skip_wildmenu_char, (xp:*mut c_void,text:*const u8) -> i32, h, {
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    let menu = current == context(h,2) || current == context(h,3);
    if (crate::options::retired::rem_backslash(text) && current != context(h,0) && current != context(h,1))
        || (menu && (*text == b'\t' || (*text == b'\\' && *text.add(1) != 0))) {
        if load::<bool>(xp,crate::options::EXPAND_SHELL) && crate::options::retired::csh_like_shell() != 0
            && *text.add(1) == b'\\' && *text.add(2) == b'!' { return 2; }
        return 1;
    }
    0
});
export!(reovim_wildmenu_match_len, (xp:*mut c_void,text:*const u8) -> i32, h, {
    let mut text=text;
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    if (current == context(h,2) || current == context(h,3)) && h.menu_separator(text) {
        return 1;
    }
    let mut width = 0;
    while *text != 0 {
        text = text.add(reovim_skip_wildmenu_char(xp,text,h) as usize);
        width += crate::options::retired::ptr2cells(text);
        text = text.add(h.cluster_length(text) as usize);
    }
    width
});
export!(reovim_showmatches_gettail, (text:*mut u8,eager:bool) -> *mut u8, h, {
    let mut tail = text;
    let mut value = text;
    let mut separator = false;
    while *value != 0 {
        if *value == b'/' {
            if eager { tail = value.add(1); } else { separator = true; }
        } else if separator {
            tail = value;
            separator = false;
        }
        value = value.add(h.cluster_length(value) as usize);
    }
    tail
});
export!(reovim_expand_showtail, (xp:*mut c_void) -> bool, h, {
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    if current != context(h,4) && current != context(h,5) && current != context(h,6) {
        return false;
    }
    let mut text = load::<*const u8>(xp,crate::options::EXPAND_PATTERN);
    let tail = crate::paths::retired::entry_path_tail(text);
    if text == tail { return false; }
    while text < tail {
        if crate::options::retired::rem_backslash(text) { text = text.add(1); }
        else if matches!(*text,b'*' | b'?' | b'[') { return false; }
        text = text.add(1);
    }
    true
});
export!(reovim_get_filetypecmd_arg, (_xp:*mut c_void,index:i32) -> *mut u8, h, {
    if index < 0 { return ptr::null_mut(); }
    let all = [c"indent".as_ptr(),c"plugin".as_ptr(),c"on".as_ptr(),c"off".as_ptr()];
    let entries: &[ *const core::ffi::c_char ] = match *crate::completion::retired::reovim_completion_selector(0) {
        0 => &all,
        1 => &all[1..],
        2 => &[all[0],all[2],all[3]],
        3 => &all[2..],
        _ => return ptr::null_mut(),
    };
    entries.get(index as usize).copied().unwrap_or(ptr::null()).cast_mut().cast()
});
export!(reovim_get_breakadd_arg, (_xp:*mut c_void,index:i32) -> *mut u8, h, {
    if !(0..=3).contains(&index) { return ptr::null_mut(); }
    let values = [c"expr".as_ptr(),c"file".as_ptr(),c"func".as_ptr(),c"here".as_ptr()];
    let selector = *crate::completion::retired::reovim_completion_selector(1);
    let position = if selector == 0 { index }
        else if (selector == 1 && index <= 2) || (selector != 1 && index <= 1) { index + 1 }
        else { return ptr::null_mut(); };
    values[position as usize].cast_mut().cast()
});
export!(reovim_map_wildopts_to_ewflags, (options:i32) -> i32, _h, {
    let mut flags = 1;
    for (option,flag) in [(1,4),(0x10,8),(0x20,0x10),(0x40,0x20),(0x800,0x200),(0x200,0x1000)] {
        if options & option != 0 { flags |= flag; }
    }
    flags
});
export!(reovim_set_context_in_filetype_cmd, (xp:*mut c_void,argument:*const u8) -> *const u8, h, {
    *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,7);
    *field::<*const u8>(xp,crate::options::EXPAND_PATTERN) = argument;
    *crate::completion::retired::reovim_completion_selector(0) = 0;
    let mut text = skipwhite(argument);
    if *text == 0 { return ptr::null(); }
    let mut value = 0;
    loop {
        if has_prefix(text, b"plugin") { value |= 1; text = skipwhite(text.add(6)); }
        else if has_prefix(text, b"indent") { value |= 2; text = skipwhite(text.add(6)); }
        else { break; }
    }
    if value & 3 == 3 { *crate::completion::retired::reovim_completion_selector(0) = 3; }
    else if value & 1 != 0 { *crate::completion::retired::reovim_completion_selector(0) = 2; }
    else if value & 2 != 0 { *crate::completion::retired::reovim_completion_selector(0) = 1; }
    *field::<*const u8>(xp,crate::options::EXPAND_PATTERN) = text;
    ptr::null()
});
export!(reovim_set_context_in_breakadd_cmd, (xp:*mut c_void,argument:*const u8,command:i32) -> *const u8, h, {
    *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,8);
    *field::<*const u8>(xp,crate::options::EXPAND_PATTERN) = argument;
    *crate::completion::retired::reovim_completion_selector(1) = if command == *h.completion_commands() { 0 }
        else if command == *h.completion_commands().add(1) { 1 } else { 2 };
    let mut text = skipwhite(argument);
    if *text == 0 { return ptr::null(); }
    let subcommand = text;
    if has_prefix(text, b"file ") || has_prefix(text, b"func ") {
        text = skipwhite(text.add(4));
        if (*text).is_ascii_digit() {
            while (*text).is_ascii_digit() { text = text.add(1); }
            if *text != b' ' {
                *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,9);
                return ptr::null();
            }
            text = skipwhite(text);
        }
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = if has_prefix(subcommand, b"file") {
            context(h,4)
        } else { context(h,10) };
        *field::<*const u8>(xp,crate::options::EXPAND_PATTERN) = text;
    } else if has_prefix(text, b"expr ") {
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,11);
        *field::<*const u8>(xp,crate::options::EXPAND_PATTERN) = skipwhite(text.add(5));
    }
    ptr::null()
});

export!(reovim_set_context_in_argopt, (xp:*mut c_void,argument:*const u8) -> *const u8, h, {
    let part = bytes(argument).iter().position(|&c| c == b'=');
    *field::<*const u8>(xp,crate::options::EXPAND_PATTERN) = part.map_or(argument,|index| argument.add(index+1));
    *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,14);
    ptr::null()
});
export!(reovim_set_context_in_lang_cmd, (xp:*mut c_void,argument:*const u8) -> *const u8, h, {
    let mut end = argument;
    while !matches!(*end,0 | b' ' | b'\t') { end = end.add(1); }
    if *end == 0 {
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,12);
        *field::<*const u8>(xp,crate::options::EXPAND_PATTERN) = argument;
    } else {
        let prefix = core::slice::from_raw_parts(argument,end.offset_from(argument) as usize);
        if [b"messages".as_slice(),b"ctype",b"time",b"collate"].iter().any(|word| word.starts_with(prefix)) {
            *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,13);
            *field::<*const u8>(xp,crate::options::EXPAND_PATTERN) = skipwhite(end);
        } else { *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,9); }
    }
    ptr::null()
});
export!(reovim_set_context_in_unlet_cmd, (xp:*mut c_void,argument:*const u8) -> *const u8, h, {
    let mut text = argument;
    for (index,&value) in bytes(argument).iter().enumerate() {
        if value == b' ' { text = argument.add(index+1); }
    }
    *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,15);
    if *text == b'$' {
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,16);
        text = text.add(1);
    }
    *field::<*const u8>(xp,crate::options::EXPAND_PATTERN) = text;
    ptr::null()
});
export!(reovim_set_context_in_scriptnames_cmd, (xp:*mut c_void,argument:*const u8) -> *const u8, h, {
    *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,9);
    *field::<*const u8>(xp,crate::options::EXPAND_PATTERN) = ptr::null();
    let text = skipwhite(argument);
    if (*text).is_ascii_digit() { return ptr::null(); }
    *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,17);
    *field::<*const u8>(xp,crate::options::EXPAND_PATTERN) = text;
    ptr::null()
});
export!(reovim_find_cmd_after_global_cmd, (argument:*const u8) -> *const u8, _h, {
    let mut argument=argument;
    let delimiter = *argument;
    if delimiter != 0 { argument = argument.add(1); }
    while *argument != 0 && *argument != delimiter {
        if *argument == b'\\' && *argument.add(1) != 0 { argument = argument.add(1); }
        argument = argument.add(1);
    }
    if *argument != 0 { argument.add(1) } else { ptr::null() }
});
export!(reovim_find_cmd_after_isearch_cmd, (xp:*mut c_void,argument:*const u8) -> *const u8, h, {
    let mut argument=argument;
    while (*argument).is_ascii_digit() { argument = argument.add(1); }
    argument = skipwhite(argument);
    if *argument != b'/' { return ptr::null(); }
    argument = argument.add(1);
    while *argument != 0 && *argument != b'/' {
        if *argument == b'\\' && *argument.add(1) != 0 { argument = argument.add(1); }
        argument = argument.add(1);
    }
    if *argument != 0 {
        argument = skipwhite(argument.add(1));
        if *argument == 0 || !matches!(*argument,b'|' | b'"' | b'\n') {
            *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,9);
        } else { return argument; }
    }
    ptr::null()
});
export!(reovim_find_cmd_after_substitute_cmd, (argument:*const u8) -> *const u8, h, {
    let mut argument=argument;
    let delimiter = *argument;
    if delimiter != 0 {
        argument = crate::regex::reovim_skip_regexp_ex(argument.add(1).cast_mut(),delimiter as i32,
            crate::options::reovim_magic_isset(h) as i32,ptr::null_mut(),ptr::null_mut(),ptr::null_mut(),&raw const crate::regex::reovim_regex_host);
        if *argument != 0 && *argument == delimiter {
            argument = argument.add(1);
            while *argument != 0 && *argument != delimiter {
                if *argument == b'\\' && *argument.add(1) != 0 { argument = argument.add(1); }
                argument = argument.add(1);
            }
            if *argument != 0 { argument = argument.add(1); }
        }
    }
    while *argument != 0 && !matches!(*argument,b'|' | b'"' | b'#') { argument = argument.add(1); }
    if *argument != 0 { argument } else { ptr::null() }
});
pub unsafe fn escape_text(h: &OptionHost, text: *const u8, characters: *const u8) -> *mut u8 {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        crate::text_unicode::reovim_text_escape(
            text,
            characters,
            92,
            false,
            crate::options::retired::rem_backslash,
            crate::options::retired::utf8proc_grapheme_break_stateful,
            *h.arabic_shape() != 0 && *h.terminal_bidi() == 0,
            crate::options::retired::xmalloc,
        )
    }
}
export!(reovim_wildescape, (xp:*mut c_void,text:*const u8,count:i32,files:*mut *mut u8) -> (), h, {
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    if [4,19,5,18,6,20].iter().any(|&index| current == context(h,index)) {
        let kind = if current == context(h,18) { 2 } else { 0 };
        for index in 0..count as usize {
            let file = files.add(index);
            let backslash = load::<i32>(xp,crate::options::EXPAND_BACKSLASH);
            if backslash & 2 != 0 {
                let characters = if backslash & 4 != 0 { c" ," } else { c" " };
                let escaped = escape_text(h,*file,characters.as_ptr().cast());
                crate::allocation::xfree((*file).cast());
                *file = escaped;
            } else if backslash & 4 != 0 && bytes(*file).contains(&b',') {
                let escaped = escape_text(h,*file,c",".as_ptr().cast());
                crate::allocation::xfree((*file).cast());
                *file = escaped;
            }
            let escaped = reovim_vim_strsave_fnameescape(*file,if load::<bool>(xp,crate::options::EXPAND_SHELL) { 1 } else { kind },h);
            crate::allocation::xfree((*file).cast());
            *file = escaped;
            if *text == b'\\' && *text.add(1) == b'~' && **file == b'~' {
                reovim_escape_fname(file,h);
            }
        }
        *field::<i32>(xp,crate::options::EXPAND_BACKSLASH) = 0;
        if **files == b'+' { reovim_escape_fname(files,h); }
    } else if current == context(h,21) {
        for index in 0..count as usize {
            let file = files.add(index);
            let escaped = escape_text(h,*file,c"\\|\"".as_ptr().cast());
            crate::allocation::xfree((*file).cast());
            *file = escaped;
        }
    }
});
export!(reovim_ExpandEscape, (xp:*mut c_void,text:*mut u8,count:i32,files:*mut *mut u8,options:i32) -> (), h, {
    if options & 2 != 0 { reovim_tilde_replace(text,count,files,h); }
    if options & 0x80 != 0 { reovim_wildescape(xp,text,count,files,h); }
});
export!(reovim_ExpandCleanup, (xp:*mut c_void) -> (), h, {
    let count = load::<i32>(xp,crate::options::EXPAND_FILE_COUNT);
    if count >= 0 {
        crate::paths::retired::entry_free_wild(count,load(xp,crate::options::EXPAND_FILES));
        *field::<i32>(xp,crate::options::EXPAND_FILE_COUNT) = -1;
    }
    let original = field::<*mut u8>(xp,crate::options::EXPAND_ORIGINAL);
    crate::allocation::xfree((*original).cast());
    *original = ptr::null_mut();
});
export!(reovim_find_longest_match, (xp:*mut c_void,options:i32) -> *mut u8, h, {
    let files = load::<*mut *mut u8>(xp,crate::options::EXPAND_FILES);
    let count = load::<i32>(xp,crate::options::EXPAND_FILE_COUNT);
    if count == 1 { return copy_text(h,*files); }
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    let ignore_case = *h.file_ignore_case() != 0 && [6,4,5,18].iter().any(|&index| current == context(h,index));
    let mut length = 0;
    while *(*files).add(length) != 0 {
        let first = (*files).add(length);
        let step = h.cluster_length(first) as usize;
        let mut initial = crate::utf8::reovim_utf_ptr2char(first);
        if ignore_case { initial = crate::value::mbyte::reovim_mb_tolower(initial,h.mbyte()); }
        let mut mismatch = false;
        for index in 1..count as usize {
            let mut character = crate::utf8::reovim_utf_ptr2char((*files.add(index)).add(length));
            if ignore_case { character = crate::value::mbyte::reovim_mb_tolower(character,h.mbyte()); }
            if initial != character { mismatch = true; break; }
        }
        if mismatch {
            if options & 8 == 0 { crate::options::retired::completion_beep(); }
            break;
        }
        length += step;
    }
    let result = crate::options::retired::xmalloc(length+1);
    ptr::copy_nonoverlapping(*files,result,length);
    *result.add(length) = 0;
    result
});

internal!(reovim_escape_fname, (filename:*mut *mut u8) -> (), h, {
    let length = bytes(*filename).len();
    let escaped = crate::options::retired::xmalloc(length+2);
    *escaped = b'\\';
    ptr::copy_nonoverlapping(*filename,escaped.add(1),length+1);
    crate::allocation::xfree((*filename).cast());
    *filename = escaped;
});
internal!(reovim_vim_strsave_fnameescape, (filename:*const u8,kind:i32) -> *mut u8, h, {
    let characters = match kind {
        1 => c" \t\n*?[{`$\\%#'\"|!<>();&",
        2 => c" \t\n*?[`$\\%#'\"|!<",
        _ => c" \t\n*?[{`$\\%#'\"|!<",
    };
    let mut escaped = escape_text(h,filename,characters.as_ptr().cast());
    if kind == 1 && crate::options::retired::csh_like_shell() != 0 {
        let replacement = escape_text(h,escaped,c"!".as_ptr().cast());
        crate::allocation::xfree(escaped.cast());
        escaped = replacement;
    }
    if matches!(*escaped,b'>' | b'+') || (*escaped == b'-' && *escaped.add(1) == 0) {
        reovim_escape_fname(&mut escaped,h);
    }
    escaped
});
internal!(reovim_tilde_replace, (pattern:*const u8,count:i32,files:*mut *mut u8) -> (), h, {
    if *pattern == b'~' && *pattern.add(1) == b'/' {
        for index in 0..count as usize {
            let file = files.add(index);
            let replacement = crate::value::window::eval_retired::reovim_buffer_replace_home(ptr::null_mut(),*file);
            crate::allocation::xfree((*file).cast());
            *file = replacement;
        }
    }
});

unsafe fn command_field<T>(h: &OptionHost, line: *mut c_void, index: usize) -> *mut T {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe { field(line, *h.cmdline_offsets().add(index)) }
}
unsafe fn command_load<T: Copy>(h: &OptionHost, line: *mut c_void, index: usize) -> T {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe { command_field::<T>(h, line, index).read() }
}
internal!(reovim_text_locked, () -> bool, h, {
    *h.cmdline_window_type() != 0 || h.expression_map_locked() || *h.text_lock() != 0
});
internal!(reovim_allbuf_locked, () -> bool, h, {
    if *h.all_buffer_lock() > 0 { crate::options::retired::error_message(h.locked_all_buffer_error()); true } else { false }
});
internal!(reovim_curbuf_locked, () -> bool, h, {
    if load::<i32>(*(*h.windows()).current_buf(),crate::options::BUFFER_READ_LOCK) > 0 {
        crate::options::retired::error_message(h.locked_buffer_error());
        true
    } else { reovim_allbuf_locked(h) }
});
internal!(reovim_text_or_buf_locked, () -> bool, h, {
    if reovim_text_locked(h) { crate::value::window::eval_retired::text_locked_msg(); true }
    else { reovim_curbuf_locked(h) }
});
internal!(reovim_get_ccline_ptr, () -> *mut c_void, h, {
    if *h.state() & crate::options::COMMAND_MODE == 0 { return ptr::null_mut(); }
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    if !command_load::<*mut u8>(h,line,0).is_null() { return line; }
    let previous = command_load::<*mut c_void>(h,line,19);
    if !previous.is_null() && !command_load::<*mut u8>(h,previous,0).is_null() { previous }
    else { ptr::null_mut() }
});
internal!(reovim_get_cmdline_type, () -> i32, h, {
    let line = reovim_get_ccline_ptr(h);
    if line.is_null() { return 0; }
    let character = command_load::<i32>(h,line,5);
    if character == 0 { if command_load::<i32>(h,line,13) != 0 { 64 } else { 45 } }
    else { character }
});
internal!(reovim_get_cmdline_str, () -> *mut u8, h, {
    if *h.cmdline_stars() > 0 { return ptr::null_mut(); }
    let line = reovim_get_ccline_ptr(h);
    if line.is_null() { return ptr::null_mut(); }
    let text = command_load::<*const u8>(h,line,0);
    let length = command_load::<i32>(h,line,2) as usize;
    let copy = crate::options::retired::xmalloc(length+1);
    ptr::copy_nonoverlapping(text,copy,length);
    *copy.add(length) = 0;
    copy
});
internal!(reovim_set_cmdline_pos, (position:i32) -> i32, h, {
    if reovim_get_ccline_ptr(h).is_null() { return 1; }
    *crate::completion::ex_getln_retired::c_reovim_cmdline_new_position() = position.max(0);
    0
});
internal!(reovim_alloc_cmdbuff, (length:i32) -> (), h, {
    let length = if length < 80 { 100 } else { length + 20 };
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    *command_field::<*mut u8>(h,line,0) = crate::options::retired::xmalloc(length as usize);
    *command_field::<i32>(h,line,1) = length;
});
internal!(reovim_dealloc_cmdbuff, () -> (), h, {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let text = command_field::<*mut u8>(h,line,0);
    crate::allocation::xfree((*text).cast());
    *text = ptr::null_mut();
    *command_field::<i32>(h,line,2) = 0;
    *command_field::<i32>(h,line,1) = 0;
});
internal!(reovim_realloc_cmdbuff, (length:i32) -> (), h, {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    if length < command_load::<i32>(h,line,1) { return; }
    let old = command_load::<*mut u8>(h,line,0);
    reovim_alloc_cmdbuff(length,h);
    let text = command_load::<*mut u8>(h,line,0);
    let used = command_load::<i32>(h,line,2);
    ptr::copy(old,text,used as usize);
    *text.add(used as usize) = 0;
    let expansion = command_load::<*mut c_void>(h,line,10);
    if !expansion.is_null() {
        let pattern = load::<*mut u8>(expansion,crate::options::EXPAND_PATTERN);
        let current = load::<i32>(expansion,crate::options::EXPAND_CONTEXT);
        if !pattern.is_null() && current != context(h,9) && current != crate::options::EXPAND_UNSUCCESSFUL {
            // Native completion can also use patterns outside cmdbuff; preserve integer address subtraction.
            let offset = (pattern.addr().wrapping_sub(old.addr()) as isize) as i32;
            if offset >= 0 && offset <= used { *field::<*mut u8>(expansion,crate::options::EXPAND_PATTERN) = text.add(offset as usize); }
        }
    }
    crate::allocation::xfree(old.cast());
});
internal!(reovim_correct_screencol, (index:i32,cells:i32,column:*mut i32) -> (), h, {
    let text = command_load::<*mut u8>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),0).add(index as usize);
    let columns = *(*h.windows()).columns();
    if h.cluster_length(text) > 1 && crate::unicode::reovim_unicode_ptr2cells(text,&crate::value::mbyte::retired::reovim_width_options(),h.unicode_property()) > 1
        && *column % columns + cells > columns { *column += 1; }
});
internal!(reovim_cmd_screencol, (position:i32) -> i32, h, {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let w = &*h.windows();
    let mut column = command_load::<i32>(h,line,6) + i32::from(command_load::<i32>(h,line,5) != 0);
    let mut maximum = i32::MAX;
    if *h.key_typed() {
        let window = *w.cmdline_win();
        maximum = if window.is_null() { (*w.columns()).wrapping_mul(*w.rows()) }
            else { load::<i32>(window,crate::value::window::WIN_VIEW_WIDTH).wrapping_mul(load::<i32>(window,crate::value::window::WIN_VIEW_HEIGHT)) };
        if maximum < 0 { maximum = i32::MAX; }
    }
    let mut index = 0;
    while index < command_load::<i32>(h,line,2) && index < position {
        let text = command_load::<*mut u8>(h,line,0).add(index as usize);
        let cells = if *h.cmdline_stars() > 0 { 1 } else { crate::options::retired::ptr2cells(text) };
        reovim_correct_screencol(index,cells,&mut column,h);
        column += cells;
        if column >= maximum { column -= cells; break; }
        index += h.cluster_length(text);
    }
    column
});
internal!(reovim_compute_cmdrow, () -> (), h, {
    let w = &*h.windows();
    let row = if *h.exmode_active() || *w.msg_scrolled() != 0 { *w.rows() - 1 }
        else {
            let window = crate::value::window::reovim_lastwin_nofloating(ptr::null_mut(),h.windows());
            load::<i32>(window,crate::value::window::WIN_ROW) + load::<i32>(window,crate::value::window::WIN_HEIGHT)
                + load::<i32>(window,crate::value::window::WIN_HSEP) + load::<i32>(window,crate::value::window::WIN_STATUS_HEIGHT)
                + crate::value::window::reovim_global_stl_height(h.windows())
        };
    *w.cmdline_row() = if row == *w.rows() && *w.command_height() > 0 { row - 1 } else { row };
    *h.message_lines_left() = *w.cmdline_row();
});
internal!(reovim_cursorcmd, () -> (), h, {
    if *h.cmdline_silent() || crate::options::retired::cmdline_external_ui() { return; }
    let w = &*h.windows();
    let column = command_load::<i32>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),4);
    *w.message_row() = (*w.cmdline_row() + column / *w.columns()).min(*w.rows()-1);
    *w.message_column().cast_mut() = column % *w.columns();
    h.message_goto(*w.message_row(),*w.message_column());
});
internal!(reovim_gotocmdline, (clear:bool) -> (), h, {
    if crate::options::retired::cmdline_external_ui() { return; }
    crate::value::window::eval_retired::msg_start();
    *(*h.windows()).message_column().cast_mut() = 0;
    if clear { h.message_clear(); }
    h.message_goto(*(*h.windows()).cmdline_row(),0);
});
#[repr(C)]
#[derive(Clone, Copy)]
struct CommandColor {
    start: i32,
    end: i32,
    highlight: i32,
}
#[repr(C)]
struct CommandColors {
    size: usize,
    capacity: usize,
    items: *mut CommandColor,
}
internal!(reovim_draw_cmdline, (start:i32,length:i32) -> (), h, {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    if command_load::<*mut u8>(h,line,0).is_null() || !reovim_color_cmdline(line,h) { return; }
    if crate::options::retired::cmdline_external_ui() {
        *command_field::<u8>(h,line,20) = 0;
        *command_field::<i32>(h,line,22) = 2;
        return;
    }
    if *h.cmdline_stars() > 0 {
        let mut index = 0;
        while index < length {
            h.message_character(42);
            let text = command_load::<*mut u8>(h,line,0).add((start+index) as usize);
            index += h.cluster_length(text);
        }
    } else {
        let colors = field::<CommandColors>(line,crate::options::CMDLINE_COLOR_VECTOR);
        if (*colors).size > 0 {
            let mut index = 0;
            while index < (*colors).size {
                let chunk = (*colors).items.add(index).read();
                if chunk.end > start {
                    let first = chunk.start.max(start);
                    let text = command_load::<*mut u8>(h,line,0).add(first as usize);
                    h.message_text(text,chunk.end-first,chunk.highlight,false);
                }
                index += 1;
            }
        } else { h.message_text(command_load::<*mut u8>(h,line,0).add(start as usize),length,0,false); }
    }
});
internal!(reovim_redrawcmd, () -> (), h, {
    if *h.cmdline_silent() { return; }
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    if crate::options::retired::cmdline_external_ui() { reovim_draw_cmdline(0,command_load(h,line,2),h); return; }
    if command_load::<*mut u8>(h,line,0).is_null() {
        h.message_goto(*(*h.windows()).cmdline_row(),0);
        h.message_clear();
        return;
    }
    *h.cmdline_redrawing() = true;
    h.message_restart_cmdline();
    crate::value::window::eval_retired::msg_start();
    reovim_redrawcmdprompt(h);
    *h.message_no_more() = true;
    reovim_draw_cmdline(0,command_load(h,line,2),h);
    h.message_clear();
    *h.message_no_more() = false;
    *command_field::<i32>(h,line,4) = reovim_cmd_screencol(command_load(h,line,3),h);
    let special = command_load::<u8>(h,line,20);
    if special != 0 { reovim_putcmdline(special as i8,command_load(h,line,21),h); }
    *(*h.windows()).message_scroll() = 0;
    *h.skip_redraw() = false;
    *h.cmdline_was_drawn() = true;
    *h.cmdline_redrawing() = false;
});
internal!(reovim_redrawcmdline, () -> (), h, {
    if *h.cmdline_silent() { return; }
    *(*h.windows()).message_wait_return().cast_mut() = false;
    reovim_compute_cmdrow(h);
    reovim_redrawcmd(h);
    reovim_cursorcmd(h);
    h.cursor_shape();
});
internal!(reovim_cmdline_ui_flush, () -> (), h, {
    if !crate::options::retired::cmdline_external_ui() { return; }
    let mut line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let mut level = command_load::<i32>(h,line,18);
    while level > 0 && !line.is_null() {
        if command_load::<i32>(h,line,18) == level {
            let redraw = command_load::<i32>(h,line,22);
            *command_field::<i32>(h,line,22) = 0;
            if redraw == 2 { *h.cmdline_was_drawn() = true; reovim_ui_ext_cmdline_show(line,h); }
            else if redraw == 1 && *h.cmdline_was_drawn() {
                crate::options::retired::cmdline_ui_position(command_load(h,line,3),command_load(h,line,18));
            }
            level -= 1;
        }
        line = command_load(h,line,19);
    }
});
internal!(reovim_cmdline_screen_cleared, () -> (), h, {
    if !crate::options::retired::cmdline_external_ui() { return; }
    let block=crate::completion::ex_getln_retired::c_reovim_cmdline_block();
    if (*block).size!=0 { crate::options::retired::ui_call_cmdline_block_show(*block); }
    let current = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let mut level = command_load::<i32>(h,current,18)-1;
    let mut line = command_load::<*mut c_void>(h,current,19);
    while level > 0 && !line.is_null() {
        if command_load::<i32>(h,line,18) == level {
            if level != *h.cmdline_window_level() { *command_field::<i32>(h,line,22) = 2; }
            level -= 1;
        }
        line = command_load(h,line,19);
    }
    reovim_redrawcmd(h);
});
internal!(reovim_abandon_cmdline, () -> (), h, {
    reovim_dealloc_cmdbuff(h);
    if *(*h.windows()).msg_scrolled() == 0 { reovim_compute_cmdrow(h); }
    if !command_load::<bool>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),23) {
        h.empty_message();
        *(*h.windows()).redraw_cmdline() = true;
    }
});
internal!(reovim_set_cmdline_str, (text:*const u8,position:i32) -> i32, h, {
    let line = reovim_get_ccline_ptr(h);
    if line.is_null() { return 1; }
    let length = bytes(text).len() as i32;
    reovim_realloc_cmdbuff(length+1,h);
    *command_field::<i32>(h,line,2) = length;
    ptr::copy_nonoverlapping(text,command_load::<*mut u8>(h,line,0),length as usize+1);
    let position = if position < 0 || position > length { length } else { position };
    *command_field::<i32>(h,line,3) = position;
    *crate::completion::ex_getln_retired::c_reovim_cmdline_new_position() = position;
    *command_field::<bool>(h,line,14) = true;
    reovim_redrawcmd(h);
    reovim_do_autocmd_cmdlinechanged(reovim_get_cmdline_type(h),h);
    0
});
unsafe fn completion_context_for_line(h: &OptionHost, line: *mut c_void) -> (*mut c_void, i32) {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let xp = command_load::<*mut c_void>(h, line, 10);
        if xp.is_null() {
            return (xp, crate::options::EXPAND_UNSUCCESSFUL);
        }
        let mut current = load::<i32>(xp, crate::options::EXPAND_CONTEXT);
        if current == context(h, 9) {
            reovim_set_expand_context(xp, h);
            current = load(xp, crate::options::EXPAND_CONTEXT);
            *field::<i32>(xp, crate::options::EXPAND_CONTEXT) = context(h, 9);
        }
        (xp, current)
    }
}
internal!(reovim_get_cmdline_completion_pattern, () -> *mut u8, h, {
    if *h.cmdline_stars() > 0 { return ptr::null_mut(); }
    let line = reovim_get_ccline_ptr(h);
    if line.is_null() { return ptr::null_mut(); }
    let (xp,current) = completion_context_for_line(h,line);
    if current == crate::options::EXPAND_UNSUCCESSFUL { return ptr::null_mut(); }
    let pattern = load::<*mut u8>(xp,crate::options::EXPAND_PATTERN);
    if pattern.is_null() { return ptr::null_mut(); }
    let value = bytes(pattern);
    let copy = crate::options::retired::xmalloc(value.len()+1);
    ptr::copy_nonoverlapping(pattern,copy,value.len()+1);
    copy
});
internal!(reovim_get_cmdline_completion, () -> *mut u8, h, {
    if *h.cmdline_stars() > 0 { return ptr::null_mut(); }
    let line = reovim_get_ccline_ptr(h);
    if line.is_null() { return ptr::null_mut(); }
    let (xp,current) = completion_context_for_line(h,line);
    if current == crate::options::EXPAND_UNSUCCESSFUL { return ptr::null_mut(); }
    crate::completion::user_context::usercmd_retired::cmdcomplete_type_to_str(current,load(xp,crate::options::EXPAND_ARGUMENT))
});
internal!(reovim_cmdline_paste_str, (text:*const u8,literally:bool) -> (), h, {
    let mut text=text;
    if literally { reovim_put_on_cmdline(text,-1,true,h); }
    else {
        while *text != 0 {
            let control = *text;
            if control == 22 && *text.add(1) != 0 { text = text.add(1); }
            let character = crate::utf8::reovim_utf_ptr2char(text);
            text = text.add(crate::utf8::reovim_utf_ptr2len(text) as usize);
            if control == 22 || matches!(character,27 | 3 | 13 | 10 | 12) || (character == 28 && *text == 14) {
                h.stuff_character(22);
            }
            h.stuff_character(character);
        }
    }
});

unsafe fn option_hidden(_h: &OptionHost, index: i32) -> bool {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        if index == -1 {
            return false;
        }
        let option = crate::options::retired::get_option(index);
        let default = field::<crate::options::OptionValue>(option, crate::options::OPTION_DEFAULT);
        load::<bool>(option, crate::options::OPTION_IMMUTABLE)
            && load::<*mut c_void>(option, crate::options::OPTION_VAR)
                == ptr::addr_of_mut!((*default).data).cast()
    }
}
export!(reovim_set_context_in_set_cmd, (xp:*mut c_void,argument:*mut u8,option_flags:i32) -> (), h, {
    let mut argument=argument;
    let state = &*crate::options::retired::reovim_option_completion_state();
    *state.flags = option_flags;
    *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,22);
    if *argument == 0 { *field::<*mut u8>(xp,crate::options::EXPAND_PATTERN) = argument; return; }
    let end = argument.add(bytes(argument).len());
    let mut text = end.sub(1);
    if *text == b' ' && (text == argument || *text.sub(1) != b'\\') {
        *field::<*mut u8>(xp,crate::options::EXPAND_PATTERN) = text.add(1);
        return;
    }
    while text > argument {
        let mut before = text;
        if matches!(*text,b' ' | b',') {
            while before > argument && *before.sub(1) == b'\\' { before = before.sub(1); }
        }
        if *text == b' ' && text.offset_from(before) & 1 == 0 { text = text.add(1); break; }
        text = text.sub(1);
    }
    if has_prefix(text, b"no") {
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,23);
        *field::<i32>(xp,crate::options::EXPAND_PREFIX) = 1;
        text = text.add(2);
    } else if has_prefix(text, b"inv") {
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,23);
        *field::<i32>(xp,crate::options::EXPAND_PREFIX) = 2;
        text = text.add(3);
    }
    *field::<*mut u8>(xp,crate::options::EXPAND_PATTERN) = text;
    argument = text;
    let mut flags = 0;
    let mut index = 0;
    let terminal;
    let mut next;
    if *argument == b'<' {
        while *text != b'>' {
            if *text == 0 { return; }
            text = text.add(1);
        }
        let key = crate::keycodes::reovim_get_special_key_code(argument.add(1),h.keys());
        if key == 0 { *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,9); return; }
        text = text.add(1);
        next = *text;
        terminal = true;
        *state.name.add(2) = key.wrapping_neg() as u8;
        *state.name.add(3) = (key.wrapping_neg() as u32 >> 8) as u8;
    } else if has_prefix(text, b"t_") {
        text = text.add(2);
        if *text != 0 { text = text.add(1); }
        if *text == 0 { return; }
        text = text.add(1);
        next = *text;
        terminal = true;
        *state.name.add(2) = *text.sub(2);
        *state.name.add(3) = *text.sub(1);
    } else {
        while (*text).is_ascii_alphanumeric() || matches!(*text,b'_' | b'*') { text = text.add(1); }
        if *text == 0 { return; }
        next = *text;
        index = crate::options::retired::find_option_len(argument,text.offset_from(argument) as usize);
        if index == -1 || option_hidden(h,index) { *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,9); return; }
        let option = crate::options::retired::get_option(index);
        flags = load::<u32>(option,crate::options::OPTION_FLAGS);
        if load::<i32>(option,crate::options::OPTION_TYPE) == 0 { *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,9); return; }
        terminal = false;
    }
    *state.append = false;
    let mut subtract = false;
    if matches!(next,b'-' | b'+' | b'^') && *text.add(1) == b'=' {
        subtract = next == b'-';
        *state.append = matches!(next,b'+' | b'^');
        text = text.add(1);
        next = b'=';
    }
    if !matches!(next,b'=' | b':') || load::<i32>(xp,crate::options::EXPAND_CONTEXT) == context(h,23) {
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = crate::options::EXPAND_UNSUCCESSFUL;
        return;
    }
    *state.index = if terminal { -1 } else { index };
    *field::<*mut u8>(xp,crate::options::EXPAND_PATTERN) = text.add(1);
    *state.start_column = text.add(1).offset_from(load::<*mut u8>(xp,crate::options::EXPAND_LINE)) as i32;
    let option = crate::options::retired::get_option(index);
    let variable = load::<*const c_void>(option,crate::options::OPTION_VAR);
    let special = core::slice::from_raw_parts(h.option_completion_variables(),12);
    for (variable_index,context_index) in [(0,24),(1,25),(2,26)] {
        if variable == special[variable_index] { *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,context_index); return; }
    }
    if subtract { *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,27); return; }
    if *state.index != -1 && !load::<*mut c_void>(crate::options::retired::get_option(*state.index),crate::options::OPTION_EXPAND_CALLBACK).is_null() {
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,28);
    } else if *load::<*mut u8>(xp,crate::options::EXPAND_PATTERN) == 0 {
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,29);
        return;
    } else { *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,9); }
    if terminal || load::<i32>(option,crate::options::OPTION_TYPE) == 1 { return; }
    if flags & 1 != 0 {
        let directory = special[3..10].contains(&variable);
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,if directory { 6 } else { 4 });
        *field::<i32>(xp,crate::options::EXPAND_BACKSLASH) = if variable == special[5] || variable == special[8] || (!directory && variable == special[10]) { 2 } else { 1 };
        if flags & (1<<10) != 0 { *field::<i32>(xp,crate::options::EXPAND_BACKSLASH) |= 4; }
    }
    if flags & (1 | (1<<10) | (1<<25)) != 0 {
        text = end.sub(1);
        while text > load::<*mut u8>(xp,crate::options::EXPAND_PATTERN) {
            if matches!(*text,b' ' | b',') || (*text == b':' && flags & (1<<25) != 0) {
                let mut before = text;
                while before > load::<*mut u8>(xp,crate::options::EXPAND_PATTERN) && *before.sub(1) == b'\\' { before = before.sub(1); }
                let slashes = text.offset_from(before);
                if (*text == b' ' && load::<i32>(xp,crate::options::EXPAND_BACKSLASH) & 2 != 0 && slashes < 3)
                    || (*text == b',' && flags & (1<<10) != 0 && slashes < 2)
                    || (*text == b':' && flags & (1<<25) != 0) {
                    *field::<*mut u8>(xp,crate::options::EXPAND_PATTERN) = text.add(1);
                    break;
                }
            }
            text = text.sub(1);
        }
    }
    if flags & (1<<13) != 0 { *field::<*mut u8>(xp,crate::options::EXPAND_PATTERN) = end; }
    if variable == special[11] {
        let pattern = load::<*mut u8>(xp,crate::options::EXPAND_PATTERN);
        if has_prefix(pattern, b"file:") { *field::<*mut u8>(xp,crate::options::EXPAND_PATTERN) = pattern.add(5); }
        else if !load::<*mut c_void>(crate::options::retired::get_option(*state.index),crate::options::OPTION_EXPAND_CALLBACK).is_null() {
            *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,28);
        }
    }
});

pub use crate::value::abi_types::FuzzyString;

struct LuaNameCache {
    health_names: crate::decoration::ApiObject,
    health_generation: u32,
    lsp_names: crate::decoration::ApiObject,
    lsp_generation: u32,
    lsp_line: Vec<u8>,
}

impl LuaNameCache {
    const fn new() -> Self {
        Self {
            health_names: crate::decoration::ApiObject {
                kind: 0,
                data: crate::decoration::ApiData { integer: 0 },
            },
            health_generation: 0,
            lsp_names: crate::decoration::ApiObject {
                kind: 0,
                data: crate::decoration::ApiData { integer: 0 },
            },
            lsp_generation: 0,
            lsp_line: Vec::new(),
        }
    }
}

thread_local! {
    static EXPAND_PLAIN_BUF: RefCell<Vec<*mut u8>> = const { RefCell::new(Vec::new()) };
    static EXPAND_FUZZY_BUF: RefCell<Vec<FuzzyString>> = const { RefCell::new(Vec::new()) };
    static CMDLINE_PUM_ITEMS: RefCell<Vec<PopupItem>> = const { RefCell::new(Vec::new()) };
    static LUA_NAME_CACHE: RefCell<LuaNameCache> = const { RefCell::new(LuaNameCache::new()) };
}

fn fuzzy_item_order(a: &FuzzyString, b: &FuzzyString, function_sort: bool) -> core::cmp::Ordering {
    if function_sort {
        // SAFETY: `a.text` and `b.text` are valid NUL-terminated expansion entries.
        unsafe {
            let a_special = *a.text == b'<';
            let b_special = *b.text == b'<';
            if a_special != b_special {
                return a_special.cmp(&b_special);
            }
        }
    }
    b.score.cmp(&a.score).then_with(|| a.index.cmp(&b.index))
}

unsafe fn export_matches_from_slice(
    items: &[*mut u8],
    matches: *mut *mut *mut u8,
    count: *mut i32,
) {
    if items.is_empty() {
        return;
    }
    // SAFETY: Caller expects a FreeWild-compatible `xmalloc` array of `*mut u8` pointers.
    unsafe {
        let out = crate::options::retired::xmalloc(core::mem::size_of_val(items)).cast::<*mut u8>();
        ptr::copy_nonoverlapping(items.as_ptr(), out, items.len());
        *matches = out;
        *count = items.len() as i32;
    }
}

unsafe fn export_fuzzy_matches(
    items: &mut [FuzzyString],
    matches: *mut *mut *mut u8,
    count: *mut i32,
    function_sort: bool,
) {
    if items.is_empty() {
        return;
    }
    if items.len() > 1 {
        items.sort_unstable_by(|a, b| fuzzy_item_order(a, b, function_sort));
    }
    // SAFETY: Caller expects a FreeWild-compatible `xmalloc` array of `*mut u8` pointers.
    unsafe {
        let out = crate::options::retired::xmalloc(core::mem::size_of_val(items)).cast::<*mut u8>();
        for (i, item) in items.iter().enumerate() {
            *out.add(i) = item.text;
        }
        *matches = out;
        *count = items.len() as i32;
    }
}

unsafe fn copy_text(_h: &OptionHost, text: *const u8) -> *mut u8 {
    // SAFETY: `text` is a valid NUL-terminated C string.
    unsafe {
        let length = bytes(text).len();
        let copy = crate::options::retired::xmalloc(length + 1);
        ptr::copy_nonoverlapping(text, copy, length + 1);
        copy
    }
}
export!(reovim_match_str, (text:*mut u8,expression:*mut crate::regex::Match,matches:*mut *mut u8,index:i32,test_only:bool,fuzzy:bool,pattern:*const u8,fuzzy_matches:*mut FuzzyString) -> bool, h, {

    if !fuzzy {
        if crate::regex::reovim_vim_regexec_string(expression,text,0,false,&raw const crate::regex::reovim_regex_host) {
            if !test_only { *matches.add(index as usize) = copy_text(h,text); }
            return true;
        }
    } else {
        let score = h.fuzzy_string_match(text,pattern);
        if score != i32::MIN {
            if !test_only { fuzzy_matches.add(index as usize).write(FuzzyString{index,text:copy_text(h,text),score}); }
            return true;
        }
    }
    false
});
export!(reovim_ExpandSettings, (xp:*mut c_void,expression:*mut crate::regex::Match,pattern:*const u8,count:*mut i32,matches:*mut *mut *mut u8,can_fuzzy:bool) -> i32, h, {
    let ignore_case = (*expression).ic;
    let fuzzy = can_fuzzy && reovim_cmdline_fuzzy_complete(pattern,h);
    let bool_only = load::<i32>(xp,crate::options::EXPAND_CONTEXT) == context(h,23);
    (*expression).ic = ignore_case;
    if fuzzy {
        EXPAND_FUZZY_BUF.with_borrow_mut(|buf| {
            buf.clear();
            if !bool_only {
                let all = c"all".as_ptr().cast_mut().cast();
                let score = h.fuzzy_string_match(all, pattern);
                if score != i32::MIN {
                    buf.push(FuzzyString {
                        index: buf.len() as i32,
                        text: copy_text(h, all),
                        score,
                    });
                }
            }
            for index in 0..crate::options::OPTION_COUNT as i32 {
                let option = crate::options::retired::get_option(index);
                let text = load::<*mut u8>(option, crate::options::OPTION_NAME);
                if option_hidden(h, index) { continue; }
                if bool_only && load::<i32>(option, crate::options::OPTION_TYPE) != 0 { continue; }
                let score = h.fuzzy_string_match(text, pattern);
                if score != i32::MIN {
                    buf.push(FuzzyString {
                        index: buf.len() as i32,
                        text: copy_text(h, text),
                        score,
                    });
                }
            }
            export_fuzzy_matches(buf.as_mut_slice(), matches, count, false);
            buf.clear();
            if buf.capacity() > 4096 {
                buf.shrink_to(4096);
            }
        });
    } else {
        EXPAND_PLAIN_BUF.with_borrow_mut(|buf| {
            buf.clear();
            if !bool_only {
                let all = c"all".as_ptr().cast_mut().cast();
                if crate::regex::reovim_vim_regexec_string(expression, all, 0, false, &raw const crate::regex::reovim_regex_host) {
                    buf.push(copy_text(h, all));
                }
            }
            for index in 0..crate::options::OPTION_COUNT as i32 {
                let option = crate::options::retired::get_option(index);
                let text = load::<*mut u8>(option, crate::options::OPTION_NAME);
                if option_hidden(h, index) { continue; }
                if bool_only && load::<i32>(option, crate::options::OPTION_TYPE) != 0 { continue; }
                let matched = crate::regex::reovim_vim_regexec_string(expression, text, 0, false, &raw const crate::regex::reovim_regex_host);
                if matched {
                    buf.push(copy_text(h, text));
                } else {
                    let short = load::<*mut u8>(option, crate::options::OPTION_SHORTNAME);
                    if !short.is_null() && crate::regex::reovim_vim_regexec_string(expression, short, 0, false, &raw const crate::regex::reovim_regex_host) {
                        buf.push(copy_text(h, text));
                    }
                }
            }
            export_matches_from_slice(buf.as_slice(), matches, count);
            buf.clear();
            if buf.capacity() > 4096 {
                buf.shrink_to(4096);
            }
        });
    }
    1
});
export!(reovim_ExpandGeneric, (pattern:*const u8,xp:*mut c_void,expression:*mut crate::regex::Match,matches:*mut *mut *mut u8,count:*mut i32,callback:crate::options::OptionGetter,escaped:bool) -> (), h, {

    let fuzzy = reovim_cmdline_fuzzy_complete(pattern,h);
    *matches = ptr::null_mut();
    *count = 0;
    let getter = callback;
    let is_menu_names = core::ptr::fn_addr_eq(getter, crate::completion::retired::get_menu_names as crate::options::OptionGetter);
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    let sort = !fuzzy && ![3,28,2,17,14].iter().any(|&index| current == context(h,index));
    let function_sort = [11,30,10].iter().any(|&index| current == context(h,index));
    let has_pattern = *load::<*mut u8>(xp,crate::options::EXPAND_PATTERN) != 0;
    let mut index = 0;
    if fuzzy {
        let mut items: Vec<FuzzyString> = Vec::with_capacity(32);
        loop {
            let text = getter(xp,index);
            index += 1;
            if text.is_null() { break; }
            if *text == 0 { continue; }
            let mut score = 0;
            if has_pattern {
                score = h.fuzzy_string_match(text,pattern);
                if score == i32::MIN { continue; }
            }
            let owned = if escaped { escape_text(h,text,c" \t\\.".as_ptr().cast()) } else { copy_text(h,text) };
            if is_menu_names {
                let last = owned.add(bytes(owned).len()-1);
                if *last == 1 { *last = b'.'; }
            }
            items.push(FuzzyString{index: items.len() as i32, text: owned, score});
        }
        if !items.is_empty() {
            export_fuzzy_matches(&mut items, matches, count, function_sort);
            h.reset_highlight_expansion();
        }
    } else {
        let mut items: Vec<*mut u8> = Vec::with_capacity(32);
        loop {
            let text = getter(xp,index);
            index += 1;
            if text.is_null() { break; }
            if *text == 0 { continue; }
            if has_pattern && !crate::regex::reovim_vim_regexec_string(expression,text,0,false,&raw const crate::regex::reovim_regex_host) {
                continue;
            }
            let owned = if escaped { escape_text(h,text,c" \t\\.".as_ptr().cast()) } else { copy_text(h,text) };
            if is_menu_names {
                let last = owned.add(bytes(owned).len()-1);
                if *last == 1 { *last = b'.'; }
            }
            items.push(owned);
        }
        if !items.is_empty() {
            if sort {
                fn cmp_plain(left: &*mut u8, right: &*mut u8) -> core::cmp::Ordering {
                    // SAFETY: Both pointers are valid NUL-terminated expansion entries owned by `items`.
                    unsafe { bytes(*left).cmp(bytes(*right)) }
                }
                fn cmp_function(left: &*mut u8, right: &*mut u8) -> core::cmp::Ordering {
                    // SAFETY: Both pointers are valid NUL-terminated expansion entries owned by `items`.
                    unsafe {
                        match (**left == b'<', **right == b'<') {
                            (false, true) => core::cmp::Ordering::Less,
                            (true, false) => core::cmp::Ordering::Greater,
                            _ => bytes(*left).cmp(bytes(*right)),
                        }
                    }
                }
                let cmp: fn(&*mut u8, &*mut u8) -> core::cmp::Ordering =
                    if function_sort { cmp_function } else { cmp_plain };
                items.sort_unstable_by(cmp);
            }
            export_matches_from_slice(&items, matches, count);
            h.reset_highlight_expansion();
        }
    }
});

pub use crate::value::abi_types::PopupItem;
#[repr(C)]
pub struct CompletionRuntime {
    pub matches: *mut *mut PopupItem,
    pub size: *mut i32,
    pub selected: *mut i32,
    pub column: *mut i32,
    pub show_tail: *mut bool,
    pub may_expand: *mut bool,
    pub want_active: *const bool,
    pub want_item: *const i32,
    pub search_first: *mut i32,
}
export!(reovim_cmdline_pum_create, (line:*mut c_void,xp:*mut c_void,matches:*mut *mut u8,count:i32,show_tail:bool,no_select:bool) -> (), h, {
    let state = &*crate::completion::retired::reovim_completion_runtime();
    let n = count.max(0) as usize;
    CMDLINE_PUM_ITEMS.with_borrow_mut(|items| {
        items.clear();
        items.reserve(n);
        for index in 0..n {
            let text = *matches.add(index);
            items.push(PopupItem{
                text:if show_tail { reovim_showmatches_gettail(text,false,h) } else { text },
                kind:ptr::null_mut(),extra:ptr::null_mut(),info:ptr::null_mut(),
                source:0,abbr_highlight:-1,kind_highlight:-1,
            });
        }
        *state.matches = if items.is_empty() { ptr::null_mut() } else { items.as_mut_ptr() };
    });
    *state.size = count;
    let pattern = load::<*mut u8>(xp,crate::options::EXPAND_PATTERN);
    let end = if show_tail { reovim_showmatches_gettail(pattern,no_select,h) } else { pattern };
    let position = end.offset_from(command_load::<*mut u8>(h,line,0)) as i32;
    *state.column = if crate::options::retired::cmdline_external_ui() && (*(*h.windows()).cmdline_win()).is_null() { position }
        else { reovim_cmd_screencol(position,h) };
});
export!(reovim_cmdline_pum_display, (changed:bool) -> (), h, {
    let state = &*crate::completion::retired::reovim_completion_runtime();
    crate::options::retired::pum_display(*state.matches,*state.size,*state.selected,changed,*state.column);
});
export!(reovim_cmdline_pum_active, () -> bool, h, {
    h.popup_visible() && !(*(*crate::completion::retired::reovim_completion_runtime()).matches).is_null()
});
export!(reovim_cmdline_pum_remove, (defer:bool) -> (), h, {
    h.popup_undisplay(!defer);
    let state = &*crate::completion::retired::reovim_completion_runtime();
    CMDLINE_PUM_ITEMS.with_borrow_mut(|items| {
        items.clear();
        if items.capacity() > 4096 {
            items.shrink_to(4096);
        }
    });
    *state.matches = ptr::null_mut();
    *state.size = 0;
});
export!(reovim_get_next_or_prev_match, (mode:i32,xp:*mut c_void) -> *mut u8, h, {
    let count = load::<i32>(xp,crate::options::EXPAND_FILE_COUNT);
    if count <= 0 { return ptr::null_mut(); }
    let mut index = load::<i32>(xp,crate::options::EXPAND_SELECTED);
    let state = &*crate::completion::retired::reovim_completion_runtime();
    match mode {
        5 => { if index == -1 { index = count; } index -= 1; },
        4 => index += 1,
        11 | 12 => {
            let mut height = h.popup_height();
            if height > 3 { height -= 2; }
            if mode == 11 {
                index = if index == 0 { -1 } else if index < 0 { count-1 } else { (index-height).max(0) };
            } else {
                index = if index == count-1 { -1 } else if index < 0 { 0 } else { (index+height).min(count-1) };
            }
        }
        _ => { debug_assert!(*state.want_active); index = *state.want_item; },
    }
    if index < 0 || index >= count {
        index = if !load::<*mut u8>(xp,crate::options::EXPAND_ORIGINAL).is_null() { -1 }
            else if index < 0 { count-1 } else { 0 };
    }
    if *h.wildmenu_enabled() != 0 {
        if !(*state.matches).is_null() {
            *state.selected = index;
            reovim_cmdline_pum_display(false,h);
        } else if h.completion_use_popup(true) {
            reovim_cmdline_pum_create(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),xp,load(xp,crate::options::EXPAND_FILES),load(xp,crate::options::EXPAND_FILE_COUNT),*state.show_tail,false,h);
            *state.selected = index;
            h.popup_clear();
            reovim_cmdline_pum_display(true,h);
        } else {
            reovim_redraw_wildmenu(xp,load(xp,crate::options::EXPAND_FILE_COUNT),load(xp,crate::options::EXPAND_FILES),index,*state.show_tail,h);
        }
    }
    *field::<i32>(xp,crate::options::EXPAND_SELECTED) = index;
    let text = if index == -1 { load(xp,crate::options::EXPAND_ORIGINAL) }
        else { *load::<*mut *mut u8>(xp,crate::options::EXPAND_FILES).add(index as usize) };
    copy_text(h,text)
});
export!(reovim_ExpandOne_start, (mode:i32,xp:*mut c_void,pattern:*mut u8,options:i32) -> *mut u8, h, {
    let status = reovim_ExpandFromContext(xp,pattern,field(xp,crate::options::EXPAND_FILES),field(xp,crate::options::EXPAND_FILE_COUNT),options,h);
    if status == 0 { return ptr::null_mut(); }
    let count = load::<i32>(xp,crate::options::EXPAND_FILE_COUNT);
    if count == 0 {
        if options & 0x40 == 0 { crate::options::retired::completion_no_match(pattern); }
    } else {
        reovim_ExpandEscape(xp,pattern,count,load(xp,crate::options::EXPAND_FILES),options,h);
        if !matches!(mode,6..=8) {
            let mut non_suffix = if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) != 0 { load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) } else { 1 };
            let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
            if (current == context(h,4) || current == context(h,6)) && load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) > 1 {
                non_suffix = 0;
                for index in 0..2 {
                    if crate::paths::retired::entry_match_suffix(*load::<*mut *mut u8>(xp,crate::options::EXPAND_FILES).add(index)) { non_suffix += 1; }
                }
            }
            if non_suffix != 1 {
                if options & 0x40 == 0 { crate::options::retired::error_message(h.completion_too_many()); }
                else if options & 8 == 0 { h.completion_beep_flush(); }
            }
            if !(non_suffix != 1 && mode == 2) { return copy_text(h,*load::<*mut *mut u8>(xp,crate::options::EXPAND_FILES)); }
        }
    }
    ptr::null_mut()
});
export!(reovim_ExpandOne, (xp:*mut c_void,pattern:*mut u8,original:*mut u8,options:i32,mode:i32) -> *mut u8, h, {
    if matches!(mode,4 | 5 | 11 | 12 | 13) { return reovim_get_next_or_prev_match(mode,xp,h); }
    let mut result = ptr::null_mut();
    let mut original_saved = false;
    if mode == 9 {
        let text = load::<*mut u8>(xp,crate::options::EXPAND_ORIGINAL);
        result = copy_text(h,if text.is_null() { c"".as_ptr().cast() } else { text });
    } else if mode == 10 {
        let index = load::<i32>(xp,crate::options::EXPAND_SELECTED);
        let text = if index == -1 {
            let original = load::<*mut u8>(xp,crate::options::EXPAND_ORIGINAL);
            if original.is_null() { c"".as_ptr().cast() } else { original.cast_const() }
        } else { (*load::<*mut *mut u8>(xp,crate::options::EXPAND_FILES).add(index as usize)).cast_const() };
        result = copy_text(h,text);
    }
    if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) != -1 && !matches!(mode,6 | 7) {
        reovim_ExpandCleanup(xp,h);
        if !(*(*crate::completion::retired::reovim_completion_runtime()).matches).is_null() { reovim_cmdline_pum_remove(false,h); }
    }
    *field::<i32>(xp,crate::options::EXPAND_SELECTED) = if options & 0x4000 != 0 { -1 } else { 0 };
    if mode == 1 { return ptr::null_mut(); }
    if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) == -1 && !matches!(mode,10 | 9) {
        let slot = field::<*mut u8>(xp,crate::options::EXPAND_ORIGINAL);
        crate::allocation::xfree((*slot).cast());
        *slot = original;
        original_saved = true;
        result = reovim_ExpandOne_start(mode,xp,pattern,options,h);
    }
    if mode == 7 && load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) > 0 {
        result = reovim_find_longest_match(xp,options,h);
        *field::<i32>(xp,crate::options::EXPAND_SELECTED) = -1;
    }
    if mode == 6 && load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) > 0 && !*(*h.windows()).buffer_interrupt() {
        let count = load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) as usize;
        let files = load::<*mut *mut u8>(xp,crate::options::EXPAND_FILES);
        let prefix = match load::<i32>(xp,crate::options::EXPAND_PREFIX) { 1 => b"no".as_slice(),2 => b"inv".as_slice(),_ => b"".as_slice() };
        let mut size = prefix.len()*(count-1)+1;
        for index in 0..count { size += bytes(*files.add(index)).len()+1; }
        result = crate::options::retired::xmalloc(size);
        let mut offset = 0;
        *result = 0;
        for index in 0..count {
            if index > 0 { ptr::copy_nonoverlapping(prefix.as_ptr(),result.add(offset),prefix.len()); offset += prefix.len(); }
            let text = *files.add(index);
            let length = bytes(text).len();
            ptr::copy_nonoverlapping(text,result.add(offset),length);
            offset += length;
            if index+1 < count { *result.add(offset) = if options & 4 != 0 { b'\n' } else { b' ' }; offset += 1; }
            *result.add(offset) = 0;
        }
    }
    if matches!(mode,2 | 6) { reovim_ExpandCleanup(xp,h); }
    if !original_saved { crate::allocation::xfree(original.cast()); }
    result
});
export!(reovim_set_cmd_context, (xp:*mut c_void,text:*mut u8,length:i32,column:i32,use_line:i32) -> (), h, {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let old = if column < length { *text.add(column as usize) } else { 0 };
    *text.add(column as usize) = 0;
    if use_line != 0 && command_load::<i32>(h,line,5) == 61 {
        crate::options::retired::set_context_for_expression(xp,text,crate::value::window::COMMAND_SIZE);
    } else if use_line != 0 && command_load::<i32>(h,line,13) != 0 {
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = command_load(h,line,11);
        *field::<*mut u8>(xp,crate::options::EXPAND_PATTERN) = command_load(h,line,0);
        *field::<*mut u8>(xp,crate::options::EXPAND_ARGUMENT) = command_load(h,line,12);
        if load::<i32>(xp,crate::options::EXPAND_CONTEXT) == context(h,31) {
            let mut current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
            reovim_set_context_for_wildcard_arg(ptr::null_mut(),load(xp,crate::options::EXPAND_PATTERN),false,xp,&mut current,h);
        }
    } else {
        let mut next = text.cast_const();
        while !next.is_null() { next = reovim_set_one_cmd_context(xp,next,h); }
    }
    *field::<*mut u8>(xp,crate::options::EXPAND_LINE) = text;
    *field::<i32>(xp,crate::options::EXPAND_COLUMN) = column;
    *text.add(column as usize) = old;
});
export!(reovim_set_expand_context, (xp:*mut c_void) -> (), h, {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let character = command_load::<i32>(h,line,5);
    let state = &*crate::completion::retired::reovim_completion_runtime();
    if matches!(character,47 | 63) && *state.may_expand {
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,1);
        *field::<i32>(xp,crate::options::EXPAND_SEARCH_DIRECTION) = if character == 47 { 1 } else { -1 };
        *field::<*mut u8>(xp,crate::options::EXPAND_PATTERN) = command_load(h,line,0);
        *field::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH) = command_load::<i32>(h,line,3) as usize;
        *state.search_first = 0;
        return;
    }
    if !matches!(character,58 | 62 | 61) && command_load::<i32>(h,line,13) == 0 {
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,9);
        return;
    }
    reovim_set_cmd_context(xp,command_load(h,line,0),command_load(h,line,2),command_load(h,line,3),1,h);
});
export!(reovim_expand_cmdline, (xp:*mut c_void,text:*const u8,column:i32,count:*mut i32,matches:*mut *mut *mut u8) -> i32, h, {
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    if current == crate::options::EXPAND_UNSUCCESSFUL { h.completion_beep_flush(); return current; }
    if current == context(h,9) { return current; }
    let pattern = load::<*mut u8>(xp,crate::options::EXPAND_PATTERN);
    let length = text.add(column as usize).offset_from(pattern) as usize;
    *field::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH) = length;
    let expanded = if reovim_cmdline_fuzzy_completion_supported(xp,h) { copy_text(h,pattern) }
        else { reovim_addstar(pattern,length,current,h) };
    let options = 0x10 | 0x40 | if *h.wild_ignore_case() != 0 { 0x100 } else { 0 };
    if reovim_ExpandFromContext(xp,expanded,matches,count,options,h) == 0 { *count = 0; *matches = ptr::null_mut(); }
    crate::allocation::xfree(expanded.cast());
    -1
});

export!(reovim_cmdline_del, (line:*mut c_void,from:i32) -> (), h, {
    let text = command_load::<*mut u8>(h,line,0);
    let position = command_load::<i32>(h,line,3);
    let length = command_load::<i32>(h,line,2);
    ptr::copy(text.add(position as usize),text.add(from as usize),(length-position+1) as usize);
    *command_field::<i32>(h,line,2) -= position-from;
    *command_field::<i32>(h,line,3) = from;
});
export!(reovim_wildmenu_translate_key, (line:*mut c_void,key:i32,xp:*mut c_void,listed:bool) -> i32, h, {
    let mut key=key;
    if reovim_cmdline_pum_active(h) || listed || *h.wildmenu_showing() != 0 {
        if key == crate::value::window::KEY_LEFT { key = 16; } else if key == crate::value::window::KEY_RIGHT { key = 14; }
    }
    let position = command_load::<i32>(h,line,3);
    let text = command_load::<*mut u8>(h,line,0);
    if load::<i32>(xp,crate::options::EXPAND_CONTEXT) == context(h,3) && position > 1
        && *text.add(position as usize-1) == b'.' && *text.add(position as usize-2) != b'\\'
        && (matches!(key,10 | 13) || key == crate::options::MENU_KEY_ENTER) { key = crate::value::window::KEY_DOWN; }
    key
});
export!(reovim_wildmenu_process_key_menunames, (line:*mut c_void,key:i32,xp:*mut c_void) -> i32, h, {
    let mut key=key;
    let position = command_load::<i32>(h,line,3);
    let text = command_load::<*mut u8>(h,line,0);
    if key == crate::value::window::KEY_DOWN && position > 0 && *text.add(position as usize-1) == b'.' {
        key = *h.wild_character() as i32;
        *h.key_typed().cast_mut() = true;
    } else if key == crate::value::window::KEY_UP {
        let mut found = false;
        let mut index = load::<*mut u8>(xp,crate::options::EXPAND_PATTERN).offset_from(text) as i32;
        let mut start = 0;
        loop {
            index -= 1;
            if index <= 0 { break; }
            let current = text.add(index as usize);
            if *current == b' ' && *current.sub(1) != b'\\' { start = index+1; break; }
            if *current == b'.' && *current.sub(1) != b'\\' {
                if found { start = index+1; break; } else { found = true; }
            }
        }
        if start > 0 { reovim_cmdline_del(line,start,h); }
        key = *h.wild_character() as i32;
        *h.key_typed().cast_mut() = true;
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,9);
    }
    key
});
export!(reovim_wildmenu_process_key_filenames, (line:*mut c_void,key:i32,xp:*mut c_void) -> i32, h, {
    let mut key=key;
    let text = command_load::<*mut u8>(h,line,0);
    let position = command_load::<i32>(h,line,3);
    let pattern = load::<*mut u8>(xp,crate::options::EXPAND_PATTERN);
    if key == crate::value::window::KEY_DOWN && position > 0 && *text.add(position as usize-1) == b'/'
        && (position < 3 || *text.add(position as usize-2) != b'.' || *text.add(position as usize-3) != b'.') {
        key = *h.wild_character() as i32;
        *h.key_typed().cast_mut() = true;
    } else if has_prefix(pattern, b"../") && key == crate::value::window::KEY_DOWN {
        let mut found = false;
        let mut index = position;
        let start = pattern.offset_from(text) as i32;
        loop {
            index -= 1;
            if index <= start { break; }
            index -= crate::value::mbyte::reovim_utf_head_off(text,text.add(index as usize),h.mbyte());
            if *text.add(index as usize) == b'/' { found = true; break; }
        }
        if found && index >= 2 && *text.add(index as usize-1) == b'.' && *text.add(index as usize-2) == b'.'
            && ((index >= 3 && *text.add(index as usize-3) == b'/') || index == start+2) {
            reovim_cmdline_del(line,index-2,h);
            key = *h.wild_character() as i32;
            *h.key_typed().cast_mut() = true;
        }
    } else if key == crate::value::window::KEY_UP {
        let mut found = false;
        let mut index = position-1;
        let mut start = pattern.offset_from(text) as i32;
        loop {
            index -= 1;
            if index <= start { break; }
            index -= crate::value::mbyte::reovim_utf_head_off(text,text.add(index as usize),h.mbyte());
            if *text.add(index as usize) == b'/' {
                if found { start = index+1; break; } else { found = true; }
            }
        }
        if !found { index = start; }
        else if has_prefix(text.add(index as usize), b"/../") { index += 4; }
        else if index == start && has_prefix(text.add(index as usize), b"../") { index += 3; }
        else { index = 0; }
        if index > 0 {
            reovim_cmdline_del(line,index,h);
            reovim_put_on_cmdline(c"../".as_ptr().cast(),3,false,h);
        } else if command_load::<i32>(h,line,3) > start { reovim_cmdline_del(line,start,h); }
        key = *h.wild_character() as i32;
        *h.key_typed().cast_mut() = true;
    }
    key
});
export!(reovim_wildmenu_process_key, (line:*mut c_void,key:i32,xp:*mut c_void) -> i32, h, {
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    if current == context(h,3) { return reovim_wildmenu_process_key_menunames(line,key,xp,h); }
    if [4,6,5].iter().any(|&index| current == context(h,index)) { return reovim_wildmenu_process_key_filenames(line,key,xp,h); }
    key
});
export!(reovim_wildmenu_cleanup, (line:*mut c_void) -> (), h, {
    if *h.wildmenu_enabled() == 0 || *h.wildmenu_showing() == 0 { return; }
    let w = &*h.windows();
    let typed = *h.key_typed();
    let disabled = *w.redrawing_disabled();
    if command_load::<i32>(h,line,13) != 0 { *w.redrawing_disabled() = 0; }
    h.no_search_highlight(true);
    if *h.wildmenu_showing() == 2 {
        *w.cmdline_row() -= 1;
        reovim_redrawcmd(h);
        *h.wildmenu_showing() = 0;
    } else if *h.wildmenu_saved_status() != -1 {
        *w.last_status().cast_mut() = *h.wildmenu_saved_status() as i64;
        *w.min_height().cast_mut() = *h.wildmenu_saved_height() as i64;
        crate::value::window::reovim_last_status(false,h.windows());
        crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        reovim_redrawcmd(h);
        *h.wildmenu_saved_status() = -1;
        *h.wildmenu_showing() = 0;
    } else {
        crate::upcalls_l6_screen::reovim_upcall_l6s_win_redraw_last_status(*w.topframe());
        *h.wildmenu_showing() = 0;
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_statuslines();
    }
    *h.key_typed().cast_mut() = typed;
    if command_load::<i32>(h,line,13) != 0 { *w.redrawing_disabled() = disabled; }
});
export!(reovim_addstar, (filename:*mut u8,length:usize,current:i32) -> *mut u8, h, {
    let mut length=length;
    let source = core::slice::from_raw_parts(filename,length);
    if ![4,19,5,6,20].iter().any(|&index| current == context(h,index)) {
        let literals = core::slice::from_raw_parts(h.star_literal_contexts(),crate::options::STAR_LITERAL_COUNT);
        if literals.contains(&current) || ((current == context(h,21) || current == context(h,35)) && *filename == b'/') {
            let copy = crate::options::retired::xmalloc(length+1);
            ptr::copy_nonoverlapping(filename,copy,length);
            *copy.add(length) = 0;
            return copy;
        }
        let custom = current == context(h,32) || current == context(h,33);
        let buffer = current == context(h,18);
        let capacity = length+2+source.iter().filter(|&&value| matches!(value,b'*' | b'~') || (buffer && value == b'.') || (custom && value == b'\\')).count();
        let result = crate::options::retired::xmalloc(capacity);
        *result = b'^';
        let mut offset = 1;
        let mut index = 0;
        while index < length {
            if !custom && source[index] == b'\\' { index += 1; if index == length { break; } }
            match source[index] {
                b'*' => { *result.add(offset) = b'.'; offset += 1; },
                b'~' => { *result.add(offset) = b'\\'; offset += 1; },
                b'?' => { *result.add(offset) = b'.'; offset += 1; index += 1; continue; },
                b'.' if buffer => { *result.add(offset) = b'\\'; offset += 1; },
                b'\\' if custom => { *result.add(offset) = b'\\'; offset += 1; },
                _ => {},
            }
            *result.add(offset) = source[index];
            offset += 1;
            index += 1;
        }
        *result.add(offset) = 0;
        result
    } else {
        let result = crate::options::retired::xmalloc(length+4);
        ptr::copy_nonoverlapping(filename,result,length);
        *result.add(length) = 0;
        let tail = crate::paths::retired::entry_path_tail(result);
        let mut star = length > 0 && *result.add(length-1) == b'*';
        let mut index = length as isize-2;
        while index >= 0 {
            if *result.offset(index) != b'\\' { break; }
            star = !star;
            index -= 1;
        }
        if (*result != b'~' || tail != result) && !star && !bytes(tail).contains(&b'$') && !bytes(result).contains(&b'`') {
            *result.add(length) = b'*';
            length += 1;
        } else if length > 0 && *result.add(length-1) == b'$' { length -= 1; }
        *result.add(length) = 0;
        result
    }
});
export!(reovim_set_context_for_wildcard_arg, (command:*mut c_void,argument:*const u8,filter:bool,xp:*mut c_void,completion:*mut i32) -> (), h, {
    let mut quoted = false;
    let mut word = ptr::null();
    *field::<*const u8>(xp,crate::options::EXPAND_PATTERN) = skipwhite(argument);
    let mut text = load::<*const u8>(xp,crate::options::EXPAND_PATTERN);
    while *text != 0 {
        let character = crate::utf8::reovim_utf_ptr2char(text);
        if character == 92 && *text.add(1) != 0 { text = text.add(1); }
        else if character == 96 {
            if !quoted { *field::<*const u8>(xp,crate::options::EXPAND_PATTERN) = text; word = text.add(1); }
            quoted = !quoted;
        } else if matches!(character,124 | 10 | 34 | 32 | 9) {
            let mut length = 0;
            while *text != 0 {
                let value = crate::utf8::reovim_utf_ptr2char(text);
                if value == 96 || crate::upcalls_l4_eval::reovim_upcall_l4e_x_isfilec_or_wc(value) { break; }
                length = h.cluster_length(text) as usize;
                text = text.add(length);
            }
            if quoted { word = text; } else { *field::<*const u8>(xp,crate::options::EXPAND_PATTERN) = text; }
            text = text.sub(length);
        }
        text = text.add(h.cluster_length(text) as usize);
    }
    if !word.is_null() && quoted { *field::<*const u8>(xp,crate::options::EXPAND_PATTERN) = word; }
    *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,4);
    if filter || (!command.is_null() && matches!(load::<i32>(command,crate::options::EX_COMMAND_INDEX),value if value == crate::options::BANG_COMMAND || value == crate::options::TERMINAL_COMMAND)) || *completion == context(h,31) {
        *field::<bool>(xp,crate::options::EXPAND_SHELL) = true;
        if load::<*const u8>(xp,crate::options::EXPAND_PATTERN) == skipwhite(argument) { *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,5); }
    }
    let pattern = load::<*const u8>(xp,crate::options::EXPAND_PATTERN);
    if *pattern == b'$' {
        let table = crate::value::mbyte::retired::reovim_width_options().chartab;
        text = pattern.add(1);
        while *text != 0 && *table.add(*text as usize) & 0x20 != 0 { text = text.add(1); }
        if *text == 0 {
            *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,16);
            *field::<*const u8>(xp,crate::options::EXPAND_PATTERN) = pattern.add(1);
            if *completion != context(h,32) && *completion != context(h,33) { *completion = context(h,16); }
        }
    }
    let pattern = load::<*mut u8>(xp,crate::options::EXPAND_PATTERN);
    if *pattern == b'~' {
        text = pattern.add(1);
        while *text != 0 && *text != b'/' { text = text.add(1); }
        if *text == 0 && text > pattern.add(1) && crate::options::retired::match_user(pattern.add(1)) >= 1 {
            *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,34);
            *field::<*mut u8>(xp,crate::options::EXPAND_PATTERN) = pattern.add(1);
        }
    }
});

pub type UserExpand = unsafe extern "C" fn(*const u8, i32, *mut crate::value::Value) -> *mut c_void;
export!(reovim_call_user_expand_func, (callback:UserExpand,xp:*mut c_void) -> *mut c_void, h, {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let saved_context = *h.current_context();
    let name = load::<*const u8>(xp,crate::options::EXPAND_ARGUMENT);
    if name.is_null() || *name == 0 || load::<*mut u8>(xp,crate::options::EXPAND_LINE).is_null() { return ptr::null_mut(); }
    let mut keep = 0;
    let text = command_load::<*mut u8>(h,line,0);
    if !text.is_null() {
        let end = text.add(command_load::<i32>(h,line,2) as usize);
        keep = *end;
        *end = 0;
    }
    let length = load::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH);
    let mut pattern_buf = Vec::with_capacity(length + 1);
    pattern_buf.extend_from_slice(core::slice::from_raw_parts(load::<*const u8>(xp,crate::options::EXPAND_PATTERN), length));
    pattern_buf.push(0);
    let mut arguments = [
        crate::value::Value{kind:2,lock:0,data:crate::value::Payload{string:pattern_buf.as_mut_ptr()}},
        crate::value::Value{kind:2,lock:0,data:crate::value::Payload{string:load(xp,crate::options::EXPAND_LINE)}},
        crate::value::Value{kind:1,lock:0,data:crate::value::Payload{number:load::<i32>(xp,crate::options::EXPAND_COLUMN) as i64}},
        crate::value::Value{kind:0,lock:0,data:crate::value::Payload{number:0}},
    ];
    *h.current_context().cast_mut() = load(xp,crate::options::EXPAND_SCRIPT_CONTEXT);
    let result = callback(name,3,arguments.as_mut_ptr());
    *h.current_context().cast_mut() = saved_context;
    let text = command_load::<*mut u8>(h,line,0);
    if !text.is_null() { *text.add(command_load::<i32>(h,line,2) as usize) = keep; }
    result
});
export!(reovim_ExpandUserDefined, (pattern:*const u8,xp:*mut c_void,expression:*mut crate::regex::Match,matches:*mut *mut *mut u8,count:*mut i32) -> i32, h, {

    let fuzzy = reovim_cmdline_fuzzy_complete(pattern,h);
    *matches = ptr::null_mut();
    *count = 0;
    let returned = reovim_call_user_expand_func(crate::options::retired::call_func_retstr,xp,h).cast::<u8>();
    if returned.is_null() { return 0; }
    let has_pattern = *load::<*mut u8>(xp,crate::options::EXPAND_PATTERN) != 0;
    let mut start = returned;
    if fuzzy {
        let mut items: Vec<FuzzyString> = Vec::new();
        while *start != 0 {
            let mut end = start;
            while *end != 0 && *end != b'\n' { end = end.add(1); }
            let keep = *end;
            *end = 0;
            let score = if has_pattern { h.fuzzy_string_match(start,pattern) } else { 0 };
            let matched = !has_pattern || score != i32::MIN;
            *end = keep;
            if matched {
                let length = end.offset_from(start) as usize;
                let text = crate::options::retired::xmalloc(length+1);
                ptr::copy_nonoverlapping(start,text,length);
                *text.add(length) = 0;
                items.push(FuzzyString{index: items.len() as i32, text, score});
            }
            start = if *end == 0 { end } else { end.add(1) };
        }
        crate::allocation::xfree(returned.cast());
        export_fuzzy_matches(&mut items, matches, count, false);
    } else {
        let mut items: Vec<*mut u8> = Vec::new();
        while *start != 0 {
            let mut end = start;
            while *end != 0 && *end != b'\n' { end = end.add(1); }
            let keep = *end;
            *end = 0;
            let matched = !has_pattern || crate::regex::reovim_vim_regexec_string(expression,start,0,false,&raw const crate::regex::reovim_regex_host);
            *end = keep;
            if matched {
                let length = end.offset_from(start) as usize;
                let text = crate::options::retired::xmalloc(length+1);
                ptr::copy_nonoverlapping(start,text,length);
                *text.add(length) = 0;
                items.push(text);
            }
            start = if *end == 0 { end } else { end.add(1) };
        }
        crate::allocation::xfree(returned.cast());
        export_matches_from_slice(&items, matches, count);
    }
    1
});
export!(reovim_process_user_list, (list:*mut crate::value::List,matches:*mut *mut *mut u8,count:*mut i32) -> (), h, {

    let mut array = crate::garray::GArray{len:0,maxlen:0,itemsize:core::mem::size_of::<*mut u8>() as i32,growsize:3,data:ptr::null_mut()};
    let mut item = if list.is_null() { ptr::null_mut() } else { (*list).first };
    while !item.is_null() {
        if (*item).value.kind == 2 && !(*item).value.data.string.is_null() {
            let text = copy_text(h,(*item).value.data.string);
            crate::garray::reovim_ga_grow((*(*h.windows()).values()).array(),&mut array,1);
            *array.data.cast::<*mut u8>().add(array.len as usize) = text;
            array.len += 1;
        }
        item = (*item).next;
    }
    crate::value::reovim_tv_list_unref((*h.windows()).values(),list);
    *matches = array.data.cast();
    *count = array.len;
});
export!(reovim_ExpandUserList, (xp:*mut c_void,matches:*mut *mut *mut u8,count:*mut i32) -> i32, h, {
    *matches = ptr::null_mut();
    *count = 0;
    let list = reovim_call_user_expand_func(crate::options::retired::call_func_retlist,xp,h).cast::<crate::value::List>();
    if list.is_null() { return 0; }
    reovim_process_user_list(list,matches,count,h);
    1
});
export!(reovim_ExpandUserLua, (xp:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8) -> i32, h, {
    let mut value = crate::value::Value{kind:0,lock:0,data:crate::value::Payload{number:0}};
    h.call_user_lua(xp,&mut value);
    if value.kind != 4 { crate::value::typval_retired::entry_tv_clear(&mut value); return 0; }
    reovim_process_user_list(value.data.list,matches,count,h);
    1
});
unsafe fn cached_name(names: crate::decoration::ApiObject, index: i32) -> *mut u8 {
    // SAFETY: `names` is an owned `ApiObject` array; `index < size` keeps pointer in bounds.
    unsafe {
        if names.kind == 5 && index < names.data.array.size as i32 {
            let value = names.data.array.items.offset(index as isize);
            if (*value).kind == 4 {
                return (*value).data.string.data;
            }
        }
        ptr::null_mut()
    }
}
export!(reovim_get_healthcheck_names, (_xp:*mut c_void,index:i32) -> *mut u8, h, {
    let generation = h.prompt_generation();
    let needs_refresh = LUA_NAME_CACHE.with_borrow(|c| c.health_generation != generation || c.health_generation == 0);
    if needs_refresh {
        let mut error = crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
        let result = crate::options::retired::completion_lua_names(0,ptr::null(),&mut error);
        h.clear_error(&mut error);
        let old = LUA_NAME_CACHE.with_borrow_mut(|c| {
            let prev = c.health_names;
            c.health_names = result;
            c.health_generation = generation;
            prev
        });
        h.free_api_object(old);
    }
    let names = LUA_NAME_CACHE.with_borrow(|c| c.health_names);
    cached_name(names, index)
});
export!(reovim_get_lsp_arg, (xp:*mut c_void,index:i32) -> *mut u8, h, {
    let line = load::<*const u8>(xp,crate::options::EXPAND_LINE);
    let line_bytes = bytes(line);
    let generation = h.prompt_generation();
    let needs_refresh = LUA_NAME_CACHE.with_borrow(|c| {
        c.lsp_generation != generation || c.lsp_line.is_empty() || c.lsp_line.as_slice() != line_bytes
    });
    if needs_refresh {
        let mut error = crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
        let result = crate::options::retired::completion_lua_names(1,line,&mut error);
        h.clear_error(&mut error);
        let old = LUA_NAME_CACHE.with_borrow_mut(|c| {
            c.lsp_line.clear();
            c.lsp_line.extend_from_slice(line_bytes);
            let prev = c.lsp_names;
            c.lsp_names = result;
            c.lsp_generation = generation;
            prev
        });
        h.free_api_object(old);
    }
    let names = LUA_NAME_CACHE.with_borrow(|c| c.lsp_names);
    cached_name(names, index)
});

export!(reovim_set_context_in_filter_cmd, (xp:*mut c_void,argument:*const u8) -> *const u8, h, {
    let mut argument=argument;
    if *argument != 0 { argument = crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_skip_vimgrep_pat(argument.cast_mut(),ptr::null_mut(),ptr::null_mut()); }
    if argument.is_null() || *argument == 0 {
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,9);
        return ptr::null();
    }
    skipwhite(argument)
});
export!(reovim_set_context_in_match_cmd, (xp:*mut c_void,argument:*const u8) -> *const u8, h, {
    let mut argument=argument;
    if *argument == 0 || !matches!(*argument,0 | b'|' | b'"' | b'\n') {
        crate::upcalls_l6_ui::reovim_upcall_l6u_syn_set_context_echohl(xp, argument);
        argument = skipwhite(crate::text::reovim_text_skiptowhite(argument));
        if *argument != 0 {
            *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,9);
            argument = crate::regex::reovim_skip_regexp_ex(argument.add(1).cast_mut(),*argument as i32,
                crate::options::reovim_magic_isset(h) as i32,ptr::null_mut(),ptr::null_mut(),ptr::null_mut(),&raw const crate::regex::reovim_regex_host);
        }
    }
    h.completion_next_command(argument)
});
export!(reovim_expand_files_and_dirs, (xp:*mut c_void,pattern:*mut u8,matches:*mut *mut *mut u8,count:*mut i32,flags:i32,options:i32) -> i32, h, {
    let mut pattern=pattern; let mut flags=flags;
    let backslash = load::<i32>(xp,crate::options::EXPAND_BACKSLASH);
    let owned = backslash != 0;
    if owned {
        pattern = copy_text(h,pattern);
        let mut length = bytes(pattern).len();
        let mut index = 0;
        while index < length {
            if *pattern.add(index) == b'\\' {
                let rest = core::slice::from_raw_parts(pattern.add(index),length-index);
                let remove = if backslash & 2 != 0 && rest.starts_with(b"\\\\\\ ") { 3 }
                    else if backslash & 1 != 0 && rest.starts_with(b"\\ ") { 1 }
                    else if backslash & 4 != 0 && rest.starts_with(b"\\\\,") { 2 }
                    else { 0 };
                if remove != 0 {
                    ptr::copy(pattern.add(index+remove),pattern.add(index),length-index-remove+1);
                    length -= remove;
                }
            }
            index += 1;
        }
    }
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    let result = if current == crate::options::COMPLETION_FIND_CONTEXT { crate::options::retired::expand_findfunc(pattern,matches,count) }
    else {
        if current == context(h,4) { flags |= 2; }
        else if current == context(h,19) { flags |= 2 | 0x80; }
        else if current == context(h,20) { flags = (flags | 1 | 0x20000) & !2; }
        else { flags = (flags | 1) & !2; }
        if options & 0x100 != 0 { flags |= 0x100; }
        crate::options::retired::expand_wildcards_eval(&mut pattern,count,matches,flags)
    };
    if owned { crate::allocation::xfree(pattern.cast()); }
    result
});
export!(reovim_globpath, (path:*mut u8,file:*mut u8,array:*mut crate::garray::GArray,options:i32,directories:bool) -> (), h, {
    let mut path=path;
    let mut storage = core::mem::MaybeUninit::<[usize;64]>::uninit();
    let xp = storage.as_mut_ptr().cast::<c_void>();
    h.completion_initialize(xp);
    *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,if directories { 6 } else { 4 });
    let capacity = crate::options::PATH_CAPACITY;
    let mut buffer_vec = vec![0u8; capacity];
    let buffer = buffer_vec.as_mut_ptr();
    let file_length = bytes(file).len();
    while *path != 0 {
        let mut length = crate::options::reovim_copy_option_part(&mut path,buffer,capacity,c",".as_ptr().cast_mut().cast(),h);
        let separator = usize::from(length != 0 && *buffer.add(length-1) != b'/');
        if length + separator + file_length < capacity {
            if separator != 0 { *buffer.add(length) = b'/'; length += 1; }
            ptr::copy_nonoverlapping(file,buffer.add(length),file_length+1);
            let mut matches = ptr::null_mut();
            let mut count = 0;
            reovim_ExpandFromContext(xp,buffer,&mut matches,&mut count,0x40 | options,h);
            if count > 0 {
                reovim_ExpandEscape(xp,buffer,count,matches,0x40 | options,h);
                crate::garray::reovim_ga_grow((*(*h.windows()).values()).array(),array,count);
                ptr::copy_nonoverlapping(matches,(*array).data.cast::<*mut u8>().add((*array).len as usize),count as usize);
                (*array).len += count;
                crate::allocation::xfree(matches.cast());
            }
        }
    }
});

export!(reovim_copy_substring_from_pos, (start:*mut crate::value::mbyte::Position,end:*mut crate::value::mbyte::Position,result:*mut *mut u8,match_end:*mut crate::value::mbyte::Position) -> i32, h, {

    if (*start).line > (*end).line || ((*start).line == (*end).line && (*start).col >= (*end).col) { return 0; }
    let exact = *h.wildoption_flags() & crate::options::COMPLETION_EXACT_TEXT != 0;
    let single = (*start).line == (*end).line;
    let mut text = Vec::<u8>::new();
    let first = h.completion_current_line((*start).line);
    let first_length = if single { ((*end).col-(*start).col) as usize }
        else { bytes(first).len()-(*start).col as usize };
    text.extend_from_slice(core::slice::from_raw_parts(first.add((*start).col as usize),first_length));
    if !single {
        text.extend_from_slice(if exact { b"\\n" } else { b"\n" });
        for line in (*start).line+1..(*end).line {
            let value = h.completion_current_line(line);
            text.extend_from_slice(bytes(value));
            text.extend_from_slice(if exact { b"\\n" } else { b"\n" });
        }
    }
    let last = h.completion_current_line((*end).line);
    let word_end = h.completion_word_end(last.add((*end).col as usize));
    let last_length = word_end.offset_from(last) as usize;
    let offset = if single { (*end).col as usize } else { 0 };
    text.extend_from_slice(core::slice::from_raw_parts(last.add(offset),last_length-offset));
    let owned = crate::options::retired::xmalloc(text.len()+1);
    ptr::copy_nonoverlapping(text.as_ptr(),owned,text.len());
    *owned.add(text.len()) = 0;
    *result = owned;
    (*match_end).line = (*end).line;
    (*match_end).col = last_length as i32;
    1
});
export!(reovim_is_regex_match, (pattern:*mut u8,text:*mut u8) -> bool, h, {
    if bytes(pattern) == bytes(text) { return true; }
    *h.completion_error_off() += 1;
    *h.completion_message_silent() += 1;
    let program = crate::regex::reovim_vim_regcomp(pattern,3,&raw const crate::regex::reovim_regex_host);
    *h.completion_error_off() -= 1;
    *h.completion_message_silent() -= 1;
    if program.is_null() { return false; }
    let mut expression = crate::regex::Match{prog:program,start:[ptr::null_mut();10],end:[ptr::null_mut();10],col:0,ic:*h.completion_ignore_case() != 0};
    if *h.completion_ignore_case() != 0 && *h.completion_smart_case() != 0 {
        expression.ic = !crate::search::patterns::reovim_pat_has_uppercase(pattern,&raw const crate::search::patterns::retired::reovim_search_host);
    }
    *h.completion_error_off() += 1;
    *h.completion_message_silent() += 1;
    let matched = crate::regex::reovim_vim_regexec_string(&mut expression,text,0,true,&raw const crate::regex::reovim_regex_host);
    *h.completion_error_off() -= 1;
    *h.completion_message_silent() -= 1;
    h.completion_free_regex(expression.prog);
    matched
});
export!(reovim_concat_pattern_with_buffer_match, (pattern:*mut u8,length:i32,end:*mut crate::value::mbyte::Position,lowercase:bool) -> *mut u8, h, {

    let line = h.completion_current_line((*end).line);
    let suffix = line.add((*end).col as usize);
    let word_end = h.completion_word_end(suffix);
    let suffix_length = word_end.offset_from(suffix) as usize;
    let result = crate::options::retired::xmalloc(length as usize+suffix_length+1);
    ptr::copy(pattern,result,length as usize);
    if suffix_length != 0 {
        if lowercase {
            let mut temporary = Vec::with_capacity(suffix_length + 1);
            temporary.extend_from_slice(core::slice::from_raw_parts(suffix, suffix_length));
            temporary.push(0);
            let converted = crate::upcalls_l4_eval::reovim_upcall_l4e_x_strcase_save(temporary.as_ptr(),false);
            ptr::copy(converted,result.add(length as usize),suffix_length);
            crate::allocation::xfree(converted.cast());
        } else { ptr::copy(suffix,result.add(length as usize),suffix_length); }
    }
    *result.add(length as usize+suffix_length) = 0;
    result
});

#[repr(C)]
pub struct GenericCompletion {
    pub context: i32,
    pub callback: crate::options::OptionGetter,
    pub ignore_case: i32,
    pub escaped: i32,
}
export!(reovim_ExpandOther, (pattern:*mut u8,xp:*mut c_void,expression:*mut crate::regex::Match,matches:*mut *mut *mut u8,count:*mut i32) -> i32, h, {

    let mut size = 0;
    let entries = crate::completion::retired::reovim_completion_generics(&mut size);
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    for entry in core::slice::from_raw_parts(entries,size) {
        if entry.context != current { continue; }
        if entry.ignore_case != 0 { (*expression).ic = true; }
        reovim_ExpandGeneric(pattern,xp,expression,matches,count,entry.callback,entry.escaped != 0,h);
        return 1;
    }
    0
});

export!(reovim_ExpandFromContext, (xp:*mut c_void,pattern:*mut u8,matches:*mut *mut *mut u8,count:*mut i32,options:i32) -> i32, h, {
    let mut pattern=pattern;
    let flags = reovim_map_wildopts_to_ewflags(options,h);
    let fuzzy = reovim_cmdline_fuzzy_complete(pattern,h) && reovim_cmdline_fuzzy_completion_supported(xp,h);
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    if [context(h,4),context(h,6),context(h,19),crate::options::COMPLETION_FIND_CONTEXT,context(h,20)].contains(&current) {
        return reovim_expand_files_and_dirs(xp,pattern,matches,count,flags,options,h);
    }
    *matches = ptr::null_mut(); *count = 0;
    if current == context(h,0) {
        let help = if *pattern == 0 { c"help".as_ptr().cast() } else { pattern.cast_const() };
        if crate::options::retired::find_help_tags(help,count,matches,false) == 1 {
            crate::options::retired::cleanup_help_tags(*count,*matches); return 1;
        }
        return 0;
    }
    if current == context(h,5) { reovim_expand_shellcmd(pattern,matches,count,flags,h); return 1; }
    if current == context(h,29) { return crate::options::reovim_ExpandOldSetting(count,matches,h); }
    if current == context(h,18) || current == *h.completion_special_contexts() {
        return crate::value::window::reovim_ExpandBufnames(pattern,count,matches,options | if current == *h.completion_special_contexts() { 0x2000 } else { 0 },h.windows());
    }
    if current == context(h,21) || current == context(h,35) { return crate::options::retired::expand_tags(current == context(h,21),pattern,count,matches); }
    let mut directories: [*mut u8;4] = [ptr::null_mut();4];
    let mut directory_flags = 0;
    if current == *h.completion_special_contexts().add(1) { directories[0] = c"colors".as_ptr().cast_mut().cast(); directory_flags = 0x18; }
    else if current == *h.completion_special_contexts().add(2) { directories[0] = c"compiler".as_ptr().cast_mut().cast(); }
    else if current == context(h,24) { directories[0] = c"syntax".as_ptr().cast_mut().cast(); }
    else if current == context(h,25) {
        directories[0] = c"syntax".as_ptr().cast_mut().cast();
        directories[1] = c"indent".as_ptr().cast_mut().cast();
        directories[2] = c"ftplugin".as_ptr().cast_mut().cast();
    } else if current == context(h,26) { directories[0] = c"keymap".as_ptr().cast_mut().cast(); }
    if !directories[0].is_null() { return crate::options::retired::ExpandRTDir(pattern,directory_flags,count,matches,directories.as_mut_ptr()); }
    if current == context(h,33) { return reovim_ExpandUserList(xp,matches,count,h); }
    if current == *h.completion_special_contexts().add(3) { return reovim_ExpandUserLua(xp,count,matches,h); }
    if current == *h.completion_special_contexts().add(4) { return crate::options::retired::ExpandPackAddDir(pattern,count,matches); }
    if current == *h.completion_special_contexts().add(5) { return crate::options::retired::expand_runtime_cmd(pattern,count,matches); }
    if current == context(h,1) { return reovim_expand_pattern_in_buf(pattern,load(xp,crate::options::EXPAND_SEARCH_DIRECTION),matches,count,h); }
    let mut owned_buf: Vec<u8> = Vec::new();
    if current == context(h,10) && has_prefix(pattern, b"^s:") {
        let prefix = b"^<SNR>\\d\\+_";
        let suffix = &bytes(pattern)[3..];
        owned_buf.reserve(prefix.len() + suffix.len() + 1);
        owned_buf.extend_from_slice(prefix);
        owned_buf.extend_from_slice(suffix);
        owned_buf.push(0);
        pattern = owned_buf.as_mut_ptr();
    }
    if current == *h.completion_special_contexts().add(6) { return h.completion_lua_matches(count,matches); }
    let mut expression = crate::regex::Match{prog:ptr::null_mut(),start:[ptr::null_mut();10],end:[ptr::null_mut();10],col:0,ic:false};
    if !fuzzy {
        expression.prog = crate::regex::reovim_vim_regcomp(pattern,i32::from(crate::options::reovim_magic_isset(h)),&raw const crate::regex::reovim_regex_host);
        if expression.prog.is_null() { return 0; }
        expression.ic = crate::search::patterns::reovim_ignorecase_opt(pattern,*h.completion_ignore_case(),*h.completion_smart_case(),&raw const crate::search::patterns::retired::reovim_search_host) != 0;
    }
    let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    let result = if current == context(h,22) || current == context(h,23) {
        reovim_ExpandSettings(xp,&mut expression,pattern,count,matches,fuzzy,h)
    } else if current == context(h,28) { crate::options::reovim_ExpandStringSetting(xp,(&mut expression as *mut crate::regex::Match).cast(),count,matches,h) }
    else if current == context(h,27) { crate::options::reovim_ExpandSettingSubtract(xp,(&mut expression as *mut crate::regex::Match).cast(),count,matches,h) }
    else if current == *h.completion_special_contexts().add(7) { h.completion_mappings(pattern,&mut expression,count,matches) }
    else if current == context(h,14) { crate::options::retired::expand_argopt(pattern,xp,&mut expression,matches,count) }
    else if current == context(h,32) { reovim_ExpandUserDefined(pattern,xp,&mut expression,matches,count,h) }
    else { reovim_ExpandOther(pattern,xp,&mut expression,matches,count,h) };
    if !fuzzy { h.completion_free_regex(expression.prog); }
    result
});

export!(reovim_expand_pattern_in_buf, (pattern:*mut u8,direction:i32,matches:*mut *mut *mut u8,count:*mut i32) -> i32, h, {
    let exact = *h.wildoption_flags() & crate::options::COMPLETION_EXACT_TEXT != 0;
    let state = &*crate::completion::retired::reovim_completion_runtime();
    let has_range = *state.search_first != 0;
    *matches = ptr::null_mut(); *count = 0;
    if pattern.is_null() || *pattern == 0 { return 0; }
    let length = bytes(pattern).len();
    let zero = crate::value::mbyte::Position{line:0,col:0,extra:0};
    let mut position = if has_range { crate::value::mbyte::Position{line:*state.search_first,..zero} }
        else { *crate::completion::retired::reovim_completion_search_origin() };
    let mut previous = zero;
    let mut end = zero;
    let mut word_end = zero;
    let flags = 0x10 | 0x80 | 0x800 | 0x08 | if has_range { 0x100 } else { 0 };
    let mut array = crate::garray::GArray{len:0,maxlen:0,itemsize:core::mem::size_of::<*mut u8>() as i32,growsize:10,data:ptr::null_mut()};
    let mut looped = false;
    let mut started = false;
    loop {
        *h.completion_error_off() += 1;
        *h.completion_message_silent() += 1;
        let found = crate::search::patterns::reovim_searchit(ptr::null_mut(),*(*h.windows()).current_buf(),&mut position,&mut end,direction,pattern,length,1,flags,2,ptr::null_mut(),&raw const crate::search::patterns::retired::reovim_search_host);
        *h.completion_message_silent() -= 1;
        *h.completion_error_off() -= 1;
        if found == 0 { break; }
        if has_range && (position.line < *state.search_first || position.line > *h.completion_search_last()) { break; }
        if started && ((direction == 1 && (position.line,position.col) <= (previous.line,previous.col))
            || (direction == -1 && (previous.line,previous.col) <= (position.line,position.col))) {
            if looped { break; }
            looped = true;
        }
        started = true;
        previous = position;
        if h.completion_character_available() || *h.completion_interrupt() {
            if *h.completion_interrupt() { h.completion_peek_character(); *h.completion_interrupt() = false; }
            for index in 0..array.len as usize { crate::allocation::xfree((*array.data.cast::<*mut u8>().add(index)).cast()); }
            crate::allocation::xfree(array.data.cast());
            return 0;
        }
        if end.line > load::<i32>(*(*h.windows()).current_buf(),crate::options::COMPLETION_LINE_COUNT) {
            position = crate::value::mbyte::Position{line:1,col:0,extra:0};
            continue;
        }
        let mut full = ptr::null_mut();
        if reovim_copy_substring_from_pos(&mut position,&mut end,&mut full,&mut word_end,h) == 0 { break; }
        let mut value = full;
        if !exact {
            value = reovim_concat_pattern_with_buffer_match(pattern,length as i32,&mut end,false,h);
            if !reovim_is_regex_match(value,full,h) {
                crate::allocation::xfree(value.cast());
                value = reovim_concat_pattern_with_buffer_match(pattern,length as i32,&mut end,true,h);
                if !reovim_is_regex_match(value,full,h) {
                    crate::allocation::xfree(value.cast());
                    crate::allocation::xfree(full.cast());
                    continue;
                }
            }
            crate::allocation::xfree(full.cast());
        }
        for index in 0..array.len as usize {
            if bytes(value) == bytes(*array.data.cast::<*mut u8>().add(index)) {
                crate::allocation::xfree(value.cast()); value = ptr::null_mut(); break;
            }
        }
        if !value.is_null() {
            crate::garray::reovim_ga_grow((*(*h.windows()).values()).array(),&mut array,1);
            *array.data.cast::<*mut u8>().add(array.len as usize) = value;
            array.len += 1;
            if array.len > 300 { break; }
        }
        if has_range { position = word_end; }
    }
    *matches = array.data.cast(); *count = array.len;
    1
});

export!(reovim_expand_shellcmd_onedir, (pattern:*mut u8,path_length:usize,matches:*mut *mut *mut u8,count:*mut i32,flags:i32,table:*mut crate::hashtab::HashTable,array:*mut crate::garray::GArray) -> (), h, {
    let mut pattern=pattern;
    if crate::options::retired::expand_wildcards(1,&mut pattern,count,matches,flags) != 1 { return; }
    crate::garray::reovim_ga_grow((*(*h.windows()).values()).array(),array,*count);
    for index in 0..*count as usize {
        let mut name = *(*matches).add(index);
        let length = bytes(name).len();
        if length > path_length {
            let hash = crate::reovim_hash_hash(name.add(path_length));
            let item = crate::hashtab::reovim_hash_lookup((*table).array,(*table).mask,name.add(path_length),length-path_length,hash,(*(*h.windows()).values()).removed());
            if (*item).key.is_null() || (*item).key == (*(*h.windows()).values()).removed() {
                ptr::copy(name.add(path_length),name,length-path_length+1);
                *(*array).data.cast::<*mut u8>().add((*array).len as usize) = name;
                (*array).len += 1;
                h.completion_hash_insert(table,item,name,hash);
                name = ptr::null_mut();
            }
        }
        crate::allocation::xfree(name.cast());
    }
    crate::allocation::xfree((*matches).cast());
});
export!(reovim_expand_shellcmd, (file_pattern:*mut u8,matches:*mut *mut *mut u8,count:*mut i32,flags:i32) -> (), h, {
    let mut flags=flags;
    let mut buffer_vec = vec![0u8; crate::options::PATH_CAPACITY];
    let buffer = buffer_vec.as_mut_ptr();
    let mut pattern_vec = Vec::from(bytes(file_pattern));
    pattern_vec.push(0);
    let pattern = pattern_vec.as_mut_ptr();
    let mut length = pattern_vec.len() - 1;
    let mut index = 0;
    while index < length {
        if *pattern.add(index) == b'\\' && *pattern.add(index+1) == b' ' {
            ptr::copy(pattern.add(index+1),pattern.add(index),length-index);
            length -= 1;
        }
        index += 1;
    }
    flags |= 2 | 0x40 | 0x2000;
    let text = bytes(pattern);
    let mut owned_path = false;
    let path = if text.starts_with(b"./") || text.starts_with(b"../") { c".".as_ptr().cast::<u8>() }
        else {
            let path = if matches!(*pattern,b'/' | b'~') { ptr::null_mut() } else { crate::options::retired::vim_getenv(c"PATH".as_ptr().cast()) };
            if path.is_null() { c"".as_ptr().cast() } else { owned_path = true; path.cast_const() }
        };
    let mut array = crate::garray::GArray{len:0,maxlen:0,itemsize:core::mem::size_of::<*mut u8>() as i32,growsize:10,data:ptr::null_mut()};
    let mut storage = core::mem::MaybeUninit::<crate::hashtab::HashTable>::uninit();
    let table = storage.as_mut_ptr();
    crate::hashtab::reovim_hash_init(table);
    let mut current_directory = false;
    let mut part = path;
    loop {
        let mut end;
        let mut path_length;
        let separator;
        if *part == 0 {
            if current_directory { break; }
            current_directory = true; flags |= 1;
            end = part; path_length = 0; separator = 0;
        } else {
            let part_bytes = bytes(part);
            path_length = part_bytes.iter().position(|&value| value == b':').unwrap_or(part_bytes.len());
            end = part.add(path_length);
            if path_length == 0 || (path_length == 1 && *part == b'.') { current_directory = true; flags |= 1; }
            else { flags &= !1; }
            separator = usize::from(path_length == 0 || *end.sub(1) != b'/');
        }
        if path_length + separator + length < crate::options::PATH_CAPACITY {
            if path_length != 0 {
                ptr::copy_nonoverlapping(part,buffer,path_length);
                *buffer.add(path_length) = 0;
                if separator != 0 { *buffer.add(path_length) = b'/'; path_length += 1; *buffer.add(path_length) = 0; }
            }
            ptr::copy_nonoverlapping(pattern,buffer.add(path_length),length+1);
            reovim_expand_shellcmd_onedir(buffer,path_length,matches,count,flags,table,&mut array,h);
        }
        if *end != 0 { end = end.add(1); }
        part = end;
    }
    *matches = array.data.cast(); *count = array.len;
    if owned_path { crate::allocation::xfree(path.cast_mut().cast()); }
    (crate::foundations::hashtab_retired::entry_hash_clear)(table);
});

internal!(reovim_get_list_range, (text:*mut *mut u8,first:*mut i32,last:*mut i32) -> i32, _h, {
    let mut got_first = false;
    *text = skipwhite(*text).cast_mut();
    if **text == b'-' || (**text).is_ascii_digit() {
        let mut length = 0;
        let mut number = 0i64;
        crate::text::reovim_text_str2nr(*text,ptr::null_mut(),&mut length,0,&mut number,ptr::null_mut(),0,false,ptr::null_mut());
        *text = (*text).add(length as usize);
        if number > i32::MAX as i64 { return 0; }
        *first = number as i32; got_first = true;
    }
    *text = skipwhite(*text).cast_mut();
    if **text == b',' {
        *text = skipwhite((*text).add(1)).cast_mut();
        let mut length = 0;
        let mut number = 0i64;
        crate::text::reovim_text_str2nr(*text,ptr::null_mut(),&mut length,0,&mut number,ptr::null_mut(),0,false,ptr::null_mut());
        if length > 0 {
            *text = skipwhite((*text).add(length as usize)).cast_mut();
            if number > i32::MAX as i64 { return 0; }
            *last = number as i32;
        } else if !got_first { return 0; }
    } else if got_first { *last = *first; }
    1
});
internal!(reovim_putcmdline, (character:i8,shift:bool) -> (), h, {
    if *h.cmdline_silent() { return; }
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    if !crate::options::retired::cmdline_external_ui() {
        *h.message_no_more() = true;
        h.message_character(character as i32);
        if shift { reovim_draw_cmdline(command_load(h,line,3),command_load::<i32>(h,line,2)-command_load::<i32>(h,line,3),h); }
        *h.message_no_more() = false;
    } else if command_load::<i32>(h,line,22) != 2 { crate::completion::ex_getln_retired::c_reovim_cmdline_special_ui(character as i32,shift,command_load(h,line,18)); }
    reovim_cursorcmd(h);
    *command_field::<u8>(h,line,20) = character as u8;
    *command_field::<bool>(h,line,21) = shift;
    h.cursor_shape();
});
internal!(reovim_unputcmdline, () -> (), h, {
    if *h.cmdline_silent() { return; }
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    *h.message_no_more() = true;
    let position = command_load::<i32>(h,line,3);
    if command_load::<i32>(h,line,2) == position && !crate::options::retired::cmdline_external_ui() { h.message_character(b' ' as i32); }
    else { reovim_draw_cmdline(position,h.cluster_length(command_load::<*mut u8>(h,line,0).add(position as usize)),h); }
    *h.message_no_more() = false;
    reovim_cursorcmd(h);
    *command_field::<u8>(h,line,20) = 0;
    h.cursor_shape();
});
internal!(reovim_put_on_cmdline, (text:*const u8,length:i32,redraw:bool) -> (), h, {
    let mut length=length;
    if length < 0 { length = bytes(text).len() as i32; }
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    reovim_realloc_cmdbuff(command_load::<i32>(h,line,2)+length+1,h);
    let buffer = command_load::<*mut u8>(h,line,0);
    let position = command_load::<i32>(h,line,3);
    let old_length = command_load::<i32>(h,line,2);
    if !command_load::<bool>(h,line,9) {
        ptr::copy(buffer.add(position as usize),buffer.add((position+length) as usize),(old_length-position) as usize);
        *command_field::<i32>(h,line,2) += length;
    } else {
        let mut characters = 0;
        let mut index = 0;
        while index < length { characters += 1; index += h.cluster_length(text.add(index as usize)); }
        index = position;
        while index < old_length && characters > 0 { characters -= 1; index += h.cluster_length(buffer.add(index as usize)); }
        if index < old_length {
            ptr::copy(buffer.add(index as usize),buffer.add((position+length) as usize),(old_length-index) as usize);
            *command_field::<i32>(h,line,2) += position+length-index;
        } else { *command_field::<i32>(h,line,2) = position+length; }
    }
    ptr::copy(text,buffer.add(position as usize),length as usize);
    *buffer.add(command_load::<i32>(h,line,2) as usize) = 0;
    if position > 0 && *buffer.add(position as usize) >= 0x80 {
        let offset = crate::value::mbyte::reovim_utf_head_off(buffer,buffer.add(position as usize),h.mbyte());
        if offset != 0 {
            *command_field::<i32>(h,line,3) -= offset;
            length += offset;
            *command_field::<i32>(h,line,4) = reovim_cmd_screencol(command_load(h,line,3),h);
        }
    }
    if redraw && !*h.cmdline_silent() {
        *h.message_no_more() = true;
        let row = *(*h.windows()).cmdline_row();
        reovim_cursorcmd(h);
        reovim_draw_cmdline(command_load(h,line,3),command_load::<i32>(h,line,2)-command_load::<i32>(h,line,3),h);
        if *(*h.windows()).cmdline_row() != row || command_load::<bool>(h,line,9) { h.cmdline_clear_eos(); }
        *h.message_no_more() = false;
    }
    let mut maximum = i32::MAX;
    if *h.key_typed() { maximum = (*(*h.windows()).columns()).wrapping_mul(*(*h.windows()).rows()); if maximum < 0 { maximum = i32::MAX; } }
    let mut index = 0;
    while index < length {
        let position = command_load::<i32>(h,line,3);
        let text = command_load::<*mut u8>(h,line,0).add(position as usize);
        let cells = if *h.cmdline_stars() > 0 { 1 } else { crate::options::retired::ptr2cells(text) };
        reovim_correct_screencol(position,cells,command_field(h,line,4),h);
        if command_load::<i32>(h,line,4)+cells < maximum { *command_field::<i32>(h,line,4) += cells; }
        let extra = (h.cluster_length(text)-1).min(length-index-1);
        *command_field::<i32>(h,line,3) += extra+1;
        index += extra+1;
    }
    if redraw { h.cmdline_message_check(); }
});
internal!(reovim_redrawcmdprompt, () -> (), h, {
    if *h.cmdline_silent() { return; }
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    if crate::options::retired::cmdline_external_ui() { *command_field::<i32>(h,line,22) = 2; return; }
    let first = command_load::<i32>(h,line,5);
    if first != 0 { h.message_character(first); }
    let prompt = command_load::<*mut u8>(h,line,7);
    if !prompt.is_null() {
        h.cmdline_prompt_text(prompt,command_load(h,line,8),false);
        *command_field::<i32>(h,line,6) = *(*h.windows()).message_column() + (*(*h.windows()).message_row()-*(*h.windows()).cmdline_row())* *(*h.windows()).columns();
        if command_load::<i32>(h,line,5) != 0 { *command_field::<i32>(h,line,6) -= 1; }
    } else { for _ in 0..command_load::<i32>(h,line,6) { h.message_character(b' ' as i32); } }
});
internal!(reovim_ccheck_abbr, (character:i32) -> i32, h, {
    if *h.cmdline_paste_mode() != 0 || *h.cmdline_no_abbreviation() { return 0; }
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let text = command_load::<*mut u8>(h,line,0);
    let length = command_load::<i32>(h,line,2);
    let mut start = 0;
    while start < length && matches!(*text.add(start as usize),b' ' | b'\t') { start += 1; }
    if length-start > 5 && *text.add(start as usize) == b'\'' && *text.add(start as usize+2) == b',' && *text.add(start as usize+3) == b'\'' { start += 5; }
    else { start = 0; }
    i32::from(h.cmdline_check_abbreviation(character,text,command_load(h,line,3),start))
});
internal!(reovim_check_opt_wim, () -> i32, h, {
    let text = bytes(*h.cmdline_wildmode());
    let mut flags = [0u8;4];
    let mut slot = 0;
    let mut offset = 0;
    while offset < text.len() {
        let start = offset;
        while offset < text.len() && text[offset].is_ascii_alphabetic() { offset += 1; }
        if offset < text.len() && !matches!(text[offset],b',' | b':') { return 0; }
        let index = match &text[start..offset] {
            b"longest" => 0,b"full" => 1,b"list" => 2,b"lastused" => 3,b"noselect" => 4,_ => return 0,
        };
        flags[slot] |= *h.cmdline_wildmode_values().add(index);
        if offset == text.len() { break; }
        if text[offset] == b',' { if slot == 3 { return 0; } slot += 1; }
        offset += 1;
    }
    while slot < 3 { flags[slot+1] = flags[slot]; slot += 1; }
    ptr::copy_nonoverlapping(flags.as_ptr(),h.cmdline_wildmode_flags(),4);
    1
});

export!(reovim_set_cmd_index, (command:*const u8,ex:*mut c_void,xp:*mut c_void,completion:*mut i32) -> *const u8, h, {
    let fuzzy = reovim_cmdline_fuzzy_complete(command,h);
    let mut text = command;
    if !fuzzy && *h.completion_ignore_case() == 0 && *command == b'k' && *command.add(1) != b'e' {
        *field::<i32>(ex,crate::options::EX_COMMAND_INDEX) = *h.completion_command_ids();
        text = command.add(1);
    } else {
        while (*text).is_ascii_alphabetic() || *text == b'*' { text = text.add(1); }
        if (*command).is_ascii_uppercase() {
            while (*text).is_ascii_alphanumeric() || *text == b'*' { text = text.add(1); }
        }
        if has_prefix(command, b"py") && text == command.add(2) && *text == b'3' {
            text = text.add(1);
            while (*text).is_ascii_alphabetic() || *text == b'*' { text = text.add(1); }
        }
        if text == command && *text != 0 && b"@*!=><&~#".contains(&*text) { text = text.add(1); }
        let length = text.offset_from(command) as usize;
        if length == 0 { *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = crate::options::EXPAND_UNSUCCESSFUL; return ptr::null(); }
        *field::<i32>(ex,crate::options::EX_COMMAND_INDEX) = crate::options::retired::excmd_get_cmdidx(command,length);
        if (*command).is_ascii_uppercase() || (fuzzy && load::<i32>(ex,crate::options::EX_COMMAND_INDEX) != crate::options::BANG_COMMAND && *text != 0) {
            while (*text).is_ascii_alphanumeric() || *text == b'*' { text = text.add(1); }
        }
    }
    if *text == 0 && (*text.sub(1)).is_ascii_alphanumeric() { return ptr::null(); }
    if load::<i32>(ex,crate::options::EX_COMMAND_INDEX) == *h.completion_command_ids().add(1) {
        if *command == b's' && *command.add(1) != 0 && b"cgriI".contains(&*command.add(1)) {
            *field::<i32>(ex,crate::options::EX_COMMAND_INDEX) = *h.completion_command_ids().add(2);
            text = command.add(1);
        } else if (*command).is_ascii_uppercase() {
            *field::<*mut u8>(ex,crate::options::COMPLETION_EX_COMMAND) = command.cast_mut();
            text = crate::completion::user_context::usercmd_retired::find_ucmd(ex,text.cast_mut(),ptr::null_mut(),xp,completion);
            if text.is_null() { *field::<i32>(ex,crate::options::EX_COMMAND_INDEX) = *h.completion_command_ids().add(1); }
        }
    }
    if load::<i32>(ex,crate::options::EX_COMMAND_INDEX) == *h.completion_command_ids().add(1) {
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = crate::options::EXPAND_UNSUCCESSFUL; return ptr::null();
    }
    text
});

export!(reovim_showmatches_oneline, (xp:*mut c_void,matches:*mut *mut u8,count:i32,lines:i32,row:i32,width:i32,tail:bool) -> (), h, {
    let mut previous_width = 999;
    let mut index = row;
    while index < count {
        let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
        let name = *matches.add(index as usize);
        if current == context(h,35) {
            h.completion_display_text(name,crate::options::COMPLETION_DIRECTORY_HIGHLIGHT,false);
            let rest = name.add(bytes(name).len()+1);
            h.message_advance(width+1);
            h.completion_display_plain(rest);
            h.message_advance(width+3);
            h.completion_display_long(rest.add(2),crate::options::COMPLETION_DIRECTORY_HIGHLIGHT);
            break;
        }
        for _ in 0..width-previous_width { h.message_character(b' ' as i32); }
        let mut directory = false;
        let text = if [context(h,4),context(h,5),context(h,18)].contains(&current) {
            if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) != -1 {
                let expanded = crate::options::retired::expand_env_save_opt(name,true);
                let path = if expanded.is_null() { name } else { expanded };
                let halved = crate::options::retired::backslash_halve_save(path);
                directory = h.completion_is_directory(halved);
                crate::allocation::xfree(expanded.cast());
                if halved != path { crate::allocation::xfree(halved.cast()); }
            } else { directory = h.completion_is_directory(name); }
            if tail { reovim_showmatches_gettail(name,false,h) }
                else { h.completion_home_display(name,h.name_buffer(),crate::options::PATH_CAPACITY); h.name_buffer() }
        } else { if tail { reovim_showmatches_gettail(name,false,h) } else { name } };
        previous_width = h.completion_display_text(text,if directory { crate::options::COMPLETION_DIRECTORY_HIGHLIGHT } else { 0 },false);
        index += lines;
    }
    if *(*h.windows()).message_column() > 0 { h.cmdline_clear_eos(); h.message_character(b'\n' as i32); }
});
export!(reovim_showmatches, (xp:*mut c_void,display_menu:bool,display_list:bool,noselect:bool) -> i32, h, {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let mut count;
    let mut matches;
    let tail;
    if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) == -1 {
        reovim_set_expand_context(xp,h);
        if load::<i32>(xp,crate::options::EXPAND_CONTEXT) == *h.completion_special_contexts().add(6) { h.completion_lua_pattern(xp); }
        count = 0; matches = ptr::null_mut();
        let result = reovim_expand_cmdline(xp,command_load(h,line,0),command_load(h,line,3),&mut count,&mut matches,h);
        if result != -1 { return result; }
        tail = reovim_expand_showtail(xp,h);
    } else {
        count = load(xp,crate::options::EXPAND_FILE_COUNT); matches = load(xp,crate::options::EXPAND_FILES);
        tail = *(*crate::completion::retired::reovim_completion_runtime()).show_tail;
    }
    if h.completion_use_popup(display_menu && !display_list) {
        reovim_cmdline_pum_create(line,xp,matches,count,tail,noselect,h);
        *(*crate::completion::retired::reovim_completion_runtime()).selected = if noselect { -1 } else { 0 };
        h.popup_clear(); reovim_cmdline_pum_display(true,h);
        return -1;
    }
    if display_list {
        *h.completion_message_didany() = false;
        crate::value::window::eval_retired::msg_start();
        if !crate::value::window::eval_retired::reovim_buffer_messages_ui() { h.message_character(b'\n' as i32); }
        h.completion_ui_flush();
        *(*h.windows()).cmdline_row() = *(*h.windows()).message_row();
        *h.completion_message_didany() = false;
        h.completion_message_kind(c"wildlist".as_ptr().cast());
        crate::value::window::eval_retired::msg_start();
    }
    if *h.completion_interrupt() { *h.completion_interrupt() = false; }
    else if display_menu && !display_list { reovim_redraw_wildmenu(xp,count,matches,if noselect { -1 } else { 0 },tail,h); }
    else if display_list {
        let mut width = 0;
        for index in 0..count as usize {
            let name = *matches.add(index);
            let current = load::<i32>(xp,crate::options::EXPAND_CONTEXT);
            let text = if !tail && [context(h,4),context(h,5),context(h,18)].contains(&current) {
                h.completion_home_display(name,h.name_buffer(),crate::options::PATH_CAPACITY); h.name_buffer()
            } else if tail { reovim_showmatches_gettail(name,false,h) } else { name };
            width = width.max(crate::options::retired::vim_strsize(text));
        }
        let rows = if load::<i32>(xp,crate::options::EXPAND_CONTEXT) == context(h,35) { count }
        else { width += 2; let columns = ((*(*h.windows()).columns()+2)/width).max(1); (count+columns-1)/columns };
        if load::<i32>(xp,crate::options::EXPAND_CONTEXT) == context(h,35) {
            h.cmdline_prompt_text(crate::options::retired::translate(c"tagname".as_ptr().cast()),crate::options::COMPLETION_TITLE_HIGHLIGHT,false);
            h.cmdline_clear_eos(); h.message_advance(width-3);
            h.cmdline_prompt_text(crate::options::retired::translate(c" kind file\n".as_ptr().cast()),crate::options::COMPLETION_TITLE_HIGHLIGHT,false);
        }
        for row in 0..rows {
            reovim_showmatches_oneline(xp,matches,count,rows,row,width,tail,h);
            if *h.completion_interrupt() { *h.completion_interrupt() = false; break; }
        }
        *(*h.windows()).cmdline_row() = *(*h.windows()).message_row();
    }
    if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) == -1 { crate::paths::retired::entry_free_wild(count,matches); }
    -1
});

internal!(reovim_empty_pattern_magic, (pattern:*mut u8,length:usize,magic:i32) -> bool, _h, {
    let mut length=length;
    while length >= 2 && *pattern.add(length-2) == b'\\' && *pattern.add(length-1) != 0 && b"mMvVcCZ".contains(&*pattern.add(length-1)) { length -= 2; }
    length == 0 || (length > 1 && *pattern.add(length-1) == b'|' &&
        ((*pattern.add(length-2) == b'\\' && magic == 3) || (*pattern.add(length-2) != b'\\' && magic == 4)))
});
internal!(reovim_empty_pattern, (pattern:*mut u8,length:usize,delimiter:i32) -> bool, h, {
    if length == 0 { return true; }
    let mut magic = 3;
    crate::regex::reovim_skip_regexp_ex(pattern,delimiter,crate::options::reovim_magic_isset(h) as i32,
        ptr::null_mut(),ptr::null_mut(),&mut magic,&raw const crate::regex::reovim_regex_host);
    reovim_empty_pattern_magic(pattern,length,magic,h)
});

internal!(reovim_parse_pattern_and_range, (start:*mut crate::value::mbyte::Position,delimiter:*mut i32,skip:*mut i32,length:*mut i32) -> bool, h, {

    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    *skip = 0; *length = command_load(h,line,2);
    *(*crate::completion::retired::reovim_completion_runtime()).search_first = 0;
    *h.completion_search_last().cast_mut() = i32::MAX;
    let mut command_storage = core::mem::MaybeUninit::<[usize;64]>::uninit();
    let ex = command_storage.as_mut_ptr().cast::<c_void>();
    crate::completion::ex_getln_retired::c_reovim_search_parse_initialize(ex,command_load(h,line,0));
    let mut modifier_storage = core::mem::MaybeUninit::<[usize;32]>::uninit();
    let mut error = ptr::null();
    h.search_parse_modifiers(ex,&mut error,modifier_storage.as_mut_ptr().cast(),true);
    let command = h.search_skip_range(load(ex,crate::options::COMPLETION_EX_COMMAND),ptr::null_mut());
    if *command != 0 && !b"sgvlu".contains(&*command) { return false; }
    let mut text = command;
    while (*text).is_ascii_alphabetic() { text = text.add(1); }
    if *skipwhite(text) == 0 { return false; }
    let command_length = text.offset_from(command) as usize;
    let name = bytes(command);
    // strncmp also compares the terminating NUL when a minimum length is required.
    let prefix = |expected:&[u8],count:usize| -> bool {
        if count > expected.len() || count > name.len() { count == expected.len()+1 && name == expected }
        else { name[..count] == expected[..count] }
    };
    let mut optional = false;
    if prefix(b"substitute",command_length) || prefix(b"smagic",command_length)
        || prefix(b"snomagic",command_length.max(3)) || prefix(b"vglobal",command_length) {
        if *command == b's' && *command.add(1) == b'm' { *h.magic_override().cast_mut() = 1; }
        else if *command == b's' && *command.add(1) == b'n' { *h.magic_override().cast_mut() = 2; }
    } else if prefix(b"sort",command_length.max(3)) || prefix(b"uniq",command_length.max(3)) {
        if *text == b'!' { text = skipwhite(text.add(1)).cast_mut(); }
        loop { text = skipwhite(text).cast_mut(); if !(*text).is_ascii_alphabetic() { break; } text = text.add(1); }
        if *text == 0 { return false; }
    } else if prefix(b"vimgrep",command_length.max(3)) || prefix(b"vimgrepadd",command_length.max(8))
        || prefix(b"lvimgrep",command_length.max(2)) || prefix(b"lvimgrepadd",command_length.max(9)) || prefix(b"global",command_length) {
        if *text == b'!' { text = text.add(1); if *skipwhite(text) == 0 { return false; } }
        optional = *command != b'g';
    } else { return false; }
    text = skipwhite(text).cast_mut();
    let chartab = crate::value::mbyte::retired::reovim_width_options().chartab;
    let search_delimiter = if optional && *text > 0 && *chartab.add(*text as usize) & 0x20 != 0 { b' ' as i32 }
        else { let value = *text as i32; text = text.add(1); value };
    *delimiter = search_delimiter;
    let mut magic = 0;
    let end = crate::regex::reovim_skip_regexp_ex(text,search_delimiter,crate::options::reovim_magic_isset(h) as i32,ptr::null_mut(),ptr::null_mut(),&mut magic,&raw const crate::regex::reovim_regex_host);
    let last_pattern = end == text && *end as i32 == search_delimiter;
    if end == text && !last_pattern { return false; }
    if !last_pattern {
        let saved = *end; *end = 0;
        let empty = reovim_empty_pattern_magic(text,end.offset_from(text) as usize,magic,h);
        *end = saved;
        if empty { return false; }
    }
    *skip = text.offset_from(command_load::<*mut u8>(h,line,0)) as i32;
    *length = end.offset_from(text) as i32;
    let w = &*h.windows();
    let saved = load::<crate::value::mbyte::Position>(*w.current_win(),w.win_cursor());
    *field::<crate::value::mbyte::Position>(*w.current_win(),w.win_cursor()) = *start;
    h.search_parse_address(ex,&mut error,true);
    let offsets = h.search_address_offsets();
    if load::<i32>(ex,*offsets.add(2)) > 0 {
        let first = load::<i32>(ex,*offsets); let last = load::<i32>(ex,*offsets.add(1));
        *(*crate::completion::retired::reovim_completion_runtime()).search_first = first.min(last);
        *h.completion_search_last().cast_mut() = first.max(last);
    } else if *command == b's' && *command.add(1) != b'o' {
        let row = load::<crate::value::mbyte::Position>(*w.current_win(),w.win_cursor()).line;
        *(*crate::completion::retired::reovim_completion_runtime()).search_first = row; *h.completion_search_last().cast_mut() = row;
    }
    *field::<crate::value::mbyte::Position>(*w.current_win(),w.win_cursor()) = saved;
    true
});
internal!(reovim_do_incsearch_highlighting, (first:i32,delimiter:*mut i32,state:*mut c_void,skip:*mut i32,length:*mut i32) -> bool, h, {
    *skip = 0; *length = command_load(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),2);
    if *h.search_incremental() == 0 || *h.cmdline_silent() { return false; }
    *(*crate::completion::retired::reovim_completion_runtime()).search_first = 0; *h.completion_search_last().cast_mut() = i32::MAX;
    if first == b'/' as i32 || first == b'?' as i32 { *delimiter = first; return true; }
    if first != b':' as i32 { return false; }
    *h.completion_error_off() += 1;
    let result = reovim_parse_pattern_and_range(field(state,*crate::completion::ex_getln_retired::c_reovim_search_incstate_fields()),delimiter,skip,length,h);
    *h.completion_error_off() -= 1;
    result
});
export!(reovim_set_context_with_pattern, (xp:*mut c_void) -> (), h, {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    *h.completion_error_off() += 1;
    let mut skip = 0; let mut delimiter = 0; let mut length = 0;
    let valid = reovim_parse_pattern_and_range(crate::completion::retired::reovim_completion_search_origin().cast_mut(),&mut delimiter,&mut skip,&mut length,h);
    *h.completion_error_off() -= 1;
    let position = command_load::<i32>(h,line,3);
    if !valid || position <= skip || position > skip+length { return; }
    *field::<*mut u8>(xp,crate::options::EXPAND_PATTERN) = command_load::<*mut u8>(h,line,0).add(skip as usize);
    *field::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH) = (position-skip) as usize;
    *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = context(h,1);
    *field::<i32>(xp,crate::options::EXPAND_SEARCH_DIRECTION) = 1;
});
internal!(reovim_set_search_match, (position:*mut crate::value::mbyte::Position) -> (), h, {

    (*position).line += *h.search_match_lines();
    (*position).col = *h.search_match_end();
    let count = load::<i32>(*(*h.windows()).current_buf(),crate::options::COMPLETION_LINE_COUNT);
    if (*position).line > count { (*position).line = count; h.search_column_advance(*(*h.windows()).current_win(),i32::MAX); }
});

internal!(reovim_finish_incsearch_highlighting, (escaped:bool,state:*mut c_void,update:bool) -> (), h, {
    let offsets = crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();
    if !load::<bool>(state,*offsets.add(2)) { return; }
    *field::<bool>(state,*offsets.add(2)) = false;
    let w = &*h.windows();
    let saved = load::<crate::value::mbyte::Position>(state,*offsets.add(1));
    if escaped { *field::<crate::value::mbyte::Position>(*w.current_win(),w.win_cursor()) = saved; }
    else {
        let start = load::<crate::value::mbyte::Position>(state,*offsets);
        if (saved.line,saved.col,saved.extra) != (start.line,start.col,start.extra) {
            *field::<crate::value::mbyte::Position>(*w.current_win(),w.win_cursor()) = saved;
            crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark();
        }
        *field::<crate::value::mbyte::Position>(*w.current_win(),w.win_cursor()) = load(state,*offsets);
    }
    restore_search_view(h,state);
    *h.search_highlight_match() = false;
    *(*crate::completion::retired::reovim_completion_runtime()).search_first = 0; *h.completion_search_last().cast_mut() = i32::MAX;
    *h.magic_override().cast_mut() = load(state,*offsets.add(4));
    crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(*w.current_win());
    crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_all();
    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(35);
    if update { crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen(); }
});

unsafe fn restore_search_view(h: &OptionHost, state: *mut c_void) {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let offsets = crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();
        let view = field::<c_void>(state, *offsets.add(3));
        let fields = crate::completion::ex_getln_retired::c_reovim_search_view_fields();
        for index in 0..7 {
            *field::<i32>(*(*h.windows()).current_win(), *fields.add(index * 2)) =
                load(view, *fields.add(index * 2 + 1));
        }
    }
}
internal!(reovim_may_do_incsearch_highlighting, (first:i32,count:i32,state:*mut c_void) -> (), h, {
    let offsets = crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();
    crate::search::patterns::reovim_save_last_search_pattern(&raw const crate::search::patterns::retired::reovim_search_host);
    let mut delimiter = 0; let mut skip = 0; let mut length = 0;
    if !reovim_do_incsearch_highlighting(first,&mut delimiter,state,&mut skip,&mut length,h) {
        crate::search::patterns::reovim_restore_last_search_pattern(&raw const crate::search::patterns::retired::reovim_search_host);
        reovim_finish_incsearch_highlighting(false,state,true,h); return;
    }
    if h.completion_character_available() {
        crate::search::patterns::reovim_restore_last_search_pattern(&raw const crate::search::patterns::retired::reovim_search_host);
        *field::<bool>(state,*offsets.add(5)) = true; return;
    }
    *field::<bool>(state,*offsets.add(5)) = false;
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let mut next = *command_load::<*mut u8>(h,line,0).add((skip+length) as usize);
    let last_pattern = length == 0 && skip > 0 && *command_load::<*mut u8>(h,line,0).add((skip-1) as usize) == next;
    if length != 0 || last_pattern { h.search_busy_start(); h.completion_ui_flush(); }
    let w = &*h.windows();
    let first_line = *(*crate::completion::retired::reovim_completion_runtime()).search_first;
    let line_count = load::<i32>(*w.current_buf(),crate::options::COMPLETION_LINE_COUNT);
    if first_line == 0 { *field::<crate::value::mbyte::Position>(*w.current_win(),w.win_cursor()) = load(state,*offsets); }
    else {
        let cursor = field::<crate::value::mbyte::Position>(*w.current_win(),w.win_cursor());
        (*cursor).line = first_line.min(line_count);
        (*cursor).col = if first_line > line_count { i32::MAX } else { 0 };
    }
    let mut found = 0;
    if length != 0 || last_pattern {
        let mut flags = 0x10 | 0x80 | 0x800;
        if *h.search_highlight_option() == 0 { flags |= 0x400; }
        if *(*crate::completion::retired::reovim_completion_runtime()).search_first != 0 { flags |= 0x100; }
        let mut time = crate::profile_retired::profile_setlimit(500);
        let mut extra = crate::search::patterns::SearchArgs{stop_line:0,time:&mut time,timed_out:0,wrapped:0};
        *command_load::<*mut u8>(h,line,0).add((skip+length) as usize) = 0;
        *h.completion_error_off() += 1;
        found = crate::search::patterns::reovim_do_search(ptr::null_mut(),if first == b':' as i32 { b'/' as i32 } else { first },delimiter,command_load::<*mut u8>(h,line,0).add(skip as usize),length as usize,count,flags,&mut extra,&raw const crate::search::patterns::retired::reovim_search_host);
        *h.completion_error_off() -= 1;
        *command_load::<*mut u8>(h,line,0).add((skip+length) as usize) = next;
        let cursor = load::<crate::value::mbyte::Position>(*w.current_win(),w.win_cursor());
        if cursor.line < *(*crate::completion::retired::reovim_completion_runtime()).search_first || cursor.line > *h.completion_search_last() {
            found = 0; *field::<crate::value::mbyte::Position>(*w.current_win(),w.win_cursor()) = load(state,*offsets);
        }
        if *h.completion_interrupt() { h.completion_peek_character(); *h.completion_interrupt() = false; found = 0; }
        else if h.completion_character_available() { *field::<bool>(state,*offsets.add(5)) = true; }
        h.search_busy_stop();
    } else { h.no_search_highlight(true); crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(35); }
    *h.search_highlight_match() = found != 0;
    restore_search_view(h,state);
    h.search_changed_line(*w.current_win()); crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(*w.current_win());
    let mut end = load::<crate::value::mbyte::Position>(*w.current_win(),w.win_cursor());
    if found != 0 {
        *field::<crate::value::mbyte::Position>(state,*offsets.add(6)) = end;
        reovim_set_search_match(field(*w.current_win(),w.win_cursor()),h);
        crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(*w.current_win());
        *field::<crate::value::mbyte::Position>(state,*offsets.add(7)) = load(*w.current_win(),w.win_cursor());
        *field::<crate::value::mbyte::Position>(*w.current_win(),w.win_cursor()) = end;
        end = load(state,*offsets.add(7));
    }
    if !last_pattern {
        next = *command_load::<*mut u8>(h,line,0).add((skip+length) as usize);
        *command_load::<*mut u8>(h,line,0).add((skip+length) as usize) = 0;
        if reovim_empty_pattern(command_load::<*mut u8>(h,line,0).add(skip as usize),length as usize,delimiter,h) && !*h.search_highlight_disabled() {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(35); h.no_search_highlight(true);
        }
        *command_load::<*mut u8>(h,line,0).add((skip+length) as usize) = next;
    }
    crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(*w.current_win());
    if *w.ruler() != 0 && (load::<i32>(*w.current_win(),crate::value::window::WIN_STATUS_HEIGHT)>0 || crate::value::window::reovim_global_stl_height(h.windows())>0) {
        *field::<bool>(*w.current_win(),crate::value::window::WIN_REDR_STATUS) = true;
    }
    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(*w.current_win(), 35);
    crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
    *h.search_highlight_match() = false;
    crate::search::patterns::reovim_restore_last_search_pattern(&raw const crate::search::patterns::retired::reovim_search_host);
    if *command_load::<*mut u8>(h,line,0).add((skip+length) as usize) != 0 { *field::<crate::value::mbyte::Position>(*w.current_win(),w.win_cursor()) = load(state,*offsets); }
    else if found != 0 {
        *field::<crate::value::mbyte::Position>(*w.current_win(),w.win_cursor()) = end;
        *field::<crate::value::mbyte::Position>(*w.current_win(),crate::options::SEARCH_VALID_CURSOR) = end;
    }
    h.search_message_start(); reovim_redrawcmdline(h);
    *field::<bool>(state,*offsets.add(2)) = true;
});

internal!(reovim_may_add_char_to_search, (first:i32,character:*mut i32,state:*mut c_void) -> i32, h, {
    let offsets = crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();
    crate::search::patterns::reovim_save_last_search_pattern(&raw const crate::search::patterns::retired::reovim_search_host);
    let mut delimiter = 0; let mut skip = 0; let mut length = 0;
    if !reovim_do_incsearch_highlighting(first,&mut delimiter,state,&mut skip,&mut length,h) {
        crate::search::patterns::reovim_restore_last_search_pattern(&raw const crate::search::patterns::retired::reovim_search_host); return 0;
    }
    crate::search::patterns::reovim_restore_last_search_pattern(&raw const crate::search::patterns::retired::reovim_search_host);
    if load::<bool>(state,*offsets.add(2)) {
        let w = &*h.windows();
        *field::<crate::value::mbyte::Position>(*w.current_win(),w.win_cursor()) = load(state,*offsets.add(7));
        *character = h.search_cursor_character();
        if *character != 0 {
            if *h.completion_ignore_case() != 0 && *h.completion_smart_case() != 0 &&
                !crate::search::patterns::reovim_pat_has_uppercase(command_load::<*mut u8>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),0).add(skip as usize),&raw const crate::search::patterns::retired::reovim_search_host) {
                *character = crate::value::mbyte::reovim_mb_tolower(*character,h.mbyte());
            }
            let special: &[u8] = if crate::options::reovim_magic_isset(h) { b"\\~^$.*[" } else { b"\\^$" };
            if *character == delimiter || (*character >= 0 && *character <= 255 && special.contains(&(*character as u8))) {
                h.stuff_character(*character); *character = b'\\' as i32;
            }
            if crate::text_unicode::reovim_text_charlen(*character) != h.cluster_length(h.search_cursor_text()) {
                let saved = *character;
                while crate::text_unicode::reovim_text_charlen(*character) != h.cluster_length(h.search_cursor_text()) {
                    (*field::<crate::value::mbyte::Position>(*w.current_win(),w.win_cursor())).col += crate::text_unicode::reovim_text_charlen(*character);
                    *character = h.search_cursor_character();
                    h.stuff_character(*character);
                }
                *character = saved;
            }
            return 0;
        }
    }
    1
});

export!(reovim_f_getcompletion, (arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:*mut c_void) -> (), h, {

    if crate::upcalls_l4_eval::reovim_upcall_l4e_x_tv_check_for_string_arg(arguments,1) == 0 { return; }
    let v = (*h.windows()).values();
    let kind = if (*arguments.add(1)).data.string.is_null() { (*v).empty() } else { (*arguments.add(1)).data.string };
    let filtered = (*arguments.add(2)).kind != 0 && crate::value::reovim_tv_get_number_chk(v,arguments.add(2),ptr::null_mut()) != 0;
    let mut options = 0x40 | 0x04 | 0x10 | 0x08 | 0x02;
    if *h.wild_ignore_case() != 0 { options |= 0x100; }
    if !filtered { options |= 0x20; }
    if (*arguments).kind != 2 { crate::options::retired::error_message(crate::options::retired::translate(h.invalid_argument())); return; }
    let pattern = if (*arguments).data.string.is_null() { (*v).empty() } else { (*arguments).data.string };
    let mut origin = pattern;
    let mut storage = core::mem::MaybeUninit::<[usize;64]>::uninit();
    let xp = storage.as_mut_ptr().cast::<c_void>();
    if bytes(kind) == b"cmdline" {
        let length = bytes(pattern).len() as i32;
        reovim_set_cmd_context(xp,pattern.cast_mut(),length,length,0,h);
        origin = load(xp,crate::options::EXPAND_PATTERN);
        *field::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH) = bytes(origin).len();
        *field::<i32>(xp,crate::options::EXPAND_COLUMN) = length;
    } else {
        h.completion_initialize(xp);
        *field::<*const u8>(xp,crate::options::EXPAND_PATTERN) = pattern;
        *field::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH) = bytes(pattern).len();
        *field::<*const u8>(xp,crate::options::EXPAND_LINE) = pattern;
        let current = crate::completion::user_context::usercmd_retired::cmdcomplete_str_to_type(kind);
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT) = current;
        if current == context(h,9) { crate::options::retired::completion_type_error(kind); return; }
        if current == context(h,32) {
            if !has_prefix(kind, b"custom,") { crate::options::retired::completion_type_error(kind); return; }
            *field::<*const u8>(xp,crate::options::EXPAND_ARGUMENT) = kind.add(7);
        } else if current == context(h,33) {
            if !has_prefix(kind, b"customlist,") { crate::options::retired::completion_type_error(kind); return; }
            *field::<*const u8>(xp,crate::options::EXPAND_ARGUMENT) = kind.add(11);
        } else if current == context(h,2) || current == crate::options::COMPLETION_SIGN_TYPE || current == *h.completion_special_contexts().add(5) || current == context(h,31) {
            if current == context(h,2) { crate::upcalls_l6_ui::reovim_upcall_l6u_menu_set_context(xp,c"menu".as_ptr().cast(),load(xp,crate::options::EXPAND_PATTERN),false); }
            else if current == crate::options::COMPLETION_SIGN_TYPE { h.completion_sign_context(xp,load(xp,crate::options::EXPAND_PATTERN)); }
            else if current == *h.completion_special_contexts().add(5) { crate::options::retired::set_context_in_runtime_cmd(xp,load(xp,crate::options::EXPAND_PATTERN)); }
            else { let mut current = context(h,31); reovim_set_context_for_wildcard_arg(ptr::null_mut(),load(xp,crate::options::EXPAND_PATTERN),false,xp,&mut current,h); }
            *field::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH) -= load::<*const u8>(xp,crate::options::EXPAND_PATTERN).offset_from(origin) as usize;
        } else if current == context(h,7) { *crate::completion::retired::reovim_completion_selector(0) = 0; }
    }
    if load::<i32>(xp,crate::options::EXPAND_CONTEXT) == *h.completion_special_contexts().add(6) {
        *field::<i32>(xp,crate::options::EXPAND_COLUMN) = bytes(load(xp,crate::options::EXPAND_LINE)).len() as i32;
        h.completion_lua_pattern(xp);
        *field::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH) -= load::<*const u8>(xp,crate::options::EXPAND_PATTERN).offset_from(origin) as usize;
    }
    let mut expanded_vec: Vec<u8> = Vec::new();
    let (expanded, free_expanded) = if reovim_cmdline_fuzzy_completion_supported(xp,h) {
        let length = load::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH);
        expanded_vec.reserve(length + 1);
        expanded_vec.extend_from_slice(core::slice::from_raw_parts(load::<*const u8>(xp,crate::options::EXPAND_PATTERN), length));
        expanded_vec.push(0);
        (expanded_vec.as_mut_ptr(), false)
    } else {
        (reovim_addstar(load(xp,crate::options::EXPAND_PATTERN),load(xp,crate::options::EXPAND_PATTERN_LENGTH),load(xp,crate::options::EXPAND_CONTEXT),h), true)
    };
    reovim_ExpandOne(xp,expanded,ptr::null_mut(),options,8,h);
    crate::value::reovim_tv_list_alloc_ret(v,result,load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) as isize);
    let mut index = 0;
    while index < load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) {
        crate::value::reovim_tv_list_append_string(v,(*result).data.list,*load::<*mut *mut u8>(xp,crate::options::EXPAND_FILES).add(index as usize),-1); index += 1;
    }
    if free_expanded { crate::allocation::xfree(expanded.cast()); }
    reovim_ExpandCleanup(xp,h);
});
export!(reovim_f_getcompletiontype, (arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:*mut c_void) -> (), h, {

    (*result).kind = 2; (*result).data.string = ptr::null_mut();
    if crate::upcalls_l4_eval::reovim_upcall_l4e_x_tv_check_for_string_arg(arguments,0) == 0 { return; }
    let value = if (*arguments).data.string.is_null() { (*(*h.windows()).values()).empty() } else { (*arguments).data.string };
    let mut storage = core::mem::MaybeUninit::<[usize;64]>::uninit();
    let xp = storage.as_mut_ptr().cast::<c_void>();
    h.completion_initialize(xp);
    let length = bytes(value).len() as i32;
    reovim_set_cmd_context(xp,value.cast_mut(),length,length,0,h);
    (*result).data.string = crate::completion::user_context::usercmd_retired::cmdcomplete_type_to_str(load(xp,crate::options::EXPAND_CONTEXT),load(xp,crate::options::EXPAND_ARGUMENT));
    reovim_ExpandCleanup(xp,h);
});
export!(reovim_f_cmdcomplete_info, (_arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:*mut c_void) -> (), h, {

    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current(); let v = (*h.windows()).values();
    crate::value::reovim_tv_dict_alloc_ret(v,result);
    if line.is_null() { return; }
    let xp = command_load::<*mut c_void>(h,line,10);
    if xp.is_null() || load::<*mut *mut u8>(xp,crate::options::EXPAND_FILES).is_null() { return; }
    let dict = (*result).data.dict;
    if crate::value::reovim_tv_dict_add_str_len(v,dict,c"cmdline_orig".as_ptr().cast(),12,crate::completion::retired::reovim_completion_original_line(),-1) == 0 { return; }
    if crate::value::reovim_tv_dict_add_nr(v,dict,c"pum_visible".as_ptr().cast(),11,i64::from(h.popup_visible())) == 0 { return; }
    if crate::value::reovim_tv_dict_add_nr(v,dict,c"selected".as_ptr().cast(),8,load::<i32>(xp,crate::options::EXPAND_SELECTED) as i64) == 0 { return; }
    let list = crate::value::reovim_tv_list_alloc(v,load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) as isize);
    if crate::value::reovim_tv_dict_add_list(v,dict,c"matches".as_ptr().cast(),7,list) != 0 {
        let mut index = 0;
        while index < load::<i32>(xp,crate::options::EXPAND_FILE_COUNT) {
            crate::value::reovim_tv_list_append_string(v,list,*load::<*mut *mut u8>(xp,crate::options::EXPAND_FILES).add(index as usize),-1); index += 1;
        }
    }
});

internal!(reovim_f_setcmdline, (arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:*mut c_void) -> (), h, {

    if crate::upcalls_l4_eval::reovim_upcall_l4e_x_tv_check_for_string_arg(arguments,0) == 0 { return; }
    if (*arguments.add(1)).kind != 0 && crate::upcalls_l4_eval::reovim_upcall_l4e_x_tv_check_for_number_arg(arguments,1) == 0 { return; }
    let mut position = -1;
    if (*arguments.add(1)).kind != 0 {
        let mut error = false;
        position = (crate::value::reovim_tv_get_number_chk((*h.windows()).values(),arguments.add(1),&mut error) as i32).wrapping_sub(1);
        if error { return; }
        if position < 0 { crate::options::retired::error_message(crate::options::retired::translate(h.positive_error())); return; }
    }
    let value = if (*arguments).data.string.is_null() { (*(*h.windows()).values()).empty() } else { (*arguments).data.string };
    (*result).data.number = reovim_set_cmdline_str(value,position,h) as i64;
});
internal!(reovim_script_get, (command:*mut c_void,length:*mut usize) -> *mut u8, h, {
    let text = load::<*mut u8>(command,crate::value::window::EX_ARGUMENT);
    if !has_prefix(text, b"<<") || load::<*const c_void>(command,crate::options::SCRIPT_GETLINE).is_null() {
        *length = bytes(text).len();
        return if load::<i32>(command,crate::options::SCRIPT_SKIP) != 0 { ptr::null_mut() } else { copy_text(h,text) };
    }
    let list = h.script_heredoc(command,text.add(2),true);
    if list.is_null() { return ptr::null_mut(); }
    let mut array = crate::garray::GArray{len:0,maxlen:0,itemsize:1,growsize:0x400,data:ptr::null_mut()};
    let v = (*h.windows()).values();
    let mut item = (*list).first;
    while !item.is_null() {
        if load::<i32>(command,crate::options::SCRIPT_SKIP) == 0 {
            let mut temporary = [0u8;64];
            let text = crate::value::reovim_tv_get_string_buf_chk(v,ptr::addr_of!((*item).value),temporary.as_mut_ptr());
            let text = if text.is_null() { (*v).empty() } else { text };
            let text_length = bytes(text).len();
            crate::garray::reovim_ga_grow((*v).array(),&mut array,text_length as i32+1);
            ptr::copy_nonoverlapping(text,array.data.add(array.len as usize),text_length);
            array.len += text_length as i32;
            *array.data.add(array.len as usize) = b'\n'; array.len += 1;
        }
        item = (*item).next;
    }
    *length = array.len as usize;
    if load::<i32>(command,crate::options::SCRIPT_SKIP) == 0 {
        crate::garray::reovim_ga_grow((*v).array(),&mut array,1);
        *array.data.add(array.len as usize) = 0; array.len += 1;
    }
    crate::value::reovim_tv_list_free(v,list);
    array.data
});
internal!(reovim_f_wildtrigger, (_arguments:*mut crate::value::Value,_result:*mut crate::value::Value,_data:*mut c_void) -> (), h, {

    if *h.state() & crate::options::COMMAND_MODE == 0 || h.completion_character_available() || *h.wildmenu_showing() != 0 || reovim_cmdline_pum_active(h) { return; }
    let kind = reovim_get_cmdline_type(h);
    if matches!(kind,58 | 47 | 63) {
        let mut key = [0u8;4]; ptr::copy_nonoverlapping(h.cmdline_trigger_key(),key.as_mut_ptr(),4);
        h.cmdline_insert_typeahead(key.as_mut_ptr(),crate::options::CMDLINE_REMAP_NONE,0,true,false);
    }
});

unsafe fn state_field<T>(_h: &OptionHost, state: *mut c_void, index: usize) -> *mut T {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        field(
            state,
            *crate::completion::ex_getln_retired::c_reovim_command_state_fields().add(index),
        )
    }
}
unsafe fn state_load<T: Copy>(h: &OptionHost, state: *mut c_void, index: usize) -> T {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe { state_field::<T>(h, state, index).read() }
}
internal!(reovim_command_line_check, (state:*mut c_void) -> i32, h, {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    *state_field::<i32>(h,state,0) = command_load(h,line,3);
    let previous = state_field::<*mut u8>(h,state,1);
    crate::allocation::xfree((*previous).cast()); *previous = ptr::null_mut();
    *h.command_redirect_off() = true; *h.command_quit_more() = false; *h.command_did_error() = 0;
    if *h.command_normal_busy() == 0 && h.command_stuff_empty() && *h.command_typeahead_length() == 0 { *state_field::<bool>(h,state,4) = true; }
    h.command_safe_state(load::<i32>(state_field::<c_void>(h,state,6),crate::options::EXPAND_FILE_COUNT)<=0);
    let text = command_load::<*mut u8>(h,line,0);
    if !text.is_null() { *state_field::<*mut u8>(h,state,1) = copy_text(h,text); }
    if state_load::<i32>(h,state,3) == crate::options::COMMAND_WILD_KEY && state_load::<i32>(h,state,2) != b'@' as i32 { *state_field::<bool>(h,state,5) = true; }
    reovim_cursorcmd(h); h.cursor_shape();
    1
});
internal!(reovim_command_line_toggle_langmap, (state:*mut c_void) -> (), h, {
    let w = &*h.windows();
    let buffer = state_load::<*mut c_void>(h,state,12);
    let mode = if crate::value::window::reovim_buf_valid(buffer,h.windows()) { state_load::<*mut i64>(h,state,11) } else { ptr::null_mut() };
    if h.command_language_mapping(c"".as_ptr().cast(),0x20,false) {
        *h.state().cast_mut() ^= 0x20;
        if !mode.is_null() { *mode = i64::from(*h.state() & 0x20 != 0); }
    }
    if !mode.is_null() {
        if mode == field::<i64>(*w.current_buf(),crate::options::BUFFER_INSERT_MODE) { *h.insert_mode_global() = load(*w.current_buf(),crate::options::BUFFER_INSERT_MODE); }
        else { *h.search_mode_global() = load(*w.current_buf(),crate::options::BUFFER_SEARCH_MODE); }
    }
    h.cursor_shape();
    crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_buf(*w.current_buf());
});
internal!(reovim_command_line_left_right_mouse, (state:*mut c_void) -> (), h, {
    let w = &*h.windows(); let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    *state_field::<bool>(h,state,10) = [*h.command_mouse_release_keys(),*h.command_mouse_release_keys().add(1)].contains(&state_load::<i32>(h,state,3));
    *command_field::<i32>(h,line,4) = command_load::<i32>(h,line,6)+i32::from(command_load::<i32>(h,line,5)!=0);
    *command_field::<i32>(h,line,3) = 0;
    while command_load::<i32>(h,line,3) < command_load::<i32>(h,line,2) {
        let position = command_load::<i32>(h,line,3);
        let text = command_load::<*mut u8>(h,line,0).add(position as usize);
        let cells = if *h.cmdline_stars()>0 { 1 } else { crate::options::retired::ptr2cells(text) };
        let column = command_load::<i32>(h,line,4);
        if *w.mouse_row() <= *w.cmdline_row()+column / *w.columns() && *w.mouse_col() < column % *w.columns()+cells { break; }
        reovim_correct_screencol(position,cells,command_field(h,line,4),h);
        *command_field::<i32>(h,line,3) += h.cluster_length(text);
        *command_field::<i32>(h,line,4) += cells;
    }
});
internal!(reovim_may_trigger_cursormovedc, (state:*mut c_void) -> (), h, {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    if command_load::<i32>(h,line,3) != state_load::<i32>(h,state,0) {
        let name = [state_load::<i32>(h,state,7) as u8,0];
        h.autocommands(crate::options::COMMAND_CURSOR_EVENT,name.as_ptr().cast_mut(),name.as_ptr().cast_mut(),false,*(*h.windows()).current_buf());
        *command_field::<i32>(h,line,22) = command_load::<i32>(h,line,22).max(1);
    }
});
internal!(reovim_do_autocmd_cmdlinechanged, (first:i32) -> (), h, {
    if !h.command_has_event(crate::options::COMMAND_CHANGED_EVENT) { return; }
    let v = (*h.windows()).values();
    let mut error = crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
    let mut saved = core::mem::MaybeUninit::<crate::value::abi_types::SavedEvent>::uninit();
    let dict = crate::upcalls_l4_eval::reovim_upcall_l4e_x_get_v_event(saved.as_mut_ptr());
    let name = [first as u8,0];
    crate::value::reovim_tv_dict_add_str_len(v,dict,c"cmdtype".as_ptr().cast(),7,name.as_ptr(),-1);
    crate::value::reovim_tv_dict_add_nr(v,dict,c"cmdlevel".as_ptr().cast(),8,command_load::<i32>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),18) as i64);
    crate::value::reovim_tv_dict_set_keys_readonly(v,dict);
    let mut try_state = core::mem::MaybeUninit::<[usize;16]>::uninit();
    h.command_try_enter(try_state.as_mut_ptr().cast());
    h.autocommands(crate::options::COMMAND_CHANGED_EVENT,name.as_ptr().cast_mut(),name.as_ptr().cast_mut(),false,*(*h.windows()).current_buf());
    crate::upcalls_l4_eval::reovim_upcall_l4e_x_restore_v_event(dict,saved.as_mut_ptr());
    h.command_try_leave(try_state.as_mut_ptr().cast(),&mut error);
    if error.kind != -1 {
        if !crate::value::window::eval_retired::reovim_buffer_messages_ui() { h.message_character(b'\n' as i32); }
        *(*h.windows()).message_scroll() = 1;
        h.cmdline_prompt_text(error.message,crate::options::COMMAND_ERROR_HIGHLIGHT,true);
        h.command_clear_error(&mut error);
        reovim_redrawcmd(h);
    }
});
internal!(reovim_command_line_changed, (state:*mut c_void) -> i32, h, {
    let line = crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let previous_preview = *h.preview_active();
    if state_load::<i32>(h,state,2) == b':' as i32 && (*h.current_context()).id == 0 && **h.command_preview_option() != 0 && !*h.exmode_active() && *h.cmdline_stars() == 0 && h.command_peek_any() == 0 && reovim_cmdpreview_may_show(state,h) {
    } else {
        *h.preview_active().cast_mut() = false;
        if previous_preview { crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen(); }
        if load::<i32>(state_field::<c_void>(h,state,6),crate::options::EXPAND_CONTEXT) == context(h,9) && (*h.key_typed() || h.completion_peek_character()==0) {
            reovim_may_do_incsearch_highlighting(state_load(h,state,2),state_load(h,state,9),state_field(h,state,8),h);
        }
    }
    let previous = state_load::<*mut u8>(h,state,1);
    if !command_load::<bool>(h,line,14) && (command_load::<i32>(h,line,3)!=state_load::<i32>(h,state,0) || (!previous.is_null() && bytes(previous)!=bytes(command_load(h,line,0)))) {
        let first = state_load::<i32>(h,state,2);
        reovim_do_autocmd_cmdlinechanged(if first>0 { first } else { b'-' as i32 },h);
    }
    reovim_may_trigger_cursormovedc(state,h);
    if *h.arabic_shape() != 0 && *h.terminal_bidi() == 0 && !crate::options::retired::cmdline_external_ui() && h.completion_peek_character()==0 { reovim_redrawcmd(h); }
    1
});
internal!(reovim_command_line_not_changed, (state:*mut c_void) -> i32, h, {
    reovim_may_trigger_cursormovedc(state,h);
    *state_field::<i32>(h,state,0) = command_load(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),3);
    let search = state_field::<c_void>(h,state,8);
    if !load::<bool>(search,*crate::completion::ex_getln_retired::c_reovim_search_incstate_fields().add(5)) { return 1; }
    reovim_command_line_changed(state,h)
});

// Each row describes the corresponding native buffer and saved-undo field.
// These fields are copied as bytes to retain native pointer/integer layouts.
internal!(reovim_cmdpreview_save_undo, (saved:*mut c_void,buffer:*mut c_void) -> (), h, {
    let layout = crate::completion::ex_getln_retired::c_reovim_preview_undo_fields();
    for index in 0..13 {
        let row = layout.add(index*3);
        ptr::copy_nonoverlapping(buffer.cast::<u8>().add(*row),
            saved.cast::<u8>().add(*row.add(1)),*row.add(2));
    }
});
internal!(reovim_cmdpreview_restore_undo, (saved:*const c_void,buffer:*mut c_void) -> (), h, {
    let layout = crate::completion::ex_getln_retired::c_reovim_preview_undo_fields();
    for index in 1..13 {
        let row = layout.add(index*3);
        ptr::copy_nonoverlapping(saved.cast::<u8>().add(*row.add(1)),
            buffer.cast::<u8>().add(*row),*row.add(2));
    }
    // Restoring synchronized state is conditional on the restored current head.
    if load::<*mut c_void>(buffer,*layout.add(3*3)).is_null() {
        ptr::copy_nonoverlapping(saved.cast::<u8>().add(*layout.add(1)),
            buffer.cast::<u8>().add(*layout),*layout.add(2));
    }
});

unsafe fn command_api_string(value: *mut u8) -> crate::decoration::ApiString {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        crate::decoration::ApiString {
            data: value,
            size: if value.is_null() {
                0
            } else {
                bytes(value).len()
            },
        }
    }
}
unsafe fn command_content_item(
    h: &OptionHost,
    arena: *mut crate::script::api_object::UiArena,
    attribute: i32,
    text: crate::decoration::ApiString,
    highlight: i32,
) -> crate::decoration::ApiObject {
    use crate::decoration::{ApiData, ApiObject};
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let mut item = h.cmdline_arena_array(arena, 3);
        item.items.write(ApiObject {
            kind: 2,
            data: ApiData {
                integer: attribute as i64,
            },
        });
        item.items.add(1).write(ApiObject {
            kind: 4,
            data: ApiData { string: text },
        });
        item.items.add(2).write(ApiObject {
            kind: 2,
            data: ApiData {
                integer: highlight as i64,
            },
        });
        item.size = 3;
        ApiObject {
            kind: 5,
            data: ApiData { array: item },
        }
    }
}
internal!(reovim_ui_ext_cmdline_show, (line:*mut c_void) -> (), h, {
    use crate::decoration::ApiString;
    let mut arena=crate::script::api_object::UiArena{current_block:ptr::null_mut(),position:0,size:0};
    let colors=field::<CommandColors>(line,crate::options::CMDLINE_COLOR_VECTOR);
    let mut content;
    if *h.cmdline_stars()!=0 {
        content=h.cmdline_arena_array(&mut arena,1);
        let mut text=command_load::<*mut u8>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),0);
        let mut length=0;
        while *text!=0 { length+=1; text=text.add(h.cluster_length(text) as usize); }
        let masked=h.cmdline_arena_alloc(&mut arena,length,false);
        ptr::write_bytes(masked,b'*',length);
        content.items.write(command_content_item(h,&mut arena,0,ApiString{data:masked,size:length},0));
        content.size=1;
    } else if (*colors).size!=0 {
        content=h.cmdline_arena_array(&mut arena,(*colors).size);
        for index in 0..(*colors).size {
            let chunk=(*colors).items.add(index).read();
            let attribute=if chunk.highlight==0 { 0 } else {
                let mut optional=false;
                crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_ns_id2attr(-1,chunk.highlight,&mut optional)
            };
            assert!(chunk.end>=chunk.start);
            let text=ApiString{data:command_load::<*mut u8>(h,line,0).add(chunk.start as usize),size:(chunk.end-chunk.start) as usize};
            content.items.add(index).write(command_content_item(h,&mut arena,attribute,text,chunk.highlight));
            content.size+=1;
        }
    } else {
        content=h.cmdline_arena_array(&mut arena,1);
        content.items.write(command_content_item(h,&mut arena,0,command_api_string(command_load(h,line,0)),0));
        content.size=1;
    }
    let mut first=[command_load::<i32>(h,line,5) as u8,0];
    crate::options::retired::ui_call_cmdline_show(content,command_load::<i32>(h,line,3) as i64,
        command_api_string(first.as_mut_ptr()),command_api_string(command_load(h,line,7)),
        command_load::<i32>(h,line,6) as i64,command_load::<i32>(h,line,18) as i64,command_load::<i32>(h,line,8) as i64);
    let special=command_load::<u8>(h,line,20);
    if special!=0 { crate::completion::ex_getln_retired::c_reovim_cmdline_special_ui(special as i32,command_load(h,line,21),command_load(h,line,18)); }
    let memory=h.cmdline_arena_finish(&mut arena);
    h.cmdline_arena_free(memory);
});

internal!(reovim_cmdline_paste, (register:i32,literally:bool,remove_carriage_return:bool) -> bool, h, {
    if !matches!(register,6 | 16 | 23 | 1 | 12) && !h.cmdline_valid_register(register,false) { return false; }
    h.cmdline_paste_breakcheck();
    if *h.completion_interrupt() { return false; }
    let mut argument=ptr::null_mut();
    let mut allocated=false;
    *h.text_lock().cast_mut()+=1;
    let special=h.cmdline_special_register(register,&mut argument,&mut allocated,true);
    *h.text_lock().cast_mut()-=1;
    if !special { return h.cmdline_register_paste(register,literally,remove_carriage_return); }
    if argument.is_null() { return false; }
    let mut text=argument;
    if *h.search_incremental()!=0 && register==23 {
        let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
        let buffer=command_load::<*mut u8>(h,line,0);
        let end=buffer.add(command_load::<i32>(h,line,3) as usize);
        let mut word=end;
        while word>buffer {
            let length=crate::value::mbyte::reovim_utf_head_off(buffer,word.sub(1),h.mbyte())+1;
            let previous=word.sub(length as usize);
            if !crate::options::retired::vim_iswordc(crate::utf8::reovim_utf_ptr2char(previous)) { break; }
            word=previous;
        }
        let length=end.offset_from(word) as usize;
        let same=if *h.completion_ignore_case()!=0 { h.cmdline_compare_insensitive(word,argument,length)==0 }
            else {
                let mut index=0;
                loop {
                    if index==length { break true; }
                    let left = *word.add(index);let right = *argument.add(index);
                    if left!=right { break false; }
                    if left==0 { break true; }
                    index+=1;
                }
            };
        if same { text=text.add(length); }
    }
    reovim_cmdline_paste_str(text,literally,h);
    if allocated { crate::allocation::xfree(argument.cast()); }
    true
});

unsafe fn command_history_entry(h: &OptionHost, kind: i32, index: i32) -> *mut c_void {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        h.cmdline_history_entries(kind)
            .cast::<u8>()
            .add(index as usize * *h.cmdline_history_layout())
            .cast()
    }
}
unsafe fn command_prefix_equal(left: *const u8, right: *const u8, length: usize) -> bool {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        for index in 0..length {
            let a = *left.add(index);
            let b = *right.add(index);
            if a != b {
                return false;
            }
            if a == 0 {
                return true;
            }
        }
        true
    }
}
internal!(reovim_command_line_next_histidx, (state:*mut c_void,next_match:bool) -> (), h, {
    loop {
        let kind=state_load::<i32>(h,state,15);
        let length=h.cmdline_history_length();
        let latest = *h.cmdline_history_index(kind);
        let current=state_field::<i32>(h,state,13);
        if !next_match {
            if *current==length { *current=latest; }
            else if *current==0 && latest!=length-1 { *current=length-1; }
            else if *current!=latest+1 { *current-=1; }
            else { *current=state_load(h,state,14);break; }
        } else {
            if *current==latest { *current=length;break; }
            if *current==length { break; }
            if *current==length-1 { *current=0; } else { *current+=1; }
        }
        if *current<0 { *current=state_load(h,state,14);break; }
        let entry=command_history_entry(h,kind,*current);
        let text=load::<*mut u8>(entry,*h.cmdline_history_layout().add(1));
        if text.is_null() { *current=state_load(h,state,14);break; }
        let key=state_load::<i32>(h,state,3);
        if (key!= *h.cmdline_history_keys() && key!= *h.cmdline_history_keys().add(1))
            || *current==state_load::<i32>(h,state,14)
            || command_prefix_equal(text,state_load(h,state,16),state_load::<i32>(h,state,17) as usize) { break; }
    }
});
internal!(reovim_command_line_browse_history, (state:*mut c_void) -> i32, h, {
    let kind=state_load::<i32>(h,state,15);
    if kind== -1 || h.cmdline_history_length()==0 || state_load::<i32>(h,state,2)==0 { return 1; }
    *state_field::<i32>(h,state,14)=state_load(h,state,13);
    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    if state_load::<*mut u8>(h,state,16).is_null() {
        let length=command_load::<i32>(h,line,2) as usize;
        let old=crate::options::retired::xmalloc(length+1);
        ptr::copy_nonoverlapping(command_load::<*mut u8>(h,line,0),old,length+1);
        let position=command_load::<i32>(h,line,3);
        *old.add(position as usize)=0;
        *state_field::<*mut u8>(h,state,16)=old;
        *state_field::<i32>(h,state,17)=position;
    }
    let key=state_load::<i32>(h,state,3);
    let next=key==14 || core::slice::from_raw_parts(h.cmdline_history_keys().add(1),4).contains(&key);
    reovim_command_line_next_histidx(state,next,h);
    let index=state_load::<i32>(h,state,13);
    if index==state_load::<i32>(h,state,14) { h.completion_beep_flush();return 1; }
    reovim_dealloc_cmdbuff(h);
    *field::<i32>(state_field::<c_void>(h,state,6),crate::options::EXPAND_CONTEXT)=context(h,9);
    let old=state_load::<*mut u8>(h,state,16);
    let (text,length)=if index==h.cmdline_history_length() { (old,state_load::<i32>(h,state,17)) }
        else { let entry=command_history_entry(h,kind,index);(load::<*mut u8>(entry,*h.cmdline_history_layout().add(1)),load::<usize>(entry,*h.cmdline_history_layout().add(2)) as i32) };
    let first=state_load::<i32>(h,state,2);
    if kind==1 && text!=old && *text.add(length as usize+1) as i32!=first {
        let separator = *text.add(length as usize+1);
        let mut final_length=0;
        for pass in 0..2 {
            let mut output=0;
            let mut index=0;
            while *text.add(index)!=0 {
                let character = *text.add(index);
                let escaped=index>0 && *text.add(index-1)==b'\\';
                let target=command_load::<*mut u8>(h,line,0);
                if character==separator && !escaped {
                    if pass>0 { *target.add(output)=first as u8; }
                } else {
                    if character as i32==first && !escaped {
                        if pass>0 { *target.add(output)=b'\\'; }
                        output+=1;
                    }
                    if pass>0 { *target.add(output)=character; }
                }
                output+=1;index+=1;
            }
            if pass==0 { reovim_alloc_cmdbuff(output as i32,h); }
            final_length=output;
        }
        *command_load::<*mut u8>(h,line,0).add(final_length)=0;
        *command_field::<i32>(h,line,3)=final_length as i32;
        *command_field::<i32>(h,line,2)=final_length as i32;
    } else {
        reovim_alloc_cmdbuff(length,h);
        ptr::copy_nonoverlapping(text,command_load::<*mut u8>(h,line,0),bytes(text).len()+1);
        *command_field::<i32>(h,line,3)=length;
        *command_field::<i32>(h,line,2)=length;
    }
    reovim_redrawcmd(h);
    2
});

internal!(reovim_command_line_insert_reg, (state:*mut c_void) -> i32, h, {
    let new_position=crate::completion::ex_getln_retired::c_reovim_cmdline_new_position();
    let saved = *new_position;
    reovim_putcmdline(b'"' as i8,true,h);
    *h.cmdline_no_mapping()+=1;*h.cmdline_allow_keys()+=1;
    let mut key=h.cmdline_plain_character();
    *state_field::<i32>(h,state,3)=key;
    if key==15 { key=18; }
    if key==18 { *state_field::<i32>(h,state,3)=h.cmdline_plain_character(); }
    *h.cmdline_no_mapping()-=1;*h.cmdline_allow_keys()-=1;
    *new_position = -1;
    if state_load::<i32>(h,state,3)==b'=' as i32 {
        if command_load::<i32>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),5)==b'=' as i32 || *h.cmdline_stars()>0 {
            h.completion_beep_flush();*state_field::<i32>(h,state,3)=27;
        } else { *state_field::<i32>(h,state,3)=h.cmdline_expression_register(); }
    }
    let mut literally=false;
    let register=state_load::<i32>(h,state,3);
    if register!=27 {
        literally=key==18 || register==b'*' as i32 || register==b'+' as i32
            || (0..=127).contains(&register) && (register as u8).is_ascii_alphanumeric();
        reovim_cmdline_paste(register,literally,false,h);
        if crate::options::retired::aborting() { *state_field::<bool>(h,state,18)=true;return 3; }
        *h.key_typed().cast_mut()=false;
        if *new_position>=0 {
            let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
            *command_field::<i32>(h,line,3)=command_load::<i32>(h,line,2).min(*new_position);
        }
    }
    *new_position=saved;
    *command_field::<u8>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),20)=0;
    reovim_redrawcmd(h);
    if literally { 2 } else { 1 }
});
internal!(reovim_command_line_handle_ctrl_bsl, (state:*mut c_void) -> i32, h, {
    *h.cmdline_no_mapping()+=1;*h.cmdline_allow_keys()+=1;
    let key=h.cmdline_plain_character();
    *state_field::<i32>(h,state,3)=key;
    *h.cmdline_no_mapping()-=1;*h.cmdline_allow_keys()-=1;
    if key!=14 && key!=7 && (key!=b'e' as i32
        || (command_load::<i32>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),5)==b'=' as i32 && *h.key_typed())
        || *h.cmdline_stars()>0) {
        h.cmdline_unget_character(key);return 4;
    }
    if key==b'e' as i32 {
        let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
        let position=command_load::<i32>(h,line,3);
        *crate::completion::ex_getln_retired::c_reovim_cmdline_new_position()=if position==command_load::<i32>(h,line,2) { 99999 } else { position };
        let expression=h.cmdline_expression_register();
        *state_field::<i32>(h,state,3)=expression;
        if expression==b'=' as i32 {
            *h.text_lock().cast_mut()+=1;
            let text=h.cmdline_expression_line();
            *h.text_lock().cast_mut()-=1;
            if !text.is_null() {
                let length=bytes(text).len();
                reovim_realloc_cmdbuff(length as i32+1,h);
                let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
                *command_field::<i32>(h,line,2)=length as i32;
                ptr::copy_nonoverlapping(text,command_load::<*mut u8>(h,line,0),length+1);
                crate::allocation::xfree(text.cast());
                *command_field::<i32>(h,line,3)=(length as i32).min(*crate::completion::ex_getln_retired::c_reovim_cmdline_new_position());
                *h.key_typed().cast_mut()=false;
                reovim_redrawcmd(h);return 2;
            }
        }
        h.completion_beep_flush();
        *h.completion_interrupt()=false;*h.command_did_error()=0;*h.cmdline_error_displayed()=false;
        reovim_redrawcmd(h);return 1;
    }
    *state_field::<bool>(h,state,18)=true;
    3
});

unsafe fn command_previous_character(h: &OptionHost, base: *mut u8, text: *mut u8) -> *mut u8 {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        if text > base {
            text.sub(
                1 + crate::value::mbyte::reovim_utf_head_off(base, text.sub(1), h.mbyte()) as usize,
            )
        } else {
            text
        }
    }
}
internal!(reovim_command_line_erase_chars, (state:*mut c_void) -> i32, h, {
    let delete = *h.cmdline_delete_keys();
    let key=state_field::<i32>(h,state,3);
    if *key== *h.cmdline_delete_keys().add(1) { *key=delete; }
    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let buffer=command_load::<*mut u8>(h,line,0);
    let position=command_field::<i32>(h,line,3);
    if *key==delete && *position!=command_load::<i32>(h,line,2) { *position+=1; }
    if *key==delete { *position+=crate::value::mbyte::reovim_mb_off_next(buffer,buffer.add(*position as usize),h.mbyte()); }
    if *position>0 {
        let previous = *position;
        let mut text=command_previous_character(h,buffer,buffer.add(previous as usize));
        if *key==23 {
            while text>buffer && matches!(*text,9..=13 | 32) { text=command_previous_character(h,buffer,text); }
            let class=crate::value::mbyte::retired::mb_get_class(text);
            while text>buffer && crate::value::mbyte::retired::mb_get_class(text)==class { text=command_previous_character(h,buffer,text); }
            if crate::value::mbyte::retired::mb_get_class(text)!=class { text=text.add(h.cluster_length(text) as usize); }
        }
        *position=text.offset_from(buffer) as i32;
        let length=command_field::<i32>(h,line,2);
        *length-=previous-*position;
        ptr::copy(buffer.add(previous as usize),buffer.add(*position as usize),(*length-*position) as usize);
        *buffer.add(*length as usize)=0;
        if *length==0 {
            let search=state_field::<c_void>(h,state,8);
            let layout=crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();
            *field::<crate::value::mbyte::Position>(search,*layout)=load(search,*layout.add(1));
            let old=field::<c_void>(search,*layout.add(3));
            let initial=field::<c_void>(search,*layout.add(8));
            let view=crate::completion::ex_getln_retired::c_reovim_search_view_fields();
            for index in 0..7 { let offset = *view.add(index*2+1);*field::<i32>(old,offset)=load(initial,offset); }
        }
        reovim_redrawcmd(h);
    } else if command_load::<i32>(h,line,2)==0 && *key!=23 && command_load::<*mut u8>(h,line,7).is_null() && state_load::<i32>(h,state,19)==0 {
        if *h.exmode_active() || command_load::<i32>(h,line,5)==b'>' as i32 { return 1; }
        reovim_dealloc_cmdbuff(h);
        if !*h.cmdline_silent() && !crate::options::retired::cmdline_external_ui() {
            *(*h.windows()).message_column().cast_mut()=0;
            h.message_character(b' ' as i32);
        }
        let search=state_field::<c_void>(h,state,8);
        let layout=crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();
        *field::<crate::value::mbyte::Position>(search,*layout)=load(search,*layout.add(1));
        *(*h.windows()).redraw_cmdline()=true;
        return 3;
    }
    2
});
internal!(reovim_command_line_end_wildmenu, (state:*mut c_void,key_is_wild:bool,key:i32) -> (), h, {
    if reovim_cmdline_pum_active(h) {
        if key!= -1 {
            let deleting=core::slice::from_raw_parts(h.cmdline_delete_keys(),3).contains(&key) || matches!(key,8 | 23 | 21);
            *state_field::<bool>(h,state,5)=state_load::<bool>(h,state,5) && !key_is_wild && !matches!(key,9 | 32)
                && (crate::options::retired::vim_isprintc(key) || deleting);
        }
        reovim_cmdline_pum_remove(key!= -1 && state_load(h,state,5),h);
    }
    let xp=state_field::<c_void>(h,state,6);
    if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)!= -1 { reovim_ExpandOne(xp,ptr::null_mut(),ptr::null_mut(),0,1,h); }
    *state_field::<bool>(h,state,20)=false;
    if *h.wildmenu_enabled()==0 || (key!= *h.cmdline_history_keys() && key!= *h.cmdline_history_keys().add(1)) { *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=context(h,9); }
    *state_field::<i32>(h,state,21)=0;
    reovim_wildmenu_cleanup(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),h);
});

unsafe fn command_copy_bounded(_h: &OptionHost, text: *const u8, length: usize) -> *mut u8 {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let mut count = 0;
        while count < length && *text.add(count) != 0 {
            count += 1;
        }
        let copied = crate::options::retired::xmalloc(length + 1);
        ptr::copy_nonoverlapping(text, copied, count);
        ptr::write_bytes(copied.add(count), 0, length + 1 - count);
        copied
    }
}
export!(reovim_nextwild, (xp:*mut c_void,mode:i32,options:i32,escape:bool) -> i32, h, {
    let triggered=options & 0x10000!=0;
    let navigating=matches!(mode,4 | 5 | 11 | 12 | 13);
    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let runtime=&*crate::completion::retired::reovim_completion_runtime();
    if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)== -1 {
        *crate::completion::retired::reovim_completion_search_origin().cast_mut()=load(xp,crate::options::COMPLETION_PRESEARCH_OFFSET);
        if command_load::<i32>(h,line,13)!=0 && command_load::<i32>(h,line,11)==crate::options::COMPLETION_COMMAND_CONTEXT {
            reovim_set_cmd_context(xp,command_load(h,line,0),command_load(h,line,2),command_load(h,line,3),0,h);
        } else {
            *runtime.may_expand=options & 0x8000!=0;
            reovim_set_expand_context(xp,h);
            *runtime.may_expand=false;
        }
        if load::<i32>(xp,crate::options::EXPAND_CONTEXT)== *h.completion_special_contexts().add(6) { h.completion_lua_pattern(xp); }
        *runtime.show_tail=reovim_expand_showtail(xp,h);
    }
    let current=load::<i32>(xp,crate::options::EXPAND_CONTEXT);
    if current==crate::options::EXPAND_UNSUCCESSFUL { h.completion_beep_flush();return 1; }
    if current==context(h,9) { return 0; }
    let start=load::<*mut u8>(xp,crate::options::EXPAND_PATTERN).offset_from(command_load::<*mut u8>(h,line,0)) as i32;
    let position=command_load::<i32>(h,line,3);
    assert!(position>=start);
    *field::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH)=position as usize-start as usize;
    if triggered && current==crate::options::COMPLETION_COMMAND_CONTEXT && load::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH)==0 { return 0; }
    if !*h.cmdline_silent() && !triggered && !navigating && !crate::options::retired::cmdline_external_ui() && !crate::options::retired::completion_external_wildmenu() {
        crate::value::window::eval_retired::msg_puts(c"...".as_ptr().cast());h.completion_ui_flush();
    }
    let selected=if navigating { reovim_ExpandOne(xp,ptr::null_mut(),ptr::null_mut(),0,mode,h) }
        else {
            let pattern=load::<*mut u8>(xp,crate::options::EXPAND_PATTERN);
            let length=load::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH);
            let temporary=if reovim_cmdline_fuzzy_completion_supported(xp,h) || current==context(h,1) { command_copy_bounded(h,pattern,length) }
                else { reovim_addstar(pattern,length,current,h) };
            let flags=options | 0x02 | 0x10 | 0x40 | if escape { 0x80 } else { 0 } | if *h.wild_ignore_case()!=0 { 0x100 } else { 0 };
            let original=command_copy_bounded(h,command_load::<*mut u8>(h,line,0).add(start as usize),length);
            let mut result=reovim_ExpandOne(xp,temporary,original,flags,mode,h);
            crate::allocation::xfree(temporary.cast());
            if !result.is_null() && mode==7 {
                let mut prefix=0;
                let length=load::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH);
                let buffer=command_load::<*mut u8>(h,line,0);
                while prefix<length && !matches!(*buffer.add(start as usize+prefix),b'*' | b'?') { prefix+=1; }
                if bytes(result).len()<prefix { crate::allocation::xfree(result.cast());result=ptr::null_mut(); }
            }
            result
        };
    let buffer=command_load::<*mut u8>(h,line,0);
    if !navigating && !buffer.is_null() {
        let original=crate::completion::retired::reovim_completion_original_slot();
        crate::allocation::xfree((*original).cast());
        *original=command_copy_bounded(h,buffer,command_load::<i32>(h,line,2) as usize);
    }
    if !selected.is_null() && !*h.completion_interrupt() && options & 0x4000==0 {
        let length=bytes(selected).len();
        let difference=length as i32-load::<usize>(xp,crate::options::EXPAND_PATTERN_LENGTH) as i32;
        let old_length=command_load::<i32>(h,line,2);
        if old_length+difference+4>command_load::<i32>(h,line,1) {
            reovim_realloc_cmdbuff(old_length+difference+4,h);
            *field::<*mut u8>(xp,crate::options::EXPAND_PATTERN)=command_load::<*mut u8>(h,line,0).add(start as usize);
        }
        let position=command_load::<i32>(h,line,3);
        assert!(position<=command_load::<i32>(h,line,2));
        let buffer=command_load::<*mut u8>(h,line,0);
        ptr::copy(buffer.add(position as usize),buffer.add((position+difference) as usize),(old_length-position+1) as usize);
        ptr::copy(selected,buffer.add(start as usize),length);
        *command_field::<i32>(h,line,2)+=difference;
        *command_field::<i32>(h,line,3)+=difference;
    }
    reovim_redrawcmd(h);reovim_cursorcmd(h);
    if load::<i32>(xp,crate::options::EXPAND_CONTEXT)== *h.completion_special_contexts().add(7) && selected.is_null() { return 0; }
    if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)<=0 && selected.is_null() { h.completion_beep_flush(); }
    else if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)==1 && options & 0x4000==0 && !navigating { reovim_ExpandOne(xp,ptr::null_mut(),ptr::null_mut(),0,1,h); }
    crate::allocation::xfree(selected.cast());
    1
});

internal!(reovim_command_line_wildchar_complete, (state:*mut c_void) -> i32, h, {
    let mut options=0x08;
    let escape=state_load::<i32>(h,state,2)!=b'@' as i32;
    let key=state_load::<i32>(h,state,3);
    let clear_if_empty=key==crate::options::COMMAND_WILD_KEY;
    let values=core::slice::from_raw_parts(h.cmdline_wildmode_values(),5);
    let noselect = *h.wildmenu_enabled()!=0 && *h.cmdline_wildmode_flags() & values[4]!=0;
    let xp=state_field::<c_void>(h,state,6);
    if *h.cmdline_wildmode_flags().add(state_load::<i32>(h,state,21) as usize) & values[3]!=0 { options|=0x1000; }
    let result;
    if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)>0 {
        let active = *h.cmdline_wildmode_flags().add(state_load::<i32>(h,state,21) as usize);
        if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)>1 && !state_load::<bool>(h,state,20) && active & values[2]!=0 {
            reovim_showmatches(xp,false,true,noselect,h);reovim_redrawcmd(h);
            *state_field::<bool>(h,state,20)=true;
        }
        result=if active & values[0]!=0 { reovim_nextwild(xp,7,options,escape,h) }
            else if active & values[1]!=0 { reovim_nextwild(xp,4,options,escape,h) } else { 1 };
    } else {
        let longest = *h.cmdline_wildmode_flags() & values[0]!=0;
        let list = *h.cmdline_wildmode_flags() & values[2]!=0;
        let full = *h.cmdline_wildmode_flags() & values[1]!=0;
        *state_field::<i32>(h,state,21)=0;
        if key== *h.wild_character() as i32 || key== *h.wild_character_mapping() as i32 || key==crate::options::COMMAND_WILD_KEY || key==26 {
            options|=0x8000;
            if key==crate::options::COMMAND_WILD_KEY { options|=0x10000; }
            let search=state_field::<c_void>(h,state,8);
            *field::<crate::value::mbyte::Position>(xp,crate::options::COMPLETION_PRESEARCH_OFFSET)=load(search,*crate::completion::ex_getln_retired::c_reovim_search_incstate_fields());
        }
        let before=command_load::<i32>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),3);
        result=if longest { reovim_nextwild(xp,7,options,escape,h) }
            else { if noselect || list { options|=0x4000; } reovim_nextwild(xp,3,options,escape,h) };
        if clear_if_empty && load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)<=0 { h.cmdline_popup_check_clear(); }
        if *h.completion_interrupt() {
            h.completion_peek_character();*h.completion_interrupt()=false;
            reovim_ExpandOne(xp,ptr::null_mut(),ptr::null_mut(),0,1,h);
            *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=context(h,9);return 2;
        }
        if result==1 && load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)>if noselect { 0 } else { 1 } {
            if longest {
                let found=command_load::<i32>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),3)!=before;
                if list || (*h.wildmenu_enabled()!=0 && full) { reovim_showmatches(xp,*h.wildmenu_enabled()!=0,list,true,h); }
                else if !found {
                    let list_next = *h.cmdline_wildmode_flags().add(1) & values[2]!=0;
                    let full_next = *h.cmdline_wildmode_flags().add(1) & values[1]!=0;
                    let noselect_next = *h.cmdline_wildmode_flags().add(1) & values[4]!=0;
                    if list_next || (*h.wildmenu_enabled()!=0 && (full_next || noselect_next)) {
                        if full_next && !noselect_next { reovim_nextwild(xp,4,options,escape,h); }
                        else { reovim_showmatches(xp,*h.wildmenu_enabled()!=0,list_next,noselect_next,h); }
                        if list_next { *state_field::<bool>(h,state,20)=true; }
                    }
                }
            } else if list || (*h.wildmenu_enabled()!=0 && (full || noselect)) {
                reovim_showmatches(xp,*h.wildmenu_enabled()!=0,list,noselect,h);
            } else { crate::options::retired::completion_beep(); }
            reovim_redrawcmd(h);
            if list { *state_field::<bool>(h,state,20)=true; }
        } else if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)== -1 { *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=context(h,9); }
    }
    let index=state_field::<i32>(h,state,21);
    if *index<3 { *index+=1; }
    if state_load::<i32>(h,state,3)==27 { *state_field::<bool>(h,state,18)=true; }
    if result==1 { 2 } else { 1 }
});

internal!(reovim_cmdpreview_open_buf, () -> *mut c_void, h, {
    let w=&*h.windows();
    let number = *crate::completion::ex_getln_retired::c_reovim_cmdpreview_buffer_number();
    let mut buffer=if number!=0 { crate::value::window::reovim_buflist_findnr(number,h.windows()) } else { ptr::null_mut() };
    if buffer.is_null() {
        let mut error=crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
        let created=h.cmdpreview_create_buffer(false,true,&mut error);
        if error.kind!= -1 { return ptr::null_mut(); }
        buffer=crate::value::window::reovim_buflist_findnr(created as i32,h.windows());
    }
    if buffer== *w.current_buf() { return ptr::null_mut(); }
    let mut save=core::mem::MaybeUninit::<[usize;128]>::uninit();
    h.cmdpreview_prepare_buffer(save.as_mut_ptr().cast(),buffer);
    let renamed=h.cmdpreview_rename_buffer(c"[Preview]".as_ptr().cast());
    h.cmdpreview_restore_buffer(save.as_mut_ptr().cast());
    if renamed==0 { return ptr::null_mut(); }
    h.cmdpreview_prepare_buffer(save.as_mut_ptr().cast(),buffer);
    crate::value::window::reovim_buf_clear(h.windows());
    let current = *w.current_buf();
    *field::<i32>(current,crate::options::BUFFER_MODIFIABLE)=1;
    *field::<i64>(current,crate::options::BUFFER_UNDOLEVELS) = -1;
    *field::<i64>(current,crate::options::CMDPREVIEW_TEXTWIDTH)=0;
    h.cmdpreview_restore_buffer(save.as_mut_ptr().cast());
    *crate::completion::ex_getln_retired::c_reovim_cmdpreview_buffer_number()=load(buffer,crate::options::CMDPREVIEW_BUFFER_HANDLE);
    buffer
});
internal!(reovim_cmdpreview_open_win, (buffer:*mut c_void) -> *mut c_void, h, {
    let w=&*h.windows();
    let saved = *w.current_win();
    if crate::value::window::reovim_win_split(*h.cmdpreview_height() as i32,crate::value::window::SPLIT_BOTTOM,h.windows())==0 { return ptr::null_mut(); }
    let preview = *w.current_win();
    let mut error=crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
    let mut tried=core::mem::MaybeUninit::<[usize;16]>::uninit();
    h.command_try_enter(tried.as_mut_ptr().cast());
    let result=crate::value::window::reovim_do_buffer_ext(crate::options::CMDPREVIEW_GOTO_BUFFER,crate::options::CMDPREVIEW_FIRST_BUFFER,1,load(buffer,crate::options::CMDPREVIEW_BUFFER_HANDLE),0,h.windows());
    h.command_try_leave(tried.as_mut_ptr().cast(),&mut error);
    if error.kind!= -1 || result==0 { h.command_clear_error(&mut error);return ptr::null_mut(); }
    let current = *w.current_win();
    for offset in [crate::value::window::WIN_CURSORLINE,crate::value::window::WIN_CURSORCOLUMN,crate::value::window::WIN_SPELL,crate::options::CMDPREVIEW_FOLD_ENABLED] { *field::<i32>(current,offset)=0; }
    crate::value::window::reovim_win_enter_ext(saved,crate::options::CMDPREVIEW_ENTER_FLAGS,h.windows());
    preview
});
internal!(reovim_cmdpreview_close_win, () -> (), h, {
    let number = *crate::completion::ex_getln_retired::c_reovim_cmdpreview_buffer_number();
    let buffer=if number!=0 { crate::value::window::reovim_buflist_findnr(number,h.windows()) } else { ptr::null_mut() };
    if !buffer.is_null() { crate::value::window::reovim_close_windows(buffer,false,h.windows()); }
});

#[repr(C)]
struct PreviewVector {
    size: usize,
    capacity: usize,
    items: *mut u8,
}
unsafe fn preview_push(
    _h: &OptionHost,
    vector: *mut PreviewVector,
    value: *const u8,
    item_size: usize,
) {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        if (*vector).size == (*vector).capacity {
            let capacity = if (*vector).capacity == 0 {
                8
            } else {
                (*vector).capacity * 2
            };
            let items = crate::options::retired::xmalloc(capacity * item_size);
            if (*vector).size != 0 {
                ptr::copy_nonoverlapping((*vector).items, items, (*vector).size * item_size);
            }
            crate::allocation::xfree((*vector).items.cast());
            (*vector).items = items;
            (*vector).capacity = capacity;
        }
        ptr::copy_nonoverlapping(
            value,
            (*vector).items.add((*vector).size * item_size),
            item_size,
        );
        (*vector).size += 1;
    }
}
unsafe fn preview_copy_view(
    _h: &OptionHost,
    window: *mut c_void,
    view: *mut c_void,
    restore: bool,
) {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let layout = crate::completion::ex_getln_retired::c_reovim_search_view_fields();
        for index in 0..7 {
            let win_offset = *layout.add(index * 2);
            let saved_offset = *layout.add(index * 2 + 1);
            if restore {
                *field::<i32>(window, win_offset) = load(view, saved_offset);
            } else {
                *field::<i32>(view, saved_offset) = load(window, win_offset);
            }
        }
    }
}
internal!(reovim_cmdpreview_prepare, (info:*mut c_void) -> (), h, {
    let w=&*h.windows();let layout=crate::completion::ex_getln_retired::c_reovim_cmdpreview_state_layout();
    let buffers=field::<PreviewVector>(info,*layout);
    let windows=field::<PreviewVector>(info,*layout.add(1));
    buffers.write(PreviewVector{size:0,capacity:0,items:ptr::null_mut()});
    windows.write(PreviewVector{size:0,capacity:0,items:ptr::null_mut()});
    let mut seen=std::collections::HashSet::new();
    let mut window = *w.first_win();
    while !window.is_null() {
        let buffer=load::<*mut c_void>(window,crate::value::window::WIN_BUFFER);
        if load::<i32>(buffer,crate::options::CMDPREVIEW_BUFFER_HANDLE)!= *crate::completion::ex_getln_retired::c_reovim_cmdpreview_buffer_number() {
            if seen.insert(buffer as usize) {
                let mut storage=core::mem::MaybeUninit::<[usize;128]>::uninit();let saved=storage.as_mut_ptr().cast::<c_void>();
                *field::<*mut c_void>(saved,*layout.add(14))=buffer;
                *field::<i32>(saved,*layout.add(15))=load(buffer,crate::options::BUFFER_MODIFIABLE);
                *field::<i64>(saved,*layout.add(16))=load(buffer,crate::options::BUFFER_UNDOLEVELS);
                *field::<i32>(saved,*layout.add(17))=load(buffer,crate::options::BUFFER_CHANGED);
                *field::<crate::value::mbyte::Position>(saved,*layout.add(18))=load(buffer,*layout.add(8));
                *field::<crate::value::mbyte::Position>(saved,*layout.add(19))=load(buffer,*layout.add(9));
                *field::<i64>(saved,*layout.add(20))=load(buffer,*layout.add(10));
                reovim_cmdpreview_save_undo(field(saved,*layout.add(21)),buffer,h);
                preview_push(h,buffers,saved.cast(),*layout.add(5));
                h.cmdpreview_clear_undo(buffer);
                *field::<i64>(buffer,crate::options::BUFFER_UNDOLEVELS)=i32::MAX as i64;
            }
            let mut storage=core::mem::MaybeUninit::<[usize;128]>::uninit();let saved=storage.as_mut_ptr().cast::<c_void>();
            *field::<*mut c_void>(saved,*layout.add(22))=window;
            *field::<crate::value::mbyte::Position>(saved,*layout.add(23))=load(window,w.win_cursor());
            preview_copy_view(h,window,field(saved,*layout.add(24)),false);
            *field::<i32>(saved,*layout.add(25))=load(window,crate::value::window::WIN_CURSORLINE);
            *field::<i32>(saved,*layout.add(26))=load(window,crate::value::window::WIN_CURSORCOLUMN);
            preview_push(h,windows,saved.cast(),*layout.add(6));
            *field::<i32>(window,crate::value::window::WIN_CURSORLINE)=0;*field::<i32>(window,crate::value::window::WIN_CURSORCOLUMN)=0;
        }
        window=load(window,crate::value::window::WIN_NEXT);
    }
    drop(seen);
    *field::<bool>(info,*layout.add(2)) = *h.search_highlight_option()!=0;
    ptr::copy_nonoverlapping(h.cmdpreview_modifiers().cast::<u8>(),field(info,*layout.add(3)),*layout.add(7));
    crate::value::window::reovim_win_size_save(field(info,*layout.add(4)),h.windows());
    h.cmdpreview_save_search();
    *h.search_highlight_option().cast_mut()=0;
    *field::<i32>(h.cmdpreview_modifiers(),*layout.add(11))=0;
    *field::<i32>(h.cmdpreview_modifiers(),*layout.add(12))=0;
    *field::<i32>(h.cmdpreview_modifiers(),*layout.add(13))|=crate::options::CMDPREVIEW_NO_SWAP;
    h.undo_sync(true);
});
internal!(reovim_cmdpreview_restore_state, (info:*mut c_void) -> (), h, {
    let w=&*h.windows();let layout=crate::completion::ex_getln_retired::c_reovim_cmdpreview_state_layout();
    let buffers=field::<PreviewVector>(info,*layout);
    let undo_layout=crate::completion::ex_getln_retired::c_reovim_preview_undo_fields();
    for index in 0..(*buffers).size {
        let saved=(*buffers).items.add(index * *layout.add(5)).cast::<c_void>();
        let buffer=load::<*mut c_void>(saved,*layout.add(14));
        *field::<i32>(buffer,crate::options::BUFFER_CHANGED)=load(saved,*layout.add(17));
        h.cmdpreview_clear_marks(buffer,crate::completion::ex_getln_retired::c_reovim_cmdpreview_namespace() as u32,0,0,i32::MAX,i32::MAX);
        let undo=field::<c_void>(saved,*layout.add(21));
        if load::<i32>(buffer,*undo_layout.add(7*3))!=load::<i32>(undo,*undo_layout.add(7*3+1)) {
            let current=load::<*mut c_void>(buffer,*undo_layout.add(3*3));
            let mut header=if current.is_null() { load(buffer,*undo_layout.add(2*3)) } else { current };
            let mut count=0;
            while !header.is_null() { header=load(header,crate::options::CMDPREVIEW_UNDO_NEXT);count+=1; }
            let mut context=core::mem::MaybeUninit::<[usize;128]>::uninit();
            h.cmdpreview_prepare_buffer(context.as_mut_ptr().cast(),buffer);
            if !load::<bool>(*w.current_buf(),crate::value::window::BUFFER_UNDO_SYNCED) { h.undo_sync(true); }
            if !crate::options::retired::u_undo_and_forget(count,false) { std::process::abort(); }
            h.cmdpreview_restore_buffer(context.as_mut_ptr().cast());
        }
        h.cmdpreview_free_blocks(buffer);
        reovim_cmdpreview_restore_undo(undo,buffer,h);
        *field::<crate::value::mbyte::Position>(buffer,*layout.add(8))=load(saved,*layout.add(18));
        *field::<crate::value::mbyte::Position>(buffer,*layout.add(9))=load(saved,*layout.add(19));
        let tick=load::<i64>(saved,*layout.add(20));
        if tick!=load::<i64>(buffer,*layout.add(10)) { crate::value::window::reovim_buf_set_changedtick(buffer,tick,h.windows()); }
        *field::<i64>(buffer,crate::options::BUFFER_UNDOLEVELS)=load(saved,*layout.add(16));
        *field::<i32>(buffer,crate::options::BUFFER_MODIFIABLE)=load(saved,*layout.add(15));
    }
    let windows=field::<PreviewVector>(info,*layout.add(1));
    for index in 0..(*windows).size {
        let saved=(*windows).items.add(index * *layout.add(6)).cast::<c_void>();
        let window=load::<*mut c_void>(saved,*layout.add(22));
        *field::<crate::value::mbyte::Position>(window,w.win_cursor())=load(saved,*layout.add(23));
        preview_copy_view(h,window,field(saved,*layout.add(24)),true);
        *field::<i32>(window,crate::value::window::WIN_CURSORLINE)=load(saved,*layout.add(25));
        *field::<i32>(window,crate::value::window::WIN_CURSORCOLUMN)=load(saved,*layout.add(26));
        crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(window);
    }
    ptr::copy_nonoverlapping(field::<u8>(info,*layout.add(3)),h.cmdpreview_modifiers().cast(),*layout.add(7));
    *h.search_highlight_option().cast_mut()=i32::from(load::<bool>(info,*layout.add(2)));
    h.cmdpreview_restore_search();
    let view=field::<crate::garray::GArray>(info,*layout.add(4));
    crate::value::window::reovim_win_size_restore(view,h.windows());
    crate::garray::reovim_ga_clear((*w.values()).array(),view);
    crate::allocation::xfree((*windows).items.cast());
    crate::allocation::xfree((*buffers).items.cast());
});

internal!(reovim_cmdpreview_may_show, (_state:*mut c_void) -> bool, h, {
    let mut command_storage=core::mem::MaybeUninit::<[usize;128]>::uninit();
    let mut parsed_storage=core::mem::MaybeUninit::<[usize;128]>::uninit();
    let command=command_storage.as_mut_ptr().cast::<c_void>();
    let parsed=parsed_storage.as_mut_ptr().cast::<c_void>();
    let mut text=copy_text(h,command_load(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),0));
    let mut message=ptr::null();
    *h.cmdpreview_errors_off()+=1;
    let valid=h.cmdpreview_parse(&mut text,command,parsed,&mut message);
    *h.cmdpreview_errors_off()-=1;
    if !valid { crate::allocation::xfree(text.cast());return false; }
    let layout=crate::completion::ex_getln_retired::c_reovim_cmdpreview_dispatch_layout();
    let flags=load::<u32>(command,*layout);
    if flags & crate::options::CMDPREVIEW_PREVIEW_FLAG==0 {
        crate::options::retired::undo_cmdmod(field(parsed,*layout.add(3)));
        crate::allocation::xfree(text.cast());return false;
    }
    reovim_cursorcmd(h);reovim_cmdline_ui_flush(h);
    let first=field::<i32>(command,*layout.add(1));let last=field::<i32>(command,*layout.add(2));
    if flags & crate::options::CMDPREVIEW_RANGE_FLAG!=0 && *first>*last { ptr::swap(first,last); }
    let mut saved_storage=core::mem::MaybeUninit::<[usize;128]>::uninit();
    let saved=saved_storage.as_mut_ptr().cast::<c_void>();
    let mut split = **h.command_preview_option()==b's';
    let mut buffer=ptr::null_mut();let mut window=ptr::null_mut();
    *h.cmdpreview_errors_silent()+=1;*h.completion_message_silent()+=1;
    h.cmdpreview_block_events();
    reovim_cmdpreview_prepare(saved,h);
    if split {
        buffer=reovim_cmdpreview_open_buf(h);
        if buffer.is_null() {
            let value=crate::options::OptionValue{kind:2,data:crate::options::OptionData{string:crate::options::OptionString{data:c"nosplit".as_ptr().cast_mut().cast(),size:7}}};
            crate::options::reovim_set_option_direct(crate::options::CMDPREVIEW_OPTION_INDEX,value,0,crate::options::NO_SCRIPT_ID,h);
            split=false;
        }
    }
    let namespace=crate::completion::ex_getln_retired::c_reovim_cmdpreview_namespace_slot();
    if *namespace==0 { *namespace=h.cmdpreview_create_namespace(crate::decoration::ApiString{data:ptr::null_mut(),size:0}) as i32; }
    *h.preview_active().cast_mut()=true;
    let mut error=crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
    let mut tried=core::mem::MaybeUninit::<[usize;16]>::uninit();
    h.command_try_enter(tried.as_mut_ptr().cast());
    let mut preview=crate::options::retired::execute_cmd(command,parsed,true);
    h.command_try_leave(tried.as_mut_ptr().cast(),&mut error);
    if error.kind!= -1 { h.command_clear_error(&mut error);preview=0; }
    if split && preview==2 {
        window=reovim_cmdpreview_open_win(buffer,h);
        if window.is_null() { preview=1; }
    }
    if preview!=0 {
        let disabled = *(*h.windows()).redrawing_disabled();
        *(*h.windows()).redrawing_disabled()=0;
        crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        *(*h.windows()).redrawing_disabled()=disabled;
    }
    if split && preview==2 && !window.is_null() { reovim_cmdpreview_close_win(h); }
    reovim_cmdpreview_restore_state(saved,h);
    h.cmdpreview_unblock_events();
    *h.completion_message_silent()-=1;*h.cmdpreview_errors_silent()-=1;
    reovim_redrawcmdline(h);
    crate::allocation::xfree(text.cast());
    preview!=0
});

internal!(reovim_getcmdline_prompt, (first:i32,prompt:*const u8,highlight:i32,expand:i32,argument:*const u8,callback:crate::value::Callback,one_key:bool,mouse_used:*mut bool) -> *mut u8, h, {
    let saved_column = *(*h.windows()).message_column();
    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let mut storage=core::mem::MaybeUninit::<[usize;128]>::uninit();
    let saved=storage.as_mut_ptr().cast::<c_void>();
    let restore = !command_load::<*mut u8>(h,line,0).is_null();
    if restore { ptr::copy_nonoverlapping(line.cast::<u8>(),saved.cast::<u8>(),crate::options::CMDLINE_STRUCTURE_SIZE); }
    ptr::write_bytes(line.cast::<u8>(),0,crate::options::CMDLINE_STRUCTURE_SIZE);
    if restore { *command_field::<*mut c_void>(h,line,19)=saved; }
    let sequence=crate::completion::ex_getln_retired::c_reovim_cmdline_prompt_sequence();
    *command_field::<u32>(h,line,15) = *sequence;*sequence=(*sequence).wrapping_add(1);
    *command_field::<*const u8>(h,line,7)=prompt;
    *command_field::<i32>(h,line,8)=highlight;
    *command_field::<i32>(h,line,11)=expand;
    *command_field::<*const u8>(h,line,12)=argument;
    *command_field::<i32>(h,line,13)=i32::from(first==b'@' as i32);
    *command_field::<crate::value::Callback>(h,line,16)=callback;
    *command_field::<bool>(h,line,23)=one_key;
    *command_field::<*mut bool>(h,line,24)=mouse_used;
    let silent = *h.cmdline_silent();
    let message_silent = *h.completion_message_silent();
    *h.completion_message_silent()=0;*h.cmdline_silent().cast_mut()=false;
    let result=reovim_command_line_enter(first,1,0,false,h);
    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    *command_field::<i32>(h,line,22)=0;
    if restore { ptr::copy_nonoverlapping(saved.cast::<u8>(),line.cast::<u8>(),crate::options::CMDLINE_STRUCTURE_SIZE); }
    *h.completion_message_silent()=message_silent;*h.cmdline_silent().cast_mut()=silent;
    if !command_load::<*mut u8>(h,line,0).is_null() { *(*h.windows()).message_column().cast_mut()=saved_column; }
    result
});

unsafe fn command_array_push(
    h: &OptionHost,
    array: *mut crate::decoration::ApiArray,
    object: crate::decoration::ApiObject,
) {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        preview_push(
            h,
            array.cast(),
            (&object as *const crate::decoration::ApiObject).cast(),
            core::mem::size_of::<crate::decoration::ApiObject>(),
        );
    }
}
internal!(reovim_ui_ext_cmdline_block_append, (indent:usize,line:*const u8) -> (), h, {
    use crate::decoration::{ApiArray,ApiData,ApiObject,ApiString};
    let length=bytes(line).len();
    let text=crate::options::retired::xmalloc(indent+length+1);
    ptr::write_bytes(text,b' ',indent);
    ptr::copy_nonoverlapping(line,text.add(indent),length+1);
    let mut item=ApiArray{size:0,capacity:0,items:ptr::null_mut()};
    command_array_push(h,&mut item,ApiObject{kind:2,data:ApiData{integer:0}});
    command_array_push(h,&mut item,ApiObject{kind:4,data:ApiData{string:ApiString{data:text,size:indent+length}}});
    command_array_push(h,&mut item,ApiObject{kind:2,data:ApiData{integer:0}});
    let mut content=ApiArray{size:0,capacity:0,items:ptr::null_mut()};
    command_array_push(h,&mut content,ApiObject{kind:5,data:ApiData{array:item}});
    let block=crate::completion::ex_getln_retired::c_reovim_cmdline_block();
    command_array_push(h,block,ApiObject{kind:5,data:ApiData{array:content}});
    if (*block).size>1 { crate::options::retired::ui_call_cmdline_block_append(content); }
    else { crate::options::retired::ui_call_cmdline_block_show(*block); }
});

pub use crate::value::abi_types::{CommandExprAst, CommandExprError};
#[repr(C)]
#[derive(Clone, Copy)]
struct CommandParserLine {
    data: *const u8,
    size: usize,
    allocated: bool,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct CommandParserChunk {
    line: usize,
    start: usize,
    end: usize,
    group: *const u8,
}
#[repr(C)]
struct CommandParserColors {
    size: usize,
    capacity: usize,
    items: *mut CommandParserChunk,
    inline: [CommandParserChunk; 16],
}
unsafe fn command_color_push(
    h: &OptionHost,
    vector: *mut PreviewVector,
    start: i32,
    end: i32,
    highlight: i32,
) {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let chunk = CommandColor {
            start,
            end,
            highlight,
        };
        preview_push(
            h,
            vector,
            (&chunk as *const CommandColor).cast(),
            core::mem::size_of::<CommandColor>(),
        );
    }
}
internal!(reovim_color_expr_cmdline, (line:*const c_void,colored:*mut c_void) -> (), h, {
    let text=command_load::<*const u8>(h,line.cast_mut(),0);
    let mut lines=[CommandParserLine{data:text,size:bytes(text).len(),allocated:false},CommandParserLine{data:ptr::null(),size:0,allocated:false}];
    let mut current=lines.as_mut_ptr();
    let empty=CommandParserChunk{line:0,start:0,end:0,group:ptr::null()};
    let mut colors=CommandParserColors{size:0,capacity:16,items:ptr::null_mut(),inline:[empty;16]};
    colors.items=colors.inline.as_mut_ptr();
    let mut storage=core::mem::MaybeUninit::<[usize;256]>::uninit();
    let state=storage.as_mut_ptr().cast::<c_void>();
    crate::options::retired::cmdline_expression_parser_init(state,(&mut current as *mut *mut CommandParserLine).cast(),(&mut colors as *mut CommandParserColors).cast());
    let ast=crate::options::retired::viml_pexpr_parse(state,crate::options::CMDLINE_EXPRESSION_FLAGS);
    crate::options::retired::viml_pexpr_free_ast(ast);
    crate::options::retired::viml_parser_destroy(state);
    let output=field::<PreviewVector>(colored,crate::options::CMDLINE_COLORED_VECTOR);
    (*output).capacity=colors.size;
    (*output).items=(*(*(*h.windows()).values()).array()).realloc((*output).items.cast(),colors.size*core::mem::size_of::<CommandColor>()).cast();
    let mut previous=0;
    for index in 0..colors.size {
        let chunk=colors.items.add(index).read();
        assert!(chunk.start<i32::MAX as usize);assert!(chunk.end<i32::MAX as usize);
        if chunk.start!=previous { command_color_push(h,output,previous as i32,chunk.start as i32,0); }
        let highlight=crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_name2id_len(chunk.group,bytes(chunk.group).len());
        command_color_push(h,output,chunk.start as i32,chunk.end as i32,highlight);
        previous=chunk.end;
    }
    let length=command_load::<i32>(h,line.cast_mut(),2);
    if previous<length as usize { command_color_push(h,output,previous as i32,length,0); }
    if colors.items!=colors.inline.as_mut_ptr() { crate::allocation::xfree(colors.items.cast()); }
});

#[allow(clippy::too_many_arguments)] // Native diagnostic formatter requires these independent arguments.
unsafe fn command_color_error(
    h: &OptionHost,
    kind: i32,
    index: i32,
    start: i64,
    end: i64,
    previous: i64,
    length: i32,
    message: *const u8,
) {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        *(*h.windows()).message_scroll() = 1;
        h.message_character(10);
        crate::options::retired::cmdline_color_error(
            kind, index, start, end, previous, length, message,
        );
    }
}
internal!(reovim_color_cmdline, (line:*mut c_void) -> bool, h, {
    use crate::value::{Value,Payload,Callback,CallbackPayload};
    let v=(*h.windows()).values();
    let colored=command_field::<c_void>(h,line,17);
    let cache=field::<*mut u8>(colored,crate::options::CMDLINE_COLOR_CACHE_TEXT);
    let prompt=command_load::<u32>(h,line,15);
    let text=command_load::<*mut u8>(h,line,0);
    if load::<u32>(colored,crate::options::CMDLINE_COLOR_CACHE_PROMPT)==prompt && !(*cache).is_null() && bytes(*cache)==bytes(text) { return true; }
    let colors=field::<PreviewVector>(colored,crate::options::CMDLINE_COLORED_VECTOR);
    (*colors).size=0;
    if text.is_null() || *text==0 { crate::allocation::xfree((*cache).cast());*cache=ptr::null_mut();return true; }
    let mut arg=Value{kind:2,lock:0,data:Payload{string:text}};
    let mut value=Value{kind:0,lock:0,data:Payload{number:0}};
    let mut allocated=false;
    let mut callback=Callback{data:CallbackPayload{pointer:ptr::null_mut()},kind:0};
    let mut free_callback=false;
    let mut error=crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
    let mut error_kind=9;
    let mut failed=false;
    let mut printed=false;
    let previous=h.cmdline_color_previous_prompt();
    let errors=h.cmdline_color_previous_errors();
    'work: {
        if prompt!= *previous { *errors=0;*previous=prompt; }
        else if *errors>=h.cmdline_color_error_limit() { break 'work; }
        callback=command_load(h,line,16);
        if callback.kind!=0 { assert!(command_load::<i32>(h,line,13)!=0); }
        else if command_load::<i32>(h,line,5)==58 {
            let mut tried=core::mem::MaybeUninit::<[usize;16]>::uninit();
            h.command_try_enter(tried.as_mut_ptr().cast());
            error_kind=8;
            let ok=crate::value::reovim_tv_dict_get_callback(v,h.cmdline_color_global_dictionary(),c"Nvim_color_cmdline".as_ptr().cast(),18,&mut callback);
            h.command_try_leave(tried.as_mut_ptr().cast(),&mut error);
            free_callback=true;
            if error.kind!= -1 || !ok { failed=true;break 'work; }
        } else if command_load::<i32>(h,line,5)==61 { reovim_color_expr_cmdline(line,colored,h); }
        if callback.kind==0 { break 'work; }
        let text=command_load::<*mut u8>(h,line,0);
        let length=command_load::<i32>(h,line,2);
        if *text.add(length as usize)!=0 {
            allocated=true;
            let copied=crate::options::retired::xmalloc(length as usize+1);
            ptr::copy_nonoverlapping(text,copied,length as usize);*copied.add(length as usize)=0;
            arg.data.string=copied;
        }
        *crate::completion::ex_getln_retired::c_reovim_cmdline_color_interrupted()=false;
        let mut tried=core::mem::MaybeUninit::<[usize;16]>::uninit();
        h.command_try_enter(tried.as_mut_ptr().cast());
        error_kind=7;
        let column = *(*h.windows()).message_column();
        *h.completion_message_silent()+=1;
        let ok=crate::upcalls_l4_eval::reovim_upcall_l4e_x_callback_call(&mut callback,1,&mut arg,&mut value);
        *h.completion_message_silent()-=1;
        *(*h.windows()).message_column().cast_mut()=column;
        if *h.completion_interrupt() { *crate::completion::ex_getln_retired::c_reovim_cmdline_color_interrupted()=true; }
        h.command_try_leave(tried.as_mut_ptr().cast(),&mut error);
        if error.kind!= -1 || !ok { failed=true;break 'work; }
        if value.kind!=4 { command_color_error(h,0,0,0,0,0,0,ptr::null());printed=true;failed=true;break 'work; }
        let list=value.data.list;
        if list.is_null() { break 'work; }
        let mut previous=0i64;let mut index=0;
        let mut item=(*list).first;
        while !item.is_null() {
            if (*item).value.kind!=4 { command_color_error(h,1,index,0,0,0,0,ptr::null());printed=true;failed=true;break 'work; }
            let chunk=(*item).value.data.list;
            let count=if chunk.is_null() { 0 } else { (*chunk).len };
            if count!=3 { command_color_error(h,2,index,0,0,0,count,ptr::null());printed=true;failed=true;break 'work; }
            let mut conversion=false;
            let start=crate::value::reovim_tv_get_number_chk(v,ptr::addr_of!((*(*chunk).first).value),&mut conversion);
            if conversion { failed=true;break 'work; }
            let length=command_load::<i32>(h,line,2);
            if !(previous<=start && start<length as i64) { command_color_error(h,3,index,start,0,previous,length,ptr::null());printed=true;failed=true;break 'work; }
            let text=command_load::<*mut u8>(h,line,0);
            if *h.cmdline_color_utf8_lengths().add(*text.add(start as usize) as usize)==0 { command_color_error(h,5,index,start,0,0,0,ptr::null());printed=true;failed=true;break 'work; }
            if start!=previous { command_color_push(h,colors,previous as i32,start as i32,0); }
            let second=(*(*chunk).first).next;
            let end=crate::value::reovim_tv_get_number_chk(v,ptr::addr_of!((*second).value),&mut conversion);
            if conversion { failed=true;break 'work; }
            if !(start<end && end<=length as i64) { command_color_error(h,4,index,start,end,0,length,ptr::null());printed=true;failed=true;break 'work; }
            if end<length as i64 && *h.cmdline_color_utf8_lengths().add(*text.add(end as usize) as usize)==0 { command_color_error(h,6,index,0,end,0,0,ptr::null());printed=true;failed=true;break 'work; }
            previous=end;
            let mut number=[0u8;65];
            let group=crate::value::reovim_tv_get_string_buf_chk(v,ptr::addr_of!((*(*chunk).last).value),number.as_mut_ptr());
            if group.is_null() { failed=true;break 'work; }
            let highlight=crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_name2id_len(group,bytes(group).len());
            command_color_push(h,colors,start as i32,end as i32,highlight);
            index+=1;item=(*item).next;
        }
        let length=command_load::<i32>(h,line,2);
        if previous<length as i64 { command_color_push(h,colors,previous as i32,length,0); }
        *errors=0;break 'work;
    }
    if failed {
        if error.kind!= -1 { command_color_error(h,error_kind,0,0,0,0,0,error.message);printed=true;h.command_clear_error(&mut error); }
        debug_assert!(printed);
        *errors+=1;(*colors).size=0;
        reovim_redrawcmdline(h);
    }
    assert!(error.kind== -1);
    if free_callback { h.callback_free(&mut callback); }
    crate::allocation::xfree((*cache).cast());
    *field::<u32>(colored,crate::options::CMDLINE_COLOR_CACHE_PROMPT)=command_load(h,line,15);
    *cache=if allocated { arg.data.string } else {
        let length=command_load::<i32>(h,line,2) as usize;
        let copied=crate::options::retired::xmalloc(length+1);
        ptr::copy_nonoverlapping(command_load::<*mut u8>(h,line,0),copied,length);*copied.add(length)=0;copied
    };
    crate::value::typval_retired::entry_tv_clear(&mut value);
    !failed
});

internal!(reovim_may_do_command_line_next_incsearch, (first:i32,count:i32,state:*mut c_void,next:bool) -> i32, h, {
    use crate::value::mbyte::Position;
    crate::search::patterns::reovim_save_last_search_pattern(&raw const crate::search::patterns::retired::reovim_search_host);
    let mut skip=0;let mut length=0;let mut delimiter=0;
    if !reovim_do_incsearch_highlighting(first,&mut delimiter,state,&mut skip,&mut length,h) {
        crate::search::patterns::reovim_restore_last_search_pattern(&raw const crate::search::patterns::retired::reovim_search_host);return 1;
    }
    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
    let text=command_load::<*mut u8>(h,line,0);
    if length==0 && *text.add(skip as usize)==0 {
        crate::search::patterns::reovim_restore_last_search_pattern(&raw const crate::search::patterns::retired::reovim_search_host);return 0;
    }
    h.search_busy_start();h.completion_ui_flush();
    let pattern=if delimiter== *text.add(skip as usize) as i32 {
        let pattern=crate::options::retired::last_search_pattern();
        if pattern.is_null() { crate::search::patterns::reovim_restore_last_search_pattern(&raw const crate::search::patterns::retired::reovim_search_host);return 0; }
        length=crate::options::retired::last_search_pattern_len() as i32;
        pattern
    } else { text.add(skip as usize) };
    let mut backslash=false;
    if length>2 && first== *pattern.add(length as usize-1) as i32 {
        length-=1;
        if *pattern.add(length as usize-1)==b'\\' { *pattern.add(length as usize-1)=first as u8;backslash=true; }
    }
    let offsets=crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();
    let start=field::<Position>(state,*offsets.add(6));
    let end=field::<Position>(state,*offsets.add(7));
    let mut position=if next { end.read() } else { start.read() };
    let mut flags=0x80;
    if next {
        if ((*start).line,(*start).col)<((*end).line,(*end).col) { h.cmdline_position_decrease(&mut position); }
        flags+=0x1000;
    }
    if *h.search_highlight_option()==0 { flags+=0x400; }
    *h.completion_error_off()+=1;
    let saved = *pattern.add(length as usize);*pattern.add(length as usize)=0;
    let w=&*h.windows();
    let found=crate::search::patterns::reovim_searchit(*w.current_win(),*w.current_buf(),&mut position,ptr::null_mut(),if next { 1 } else { -1 },pattern,length as usize,count,flags,0,ptr::null_mut(),&raw const crate::search::patterns::retired::reovim_search_host);
    *h.completion_error_off()-=1;
    *pattern.add(length as usize)=saved;
    if backslash { *pattern.add(length as usize-1)=b'\\'; }
    h.search_busy_stop();
    if found!=0 {
        let search=field::<Position>(state,*offsets);
        search.write(start.read());end.write(position);start.write(position);
        if !next && first!=b'?' as i32 { search.write(position);h.cmdline_position_decrease(search); }
        else if next && first==b'?' as i32 { search.write(position);h.cmdline_position_increase(search); }
        if (position.line,position.col)<((*search).line,(*search).col) && next {
            search.write(position);
            if first==b'?' as i32 { h.cmdline_position_increase(search); } else { h.cmdline_position_decrease(search); }
        }
        reovim_set_search_match(end,h);
        *field::<Position>(*w.current_win(),w.win_cursor())=start.read();
        h.search_changed_line(*w.current_win());crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(*w.current_win());crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(*w.current_win());
        *h.search_highlight_match()=true;
        preview_copy_view(h,*w.current_win(),field(state,*offsets.add(3)),false);
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(*w.current_win(), 40);
        crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        *h.search_highlight_match()=false;
        reovim_redrawcmdline(h);
        *field::<Position>(*w.current_win(),w.win_cursor())=end.read();
    } else { crate::options::retired::cmdline_error_beep(); }
    crate::search::patterns::reovim_restore_last_search_pattern(&raw const crate::search::patterns::retired::reovim_search_host);
    0
});

export!(reovim_set_one_cmd_context, (xp:*mut c_void,buffer:*const u8) -> *const u8, h, {
    let mut storage=core::mem::MaybeUninit::<[usize;128]>::uninit();let ex=storage.as_mut_ptr().cast::<c_void>();
    let mut context_value=context(h,9);let mut force=false;let mut filter=false;
    h.completion_initialize(xp);
    *field::<*const u8>(xp,crate::options::EXPAND_PATTERN)=buffer;*field::<*const u8>(xp,crate::options::EXPAND_LINE)=buffer;
    *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=crate::options::COMPLETION_COMMAND_CONTEXT;
    *field::<u32>(ex,crate::options::COMPLETION_EX_ARGUMENT_FLAGS)=0;
    let mut command=buffer;
    while matches!(*command,b' ' | b'\t' | b':' | b'|') { command=command.add(1); }
    *field::<*const u8>(xp,crate::options::EXPAND_PATTERN)=command;
    if *command==0 { return ptr::null(); }
    if *command==b'"' { *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=context(h,9);return ptr::null(); }
    command=h.search_skip_range(command,field(xp,crate::options::EXPAND_CONTEXT));
    *field::<*const u8>(xp,crate::options::EXPAND_PATTERN)=command;
    if *command==0 { return ptr::null(); }
    if *command==b'"' { *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=context(h,9);return ptr::null(); }
    if matches!(*command,b'|' | b'\n') { return command.add(1); }
    let mut text=reovim_set_cmd_index(command,ex,xp,&mut context_value,h);
    if text.is_null() { return ptr::null(); }
    *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=context(h,9);
    if *text==b'!' { force=true;text=text.add(1); }
    let index=load::<i32>(ex,crate::options::EX_COMMAND_INDEX);
    if !h.completion_is_user_command(index) { *field::<u32>(ex,crate::options::COMPLETION_EX_ARGUMENT_FLAGS)=crate::options::retired::excmd_get_argt(index); }
    let flags=load::<u32>(ex,crate::options::COMPLETION_EX_ARGUMENT_FLAGS);
    let masks=core::slice::from_raw_parts(h.completion_argument_flags(),6);
    let commands=core::slice::from_raw_parts(h.completion_argument_commands(),6);
    let mut argument=skipwhite(text);
    if flags & masks[0]!=0 {
        while *argument!=0 && *argument==b'+' && *argument.add(1)==b'+' {
            text=argument.add(2);
            while *text!=0 && !matches!(*text,9..=13 | 32) { text=text.add(h.cluster_length(text) as usize); }
            if *text==0 { return reovim_set_context_in_argopt(xp,argument.add(2),h); }
            argument=skipwhite(text);
        }
    }
    if index==commands[0] || index==commands[1] {
        if *argument==b'>' { argument=argument.add(1);if *argument==b'>' { argument=argument.add(1); } argument=skipwhite(argument); }
        else if *argument==b'!' && index==commands[0] { argument=argument.add(1);filter=true; }
    }
    if index==commands[2] { filter=force;if *argument==b'!' { argument=argument.add(1);filter=true; } }
    if index==commands[3] || index==commands[4] { while *argument== *command { argument=argument.add(1); } argument=skipwhite(argument); }
    if flags & masks[1]!=0 && !filter && *argument==b'+' {
        text=argument.add(1);argument=crate::options::retired::skip_cmd_arg(argument.cast_mut(),false);
        if *argument==0 { return text; }argument=skipwhite(argument);
    }
    if flags & masks[2]!=0 && !filter {
        text=argument;
        if index==commands[5] && *text==b'@' && *text.add(1)==b'"' { text=text.add(2); }
        while *text!=0 {
            if *text==22 { if *text.add(1)!=0 { text=text.add(1); } }
            else if ((*text==b'"' && flags & masks[3]==0) || matches!(*text,b'|' | b'\n')) && *text.sub(1)!=b'\\' {
                return if matches!(*text,b'|' | b'\n') { text.add(1) } else { ptr::null() };
            }
            text=text.add(h.cluster_length(text) as usize);
        }
    }
    if flags & masks[4]==0 && *argument!=0 && !matches!(*argument,b'|' | b'"') { return ptr::null(); }
    text=buffer;*field::<*const u8>(xp,crate::options::EXPAND_PATTERN)=text;
    let length=bytes(buffer).len();
    while *text!=0 && text<buffer.add(length) {
        if matches!(*text,b' ' | b'\t') { text=text.add(1);*field::<*const u8>(xp,crate::options::EXPAND_PATTERN)=text; }
        else { if *text==b'\\' && *text.add(1)!=0 { text=text.add(1); } text=text.add(h.cluster_length(text) as usize); }
    }
    if flags & masks[5]!=0 { h.completion_wildcard_context(ex,argument,filter,xp,&mut context_value); }
    reovim_set_context_by_cmdname(command,index,xp,argument,flags,context_value,force,h)
});

unsafe fn wildmenu_shown_match(
    h: &OptionHost,
    matches: *mut *mut u8,
    index: i32,
    tail: bool,
) -> *mut u8 {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let text = *matches.add(index as usize);
        if tail {
            reovim_showmatches_gettail(text, false, h)
        } else {
            text
        }
    }
}
export!(reovim_redraw_wildmenu, (xp:*mut c_void,count:i32,matches:*mut *mut u8,selected:i32,tail:bool) -> (), h, {
    let mut selected=selected;
    if matches.is_null() { return; }
    let w=&*h.windows();
    let mut buffer_vec = vec![0u8; (*w.columns()).max(0) as usize * crate::options::COMPLETION_MAX_CHARACTER_BYTES + 1];
    let buffer = buffer_vec.as_mut_ptr();
    let first=h.completion_first_match();
    let mut highlight=true;
    let mut selected_start=ptr::null_mut();let mut selected_end=ptr::null_mut();let mut selected_column=0;
    if selected== -1 { selected=0;highlight=false; }
    let mut cells=reovim_wildmenu_match_len(xp,wildmenu_shown_match(h,matches,selected,tail),h)+3;
    let mut add_left=false;
    if selected==0 { *first=0; }
    else if selected<*first { *first=selected;add_left=true; }
    else {
        for index in *first..selected { cells+=reovim_wildmenu_match_len(xp,wildmenu_shown_match(h,matches,index,tail),h)+2; }
        if *first>0 { cells+=2; }
        if cells>*w.columns() {
            *first=selected;cells=2;
            let mut index=selected;
            while index<count {
                cells+=reovim_wildmenu_match_len(xp,wildmenu_shown_match(h,matches,index,tail),h)+2;
                if cells>= *w.columns() { break; }index+=1;
            }
            if index==count { add_left=true; }
        }
    }
    if add_left {
        while *first>0 {
            cells+=reovim_wildmenu_match_len(xp,wildmenu_shown_match(h,matches,*first-1,tail),h)+2;
            if cells>= *w.columns() { break; }*first-=1;
        }
    }
    let mut group=0;
    let fill=crate::upcalls_l6_grid::reovim_upcall_l6g_stl_fillchar_status(&mut group, *w.current_win());
    let attribute=crate::upcalls_l6_screen::reovim_upcall_l6s_screen_window_highlight(*w.current_win(),group);
    let mut length=if *first==0 { *buffer=0;0 } else { *buffer=b'<';*buffer.add(1)=b' ';*buffer.add(2)=0;2 };
    cells=length as i32;
    let mut index = *first;
    while cells+reovim_wildmenu_match_len(xp,wildmenu_shown_match(h,matches,index,tail),h)+2<*w.columns() {
        if index==selected { selected_start=buffer.add(length);selected_column=cells; }
        let mut text=wildmenu_shown_match(h,matches,index,tail);
        let context_value=load::<i32>(xp,crate::options::EXPAND_CONTEXT);
        if (context_value==context(h,2) || context_value==context(h,3)) && h.menu_separator(text) {
            let translated=crate::options::retired::transchar(b'|' as i32);let size=bytes(translated).len();
            ptr::copy_nonoverlapping(translated,buffer.add(length),size+1);length+=size;cells+=size as i32;
        } else {
            while *text!=0 {
                text=text.add(reovim_skip_wildmenu_char(xp,text,h) as usize);
                cells+=crate::options::retired::ptr2cells(text);
                let size=h.cluster_length(text) as usize;
                if size>1 { ptr::copy_nonoverlapping(text,buffer.add(length),size);text=text.add(size);length+=size; }
                else {
                    let translated=h.completion_translate_byte(*text as i32);let size=bytes(translated).len();
                    ptr::copy_nonoverlapping(translated,buffer.add(length),size+1);length+=size;text=text.add(1);
                }
            }
        }
        if index==selected { selected_end=buffer.add(length); }
        *buffer.add(length)=b' ';*buffer.add(length+1)=b' ';length+=2;cells+=2;
        index+=1;if index==count { break; }
    }
    if index!=count { *buffer.add(length)=b'>';length+=1;cells+=1; }
    *buffer.add(length)=0;
    let mut row = *w.cmdline_row()-1;
    if row>=0 {
        if *h.wildmenu_showing()==0 {
            if *w.msg_scrolled()>0 {
                if *w.cmdline_row()== *w.rows()-1 { h.completion_message_scroll_up(false,false);*w.msg_scrolled().cast_mut()+=1; }
                else { *w.cmdline_row()+=1;row+=1; }
                *h.wildmenu_showing()=2;
            } else {
                if load::<i32>(*w.last_win(),crate::value::window::WIN_STATUS_HEIGHT)==0 && crate::value::window::reovim_global_stl_height(h.windows())==0 {
                    *h.wildmenu_saved_status() = *w.last_status() as i32;*h.wildmenu_saved_height().cast_mut() = *w.min_height() as i32;
                    *w.last_status().cast_mut()=2;*w.min_height().cast_mut()=0;
                    crate::value::window::reovim_last_status(false,h.windows());
                }
                *h.wildmenu_showing()=1;
            }
        }
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_start((if *h.wildmenu_showing()==2 { h.completion_message_grid_view() } else { h.completion_default_grid_view() }).cast(), row);
        h.completion_grid_puts(0,buffer,-1,attribute);
        if !selected_start.is_null() && highlight {
            *selected_end=0;
            let selected_attribute=crate::upcalls_l6_grid::reovim_upcall_l6g_stl_global_attribute(crate::options::COMPLETION_SELECTED_HIGHLIGHT);
            h.completion_grid_puts(selected_column,selected_start,-1,selected_attribute);
        }
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_fill(cells, *w.columns(), fill, attribute);crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_flush();
    }
    crate::upcalls_l6_screen::reovim_upcall_l6s_win_redraw_last_status(*w.topframe());
});

// Small public adapters are migrated support, excluded from new body counts.
internal!(reovim_f_getcmdprompt, (_arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:*mut c_void) -> (), h, {

    let line=reovim_get_ccline_ptr(h);
    (*result).kind=2;
    let prompt=if line.is_null() { ptr::null_mut() } else { command_load::<*mut u8>(h,line,7) };
    (*result).data.string=if prompt.is_null() { ptr::null_mut() } else { copy_text(h,prompt) };
});
internal!(reovim_f_setcmdpos, (arguments:*mut crate::value::Value,result:*mut crate::value::Value,_data:*mut c_void) -> (), h, {

    let position=(crate::value::reovim_tv_get_number_chk((*h.windows()).values(),arguments,ptr::null_mut()) as i32).wrapping_sub(1);
    if position>=0 { (*result).data.number=reovim_set_cmdline_pos(position,h) as i64; }
});
internal!(reovim_getexline, (character:i32,_cookie:*mut c_void,indent:i32,_concat:bool) -> *mut u8, h, {
    if *h.cmdline_register_executing() && h.completion_peek_character()==b':' as i32 { h.cmdline_get_character(); }
    reovim_command_line_enter(character,1,indent,true,h)
});

internal!(reovim_get_user_input, (arguments:*const crate::value::Value,result:*mut crate::value::Value,dialog:bool,secret:bool) -> (), h, {

    use crate::value::{Value,Payload,Callback,CallbackPayload};
    (*result).kind=2;(*result).data.string=ptr::null_mut();
    if *h.preview_active() { return; }
    let v=(*h.windows()).values();
    let prompt;
    let mut initial=c"".as_ptr().cast::<u8>();
    let mut cancel=ptr::null();
    let mut cancel_value=Value{kind:0,lock:0,data:Payload{number:0}};
    let mut completion=ptr::null();
    let mut callback=Callback{data:CallbackPayload{pointer:ptr::null_mut()},kind:0};
    let mut prompt_buffer=[0u8;65];let mut initial_buffer=[0u8;65];
    let mut cancel_buffer=[0u8;65];let mut completion_buffer=[0u8;65];let default=[0u8];
    if (*arguments).kind==5 {
        if (*arguments.add(1)).kind!=0 { crate::options::retired::error_message(crate::options::retired::translate(h.cmdline_input_options_error()));return; }
        let dictionary=(*arguments).data.dict;
        prompt=crate::value::reovim_tv_dict_get_string_buf_chk(v,dictionary,c"prompt".as_ptr().cast(),6,prompt_buffer.as_mut_ptr(),c"".as_ptr().cast());
        if prompt.is_null() { return; }
        initial=crate::value::reovim_tv_dict_get_string_buf_chk(v,dictionary,c"default".as_ptr().cast(),7,initial_buffer.as_mut_ptr(),c"".as_ptr().cast());
        if initial.is_null() { return; }
        let item=crate::value::reovim_tv_dict_find(v,dictionary,c"cancelreturn".as_ptr().cast(),12);
        if !item.is_null() { cancel=ptr::addr_of!((*item).value); }
        completion=crate::value::reovim_tv_dict_get_string_buf_chk(v,dictionary,c"completion".as_ptr().cast(),10,completion_buffer.as_mut_ptr(),default.as_ptr());
        if completion.is_null() { return; }
        if completion==default.as_ptr() { completion=ptr::null(); }
        if !crate::value::reovim_tv_dict_get_callback(v,dictionary,c"highlight".as_ptr().cast(),9,&mut callback) { return; }
    } else {
        prompt=crate::value::reovim_tv_get_string_buf_chk(v,arguments,prompt_buffer.as_mut_ptr());
        if prompt.is_null() { return; }
        if (*arguments.add(1)).kind!=0 {
            initial=crate::value::reovim_tv_get_string_buf_chk(v,arguments.add(1),initial_buffer.as_mut_ptr());
            if initial.is_null() { return; }
            if (*arguments.add(2)).kind!=0 {
                let third=crate::value::reovim_tv_get_string_buf_chk(v,arguments.add(2),cancel_buffer.as_mut_ptr());
                if third.is_null() { return; }
                if dialog { cancel_value.kind=2;cancel_value.data.string=third.cast_mut();cancel=&cancel_value; }
                else { completion=third; }
            }
        }
    }
    let mut kind=context(h,9);let mut argument=ptr::null_mut();
    if !completion.is_null() {
        let mut flags=0;
        if crate::completion::user_context::usercmd_retired::parse_compl_arg(completion,bytes(completion).len() as i32,&mut kind,&mut flags,&mut argument)==0 { return; }
    }
    let mut tail=prompt;
    if !crate::options::retired::cmdline_external_ui() && let Some(index)=bytes(prompt).iter().rposition(|&character|character==10) {
            tail=prompt.add(index+1);
            crate::value::window::eval_retired::msg_start();h.message_clear();
            h.cmdline_message_puts_len(prompt,tail.offset_from(prompt),crate::options::retired::get_echo_hl_id(),false);
            *h.cmdline_message_didout()=false;h.search_message_start();
    }
    *(*h.windows()).cmdline_row() = *(*h.windows()).message_row();
    h.cmdline_stuff_read_buffer(initial);
    let busy = *h.command_normal_busy();*h.command_normal_busy().cast_mut()=0;
    (*result).data.string=reovim_getcmdline_prompt(if secret { 0 } else { b'@' as i32 },tail,crate::options::retired::get_echo_hl_id(),kind,argument,callback,false,ptr::null_mut(),h);
    *h.command_normal_busy().cast_mut()=busy;
    h.callback_free(&mut callback);
    if (*result).data.string.is_null() && !cancel.is_null() { crate::value::reovim_tv_copy(v,cancel,result); }
    crate::allocation::xfree(argument.cast());
    *(*h.windows()).message_wait_return().cast_mut()=false;
    *h.cmdline_message_didout()=false;
});

// Script-name lookup remains migrated support rather than a new logic body.
export!(reovim_get_scriptnames_arg, (_xp:*mut c_void,index:i32) -> *mut u8, h, {
    let id=index.wrapping_add(1);
    if id<=0 || id>(*h.completion_scripts()).len { return ptr::null_mut(); }
    let script = *(*h.completion_scripts()).data.cast::<*mut c_void>().add(index as usize);
    h.completion_home_display(load(script,crate::options::COMPLETION_SCRIPT_NAME_OFFSET),h.name_buffer(),crate::options::PATH_CAPACITY);
    h.name_buffer()
});

pub use crate::value::abi_types::CommandContextRule;

// One original dispatch body. Immutable rule entries do not count as ported functions.
export!(reovim_set_context_by_cmdname, (command:*const u8,index:i32,xp:*mut c_void,argument:*const u8,flags:u32,context_value:i32,force:bool) -> *const u8, h, {
    let mut argument=argument;
    if index== *h.completion_context_user_commands() || index== *h.completion_context_user_commands().add(1) {
        return crate::completion::user_context::usercmd_retired::set_context_in_user_cmdarg(command,argument,flags,context_value,xp,force);
    }
    if index<0 || index as usize>=crate::options::COMPLETION_CONTEXT_RULE_COUNT { return ptr::null(); }
    let rule = *h.completion_context_rules().add(index as usize);
    match rule.action {
        0 => {} // NONE
        1 => { *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=rule.context;*field::<*const u8>(xp,crate::options::EXPAND_PATTERN)=argument; } // SET_PATTERN
        2 => { *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=rule.context; } // CONTEXT_ONLY
        3 => { if load::<i32>(xp,crate::options::EXPAND_CONTEXT)==context(h,4) { *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=if *crate::options::reovim_get_findfunc(h)!=0 { crate::options::COMPLETION_FIND_CONTEXT } else { context(h,19) }; } } // FIND
        4 => { if load::<i32>(xp,crate::options::EXPAND_CONTEXT)==context(h,4) { *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=context(h,20); } } // CD
        5 => return argument, // RETURN
        6 => return reovim_set_context_in_filter_cmd(xp,argument,h), // FILTER
        7 => return reovim_set_context_in_match_cmd(xp,argument,h), // MATCH
        8 => return crate::completion::user_context::usercmd_retired::set_context_in_user_cmd(xp,argument), // USER_COMMAND
        9 => { let next=reovim_find_cmd_after_global_cmd(argument,h);if next.is_null() && *(*crate::completion::retired::reovim_completion_runtime()).may_expand { reovim_set_context_with_pattern(xp,h); }return next; } // GLOBAL
        10 => { let next=reovim_find_cmd_after_substitute_cmd(argument,h);if next.is_null() && *(*crate::completion::retired::reovim_completion_runtime()).may_expand { reovim_set_context_with_pattern(xp,h); }return next; } // SUBSTITUTE
        11 => return reovim_find_cmd_after_isearch_cmd(xp,argument,h), // ISEARCH
        12 => return crate::options::retired::set_context_in_autocmd(xp,argument.cast_mut(),rule.context!=0), // AUTOCMD
        13 => { reovim_set_context_in_set_cmd(xp,argument.cast_mut(),rule.context,h); } // SET
        14 => { *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=if *h.wildoption_flags() & crate::options::COMPLETION_TAGFILE_FLAG!=0 { context(h,35) } else { context(h,21) };*field::<*const u8>(xp,crate::options::EXPAND_PATTERN)=argument; } // TAG
        15 => { crate::upcalls_l6_ui::reovim_upcall_l6u_syn_set_context_syntax(xp, argument); } // SYNTAX
        16 => { crate::options::retired::set_context_for_expression(xp,argument,index); } // EXPRESSION
        17 => return reovim_set_context_in_unlet_cmd(xp,argument,h), // UNLET
        18 => { crate::upcalls_l6_ui::reovim_upcall_l6u_syn_set_context_echohl(xp, argument); } // ECHOHL
        19 => { crate::upcalls_l4_display::reovim_upcall_l4d_hg_set_context_cmd(xp.cast(),argument); } // HIGHLIGHT
        20 => { h.completion_sign_context(xp,argument.cast_mut()); } // SIGN
        21 => { if let Some(space)=bytes(argument).iter().rposition(|&byte|byte==b' ') { argument=argument.add(space+1); }*field::<i32>(xp,crate::options::EXPAND_CONTEXT)=rule.context;*field::<*const u8>(xp,crate::options::EXPAND_PATTERN)=argument; } // LAST_ARGUMENT
        22 => return h.completion_map_context(xp,command.cast_mut(),argument.cast_mut(),force,rule.context & 2!=0,rule.context & 1!=0,index), // MAP
        23 => return crate::upcalls_l6_ui::reovim_upcall_l6u_menu_set_context(xp,command,argument.cast_mut(),force), // MENU
        24 => { crate::options::retired::set_context_in_runtime_cmd(xp,argument); } // RUNTIME
        25 => return reovim_set_context_in_lang_cmd(xp,argument,h), // LANGUAGE
        26 => { crate::profile_retired::set_context_in_profile_cmd(xp,argument); } // PROFILE
        27 => return reovim_set_context_in_breakadd_cmd(xp,argument,index,h), // BREAK
        28 => return reovim_set_context_in_scriptnames_cmd(xp,argument,h), // SCRIPT
        29 => return reovim_set_context_in_filetype_cmd(xp,argument,h), // FILETYPE
        _ => unreachable!("immutable command completion action"),
    }
    ptr::null()
});

internal!(reovim_command_line_execute, (state:*mut c_void,key:i32) -> i32, h, {
    let keys=core::slice::from_raw_parts(h.cmdline_execute_keys(),23);
    if keys[..2].contains(&key) { return -1; }
    let w=&*h.windows();
    let layout=crate::completion::ex_getln_retired::c_reovim_cmdline_execute_layout();
    let display_tick=load::<u64>(*w.current_win(),*layout);
    let xp=state_field::<c_void>(h,state,6);
    let search=state_field::<c_void>(h,state,8);
    let search_layout=crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();
    *state_field::<i32>(h,state,3)=key;
    if command_load::<bool>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),14) && load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)>0 { reovim_command_line_end_wildmenu(state,false,-1,h); }
    *command_field::<bool>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),14)=false;
    if key==crate::options::COMMAND_WILD_KEY && state_load::<bool>(h,state,22) {
        *state_field::<bool>(h,state,22)=false;return 1;
    }
    if keys[2..5].contains(&key) {
        if key==keys[2] { h.cmdline_handle_event(); }
        else if key==keys[3] { crate::completion::ex_getln_retired::c_reovim_cmdline_execute_command(); }
        else { h.cmdline_execute_lua(false,false); }
        if load::<i32>(search,*layout.add(1))!=load::<i32>(*w.current_win(),crate::value::window::WIN_HANDLE) { h.cmdline_init_search(search); }
        if load::<u64>(*w.current_win(),*layout)>display_tick && load::<bool>(search,*search_layout.add(2)) {
            reovim_may_do_incsearch_highlighting(state_load(h,state,2),state_load(h,state,9),search,h);
        }
        if command_load::<bool>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),14) { reovim_command_line_changed(state,h); }
        let runtime=crate::completion::retired::reovim_completion_runtime();
        if *(*runtime).want_active {
            if reovim_cmdline_pum_active(h) {
                let escape=state_load::<i32>(h,state,2)!=b'@' as i32;
                reovim_nextwild(xp,13,0,escape,h);
                if *h.cmdline_popup_finish() {
                    reovim_nextwild(xp,10,0x08,escape,h);
                    reovim_command_line_end_wildmenu(state,false,state_load(h,state,3),h);
                }
            }
            *(*runtime).want_active.cast_mut()=false;
        }
        if !*h.cmdline_was_drawn() { reovim_redrawcmdline(h); }
        return 1;
    }
    if *h.key_typed() {
        *state_field::<bool>(h,state,4)=true;
        if *h.cmdline_rtl() && *h.cmdline_key_stuffed()==0 {
            for pair in keys[5..11].as_chunks::<2>().0 {
                let key=state_load::<i32>(h,state,3);
                if key==pair[0] { *state_field::<i32>(h,state,3)=pair[1];break; }
                if key==pair[1] { *state_field::<i32>(h,state,3)=pair[0];break; }
            }
        }
    }
    let mut key=state_load::<i32>(h,state,3);
    if key==3 && state_load::<i32>(h,state,2)!=b'@' as i32 && (!state_load::<bool>(h,state,23) || *h.exmode_active()) && *h.cmdline_global_busy()==0 { *h.completion_interrupt()=false; }
    let lookfor=state_load::<*mut u8>(h,state,16);
    if !lookfor.is_null() && !keys[11..19].contains(&key) && !keys[5..7].contains(&key)
        && (load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)>0 || !matches!(key,16 | 14)) {
        crate::allocation::xfree(lookfor.cast());*state_field::<*mut u8>(h,state,16)=ptr::null_mut();*state_field::<i32>(h,state,17)=0;
    }
    if key!= *h.wild_character() as i32 && key==keys[19] && load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)>0 { key=16;*state_field::<i32>(h,state,3)=key; }
    if *h.wildmenu_enabled()!=0 {
        key=reovim_wildmenu_translate_key(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),key,xp,state_load(h,state,20),h);
        *state_field::<i32>(h,state,3)=key;
    }
    let key_is_wild=(key== *h.wild_character() as i32 && *h.key_typed()) || key== *h.wild_character_mapping() as i32;
    let mut wild_type=0;
    if (reovim_cmdline_pum_active(h) || *h.wildmenu_showing()!=0 || state_load::<bool>(h,state,20)) && !key_is_wild && load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)>0 && matches!(key,5 | 25) {
        wild_type=if key==5 { 9 } else { 10 };reovim_nextwild(xp,wild_type,0x08,state_load::<i32>(h,state,2)!=b'@' as i32,h);
    }
    key=state_load(h,state,3);
    if (*h.key_typed() && (matches!(key,10 | 13 | 27) || key==keys[21])) || key==3 {
        crate::completion::ex_getln_retired::c_reovim_cmdline_leave_pre(key,state_load(h,state,7));*state_field::<bool>(h,state,24)=true;
        if matches!(state_load::<i32>(h,state,3),27 | 3) && *h.cmdline_wildmode_flags() & *h.cmdline_wildmode_values().add(2)!=0 { h.no_search_highlight(true); }
    }
    key=state_load(h,state,3);
    let end_wildmenu = !key_is_wild && !matches!(key,26 | 14 | 16 | 1 | 12)
        && (!reovim_cmdline_pum_active(h) || !keys[15..19].contains(&key));
    if end_wildmenu { reovim_command_line_end_wildmenu(state,key_is_wild,key,h); }
    if *h.wildmenu_enabled()!=0 { *state_field::<i32>(h,state,3)=reovim_wildmenu_process_key(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),state_load(h,state,3),xp,h); }
    if state_load::<i32>(h,state,3)==28 {
        match reovim_command_line_handle_ctrl_bsl(state,h) {
            2=>return reovim_command_line_changed(state,h),
            1=>return reovim_command_line_not_changed(state,h),
            3=>return 0,
            _=>{ *state_field::<i32>(h,state,3)=28; }
        }
    }
    key=state_load(h,state,3);
    if key== *crate::completion::ex_getln_retired::c_reovim_cmdline_edit_key() || key==keys[20] {
        if (key==keys[20] || *h.command_normal_busy()==0) && !*h.completion_interrupt() {
            *state_field::<i32>(h,state,3)=reovim_open_cmdwin(h);*state_field::<bool>(h,state,4)=true;
        }
    } else { *state_field::<i32>(h,state,3)=h.cmdline_digraph(key); }
    key=state_load(h,state,3);
    if matches!(key,10 | 13) || key==keys[21] || (key==27 && (!*h.key_typed() || bytes(*w.buffer_cpoptions()).contains(&h.cmdline_escape_option()))) {
        let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();let position=command_load::<i32>(h,line,3);
        if *h.exmode_active() && key!=27 && position==command_load::<i32>(h,line,2) && position>0 && *command_load::<*mut u8>(h,line,0).add(position as usize-1)==b'\\' {
            if key==keys[21] { *state_field::<i32>(h,state,3)=10; }
        } else {
            *state_field::<bool>(h,state,18)=false;
            if reovim_ccheck_abbr(key.wrapping_add(crate::options::CMDLINE_ABBREVIATION_OFFSET),h)!=0 { return reovim_command_line_changed(state,h); }
            if !*h.cmdline_silent() {
                if !crate::options::retired::cmdline_external_ui() { h.message_goto(*w.message_row(),0); }
                h.completion_ui_flush();
            }
            return 0;
        }
    }
    key=state_load(h,state,3);
    if (key== *h.wild_character() as i32 && !state_load::<bool>(h,state,18) && *h.key_typed()) || key== *h.wild_character_mapping() as i32 || key==crate::options::COMMAND_WILD_KEY || key==26 {
        if key==crate::options::COMMAND_WILD_KEY { *h.cmdpreview_errors_silent()+=1; }
        let result=reovim_command_line_wildchar_complete(state,h);
        if state_load::<i32>(h,state,3)==crate::options::COMMAND_WILD_KEY { *h.cmdpreview_errors_silent()-=1; }
        if result==2 { return reovim_command_line_changed(state,h); }
        if state_load::<i32>(h,state,3)==crate::options::COMMAND_WILD_KEY { return reovim_command_line_not_changed(state,h); }
    }
    *state_field::<bool>(h,state,18)=false;
    if state_load::<i32>(h,state,3)==keys[19] && *h.key_typed() && reovim_nextwild(xp,3,0,state_load::<i32>(h,state,2)!=b'@' as i32,h)==1 {
        if load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)>1 && ((!state_load::<bool>(h,state,20) && *h.cmdline_wildmode_flags().add(state_load::<i32>(h,state,21) as usize) & *h.cmdline_wildmode_values().add(2)!=0) || *h.wildmenu_enabled()!=0) {
            reovim_showmatches(xp,*h.wildmenu_enabled()!=0,*h.cmdline_wildmode_flags().add(state_load::<i32>(h,state,21) as usize) & *h.cmdline_wildmode_values().add(2)!=0,*h.cmdline_wildmode_flags() & *h.cmdline_wildmode_values().add(4)!=0,h);
        }
        let escape=state_load::<i32>(h,state,2)!=b'@' as i32;
        reovim_nextwild(xp,5,0,escape,h);reovim_nextwild(xp,5,0,escape,h);return reovim_command_line_changed(state,h);
    }
    key=state_load(h,state,3);
    if key==0 || key==keys[22] { *state_field::<i32>(h,state,3)=10; }
    *state_field::<bool>(h,state,25)=true;
    if matches!(wild_type,9 | 10) {
        if load::<i32>(search,*layout.add(1))!=load::<i32>(*w.current_win(),crate::value::window::WIN_HANDLE) { h.cmdline_init_search(search); }
        if *h.key_typed() || h.completion_peek_character()==0 { reovim_may_do_incsearch_highlighting(state_load(h,state,2),state_load(h,state,9),search,h); }
        return reovim_command_line_not_changed(state,h);
    }
    reovim_command_line_handle_key(state,h)
});

pub use crate::value::abi_types::CommandKeyRule;

internal!(reovim_command_line_handle_key, (state:*mut c_void) -> i32, h, {
    let w=&*h.windows();
    let xp=state_field::<c_void>(h,state,6);
    let search=state_field::<c_void>(h,state,8);
    let key=state_load::<i32>(h,state,3);
    if !(command_load::<bool>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),23) && !matches!(key,27 | 3)) {
        let rules=core::slice::from_raw_parts(h.cmdline_key_rules(),crate::options::CMDLINE_KEY_RULE_COUNT);
        let action=rules.iter().find(|rule|rule.key==key).map_or(0,|rule|rule.action);
        let keys=core::slice::from_raw_parts(h.cmdline_execute_keys(),23);
        match action {
            1 => { // Delete characters.
                return match reovim_command_line_erase_chars(state,h) {
                    1=>reovim_command_line_not_changed(state,h),3=>0,_=>reovim_command_line_changed(state,h)
                };
            }
            2 => { // Toggle insert/overwrite.
                let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();*command_field::<bool>(h,line,9) = !command_load::<bool>(h,line,9);
                h.cursor_shape();h.cmdline_mode_changed();
                crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_buf(*w.current_buf());crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_statuslines();
                return reovim_command_line_not_changed(state,h);
            }
            3 => { reovim_command_line_toggle_langmap(state,h);return reovim_command_line_not_changed(state,h); }
            4 => { // Delete everything before the cursor.
                let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();let position=command_load::<i32>(h,line,3);
                let length=command_load::<i32>(h,line,2)-position;
                *command_field::<i32>(h,line,2)=length;*command_field::<i32>(h,line,3)=0;
                let buffer=command_load::<*mut u8>(h,line,0);ptr::copy(buffer.add(position as usize),buffer,length as usize);*buffer.add(length as usize)=0;
                if length==0 { let offsets=crate::completion::ex_getln_retired::c_reovim_search_incstate_fields();*field::<crate::value::mbyte::Position>(search,*offsets)=load(search,*offsets.add(1)); }
                reovim_redrawcmd(h);return reovim_command_line_changed(state,h);
            }
            5 => {
                if (*h.exmode_active() && (*h.command_normal_busy()==0 || *h.command_typeahead_length()>0)) || (*crate::completion::ex_getln_retired::c_reovim_cmdline_color_interrupted() && key==3) {
                    *crate::completion::ex_getln_retired::c_reovim_cmdline_color_interrupted()=false;return reovim_command_line_not_changed(state,h);
                }
                *state_field::<bool>(h,state,18)=true;return 0;
            }
            6 => { return match reovim_command_line_insert_reg(state,h) { 3=>0,2=>reovim_command_line_changed(state,h),_=>reovim_command_line_not_changed(state,h) }; }
            7 => {
                if reovim_showmatches(xp,false,true,*h.cmdline_wildmode_flags() & *h.cmdline_wildmode_values().add(4)!=0,h)!=context(h,9) { reovim_redrawcmd(h);return 1; }
            }
            8 => { // Move right by grapheme, optionally to the next word.
                loop {
                    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();let position=command_load::<i32>(h,line,3);
                    if position>=command_load::<i32>(h,line,2) { break; }
                    let cells=if *h.cmdline_stars()>0 { 1 } else { crate::options::retired::ptr2cells(command_load::<*mut u8>(h,line,0).add(position as usize)) };
                    if *h.key_typed() && command_load::<i32>(h,line,4).wrapping_add(cells)>=(*w.columns()).wrapping_mul(*w.rows()) { break; }
                    *command_field::<i32>(h,line,4)+=cells;
                    *command_field::<i32>(h,line,3)+=h.cluster_length(command_load::<*mut u8>(h,line,0).add(position as usize));
                    if !(key==keys[7] || key==keys[9] || *h.cmdline_modifier_mask() & 6!=0) || *command_load::<*mut u8>(h,line,0).add(command_load::<i32>(h,line,3) as usize)==b' ' { break; }
                }
                let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();*command_field::<i32>(h,line,4)=reovim_cmd_screencol(command_load(h,line,3),h);
                return reovim_command_line_not_changed(state,h);
            }
            9 => { // Move left without splitting UTF-8 characters.
                if command_load::<i32>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),3)==0 { return reovim_command_line_not_changed(state,h); }
                loop {
                    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();let buffer=command_load::<*mut u8>(h,line,0);
                    let position=command_load::<i32>(h,line,3)-1;
                    let position=position-crate::value::mbyte::reovim_utf_head_off(buffer,buffer.add(position as usize),h.mbyte());
                    *command_field::<i32>(h,line,3)=position;
                    *command_field::<i32>(h,line,4)-=if *h.cmdline_stars()>0 { 1 } else { crate::options::retired::ptr2cells(buffer.add(position as usize)) };
                    if position<=0 || !(key==keys[8] || key==keys[10] || *h.cmdline_modifier_mask() & 6!=0) || *buffer.add(position as usize-1)==b' ' { break; }
                }
                let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();*command_field::<i32>(h,line,4)=reovim_cmd_screencol(command_load(h,line,3),h);
                let special=command_load::<i32>(h,line,20);
                if special!=0 { reovim_putcmdline(special as i8,command_load(h,line,21),h); }
                return reovim_command_line_not_changed(state,h);
            }
            10 => { return reovim_command_line_not_changed(state,h); }
            11 => { reovim_cmdline_paste(if crate::options::retired::cmdline_clipboard_provider() { b'*' as i32 } else { 0 },true,true,h);reovim_redrawcmd(h);return reovim_command_line_changed(state,h); }
            12..=14 => {
                if action==12 && state_load::<bool>(h,state,10) { return reovim_command_line_not_changed(state,h); }
                if action!=14 {
                    let mouse=command_load::<*mut bool>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),24);
                    if !mouse.is_null() && *w.mouse_row()<*w.cmdline_row() { *mouse=true;return 0; }
                }
                reovim_command_line_left_right_mouse(state,h);return reovim_command_line_not_changed(state,h);
            }
            15 => { let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();*command_field::<i32>(h,line,3)=0;*command_field::<i32>(h,line,4)=command_load::<i32>(h,line,6)+i32::from(command_load::<i32>(h,line,5)!=0);return reovim_command_line_not_changed(state,h); }
            16 => { let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();*command_field::<i32>(h,line,3)=command_load(h,line,2);*command_field::<i32>(h,line,4)=reovim_cmd_screencol(command_load(h,line,3),h);return reovim_command_line_not_changed(state,h); }
            17 => {
                if reovim_cmdline_pum_active(h) { reovim_cmdline_pum_remove(false,h);reovim_wildmenu_cleanup(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),h); }
                if reovim_nextwild(xp,6,0,state_load::<i32>(h,state,2)!=b'@' as i32,h)!=0 {
                    *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=context(h,9);*state_field::<bool>(h,state,20)=false;return reovim_command_line_changed(state,h);
                }
            }
            18 => {
                if reovim_may_add_char_to_search(state_load(h,state,2),state_field(h,state,3),search,h)==1 { return reovim_command_line_not_changed(state,h); }
                if reovim_nextwild(xp,7,0,state_load::<i32>(h,state,2)!=b'@' as i32,h)!=0 { return reovim_command_line_changed(state,h); }
            }
            19 | 20 => {
                if action==19 && load::<i32>(xp,crate::options::EXPAND_FILE_COUNT)>0 {
                    if reovim_nextwild(xp,if key==16 { 5 } else { 4 },0,state_load::<i32>(h,state,2)!=b'@' as i32,h)!=0 { return reovim_command_line_changed(state,h); }
                } else if reovim_cmdline_pum_active(h) && keys[15..19].contains(&key) {
                    let mode=if key==keys[15] || key==keys[17] { 12 } else { 11 };
                    if reovim_nextwild(xp,mode,0,state_load::<i32>(h,state,2)!=b'@' as i32,h)!=0 { return reovim_command_line_changed(state,h); }
                } else {
                    return match reovim_command_line_browse_history(state,h) {
                        2=>{ *state_field::<bool>(h,state,22)=true;reovim_command_line_changed(state,h) },3=>0,_=>reovim_command_line_not_changed(state,h)
                    };
                }
            }
            21 => { if reovim_may_do_command_line_next_incsearch(state_load(h,state,2),state_load(h,state,9),search,key==7,h)==0 { return reovim_command_line_not_changed(state,h); } }
            22 => {
                *state_field::<bool>(h,state,10)=true;reovim_putcmdline(b'^' as i8,true,h);
                let character=crate::upcalls_l5_input::reovim_upcall_l5i_edit_get_literal(*h.cmdline_modifier_mask() & 2!=0);*state_field::<i32>(h,state,3)=character;
                *state_field::<bool>(h,state,25)=false;*command_field::<i32>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),20)=0;
                if crate::value::mbyte::retired::utf_iscomposing_first(character) && !*h.cmdline_silent() {
                    if crate::options::retired::cmdline_external_ui() { reovim_unputcmdline(h); }
                    else { let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();reovim_draw_cmdline(command_load(h,line,3),command_load::<i32>(h,line,2)-command_load::<i32>(h,line,3),h);h.message_character(b' ' as i32);reovim_cursorcmd(h); }
                }
            }
            23 => {
                *state_field::<bool>(h,state,10)=true;reovim_putcmdline(b'?' as i8,true,h);
                let character=h.cmdline_get_digraph(true);*state_field::<i32>(h,state,3)=character;*command_field::<i32>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),20)=0;
                if character==0 { reovim_redrawcmd(h);return reovim_command_line_not_changed(state,h); }
            }
            24 => { if *h.cmdline_allow_reverse()!=0 { return reovim_command_line_not_changed(state,h); } }
            25 => {
                let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();if !command_load::<*mut bool>(h,line,24).is_null() { *command_load::<*mut u8>(h,line,0)=0;return 0; }
                if state_load::<i32>(h,state,3)>=0 { *h.cmdline_modifier_mask()=0; }
            }
            _ => { if state_load::<i32>(h,state,3)>=0 { *h.cmdline_modifier_mask()=0; } }
        }
        let key=state_load::<i32>(h,state,3);
        if state_load::<bool>(h,state,25) && (key<0 || !crate::options::retired::vim_iswordc(key)) && (reovim_ccheck_abbr(if key>=0x100 { key.wrapping_add(crate::options::CMDLINE_ABBREVIATION_OFFSET) } else { key },h)!=0 || key==29) { return reovim_command_line_changed(state,h); }
    }
    let key=state_load::<i32>(h,state,3);
    if key<0 || *h.cmdline_modifier_mask()!=0 {
        reovim_put_on_cmdline(crate::keycodes::reovim_get_special_key_name(key,*h.cmdline_modifier_mask(),h.keys()),-1,true,h);
    } else {
        let length=crate::unicode::reovim_utf_char2bytes(key,h.io_buffer());*h.io_buffer().add(length as usize)=0;
        reovim_put_on_cmdline(h.io_buffer(),length,true,h);
    }
    if command_load::<bool>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),23) { 0 } else { reovim_command_line_changed(state,h) }
});

// Shared event dictionary construction is support code, excluded from original-function counts.
unsafe fn command_prompt_event(
    h: &OptionHost,
    state: *mut c_void,
    event: i32,
    name: *mut u8,
    leaving: bool,
    error: *mut crate::decoration::ApiError,
) {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        let v = (*h.windows()).values();
        let mut saved = core::mem::MaybeUninit::<crate::value::abi_types::SavedEvent>::uninit();
        let dictionary =
            crate::upcalls_l4_eval::reovim_upcall_l4e_x_get_v_event(saved.as_mut_ptr());
        crate::value::reovim_tv_dict_add_str_len(
            v,
            dictionary,
            c"cmdtype".as_ptr().cast(),
            7,
            name,
            -1,
        );
        crate::value::reovim_tv_dict_add_nr(
            v,
            dictionary,
            c"cmdlevel".as_ptr().cast(),
            8,
            command_load::<i32>(
                h,
                crate::completion::ex_getln_retired::c_reovim_cmdline_current(),
                18,
            ) as i64,
        );
        crate::value::reovim_tv_dict_set_keys_readonly(v, dictionary);
        if leaving {
            crate::value::reovim_tv_dict_add_bool(
                v,
                dictionary,
                c"abort".as_ptr().cast(),
                5,
                i32::from(state_load::<bool>(h, state, 18)),
            );
            h.cmdline_set_variable_character(state_load(h, state, 3));
        }
        let mut try_state = core::mem::MaybeUninit::<[usize; 16]>::uninit();
        h.command_try_enter(try_state.as_mut_ptr().cast());
        h.autocommands(event, name, name, false, *(*h.windows()).current_buf());
        if !leaving {
            crate::upcalls_l4_eval::reovim_upcall_l4e_x_restore_v_event(
                dictionary,
                saved.as_mut_ptr(),
            );
        }
        h.command_try_leave(try_state.as_mut_ptr().cast(), error);
        if leaving {
            if crate::value::reovim_tv_dict_get_number_def(
                v,
                dictionary,
                c"abort".as_ptr().cast(),
                0,
            ) != 0
            {
                *state_field::<bool>(h, state, 18) = true;
            }
            crate::upcalls_l4_eval::reovim_upcall_l4e_x_restore_v_event(
                dictionary,
                saved.as_mut_ptr(),
            );
        }
    }
}

internal!(reovim_command_line_enter, (first:i32,count:i32,indent:i32,clear_line:bool) -> *mut u8, h, {
    let w=&*h.windows();let _v=w.values();
    let level=h.cmdline_level();*level+=1;
    let previous_preview = *h.preview_active();*h.preview_active().cast_mut()=false;
    let layout=crate::completion::ex_getln_retired::c_reovim_cmdline_enter_layout();
    let mut state_storage=core::mem::MaybeUninit::<[usize;256]>::uninit();
    let state=state_storage.as_mut_ptr().cast::<c_void>();ptr::write_bytes(state.cast::<u8>(),0,*layout);
    *state_field::<i32>(h,state,2)=first;*state_field::<i32>(h,state,9)=count;*state_field::<i32>(h,state,19)=indent;
    *state_field::<i32>(h,state,26) = *w.message_scroll();*state_field::<i32>(h,state,27) = *h.state();
    *state_field::<i32>(h,state,0) = -1;*state_field::<bool>(h,state,10)=true;
    *state_field::<*mut u8>(h,state,28)=copy_text(h,*h.command_preview_option());
    h.cmdline_init_search(state_field(h,state,8));
    let mut saved_storage=core::mem::MaybeUninit::<[usize;128]>::uninit();let saved=saved_storage.as_mut_ptr().cast::<c_void>();
    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();let restore = !command_load::<*mut u8>(h,line,0).is_null();
    if restore {
        assert!(clear_line);ptr::copy_nonoverlapping(line.cast::<u8>(),saved.cast::<u8>(),crate::options::CMDLINE_STRUCTURE_SIZE);
        ptr::write_bytes(line.cast::<u8>(),0,crate::options::CMDLINE_STRUCTURE_SIZE);*command_field::<*mut c_void>(h,line,19)=saved;
    } else if clear_line { ptr::write_bytes(line.cast::<u8>(),0,crate::options::CMDLINE_STRUCTURE_SIZE); }
    if first== -1 { *state_field::<i32>(h,state,2)=0;*state_field::<bool>(h,state,23)=true; }
    let first=state_load::<i32>(h,state,2);boundary::init_line(first,indent,h,line);
    assert!(!command_load::<*mut u8>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),0).is_null());
    let sequence=crate::completion::ex_getln_retired::c_reovim_cmdline_prompt_sequence();*command_field::<u32>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),15) = *sequence;*sequence=(*sequence).wrapping_add(1);
    *command_field::<i32>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),18) = *level;
    if *level==50 { crate::options::retired::error_message(crate::options::retired::translate(h.cmdline_recursion_error())); }
    else {
        let xp=state_field::<c_void>(h,state,6);h.completion_initialize(xp);*command_field::<*mut c_void>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),10)=xp;
        let original=crate::completion::retired::reovim_completion_original_slot();crate::allocation::xfree((*original).cast());*original=ptr::null_mut();
        *h.cmdline_rtl().cast_mut()=load::<i32>(*w.current_win(),crate::options::RIGHTLEFT_WINDOW)!=0 && *load::<*const u8>(*w.current_win(),*layout.add(1))==b's' && matches!(first,47 | 63);
        h.cmdline_grid_validate();*h.command_redirect_off()=true;
        if !*h.cmdline_silent() {
            reovim_gotocmdline(true,h);reovim_redrawcmdprompt(h);
            let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();*command_field::<i32>(h,line,4)=command_load::<i32>(h,line,6)+i32::from(command_load::<i32>(h,line,5)!=0);
        }
        *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=context(h,9);*field::<i32>(xp,crate::options::EXPAND_BACKSLASH)=0;
        if !h.cmdline_shell_backslashes() { *field::<bool>(xp,crate::options::EXPAND_SHELL)=false; }
        let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
        if command_load::<i32>(h,line,13)!=0 {
            *field::<i32>(xp,crate::options::EXPAND_CONTEXT)=command_load(h,line,11);*field::<*mut u8>(xp,crate::options::EXPAND_PATTERN)=command_load(h,line,0);*field::<*const u8>(xp,crate::options::EXPAND_ARGUMENT)=command_load(h,line,12);
        }
        *w.message_scroll()=0;*h.state().cast_mut()=crate::options::COMMAND_MODE;
        let constants=core::slice::from_raw_parts(h.cmdline_enter_constants(),4);
        if matches!(first,47 | 63 | 64) {
            let buffer = *w.current_buf();
            let input_mode=field::<i64>(buffer,if load::<i64>(buffer,crate::options::BUFFER_SEARCH_MODE)==constants[2] as i64 { crate::options::BUFFER_INSERT_MODE } else { crate::options::BUFFER_SEARCH_MODE });
            *state_field::<*mut i64>(h,state,11)=input_mode;*state_field::<*mut c_void>(h,state,12)=buffer;
            if *input_mode==constants[3] as i64 { *h.state().cast_mut()|=0x20; }
        }
        h.set_mouse();let typechar=if first>0 { first } else { b'-' as i32 };*state_field::<i32>(h,state,7)=typechar;
        let mut name=[typechar as u8,0];let mut error=crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
        if h.command_has_event(crate::options::CMDLINE_ENTER_EVENT) {
            command_prompt_event(h,state,crate::options::CMDLINE_ENTER_EVENT,name.as_mut_ptr(),false,&mut error);
            if error.kind!= -1 {
                if !crate::value::window::eval_retired::reovim_buffer_messages_ui() { h.message_character(10); }
                *w.message_scroll()=1;h.cmdline_prompt_text(error.message,crate::options::COMMAND_ERROR_HIGHLIGHT,true);h.command_clear_error(&mut error);reovim_redrawcmd(h);
            }
            error=crate::decoration::ApiError{kind:-1,message:ptr::null_mut()};
        }
        h.cmdline_mode_changed();h.cmdline_history_initialize();*state_field::<i32>(h,state,13)=h.cmdline_history_length();*state_field::<i32>(h,state,15)=h.cmdline_history_type(first);h.cmdline_digraph(-1);
        if *h.command_did_error()!=0 { reovim_redrawcmd(h); }
        if !*h.cmdline_silent() && !*h.exmode_active() {
            let mut found=false;let mut window = *w.first_win();
            while !window.is_null() {
                if **(&raw const crate::startup::globals_retired::p_stl).cast::<*mut u8>()!=0 || *load::<*const u8>(window,crate::value::window::WIN_STATUSLINE)!=0 || **h.winbar_global()!=0 || *load::<*const u8>(window,crate::options::WINDOW_WINBAR)!=0 { *field::<bool>(window,crate::value::window::WIN_REDR_STATUS)=true;found=true; }
                window=load(window,crate::value::window::WIN_NEXT);
            }
            if **h.cmdline_tabline()!=0 { *h.tabline_redraw()=true;found=true; }
            if crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_custom_title_later() { found=true; }
            if found { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_statuslines(); }
        }
        *h.command_did_error()=0;*h.completion_interrupt()=false;crate::completion::ex_getln_retired::c_reovim_cmdline_state_enter(state);
        if !state_load::<bool>(h,state,24) { crate::completion::ex_getln_retired::c_reovim_cmdline_leave_pre(state_load(h,state,3),state_load(h,state,7)); }
        if h.command_has_event(crate::options::CMDLINE_LEAVE_EVENT) { command_prompt_event(h,state,crate::options::CMDLINE_LEAVE_EVENT,name.as_mut_ptr(),true,&mut error); }
        *h.cmdline_rtl().cast_mut()=false;
        if reovim_cmdline_pum_active(h) { reovim_cmdline_pum_remove(false,h); } else { h.cmdline_popup_check_clear(); }
        reovim_wildmenu_cleanup(crate::completion::ex_getln_retired::c_reovim_cmdline_current(),h);*state_field::<bool>(h,state,20)=false;*state_field::<i32>(h,state,21)=0;
        reovim_ExpandCleanup(xp,h);*command_field::<*mut c_void>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),10)=ptr::null_mut();
        let original=crate::completion::retired::reovim_completion_original_slot();crate::allocation::xfree((*original).cast());*original=ptr::null_mut();
        reovim_finish_incsearch_highlighting(state_load(h,state,18),state_field(h,state,8),false,h);
        let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
        if !command_load::<*mut u8>(h,line,0).is_null() {
            let history=state_load::<i32>(h,state,15);let length=command_load::<i32>(h,line,2);
            if history!=constants[0] && length!=0 && first!=0 && (state_load::<bool>(h,state,4) || history==constants[1]) {
                h.cmdline_history_add(history,command_load(h,line,0),length as usize,true,if history==constants[1] { first } else { 0 });
                if first==b':' as i32 { crate::allocation::xfree((*h.cmdline_last_command()).cast());*h.cmdline_last_command()=command_copy_bounded(h,command_load(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),0),command_load::<i32>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),2) as usize); }
            }
            if state_load::<bool>(h,state,18) { reovim_abandon_cmdline(h); }
        }
        h.cmdline_message_check();if *w.command_height()==0 && !crate::value::window::eval_retired::reovim_buffer_messages_ui() { crate::upcalls_l6_screen::reovim_upcall_l6s_set_must_redraw(10); }
        *w.message_scroll()=state_load(h,state,26);*h.command_redirect_off()=false;
        if error.kind!= -1 {
            if !crate::value::window::eval_retired::reovim_buffer_messages_ui() { h.message_character(10); }
            crate::options::retired::error_message(error.message);*h.command_did_error()=0;h.command_clear_error(&mut error);
        }
        if state_load::<bool>(h,state,4) && error.kind== -1 { *w.message_wait_return().cast_mut()=false; }
        let preview_option=state_load::<*mut u8>(h,state,28);
        crate::options::reovim_set_option_direct(crate::options::CMDPREVIEW_OPTION_INDEX,crate::options::OptionValue{kind:2,data:crate::options::OptionData{string:crate::options::OptionString{data:preview_option,size:bytes(preview_option).len()}}},0,crate::options::CMDLINE_NO_SCRIPT_ID,h);
        *h.state().cast_mut()=state_load(h,state,27);
        if *h.preview_active()!=previous_preview { *h.preview_active().cast_mut()=previous_preview;h.all_redraw(35); }
        h.cmdline_mode_changed();h.set_mouse();h.cmdline_text_end();
    }
    crate::allocation::xfree(state_load::<*mut u8>(h,state,28).cast());
    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();let colored=command_field::<c_void>(h,line,17);
    crate::allocation::xfree(load::<*mut u8>(colored,crate::options::CMDLINE_COLOR_CACHE_TEXT).cast());crate::allocation::xfree((*field::<PreviewVector>(colored,crate::options::CMDLINE_COLORED_VECTOR)).items.cast());
    let result=command_load::<*mut u8>(h,line,0);
    if crate::options::retired::cmdline_external_ui() { if *h.exmode_active() && !result.is_null() { reovim_ui_ext_cmdline_block_append(0,result,h); }h.cmdline_ui_hide(state_load(h,state,18)); }
    if !*h.cmdline_silent() { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_custom_title_later();crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_all(); }
    *level-=1;
    let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();if restore { ptr::copy_nonoverlapping(saved.cast::<u8>(),line.cast::<u8>(),crate::options::CMDLINE_STRUCTURE_SIZE); } else { *command_field::<*mut u8>(h,line,0)=ptr::null_mut(); }
    crate::allocation::xfree(state_load::<*mut u8>(h,state,1).cast());
    result
});

// Shared reset is support code; it is not another original port.
unsafe fn command_window_reset(h: &OptionHost, clear_buffer: bool) {
    // SAFETY: Native completion pointers and offsets are valid for the active editor state.
    unsafe {
        *h.cmdline_window_type().cast_mut() = 0;
        *h.cmdline_window_level().cast_mut() = 0;
        *(*h.windows()).command_win() = ptr::null_mut();
        *(*h.windows()).cmdwin_old_win() = ptr::null_mut();
        if clear_buffer {
            *(*h.windows()).cmdwin_buffer() = ptr::null_mut();
        }
    }
}

internal!(reovim_open_cmdwin, () -> i32, h, {
    use crate::value::window::{self,BufferRef};
    use crate::options::{OptionValue,OptionData,OptionString};
    let w=&*h.windows();
    let old_window = *w.current_win();
    let restart = *w.restart_edit();let previous_state = *h.state();
    let previous_exmode = *h.exmode_active();let previous_rtl = *h.cmdline_rtl();
    let keys=core::slice::from_raw_parts(h.cmdline_execute_keys(),23);
    if reovim_text_or_buf_locked(h) || *h.cmdline_window_type()!=0 || *h.cmdline_stars()>0 { h.completion_beep_flush();return keys[0]; }
    let mut old_buffer=core::mem::MaybeUninit::<BufferRef>::uninit();
    crate::value::window::eval_retired::reovim_window_set_buffer_ref(old_buffer.as_mut_ptr().cast(),*w.current_buf());let mut old_buffer=old_buffer.assume_init();
    let mut sizes=core::mem::MaybeUninit::<crate::garray::GArray>::uninit();window::reovim_win_size_save(sizes.as_mut_ptr(),h.windows());let mut sizes=sizes.assume_init();
    h.cmdwin_hide_popup(true);
    let modifiers=crate::completion::ex_getln_retired::c_reovim_cmdpreview_state_layout();*field::<i32>(h.cmdpreview_modifiers(),*modifiers.add(12))=0;*field::<i32>(h.cmdpreview_modifiers(),*modifiers.add(13))|=crate::options::CMDPREVIEW_NO_SWAP;
    if window::reovim_win_split(*h.cmdwin_height() as i32,crate::value::window::SPLIT_BOTTOM,h.windows())==0 {
        h.completion_beep_flush();crate::allocation::xfree(sizes.data.cast());return keys[0];
    }
    if !h.cmdwin_valid_window(old_window) || *w.current_win()==old_window || !window::reovim_bufref_valid(&mut old_buffer,h.windows()) || load::<*mut c_void>(old_window,crate::value::window::WIN_BUFFER)!=old_buffer.buffer {
        h.completion_beep_flush();crate::allocation::xfree(sizes.data.cast());return 3;
    }
    *h.completion_interrupt()=false;
    *h.cmdline_window_type().cast_mut()=reovim_get_cmdline_type(h);*h.cmdline_window_level().cast_mut()=command_load(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),18);
    *w.command_win() = *w.current_win();*w.cmdwin_old_win()=old_window;
    let new_status=window::reovim_buf_open_scratch(0,ptr::null_mut(),h.windows());
    let window_valid=h.cmdwin_valid_window(*w.command_win());
    if new_status==0 || !window_valid || *w.current_win()!= *w.command_win() || !h.cmdwin_valid_window(old_window) || !window::reovim_bufref_valid(&mut old_buffer,h.windows()) || load::<*mut c_void>(old_window,crate::value::window::WIN_BUFFER)!=old_buffer.buffer {
        let mut buffer=core::mem::MaybeUninit::<BufferRef>::uninit();
        if new_status==1 { crate::value::window::eval_retired::reovim_window_set_buffer_ref(buffer.as_mut_ptr().cast(),*w.current_buf()); }
        if window_valid && !h.cmdwin_last_window(*w.command_win()) { window::reovim_win_close(*w.command_win(),true,false,h.windows()); }
        if new_status==1 {
            let mut buffer=buffer.assume_init();
            if window::reovim_bufref_valid(&mut buffer,h.windows()) && buffer.buffer!= *w.current_buf() { window::reovim_close_buffer(ptr::null_mut(),buffer.buffer,crate::value::window::WIPE_ACTION,false,false,h.windows()); }
        }
        command_window_reset(h,false);h.completion_beep_flush();crate::allocation::xfree(sizes.data.cast());return 3;
    }
    *w.cmdwin_buffer() = *w.current_buf();
    let constants=core::slice::from_raw_parts(h.cmdwin_constants(),8);
    crate::options::reovim_set_option_value_give_err(constants[0],OptionValue{kind:2,data:OptionData{string:OptionString{data:c"wipe".as_ptr().cast_mut().cast(),size:4}}},2,h);
    *field::<i32>(*w.current_buf(),crate::options::BUFFER_MODIFIABLE)=1;*field::<i32>(*w.current_win(),crate::options::CMDPREVIEW_FOLD_ENABLED)=0;
    *field::<i32>(*w.current_win(),crate::options::RIGHTLEFT_WINDOW)=i32::from(*h.cmdline_rtl());*h.cmdline_rtl().cast_mut()=false;
    *field::<i32>(*w.current_buf(),crate::options::BUFFER_READ_LOCK)+=1;*w.message_wait_return().cast_mut()=false;
    let history=h.cmdline_history_type(*h.cmdline_window_type());
    if history==constants[2] || history==constants[3] {
        if *h.wild_character()==9 {
            h.cmdwin_add_mapping(c"<Tab>".as_ptr().cast(),c"<C-X><C-V>".as_ptr().cast(),constants[6],true);
            h.cmdwin_add_mapping(c"<Tab>".as_ptr().cast(),c"a<C-X><C-V>".as_ptr().cast(),constants[7],true);
        }
        crate::options::reovim_set_option_value_give_err(constants[1],OptionValue{kind:2,data:OptionData{string:OptionString{data:c"vim".as_ptr().cast_mut().cast(),size:3}}},2,h);
    }
    *field::<i32>(*w.current_buf(),crate::options::BUFFER_READ_LOCK)-=1;*field::<i64>(*w.current_buf(),crate::options::CMDPREVIEW_TEXTWIDTH)=0;
    h.cmdline_history_initialize();
    if h.cmdline_history_length()>0 && history!= *h.cmdline_enter_constants() {
        let mut index = *h.cmdline_history_index(history);
        if index>=0 {
            let mut line=0;
            loop {
                index+=1;if index==h.cmdline_history_length() { index=0; }
                let text=load::<*mut u8>(command_history_entry(h,history,index),*h.cmdline_history_layout().add(1));
                if !text.is_null() { h.cmdwin_append_line(line,text,0,false);line+=1; }
                if index== *h.cmdline_history_index(history) { break; }
            }
        }
    }
    h.cmdwin_replace_line(load::<i32>(*w.current_buf(),crate::value::window::BUF_LINES),command_load(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),0),true);
    *field::<i32>(*w.current_win(),w.win_cursor())=load(*w.current_buf(),crate::value::window::BUF_LINES);
    *field::<i32>(*w.current_win(),w.win_cursor()+4)=command_load(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),3);
    crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_line_abv_curs();crate::upcalls_l5_cursor::reovim_upcall_l5c_invalidate_botline_win(*w.current_win());h.cmdline_ui_hide(false);crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(*w.current_win(), 35);
    *h.exmode_active().cast_mut()=false;*h.state().cast_mut()=constants[7];h.set_mouse();crate::upcalls_l5_input::reovim_upcall_l5i_nm_clear_showcmd();
    *w.cmdwin_result()=0;crate::completion::ex_getln_retired::c_reovim_cmdwin_trigger_event(*h.cmdline_window_type(),true);
    if *w.restart_edit()!=0 { h.stuff_character(keys[1]); }
    let disabled = *w.redrawing_disabled();*w.redrawing_disabled()=0;let batch=h.cmdwin_save_batch();
    h.cmdwin_normal_enter(true,false);*w.redrawing_disabled()=disabled;h.cmdwin_restore_batch(batch);
    let typed = *h.key_typed();crate::completion::ex_getln_retired::c_reovim_cmdwin_trigger_event(*h.cmdline_window_type(),false);*h.key_typed().cast_mut()=typed;
    command_window_reset(h,true);*h.exmode_active().cast_mut()=previous_exmode;
    if !h.cmdwin_valid_window(old_window) || !window::reovim_bufref_valid(&mut old_buffer,h.windows()) || load::<*mut c_void>(old_window,crate::value::window::WIN_BUFFER)!=old_buffer.buffer {
        *w.cmdwin_result()=3;crate::options::retired::error_message(crate::options::retired::translate(h.cmdwin_changed_error()));
    } else {
        if crate::options::retired::aborting() && *w.cmdwin_result()!=keys[0] { *w.cmdwin_result()=3; }
        reovim_dealloc_cmdbuff(h);
        if *w.cmdwin_result()==constants[4] || *w.cmdwin_result()==constants[5] {
            let command=if *w.cmdwin_result()==constants[5] { c"qa" } else { c"qa!" };
            let length=command.to_bytes().len();
            if history==constants[2] {
                let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();*command_field::<*mut u8>(h,line,0)=command_copy_bounded(h,command.as_ptr().cast(),length);*command_field::<i32>(h,line,2)=length as i32;*command_field::<i32>(h,line,1)=length as i32+1;*w.cmdwin_result()=13;
            } else { h.stuff_character(b':' as i32);h.cmdline_stuff_read_buffer(command.as_ptr().cast());h.stuff_character(13); }
        } else if *w.cmdwin_result()==3 { *command_field::<*mut u8>(h,crate::completion::ex_getln_retired::c_reovim_cmdline_current(),0)=ptr::null_mut(); }
        else {
            let cursor=load::<crate::value::mbyte::Position>(*w.current_win(),w.win_cursor());
            let length=crate::value::window::eval_retired::reovim_buffer_get_line_len(*w.current_buf(),cursor.line);
            let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();*command_field::<i32>(h,line,2)=length;*command_field::<i32>(h,line,1)=length+1;
            *command_field::<*mut u8>(h,line,0)=command_copy_bounded(h,crate::value::window::eval_retired::reovim_buffer_get_line(*w.current_buf(),cursor.line),length as usize);
        }
        let line=crate::completion::ex_getln_retired::c_reovim_cmdline_current();
        if command_load::<*mut u8>(h,line,0).is_null() {
            *command_field::<*mut u8>(h,line,0)=command_copy_bounded(h,c"".as_ptr().cast(),0);*command_field::<i32>(h,line,2)=0;*command_field::<i32>(h,line,1)=1;*command_field::<i32>(h,line,3)=0;*w.cmdwin_result()=3;
        } else {
            let position=load::<crate::value::mbyte::Position>(*w.current_win(),w.win_cursor()).col;
            let length=command_load::<i32>(h,line,2);*command_field::<i32>(h,line,3)=if position==length-1 || position>length { length } else { position };
            if *w.cmdwin_result()==keys[0] { *command_field::<i32>(h,line,4)=reovim_cmd_screencol(command_load(h,line,3),h);reovim_redrawcmd(h); }
        }
        *field::<i64>(*w.current_win(),crate::value::window::WIN_CONCEAL)=0;
        let window = *w.current_win();let mut buffer=core::mem::MaybeUninit::<BufferRef>::uninit();crate::value::window::eval_retired::reovim_window_set_buffer_ref(buffer.as_mut_ptr().cast(),*w.current_buf());let mut buffer=buffer.assume_init();
        *w.skip_cursor_fix().cast_mut()=true;window::reovim_win_goto(old_window,h.windows());
        if h.cmdwin_valid_window(window) && window!= *w.current_win() { window::reovim_win_close(window,true,false,h.windows()); }
        if window::reovim_bufref_valid(&mut buffer,h.windows()) && buffer.buffer!= *w.current_buf() { window::reovim_close_buffer(ptr::null_mut(),buffer.buffer,crate::value::window::WIPE_ACTION,false,false,h.windows()); }
        window::reovim_win_size_restore(&mut sizes,h.windows());*w.skip_cursor_fix().cast_mut()=false;
    }
    crate::allocation::xfree(sizes.data.cast());*w.restart_edit()=restart;*h.cmdline_rtl().cast_mut()=previous_rtl;
    *h.state().cast_mut()=previous_state;h.cmdline_mode_changed();h.set_mouse();crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
    *w.cmdwin_result()
});

pub mod boundary;

pub mod user;

pub mod modifiers;

pub mod attributes;

pub mod expansion;

pub mod registry;

pub mod user_context;

pub mod definition;

pub mod execution;

pub mod metadata;

pub mod listing;
