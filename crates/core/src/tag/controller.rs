//! Tag stack, cached matches, selection and retries share one Rust controller.
use super::{Pointers, jump::JumpHost, stack::Entry};
use crate::value::{
    marks::{Mark, MarkHost, View},
    mbyte::Position,
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
#[repr(C)]
pub struct Cache {
    pub count: i32,
    pub maximum: i32,
    pub matches: *mut *mut u8,
    pub flags: i32,
}
static mut CACHE: Cache = Cache {
    count: 0,
    maximum: 0,
    matches: ptr::null_mut(),
    flags: 0,
};
pub(super) unsafe fn free_cache(options: *const crate::options::OptionHost) {
    unsafe {
        ((*options).free_wild)(CACHE.count, CACHE.matches);
        CACHE.count = 0;
    }
}
#[repr(C)]
pub struct ControllerHost {
    pub jump: *const JumpHost,
    pub marks: *const MarkHost,
    pub cache: *mut Cache,
    pub stack_enabled: *const i32,
    pub view_flag: u32,
    pub getfile_mark: i32,
    pub swap_variable: i32,
    pub warning_highlight: i32,
    pub exit_free: bool,
    pub errors: [*const u8; 8],
}
unsafe extern "C" {
    fn strcmp(a: *const u8, b: *const u8) -> i32;
    fn snprintf(out: *mut u8, size: usize, format: *const u8, ...) -> i32;
}
#[inline]
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
unsafe fn error(h: &ControllerHost, id: usize) {
    unsafe {
        let d = &*(*h.jump).display;
        crate::message::reovim_emsg(
            super::display::translate(d, h.errors[id]),
            (*d.results).message,
        );
    }
}
unsafe fn formatted(m: *const crate::message::Host, code: i32, name: *const u8) {
    unsafe {
        let arg = if name.is_null() {
            c"[NULL]".as_ptr().cast()
        } else {
            name
        };
        if code == 0 || code == 1 {
            if crate::message::reovim_emsg_not_now(m) != 0 {
                return;
            }
            let raw = if code == 0 {
                c"E426: Tag not found: %s".as_ptr().cast()
            } else {
                c"E429: File \"%s\" does not exist".as_ptr().cast()
            };
            let fmt = ((*(*m).prompt_input).translate)(raw);
            snprintf((*m).error_buffer, (*m).io_capacity, fmt, arg);
            crate::message::reovim_semsg(m);
        } else {
            let fmt =
                ((*(*m).prompt_input).translate)(c"File \"%s\" does not exist".as_ptr().cast());
            snprintf((*m).io_buffer, (*m).io_capacity, fmt, arg);
            crate::message::reovim_smsg(0, m);
        }
    }
}
unsafe fn count_message(
    d: &super::display::DisplayHost,
    m: *const crate::message::Host,
    current: i32,
    count: i32,
    more: bool,
    ic: bool,
) {
    unsafe {
        let cap = (*m).io_capacity;
        let fmt = super::display::translate(d, c"tag %d of %d%s".as_ptr().cast());
        let suffix = if more {
            super::display::translate(d, c" or more".as_ptr().cast())
        } else {
            c"".as_ptr().cast()
        };
        snprintf(d.io, cap, fmt, current, count, suffix);
        if ic {
            crate::text::reovim_text_strlcat(
                d.io,
                super::display::translate(d, c"  Using tag with different case!".as_ptr().cast()),
                cap,
            );
        }
    }
}
unsafe fn swap_message(
    d: &super::display::DisplayHost,
    m: *const crate::message::Host,
    name: *const u8,
) -> usize {
    unsafe {
        let cap = (*m).io_capacity;
        if cap == 0 {
            return 0;
        }
        let arg = if name.is_null() {
            c"[NULL]".as_ptr().cast()
        } else {
            name
        };
        let n = snprintf(d.io, cap, c":ta %s\r".as_ptr().cast(), arg);
        if n < 0 {
            *d.io = 0;
            0
        } else {
            (n as usize).min(cap - 1)
        }
    }
}
unsafe fn duplicate(h: &ControllerHost, text: *const u8) -> *mut u8 {
    unsafe {
        let d = &*(*h.jump).display;
        let v = &*(*(*d.stack).function).values;
        let n = crate::text::length(text) + 1;
        let p = (v.malloc)(n).cast();
        ptr::copy_nonoverlapping(text, p, n);
        p
    }
}
unsafe fn run(
    h: &ControllerHost,
    tag: *mut u8,
    mut kind: i32,
    count: i32,
    force: i32,
    verbose: bool,
    frame: *mut c_void,
) {
    unsafe {
        let j = &*h.jump;
        let d = &*j.display;
        let sh = &*d.stack;
        let f = &*sh.function;
        let w = &*j.windows;
        let message = (*d.results).message;
        let options = (*message).options;
        let files = (*(*(*d.results).search).collect).files;
        let th = &*(*files).tag;
        let values = &*f.values;
        let cache = if h.cache.is_null() {
            &raw mut CACHE
        } else {
            h.cache
        };
        let entries = field::<Entry>(*w.current_win, f.window_stack);
        let mut index = *field::<i32>(*w.current_win, f.window_index);
        let mut length = *field::<i32>(*w.current_win, f.window_length);
        let mut current = 0;
        let mut number = *field::<i32>(*w.current_buf, d.buffer_number);
        let old_index = index;
        let mut previous_index = index;
        let mut new_tag = false;
        let mut no_regexp = false;
        let mut error_match = 0;
        let mut save_position = false;
        let mut saved = MaybeUninit::<Mark>::uninit();
        let saved = saved.as_mut_ptr();
        let mut skip_message = false;
        let mut filename = *field::<*mut u8>(
            *w.current_buf,
            (*(*(*d.results).search).enumerate).buffer_filename,
        );
        let mut use_function = true;
        let mut owned: *mut u8 = ptr::null_mut();
        if h.exit_free && kind == 99 {
            ((*options).free_wild)((*cache).count, (*cache).matches);
            (*cache).count = 0;
            return;
        }
        if *sh.active {
            error(h, 0);
            return;
        }
        if *w.postponed_split == 0
            && !crate::value::window::reovim_check_can_set_curbuf_forceit(force, j.windows)
        {
            return;
        }
        if kind == 8 {
            kind = 1;
            no_regexp = true;
            use_function = false;
        }
        let previous_count = (*cache).count;
        if *j.nofile != (*options).empty {
            (values.free)((*j.nofile).cast());
        }
        *j.nofile = ptr::null_mut();
        (*saved).position = Position {
            line: 0,
            col: 0,
            extra: 0,
        };
        (*saved).number = 0;
        (*saved).view = View {
            top_offset: sh.max_line,
            skipcol: 0,
        };
        assert!(!tag.is_null());
        let use_stack;
        'done: {
            if *h.stack_enabled == 0 && *tag != 0 {
                use_stack = false;
                new_tag = true;
                if *w.tag_preview != 0 {
                    super::stack::reovim_tag_stack_free(d.preview.cast_mut(), d.stack);
                    (*d.preview.cast_mut()).name = duplicate(h, tag);
                }
            } else {
                use_stack = *w.tag_preview == 0;
                if *tag != 0 && matches!(kind, 1 | 7 | 9 | 11) {
                    if *w.tag_preview != 0 {
                        let p = d.preview.cast_mut();
                        if !(*p).name.is_null() && strcmp((*p).name, tag) == 0 {
                            current = (*p).current;
                            number = (*p).number;
                        } else {
                            super::stack::reovim_tag_stack_free(p, d.stack);
                            (*p).name = duplicate(h, tag);
                        }
                    } else {
                        while index < length {
                            length -= 1;
                            super::stack::reovim_tag_stack_free(
                                entries.add(length as usize),
                                d.stack,
                            );
                        }
                        length += 1;
                        if length > sh.capacity {
                            length = sh.capacity;
                            super::stack::reovim_tag_stack_free(entries, d.stack);
                            ptr::copy(entries.add(1), entries, (length - 1) as usize);
                            index -= 1;
                            (*entries.add(index as usize)).user = ptr::null_mut();
                        }
                        // Inactive slots can alias live user data after stack compaction.
                        // Appending transfers no ownership of that alias.
                        (*entries.add(index as usize)).user = ptr::null_mut();
                        (*entries.add(index as usize)).name = duplicate(h, tag);
                        *field::<i32>(*w.current_win, f.window_length) = length;
                        save_position = true;
                    }
                    new_tag = true;
                } else {
                    if if *w.tag_preview != 0 {
                        (*d.preview).name.is_null()
                    } else {
                        length == 0
                    } {
                        error(h, 1);
                        break 'done;
                    }
                    if kind == 2 {
                        let typed = *(*j.search).key_typed;
                        index = index.wrapping_sub(count);
                        if index < 0 {
                            error(h, 2);
                            if index.wrapping_add(count) == 0 {
                                index = 0;
                                break 'done;
                            }
                            index = 0;
                        } else if index >= length {
                            error(h, 3);
                            break 'done;
                        }
                        ptr::copy_nonoverlapping(
                            &raw const (*entries.add(index as usize)).mark,
                            saved,
                            1,
                        );
                        if (*saved).number != *field::<i32>(*w.current_buf, d.buffer_number) {
                            if crate::value::window::reovim_buflist_getfile(
                                (*saved).number,
                                (*saved).position.line,
                                h.getfile_mark,
                                force,
                                j.windows,
                            ) == 0
                            {
                                index = old_index;
                                break 'done;
                            }
                            (*field::<Position>(*w.current_win, f.window_cursor)).line =
                                (*saved).position.line;
                        } else {
                            crate::value::marks::reovim_setpcmark(h.marks);
                            (*field::<Position>(*w.current_win, f.window_cursor)).line =
                                (*saved).position.line;
                        }
                        (*field::<Position>(*w.current_win, f.window_cursor)).col =
                            (*saved).position.col;
                        *field::<bool>(*w.current_win, w.win_set_curswant) = true;
                        if *(*h.marks).jump_flags & h.view_flag != 0 {
                            crate::value::marks::reovim_mark_view_restore(saved, h.marks);
                        }
                        crate::cursor::reovim_check_cursor(*w.current_win, f.cursor);
                        if *(*j.search).fold_flags & j.fold_tag != 0 && typed {
                            crate::fold::reovim_fold_open_cursor(j.folds);
                        }
                        ((*options).free_wild)((*cache).count, (*cache).matches);
                        (*cache).count = 0;
                        super::files::reovim_tag_free_match(files);
                        break 'done;
                    }
                    if matches!(kind, 1 | 11) {
                        if *w.tag_preview != 0 {
                            current = (*d.preview).current;
                            number = (*d.preview).number;
                        } else {
                            save_position = true;
                            index = index.wrapping_add(count.wrapping_sub(1));
                            if index >= length {
                                index = length - 1;
                                error(h, 3);
                                save_position = false;
                            } else if index < 0 {
                                error(h, 2);
                                index = 0;
                                break 'done;
                            }
                            current = (*entries.add(index as usize)).current;
                            number = (*entries.add(index as usize)).number;
                        }
                        new_tag = true;
                    } else {
                        previous_index = index;
                        if *w.tag_preview != 0 {
                            current = (*d.preview).current;
                            number = (*d.preview).number;
                        } else {
                            index = (index - 1).max(0);
                            current = (*entries.add(index as usize)).current;
                            number = (*entries.add(index as usize)).number;
                        }
                        match kind {
                            5 => current = count.wrapping_sub(1),
                            7 | 9 | 6 => current = i32::MAX - 1,
                            3 => current = current.wrapping_add(count),
                            4 => current = current.wrapping_sub(count),
                            _ => (),
                        }
                        if current == i32::MAX {
                            current = i32::MAX - 1;
                        } else if current < 0 {
                            error(h, 4);
                            skip_message = true;
                            current = 0;
                            number = *field::<i32>(*w.current_buf, d.buffer_number);
                        }
                    }
                }
                if *w.tag_preview != 0 {
                    if !matches!(kind, 7 | 9) {
                        (*d.preview.cast_mut()).current = current;
                        (*d.preview.cast_mut()).number = number;
                    }
                } else {
                    let e = entries.add(index as usize);
                    ptr::copy_nonoverlapping(&raw const (*e).mark, saved, 1);
                    if save_position {
                        (*e).mark.position = *field::<Position>(*w.current_win, f.window_cursor);
                        (*e).mark.number = *field::<i32>(*w.current_buf, d.buffer_number);
                        (*e).mark.view = View {
                            top_offset: (*e).mark.position.line
                                - *field::<i32>(*w.current_win, w.win_topline),
                            skipcol: *field::<i32>(*w.current_win, w.win_skipcol),
                        };
                    }
                    *field::<i32>(*w.current_win, f.window_index) = index;
                    if !matches!(kind, 7 | 9) {
                        let e = field::<Entry>(*w.current_win, f.window_stack).add(index as usize);
                        (*e).current = current;
                        (*e).number = number;
                    }
                }
            }
            if number != *field::<i32>(*w.current_buf, d.buffer_number) {
                let b = crate::value::window::reovim_buflist_findnr(number, j.windows);
                if !b.is_null() {
                    filename =
                        *field::<*mut u8>(b, (*(*(*d.results).search).enumerate).buffer_filename);
                }
            }
            loop {
                let mut name;
                if use_stack {
                    name = duplicate(h, (*entries.add(index as usize)).name);
                    (values.free)(owned.cast());
                    owned = name;
                } else if *w.tag_preview != 0 {
                    name = (*d.preview).name;
                } else {
                    name = tag;
                }
                let other =
                    (*(*files).match_name).is_null() || strcmp(*(*files).match_name, name) != 0;
                if new_tag || (current >= (*cache).count && (*cache).maximum != i32::MAX) || other {
                    if other {
                        (values.free)((*(*files).match_name).cast());
                        *(*files).match_name = duplicate(h, name);
                    }
                    if matches!(kind, 7 | 9 | 11) {
                        current = i32::MAX - 1;
                    }
                    (*cache).maximum = if kind == 1 {
                        i32::MAX
                    } else {
                        current.wrapping_add(1)
                    };
                    (*cache).flags = if !no_regexp && *name == b'/' {
                        name = name.add(1);
                        4
                    } else {
                        8
                    };
                    (*cache).flags |= if verbose { 32 } else { 0 };
                    (*cache).flags |= if !use_function { 256 } else { 0 };
                    let mut new_count = MaybeUninit::<i32>::uninit();
                    let mut new_matches = MaybeUninit::<*mut *mut u8>::uninit();
                    let found = super::search::reovim_tag_find(
                        name,
                        new_count.as_mut_ptr(),
                        new_matches.as_mut_ptr(),
                        (*cache).flags,
                        (*cache).maximum,
                        filename,
                        frame,
                        (*d.results).search,
                    );
                    let new_count = new_count.assume_init();
                    let new_matches = new_matches.assume_init();
                    if found == 1 && new_count < (*cache).maximum {
                        (*cache).maximum = i32::MAX;
                    }
                    if entries != field::<Entry>(*w.current_win, f.window_stack) {
                        error(h, 5);
                        ((*options).free_wild)(new_count, new_matches);
                        break;
                    }
                    if !new_tag && !other {
                        let mut idx = 0;
                        for a in 0..(*cache).count {
                            let old = *(*cache).matches.add(a as usize);
                            // Packed records contain a flag, NUL-terminated tag-file name,
                            // then the complete tag line. Reordering compares that entire line.
                            let old = old.add(crate::text::length(old.add(1)) + 2);
                            for b in idx..new_count {
                                let new = *new_matches.add(b as usize);
                                let new = new.add(crate::text::length(new.add(1)) + 2);
                                if strcmp(old, new) == 0 {
                                    let p = *new_matches.add(b as usize);
                                    ptr::copy(
                                        new_matches.add(idx as usize),
                                        new_matches.add((idx + 1) as usize),
                                        (b - idx) as usize,
                                    );
                                    *new_matches.add(idx as usize) = p;
                                    idx += 1;
                                    break;
                                }
                            }
                        }
                    }
                    ((*options).free_wild)((*cache).count, (*cache).matches);
                    (*cache).count = new_count;
                    (*cache).matches = new_matches;
                }
                if (*cache).count <= 0 {
                    if verbose {
                        formatted(message, 0, name);
                    }
                    *w.tag_preview = 0;
                } else {
                    let mut choose = false;
                    if kind == 1 && *tag != 0 {
                        current = if count > 0 { count - 1 } else { 0 };
                    } else if kind == 7 || (kind == 9 && (*cache).count > 1) {
                        super::display::reovim_tag_print_matches(
                            new_tag,
                            use_stack,
                            (*cache).count,
                            (*cache).matches,
                            frame,
                            j.display,
                        );
                        choose = true;
                    } else if kind == 11 {
                        if super::display::reovim_tag_location_list(
                            tag,
                            (*cache).count,
                            (*cache).matches,
                            frame,
                            j.display,
                        ) == 0
                        {
                            break 'done;
                        }
                        current = 0;
                    }
                    if choose {
                        let n = crate::input::prompt::reovim_prompt_for_input(
                            ptr::null_mut(),
                            0,
                            false,
                            ptr::null_mut(),
                            (*message).prompt_input,
                        );
                        if n <= 0 || n > (*cache).count || *(*message).interrupt {
                            if use_stack {
                                ptr::copy_nonoverlapping(
                                    saved,
                                    &raw mut (*entries.add(index as usize)).mark,
                                    1,
                                );
                                index = previous_index;
                            }
                            break;
                        }
                        current = n - 1;
                    }
                    if current >= (*cache).count {
                        if matches!(kind, 3 | 5) && (*j.nofile).is_null() {
                            error(h, if (*cache).count == 1 { 6 } else { 7 });
                            skip_message = true;
                        }
                        current = (*cache).count - 1;
                    }
                    if use_stack {
                        let e = entries.add(index as usize);
                        (*e).current = current;
                        (*e).number = number;
                        let mut t = MaybeUninit::<Pointers>::uninit();
                        let t = t.as_mut_ptr();
                        if use_function
                            && super::parse_match(th, *(*cache).matches.add(current as usize), t)
                                == 1
                            && !(*t).user_data.is_null()
                        {
                            (values.free)((*e).user.cast());
                            (*e).user = ptr::null_mut();
                            let n = (*t).user_data_end.offset_from((*t).user_data) as usize;
                            let p = (values.malloc)(n + 1).cast::<u8>();
                            ptr::copy_nonoverlapping((*t).user_data, p, n);
                            *p.add(n) = 0;
                            (*e).user = p;
                        }
                        index += 1;
                    } else if *w.tag_preview != 0 {
                        (*d.preview.cast_mut()).current = current;
                        (*d.preview.cast_mut()).number = number;
                    }
                    if !(*j.nofile).is_null() && error_match != current {
                        formatted(message, 2, *j.nofile);
                    }
                    let ic = *(*(*cache).matches.add(current as usize)) & 4 != 0;
                    if !matches!(kind, 1 | 7 | 9) && ((*cache).count > 1 || ic) && !skip_message {
                        count_message(
                            d,
                            message,
                            current + 1,
                            (*cache).count,
                            (*cache).maximum != i32::MAX,
                            ic,
                        );
                        if ((*cache).count > previous_count || new_tag) && (*cache).count > 1 {
                            crate::message::reovim_msg(
                                d.io,
                                if ic { h.warning_highlight } else { 0 },
                                message,
                            );
                            *(*message).scroll = 1;
                        } else {
                            crate::message::reovim_give_warning(d.io, ic, true, message);
                        }
                        if ic && *(*message).scrolled == 0 && *(*message).silent == 0 {
                            crate::message::reovim_msg_delay(1007, true, message);
                        }
                    }
                    let n = swap_message(d, message, name);
                    crate::value::expression::evaluator::reovim_set_vim_var_string(
                        f.evaluator,
                        h.swap_variable,
                        d.io,
                        n as isize,
                    );
                    let status = super::jump::reovim_tag_jump(
                        *(*cache).matches.add(current as usize),
                        force,
                        true,
                        frame,
                        h.jump,
                    );
                    crate::value::expression::evaluator::reovim_set_vim_var_string(
                        f.evaluator,
                        h.swap_variable,
                        ptr::null(),
                        -1,
                    );
                    if status == 99 {
                        if (kind == 4 && current > 0)
                            || (matches!(kind, 1 | 3 | 5)
                                && ((*cache).maximum != i32::MAX || current < (*cache).count - 1))
                        {
                            error_match = current;
                            if use_stack {
                                index -= 1;
                            }
                            if kind == 4 {
                                current -= 1;
                            } else {
                                kind = 3;
                                current += 1;
                            }
                            continue;
                        }
                        formatted(message, 1, *j.nofile);
                    } else if use_stack && index > *field::<i32>(*w.current_win, f.window_length) {
                        index = *field::<i32>(*w.current_win, f.window_index);
                    }
                }
                break;
            }
        }
        if use_stack && index <= *field::<i32>(*w.current_win, f.window_length) {
            *field::<i32>(*w.current_win, f.window_index) = index;
        }
        *w.postponed_split = 0;
        *w.tag_preview = 0;
        (values.free)(owned.cast());
    }
}
/// # Safety
/// The single editor thread owns cache/stack records;recursive callbacks retain the Native live-state contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_tag_control(
    tag: *mut u8,
    kind: i32,
    count: i32,
    force: i32,
    verbose: bool,
    frame: *mut c_void,
    host: *const ControllerHost,
) {
    unsafe { run(&*host, tag, kind, count, force, verbose, frame) }
}
crate::foundations::layout!(
    reovim_tag_controller_layout,
    Cache {
        count,
        maximum,
        matches,
        flags
    },
    ControllerHost {
        jump,
        marks,
        cache,
        stack_enabled,
        view_flag,
        getfile_mark,
        swap_variable,
        warning_highlight,
        exit_free,
        errors
    }
);
