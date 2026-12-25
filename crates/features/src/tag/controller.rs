//! Tag stack, cached matches, selection and retries share one Rust controller.
use super::Pointers;
use crate::value::abi_types::MarkView as View;
use core::{cell::Cell, ffi::CStr, ptr};
use reovim_base::{
    arena::WindowId,
    tag_stack::{Tag, TagSlot},
    typed_refs::win,
};
use std::ffi::CString;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Cache {
    pub count: i32,
    pub maximum: i32,
    pub matches: *mut *mut u8,
    pub flags: i32,
}

impl Cache {
    const fn empty() -> Self {
        Self {
            count: 0,
            maximum: 0,
            matches: ptr::null_mut(),
            flags: 0,
        }
    }
}

std::thread_local! {
    static TAG_CACHE: Cell<Cache> = const { Cell::new(Cache::empty()) };
}

#[inline]
fn cache_ptr() -> *mut Cache {
    TAG_CACHE.with(Cell::as_ptr)
}

pub(super) fn free_cache() {
    // SAFETY: `cache_ptr()` points to the thread-local tag match cache.
    unsafe {
        let cache = cache_ptr();
        crate::paths::retired::entry_free_wild((*cache).count, (*cache).matches);
        (*cache).count = 0;
    }
}
const VIEW_FLAG: u32 = 2;
const GETFILE_MARK: i32 = 1;
const SWAP_VARIABLE: i32 = 49;
const WARNING_HIGHLIGHT: i32 = 26;
const ERRORS: [&CStr; 8] = [
    c"E986: Cannot modify the tag stack within tagfunc",
    c"E73: Tag stack empty",
    c"E555: At bottom of tag stack",
    c"E556: At top of tag stack",
    c"E425: Cannot go before first matching tag",
    c"E1299: Window unexpectedly closed while searching for tags",
    c"E427: There is only one matching tag",
    c"E428: Cannot go beyond last matching tag",
];
fn error(id: usize) {
    crate::message::emsg_cstr(ERRORS[id]);
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TagLookupMessage {
    NotFound,
    FileMissingError,
    FileMissingNotice,
}

fn format_tag_lookup_message(dst: &mut [u8], kind: TagLookupMessage, name: Option<&[u8]>) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let max_len = dst.len() - 1;
    let mut pos = 0usize;
    let mut push = |bytes: &[u8]| {
        let take = bytes.len().min(max_len - pos);
        dst[pos..pos + take].copy_from_slice(&bytes[..take]);
        pos += take;
    };
    let arg = name.unwrap_or(b"[NULL]");
    match kind {
        TagLookupMessage::NotFound => {
            push(b"E426: Tag not found: ");
            push(arg);
        }
        TagLookupMessage::FileMissingError => {
            push(b"E429: File \"");
            push(arg);
            push(b"\" does not exist");
        }
        TagLookupMessage::FileMissingNotice => {
            push(b"File \"");
            push(arg);
            push(b"\" does not exist");
        }
    }
    dst[pos] = 0;
    pos
}

fn formatted(code: i32, name: *const u8) {
    // SAFETY: `name` is null or NUL-terminated and main-thread IO buffer is initialized.
    unsafe {
        let cap = crate::message::host::io_capacity();
        if cap == 0 {
            return;
        }
        let name_bytes =
            (!name.is_null()).then(|| core::ffi::CStr::from_ptr(name.cast()).to_bytes());
        if code == 0 || code == 1 {
            if crate::message::reovim_emsg_not_now() != 0 {
                return;
            }
            let dst = core::slice::from_raw_parts_mut(crate::message::host::error_buffer(), cap);
            let kind = if code == 0 {
                TagLookupMessage::NotFound
            } else {
                TagLookupMessage::FileMissingError
            };
            format_tag_lookup_message(dst, kind, name_bytes);
            crate::message::semsg_bytes(
                core::ffi::CStr::from_bytes_until_nul(dst)
                    .unwrap_or(c"")
                    .to_bytes(),
            );
        } else {
            let dst = core::slice::from_raw_parts_mut(crate::message::host::io_buffer(), cap);
            format_tag_lookup_message(dst, TagLookupMessage::FileMissingNotice, name_bytes);
            crate::message::smsg_bytes(
                0,
                core::ffi::CStr::from_bytes_until_nul(dst)
                    .unwrap_or(c"")
                    .to_bytes(),
            );
        }
    }
}
fn format_tag_count_message(
    dst: &mut [u8],
    current: i32,
    count: i32,
    suffix: &[u8],
    ic_note: Option<&[u8]>,
) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let max_len = dst.len() - 1;
    let mut pos = 0usize;
    let mut push = |bytes: &[u8]| {
        let take = bytes.len().min(max_len - pos);
        dst[pos..pos + take].copy_from_slice(&bytes[..take]);
        pos += take;
    };
    let head = format!("tag {current} of {count}");
    push(head.as_bytes());
    push(suffix);
    if let Some(note) = ic_note {
        push(note);
    }
    dst[pos] = 0;
    pos
}

fn count_message(current: i32, count: i32, more: bool, ic: bool) {
    // SAFETY: Main-thread `IObuff` and message output are initialized.
    unsafe {
        let cap = crate::message::host::io_capacity();
        let io = super::retired::iobuff_ptr();
        if cap == 0 {
            return;
        }
        let dst = core::slice::from_raw_parts_mut(io, cap);
        let suffix_ptr = if more {
            super::display::translate(c" or more".as_ptr().cast())
        } else {
            super::display::translate(c"".as_ptr().cast())
        };
        let suffix = core::ffi::CStr::from_ptr(suffix_ptr.cast()).to_bytes();
        let ic_note = ic.then(|| {
            let ptr =
                super::display::translate(c"  Using tag with different case!".as_ptr().cast());
            core::ffi::CStr::from_ptr(ptr.cast()).to_bytes()
        });
        format_tag_count_message(dst, current, count, suffix, ic_note);
    }
}
fn format_swap_message(dst: &mut [u8], name: Option<&[u8]>) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let arg = name.unwrap_or(b"[NULL]");
    let max_len = dst.len() - 1;
    let mut written = 0usize;
    for part in [b":ta ".as_slice(), arg, b"\r".as_slice()] {
        let take = part.len().min(max_len - written);
        dst[written..written + take].copy_from_slice(&part[..take]);
        written += take;
    }
    dst[written] = 0;
    written
}

fn swap_message(name: Option<&[u8]>) -> usize {
    // SAFETY: `IObuff` and message IO capacity are valid on the editor main thread.
    unsafe {
        let cap = crate::message::host::io_capacity();
        let io = super::retired::iobuff_ptr();
        if cap == 0 {
            return 0;
        }
        let dst = core::slice::from_raw_parts_mut(io, cap);
        format_swap_message(dst, name)
    }
}
/// The numbers of the tag at `index`.
fn slot_at(window: WindowId, index: i32) -> TagSlot {
    let slot = usize::try_from(index)
        .ok()
        .and_then(|index| window.with_tags(|tags| Some(*tags.get(index)?.1)));
    slot.unwrap_or(TagSlot::UNUSED)
}

/// How many tags the current window has, and the place it is at.
fn current_place() -> (i32, i32) {
    super::current_window().map_or((0, 0), |window| {
        window.with_tags(|tags| (tags.len() as i32, tags.index() as i32))
    })
}

/// # Safety
/// The single editor thread owns cache/stack records;recursive callbacks retain the Native live-state contract.
pub(crate) fn reovim_tag_control(
    tag: *mut u8,
    mut kind: i32,
    count: i32,
    force: i32,
    verbose: bool,
) {
    unsafe {
        let cache = cache_ptr();
        let io = super::retired::iobuff_ptr();
        let Some(window) = super::current_window() else {
            return;
        };
        let (mut index, length) = window.with_tags(|tags| (tags.index() as i32, tags.len() as i32));
        let mut current = 0;
        let mut number = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::value::window::host::current_buf(),
        )
        .field(reovim_state::typed_refs::buf::NUMBER);
        let old_index = index;
        let mut previous_index = index;
        let mut new_tag = false;
        let mut no_regexp = false;
        let mut error_match = 0;
        let mut save_position = false;
        let mut saved = TagSlot::UNUSED;
        let mut skip_message = false;
        let mut filename = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::value::window::host::current_buf(),
        )
        .field(reovim_state::typed_refs::buf::FULL_NAME);
        let mut use_function = true;
        if super::retired::tfu_in_use() {
            error(0);
            return;
        }
        if reovim_base::editor_globals::postponed_split() == 0
            && !crate::value::window::reovim_check_can_set_curbuf_forceit(force)
        {
            return;
        }
        if kind == 8 {
            kind = 1;
            no_regexp = true;
            use_function = false;
        }
        let previous_count = (*cache).count;
        super::retired::clear_nofile_fname();
        assert!(!tag.is_null());
        let tag = CStr::from_ptr(tag.cast());
        let use_stack;
        'done: {
            if !reovim_base::option_values::TAGSTACK.get() && !tag.is_empty() {
                use_stack = false;
                new_tag = true;
                if reovim_base::editor_globals::g_do_tagpreview() != 0 {
                    super::retired::with_preview_tag(|shown| shown.name = Some(tag.to_owned()));
                }
            } else {
                use_stack = reovim_base::editor_globals::g_do_tagpreview() == 0;
                if !tag.is_empty() && matches!(kind, 1 | 7 | 9 | 11) {
                    if reovim_base::editor_globals::g_do_tagpreview() != 0 {
                        super::retired::with_preview_tag(|shown| {
                            if shown.name.as_deref() == Some(tag) {
                                (current, number) = (shown.current, shown.number);
                            } else {
                                shown.name = Some(tag.to_owned());
                            }
                        });
                    } else {
                        // The new tag replaces the ones that were left.
                        index = window.with_tags(|tags| {
                            tags.truncate_at_index();
                            tags.push(Tag {
                                name: tag.to_owned(),
                                user_data: None,
                            });
                            tags.len() as i32 - 1
                        });
                        save_position = true;
                    }
                    new_tag = true;
                } else {
                    if if reovim_base::editor_globals::g_do_tagpreview() != 0 {
                        super::retired::with_preview_tag(|shown| shown.name.is_none())
                    } else {
                        length == 0
                    } {
                        error(1);
                        break 'done;
                    }
                    if kind == 2 {
                        let typed = reovim_base::editor_globals::key_typed();
                        index = index.wrapping_sub(count);
                        if index < 0 {
                            error(2);
                            if index.wrapping_add(count) == 0 {
                                index = 0;
                                break 'done;
                            }
                            index = 0;
                        } else if index >= length {
                            error(3);
                            break 'done;
                        }
                        saved = slot_at(window, index);
                        if Some(saved.file)
                            != crate::value::window::host::curbuf_live().map(|b| b.number())
                        {
                            if crate::value::window::reovim_buflist_getfile(
                                saved.file,
                                saved.position.line,
                                GETFILE_MARK,
                                force,
                            ) == 0
                            {
                                index = old_index;
                                break 'done;
                            }
                            (*reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                *crate::value::window::host::current_win(),
                            )
                            .field(reovim_state::typed_refs::win::CURSOR))
                            .line = saved.position.line;
                        } else {
                            crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark();
                            (*reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                *crate::value::window::host::current_win(),
                            )
                            .field(reovim_state::typed_refs::win::CURSOR))
                            .line = saved.position.line;
                        }
                        (*reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                            *crate::value::window::host::current_win(),
                        )
                        .field(reovim_state::typed_refs::win::CURSOR))
                        .col = saved.position.col;
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                            *crate::value::window::host::current_win(),
                        )
                        .field(reovim_state::typed_refs::win::SET_CURSWANT) = 1;
                        if reovim_base::editor_globals::JOP_FLAGS.get() & VIEW_FLAG != 0 {
                            let mut mark = saved.mark();
                            crate::upcalls_l5_edit::reovim_upcall_l5e_m_view_restore(&raw mut mark);
                        }
                        crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(
                            *crate::value::window::host::current_win(),
                        );
                        if reovim_base::editor_globals::FDO_FLAGS.get() & super::jump::FOLD_TAG != 0
                            && typed
                        {
                            crate::fold::reovim_fold_open_cursor();
                        }
                        crate::paths::retired::entry_free_wild((*cache).count, (*cache).matches);
                        (*cache).count = 0;
                        super::files::reovim_tag_free_match();
                        break 'done;
                    }
                    if matches!(kind, 1 | 11) {
                        if reovim_base::editor_globals::g_do_tagpreview() != 0 {
                            (current, number) = super::retired::with_preview_tag(|shown| {
                                (shown.current, shown.number)
                            });
                        } else {
                            save_position = true;
                            index = index.wrapping_add(count.wrapping_sub(1));
                            if index >= length {
                                index = length - 1;
                                error(3);
                                save_position = false;
                            } else if index < 0 {
                                error(2);
                                index = 0;
                                break 'done;
                            }
                            let slot = slot_at(window, index);
                            (current, number) = (slot.current, slot.number);
                        }
                        new_tag = true;
                    } else {
                        previous_index = index;
                        if reovim_base::editor_globals::g_do_tagpreview() != 0 {
                            (current, number) = super::retired::with_preview_tag(|shown| {
                                (shown.current, shown.number)
                            });
                        } else {
                            index = (index - 1).max(0);
                            let slot = slot_at(window, index);
                            (current, number) = (slot.current, slot.number);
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
                            error(4);
                            skip_message = true;
                            current = 0;
                            number = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                                *crate::value::window::host::current_buf(),
                            )
                            .field(reovim_state::typed_refs::buf::NUMBER);
                        }
                    }
                }
                if reovim_base::editor_globals::g_do_tagpreview() != 0 {
                    if !matches!(kind, 7 | 9) {
                        super::retired::with_preview_tag(|shown| {
                            (shown.current, shown.number) = (current, number);
                        });
                    }
                } else {
                    saved = slot_at(window, index);
                    let mut slot = saved;
                    if save_position && let Some(w) = crate::value::window::host::curwin_live() {
                        slot.position = w.read(win::CURSOR);
                        slot.file = crate::value::window::host::curbuf_live()
                            .map_or(0, |buffer| buffer.number());
                        slot.view = View {
                            top_offset: slot.position.line - w.read(win::TOPLINE),
                            skipcol: w.read(win::SKIPCOL),
                        };
                    }
                    if !matches!(kind, 7 | 9) {
                        (slot.current, slot.number) = (current, number);
                    }
                    window.with_tags(|tags| {
                        tags.set_index(index as usize);
                        if let Some((_, place)) = tags.get_mut(index as usize) {
                            *place = slot;
                        }
                    });
                }
            }
            if number
                != *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    *crate::value::window::host::current_buf(),
                )
                .field(reovim_state::typed_refs::buf::NUMBER)
            {
                let b = crate::value::window::reovim_buflist_findnr(number);
                if !b.is_null() {
                    filename = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                        .field(reovim_state::typed_refs::buf::FULL_NAME);
                }
            }
            loop {
                // A callback of the last round can have dropped the tag.
                let entry = if use_stack {
                    window.with_tags(|tags| Some(tags.get(index as usize)?.0.name.clone()))
                } else if reovim_base::editor_globals::g_do_tagpreview() != 0 {
                    super::retired::with_preview_tag(|shown| shown.name.clone())
                } else {
                    Some(tag.to_owned())
                };
                let Some(entry) = entry else { break };
                let mut name = entry.as_ptr().cast_mut().cast::<u8>();
                let name_bytes = entry.to_bytes();
                let other = super::retired::tag_match_name_differs(name_bytes);
                if new_tag || (current >= (*cache).count && (*cache).maximum != i32::MAX) || other {
                    if other {
                        super::retired::set_tag_match_name(name_bytes);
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
                    let mut new_count: i32 = 0;
                    let mut new_matches: *mut *mut u8 = ptr::null_mut();
                    let found = super::search::reovim_tag_find(
                        name,
                        &raw mut new_count,
                        &raw mut new_matches,
                        (*cache).flags,
                        (*cache).maximum,
                        filename,
                    );
                    if found == 1 && new_count < (*cache).maximum {
                        (*cache).maximum = i32::MAX;
                    }
                    if super::current_window() != Some(window) {
                        error(5);
                        crate::paths::retired::entry_free_wild(new_count, new_matches);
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
                                if core::ffi::CStr::from_ptr(old.cast()).to_bytes()
                                    == core::ffi::CStr::from_ptr(new.cast()).to_bytes()
                                {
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
                    crate::paths::retired::entry_free_wild((*cache).count, (*cache).matches);
                    (*cache).count = new_count;
                    (*cache).matches = new_matches;
                }
                if (*cache).count <= 0 {
                    if verbose {
                        formatted(0, name);
                    }
                    reovim_base::editor_globals::set_g_do_tagpreview(0);
                } else {
                    let mut choose = false;
                    if kind == 1 && !tag.is_empty() {
                        current = if count > 0 { count - 1 } else { 0 };
                    } else if kind == 7 || (kind == 9 && (*cache).count > 1) {
                        super::display::reovim_tag_print_matches(
                            new_tag,
                            use_stack,
                            (*cache).count,
                            (*cache).matches,
                        );
                        choose = true;
                    } else if kind == 11 {
                        if super::display::reovim_tag_location_list(
                            tag.as_ptr().cast_mut().cast(),
                            (*cache).count,
                            (*cache).matches,
                        ) == 0
                        {
                            break 'done;
                        }
                        current = 0;
                    }
                    if choose {
                        let n = crate::upcalls_l5_input::reovim_upcall_l5i_prompt_for_input(
                            ptr::null_mut(),
                            0,
                            false,
                            ptr::null_mut(),
                        );
                        if n <= 0 || n > (*cache).count || reovim_base::editor_globals::got_int() {
                            if use_stack {
                                window.with_tags(|tags| {
                                    if let Some((_, slot)) = tags.get_mut(index as usize) {
                                        *slot = saved;
                                    }
                                });
                                index = previous_index;
                            }
                            break;
                        }
                        current = n - 1;
                    }
                    if current >= (*cache).count {
                        if matches!(kind, 3 | 5) && !super::retired::has_nofile_fname() {
                            error(if (*cache).count == 1 { 6 } else { 7 });
                            skip_message = true;
                        }
                        current = (*cache).count - 1;
                    }
                    if use_stack {
                        let mut t = Pointers::default();
                        let t = &raw mut t;
                        let user_data = (use_function
                            && super::parse_match(*(*cache).matches.add(current as usize), t) == 1
                            && !(*t).user_data.is_null())
                        .then(|| {
                            let length = (*t).user_data_end.offset_from((*t).user_data) as usize;
                            CString::new(core::slice::from_raw_parts((*t).user_data, length))
                                .expect("a packed match has no NUL inside a field")
                        });
                        window.with_tags(|tags| {
                            if let Some((entry, slot)) = tags.get_mut(index as usize) {
                                (slot.current, slot.number) = (current, number);
                                if user_data.is_some() {
                                    entry.user_data = user_data;
                                }
                            }
                        });
                        index += 1;
                    } else if reovim_base::editor_globals::g_do_tagpreview() != 0 {
                        super::retired::with_preview_tag(|shown| {
                            (shown.current, shown.number) = (current, number);
                        });
                    }
                    if error_match != current
                        && let Some(mut nofile) = super::retired::clone_nofile_fname()
                    {
                        formatted(2, nofile.as_mut_ptr());
                    }
                    let ic = *(*(*cache).matches.add(current as usize)) & 4 != 0;
                    if !matches!(kind, 1 | 7 | 9) && ((*cache).count > 1 || ic) && !skip_message {
                        count_message(
                            current + 1,
                            (*cache).count,
                            (*cache).maximum != i32::MAX,
                            ic,
                        );
                        if ((*cache).count > previous_count || new_tag) && (*cache).count > 1 {
                            crate::message::msg_cstr(
                                core::ffi::CStr::from_ptr(io.cast()),
                                if ic { WARNING_HIGHLIGHT } else { 0 },
                            );
                            reovim_base::editor_globals::set_msg_scroll(1);
                        } else {
                            crate::message::give_warning_cstr(
                                core::ffi::CStr::from_ptr(io.cast()),
                                ic,
                                true,
                            );
                        }
                        if ic
                            && reovim_base::editor_globals::msg_scrolled() == 0
                            && reovim_base::editor_globals::msg_silent() == 0
                        {
                            crate::message::reovim_msg_delay(1007, true);
                        }
                    }
                    let name_bytes = (!name.is_null())
                        .then(|| core::ffi::CStr::from_ptr(name.cast()).to_bytes());
                    let n = swap_message(name_bytes);
                    crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(
                        SWAP_VARIABLE,
                        io,
                        n as isize,
                    );
                    let status = super::jump::reovim_tag_jump(
                        *(*cache).matches.add(current as usize),
                        force,
                        true,
                    );
                    crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(
                        SWAP_VARIABLE,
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
                        if let Some(mut nofile) = super::retired::clone_nofile_fname() {
                            formatted(1, nofile.as_mut_ptr());
                        } else {
                            formatted(1, ptr::null_mut());
                        }
                    } else if use_stack {
                        // The jump can have ended in another window, with fewer tags.
                        let (length, last) = current_place();
                        if index > length {
                            index = last;
                        }
                    }
                }
                break;
            }
        }
        if use_stack
            && index <= current_place().0
            && let Some(window) = super::current_window()
        {
            window.with_tags(|tags| tags.set_index(index as usize));
        }
        reovim_base::editor_globals::set_postponed_split(0);
        reovim_base::editor_globals::set_g_do_tagpreview(0);
    }
}

#[cfg(test)]
mod swap_message_tests {
    use super::format_swap_message;

    #[test]
    fn format_swap_message_handles_some_none_and_truncation() {
        let mut buf = [0xffu8; 32];
        assert_eq!(format_swap_message(&mut buf, Some(b"foo")), 8);
        assert_eq!(&buf[..9], b":ta foo\r\0");

        assert_eq!(format_swap_message(&mut buf, None), 11);
        assert_eq!(&buf[..12], b":ta [NULL]\r\0");

        let mut small = [0xffu8; 6];
        assert_eq!(format_swap_message(&mut small, Some(b"longname")), 5);
        assert_eq!(&small, b":ta l\0");

        assert_eq!(format_swap_message(&mut [], Some(b"x")), 0);
    }

    #[test]
    fn format_tag_count_message_handles_more_and_ic_flags() {
        let mut buf = [0xffu8; 96];
        let n = super::format_tag_count_message(&mut buf, 1, 3, b"", None);
        assert_eq!(&buf[..n + 1], b"tag 1 of 3\0");

        let n = super::format_tag_count_message(
            &mut buf,
            2,
            5,
            b" or more",
            Some(b"  Using tag with different case!"),
        );
        assert_eq!(
            &buf[..n + 1],
            b"tag 2 of 5 or more  Using tag with different case!\0"
        );
    }

    #[test]
    fn format_tag_lookup_message_handles_all_variants_and_raw_bytes() {
        use super::{TagLookupMessage, format_tag_lookup_message};
        let mut buf = [0xffu8; 64];
        let n = format_tag_lookup_message(&mut buf, TagLookupMessage::NotFound, Some(b"my\xfftag"));
        assert_eq!(&buf[..n + 1], b"E426: Tag not found: my\xfftag\0");

        let n = format_tag_lookup_message(&mut buf, TagLookupMessage::FileMissingError, None);
        assert_eq!(&buf[..n + 1], b"E429: File \"[NULL]\" does not exist\0");

        let n =
            format_tag_lookup_message(&mut buf, TagLookupMessage::FileMissingNotice, Some(b"a.c"));
        assert_eq!(&buf[..n + 1], b"File \"a.c\" does not exist\0");
    }
}
