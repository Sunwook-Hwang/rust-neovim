//! Swap recovery walks borrowed block trees and appends directly through Rust memline.
use super::{
    discovery, lifecycle,
    native::{self, RecoveryAutocmd, RecoveryMarker, RecoveryMessage, RecoveryMsgKind},
    *,
};
use crate::storage::{buffer, change};
use core::ffi::CStr;
use memfile::{BlockId, BlockNr, MemFile, OpenMode};
use reovim_base::buffer_store::BufferNumber;
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, buf};
use std::ffi::CString;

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

/// Appends `text` below `line`, which then is the new line.
fn append(line: &mut i32, text: &CStr) {
    let n = *line;
    *line = n.saturating_add(1);
    append_read_line(n, text.to_bytes_with_nul(), true);
}

fn missing(line: &mut i32, marker: RecoveryMarker) {
    append(line, marker.as_cstr());
}

fn changed() {
    change::reovim_change_internal(reovim_base::live_state::current_buffer_ptr());
    buffer::reovim_buffer_increment_tick(reovim_base::live_state::current_buffer_ptr());
}

fn current_buffer<'a>() -> LiveBuffer<'a> {
    crate::value::window::host::curbuf_live().expect("live curbuf")
}

fn current_buffer_mut<'a>() -> LiveBufferMut<'a> {
    crate::value::window::host::curbuf_live_mut().expect("live curbuf")
}

fn current_is_empty() -> bool {
    current_buffer().has_no_lines()
}

/// The full name of the file that is recovered.
fn original_name() -> Option<CString> {
    let buffer = current_buffer();
    buffer
        .has_text(buf::FULL_NAME)
        .then(|| CString::new(buffer.read_cstr_bytes(buf::FULL_NAME)).unwrap_or_default())
}

/// The swap file to recover from, chosen by the user if there are several.
fn choose_swap_file(check_extension: bool) -> Option<SwapChoice> {
    let buffer = BufferNumber::of(current_buffer());
    let name = CString::new(current_buffer().read_cstr_bytes(buf::FNAME)).unwrap_or_default();
    if check_extension && is_direct_swap_extension(name.to_bytes()) {
        return Some(SwapChoice { name, direct: true });
    }
    let find = |listing, ordinal, chosen: &mut Option<CString>| {
        discovery::reovim_storage_find_recovery(Some(&name), listing, None, ordinal, chosen)
    };
    let mut chosen = None;
    let count = find(false, 0, &mut chosen);
    if count == 0 {
        native::recovery_message(RecoveryMessage::NoSwapFileFound(&name));
        return None;
    }
    let ordinal = if count == 1 {
        1
    } else {
        find(true, 0, &mut chosen);
        if !native::recovery_external() {
            native::recovery_message(RecoveryMessage::Newline);
        }
        let ordinal = native::recovery_choose();
        // Code that ran while the user was asked can have wiped the buffer out or renamed it: the
        // swap files are not the ones of the current file then. nvim looks for a freed name.
        let live = buffer.get()?;
        if live.read_cstr_bytes(buf::FNAME) != name.to_bytes() {
            return None;
        }
        ordinal
    };
    if !(1..=count).contains(&ordinal) {
        return None;
    }
    find(false, ordinal, &mut chosen);
    chosen.map(|name| SwapChoice {
        name,
        direct: false,
    })
}

struct SwapChoice {
    name: CString,
    /// The swap file itself was edited, so the name of the original file is in it.
    direct: bool,
}

/// Locks block `number`. Nothing but the recovery uses `file`, so the blocks stay locked.
fn get_block(file: &mut MemFile, number: i64, pages: u32) -> Option<BlockId> {
    file.get(BlockNr(number), pages).unwrap_or_else(|error| {
        error.report();
        None
    })
}

fn open_swap_file(name: &CStr) -> Option<MemFile> {
    let file = MemFile::open(
        Some(crate::storage::memfile::swap_names(name.to_owned())),
        OpenMode::Recover,
    );
    if file.is_err() {
        native::recovery_message(RecoveryMessage::CannotOpen(name));
    }
    file.ok()
}

/// Reads block 0 and takes the page size from it; `None` after a message if the file is not usable.
fn read_header(file: &mut MemFile, name: &CStr) -> Option<ZeroBlock> {
    file.set_page_size(1048);
    native::recovery_kind(RecoveryMsgKind::Error);
    let header = get_block(file, 0, 1);
    let Some(mut zero) = header.and_then(|id| ZeroBlock::read(file.block(id).data())) else {
        native::recovery_message(RecoveryMessage::UnableToReadBlock0(name));
        return None;
    };
    if zero.version[..7] == *b"VIM 3.0" {
        native::recovery_message(RecoveryMessage::Vim30(name));
        return None;
    }
    if !zero_block_has_valid_id(&zero) {
        native::recovery_message(RecoveryMessage::NotSwapFile(name));
        return None;
    }
    if zero_block_magic_wrong(&zero) != 0 {
        native::recovery_message(RecoveryMessage::CannotUseOnComputer {
            name,
            block: &mut zero,
        });
        return None;
    }
    let page_size = le4_to_long(zero.page_size) as u32;
    if page_size != file.page_size() && !file.adopt_page_size(page_size) {
        native::recovery_message(RecoveryMessage::PageSizeTooSmall(name));
        return None;
    }
    Some(zero)
}

/// Gives the current buffer the name of the original file that is in block 0.
fn use_name_in_header(zero: &ZeroBlock) -> bool {
    let mut expanded = vec![0u8; lifecycle::PATH_CAPACITY];
    native::expand(
        &CString::new(zero.file_name()).unwrap_or_default(),
        &mut expanded,
    );
    CStr::from_bytes_until_nul(&expanded)
        .is_ok_and(|name| native::recovery_name(current_buffer(), name) != 0)
}

fn show_file_names(swap: &CStr, zero: &ZeroBlock) {
    native::recovery_kind(RecoveryMsgKind::Warning);
    reovim_base::editor_globals::set_msg_ext_skip_flush(true);
    native::recovery_message(RecoveryMessage::UsingSwapFile(&native::home_name(swap)));
    let original = native::special_name(current_buffer())
        .unwrap_or_else(|| native::home_name(&original_name().unwrap_or_default()));
    native::recovery_message(RecoveryMessage::OriginalFile(&original));
    reovim_base::editor_globals::set_msg_ext_skip_flush(false);
    let mtime = i64::from(le4_to_long(zero.mtime) as i32);
    if let Some(original) = original_name().as_deref().and_then(native::storage_stat)
        && (native::storage_stat(swap).is_some_and(|swap| original.seconds > swap.seconds)
            || original.seconds != mtime)
    {
        native::recovery_message(RecoveryMessage::OriginalFileChanged);
    }
    native::ui_flush();
}

/// The place in the tree of blocks, and what was found there so far.
struct TreeWalk<'a> {
    file: &'a mut MemFile,
    name: &'a CStr,
    /// Pointer blocks above the current block and the entry taken in each.
    stack: Vec<(i64, i32)>,
    number: i64,
    pages: u32,
    /// The entry to use next if the current block is a pointer block.
    index: i32,
    /// How many lines the pointer block above says there are.
    line_count: i32,
    /// The last line that was added.
    line: i32,
    errors: i32,
    /// The original file cannot be read.
    cannot_open: bool,
}

impl TreeWalk<'_> {
    fn error(&mut self, marker: RecoveryMarker) {
        self.errors += 1;
        missing(&mut self.line, marker);
    }

    /// Adds the lines of all blocks to the current buffer. Returns false after a message if there is
    /// nothing to recover from.
    fn run(&mut self) -> bool {
        while !reovim_base::editor_globals::got_int() {
            let block = get_block(self.file, self.number, self.pages);
            let pointer = block
                .and_then(|id| PointerHeader::read(self.file.block(id).data()))
                .filter(|header| header.id == POINTER);
            match (block, pointer) {
                (None, _) => {
                    if self.number == 1 {
                        native::recovery_message(RecoveryMessage::UnableToReadBlock1(self.name));
                        return false;
                    }
                    self.error(RecoveryMarker::ManyLinesMissing);
                }
                (Some(id), Some(header)) => {
                    if self.pointer_block(id, header) {
                        native::line_breakcheck();
                        continue;
                    }
                }
                (Some(id), None) => {
                    if !self.data_block(id) {
                        return false;
                    }
                }
            }
            let Some((number, index)) = self.stack.pop() else {
                break;
            };
            self.number = number;
            self.index = index + 1;
            self.pages = 1;
            native::line_breakcheck();
        }
        true
    }

    fn entry(&self, id: BlockId, index: i32) -> Option<Entry> {
        let at = mem::offset_of!(PointerBlock, entries) + index as usize * mem::size_of::<Entry>();
        let bytes = self.file.block(id).data().get(at..)?;
        bytes.first_chunk().map(Entry::read)
    }

    /// Goes on with entry `self.index` of a pointer block; false if it has no such entry.
    fn pointer_block(&mut self, id: BlockId, mut header: PointerHeader) -> bool {
        let room = self.file.page_size() as usize - mem::offset_of!(PointerBlock, entries);
        let maximum = (room / mem::size_of::<Entry>()) as u16;
        if header.maximum != maximum || header.count > maximum {
            header.maximum = maximum;
            header.count = header.count.min(maximum);
            // The block is looked at again after each of its entries.
            header.write(self.file.block_mut(id).data_mut());
            native::recovery_message(RecoveryMessage::PointerBlockCorrupted);
        }
        let count = i32::from(header.count);
        if self.index == 0 && self.line_count != 0 {
            self.line_count = (0..count)
                .filter_map(|i| self.entry(id, i))
                .fold(self.line_count, |rest, entry| {
                    rest.wrapping_sub(entry.count)
                });
            if self.line_count != 0 {
                self.error(RecoveryMarker::LineCountWrong);
            }
        }
        if count == 0 {
            self.error(RecoveryMarker::EmptyBlock);
            return false;
        }
        if self.index >= count {
            return false;
        }
        let Some(entry) = self.entry(id, self.index) else {
            return false;
        };
        if entry.number < 0 {
            self.original_lines(id, count, entry);
            self.index += 1;
            return true;
        }
        self.line_count = entry.count;
        let pages = entry.pages as u32;
        // As in nvim the largest number gets past this; there is no such block then.
        let end = entry.number.wrapping_add(i64::from(pages));
        // A block that is below itself has no end: nvim goes round until its memory is full.
        let below_itself = entry.number == self.number
            || self.stack.iter().any(|&(above, _)| above == entry.number);
        if below_itself
            || pages < 1
            || end > self.file.block_count() + 1
            || pages.checked_mul(self.file.page_size()).is_none()
        {
            self.error(RecoveryMarker::IllegalBlockNumber);
            self.index += 1;
            self.pages = 1;
            return true;
        }
        self.stack.push((self.number, self.index));
        self.number = entry.number;
        self.pages = pages;
        self.index = 0;
        true
    }

    /// Reads lines that are only in the original file: those of `entry`, which is at `self.index`,
    /// and of the entries that continue it. Every read starts at the top of the file, so they are
    /// read at once; what stops the read stops it for each of them.
    fn original_lines(&mut self, id: BlockId, count: i32, entry: Entry) {
        let first = self.index;
        if !self.cannot_open {
            self.line_count = entry.count;
            while self.index + 1 < count
                && let Some(next) = self.entry(id, self.index + 1)
                && next.number < 0
                && next.count > 0
                && i64::from(next.old_line)
                    == i64::from(entry.old_line) + i64::from(self.line_count)
                && let Some(together) = self.line_count.checked_add(next.count)
            {
                self.line_count = together;
                self.index += 1;
            }
            self.cannot_open = self.line_count <= 0
                || entry.old_line < 1
                || native::recovery_read(
                    original_name().as_deref(),
                    self.line,
                    entry.old_line - 1,
                    self.line_count,
                    0,
                ) != 1;
            if !self.cannot_open {
                // nvim ends when the count of a damaged entry is too large to add.
                self.line = self.line.saturating_add(self.line_count);
            }
        }
        if self.cannot_open {
            for _ in first..=self.index {
                self.error(RecoveryMarker::LinesMissing);
            }
        }
    }

    /// Adds the lines of a block that is no pointer block. Returns false after a message if this is
    /// block 1 and not a data block either.
    fn data_block(&mut self, id: BlockId) -> bool {
        let header = DataHeader::read(self.file.block(id).data());
        let Some(mut header) = header.filter(|header| header.id == DATA) else {
            if self.number == 1 {
                native::recovery_message(RecoveryMessage::Block1IdWrong(self.name));
                return false;
            }
            self.error(RecoveryMarker::BlockMissing);
            return true;
        };
        let total = self.pages.wrapping_mul(self.file.page_size());
        let mut damaged = false;
        if total != header.end {
            self.error(RecoveryMarker::LinesMessedUp);
            damaged = true;
            // The block is looked at again if another entry names it too.
            header.end = total;
            header.write(self.file.block_mut(id).data_mut());
        }
        if i64::from(self.line_count) != header.count {
            self.error(RecoveryMarker::LinesInsertedDeleted);
            damaged = true;
        }
        let data = self.file.block_mut(id).data_mut();
        // The block is shorter than `total` if another entry gave it fewer pages.
        let end = data.len().min(total as usize);
        let data = &mut data[..end];
        // Every line ends in the block, whatever is in it.
        if let Some(last) = data.last_mut() {
            *last = 0;
        }
        let indices = mem::offset_of!(DataBlock, indices);
        let mut questions = false;
        for i in 0..usize::try_from(header.count).unwrap_or(0) {
            let at = indices + i * mem::size_of::<u32>();
            let slot = data.get(at..).and_then(<[u8]>::first_chunk);
            let Some(slot) = slot.filter(|_| at < header.start as usize) else {
                self.errors += 1;
                missing(&mut self.line, RecoveryMarker::MayBeMissing);
                break;
            };
            let start = (u32::from_ne_bytes(*slot) & MASK) as usize;
            let text = data
                .get(start..)
                .filter(|_| start > indices)
                .and_then(|text| CStr::from_bytes_until_nul(text).ok());
            if text.is_none() {
                self.errors += 1;
                if questions {
                    continue;
                }
            }
            questions = text.is_none();
            append(&mut self.line, text.unwrap_or(c"???"));
        }
        if damaged {
            missing(&mut self.line, RecoveryMarker::End);
        }
        true
    }
}

/// Whether the recovered lines differ from those of the original file, which are below them.
fn differs_from_original(lines: i32) -> bool {
    let mut buf = current_buffer_mut();
    // The second line of a pair can take the place of the first one in memory.
    let mut recovered = Vec::new();
    (1..=lines).any(|n| {
        recovered.clear();
        recovered.extend_from_slice(line_text(&ml_get_line_bytes(&mut buf, n)));
        recovered != line_text(&ml_get_line_bytes(&mut buf, n + lines))
    })
}

fn show_result(errors: i32, zero: &ZeroBlock, swap: &CStr) {
    if reovim_base::editor_globals::got_int() {
        native::recovery_message(RecoveryMessage::Interrupted);
        return;
    }
    if errors != 0 {
        reovim_base::editor_globals::adjust_no_wait_return(1);
        native::recovery_kind(RecoveryMsgKind::Error);
        native::recovery_message(RecoveryMessage::ErrorsDetectedHeader);
        reovim_base::editor_globals::adjust_no_wait_return(-1);
        native::recovery_message(RecoveryMessage::ErrorsDetectedFooter);
        return;
    }
    native::recovery_kind(RecoveryMsgKind::Warning);
    native::recovery_message(if current_buffer().read(buf::CHANGED) != 0 {
        RecoveryMessage::CompletedModified
    } else {
        RecoveryMessage::CompletedUnchanged
    });
    native::recovery_message(RecoveryMessage::DeleteSwapHint);
    if lifecycle::reovim_storage_process_running(zero, Some(swap)) != 0 {
        native::recovery_message(RecoveryMessage::ProcessStillRunning(zero));
    }
    if !native::recovery_external() {
        native::recovery_message(RecoveryMessage::TrailingBlankLines);
    }
    reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
}

/// Replaces the text of the current buffer with that of its swap file. Returns false after a message
/// if there is no usable swap file.
fn recover(check_extension: bool) -> bool {
    let Some(SwapChoice { name: swap, direct }) = choose_swap_file(check_extension) else {
        return false;
    };
    let open_buffer = !current_buffer().is_loaded();
    if open_buffer && !lifecycle::open(&mut current_buffer_mut()) {
        native::getout(1);
    }
    let recovered = open_swap_file(&swap).is_some_and(|mut file| {
        let recovered = recover_from(&mut file, &swap, direct);
        if let Err(error) = crate::storage::memfile::close(file, false) {
            error.report();
        }
        recovered
    });
    if !recovered && open_buffer {
        lifecycle::close(&mut current_buffer_mut(), true);
    }
    recovered
}

/// Returns false after a message if `file` is not a swap file that can be used.
fn recover_from(file: &mut MemFile, swap: &CStr, direct: bool) -> bool {
    let Some(zero) = read_header(file, swap) else {
        return false;
    };
    if direct && !use_name_in_header(&zero) {
        return false;
    }
    show_file_names(swap, &zero);
    while !current_is_empty() {
        reovim_ml_delete_current(1, 0);
    }
    // The original file is read first, to see at the end whether the recovered text differs.
    let original_status = original_name().map_or(2, |name| {
        native::recovery_read(Some(&name), 0, 0, i32::MAX, 1)
    });
    let format = zero.filename[898] & 3;
    if format != 0 {
        native::recovery_format(i32::from(format) - 1);
    }
    if let Some(encoding) = extract_encoding_trailer(&zero.filename) {
        native::recovery_encoding(&CString::new(encoding).unwrap_or_default());
    }
    crate::value::window::host::unchanged_buffer(current_buffer());
    let mut walk = TreeWalk {
        file,
        name: swap,
        stack: Vec::new(),
        number: 1,
        pages: 1,
        index: 0,
        line_count: 0,
        line: 0,
        errors: 0,
        cannot_open: original_name().is_none(),
    };
    if !walk.run() {
        return true;
    }
    let TreeWalk { line, errors, .. } = walk;
    let count = current_buffer().line_count();
    if original_status != 1 || count != line.wrapping_mul(2).wrapping_add(1) {
        if !(count == 2 && reovim_ml_length(1) == 0) {
            changed();
        }
    } else if differs_from_original(line) {
        changed();
    }
    while current_buffer().line_count() > line && !current_is_empty() {
        reovim_ml_delete_current(current_buffer().line_count(), 0);
    }
    let mut buffer = current_buffer_mut();
    let flags = buffer.read(buf::FLAGS);
    buffer.write(buf::FLAGS, flags | 1);
    crate::value::window::host::check_cursor_live(
        crate::value::window::host::curwin_live().expect("live curwin"),
    );
    reovim_base::editor_globals::set_msg_ext_skip_flush(!reovim_base::editor_globals::got_int());
    reovim_base::editor_globals::set_recoverymode(false);
    show_result(errors, &zero, swap);
    native::recovery_redraw();
    true
}

pub(crate) fn reovim_storage_recover(check_extension: bool) {
    reovim_base::editor_globals::set_recoverymode(true);
    let had_text = current_buffer().is_loaded();
    let recovered = recover(check_extension);
    reovim_base::editor_globals::set_msg_ext_skip_flush(false);
    reovim_base::editor_globals::set_recoverymode(false);
    if recovered || had_text {
        native::recovery_post(RecoveryAutocmd::BufReadPost, current_buffer());
        native::recovery_post(RecoveryAutocmd::BufWinEnter, current_buffer());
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
