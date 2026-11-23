//! File search contexts and the stacks and visited sets shared with Neovim.
use super::identity::FileId;
use crate::allocation::AllocationHost;
use crate::decoration::ApiString;
use crate::grapheme::Break;
use crate::value::mbyte::MbyteHost;

mod cd;
mod cursor;
mod find;
mod init;
mod iterate;
mod state;

#[repr(C)]
struct Stack {
    prev: *mut Stack,
    fixed: ApiString,
    wild: ApiString,
    names: *mut *mut u8,
    count: i32,
    index: i32,
    stage: i32,
    level: i32,
    empty_star: i32,
}
#[repr(C)]
struct Visited {
    next: *mut Visited,
    wild: *mut u8,
    valid: bool,
    id: FileId,
    name: [u8; 0],
}
#[repr(C)]
struct List {
    next: *mut List,
    name: *mut u8,
    visited: *mut Visited,
}
#[repr(C)]
struct Context {
    stack: *mut Stack,
    files: *mut List,
    dirs: *mut List,
    file_lists: *mut List,
    dir_lists: *mut List,
    file: ApiString,
    start: ApiString,
    fixed: ApiString,
    wild: ApiString,
    level: i32,
    stops: *mut ApiString,
    what: i32,
    tag: i32,
}
#[repr(C)]
struct StateHost {
    alloc: *const AllocationHost,
    mbyte: *const MbyteHost,
    scratch: *mut ApiString,
    maxpath: usize,
    ignore_case: *const i32,
    breaks: Break,
    compare: unsafe extern "C" fn(*const u8, *const u8) -> i32,
    compare_n: unsafe extern "C" fn(*const u8, *const u8, usize) -> i32,
    stat: unsafe extern "C" fn(*const u8, *mut FileId) -> bool,
    trace_list: Option<unsafe extern "C" fn(bool, *const u8)>,
}
