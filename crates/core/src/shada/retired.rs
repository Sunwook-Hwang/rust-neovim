//! Direct C entry points and host layouts for retired `shada.c`.
use super::{
    Host, KeyDict__shada_buflist_item_get_field, KeyDict__shada_mark_get_field,
    KeyDict__shada_register_get_field, KeyDict__shada_search_pat_get_field,
    emit::Layout as WriteLayout,
    history::{
        Buffers as EntryBuffers, Data as EntryData, Entry, History as EntryHistory,
        Mark as EntryMark, Register as EntryRegister, Search as EntrySearch,
        Variable as EntryVariable,
    },
    merge::FileMarks,
    pack,
    parse::ParserHost,
    reovim_mark_host,
    restore::Layout as RestoreLayout,
    snapshots::Layout as SnapshotsLayout,
    write_file::{self, Info, WriterHost},
};
use crate::{
    decoration::{ApiDict, ApiString},
    filesystem::{Stat, reovim_os_fileinfo},
    value::{Payload, Value, mbyte::Position, window::reovim_window_host},
};
use core::{
    ffi::c_char,
    mem::{MaybeUninit, offset_of, size_of},
    ptr,
};
use std::sync::OnceLock;

#[cfg(target_os = "macos")]
const MAXPATHL: usize = 1024;
#[cfg(all(unix, not(target_os = "macos")))]
const MAXPATHL: usize = 4096;
#[cfg(windows)]
const MAXPATHL: usize = 1024;

#[cfg(unix)]
const UV_ENOENT: i32 = -2;
#[cfg(windows)]
const UV_ENOENT: i32 = -4058;

#[cfg(unix)]
const UV_EEXIST: i32 = -17;
#[cfg(windows)]
const UV_EEXIST: i32 = -4075;

#[cfg(target_os = "macos")]
const UV_ELOOP: i32 = -62;
#[cfg(all(unix, not(target_os = "macos")))]
const UV_ELOOP: i32 = -40;
#[cfg(windows)]
const UV_ELOOP: i32 = -4067;

const VV_OLDFILES: i32 = 58;
const S_IFMT: u64 = 0o170000;
const S_IFDIR: u64 = 0o040000;

unsafe impl Send for Host {}
unsafe impl Sync for Host {}
unsafe impl Send for SnapshotsLayout {}
unsafe impl Sync for SnapshotsLayout {}
unsafe impl Send for WriterHost {}
unsafe impl Sync for WriterHost {}
unsafe impl Send for WriteLayout {}
unsafe impl Sync for WriteLayout {}
unsafe impl Send for RestoreLayout {}
unsafe impl Sync for RestoreLayout {}
unsafe impl Send for ParserHost {}
unsafe impl Sync for ParserHost {}
unsafe impl Sync for Entry {}

unsafe extern "C" fn io_message(index: i32) -> *const c_char {
    const MESSAGES: &[&core::ffi::CStr] = &[
        c"E886: System error while skipping in ShaDa file: %s",
        c"E576: Reading ShaDa file: last entry specified that it occupies %llu bytes, but file ended earlier",
        c"too few bytes read",
        c"E886: System error while closing ShaDa file: %s",
        c"Reading ShaDa file \"%s\"%s%s%s%s",
        c" info",
        c" marks",
        c" oldfiles",
        c" FAILED",
        c"E886: System error while opening ShaDa file %s for reading: %s",
        c"E886: System error while reading ShaDa file: %s",
        c"E576: Error while reading ShaDa file: last entry specified that it occupies %llu bytes, but file ended earlier",
        c"E886: System error while reading integer from ShaDa file: %s",
        c"E576: Error while reading ShaDa file: expected positive integer at position %llu, but got nothing",
        c"E576: Error while reading ShaDa file: expected positive integer at position %llu",
        c"E574: Failed to write variable %s",
    ];
    MESSAGES[index as usize].as_ptr()
}

unsafe extern "C" fn write_message(id: i32) -> *const c_char {
    const MESSAGES: &[&core::ffi::CStr] = &[
        c"E886: System error while opening ShaDa file %s for reading to merge before writing it: %s",
        c"E138: All %s.tmp.X files exist, cannot write ShaDa file!",
        c"E886: System error while opening temporary ShaDa file %s for writing: %s",
        c"E886: Failed to create directory %s for writing ShaDa file: %s",
        c"E886: System error while opening ShaDa file %s for writing: %s",
        c"Writing ShaDa file \"%s\"",
        c"E137: ShaDa file is not writable: %s",
        c"E136: Failed setting uid and gid for file %s: %s",
        c"E136: Can't rename ShaDa file from %s to %s!",
        c"E136: Did not rename %s because %s does not look like a ShaDa file",
        c"E136: Did not rename %s to %s because there were errors during writing it",
        c"E136: Do not forget to remove %s or rename it manually to %s.",
    ];
    MESSAGES[id as usize].as_ptr()
}

unsafe extern "C" fn parser_message(id: i32) -> *const c_char {
    const MESSAGES: &[&core::ffi::CStr] = &[
        c"E576: Failed to parse ShaDa file: extra bytes in msgpack string at position %llu",
        c"E576: Failed to parse ShaDa file: incomplete msgpack string at position %llu",
        c"E576: Failed to parse ShaDa file due to a msgpack parser error at position %llu",
        c"E576: Error while reading ShaDa file: there is an item at position %llu that is stated to be too long",
        c"E576: Error while reading ShaDa file: there is an item at position %llu that must not be there: Missing items are for internal uses only",
        c"E575: Error while reading ShaDa file: search pattern entry at position %llu %s",
        c"E575: Error while reading ShaDa file: search pattern entry at position %llu has no pattern",
        c"E575: Error while reading ShaDa file: mark entry at position %llu %s",
        c"E575: Error while reading ShaDa file: mark entry at position %llu has n key which is only valid for local and global mark entries",
        c"E575: Error while reading ShaDa file: mark entry at position %llu is missing file name",
        c"E575: Error while reading ShaDa file: mark entry at position %llu has invalid line number",
        c"E575: Error while reading ShaDa file: mark entry at position %llu has invalid column number",
        c"E575: Error while reading ShaDa file: register entry at position %llu %s",
        c"E575: Error while reading ShaDa file: register entry at position %llu has rc key with missing or empty array",
        c"E575: Error while reading ShaDa file: history entry at position %llu is not an array with enough elements",
        c"E575: Error while reading ShaDa file: history entry at position %llu has wrong history type type",
        c"E575: Error while reading ShaDa file: history entry at position %llu has wrong history string type",
        c"E575: Error while reading ShaDa file: history entry at position %llu contains string with zero byte inside",
        c"E575: Error while reading ShaDa file: search history entry at position %llu does not have separator character",
        c"E575: Error while reading ShaDa file: search history entry at position %llu has wrong history separator type",
        c"E575: Error while reading ShaDa file: variable entry at position %llu is not an array with enough elements",
        c"E575: Error while reading ShaDa file: variable entry at position %llu has wrong variable name type",
        c"E575: Error while reading ShaDa file: variable entry at position %llu has wrong variable type",
        c"E575: Error while reading ShaDa file: variable entry at position %llu has value that cannot be converted to the Vimscript value",
        c"E575: Error while reading ShaDa file: sub string entry at position %llu is not an array with enough elements",
        c"E575: Error while reading ShaDa file: sub string entry at position %llu has wrong sub string type",
        c"E575: Error while reading ShaDa file: buffer list entry at position %llu is not an array",
        c"E575: Error while reading ShaDa file: buffer list at position %llu contains entry that %s",
        c"E575: Error while reading ShaDa file: buffer list at position %llu contains entry with invalid line number",
        c"E575: Error while reading ShaDa file: buffer list at position %llu contains entry with invalid column number",
        c"E575: Error while reading ShaDa file: buffer list at position %llu contains entry that does not have a file name",
        c"E575: Error while reading ShaDa file: item entry at position %llu additional bytes",
    ];
    MESSAGES[id as usize].as_ptr()
}

unsafe extern "C" fn op_reg_index(regname: i32) -> i32 {
    if (b'0' as i32..=b'9' as i32).contains(&regname) {
        regname - b'0' as i32
    } else if (b'a' as i32..=b'z' as i32).contains(&regname) {
        regname - b'a' as i32 + 10
    } else if (b'A' as i32..=b'Z' as i32).contains(&regname) {
        regname - b'A' as i32 + 10
    } else if regname == b'-' as i32 {
        36
    } else if regname == b'*' as i32 {
        37
    } else if regname == b'+' as i32 {
        38
    } else {
        -1
    }
}

unsafe extern "C" fn file_info(path: *const u8, out: *mut Info) -> bool {
    unsafe {
        let mut stat = MaybeUninit::<Stat>::zeroed();
        if !reovim_os_fileinfo(path, stat.as_mut_ptr()) {
            return false;
        }
        let stat = stat.assume_init();
        let uid = *(&raw const stat).cast::<u64>().add(3);
        *out = Info {
            mode: stat.mode,
            uid,
            gid: stat.gid,
            directory: (stat.mode & S_IFMT) == S_IFDIR,
        };
        true
    }
}

const DEFAULT_VALUES: [Entry; 12] = [
    Entry {
        kind: 0,
        owned: false,
        timestamp: 0,
        data: EntryData {
            substitution: ptr::null_mut(),
        },
        extra: ptr::null_mut(),
    },
    Entry {
        kind: 1,
        owned: false,
        timestamp: 0,
        data: EntryData {
            header: ApiDict {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
        },
        extra: ptr::null_mut(),
    },
    Entry {
        kind: 2,
        owned: false,
        timestamp: 0,
        data: EntryData {
            search: EntrySearch {
                fields: 0,
                magic: true,
                smartcase: false,
                has_offset: false,
                at_end: false,
                last: true,
                substitute: false,
                highlight: false,
                backward: false,
                offset: 0,
                pattern: ApiString {
                    data: ptr::null_mut(),
                    size: 0,
                },
            },
        },
        extra: ptr::null_mut(),
    },
    Entry {
        kind: 3,
        owned: false,
        timestamp: 0,
        data: EntryData {
            substitution: ptr::null_mut(),
        },
        extra: ptr::null_mut(),
    },
    Entry {
        kind: 4,
        owned: false,
        timestamp: 0,
        data: EntryData {
            history: EntryHistory {
                kind: 0,
                text: ptr::null_mut(),
                separator: 0,
            },
        },
        extra: ptr::null_mut(),
    },
    Entry {
        kind: 5,
        owned: false,
        timestamp: 0,
        data: EntryData {
            reg: EntryRegister {
                name: 0,
                kind: 0,
                contents: ptr::null_mut(),
                unnamed: false,
                count: 0,
                width: 0,
            },
        },
        extra: ptr::null_mut(),
    },
    Entry {
        kind: 6,
        owned: false,
        timestamp: 0,
        data: EntryData {
            variable: EntryVariable {
                name: ptr::null_mut(),
                value: Value {
                    kind: 0,
                    lock: 0,
                    data: Payload {
                        pointer: ptr::null_mut(),
                    },
                },
            },
        },
        extra: ptr::null_mut(),
    },
    Entry {
        kind: 7,
        owned: false,
        timestamp: 0,
        data: EntryData {
            mark: EntryMark {
                name: b'"',
                position: [1, 0, 0],
                filename: ptr::null_mut(),
            },
        },
        extra: ptr::null_mut(),
    },
    Entry {
        kind: 8,
        owned: false,
        timestamp: 0,
        data: EntryData {
            mark: EntryMark {
                name: 0,
                position: [1, 0, 0],
                filename: ptr::null_mut(),
            },
        },
        extra: ptr::null_mut(),
    },
    Entry {
        kind: 9,
        owned: false,
        timestamp: 0,
        data: EntryData {
            buffers: EntryBuffers {
                count: 0,
                items: ptr::null_mut(),
            },
        },
        extra: ptr::null_mut(),
    },
    Entry {
        kind: 10,
        owned: false,
        timestamp: 0,
        data: EntryData {
            mark: EntryMark {
                name: b'"',
                position: [1, 0, 0],
                filename: ptr::null_mut(),
            },
        },
        extra: ptr::null_mut(),
    },
    Entry {
        kind: 11,
        owned: false,
        timestamp: 0,
        data: EntryData {
            mark: EntryMark {
                name: 0,
                position: [1, 0, 0],
                filename: ptr::null_mut(),
            },
        },
        extra: ptr::null_mut(),
    },
];

static IO: OnceLock<Host> = OnceLock::new();
static SNAPSHOTS: OnceLock<SnapshotsLayout> = OnceLock::new();
static WRITER: WriterHost = WriterHost {
    exists: UV_EEXIST,
    loop_error: UV_ELOOP,
    inspect: file_info,
    diagnostic: write_message,
};
static WRITE_LAYOUT: OnceLock<WriteLayout> = OnceLock::new();
static RESTORE: OnceLock<RestoreLayout> = OnceLock::new();
static PARSER: OnceLock<ParserHost> = OnceLock::new();

pub(super) fn io() -> &'static Host {
    IO.get_or_init(|| unsafe {
        Host {
            maxpath: MAXPATHL,
            marks_read: reovim_mark_host.buf_op_end + size_of::<Position>(),
            fullname: reovim_mark_host.buf_fullname,
            missing: UV_ENOENT,
            message: io_message,
        }
    })
}

pub(super) fn snapshots() -> &'static SnapshotsLayout {
    SNAPSHOTS.get_or_init(|| unsafe {
        SnapshotsLayout {
            next: reovim_window_host.buffer_next,
            listed: reovim_window_host.buf_listed,
            initialized: reovim_window_host.buffer_options_initialized,
            cursor: reovim_window_host.buffer_last_cursor,
            additional: reovim_window_host.buffer_additional,
            timestamp: offset_of!(FileMarks, timestamp),
            jumplist: reovim_mark_host.win_jump,
            jump_count: reovim_mark_host.win_jump_len,
            reg_index: op_reg_index,
        }
    })
}

pub(super) fn writer() -> &'static WriterHost {
    &WRITER
}

pub(super) fn write_layout() -> &'static WriteLayout {
    WRITE_LAYOUT.get_or_init(|| unsafe {
        WriteLayout {
            tab_next: reovim_window_host.tab_next,
            tab_first: reovim_window_host.tab_first,
            win_next: reovim_window_host.win_next,
            win_pos: reovim_window_host.win_cursor,
            changes: reovim_window_host.buffer_change_marks,
            change_count: reovim_window_host.buffer_change_count,
        }
    })
}

pub(super) fn restore() -> &'static RestoreLayout {
    RESTORE.get_or_init(|| unsafe {
        RestoreLayout {
            args: reovim_window_host.win_alist,
            argc: 0,
            number: reovim_window_host.buf_number,
            last_cursor: reovim_window_host.buffer_last_cursor,
            changes: reovim_window_host.buffer_change_marks,
            change_count: reovim_window_host.buffer_change_count,
            jumps: reovim_mark_host.win_jump,
            jump_count: reovim_mark_host.win_jump_len,
            jump_index: reovim_mark_host.win_jump_idx,
            win_buf: reovim_window_host.win_buffer,
            change_index: reovim_mark_host.win_change_idx,
            oldfiles: VV_OLDFILES,
        }
    })
}

pub(super) fn parser() -> &'static ParserHost {
    PARSER.get_or_init(|| ParserHost {
        defaults: DEFAULT_VALUES.as_ptr(),
        hashes: [
            KeyDict__shada_search_pat_get_field,
            KeyDict__shada_mark_get_field,
            KeyDict__shada_register_get_field,
            KeyDict__shada_buflist_item_get_field,
        ],
        message: parser_message,
    })
}

#[unsafe(export_name = "check_marks_read")]
pub unsafe extern "C" fn c_check_marks_read() {
    unsafe { super::reovim_check_marks_read() }
}

#[unsafe(export_name = "find_shada_parameter")]
pub unsafe extern "C" fn c_find_shada_parameter(kind: i32) -> *mut u8 {
    unsafe { super::reovim_find_shada_parameter(kind) }
}

#[unsafe(export_name = "get_shada_parameter")]
pub unsafe extern "C" fn c_get_shada_parameter(kind: i32) -> i32 {
    unsafe { super::reovim_get_shada_parameter(kind) }
}

#[unsafe(export_name = "shada_encode_regs")]
pub unsafe extern "C" fn c_shada_encode_regs() -> ApiString {
    unsafe { pack::reovim_shada_encode_regs() }
}

#[unsafe(export_name = "shada_encode_jumps")]
pub unsafe extern "C" fn c_shada_encode_jumps() -> ApiString {
    unsafe {
        let mut part = vec![0u8; MAXPATHL + 1];
        pack::reovim_shada_encode_jumps(part.as_mut_ptr())
    }
}

#[unsafe(export_name = "shada_encode_buflist")]
pub unsafe extern "C" fn c_shada_encode_buflist() -> ApiString {
    unsafe {
        let mut part = vec![0u8; MAXPATHL + 1];
        pack::reovim_shada_encode_buflist(part.as_mut_ptr())
    }
}

#[unsafe(export_name = "shada_encode_gvars")]
pub unsafe extern "C" fn c_shada_encode_gvars() -> ApiString {
    unsafe { pack::reovim_shada_encode_gvars() }
}

#[unsafe(export_name = "shada_read_everything")]
pub unsafe extern "C" fn c_shada_read_everything(
    path: *const u8,
    force: bool,
    missing_ok: bool,
) -> i32 {
    unsafe { super::reovim_shada_read_everything(path, force, missing_ok) }
}

#[unsafe(export_name = "shada_read_marks")]
pub unsafe extern "C" fn c_shada_read_marks() -> i32 {
    unsafe { super::reovim_shada_read_marks() }
}

#[unsafe(export_name = "shada_read_string")]
pub unsafe extern "C" fn c_shada_read_string(data: ApiString, flags: i32) {
    unsafe { super::reovim_shada_read_string(data, flags) }
}

#[unsafe(export_name = "shada_write_file")]
pub unsafe extern "C" fn c_shada_write_file(path: *const c_char, nomerge: bool) -> i32 {
    unsafe {
        let mut part = vec![0u8; MAXPATHL + 1];
        write_file::reovim_shada_write_file(path.cast(), nomerge, part.as_mut_ptr())
    }
}
