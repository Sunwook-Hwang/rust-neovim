//! Swap recovery walks borrowed block trees and appends directly through Rust memline.
use super::{discovery, lifecycle, native, *};
use crate::{
    allocation,
    storage::{buffer, change},
};
use core::ffi::CStr;
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, buf};

#[inline]
fn extract_encoding_trailer(filename: &[u8; 900]) -> Option<&[u8]> {
    if filename[898] & 8 == 0 {
        return None;
    }
    let prefix = &filename[..898];
    let start = prefix.iter().rposition(|&b| b == 0).map_or(0, |i| i + 1);
    Some(&prefix[start..])
}
unsafe fn missing(line: &mut i32, kind: i32) {
    unsafe {
        let n = *line;
        *line += 1;
        reovim_ml_append_current(n, native::recovery_text(kind), 0, 1);
    }
}
unsafe fn changed() {
    unsafe {
        change::reovim_change_internal(*super::current());
        buffer::reovim_buffer_increment_tick(*super::current());
    }
}
/// # Safety
/// Host provides the pinned Native buffer layout and storage/UI/file primitives.
pub(crate) unsafe fn reovim_storage_recover(check_extension: bool) {
    unsafe {
        let mut temporary = ptr::null_mut();
        let mut file = ptr::null_mut();
        let mut used = ptr::null_mut();
        let mut block: *mut Block = ptr::null_mut();
        let mut serious = true;
        *crate::startup::globals_retired::recoverymode
            .get()
            .cast::<bool>() = true;
        let called_main = (*lines(*super::current())).file.is_null();
        'recover: {
            let mut name = LiveBuffer::from_raw(*super::current())
                .expect("live curbuf")
                .read(buf::FNAME);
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
                used = allocation::reovim_xstrdup(name);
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
            if called_main && lifecycle::reovim_storage_open(*super::current()) == 0 {
                native::getout(1);
            }
            temporary = allocation::reovim_xmalloc(12752usize);
            let state = lines(temporary);
            (*state).capacity = 0;
            (*state).stack = ptr::null_mut();
            (*state).top = 0;
            (*state).number = 0;
            (*state).byte_offset = 0;
            (*state).locked = ptr::null_mut();
            (*state).flags = 0;
            let copy = allocation::reovim_xstrdup(used);
            file = memfile::reovim_mf_open(used, 0i32);
            used = copy;
            if file.is_null() || (*file).fd < 0 {
                native::recovery_message(2, used, ptr::null_mut());
                break 'recover;
            }
            (*state).file = file;
            (*file).page_size = 1048u32;
            native::recovery_kind(0);
            block = memfile::reovim_mf_get(file, 0, 1);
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
                let data = allocation::reovim_xmalloc((*file).page_size as usize);
                ptr::copy_nonoverlapping((*block).data, data, previous as usize);
                allocation::reovim_xfree((*block).data);
                (*block).data = data;
                zero = data.cast();
            }
            if direct {
                native::expand(
                    (*zero).filename.as_ptr(),
                    native::NameBuff.get().cast::<u8>(),
                    lifecycle::PATH_CAPACITY,
                );
                if native::recovery_name(*super::current(), native::NameBuff.get().cast::<u8>())
                    == 0
                {
                    break 'recover;
                }
            }
            native::recovery_kind(1);
            reovim_base::editor_globals::set_msg_ext_skip_flush(true);
            crate::environment::home::home_replace_c(
                ptr::null(),
                (*file).name,
                native::NameBuff.get().cast::<u8>(),
                lifecycle::PATH_CAPACITY,
                true,
            );
            native::recovery_message(8, native::NameBuff.get().cast::<u8>(), ptr::null_mut());
            let special = native::recovery_special(*super::current());
            if !special.is_null() {
                crate::text::reovim_text_strlcpy(
                    native::NameBuff.get().cast::<u8>(),
                    special,
                    lifecycle::PATH_CAPACITY,
                );
            } else {
                let cur_buf = LiveBuffer::from_raw(*super::current()).expect("live curbuf");
                crate::environment::home::home_replace_c(
                    ptr::null(),
                    cur_buf.read(buf::FULL_NAME).cast_const(),
                    native::NameBuff.get().cast::<u8>(),
                    lifecycle::PATH_CAPACITY,
                    true,
                );
            }
            native::recovery_message(9, native::NameBuff.get().cast::<u8>(), ptr::null_mut());
            reovim_base::editor_globals::set_msg_ext_skip_flush(false);
            let mut original = lifecycle::FileStat::default();
            let mut swap = lifecycle::FileStat::default();
            let full = LiveBuffer::from_raw(*super::current())
                .expect("live curbuf")
                .read(buf::FULL_NAME);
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
            let encoding = match extract_encoding_trailer(&(*zero).filename) {
                Some(enc) => allocation::reovim_xstrnsave(enc.as_ptr(), enc.len()),
                None => ptr::null_mut(),
            };
            memfile::reovim_mf_put(file, block, false, false);
            block = ptr::null_mut();
            while (*lines(*super::current())).flags & 1 == 0 {
                reovim_ml_delete_current(1, 0);
            }
            let full = LiveBuffer::from_raw(*super::current())
                .expect("live curbuf")
                .read(buf::FULL_NAME);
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
                allocation::reovim_xfree(encoding.cast());
            }
            change::reovim_change_unchanged(*super::current(), true, true);
            let mut number = 1i64;
            let mut pages = 1u32;
            let mut line = 0i32;
            let mut line_count = 0i32;
            let mut index = 0i32;
            let mut errors = 0i32;
            (*state).top = 0;
            (*state).stack = ptr::null_mut();
            (*state).capacity = 0;
            let mut cannot_open = LiveBuffer::from_raw(*super::current())
                .expect("live curbuf")
                .read(buf::FULL_NAME)
                .is_null();
            serious = false;
            loop {
                if *crate::startup::globals_retired::got_int
                    .get()
                    .cast_const()
                    .cast::<bool>()
                {
                    break;
                }
                if !block.is_null() {
                    memfile::reovim_mf_put(file, block, false, false);
                }
                block = memfile::reovim_mf_get(file, number, pages);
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
                                            LiveBuffer::from_raw(*super::current())
                                                .expect("live curbuf")
                                                .read(buf::FULL_NAME)
                                                .cast_const(),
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
                            let top = reovim_ml_add_stack(temporary);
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
                                reovim_ml_append_current(n, text, 0, 1);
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
            if original_status != 1 || (*lines(*super::current())).count != line * 2 + 1 {
                if !((*lines(*super::current())).count == 2 && *reovim_ml_get(1) == 0) {
                    changed();
                }
            } else {
                for n in 1..=line {
                    let text = reovim_ml_get(n);
                    let size = reovim_ml_get_length(*super::current(), n) as usize;
                    let copy = allocation::reovim_xstrnsave(text, size);
                    let other = reovim_ml_get(n + line);
                    let differs = CStr::from_ptr(copy.cast()) != CStr::from_ptr(other.cast());
                    allocation::reovim_xfree(copy.cast());
                    if differs {
                        changed();
                        break;
                    }
                }
            }
            while (*lines(*super::current())).count > line
                && (*lines(*super::current())).flags & 1 == 0
            {
                reovim_ml_delete_current((*lines(*super::current())).count, 0);
            }
            let mut cur_buf = LiveBufferMut::from_raw(*super::current()).expect("live curbuf");
            let flags = cur_buf.read(buf::FLAGS);
            cur_buf.write(buf::FLAGS, flags | 1i32);
            native::check_cursor(*crate::value::window::host::current_win());
            let got_int = *crate::startup::globals_retired::got_int
                .get()
                .cast_const()
                .cast::<bool>();
            reovim_base::editor_globals::set_msg_ext_skip_flush(!got_int);
            *crate::startup::globals_retired::recoverymode
                .get()
                .cast::<bool>() = false;
            if got_int {
                native::recovery_message(14, ptr::null(), ptr::null_mut());
            } else if errors != 0 {
                *lifecycle::no_wait() += 1;
                native::recovery_kind(0);
                native::recovery_message(15, ptr::null(), ptr::null_mut());
                *lifecycle::no_wait() -= 1;
                native::recovery_message(16, ptr::null(), ptr::null_mut());
            } else {
                native::recovery_kind(1);
                native::recovery_message(
                    if LiveBuffer::from_raw(*super::current())
                        .expect("live curbuf")
                        .read(buf::CHANGED)
                        != 0
                    {
                        17
                    } else {
                        18
                    },
                    ptr::null(),
                    ptr::null_mut(),
                );
                native::recovery_message(19, ptr::null(), ptr::null_mut());
                if lifecycle::reovim_storage_process_running(zero, used) != 0 {
                    native::recovery_message(20, ptr::null(), zero);
                }
                if !native::recovery_external() {
                    native::recovery_message(21, ptr::null(), ptr::null_mut());
                }
                *crate::startup::globals_retired::cmdline_row
                    .get()
                    .cast::<i32>() = *crate::startup::globals_retired::msg_row
                    .get()
                    .cast_const()
                    .cast::<i32>();
            }
            native::recovery_redraw();
        }
        reovim_base::editor_globals::set_msg_ext_skip_flush(false);
        allocation::reovim_xfree(used.cast());
        *crate::startup::globals_retired::recoverymode
            .get()
            .cast::<bool>() = false;
        if !file.is_null() {
            if !block.is_null() {
                memfile::reovim_mf_put(file, block, false, false);
            }
            memfile::reovim_mf_close(file, false);
        }
        if !temporary.is_null() {
            allocation::reovim_xfree((*lines(temporary)).stack.cast());
            allocation::reovim_xfree(temporary);
        }
        if serious && called_main {
            lifecycle::reovim_storage_close(*super::current(), 1);
        } else {
            native::recovery_post(0, *super::current());
            native::recovery_post(1, *super::current());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_encoding_trailer_reads_nul_delimited_suffix_when_flag_set() {
        let mut name = [0u8; 900];
        name[..8].copy_from_slice(b"/tmp/foo");
        assert_eq!(extract_encoding_trailer(&name), None);

        name[898 - 5..898].copy_from_slice(b"utf-8");
        name[898] = 8;
        assert_eq!(extract_encoding_trailer(&name), Some(&b"utf-8"[..]));

        name[898 - 5..898].fill(0);
        assert_eq!(extract_encoding_trailer(&name), Some(&b""[..]));
    }
}
