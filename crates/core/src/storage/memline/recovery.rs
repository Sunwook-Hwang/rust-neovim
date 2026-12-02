//! Swap recovery walks borrowed block trees and appends directly through Rust memline.
use super::{discovery, lifecycle, native, *};
use crate::{
    allocation,
    storage::{buffer, change},
};
use core::ffi::CStr;
unsafe fn missing(line: &mut i32, kind: i32) {
    unsafe {
        let m = &raw const native::REOVIM_STORAGE_LIFECYCLE_HOST.0;
        let m = (*m).lines();
        let n = *line;
        *line += 1;
        reovim_ml_append_current(n, native::recovery_text(kind), 0, 1, m);
    }
}
unsafe fn changed() {
    unsafe {
        let c = &native::reovim_storage_change_host;
        let m = &*c.memline();
        change::reovim_change_internal(*m.current(), &raw const native::reovim_storage_change_host);
        buffer::reovim_buffer_increment_tick(*m.current(), c.buffer().cast());
    }
}
/// # Safety
/// Host provides the pinned Native buffer layout and storage/UI/file primitives.
pub(crate) unsafe fn reovim_storage_recover(check_extension: bool) {
    unsafe {
        let l = &native::REOVIM_STORAGE_LIFECYCLE_HOST.0;
        let m = &*l.lines();
        let f = &*m.memfile();
        let a = f.allocation();
        let mut temporary = ptr::null_mut();
        let mut file = ptr::null_mut();
        let mut used = ptr::null_mut();
        let mut block: *mut Block = ptr::null_mut();
        let mut serious = true;
        *(&raw mut crate::startup::globals_retired::recoverymode).cast::<bool>() = true;
        let called_main = (*lines(*m.current(), m)).file.is_null();
        'recover: {
            let mut name = *field::<*mut u8>(*m.current(), native::BUF_FNAME);
            if name.is_null() {
                name = c"".as_ptr().cast_mut().cast();
            }
            let len = string_len(name) as i32;
            let direct = check_extension
                && len >= 4
                && *name.offset(len as isize - 4) == b'.'
                && (*name.offset(len as isize - 3)).eq_ignore_ascii_case(&b's')
                && (b'a'..=b'w').contains(&(*name.offset(len as isize - 2)).to_ascii_lowercase())
                && (*name.offset(len as isize - 1)).is_ascii_alphabetic();
            if direct {
                used = allocation::reovim_xstrdup(name, a);
            } else {
                let count = discovery::reovim_storage_find_recovery(
                    name,
                    false,
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                );
                if count == 0 {
                    native::recovery_message(0, name, ptr::null_mut());
                    break 'recover;
                }
                let ordinal = if count == 1 {
                    1
                } else {
                    discovery::reovim_storage_find_recovery(
                        name,
                        true,
                        ptr::null_mut(),
                        0,
                        ptr::null_mut(),
                    );
                    if !native::recovery_external() {
                        native::recovery_message(1, ptr::null(), ptr::null_mut());
                    }
                    let n = native::recovery_choose();
                    if n < 1 || n > count {
                        break 'recover;
                    }
                    n
                };
                discovery::reovim_storage_find_recovery(
                    name,
                    false,
                    ptr::null_mut(),
                    ordinal,
                    &mut used,
                );
            }
            if used.is_null() {
                break 'recover;
            }
            if called_main
                && lifecycle::reovim_storage_open(
                    *m.current(),
                    &raw const native::REOVIM_STORAGE_LIFECYCLE_HOST.0,
                ) == 0
            {
                native::getout(1);
            }
            temporary = allocation::reovim_xmalloc(12752usize, a);
            let state = lines(temporary, m);
            (*state).capacity = 0;
            (*state).stack = ptr::null_mut();
            (*state).top = 0;
            (*state).number = 0;
            (*state).byte_offset = 0;
            (*state).locked = ptr::null_mut();
            (*state).flags = 0;
            let copy = allocation::reovim_xstrdup(used, a);
            file = memfile::reovim_mf_open(used, 0i32, m.memfile());
            used = copy;
            if file.is_null() || (*file).fd < 0 {
                native::recovery_message(2, used, ptr::null_mut());
                break 'recover;
            }
            (*state).file = file;
            (*file).page_size = 1048u32;
            native::recovery_kind(0);
            block = memfile::reovim_mf_get(file, 0, 1, m.memfile());
            if block.is_null() {
                native::recovery_message(3, (*file).name, ptr::null_mut());
                break 'recover;
            }
            let mut zero: *mut ZeroBlock = (*block).data.cast();
            if (&(*zero).version)[..7] == *b"VIM 3.0" {
                native::recovery_message(4, (*file).name, zero);
                break 'recover;
            }
            if !reovim_ml_check_id(zero) {
                native::recovery_message(5, (*file).name, zero);
                break 'recover;
            }
            if reovim_ml_magic_wrong(zero) != 0 {
                native::recovery_message(6, (*file).name, zero);
                break 'recover;
            }
            let page = reovim_ml_bytes_to_long((*zero).page_size.as_ptr()) as u32;
            if (*file).page_size != page {
                let previous = (*file).page_size;
                memfile::reovim_mf_page_size(file, page);
                if (*file).page_size < previous {
                    native::recovery_message(7, (*file).name, zero);
                    break 'recover;
                }
                let size = crate::ffi::libc_ext::lseek((*file).fd, 0, 2);
                (*file).maximum = if size <= 0 {
                    0
                } else {
                    size / i64::from((*file).page_size)
                };
                (*file).infile = (*file).maximum;
                let data = allocation::reovim_xmalloc((*file).page_size as usize, a);
                ptr::copy_nonoverlapping((*block).data, data, previous as usize);
                allocation::reovim_xfree((*block).data, a);
                (*block).data = data;
                zero = data.cast();
            }
            if direct {
                native::expand(
                    (*zero).filename.as_ptr(),
                    (&raw mut native::NameBuff).cast::<u8>(),
                    lifecycle::PATH_CAPACITY,
                );
                if native::recovery_name(*m.current(), (&raw mut native::NameBuff).cast::<u8>())
                    == 0
                {
                    break 'recover;
                }
            }
            native::recovery_kind(1);
            *(&raw mut crate::startup::globals_retired::msg_ext_skip_flush).cast::<bool>() = true;
            crate::environment::home::home_replace_c(
                ptr::null(),
                (*file).name,
                (&raw mut native::NameBuff).cast::<u8>(),
                lifecycle::PATH_CAPACITY,
                true,
            );
            native::recovery_message(8, (&raw mut native::NameBuff).cast::<u8>(), ptr::null_mut());
            let special = native::recovery_special(*m.current());
            if !special.is_null() {
                crate::text::reovim_text_strlcpy(
                    (&raw mut native::NameBuff).cast::<u8>(),
                    special,
                    lifecycle::PATH_CAPACITY,
                );
            } else {
                crate::environment::home::home_replace_c(
                    ptr::null(),
                    *field::<*mut u8>(*m.current(), lifecycle::B_FFNAME),
                    (&raw mut native::NameBuff).cast::<u8>(),
                    lifecycle::PATH_CAPACITY,
                    true,
                );
            }
            native::recovery_message(9, (&raw mut native::NameBuff).cast::<u8>(), ptr::null_mut());
            *(&raw mut crate::startup::globals_retired::msg_ext_skip_flush).cast::<bool>() = false;
            let mut original = lifecycle::FileStat::default();
            let mut swap = lifecycle::FileStat::default();
            let full = *field::<*mut u8>(*m.current(), lifecycle::B_FFNAME);
            let mtime = reovim_ml_bytes_to_long((*zero).mtime.as_ptr()) as i32;
            if !full.is_null()
                && super::native::storage_stat(full, &mut original)
                && ((super::native::storage_stat((*file).name, &mut swap)
                    && original.seconds > swap.seconds)
                    || original.seconds != i64::from(mtime))
            {
                native::recovery_message(10, ptr::null(), ptr::null_mut());
            }
            native::ui_flush();
            let format = (*zero).filename[898] & 3;
            let encoding = if (*zero).filename[898] & 8 != 0 {
                let start = (*zero).filename.as_ptr();
                let mut p = start.add(898);
                while p > start && *p.sub(1) != 0 {
                    p = p.sub(1);
                }
                allocation::reovim_xstrnsave(p, start.add(898).offset_from(p) as usize, a)
            } else {
                ptr::null_mut()
            };
            memfile::reovim_mf_put(file, block, false, false, m.memfile());
            block = ptr::null_mut();
            while (*lines(*m.current(), m)).flags & 1 == 0 {
                reovim_ml_delete_current(1, 0, m);
            }
            let full = *field::<*mut u8>(*m.current(), lifecycle::B_FFNAME);
            let original_status = if full.is_null() {
                2i32
            } else {
                native::recovery_read(full, 0, 0, i32::MAX, 1i32)
            };
            if format != 0 {
                native::recovery_format(i32::from(format) - 1);
            }
            if !encoding.is_null() {
                native::recovery_encoding(encoding);
                allocation::reovim_xfree(encoding.cast(), a);
            }
            change::reovim_change_unchanged(
                *m.current(),
                true,
                true,
                &raw const native::reovim_storage_change_host,
            );
            let mut number = 1i64;
            let mut pages = 1u32;
            let mut line = 0i32;
            let mut line_count = 0i32;
            let mut index = 0i32;
            let mut errors = 0i32;
            (*state).top = 0;
            (*state).stack = ptr::null_mut();
            (*state).capacity = 0;
            let mut cannot_open = (*field::<*mut u8>(*m.current(), lifecycle::B_FFNAME)).is_null();
            serious = false;
            loop {
                if *(&raw const crate::startup::globals_retired::got_int).cast::<bool>() {
                    break;
                }
                if !block.is_null() {
                    memfile::reovim_mf_put(file, block, false, false, m.memfile());
                }
                block = memfile::reovim_mf_get(file, number, pages, m.memfile());
                if block.is_null() {
                    if number == 1 {
                        native::recovery_message(11, (*file).name, ptr::null_mut());
                        break 'recover;
                    }
                    errors += 1;
                    missing(&mut line, 0);
                } else {
                    let pointer = (*block).data.cast::<PointerBlock>();
                    if (*pointer).id == POINTER {
                        let maximum = (((*file).page_size as usize
                            - mem::offset_of!(PointerBlock, entries))
                            / mem::size_of::<Entry>()) as u16;
                        let mut damaged = false;
                        if (*pointer).maximum != maximum {
                            damaged = true;
                            (*pointer).maximum = maximum;
                        }
                        if (*pointer).count > (*pointer).maximum {
                            damaged = true;
                            (*pointer).count = (*pointer).maximum;
                        }
                        if damaged {
                            native::recovery_message(12, ptr::null(), ptr::null_mut());
                        }
                        let entries = ptr::addr_of!((*pointer).entries).cast::<Entry>();
                        if index == 0 && line_count != 0 {
                            for i in 0..(*pointer).count as usize {
                                line_count -= (*entries.add(i)).count;
                            }
                            if line_count != 0 {
                                errors += 1;
                                missing(&mut line, 1);
                            }
                        }
                        if (*pointer).count == 0 {
                            missing(&mut line, 2);
                            errors += 1;
                        } else if index < i32::from((*pointer).count) {
                            let entry = entries.add(index as usize);
                            if (*entry).number < 0 {
                                if !cannot_open {
                                    line_count = (*entry).count;
                                    let old = (*entry).old_line;
                                    if line_count <= 0
                                        || old < 1
                                        || native::recovery_read(
                                            *field::<*mut u8>(*m.current(), lifecycle::B_FFNAME),
                                            line,
                                            old - 1,
                                            line_count,
                                            0,
                                        ) != 1
                                    {
                                        cannot_open = true;
                                    } else {
                                        line += line_count;
                                    }
                                }
                                if cannot_open {
                                    errors += 1;
                                    missing(&mut line, 3);
                                }
                                index += 1;
                                native::line_breakcheck();
                                continue;
                            }
                            let top = reovim_ml_add_stack(temporary, m);
                            let stack = (*state).stack.add(top as usize);
                            (*stack).number = number;
                            (*stack).index = index;
                            number = (*entry).number;
                            line_count = (*entry).count;
                            pages = (*entry).pages as u32;
                            if pages < 1 || number + i64::from(pages) > (*file).maximum + 1 {
                                errors += 1;
                                missing(&mut line, 4);
                                index = (*stack).index + 1;
                                number = (*stack).number;
                                pages = 1;
                                (*state).top -= 1;
                                native::line_breakcheck();
                                continue;
                            }
                            index = 0;
                            native::line_breakcheck();
                            continue;
                        }
                    } else {
                        let data = (*block).data.cast::<DataBlock>();
                        if (*data).id != DATA {
                            if number == 1 {
                                native::recovery_message(13, (*file).name, ptr::null_mut());
                                break 'recover;
                            }
                            errors += 1;
                            missing(&mut line, 5);
                        } else {
                            let mut damaged = false;
                            let total = pages.wrapping_mul((*file).page_size);
                            if total != (*data).end {
                                missing(&mut line, 6);
                                errors += 1;
                                damaged = true;
                                (*data).end = total;
                            }
                            *data.cast::<u8>().add((*data).end as usize - 1) = 0;
                            if i64::from(line_count) != (*data).count {
                                missing(&mut line, 7);
                                errors += 1;
                                damaged = true;
                            }
                            let mut questions = false;
                            let mut i = 0i32;
                            while i64::from(i) < (*data).count {
                                let slot =
                                    ptr::addr_of!((*data).indices).cast::<u32>().add(i as usize);
                                if slot.cast::<u8>()
                                    >= data.cast::<u8>().add((*data).start as usize)
                                {
                                    errors += 1;
                                    missing(&mut line, 8);
                                    break;
                                }
                                let start = (*slot & MASK) as i32;
                                let text = if start <= mem::offset_of!(DataBlock, indices) as i32
                                    || start >= (*data).end as i32
                                {
                                    errors += 1;
                                    if questions {
                                        i += 1;
                                        continue;
                                    }
                                    questions = true;
                                    c"???".as_ptr().cast_mut().cast()
                                } else {
                                    questions = false;
                                    data.cast::<u8>().add(start as usize)
                                };
                                let n = line;
                                line += 1;
                                reovim_ml_append_current(n, text, 0, 1, m);
                                i += 1;
                            }
                            if damaged {
                                missing(&mut line, 9);
                            }
                        }
                    }
                }
                if (*state).top == 0 {
                    break;
                }
                (*state).top -= 1;
                let stack = (*state).stack.add((*state).top as usize);
                number = (*stack).number;
                index = (*stack).index + 1;
                pages = 1;
                native::line_breakcheck();
            }
            if original_status != 1 || (*lines(*m.current(), m)).count != line * 2 + 1 {
                if !((*lines(*m.current(), m)).count == 2 && *reovim_ml_get(1, m) == 0) {
                    changed();
                }
            } else {
                for n in 1..=line {
                    let text = reovim_ml_get(n, m);
                    let size = reovim_ml_get_length(*m.current(), n, m) as usize;
                    let copy = allocation::reovim_xstrnsave(text, size, a);
                    let other = reovim_ml_get(n + line, m);
                    let differs = CStr::from_ptr(copy.cast()) != CStr::from_ptr(other.cast());
                    allocation::reovim_xfree(copy.cast(), a);
                    if differs {
                        changed();
                        break;
                    }
                }
            }
            while (*lines(*m.current(), m)).count > line && (*lines(*m.current(), m)).flags & 1 == 0
            {
                reovim_ml_delete_current((*lines(*m.current(), m)).count, 0, m);
            }
            *field::<i32>(*m.current(), lifecycle::B_FLAGS) |= 1i32;
            native::check_cursor(*(*l.window()).current_win());
            let got_int = *(&raw const crate::startup::globals_retired::got_int).cast::<bool>();
            *(&raw mut crate::startup::globals_retired::msg_ext_skip_flush).cast::<bool>() =
                !got_int;
            *(&raw mut crate::startup::globals_retired::recoverymode).cast::<bool>() = false;
            if got_int {
                native::recovery_message(14, ptr::null(), ptr::null_mut());
            } else if errors != 0 {
                *l.no_wait() += 1;
                native::recovery_kind(0);
                native::recovery_message(15, ptr::null(), ptr::null_mut());
                *l.no_wait() -= 1;
                native::recovery_message(16, ptr::null(), ptr::null_mut());
            } else {
                native::recovery_kind(1);
                native::recovery_message(
                    if *field::<i32>(*m.current(), lifecycle::B_CHANGED) != 0 {
                        17
                    } else {
                        18
                    },
                    ptr::null(),
                    ptr::null_mut(),
                );
                native::recovery_message(19, ptr::null(), ptr::null_mut());
                if lifecycle::reovim_storage_process_running(
                    zero,
                    used,
                    &raw const native::REOVIM_STORAGE_LIFECYCLE_HOST.0,
                ) != 0
                {
                    native::recovery_message(20, ptr::null(), zero);
                }
                if !native::recovery_external() {
                    native::recovery_message(21, ptr::null(), ptr::null_mut());
                }
                *(&raw mut crate::startup::globals_retired::cmdline_row).cast::<i32>() =
                    *(&raw const crate::startup::globals_retired::msg_row).cast::<i32>();
            }
            native::recovery_redraw();
        }
        *(&raw mut crate::startup::globals_retired::msg_ext_skip_flush).cast::<bool>() = false;
        allocation::reovim_xfree(used.cast(), a);
        *(&raw mut crate::startup::globals_retired::recoverymode).cast::<bool>() = false;
        if !file.is_null() {
            if !block.is_null() {
                memfile::reovim_mf_put(file, block, false, false, m.memfile());
            }
            memfile::reovim_mf_close(file, false, m.memfile());
        }
        if !temporary.is_null() {
            allocation::reovim_xfree((*lines(temporary, m)).stack.cast(), a);
            allocation::reovim_xfree(temporary, a);
        }
        if serious && called_main {
            lifecycle::reovim_storage_close(
                *m.current(),
                1,
                &raw const native::REOVIM_STORAGE_LIFECYCLE_HOST.0,
            );
        } else {
            native::recovery_post(0, *m.current());
            native::recovery_post(1, *m.current());
        }
    }
}
