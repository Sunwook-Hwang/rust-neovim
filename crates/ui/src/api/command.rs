//! Command API controllers compose canonical parsing and user-command owners.
use super::helpers;
use crate::command::ex_docmd_retired::dispatch_native;
use crate::command::{
    dispatch, lookup,
    parser::{self, ParseInfo},
    ranges::Exarg,
};
use crate::{
    allocation::{self, Arena},
    completion::{
        attributes, metadata,
        registry::{self, Command},
        user,
    },
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiString as String,
    },
    garray::GArray,
    script::{
        self, ScriptEngine,
        api_object::{SCRIPT_REF, script_ref_parts},
    },
    upcalls as executor,
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr, slice,
};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct UserOptions {
    pub present: u64,
    pub addr: Object,
    pub bang: bool,
    pub bar: bool,
    pub complete: Object,
    pub count: Object,
    pub desc: Object,
    pub force: bool,
    pub keepscript: bool,
    pub nargs: Object,
    pub preview: Object,
    pub range: Object,
    pub register_: bool,
}
#[repr(C)]
pub struct GetOptions {
    pub builtin: bool,
}
const ADDR: usize = 0;
const COMPLETE: usize = 3;
const COUNT: usize = 4;
const FORCE: usize = 6;
const NARGS: usize = 8;
const PREVIEW: usize = 9;
const RANGE: usize = 10;
fn has(o: &UserOptions, k: usize) -> bool {
    o.present & USER_BITS[k] != 0
}
use super::helpers::{bytes, expect_cstr as expect, invalid_str as invalid, set_error as fail};
fn split_map_lhs_rhs(all: &[u8]) -> (usize, Option<usize>) {
    let lhs = all
        .iter()
        .position(|&b| matches!(b, b' ' | b'\t'))
        .unwrap_or(all.len());
    let rhs = all[lhs..]
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t'))
        .map(|off| lhs + off);
    (lhs, rhs)
}

unsafe fn parse_map(arg: *const u8, arena: *mut Arena) -> Array {
    // SAFETY: Caller supplies a NUL-terminated `arg` pointer and null/valid `arena`.
    unsafe {
        let all = bytes(arg);
        let (lhs, rhs) = split_map_lhs_rhs(all);
        let first = string_object(String {
            data: arg.cast_mut(),
            size: lhs,
        });
        if let Some(rhs_off) = rhs {
            let second = string_object(String {
                data: arg.add(rhs_off).cast_mut(),
                size: all.len() - rhs_off,
            });
            helpers::arena_array_from_slice(arena, &[first, second])
        } else {
            helpers::arena_array_from_slice(arena, &[first])
        }
    }
}
fn is_ascii_blank(bytes: &[u8]) -> bool {
    bytes.iter().all(|b| matches!(b, b' ' | b'\t'))
}
unsafe fn iswhite(s: String) -> bool {
    if s.size == 0 || s.data.is_null() {
        return true;
    }
    // SAFETY: Caller supplies a valid `ApiString` with `s.size` readable bytes.
    let raw = unsafe { slice::from_raw_parts(s.data, s.size) };
    is_ascii_blank(raw)
}
fn delete_buffer(id: i32, name: String, e: &mut Error) {
    // SAFETY: Caller supplies a valid NUL-terminated command `name` and editor buffer state is live.
    unsafe {
        let array = if id == -1 {
            usercmd_retired::ucmds_ptr()
        } else {
            let b = helpers::reovim_api_find_buffer_by_handle(id, e);
            if e.kind != -1 {
                return;
            }
            b.byte_add(usercmd_retired::BUF_UCMDS).cast::<GArray>()
        };
        if (*array).len > 0 {
            let target = core::ffi::CStr::from_ptr(name.data.cast()).to_bytes();
            let commands =
                core::slice::from_raw_parts((*array).data.cast::<Command>(), (*array).len as usize);
            let i = commands.partition_point(|cmd| {
                core::ffi::CStr::from_ptr(cmd.name.cast()).to_bytes() < target
            });
            if i < commands.len()
                && core::ffi::CStr::from_ptr(commands[i].name.cast()).to_bytes() == target
            {
                let old_len = (*array).len as usize;
                let cmds =
                    core::slice::from_raw_parts_mut((*array).data.cast::<Command>(), old_len);
                registry::reovim_free_ucmd(&raw mut cmds[i]);
                cmds[i..].rotate_left(1);
                (*array).len = (old_len - 1) as i32;
                return;
            }
        }
        let target = bytes(name.data);
        let mut message = Vec::with_capacity(29 + target.len());
        message.extend_from_slice(b"Invalid command (not found): ");
        message.extend_from_slice(target);
        fail(e, 0, &message);
    }
}
fn delete_global(name: String, e: &mut Error) {
    delete_buffer(-1, name, e)
}
fn get_buffer(id: i32, o: &GetOptions, a: *mut Arena, e: &mut Error) -> Dict {
    if e.kind != -1 {
        return helpers::empty_dict();
    }
    // SAFETY: `a` is a valid/null arena and `e` is a live error out-param for metadata/buffer lookup.
    unsafe {
        if id == -1 {
            if o.builtin {
                fail(e, 1, b"builtin=true not implemented");
                return helpers::empty_dict();
            }
            return metadata::reovim_commands_array(ptr::null_mut(), a.cast());
        }
        let b = helpers::reovim_api_find_buffer_by_handle(id, e);
        if o.builtin || b.is_null() {
            helpers::empty_dict()
        } else {
            metadata::reovim_commands_array(b, a.cast())
        }
    }
}
fn get_global(o: &GetOptions, a: *mut Arena, e: &mut Error) -> Dict {
    get_buffer(-1, o, a, e)
}
fn create_global(id: u64, name: String, cmd: Object, o: &mut UserOptions, e: &mut Error) {
    create(id, name, cmd, o, 0, e)
}

/// RAII guard that temporarily switches `curbuf` and restores it on drop/unwind.
struct CurbufGuard {
    slot: *mut *mut c_void,
    saved: *mut c_void,
}

impl CurbufGuard {
    /// # Safety
    /// Must run on the main thread with a valid `buf` pointer.
    unsafe fn switch(buf: *mut c_void) -> Self {
        let slot: *mut *mut c_void = crate::startup::globals_retired::curbuf.get().cast();
        // SAFETY: Main-thread `curbuf` global slot is always valid and aligned.
        let saved = unsafe {
            let old = *slot;
            *slot = buf;
            old
        };
        Self { slot, saved }
    }
}

impl Drop for CurbufGuard {
    fn drop(&mut self) {
        // SAFETY: `self.slot` is the main-thread `curbuf` global slot saved by `switch`.
        unsafe {
            *self.slot = self.saved;
        }
    }
}

fn create_buffer(id: u64, bid: i32, name: String, cmd: Object, o: &mut UserOptions, e: &mut Error) {
    // SAFETY: Buffer handle lookup and temporary `curbuf` switch run on the main thread.
    let _guard = unsafe {
        let b = helpers::reovim_api_find_buffer_by_handle(bid, e);
        if e.kind != -1 {
            return;
        }
        CurbufGuard::switch(b)
    };
    create(id, name, cmd, o, usercmd_retired::UC_BUFFER, e);
}
fn create(id: u64, name: String, cmd: Object, o: &mut UserOptions, local: i32, e: &mut Error) {
    // SAFETY: Caller supplies valid API `name`/`cmd` objects and main-thread editor state is live.
    unsafe {
        let (mut argt, mut default, mut address, mut context) = (
            0u32,
            -1i64,
            usercmd_retired::ATTRIBUTE_CONTEXTS[0],
            usercmd_retired::EXPAND_NOTHING,
        );
        let (
            mut completion_argument,
            mut reference,
            mut completion_reference,
            mut preview_reference,
        ) = (
            ptr::null_mut(),
            usercmd_retired::LUA_NOREF,
            usercmd_retired::LUA_NOREF,
            usercmd_retired::LUA_NOREF,
        );
        let masks = &usercmd_retired::ATTRIBUTE_MASKS;
        let mut native_reference = 0;
        'validate: {
            if user::reovim_uc_validate_name(name.data).is_null() {
                invalid(e, c"command name", name.data, 0);
                break 'validate;
            }
            if (*name.data).is_ascii_lowercase() {
                invalid(e, c"command name (must start with uppercase)", name.data, 0);
                break 'validate;
            }
            if has(o, RANGE) && has(o, COUNT) {
                fail(e, 1, b"Cannot use both 'range' and 'count'");
                break 'validate;
            }
            match o.nargs.kind {
                2 => match o.nargs.data.integer {
                    0 => (),
                    1 => argt |= masks[4] | masks[5] | masks[6],
                    n => {
                        invalid(e, c"nargs", ptr::null(), n);
                        break 'validate;
                    }
                },
                4 => {
                    let s = o.nargs.data.string;
                    if s.size > 1 {
                        invalid(e, c"nargs", s.data, 0);
                        break 'validate;
                    }
                    match *s.data {
                        b'*' => argt |= masks[4],
                        b'?' => argt |= masks[4] | masks[5],
                        b'+' => argt |= masks[4] | masks[6],
                        _ => {
                            invalid(e, c"nargs", s.data, 0);
                            break 'validate;
                        }
                    }
                }
                _ => {
                    if has(o, NARGS) {
                        invalid(e, c"nargs", c"".as_ptr().cast(), 0);
                        break 'validate;
                    }
                }
            }
            if has(o, COMPLETE) && argt == 0 {
                fail(e, 1, b"'complete' used without 'nargs'");
                break 'validate;
            }
            match o.range.kind {
                1 => {
                    if o.range.data.boolean {
                        argt |= masks[7];
                        address = usercmd_retired::ATTRIBUTE_CONTEXTS[1];
                    }
                }
                4 => {
                    let s = o.range.data.string;
                    if *s.data != b'%' || s.size != 1 {
                        invalid(e, c"range", c"".as_ptr().cast(), 0);
                        break 'validate;
                    }
                    argt |= masks[7] | masks[8];
                    address = usercmd_retired::ATTRIBUTE_CONTEXTS[1];
                }
                2 => {
                    argt |= masks[7] | masks[9];
                    default = o.range.data.integer;
                    address = usercmd_retired::ATTRIBUTE_CONTEXTS[1];
                }
                _ => {
                    if has(o, RANGE) {
                        invalid(e, c"range", c"".as_ptr().cast(), 0);
                        break 'validate;
                    }
                }
            }
            match o.count.kind {
                1 => {
                    if o.count.data.boolean {
                        argt |= masks[10] | masks[9] | masks[7];
                        address = usercmd_retired::ATTRIBUTE_CONTEXTS[2];
                        default = 0;
                    }
                }
                2 => {
                    argt |= masks[10] | masks[9] | masks[7];
                    address = usercmd_retired::ATTRIBUTE_CONTEXTS[2];
                    default = o.count.data.integer;
                }
                _ => {
                    if has(o, COUNT) {
                        invalid(e, c"count", c"".as_ptr().cast(), 0);
                        break 'validate;
                    }
                }
            }
            if has(o, ADDR) {
                if o.addr.kind != 4 {
                    expect(
                        e,
                        c"addr",
                        c"String",
                        helpers::reovim_api_api_typename(o.addr.kind),
                    );
                    break 'validate;
                }
                let s = o.addr.data.string;
                if attributes::reovim_parse_addr_type_arg(s.data, s.size as i32, &mut address) == 0
                {
                    invalid(e, c"addr", s.data, 0);
                    break 'validate;
                }
                argt |= masks[7];
                if address != usercmd_retired::ATTRIBUTE_CONTEXTS[1] {
                    argt |= masks[9];
                }
            }
            if o.bang {
                argt |= masks[0];
            }
            if o.bar {
                argt |= masks[3];
            }
            if o.register_ {
                argt |= masks[1];
            }
            if o.keepscript {
                argt |= masks[2];
            }
            let force = if has(o, FORCE) { o.force } else { true };
            if e.kind != -1 {
                break 'validate;
            }
            match o.complete.kind {
                7 => {
                    context = usercmd_retired::EXPAND_USER_LUA;
                    completion_reference = o.complete.data.lua_ref;
                    o.complete.data.lua_ref = usercmd_retired::LUA_NOREF;
                }
                4 => {
                    let s = o.complete.data.string;
                    if attributes::reovim_parse_compl_arg(
                        s.data,
                        s.size as i32,
                        &mut context,
                        &mut argt,
                        &mut completion_argument,
                    ) == 0
                    {
                        invalid(e, c"complete", s.data, 0);
                        break 'validate;
                    }
                }
                _ => {
                    if has(o, COMPLETE) {
                        expect(e, c"complete", c"Function or String", ptr::null());
                        break 'validate;
                    }
                }
            }
            if has(o, PREVIEW) {
                if o.preview.kind == 7 {
                    preview_reference = o.preview.data.lua_ref;
                    o.preview.data.lua_ref = usercmd_retired::LUA_NOREF;
                } else {
                    expect(
                        e,
                        c"preview",
                        c"Function",
                        helpers::reovim_api_api_typename(o.preview.kind),
                    );
                    break 'validate;
                }
                argt |= 0x0800_0000u32;
            }
            let replacement = match cmd.kind {
                7 | SCRIPT_REF => {
                    if cmd.kind == 7 {
                        reference = executor::reovim_lua_copy_ref(cmd.data.lua_ref);
                    } else if let Some((ScriptEngine::Native, reference)) = script_ref_parts(&cmd) {
                        native_reference = script::copy_ref(ScriptEngine::Native, reference);
                        if native_reference <= 0 {
                            fail(e, 1, b"Invalid Native command callback");
                            break 'validate;
                        }
                    } else {
                        expect(e, c"command", c"Function or String", ptr::null());
                        break 'validate;
                    }
                    if o.desc.kind == 4 {
                        o.desc.data.string.data
                    } else {
                        c"".as_ptr().cast_mut().cast()
                    }
                }
                4 => cmd.data.string.data,
                _ => {
                    expect(e, c"command", c"Function or String", ptr::null());
                    break 'validate;
                }
            };
            let saved = helpers::reovim_api_api_set_sctx(id);
            let status = registry::reovim_uc_add_command(
                name.data,
                name.size,
                replacement,
                argt,
                default,
                local,
                context,
                completion_argument,
                completion_reference,
                preview_reference,
                address,
                reference,
                native_reference,
                force,
            );
            *crate::api::helpers::helpers_hf::script() = saved;
            if status != 1 {
                fail(e, 0, b"Failed to create user command");
            }
            return;
        }
        if native_reference != 0 {
            script::free_ref(ScriptEngine::Native, native_reference);
        }
        for ref_ in [reference, completion_reference, preview_reference] {
            if ref_ != usercmd_retired::LUA_NOREF {
                executor::reovim_lua_free_ref(ref_);
            }
        }
        allocation::reovim_xfree(completion_argument.cast());
    }
}

#[repr(C)]
pub struct CommandOptions {
    pub present: u64,
    pub cmd: String,
    pub range: Array,
    pub count: i64,
    pub reg: String,
    pub bang: bool,
    pub args: Array,
    pub magic: Dict,
    pub mods: Dict,
    pub nargs: Object,
    pub addr: String,
    pub nextcmd: String,
}

impl Default for CommandOptions {
    fn default() -> Self {
        Self {
            present: 0,
            cmd: helpers::empty_string(),
            range: helpers::empty_array(),
            count: 0,
            reg: helpers::empty_string(),
            bang: false,
            args: helpers::empty_array(),
            magic: helpers::empty_dict(),
            mods: helpers::empty_dict(),
            nargs: helpers::nil(),
            addr: helpers::empty_string(),
            nextcmd: helpers::empty_string(),
        }
    }
}
unsafe fn borrowed(p: *const u8) -> String {
    unsafe {
        if p.is_null() {
            helpers::empty_string()
        } else {
            String {
                data: p.cast_mut(),
                size: bytes(p).len(),
            }
        }
    }
}
fn string_object(s: String) -> Object {
    Object {
        kind: 4,
        data: ApiData { string: s },
    }
}
fn integer(n: i64) -> Object {
    Object {
        kind: 2,
        data: ApiData { integer: n },
    }
}
fn boolean(b: bool) -> Object {
    Object {
        kind: 1,
        data: ApiData { boolean: b },
    }
}
unsafe fn push(a: &mut Array, v: Object) {
    unsafe {
        a.items.add(a.size).write(v);
        a.size += 1;
    }
}
unsafe fn put(d: &mut Dict, key: &CStr, v: Object) {
    unsafe {
        d.items.add(d.size).write(crate::decoration::ApiPair {
            key: String {
                data: key.as_ptr().cast_mut().cast(),
                size: key.to_bytes().len(),
            },
            value: v,
        });
        d.size += 1;
    }
}
const fn empty_exarg() -> Exarg {
    Exarg {
        arg: ptr::null_mut(),
        args: ptr::null_mut(),
        arglens: ptr::null_mut(),
        argc: 0,
        nextcmd: ptr::null_mut(),
        cmd: ptr::null_mut(),
        cmdlinep: ptr::null_mut(),
        cmdline_tofree: ptr::null_mut(),
        cmdidx: 0,
        argt: 0,
        skip: 0,
        forceit: 0,
        addr_count: 0,
        line1: 0,
        line2: 0,
        addr_type: 0,
        flags: 0,
        do_ecmd_cmd: ptr::null_mut(),
        do_ecmd_lnum: 0,
        append: 0,
        usefilter: 0,
        amount: 0,
        regname: 0,
        force_bin: 0,
        read_edit: 0,
        mkdir_p: 0,
        force_ff: 0,
        force_enc: 0,
        bad_char: 0,
        useridx: 0,
        errmsg: ptr::null_mut(),
        ea_getline: ptr::null(),
        cookie: ptr::null_mut(),
        cstack: ptr::null_mut(),
    }
}

const fn empty_parse_info() -> ParseInfo {
    ParseInfo {
        modifiers: dispatch::NativeModifiers {
            flags: 0,
            split: 0,
            tab: 0,
            filter_pattern: ptr::null_mut(),
            filter_match: mem::MaybeUninit::zeroed(),
            filter_force: false,
            verbose: 0,
            saved_eventignore: ptr::null_mut(),
            sandbox: 0,
            saved_verbose: 0,
            saved_silent: 0,
            saved_scroll: 0,
            error_silent: 0,
        },
        file: false,
        bar: false,
    }
}

fn validate_cmd_arg_count(argt: u32, argc: usize, masks: &[u32]) -> bool {
    let bits = argt & (masks[4] | masks[5] | masks[6]);
    if bits == masks[4] | masks[5] | masks[6] {
        argc == 1
    } else if bits == masks[4] | masks[5] {
        argc <= 1
    } else if bits == masks[4] | masks[6] {
        argc >= 1
    } else if bits == masks[4] {
        true
    } else {
        argc == 0
    }
}

fn parse_mod_split(value: &[u8], m_splits: &[i32]) -> Option<i32> {
    match value {
        b"" => Some(0),
        b"aboveleft" | b"leftabove" => Some(m_splits[0]),
        b"belowright" | b"rightbelow" => Some(m_splits[1]),
        b"topleft" => Some(m_splits[3]),
        b"botright" => Some(m_splits[2]),
        _ => None,
    }
}

fn nargs_indicator(argt: u32, masks: &[u32]) -> u8 {
    if argt & masks[4] != 0 {
        if argt & masks[5] != 0 {
            if argt & masks[6] != 0 { b'1' } else { b'?' }
        } else if argt & masks[6] != 0 {
            b'+'
        } else {
            b'*'
        }
    } else {
        b'0'
    }
}

fn addr_type_name(addr_type: i32) -> &'static CStr {
    const ADDRESSES: [&CStr; 8] = [
        c"line", c"arg", c"buf", c"load", c"win", c"tab", c"qf", c"none",
    ];
    ADDRESS_KINDS
        .iter()
        .position(|&kind| kind == addr_type)
        .map_or(c"?", |i| ADDRESSES[i])
}

fn split_mod_name(split: i32, m_splits: &[i32]) -> &'static CStr {
    if split & m_splits[2] != 0 {
        c"botright"
    } else if split & m_splits[3] != 0 {
        c"topleft"
    } else if split & m_splits[1] != 0 {
        c"belowright"
    } else if split & m_splits[0] != 0 {
        c"aboveleft"
    } else {
        c""
    }
}

fn parse(input: String, _opts: *const c_void, a: *mut Arena, e: &mut Error) -> CommandOptions {
    // SAFETY: Caller supplies valid API string and arena pointers.
    unsafe {
        let mut out = CommandOptions::default();
        let mut ea = empty_exarg();
        let mut info = empty_parse_info();
        let mut cmdline =
            allocation::reovim_arena_memdupz(a, input.data.cast(), input.size).cast::<u8>();
        let mut error = ptr::null();
        if !parser::reovim_parse_cmdline(&mut cmdline, &mut ea, &mut info, &mut error) {
            let mut text = b"Parsing command-line".to_vec();
            if !error.is_null() {
                text.extend_from_slice(b": ");
                text.extend_from_slice(bytes(error));
            }
            fail(e, 0, &text);
            return out;
        }
        let masks = &usercmd_retired::ATTRIBUTE_MASKS;
        let length = bytes(ea.arg).len();
        let mut args = helpers::empty_array();
        if ea.cmdidx != usercmd_retired::CMD_SIZE
            && lookup::reovim_cmd_is_map(ea.cmdidx)
            && *ea.arg != 0
        {
            args = parse_map(ea.arg, a);
        } else if ea.argt & masks[5] != 0 {
            if *ea.arg != 0 {
                args = helpers::arena_array_from_slice(
                    a,
                    &[string_object(String {
                        data: ea.arg,
                        size: length,
                    })],
                );
            }
        } else {
            let (mut end, mut len, mut done) = (0, 0, false);
            let mut buf = allocation::reovim_arena_alloc(a, length + 1, false).cast::<u8>();
            args = helpers::arena_array(a, user::reovim_uc_nargs_upper_bound(ea.arg, length));
            while !done {
                done = user::reovim_uc_split_args_iter(ea.arg, length, &mut end, buf, &mut len);
                if len > 0 {
                    push(
                        &mut args,
                        string_object(String {
                            data: buf,
                            size: len,
                        }),
                    );
                    buf = buf.add(len + 1);
                }
            }
        }
        let command = if ea.cmdidx == usercmd_retired::CMD_USER {
            (*usercmd_retired::ucmds_ptr())
                .data
                .cast::<Command>()
                .add(ea.useridx as usize)
        } else if ea.cmdidx == usercmd_retired::CMD_USER_BUF {
            (*(*crate::startup::globals_retired::curbuf
                .get()
                .cast::<*mut c_void>())
            .byte_add(usercmd_retired::BUF_UCMDS)
            .cast::<GArray>())
            .data
            .cast::<Command>()
            .add(ea.useridx as usize)
        } else {
            ptr::null_mut()
        };
        let name = if ea.cmdidx == usercmd_retired::CMD_SIZE {
            c"".as_ptr().cast_mut().cast()
        } else if !command.is_null() {
            (*command).name
        } else {
            (*crate::command::lookup::commands().add(ea.cmdidx as usize)).name
        };
        out.cmd = borrowed(name);
        out.present |= CMD_BITS[0];
        if ea.argt & masks[7] != 0 && ea.addr_count > 0 {
            out.range = if ea.addr_count > 1 {
                helpers::arena_array_from_slice(
                    a,
                    &[integer(ea.line1 as i64), integer(ea.line2 as i64)],
                )
            } else {
                helpers::arena_array_from_slice(a, &[integer(ea.line2 as i64)])
            };
            out.present |= CMD_BITS[1];
        }
        if ea.argt & masks[10] != 0 {
            let count = if ea.addr_count > 0 {
                ea.line2 as i64
            } else if !command.is_null() {
                (*command).default
            } else {
                0
            };
            if ea.addr_count > 0 || (!command.is_null() && (*command).default != 0) || count != 0 {
                out.count = count;
                out.present |= CMD_BITS[2];
            }
        }
        if ea.argt & masks[1] != 0 {
            let reg = [ea.regname as u8, 0];
            out.reg = helpers::arena_string(
                a,
                String {
                    data: reg.as_ptr().cast_mut(),
                    size: usize::from(reg[0] != 0),
                },
            );
            out.present |= CMD_BITS[3];
        }
        out.bang = ea.forceit != 0;
        out.args = args;
        out.present |= CMD_BITS[4] | CMD_BITS[5];
        let nargs = nargs_indicator(ea.argt, masks);
        let chars = [nargs, 0];
        out.nargs = string_object(helpers::arena_string(
            a,
            String {
                data: chars.as_ptr().cast_mut(),
                size: 1,
            },
        ));
        out.present |= CMD_BITS[8];
        let addr = addr_type_name(ea.addr_type);
        out.addr = borrowed(addr.as_ptr().cast());
        out.nextcmd = borrowed(ea.nextcmd);
        out.present |= CMD_BITS[9] | CMD_BITS[10];
        let mut mods = helpers::arena_dict(a, 20);
        let mut filter = helpers::arena_dict(a, 2);
        put(
            &mut filter,
            c"pattern",
            string_object(helpers::arena_string(
                a,
                borrowed(info.modifiers.filter_pattern),
            )),
        );
        put(&mut filter, c"force", boolean(info.modifiers.filter_force));
        put(
            &mut mods,
            c"filter",
            Object {
                kind: 6,
                data: ApiData { dict: filter },
            },
        );
        let m_flags = &usercmd_retired::MODIFIER_FLAGS;
        let m_splits = &usercmd_retired::MODIFIER_SPLITS;
        let names = [
            c"browse",
            c"confirm",
            c"hide",
            c"keepalt",
            c"keepjumps",
            c"keepmarks",
            c"keeppatterns",
            c"lockmarks",
            c"noswapfile",
            c"unsilent",
            c"noautocmd",
            c"sandbox",
            c"silent",
            c"emsg_silent",
        ];
        // Keys are inserted in the order nvim_parse_cmd() uses in C. A Vimscript
        // caller observes that order through `echo`, `keys()` and `items()`.
        for i in [12, 13, 9, 11, 10] {
            put(
                &mut mods,
                names[i],
                boolean(info.modifiers.flags & m_flags[i] != 0),
            );
        }
        put(&mut mods, c"tab", integer(info.modifiers.tab as i64 - 1));
        put(
            &mut mods,
            c"verbose",
            integer(info.modifiers.verbose as i64 - 1),
        );
        for (i, name) in names.iter().enumerate().take(9) {
            put(
                &mut mods,
                name,
                boolean(info.modifiers.flags & m_flags[i] != 0),
            );
        }
        put(
            &mut mods,
            c"vertical",
            boolean(info.modifiers.split & m_splits[4] != 0),
        );
        put(
            &mut mods,
            c"horizontal",
            boolean(info.modifiers.split & m_splits[5] != 0),
        );
        let split = split_mod_name(info.modifiers.split, m_splits);
        put(
            &mut mods,
            c"split",
            string_object(borrowed(split.as_ptr().cast())),
        );
        out.mods = mods;
        out.present |= CMD_BITS[7];
        let mut magic = helpers::arena_dict(a, 2);
        put(&mut magic, c"file", boolean(info.file));
        put(&mut magic, c"bar", boolean(info.bar));
        out.magic = magic;
        out.present |= CMD_BITS[6];
        dispatch::reovim_undo_cmdmod(&mut info.modifiers);
        out
    }
}
// Decimal arguments are copied into their final arena/buffer before this scratch expires.
fn decimal(value: i64, scratch: &mut [u8; 20]) -> &[u8] {
    let mut magnitude = value.unsigned_abs();
    let mut start = scratch.len();
    loop {
        start -= 1;
        scratch[start] = b'0' + (magnitude % 10) as u8;
        magnitude /= 10;
        if magnitude == 0 {
            break;
        }
    }
    if value < 0 {
        start -= 1;
        scratch[start] = b'-';
    }
    &scratch[start..]
}
fn build(line: &mut *mut u8, e: &mut Exarg, info: &ParseInfo, args: Array) {
    // SAFETY: `e.cmd` is NUL-terminated and `args` holds `args.size` initialized `String` objects.
    unsafe {
        let cm = &info.modifiers;
        let m_flags = &usercmd_retired::MODIFIER_FLAGS;
        let m_splits = &usercmd_retired::MODIFIER_SPLITS;
        let mask = &usercmd_retired::ATTRIBUTE_MASKS;
        let mut text = Vec::<u8>::with_capacity(32);
        let mut number = [0; 20];
        if cm.tab != 0 {
            text.extend_from_slice(decimal(cm.tab.wrapping_sub(1) as i64, &mut number));
            text.extend_from_slice(b"tab ");
        }
        if cm.verbose > 0 {
            text.extend_from_slice(decimal((cm.verbose - 1) as i64, &mut number));
            text.extend_from_slice(b"verbose ");
        }
        if cm.flags & m_flags[13] != 0 {
            text.extend_from_slice(b"silent! ");
        } else if cm.flags & m_flags[12] != 0 {
            text.extend_from_slice(b"silent ");
        }
        if cm.flags & m_flags[9] != 0 {
            text.extend_from_slice(b"unsilent ");
        }
        let split = cm.split & (m_splits[0] | m_splits[1] | m_splits[2] | m_splits[3]);
        for (kind, word) in [
            (m_splits[0], b"aboveleft ".as_slice()),
            (m_splits[1], b"belowright ".as_slice()),
            (m_splits[3], b"topleft ".as_slice()),
            (m_splits[2], b"botright ".as_slice()),
        ] {
            if split == kind {
                text.extend_from_slice(word);
                break;
            }
        }
        for (kind, word) in [
            (m_splits[4], b"vertical ".as_slice()),
            (m_splits[5], b"horizontal ".as_slice()),
        ] {
            if cm.split & kind != 0 {
                text.extend_from_slice(word);
            }
        }
        for (i, word) in [
            (11, b"sandbox ".as_slice()),
            (10, b"noautocmd ".as_slice()),
            (0, b"browse ".as_slice()),
            (1, b"confirm ".as_slice()),
            (2, b"hide ".as_slice()),
            (3, b"keepalt ".as_slice()),
            (4, b"keepjumps ".as_slice()),
            (5, b"keepmarks ".as_slice()),
            (6, b"keeppatterns ".as_slice()),
            (7, b"lockmarks ".as_slice()),
            (8, b"noswapfile ".as_slice()),
        ] {
            if cm.flags & m_flags[i] != 0 {
                text.extend_from_slice(word);
            }
        }
        if e.argt & mask[7] != 0 {
            if e.addr_count == 1 {
                text.extend_from_slice(decimal(e.line2 as i64, &mut number));
            } else if e.addr_count > 1 {
                text.extend_from_slice(decimal(e.line1 as i64, &mut number));
                text.push(b',');
                text.extend_from_slice(decimal(e.line2 as i64, &mut number));
                e.addr_count = 2;
            }
        }
        let name_index = text.len();
        text.extend_from_slice(bytes(e.cmd));
        if e.argt & mask[0] != 0 && e.forceit != 0 {
            text.push(b'!');
        }
        if e.argt & mask[1] != 0 && e.regname != 0 {
            text.push(b' ');
            text.push(e.regname as u8);
        }
        let arg_items = if args.size > 0 && !args.items.is_null() {
            slice::from_raw_parts(args.items, args.size)
        } else {
            &[]
        };
        e.argc = arg_items.len();
        e.arglens = if !arg_items.is_empty() {
            allocation::reovim_xcalloc(arg_items.len(), mem::size_of::<usize>()).cast()
        } else {
            ptr::null_mut()
        };
        let arg_index = text.len();
        let extra: usize = arg_items.len()
            + 1
            + arg_items
                .iter()
                .map(|item| item.data.string.size)
                .sum::<usize>();
        text.reserve(extra);
        if !arg_items.is_empty() {
            let arglens = slice::from_raw_parts_mut(e.arglens, arg_items.len());
            for (dst_len, item) in arglens.iter_mut().zip(arg_items) {
                let s = item.data.string;
                *dst_len = s.size;
                text.push(b' ');
                if s.size > 0 {
                    text.extend_from_slice(slice::from_raw_parts(s.data, s.size));
                }
            }
        }
        text.push(0);
        let len = text.len();
        let storage = allocation::reovim_xmemdup(text.as_ptr().cast(), len).cast::<u8>();
        drop(text);
        e.cmd = storage.add(name_index);
        e.args = if !arg_items.is_empty() {
            allocation::reovim_xcalloc(arg_items.len(), mem::size_of::<*mut u8>()).cast()
        } else {
            ptr::null_mut()
        };
        let mut offset = arg_index;
        if !arg_items.is_empty() {
            let arglens = slice::from_raw_parts(e.arglens, arg_items.len());
            let arg_ptrs = slice::from_raw_parts_mut(e.args, arg_items.len());
            for (dst_ptr, &arg_len) in arg_ptrs.iter_mut().zip(arglens) {
                offset += 1;
                *dst_ptr = storage.add(offset);
                offset += arg_len;
            }
        }
        e.arg = if !arg_items.is_empty() {
            *e.args
        } else {
            storage.add(len - 1)
        };
        *line = storage;
        let p = crate::command::filename::reovim_replace_makeprg(e, e.arg, line);
        if p != e.arg {
            e.arg = p;
            allocation::reovim_xfree(e.args.cast());
            allocation::reovim_xfree(e.arglens.cast());
            e.args = ptr::null_mut();
            e.arglens = ptr::null_mut();
            e.argc = 0;
        }
    }
}
#[repr(C)]
pub struct ExecuteOptions {
    pub output: bool,
}
#[repr(C)]
#[derive(Default)]
pub struct MagicOptions {
    pub present: u64,
    pub file: bool,
    pub bar: bool,
}
#[repr(C)]
pub struct ModOptions {
    pub present: u64,
    pub silent: bool,
    pub emsg_silent: bool,
    pub unsilent: bool,
    pub filter: Dict,
    pub sandbox: bool,
    pub noautocmd: bool,
    pub browse: bool,
    pub confirm: bool,
    pub hide: bool,
    pub horizontal: bool,
    pub keepalt: bool,
    pub keepjumps: bool,
    pub keepmarks: bool,
    pub keeppatterns: bool,
    pub lockmarks: bool,
    pub noswapfile: bool,
    pub tab: i64,
    pub verbose: i64,
    pub vertical: bool,
    pub split: String,
}
impl Default for ModOptions {
    fn default() -> Self {
        Self {
            present: 0,
            silent: false,
            emsg_silent: false,
            unsilent: false,
            filter: helpers::empty_dict(),
            sandbox: false,
            noautocmd: false,
            browse: false,
            confirm: false,
            hide: false,
            horizontal: false,
            keepalt: false,
            keepjumps: false,
            keepmarks: false,
            keeppatterns: false,
            lockmarks: false,
            noswapfile: false,
            tab: 0,
            verbose: 0,
            vertical: false,
            split: helpers::empty_string(),
        }
    }
}
#[repr(C)]
pub struct FilterOptions {
    pub present: u64,
    pub pattern: String,
    pub force: bool,
}
impl Default for FilterOptions {
    fn default() -> Self {
        Self {
            present: 0,
            pattern: helpers::empty_string(),
            force: false,
        }
    }
}
/// Pure Safe Rust equivalent of C `strtol(s, &endptr, 10)` on LP64.
/// Returns `(value, consumed_bytes)` where `consumed_bytes == 0` when no digits were parsed.
pub(crate) fn parse_c_strtol_base10(bytes: &[u8]) -> (i64, usize) {
    let mut i = 0;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        i += 1;
    }
    let negative = if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
        true
    } else {
        if i < bytes.len() && bytes[i] == b'+' {
            i += 1;
        }
        false
    };
    let digit_start = i;
    let limit: u64 = if negative {
        (i64::MAX as u64) + 1
    } else {
        i64::MAX as u64
    };
    let mut acc: u64 = 0;
    let mut overflow = false;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        let d = (bytes[i] - b'0') as u64;
        if !overflow {
            match acc.checked_mul(10).and_then(|v| v.checked_add(d)) {
                Some(v) if v <= limit => acc = v,
                _ => overflow = true,
            }
        }
        i += 1;
    }
    if i == digit_start {
        return (0, 0);
    }
    let value = if overflow {
        if negative { i64::MIN } else { i64::MAX }
    } else if negative {
        if acc == (i64::MAX as u64) + 1 {
            i64::MIN
        } else {
            -(acc as i64)
        }
    } else {
        acc as i64
    };
    (value, i)
}

pub(crate) fn parse_c_atoi(bytes: &[u8]) -> i32 {
    parse_c_strtol_base10(bytes).0 as i32
}

pub(crate) fn parse_c_decimal_opt(bytes: &[u8]) -> Option<i32> {
    let (value, consumed) = parse_c_strtol_base10(bytes);
    (consumed != 0).then_some(value as i32)
}
fn reject_modifier(e: &mut Error, valid: bool, kind: &[u8], name: *const u8) -> bool {
    if valid {
        return false;
    }
    // SAFETY: `name` is a NUL-terminated command name pointer from `CommandOptions`.
    unsafe {
        let mut text = b"Command cannot accept ".to_vec();
        text.extend_from_slice(kind);
        text.extend_from_slice(b": ");
        text.extend_from_slice(bytes(name));
        fail(e, 1, &text);
    }
    true
}
fn execute(
    id: u64,
    cmd: &CommandOptions,
    opts: &ExecuteOptions,
    a: *mut Arena,
    e: &mut Error,
) -> String {
    // SAFETY: Caller supplies valid API `cmd`/`opts` references, arena pointer, and main-thread editor state.
    unsafe {
        use crate::command::{arguments, ranges};
        let mut ea = empty_exarg();
        let mut info = empty_parse_info();
        let mut line = ptr::null_mut();
        let mut args = helpers::empty_array();
        let mut ret = helpers::empty_string();
        let masks = &usercmd_retired::ATTRIBUTE_MASKS;
        let present = |i: usize| cmd.present & CMD_BITS[i] != 0;
        'command: {
            if !present(0) {
                helpers::reovim_api_api_err_required(e, c"cmd".as_ptr().cast());
                break 'command;
            }
            if *cmd.cmd.data == 0 && !((present(1) && cmd.range.size > 0) || present(7)) {
                expect(e, c"cmd", c"non-empty String", ptr::null());
                break 'command;
            }
            let name = helpers::arena_string(a, cmd.cmd).data;
            ea.cmd = name;
            let mut found =
                lookup::reovim_cmd_find_ex_command((&mut ea as *mut Exarg).cast(), ptr::null_mut());
            if !found.is_null()
                && ea.cmdidx == usercmd_retired::CMD_SIZE
                && (*ea.cmd).is_ascii_uppercase()
                && crate::value::window::eval_retired::reovim_window_has_event(29i32)
            {
                let text = helpers::arena_string(a, cmd.cmd).data;
                let did = crate::autocmd::retired::apply_autocmds(
                    29i32,
                    text,
                    text,
                    true,
                    ptr::null_mut(),
                );
                found = if did && !crate::ex_eval::reovim_aborting() {
                    lookup::reovim_cmd_find_ex_command(
                        (&mut ea as *mut Exarg).cast(),
                        ptr::null_mut(),
                    )
                } else {
                    ea.cmd
                };
            }
            let range_only = ea.cmdidx == usercmd_retired::CMD_SIZE
                && *cmd.cmd.data == 0
                && present(1)
                && cmd.range.size > 0;
            if ea.cmdidx == usercmd_retired::CMD_SIZE
                && *cmd.cmd.data == 0
                && (!present(1) || cmd.range.size == 0)
                && present(7)
            {
                break 'command;
            }
            if !((!found.is_null() && ea.cmdidx != usercmd_retired::CMD_SIZE) || range_only) {
                let mut text = b"Command not found: ".to_vec();
                text.extend_from_slice(bytes(name));
                fail(e, 1, &text);
                break 'command;
            }
            if !range_only && lookup::reovim_cmd_is_ni(ea.cmdidx) {
                let mut text = b"Command not implemented: ".to_vec();
                text.extend_from_slice(bytes(name));
                fail(e, 1, &text);
                break 'command;
            }
            if !range_only {
                let full = if ea.cmdidx == usercmd_retired::CMD_USER
                    || ea.cmdidx == usercmd_retired::CMD_USER_BUF
                {
                    registry::reovim_get_user_command_name(ea.useridx, ea.cmdidx)
                } else {
                    (*crate::command::lookup::commands().add(ea.cmdidx as usize)).name
                };
                if !bytes(full).starts_with(bytes(name)) {
                    let mut text = b"Invalid command: \"".to_vec();
                    text.extend_from_slice(bytes(name));
                    text.push(b'"');
                    fail(e, 1, &text);
                    break 'command;
                }
            }
            if range_only {
                ea.argt = masks[7] | EXTRA_FLAGS[0];
            } else if ea.cmdidx != usercmd_retired::CMD_USER
                && ea.cmdidx != usercmd_retired::CMD_USER_BUF
            {
                ea.argt = (*crate::command::lookup::commands().add(ea.cmdidx as usize)).flags;
            }
            let mut count_arg = false;
            if present(5) {
                if cmd.args.size == 1 && ea.argt & masks[10] != 0 && ea.argt & masks[4] == 0 {
                    let first = *cmd.args.items;
                    let mut numeric = false;
                    let mut count = 0;
                    if first.kind == 2 {
                        numeric = true;
                        count = first.data.integer;
                    } else if first.kind == 4 {
                        let s = first.data.string;
                        if s.size > 0 && !s.data.is_null() {
                            let raw = core::slice::from_raw_parts(s.data, s.size);
                            let cstr_len = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
                            let (n, consumed) = parse_c_strtol_base10(&raw[..cstr_len]);
                            if consumed == cstr_len {
                                numeric = true;
                                count = n;
                            }
                        }
                    }
                    if numeric && count >= 0 {
                        count_arg = true;
                        ea.addr_count = 1;
                        ea.line1 = count as i32;
                        ea.line2 = count as i32;
                        args = helpers::arena_array(a, 0);
                    }
                }
                if !count_arg {
                    let cmd_args = if cmd.args.size > 0 && !cmd.args.items.is_null() {
                        slice::from_raw_parts(cmd.args.items, cmd.args.size)
                    } else {
                        &[]
                    };
                    args = helpers::arena_array(a, cmd_args.len());
                    for &elem in cmd_args {
                        let string = match elem.kind {
                            1 => {
                                let text = if elem.data.boolean { c"1" } else { c"0" };
                                string_object(helpers::arena_string(
                                    a,
                                    borrowed(text.as_ptr().cast()),
                                ))
                            }
                            2 | 8 | 9 | 10 => {
                                let mut number = [0; 20];
                                let text = decimal(elem.data.integer, &mut number);
                                let s = helpers::arena_string(
                                    a,
                                    String {
                                        data: text.as_ptr().cast_mut(),
                                        size: text.len(),
                                    },
                                );
                                string_object(s)
                            }
                            4 => {
                                if iswhite(elem.data.string) {
                                    expect(e, c"command arg", c"non-whitespace", ptr::null());
                                    break 'command;
                                }
                                elem
                            }
                            _ => {
                                expect(
                                    e,
                                    c"command arg",
                                    c"valid type",
                                    helpers::reovim_api_api_typename(elem.kind),
                                );
                                break 'command;
                            }
                        };
                        push(&mut args, string);
                    }
                    if !validate_cmd_arg_count(ea.argt, args.size, masks) {
                        fail(e, 1, b"Wrong number of arguments");
                        break 'command;
                    }
                }
            }
            if !range_only {
                ranges::reovim_cmd_set_address(
                    &mut ea,
                    if args.size > 0 {
                        (*args.items).data.string.data
                    } else {
                        ptr::null_mut()
                    },
                );
            }
            if present(1) {
                if reject_modifier(e, ea.argt & masks[7] != 0, b"range", cmd.cmd.data) {
                    break 'command;
                }
                if cmd.range.size > 2 {
                    expect(e, c"range", c"<=2 elements", ptr::null());
                    break 'command;
                }
                let range_items = if cmd.range.size > 0 && !cmd.range.items.is_null() {
                    slice::from_raw_parts(cmd.range.items, cmd.range.size)
                } else {
                    &[]
                };
                ea.addr_count = range_items.len() as i32;
                for &item in range_items {
                    if item.kind != 2 || item.data.integer < 0 {
                        expect(e, c"range element", c"non-negative Integer", ptr::null());
                        break 'command;
                    }
                }
                if let (Some(&first), Some(&last)) = (range_items.first(), range_items.last()) {
                    ea.line1 = first.data.integer as i32;
                    ea.line2 = last.data.integer as i32;
                }
                if !ranges::reovim_cmd_invalid_range(&mut ea).is_null() {
                    invalid(e, c"range", c"".as_ptr().cast(), 0);
                    break 'command;
                }
            }
            if ea.addr_count == 0 {
                if ea.argt & masks[8] != 0 {
                    ranges::reovim_cmd_all_range(&mut ea);
                } else {
                    let n = ranges::reovim_cmd_default_range(&mut ea);
                    ea.line1 = n;
                    ea.line2 = if ea.addr_type == usercmd_retired::ATTRIBUTE_CONTEXTS[2] {
                        1
                    } else {
                        n
                    };
                }
            }
            if present(2) {
                if count_arg {
                    fail(e, 1, b"Cannot specify both 'count' and numeric argument");
                    break 'command;
                }
                if reject_modifier(e, ea.argt & masks[10] != 0, b"count", cmd.cmd.data) {
                    break 'command;
                }
                if cmd.count < 0 {
                    expect(e, c"count", c"non-negative Integer", ptr::null());
                    break 'command;
                }
                ranges::reovim_cmd_set_count(&mut ea, cmd.count as i32, true);
            }
            if present(3) {
                if reject_modifier(e, ea.argt & masks[1] != 0, b"register", cmd.cmd.data) {
                    break 'command;
                }
                if cmd.reg.size != 1 {
                    expect(e, c"reg", c"single character", cmd.reg.data);
                    break 'command;
                }
                let reg = *cmd.reg.data;
                if reg == b'=' {
                    fail(e, 1, b"Cannot use register \"=");
                    break 'command;
                }
                if !crate::input::register::reovim_valid_yank_reg(
                    reg as i8 as i32,
                    ea.cmdidx != usercmd_retired::CMD_USER
                        && ea.cmdidx != usercmd_retired::CMD_USER_BUF
                        && ![344i32, 197].contains(&ea.cmdidx),
                ) {
                    let mut text = b"Invalid register: \"".to_vec();
                    text.push(reg);
                    fail(e, 1, &text);
                    break 'command;
                }
                ea.regname = reg as i32;
            }
            ea.forceit = i32::from(cmd.bang);
            if reject_modifier(
                e,
                ea.forceit == 0 || ea.argt & masks[0] != 0,
                b"bang",
                cmd.cmd.data,
            ) {
                break 'command;
            }
            if present(6) {
                let mut magic = MagicOptions::default();
                if !helpers::reovim_api_api_dict_to_keydict(
                    (&mut magic as *mut MagicOptions).cast(),
                    KeyDict_cmd_magic_get_field,
                    cmd.magic,
                    e,
                ) {
                    break 'command;
                }
                info.file = if magic.present & [1u64 << 2, 1 << 1][0] != 0 {
                    magic.file
                } else {
                    ea.argt & masks[12] != 0
                };
                info.bar = if magic.present & [1u64 << 2, 1 << 1][1] != 0 {
                    magic.bar
                } else {
                    ea.argt & masks[3] != 0
                };
                if info.file {
                    ea.argt |= masks[12];
                } else {
                    ea.argt &= !masks[12];
                }
            } else {
                info.file = ea.argt & masks[12] != 0;
                info.bar = ea.argt & masks[3] != 0;
            }
            if present(7) {
                let mut mods = ModOptions::default();
                if !helpers::reovim_api_api_dict_to_keydict(
                    (&mut mods as *mut ModOptions).cast(),
                    KeyDict_cmd_mods_get_field,
                    cmd.mods,
                    e,
                ) {
                    break 'command;
                }
                if mods.present & MOD_BITS[3] != 0 {
                    let mut filter = FilterOptions::default();
                    if !helpers::reovim_api_api_dict_to_keydict(
                        (&mut filter as *mut FilterOptions).cast(),
                        KeyDict_cmd_mods_filter_get_field,
                        mods.filter,
                        e,
                    ) {
                        break 'command;
                    }
                    if filter.present & super::keydict_masks::cmd_mods_filter::BIT_PATTERN != 0 {
                        info.modifiers.filter_force = filter.force;
                        if *filter.pattern.data != 0 || filter.force {
                            info.modifiers.filter_pattern =
                                helpers::reovim_api_string_to_cstr(filter.pattern);
                            (*info.modifiers.filter_match.as_mut_ptr()).prog =
                                crate::regex::reovim_vim_regcomp(
                                    info.modifiers.filter_pattern,
                                    1i32,
                                );
                        }
                    }
                }
                if mods.present & MOD_BITS[16] != 0 && (mods.tab as i32) >= 0 {
                    info.modifiers.tab = (mods.tab as i32).wrapping_add(1);
                }
                if mods.present & MOD_BITS[17] != 0 && (mods.verbose as i32) >= 0 {
                    info.modifiers.verbose = (mods.verbose as i32).wrapping_add(1);
                }
                let m_flags = &usercmd_retired::MODIFIER_FLAGS;
                let m_splits = &usercmd_retired::MODIFIER_SPLITS;
                if mods.vertical {
                    info.modifiers.split |= m_splits[4];
                }
                if mods.horizontal {
                    info.modifiers.split |= m_splits[5];
                }
                if mods.present & MOD_BITS[19] != 0 {
                    let Some(split) = parse_mod_split(bytes(mods.split.data), m_splits) else {
                        invalid(e, c"mods.split", c"".as_ptr().cast(), 0);
                        break 'command;
                    };
                    info.modifiers.split |= split;
                }
                let values = [
                    mods.browse,
                    mods.confirm,
                    mods.hide,
                    mods.keepalt,
                    mods.keepjumps,
                    mods.keepmarks,
                    mods.keeppatterns,
                    mods.lockmarks,
                    mods.noswapfile,
                    mods.unsilent,
                    mods.noautocmd,
                    mods.sandbox,
                    mods.silent,
                    mods.emsg_silent,
                ];
                for (i, value) in values.iter().enumerate() {
                    if *value {
                        info.modifiers.flags |= m_flags[i];
                    }
                }
                if info.modifiers.flags & m_flags[13] != 0 {
                    info.modifiers.flags |= m_flags[12];
                }
                if info.modifiers.flags & m_flags[11] != 0 && ea.argt & EXTRA_FLAGS[0] == 0 {
                    fail(e, 1, b"Command cannot be run in sandbox");
                    break 'command;
                }
            }
            build(&mut line, &mut ea, &info, args);
            ea.cmdlinep = &mut line;
            if ea.argt & EXTRA_FLAGS[1] != 0 {
                while *ea.arg == b'+' && *ea.arg.add(1) == b'+' {
                    let old = ea.arg;
                    let status = arguments::reovim_cmd_getargopt((&mut ea as *mut Exarg).cast());
                    if status == 0 && !lookup::reovim_cmd_is_ni(ea.cmdidx) {
                        invalid(e, c"argument ", old, 0);
                        break 'command;
                    }
                }
            }
            if ea.argt & EXTRA_FLAGS[2] != 0 && ea.usefilter == 0 {
                ea.do_ecmd_cmd = arguments::reovim_cmd_getargcmd(&mut ea.arg);
            }
            let (mut capture, old_silent, old_redir, old_capture, old_col) = (
                GArray {
                    len: 0,
                    maxlen: 0,
                    itemsize: 1,
                    growsize: 80,
                    data: ptr::null_mut(),
                },
                reovim_base::editor_globals::msg_silent(),
                *crate::message::host::redirect_off(),
                *crate::message::host::capture(),
                reovim_base::editor_globals::msg_col(),
            );
            if opts.output {
                *crate::message::host::capture().cast_mut() = &mut capture;
            }
            let mut saved = helpers::TryState::default();
            helpers::reovim_api_try_enter(&mut saved);
            if opts.output {
                reovim_base::editor_globals::add_msg_silent(1);
                *crate::message::host::redirect_off() = false;
                reovim_base::editor_globals::set_msg_col(0);
            }
            let context = helpers::reovim_api_api_set_sctx(id);
            dispatch::reovim_execute_cmd(&mut ea, (&mut info as *mut ParseInfo).cast(), false);
            *crate::api::helpers::helpers_hf::script() = context;
            if opts.output {
                *crate::message::host::capture().cast_mut() = old_capture;
                reovim_base::editor_globals::set_msg_silent(old_silent);
                *crate::message::host::redirect_off() = old_redir;
                reovim_base::editor_globals::set_msg_col(old_col);
            }
            helpers::reovim_api_try_leave(&saved, e);
            if e.kind == -1 && opts.output && capture.len > 1 {
                ret = helpers::arena_string(
                    a,
                    String {
                        data: capture.data,
                        size: capture.len as usize,
                    },
                );
                if *ret.data == b'\n' {
                    ret.data = ret.data.add(1);
                    ret.size -= 1;
                }
            }
            if opts.output {
                crate::garray::reovim_ga_clear(&mut capture);
            }
        }
        allocation::reovim_xfree(line.cast());
        allocation::reovim_xfree(ea.args.cast());
        allocation::reovim_xfree(ea.arglens.cast());
        ret
    }
}

// `api/command.c` is not compiled under REOVIM_RUST_CORE: its Host table and API entry
// points live here.
use crate::api::dispatch_retired::{
    KeyDict_cmd_magic_get_field, KeyDict_cmd_mods_filter_get_field, KeyDict_cmd_mods_get_field,
};
use crate::completion::user_context::usercmd_retired;
macro_rules! entry{($symbol:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains Neovim's `api/command.c` C entry point contract.
 pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{
     // SAFETY: C API caller satisfies Neovim's `api/command.c` entry-point contract.
     unsafe{$body}
 }
}}
macro_rules! entry_export{($symbol:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains Neovim's `api/command.c` C entry point contract.
 #[unsafe(export_name=$symbol)]pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{
     // SAFETY: C API caller satisfies Neovim's `api/command.c` entry-point contract.
     unsafe{$body}
 }
}}
entry!("nvim_parse_cmd",entry_nvim_parse_cmd,(input:String,o:*const c_void,a:*mut Arena,e:*mut Error)->CommandOptions,parse(input,o,a,&mut *e));
entry_export!("nvim_cmd",entry_nvim_cmd,(id:u64,cmd:*const CommandOptions,opts:*const ExecuteOptions,a:*mut Arena,e:*mut Error)->String,execute(id,&*cmd,&*opts,a,&mut *e));
entry_export!("nvim_create_user_command",entry_nvim_create_user_command,(id:u64,name:String,cmd:Object,o:*mut UserOptions,e:*mut Error)->(),create_global(id,name,cmd,&mut *o,&mut *e));
entry!("nvim_del_user_command",entry_nvim_del_user_command,(name:String,e:*mut Error)->(),delete_global(name,&mut *e));
entry!("nvim_buf_create_user_command",entry_nvim_buf_create_user_command,(id:u64,bid:i32,name:String,cmd:Object,o:*mut UserOptions,e:*mut Error)->(),create_buffer(id,bid,name,cmd,&mut *o,&mut *e));
entry!("nvim_buf_del_user_command",entry_nvim_buf_del_user_command,(id:i32,name:String,e:*mut Error)->(),delete_buffer(id,name,&mut *e));
entry!("create_user_command",entry_create_user_command,(id:u64,name:String,cmd:Object,o:*mut UserOptions,local:i32,e:*mut Error)->(),create(id,name,cmd,&mut *o,local,&mut *e));
entry_export!("nvim_get_commands",entry_nvim_get_commands,(o:*const GetOptions,a:*mut Arena,e:*mut Error)->Dict,get_global(&*o,a,&mut *e));
entry!("nvim_buf_get_commands",entry_nvim_buf_get_commands,(id:i32,o:*const GetOptions,a:*mut Arena,e:*mut Error)->Dict,get_buffer(id,&*o,a,&mut *e));

const USER_BITS: [u64; 12] = [
    super::keydict_masks::user_command::BIT_ADDR,
    super::keydict_masks::user_command::BIT_BANG,
    super::keydict_masks::user_command::BIT_BAR,
    super::keydict_masks::user_command::BIT_COMPLETE,
    super::keydict_masks::user_command::BIT_COUNT,
    super::keydict_masks::user_command::BIT_DESC,
    super::keydict_masks::user_command::BIT_FORCE,
    super::keydict_masks::user_command::BIT_KEEPSCRIPT,
    super::keydict_masks::user_command::BIT_NARGS,
    super::keydict_masks::user_command::BIT_PREVIEW,
    super::keydict_masks::user_command::BIT_RANGE,
    super::keydict_masks::user_command::BIT_REGISTER,
];
const CMD_BITS: [u64; 11] = [
    super::keydict_masks::cmd::BIT_CMD,
    super::keydict_masks::cmd::BIT_RANGE,
    super::keydict_masks::cmd::BIT_COUNT,
    super::keydict_masks::cmd::BIT_REG,
    super::keydict_masks::cmd::BIT_BANG,
    super::keydict_masks::cmd::BIT_ARGS,
    super::keydict_masks::cmd::BIT_MAGIC,
    super::keydict_masks::cmd::BIT_MODS,
    super::keydict_masks::cmd::BIT_NARGS,
    super::keydict_masks::cmd::BIT_ADDR,
    super::keydict_masks::cmd::BIT_NEXTCMD,
];
const ADDRESS_KINDS: [i32; 8] = [0, 2, 4, 3, 1, 5, 8, 11];
const EXTRA_FLAGS: [u32; 3] = [0x40000, 0x20000, 0x4000];
const MOD_BITS: [u64; 20] = [
    super::keydict_masks::cmd_mods::BIT_SILENT,
    super::keydict_masks::cmd_mods::BIT_EMSG_SILENT,
    super::keydict_masks::cmd_mods::BIT_UNSILENT,
    super::keydict_masks::cmd_mods::BIT_FILTER,
    super::keydict_masks::cmd_mods::BIT_SANDBOX,
    super::keydict_masks::cmd_mods::BIT_NOAUTOCMD,
    super::keydict_masks::cmd_mods::BIT_BROWSE,
    super::keydict_masks::cmd_mods::BIT_CONFIRM,
    super::keydict_masks::cmd_mods::BIT_HIDE,
    super::keydict_masks::cmd_mods::BIT_HORIZONTAL,
    super::keydict_masks::cmd_mods::BIT_KEEPALT,
    super::keydict_masks::cmd_mods::BIT_KEEPJUMPS,
    super::keydict_masks::cmd_mods::BIT_KEEPMARKS,
    super::keydict_masks::cmd_mods::BIT_KEEPPATTERNS,
    super::keydict_masks::cmd_mods::BIT_LOCKMARKS,
    super::keydict_masks::cmd_mods::BIT_NOSWAPFILE,
    super::keydict_masks::cmd_mods::BIT_TAB,
    super::keydict_masks::cmd_mods::BIT_VERBOSE,
    super::keydict_masks::cmd_mods::BIT_VERTICAL,
    super::keydict_masks::cmd_mods::BIT_SPLIT,
];

#[cfg(test)]
mod tests {
    #[test]
    fn decimal_signed_boundaries() {
        for value in [
            i64::MIN,
            i64::MIN + 1,
            -2147483648,
            -100,
            -10,
            -1,
            0,
            1,
            9,
            10,
            100,
            2147483647,
            i64::MAX,
        ] {
            let mut scratch = [0; 20];
            assert_eq!(
                super::decimal(value, &mut scratch),
                value.to_string().as_bytes()
            );
        }
    }

    #[test]
    fn parse_c_strtol_and_atoi_parity() {
        assert_eq!(super::parse_c_strtol_base10(b"42"), (42, 2));
        assert_eq!(super::parse_c_strtol_base10(b"  -123abc"), (-123, 6));
        assert_eq!(super::parse_c_strtol_base10(b"\t+007"), (7, 5));
        assert_eq!(super::parse_c_strtol_base10(b"   "), (0, 0));
        assert_eq!(super::parse_c_strtol_base10(b"+"), (0, 0));
        assert_eq!(super::parse_c_strtol_base10(b"-"), (0, 0));
        assert_eq!(super::parse_c_strtol_base10(b""), (0, 0));
        assert_eq!(
            super::parse_c_strtol_base10(b"9223372036854775807"),
            (i64::MAX, 19)
        );
        assert_eq!(
            super::parse_c_strtol_base10(b"-9223372036854775808"),
            (i64::MIN, 20)
        );
        assert_eq!(
            super::parse_c_strtol_base10(b"99999999999999999999999x"),
            (i64::MAX, 23)
        );
        assert_eq!(
            super::parse_c_strtol_base10(b"-99999999999999999999999"),
            (i64::MIN, 24)
        );
        assert_eq!(super::parse_c_atoi(b" 100 "), 100);
        assert_eq!(super::parse_c_atoi(b"abc"), 0);
        assert_eq!(super::parse_c_decimal_opt(b" 80x"), Some(80));
        assert_eq!(super::parse_c_decimal_opt(b"   "), None);
    }

    #[test]
    fn command_options_default_is_zeroed_without_unsafe() {
        let opts = super::CommandOptions::default();
        assert_eq!(opts.present, 0);
        assert_eq!(opts.count, 0);
        assert!(!opts.bang);
        assert!(opts.cmd.data.is_null());
        assert_eq!(opts.range.size, 0);
        assert_eq!(opts.args.size, 0);
        assert_eq!(opts.magic.size, 0);
        assert_eq!(opts.mods.size, 0);
        assert_eq!(opts.nargs.kind, 0);
    }

    #[test]
    fn split_map_lhs_rhs_and_blank_checks() {
        assert_eq!(
            super::split_map_lhs_rhs(b"<leader>ff :echo 1"),
            (10, Some(11))
        );
        assert_eq!(super::split_map_lhs_rhs(b"a\t  b c"), (1, Some(4)));
        assert_eq!(super::split_map_lhs_rhs(b"onlylhs"), (7, None));
        assert_eq!(super::split_map_lhs_rhs(b"lhs   \t"), (3, None));
        assert_eq!(super::split_map_lhs_rhs(b""), (0, None));
        assert!(super::is_ascii_blank(b" \t "));
        assert!(!super::is_ascii_blank(b" x "));
    }

    #[test]
    fn safe_defaults_and_validators_without_unsafe() {
        let ea = super::empty_exarg();
        assert!(ea.cmd.is_null());
        assert_eq!(ea.argc, 0);
        let info = super::empty_parse_info();
        assert!(!info.file && !info.bar);
        assert!(info.modifiers.filter_pattern.is_null());

        let magic = super::MagicOptions::default();
        assert_eq!(magic.present, 0);
        assert!(!magic.file && !magic.bar);
        let mods = super::ModOptions::default();
        assert_eq!(mods.present, 0);
        assert_eq!(mods.filter.size, 0);
        assert!(mods.split.data.is_null());
        let filter = super::FilterOptions::default();
        assert_eq!(filter.present, 0);
        assert!(!filter.force);

        let masks = [0u32, 0, 0, 0, 0x1, 0x2, 0x4];
        assert!(super::validate_cmd_arg_count(0x1 | 0x2 | 0x4, 1, &masks));
        assert!(!super::validate_cmd_arg_count(0x1 | 0x2 | 0x4, 0, &masks));
        assert!(super::validate_cmd_arg_count(0x1 | 0x2, 0, &masks));
        assert!(!super::validate_cmd_arg_count(0x1 | 0x2, 2, &masks));
        assert!(super::validate_cmd_arg_count(0x1 | 0x4, 3, &masks));
        assert!(!super::validate_cmd_arg_count(0x1 | 0x4, 0, &masks));
        assert!(super::validate_cmd_arg_count(0x1, 5, &masks));
        assert!(super::validate_cmd_arg_count(0, 0, &masks));
        assert!(!super::validate_cmd_arg_count(0, 1, &masks));

        let splits = [10, 20, 30, 40];
        assert_eq!(super::parse_mod_split(b"", &splits), Some(0));
        assert_eq!(super::parse_mod_split(b"aboveleft", &splits), Some(10));
        assert_eq!(super::parse_mod_split(b"rightbelow", &splits), Some(20));
        assert_eq!(super::parse_mod_split(b"botright", &splits), Some(30));
        assert_eq!(super::parse_mod_split(b"topleft", &splits), Some(40));
        assert_eq!(super::parse_mod_split(b"sideways", &splits), None);
    }

    #[test]
    fn nargs_indicator_addr_type_and_split_mod_names() {
        let masks = [0u32, 0, 0, 0, 0x1, 0x2, 0x4];
        assert_eq!(super::nargs_indicator(0, &masks), b'0');
        assert_eq!(super::nargs_indicator(0x1, &masks), b'*');
        assert_eq!(super::nargs_indicator(0x1 | 0x2, &masks), b'?');
        assert_eq!(super::nargs_indicator(0x1 | 0x4, &masks), b'+');
        assert_eq!(super::nargs_indicator(0x1 | 0x2 | 0x4, &masks), b'1');

        assert_eq!(super::addr_type_name(0), c"line");
        assert_eq!(super::addr_type_name(4), c"buf");
        assert_eq!(super::addr_type_name(11), c"none");
        assert_eq!(super::addr_type_name(999), c"?");

        let m_splits = [1, 2, 4, 8];
        assert_eq!(super::split_mod_name(0, &m_splits), c"");
        assert_eq!(super::split_mod_name(1, &m_splits), c"aboveleft");
        assert_eq!(super::split_mod_name(2, &m_splits), c"belowright");
        assert_eq!(super::split_mod_name(8, &m_splits), c"topleft");
        assert_eq!(super::split_mod_name(4 | 8, &m_splits), c"botright");
    }
}
