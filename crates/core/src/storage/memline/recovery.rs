//! Swap recovery walks borrowed block trees and appends directly through Rust memline.
use super::{discovery, lifecycle, *};
use crate::{
    allocation,
    storage::{buffer, change},
};
use core::ffi::CStr;
#[repr(C)]
pub struct RecoveryHost {
    pub discovery: *const discovery::DiscoveryHost,
    pub change: *const change::ChangeHost,
    pub buffer_size: usize,
    pub minimum_page: u32,
    pub recovered_flag: i32,
    pub read_new: i32,
    pub not_done: i32,
    pub recovery: *mut bool,
    pub interrupt: *mut bool,
    pub name_buffer: *mut u8,
    pub message_row: *const i32,
    pub command_row: *mut i32,
    pub external_messages: unsafe extern "C" fn() -> bool,
    pub choose: unsafe extern "C-unwind" fn() -> i32,
    pub quit: unsafe extern "C-unwind" fn(i32),
    pub kind: unsafe extern "C" fn(i32),
    pub message: unsafe extern "C-unwind" fn(i32, *const u8, *mut ZeroBlock),
    pub text: unsafe extern "C" fn(i32) -> *mut u8,
    pub expand: unsafe extern "C" fn(*const u8, *mut u8, usize),
    pub set_name: unsafe extern "C-unwind" fn(*mut c_void, *const u8) -> i32,
    pub special_name: unsafe extern "C" fn(*mut c_void) -> *const u8,
    pub read_file: unsafe extern "C-unwind" fn(*const u8, i32, i32, i32, i32) -> i32,
    pub set_format: unsafe extern "C" fn(i32),
    pub set_encoding: unsafe extern "C-unwind" fn(*const u8),
    pub breakcheck: unsafe extern "C" fn(),
    pub check_cursor: unsafe extern "C" fn(*mut c_void),
    pub redraw: unsafe extern "C" fn(),
    pub post_event: unsafe extern "C-unwind" fn(i32, *mut c_void),
}
unsafe fn missing(h: &RecoveryHost, line: &mut i32, kind: i32) {
    unsafe {
        let m = (*h.discovery).lifecycle;
        let m = (*m).lines;
        let n = *line;
        *line += 1;
        reovim_ml_append_current(n, (h.text)(kind), 0, 1, m);
    }
}
unsafe fn changed(h: &RecoveryHost) {
    unsafe {
        let c = &*h.change;
        let m = &*c.memline;
        change::reovim_change_internal(*m.current, h.change);
        buffer::reovim_buffer_increment_tick(*m.current, c.buffer);
    }
}
/// # Safety
/// Host provides the pinned Native buffer layout and storage/UI/file primitives.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_storage_recover(
    check_extension: bool,
    host: *const RecoveryHost,
) {
    unsafe {
        let h = &*host;
        let d = &*h.discovery;
        let l = &*d.lifecycle;
        let m = &*l.lines;
        let f = &*m.memfile;
        let a = f.allocation;
        let mut temporary = ptr::null_mut();
        let mut file = ptr::null_mut();
        let mut used = ptr::null_mut();
        let mut block: *mut Block = ptr::null_mut();
        let mut serious = true;
        *h.recovery = true;
        let called_main = (*lines(*m.current, m)).file.is_null();
        'recover: {
            let mut name = *field::<*mut u8>(*m.current, d.buffer_name);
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
                    h.discovery,
                );
                if count == 0 {
                    (h.message)(0, name, ptr::null_mut());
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
                        h.discovery,
                    );
                    if !(h.external_messages)() {
                        (h.message)(1, ptr::null(), ptr::null_mut());
                    }
                    let n = (h.choose)();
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
                    h.discovery,
                );
            }
            if used.is_null() {
                break 'recover;
            }
            if called_main && lifecycle::reovim_storage_open(*m.current, d.lifecycle) == 0 {
                (h.quit)(1);
            }
            temporary = allocation::reovim_xmalloc(h.buffer_size, a);
            let state = lines(temporary, m);
            (*state).capacity = 0;
            (*state).stack = ptr::null_mut();
            (*state).top = 0;
            (*state).number = 0;
            (*state).byte_offset = 0;
            (*state).locked = ptr::null_mut();
            (*state).flags = 0;
            let copy = allocation::reovim_xstrdup(used, a);
            file = memfile::reovim_mf_open(used, d.read_flags, m.memfile);
            used = copy;
            if file.is_null() || (*file).fd < 0 {
                (h.message)(2, used, ptr::null_mut());
                break 'recover;
            }
            (*state).file = file;
            (*file).page_size = h.minimum_page;
            (h.kind)(0);
            block = memfile::reovim_mf_get(file, 0, 1, m.memfile);
            if block.is_null() {
                (h.message)(3, (*file).name, ptr::null_mut());
                break 'recover;
            }
            let mut zero: *mut ZeroBlock = (*block).data.cast();
            if (&(*zero).version)[..7] == *b"VIM 3.0" {
                (h.message)(4, (*file).name, zero);
                break 'recover;
            }
            if !reovim_ml_check_id(zero) {
                (h.message)(5, (*file).name, zero);
                break 'recover;
            }
            if reovim_ml_magic_wrong(zero) != 0 {
                (h.message)(6, (*file).name, zero);
                break 'recover;
            }
            let page = reovim_ml_bytes_to_long((*zero).page_size.as_ptr()) as u32;
            if (*file).page_size != page {
                let previous = (*file).page_size;
                memfile::reovim_mf_page_size(file, page);
                if (*file).page_size < previous {
                    (h.message)(7, (*file).name, zero);
                    break 'recover;
                }
                let size = (f.seek)((*file).fd, 0, 2);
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
                (h.expand)((*zero).filename.as_ptr(), h.name_buffer, l.path_capacity);
                if (h.set_name)(*m.current, h.name_buffer) == 0 {
                    break 'recover;
                }
            }
            (h.kind)(1);
            *d.skip_flush = true;
            (l.home_replace)(
                ptr::null(),
                (*file).name,
                h.name_buffer,
                l.path_capacity,
                true,
            );
            (h.message)(8, h.name_buffer, ptr::null_mut());
            let special = (h.special_name)(*m.current);
            if !special.is_null() {
                crate::text::reovim_text_strlcpy(h.name_buffer, special, l.path_capacity);
            } else {
                (l.home_replace)(
                    ptr::null(),
                    *field::<*mut u8>(*m.current, l.full_name),
                    h.name_buffer,
                    l.path_capacity,
                    true,
                );
            }
            (h.message)(9, h.name_buffer, ptr::null_mut());
            *d.skip_flush = false;
            let mut original = lifecycle::FileStat::default();
            let mut swap = lifecycle::FileStat::default();
            let full = *field::<*mut u8>(*m.current, l.full_name);
            let mtime = reovim_ml_bytes_to_long((*zero).mtime.as_ptr()) as i32;
            if !full.is_null()
                && (l.stat)(full, &mut original)
                && (((l.stat)((*file).name, &mut swap) && original.seconds > swap.seconds)
                    || original.seconds != i64::from(mtime))
            {
                (h.message)(10, ptr::null(), ptr::null_mut());
            }
            (d.ui_flush)();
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
            memfile::reovim_mf_put(file, block, false, false, m.memfile);
            block = ptr::null_mut();
            while (*lines(*m.current, m)).flags & 1 == 0 {
                reovim_ml_delete_current(1, 0, m);
            }
            let full = *field::<*mut u8>(*m.current, l.full_name);
            let original_status = if full.is_null() {
                h.not_done
            } else {
                (h.read_file)(full, 0, 0, i32::MAX, h.read_new)
            };
            if format != 0 {
                (h.set_format)(i32::from(format) - 1);
            }
            if !encoding.is_null() {
                (h.set_encoding)(encoding);
                allocation::reovim_xfree(encoding.cast(), a);
            }
            change::reovim_change_unchanged(*m.current, true, true, h.change);
            let mut number = 1i64;
            let mut pages = 1u32;
            let mut line = 0i32;
            let mut line_count = 0i32;
            let mut index = 0i32;
            let mut errors = 0i32;
            (*state).top = 0;
            (*state).stack = ptr::null_mut();
            (*state).capacity = 0;
            let mut cannot_open = (*field::<*mut u8>(*m.current, l.full_name)).is_null();
            serious = false;
            loop {
                if *h.interrupt {
                    break;
                }
                if !block.is_null() {
                    memfile::reovim_mf_put(file, block, false, false, m.memfile);
                }
                block = memfile::reovim_mf_get(file, number, pages, m.memfile);
                if block.is_null() {
                    if number == 1 {
                        (h.message)(11, (*file).name, ptr::null_mut());
                        break 'recover;
                    }
                    errors += 1;
                    missing(h, &mut line, 0);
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
                            (h.message)(12, ptr::null(), ptr::null_mut());
                        }
                        let entries = ptr::addr_of!((*pointer).entries).cast::<Entry>();
                        if index == 0 && line_count != 0 {
                            for i in 0..(*pointer).count as usize {
                                line_count -= (*entries.add(i)).count;
                            }
                            if line_count != 0 {
                                errors += 1;
                                missing(h, &mut line, 1);
                            }
                        }
                        if (*pointer).count == 0 {
                            missing(h, &mut line, 2);
                            errors += 1;
                        } else if index < i32::from((*pointer).count) {
                            let entry = entries.add(index as usize);
                            if (*entry).number < 0 {
                                if !cannot_open {
                                    line_count = (*entry).count;
                                    let old = (*entry).old_line;
                                    if line_count <= 0
                                        || old < 1
                                        || (h.read_file)(
                                            *field::<*mut u8>(*m.current, l.full_name),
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
                                    missing(h, &mut line, 3);
                                }
                                index += 1;
                                (h.breakcheck)();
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
                                missing(h, &mut line, 4);
                                index = (*stack).index + 1;
                                number = (*stack).number;
                                pages = 1;
                                (*state).top -= 1;
                                (h.breakcheck)();
                                continue;
                            }
                            index = 0;
                            (h.breakcheck)();
                            continue;
                        }
                    } else {
                        let data = (*block).data.cast::<DataBlock>();
                        if (*data).id != DATA {
                            if number == 1 {
                                (h.message)(13, (*file).name, ptr::null_mut());
                                break 'recover;
                            }
                            errors += 1;
                            missing(h, &mut line, 5);
                        } else {
                            let mut damaged = false;
                            let total = pages.wrapping_mul((*file).page_size);
                            if total != (*data).end {
                                missing(h, &mut line, 6);
                                errors += 1;
                                damaged = true;
                                (*data).end = total;
                            }
                            *data.cast::<u8>().add((*data).end as usize - 1) = 0;
                            if i64::from(line_count) != (*data).count {
                                missing(h, &mut line, 7);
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
                                    missing(h, &mut line, 8);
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
                                missing(h, &mut line, 9);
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
                (h.breakcheck)();
            }
            if original_status != 1 || (*lines(*m.current, m)).count != line * 2 + 1 {
                if !((*lines(*m.current, m)).count == 2 && *reovim_ml_get(1, m) == 0) {
                    changed(h);
                }
            } else {
                for n in 1..=line {
                    let text = reovim_ml_get(n, m);
                    let size = reovim_ml_get_length(*m.current, n, m) as usize;
                    let copy = allocation::reovim_xstrnsave(text, size, a);
                    let other = reovim_ml_get(n + line, m);
                    let differs = CStr::from_ptr(copy.cast()) != CStr::from_ptr(other.cast());
                    allocation::reovim_xfree(copy.cast(), a);
                    if differs {
                        changed(h);
                        break;
                    }
                }
            }
            while (*lines(*m.current, m)).count > line && (*lines(*m.current, m)).flags & 1 == 0 {
                reovim_ml_delete_current((*lines(*m.current, m)).count, 0, m);
            }
            *field::<i32>(*m.current, l.flags) |= h.recovered_flag;
            (h.check_cursor)(*(*l.window).current_win);
            *d.skip_flush = !*h.interrupt;
            *h.recovery = false;
            if *h.interrupt {
                (h.message)(14, ptr::null(), ptr::null_mut());
            } else if errors != 0 {
                *l.no_wait += 1;
                (h.kind)(0);
                (h.message)(15, ptr::null(), ptr::null_mut());
                *l.no_wait -= 1;
                (h.message)(16, ptr::null(), ptr::null_mut());
            } else {
                (h.kind)(1);
                (h.message)(
                    if *field::<i32>(*m.current, l.changed) != 0 {
                        17
                    } else {
                        18
                    },
                    ptr::null(),
                    ptr::null_mut(),
                );
                (h.message)(19, ptr::null(), ptr::null_mut());
                if lifecycle::reovim_storage_process_running(zero, used, d.lifecycle) != 0 {
                    (h.message)(20, ptr::null(), zero);
                }
                if !(h.external_messages)() {
                    (h.message)(21, ptr::null(), ptr::null_mut());
                }
                *h.command_row = *h.message_row;
            }
            (h.redraw)();
        }
        *d.skip_flush = false;
        allocation::reovim_xfree(used.cast(), a);
        *h.recovery = false;
        if !file.is_null() {
            if !block.is_null() {
                memfile::reovim_mf_put(file, block, false, false, m.memfile);
            }
            memfile::reovim_mf_close(file, false, m.memfile);
        }
        if !temporary.is_null() {
            allocation::reovim_xfree((*lines(temporary, m)).stack.cast(), a);
            allocation::reovim_xfree(temporary, a);
        }
        if serious && called_main {
            lifecycle::reovim_storage_close(*m.current, 1, d.lifecycle);
        } else {
            (h.post_event)(0, *m.current);
            (h.post_event)(1, *m.current);
        }
    }
}
