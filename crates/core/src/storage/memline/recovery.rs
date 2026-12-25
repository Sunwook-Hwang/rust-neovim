//! Swap recovery walks borrowed block trees and appends directly through Rust memline.
use super::{
    discovery, lifecycle,
    native::{self, RecoveryAutocmd, RecoveryMarker, RecoveryMessage, RecoveryMsgKind},
    *,
};
use crate::{
    allocation,
    storage::{buffer, change},
};
use core::ffi::CStr;
use reovim_base::arena::BufferId;
use reovim_base::typed_refs::buf;

#[inline]
fn extract_encoding_trailer(filename: &[u8; 900]) -> Option<&[u8]> {
    if filename[898] & 8 == 0 {
        return None;
    }
    let prefix = &filename[..898];
    let start = prefix.iter().rposition(|&b| b == 0).map_or(0, |i| i + 1);
    Some(&prefix[start..])
}

#[inline]
fn is_direct_swap_extension(name: &[u8]) -> bool {
    let Some(tail) = name.len().checked_sub(4).map(|i| &name[i..]) else {
        return false;
    };
    tail[0] == b'.'
        && tail[1].eq_ignore_ascii_case(&b's')
        && (b'a'..=b'w').contains(&tail[2].to_ascii_lowercase())
        && tail[3].is_ascii_alphabetic()
}

fn missing(line: &mut i32, marker: RecoveryMarker) {
    // SAFETY: Appends a static NUL-terminated recovery placeholder line to the current buffer.
    unsafe {
        let n = *line;
        *line += 1;
        reovim_ml_append_current(n, marker.as_cstr().as_ptr().cast_mut().cast(), 0, 1);
    }
}
fn changed() {
    // SAFETY: Marks the live current buffer changed and increments its changedtick on the main thread.
    unsafe {
        change::reovim_change_internal(reovim_base::live_state::current_buffer_ptr());
        buffer::reovim_buffer_increment_tick(reovim_base::live_state::current_buffer_ptr());
    }
}
pub(crate) fn reovim_storage_recover(check_extension: bool) {
    // SAFETY: Runs on the main thread with a live current buffer and Neovim memline/memfile invariants.
    unsafe {
        let mut temporary_buf: Option<BufferId> = None;
        let mut temporary = ptr::null_mut();
        let mut file = ptr::null_mut();
        let mut used = ptr::null_mut();
        let mut block: *mut Block = ptr::null_mut();
        let mut serious = true;
        reovim_base::editor_globals::set_recoverymode(true);
        let called_main = (*lines(reovim_base::live_state::current_buffer_ptr()))
            .file
            .is_null();
        'recover: {
            let mut name = crate::value::window::host::curbuf_live()
                .expect("live curbuf")
                .read(buf::FNAME);
            if name.is_null() {
                name = c"".as_ptr().cast_mut().cast();
            }
            let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
            let direct = check_extension && is_direct_swap_extension(name_bytes);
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
                    native::recovery_message(RecoveryMessage::NoSwapFileFound(CStr::from_ptr(
                        name.cast(),
                    )));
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
                        native::recovery_message(RecoveryMessage::Newline);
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
                && lifecycle::reovim_storage_open(reovim_base::live_state::current_buffer_ptr())
                    == 0
            {
                native::getout(1);
            }
            temporary = temporary_buf.insert(BufferId::alloc()).as_ptr();
            let state = lines(temporary);
            (*state).capacity = 0;
            (*state).stack = ptr::null_mut();
            (*state).top = 0;
            (*state).number = 0;
            (*state).byte_offset = 0;
            (*state).locked = ptr::null_mut();
            let copy = allocation::reovim_xstrdup(used);
            file = memfile::reovim_mf_open(used, 0i32);
            used = copy;
            if file.is_null() || (*file).fd < 0 {
                native::recovery_message(RecoveryMessage::CannotOpen(CStr::from_ptr(used.cast())));
                break 'recover;
            }
            (*state).file = file;
            (*file).page_size = 1048u32;
            let file_name = if (*file).name.is_null() {
                c""
            } else {
                CStr::from_ptr((*file).name.cast())
            };
            native::recovery_kind(RecoveryMsgKind::Error);
            block = memfile::reovim_mf_get(file, 0, 1);
            if block.is_null() {
                native::recovery_message(RecoveryMessage::UnableToReadBlock0(file_name));
                break 'recover;
            }
            let mut zero: *mut ZeroBlock = (*block).data.cast();
            if (&(*zero).version)[..7] == *b"VIM 3.0" {
                native::recovery_message(RecoveryMessage::Vim30(file_name));
                break 'recover;
            }
            if !zero_block_has_valid_id(&*zero) {
                native::recovery_message(RecoveryMessage::NotSwapFile(file_name));
                break 'recover;
            }
            if zero_block_magic_wrong(&*zero) != 0 {
                native::recovery_message(RecoveryMessage::CannotUseOnComputer {
                    name: file_name,
                    block: &mut *zero,
                });
                break 'recover;
            }
            let page = le4_to_long((*zero).page_size) as u32;
            if (*file).page_size != page {
                let previous = (*file).page_size;
                memfile::reovim_mf_page_size(file, page);
                if (*file).page_size < previous {
                    native::recovery_message(RecoveryMessage::PageSizeTooSmall(file_name));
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
                let name_buf = core::slice::from_raw_parts_mut(
                    native::NameBuff.get().cast::<u8>(),
                    lifecycle::PATH_CAPACITY,
                );
                native::expand(CStr::from_ptr((*zero).filename.as_ptr().cast()), name_buf);
                let cur_buf = crate::value::window::host::curbuf_live().expect("live curbuf");
                if native::recovery_name(
                    cur_buf,
                    CStr::from_ptr(native::NameBuff.get().cast_const().cast()),
                ) == 0
                {
                    break 'recover;
                }
            }
            native::recovery_kind(RecoveryMsgKind::Warning);
            reovim_base::editor_globals::set_msg_ext_skip_flush(true);
            crate::environment::home::home_replace_c(
                ptr::null(),
                (*file).name,
                native::NameBuff.get().cast::<u8>(),
                lifecycle::PATH_CAPACITY,
                true,
            );
            native::recovery_message(RecoveryMessage::UsingSwapFile(CStr::from_ptr(
                native::NameBuff.get().cast_const().cast(),
            )));
            let special = native::recovery_special(reovim_base::live_state::current_buffer_ptr());
            if !special.is_null() {
                crate::text::reovim_text_strlcpy(
                    native::NameBuff.get().cast::<u8>(),
                    special,
                    lifecycle::PATH_CAPACITY,
                );
            } else {
                let cur_buf = crate::value::window::host::curbuf_live().expect("live curbuf");
                crate::environment::home::home_replace_c(
                    ptr::null(),
                    cur_buf.read(buf::FULL_NAME).cast_const(),
                    native::NameBuff.get().cast::<u8>(),
                    lifecycle::PATH_CAPACITY,
                    true,
                );
            }
            native::recovery_message(RecoveryMessage::OriginalFile(CStr::from_ptr(
                native::NameBuff.get().cast_const().cast(),
            )));
            reovim_base::editor_globals::set_msg_ext_skip_flush(false);
            let full = crate::value::window::host::curbuf_live()
                .expect("live curbuf")
                .read(buf::FULL_NAME);
            let mtime = le4_to_long((*zero).mtime) as i32;
            if let Some(original) = (!full.is_null())
                .then(|| CStr::from_ptr(full.cast()))
                .and_then(super::native::storage_stat)
                && ((super::native::storage_stat(CStr::from_ptr((*file).name.cast()))
                    .is_some_and(|swap| original.seconds > swap.seconds))
                    || original.seconds != i64::from(mtime))
            {
                native::recovery_message(RecoveryMessage::OriginalFileChanged);
            }
            native::ui_flush();
            let format = (*zero).filename[898] & 3;
            let encoding = extract_encoding_trailer(&(*zero).filename).map(|enc| {
                let mut v = Vec::with_capacity(enc.len() + 1);
                v.extend_from_slice(enc);
                v.push(0);
                v
            });
            memfile::reovim_mf_put(file, block, false, false);
            block = ptr::null_mut();
            while !(*lines(reovim_base::live_state::current_buffer_ptr())).has_no_lines() {
                reovim_ml_delete_current(1, 0);
            }
            let full = crate::value::window::host::curbuf_live()
                .expect("live curbuf")
                .read(buf::FULL_NAME);
            let original_status = if full.is_null() {
                2i32
            } else {
                native::recovery_read(Some(CStr::from_ptr(full.cast())), 0, 0, i32::MAX, 1i32)
            };
            if format != 0 {
                native::recovery_format(i32::from(format) - 1);
            }
            if let Some(enc) = encoding {
                native::recovery_encoding(CStr::from_ptr(enc.as_ptr().cast()));
            }
            change::reovim_change_unchanged(
                reovim_base::live_state::current_buffer_ptr(),
                true,
                true,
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
            let mut cannot_open = crate::value::window::host::curbuf_live()
                .expect("live curbuf")
                .read(buf::FULL_NAME)
                .is_null();
            serious = false;
            loop {
                if reovim_base::editor_globals::got_int() {
                    break;
                }
                if !block.is_null() {
                    memfile::reovim_mf_put(file, block, false, false);
                }
                block = memfile::reovim_mf_get(file, number, pages);
                if block.is_null() {
                    if number == 1 {
                        native::recovery_message(RecoveryMessage::UnableToReadBlock1(file_name));
                        break 'recover;
                    }
                    errors += 1;
                    missing(&mut line, RecoveryMarker::ManyLinesMissing);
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
                            native::recovery_message(RecoveryMessage::PointerBlockCorrupted);
                        }
                        let entries = ptr::addr_of!((*pointer).entries).cast::<Entry>();
                        if index == 0 && line_count != 0 {
                            for i in 0..(*pointer).count as usize {
                                line_count -= (*entries.add(i)).count;
                            }
                            if line_count != 0 {
                                errors += 1;
                                missing(&mut line, RecoveryMarker::LineCountWrong);
                            }
                        }
                        if (*pointer).count == 0 {
                            missing(&mut line, RecoveryMarker::EmptyBlock);
                            errors += 1;
                        } else if index < i32::from((*pointer).count) {
                            let entry = entries.add(index as usize);
                            if (*entry).number < 0 {
                                let first = index;
                                if !cannot_open {
                                    line_count = (*entry).count;
                                    let old = (*entry).old_line;
                                    // Every read starts at the top of the original file, so
                                    // entries that continue each other there are read at once. What
                                    // stops the read stops it for each of them.
                                    while index + 1 < i32::from((*pointer).count) {
                                        let next = entries.add(index as usize + 1);
                                        if (*next).number >= 0
                                            || (*next).count <= 0
                                            || i64::from((*next).old_line)
                                                != i64::from(old) + i64::from(line_count)
                                        {
                                            break;
                                        }
                                        line_count += (*next).count;
                                        index += 1;
                                    }
                                    let full = crate::value::window::host::curbuf_live()
                                        .expect("live curbuf")
                                        .read(buf::FULL_NAME)
                                        .cast_const();
                                    if line_count <= 0
                                        || old < 1
                                        || native::recovery_read(
                                            (!full.is_null()).then(|| CStr::from_ptr(full.cast())),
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
                                    for _ in first..=index {
                                        errors += 1;
                                        missing(&mut line, RecoveryMarker::LinesMissing);
                                    }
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
                                missing(&mut line, RecoveryMarker::IllegalBlockNumber);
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
                                native::recovery_message(RecoveryMessage::Block1IdWrong(file_name));
                                break 'recover;
                            }
                            errors += 1;
                            missing(&mut line, RecoveryMarker::BlockMissing);
                        } else {
                            let mut damaged = false;
                            let total = pages.wrapping_mul((*file).page_size);
                            if total != (*data).end {
                                missing(&mut line, RecoveryMarker::LinesMessedUp);
                                errors += 1;
                                damaged = true;
                                (*data).end = total;
                            }
                            *data.cast::<u8>().add((*data).end as usize - 1) = 0;
                            if i64::from(line_count) != (*data).count {
                                missing(&mut line, RecoveryMarker::LinesInsertedDeleted);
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
                                    missing(&mut line, RecoveryMarker::MayBeMissing);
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
                                missing(&mut line, RecoveryMarker::End);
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
            if original_status != 1
                || (*lines(reovim_base::live_state::current_buffer_ptr())).count() != line * 2 + 1
            {
                if !((*lines(reovim_base::live_state::current_buffer_ptr())).count() == 2
                    && *reovim_ml_get(1) == 0)
                {
                    changed();
                }
            } else {
                let mut line_copy = Vec::new();
                for n in 1..=line {
                    let text = reovim_ml_get(n);
                    let size =
                        reovim_ml_get_length(reovim_base::live_state::current_buffer_ptr(), n)
                            as usize;
                    line_copy.clear();
                    line_copy.extend_from_slice(core::slice::from_raw_parts(text, size));
                    let first_nul = line_copy
                        .iter()
                        .position(|&b| b == 0)
                        .unwrap_or(line_copy.len());
                    let other = reovim_ml_get(n + line);
                    let differs =
                        &line_copy[..first_nul] != CStr::from_ptr(other.cast()).to_bytes();
                    if differs {
                        changed();
                        break;
                    }
                }
            }
            while (*lines(reovim_base::live_state::current_buffer_ptr())).count() > line
                && !(*lines(reovim_base::live_state::current_buffer_ptr())).has_no_lines()
            {
                reovim_ml_delete_current(
                    (*lines(reovim_base::live_state::current_buffer_ptr())).count(),
                    0,
                );
            }
            let mut cur_buf = crate::value::window::host::curbuf_live_mut().expect("live curbuf");
            let flags = cur_buf.read(buf::FLAGS);
            cur_buf.write(buf::FLAGS, flags | 1i32);
            native::check_cursor(*crate::value::window::host::current_win());
            let got_int = reovim_base::editor_globals::got_int();
            reovim_base::editor_globals::set_msg_ext_skip_flush(!got_int);
            reovim_base::editor_globals::set_recoverymode(false);
            if got_int {
                native::recovery_message(RecoveryMessage::Interrupted);
            } else if errors != 0 {
                reovim_base::editor_globals::adjust_no_wait_return(1);
                native::recovery_kind(RecoveryMsgKind::Error);
                native::recovery_message(RecoveryMessage::ErrorsDetectedHeader);
                reovim_base::editor_globals::adjust_no_wait_return(-1);
                native::recovery_message(RecoveryMessage::ErrorsDetectedFooter);
            } else {
                native::recovery_kind(RecoveryMsgKind::Warning);
                native::recovery_message(
                    if crate::value::window::host::curbuf_live()
                        .expect("live curbuf")
                        .read(buf::CHANGED)
                        != 0
                    {
                        RecoveryMessage::CompletedModified
                    } else {
                        RecoveryMessage::CompletedUnchanged
                    },
                );
                native::recovery_message(RecoveryMessage::DeleteSwapHint);
                if lifecycle::reovim_storage_process_running(
                    &*zero,
                    (!used.is_null()).then(|| CStr::from_ptr(used.cast())),
                ) != 0
                {
                    native::recovery_message(RecoveryMessage::ProcessStillRunning(&*zero));
                }
                if !native::recovery_external() {
                    native::recovery_message(RecoveryMessage::TrailingBlankLines);
                }
                reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
            }
            native::recovery_redraw();
        }
        reovim_base::editor_globals::set_msg_ext_skip_flush(false);
        allocation::reovim_xfree(used.cast());
        reovim_base::editor_globals::set_recoverymode(false);
        if !file.is_null() {
            if !block.is_null() {
                memfile::reovim_mf_put(file, block, false, false);
            }
            memfile::reovim_mf_close(file, false);
        }
        if !temporary.is_null() {
            allocation::reovim_xfree((*lines(temporary)).stack.cast());
        }
        if let Some(buffer) = temporary_buf {
            buffer.free();
        }
        if serious && called_main {
            lifecycle::reovim_storage_close(reovim_base::live_state::current_buffer_ptr(), 1);
        } else {
            let cur_buf = crate::value::window::host::curbuf_live().expect("live curbuf");
            native::recovery_post(RecoveryAutocmd::BufReadPost, cur_buf);
            let cur_buf = crate::value::window::host::curbuf_live().expect("live curbuf");
            native::recovery_post(RecoveryAutocmd::BufWinEnter, cur_buf);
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

    #[test]
    fn direct_swap_extension_and_recovery_markers_match_contract() {
        assert!(is_direct_swap_extension(b".foo.swp"));
        assert!(is_direct_swap_extension(b"foo.SWA"));
        assert!(is_direct_swap_extension(b".saa"));
        assert!(!is_direct_swap_extension(b".foo.sxp"));
        assert!(!is_direct_swap_extension(b".foo.sw1"));
        assert!(!is_direct_swap_extension(b"swp"));

        assert_eq!(
            RecoveryMarker::ManyLinesMissing.as_cstr(),
            c"???MANY LINES MISSING"
        );
        assert_eq!(RecoveryMarker::End.as_cstr(), c"???END");
    }
}
