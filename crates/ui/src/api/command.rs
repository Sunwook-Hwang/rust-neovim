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
    mem, ptr,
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
unsafe fn has(o: &UserOptions, k: usize) -> bool {
    o.present & USER_BITS[k] != 0
}
unsafe fn bytes<'a>(p: *const u8) -> &'a [u8] {
    unsafe { CStr::from_ptr(p.cast()).to_bytes() }
}
unsafe fn helper() -> &'static helpers::Host {
    unsafe { &*crate::api::vim::vim_hf::helpers() }
}
unsafe fn fail(e: *mut Error, kind: i32, text: &[u8]) {
    unsafe { helpers::set_error(helper(), e, kind, text) }
}
unsafe fn invalid(e: *mut Error, key: &CStr, text: *const u8, n: i64) {
    unsafe {
        helpers::reovim_api_api_err_invalid(
            crate::api::vim::vim_hf::helpers(),
            e,
            key.as_ptr().cast(),
            text,
            n,
            true,
        )
    }
}
unsafe fn expect(e: *mut Error, key: &CStr, want: &CStr, actual: *const u8) {
    unsafe {
        helpers::expected(
            helper(),
            e,
            key.as_ptr().cast(),
            want.as_ptr().cast(),
            actual,
        )
    }
}
unsafe fn parse_map(arg: *const u8, arena: *mut Arena) -> Array {
    unsafe {
        let all = bytes(arg);
        let short = all.len().min(8);
        let mut lhs = all[..short]
            .iter()
            .position(|b| matches!(b, b' ' | b'\t'))
            .unwrap_or(short);
        if lhs == 8 {
            let start = arg.add(lhs);
            let space = crate::text::reovim_text_memscan(start, b' ' as _, all.len() - lhs);
            let end = crate::text::reovim_text_memscan(
                start,
                b'\t' as _,
                space.offset_from(start) as usize,
            );
            lhs = end.offset_from(arg) as usize;
        }
        let mut out = helpers::arena_array(helper(), arena, 2);
        out.items.write(Object {
            kind: 4,
            data: ApiData {
                string: String {
                    data: arg.cast_mut(),
                    size: lhs,
                },
            },
        });
        out.size = 1;
        let mut rhs = lhs;
        while rhs < all.len() && matches!(all[rhs], b' ' | b'\t') {
            rhs += 1;
        }
        if rhs < all.len() {
            out.items.add(1).write(Object {
                kind: 4,
                data: ApiData {
                    string: String {
                        data: arg.add(rhs).cast_mut(),
                        size: all.len() - rhs,
                    },
                },
            });
            out.size = 2;
        }
        out
    }
}
unsafe fn iswhite(s: String) -> bool {
    unsafe {
        if s.size == 0 {
            return true;
        }
        core::slice::from_raw_parts(s.data, s.size)
            .iter()
            .all(|b| matches!(b, b' ' | b'\t'))
    }
}
unsafe fn delete_buffer(id: i32, name: String, e: *mut Error) {
    unsafe {
        let array = if id == -1 {
            usercmd_retired::ucmds_ptr()
        } else {
            let b = helpers::reovim_api_find_buffer_by_handle(
                crate::api::vim::vim_hf::helpers(),
                id,
                e,
            );
            if (*e).kind != -1 {
                return;
            }
            b.byte_add(usercmd_retired::BUF_UCMDS).cast::<GArray>()
        };
        use crate::ffi::libc_ext::strcmp;
        if (*array).len > 0 {
            let commands =
                core::slice::from_raw_parts((*array).data.cast::<Command>(), (*array).len as usize);
            let i = commands.partition_point(|cmd| strcmp(cmd.name, name.data) < 0);
            if i < commands.len() && strcmp(commands[i].name, name.data) == 0 {
                let cmd = (*array).data.cast::<Command>().add(i);
                registry::reovim_free_ucmd(cmd);
                (*array).len -= 1;
                if i < (*array).len as usize {
                    ptr::copy(cmd.add(1), cmd, (*array).len as usize - i);
                }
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
unsafe fn delete_global(name: String, e: *mut Error) {
    unsafe { delete_buffer(-1, name, e) }
}
unsafe fn get_buffer(id: i32, o: *const GetOptions, a: *mut Arena, e: *mut Error) -> Dict {
    unsafe {
        if (*e).kind != -1 {
            return helpers::empty_dict();
        }
        if id == -1 {
            if (*o).builtin {
                fail(e, 1, b"builtin=true not implemented");
                return helpers::empty_dict();
            }
            return metadata::reovim_commands_array(ptr::null_mut(), a.cast());
        }
        let b =
            helpers::reovim_api_find_buffer_by_handle(crate::api::vim::vim_hf::helpers(), id, e);
        if (*o).builtin || b.is_null() {
            helpers::empty_dict()
        } else {
            metadata::reovim_commands_array(b, a.cast())
        }
    }
}
unsafe fn get_global(o: *const GetOptions, a: *mut Arena, e: *mut Error) -> Dict {
    unsafe { get_buffer(-1, o, a, e) }
}
unsafe fn create_global(id: u64, name: String, cmd: Object, o: *mut UserOptions, e: *mut Error) {
    unsafe { create(id, name, cmd, o, 0, e) }
}
unsafe fn create_buffer(
    id: u64,
    bid: i32,
    name: String,
    cmd: Object,
    o: *mut UserOptions,
    e: *mut Error,
) {
    unsafe {
        let b =
            helpers::reovim_api_find_buffer_by_handle(crate::api::vim::vim_hf::helpers(), bid, e);
        if (*e).kind != -1 {
            return;
        }
        let curbuf: *mut *mut c_void = (&raw mut crate::startup::globals_retired::curbuf).cast();
        let old = *curbuf;
        *curbuf = b;
        create(id, name, cmd, o, usercmd_retired::UC_BUFFER, e);
        *curbuf = old;
    }
}
/// Copy a Steel `complete`/`preview` function into a `LuaRef` slot (`< -2`), as keymaps do.
fn steel_option_slot(option: &Object) -> Option<i32> {
    match script_ref_parts(option) {
        Some((ScriptEngine::Steel, id)) if option.kind == SCRIPT_REF => {
            script::steel_keymap_slot(script::copy_ref(ScriptEngine::Steel, id))
        }
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)] // Preserve Native create_user_command ownership boundary.
unsafe fn create(
    id: u64,
    name: String,
    cmd: Object,
    o: *mut UserOptions,
    local: i32,
    e: *mut Error,
) {
    unsafe {
        let o = &mut *o;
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
        let mut steel_reference = 0;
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
            if (*e).kind != -1 {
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
                    if let Some(slot) = steel_option_slot(&o.complete) {
                        context = usercmd_retired::EXPAND_USER_LUA;
                        completion_reference = slot;
                    } else if has(o, COMPLETE) {
                        expect(e, c"complete", c"Function or String", ptr::null());
                        break 'validate;
                    }
                }
            }
            if has(o, PREVIEW) {
                if o.preview.kind == 7 {
                    preview_reference = o.preview.data.lua_ref;
                    o.preview.data.lua_ref = usercmd_retired::LUA_NOREF;
                } else if let Some(slot) = steel_option_slot(&o.preview) {
                    preview_reference = slot;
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
                        reference = executor::reovim_lua_copy_ref(
                            cmd.data.lua_ref,
                            crate::api::vim::vim_hf::lua(),
                        );
                    } else if let Some((ScriptEngine::Steel, reference)) = script_ref_parts(&cmd) {
                        steel_reference = script::copy_ref(ScriptEngine::Steel, reference);
                        if steel_reference <= 0 {
                            fail(e, 1, b"Invalid Steel command callback");
                            break 'validate;
                        }
                    } else if let Some((ScriptEngine::Native, reference)) = script_ref_parts(&cmd) {
                        let copied = script::copy_ref(ScriptEngine::Native, reference);
                        if copied <= 0 {
                            fail(e, 1, b"Invalid Native command callback");
                            break 'validate;
                        }
                        steel_reference = -copied;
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
            let saved = helpers::reovim_api_api_set_sctx(crate::api::vim::vim_hf::helpers(), id);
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
                steel_reference,
                force,
            );
            *crate::api::helpers::helpers_hf::script() = saved;
            if status != 1 {
                fail(e, 0, b"Failed to create user command");
            }
            return;
        }
        if steel_reference > 0 {
            script::free_ref(ScriptEngine::Steel, steel_reference);
        } else if steel_reference < 0 {
            script::free_ref(ScriptEngine::Native, -steel_reference);
        }
        for ref_ in [reference, completion_reference, preview_reference] {
            if let Some(id) = script::steel_keymap_ref(ref_) {
                script::free_ref(ScriptEngine::Steel, id);
            } else if ref_ != usercmd_retired::LUA_NOREF {
                executor::reovim_lua_free_ref(ref_, crate::api::vim::vim_hf::lua());
            }
        }
        allocation::reovim_xfree(
            completion_argument.cast(),
            &raw const crate::foundations::memory_retired::reovim_allocation_host,
        );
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
unsafe fn parse(
    input: String,
    _opts: *const c_void,
    a: *mut Arena,
    e: *mut Error,
) -> CommandOptions {
    unsafe {
        let mut out = mem::zeroed::<CommandOptions>();
        let mut ea = mem::zeroed::<Exarg>();
        let mut info = mem::zeroed::<ParseInfo>();
        let mut cmdline = allocation::reovim_arena_memdupz(
            a,
            input.data.cast(),
            input.size,
            crate::api::helpers::helpers_hf::allocation(),
        )
        .cast::<u8>();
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
        let lookup = &*(*dispatch_native::range()).lookup();
        let masks = &usercmd_retired::ATTRIBUTE_MASKS;
        let length = bytes(ea.arg).len();
        let mut args = helpers::empty_array();
        if ea.cmdidx != usercmd_retired::CMD_SIZE
            && lookup::reovim_cmd_is_map(ea.cmdidx, (*dispatch_native::range()).lookup())
            && *ea.arg != 0
        {
            args = parse_map(ea.arg, a);
        } else if ea.argt & masks[5] != 0 {
            if *ea.arg != 0 {
                args = helpers::arena_array(helper(), a, 1);
                push(
                    &mut args,
                    string_object(String {
                        data: ea.arg,
                        size: length,
                    }),
                );
            }
        } else {
            let (mut end, mut len, mut done) = (0, 0, false);
            let mut buf = allocation::reovim_arena_alloc(
                a,
                length + 1,
                false,
                crate::api::helpers::helpers_hf::allocation(),
            )
            .cast::<u8>();
            args = helpers::arena_array(
                helper(),
                a,
                user::reovim_uc_nargs_upper_bound(ea.arg, length),
            );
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
            (*(*(&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>())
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
            (*lookup.commands().add(ea.cmdidx as usize)).name
        };
        out.cmd = borrowed(name);
        out.present |= CMD_BITS[0];
        if ea.argt & masks[7] != 0 && ea.addr_count > 0 {
            let mut range = helpers::arena_array(helper(), a, 2);
            if ea.addr_count > 1 {
                push(&mut range, integer(ea.line1 as i64));
            }
            push(&mut range, integer(ea.line2 as i64));
            out.range = range;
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
                helper(),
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
        let nargs = if ea.argt & masks[4] != 0 {
            if ea.argt & masks[5] != 0 {
                if ea.argt & masks[6] != 0 { b'1' } else { b'?' }
            } else if ea.argt & masks[6] != 0 {
                b'+'
            } else {
                b'*'
            }
        } else {
            b'0'
        };
        let chars = [nargs, 0];
        out.nargs = string_object(helpers::arena_string(
            helper(),
            a,
            String {
                data: chars.as_ptr().cast_mut(),
                size: 1,
            },
        ));
        out.present |= CMD_BITS[8];
        let addresses = [
            c"line", c"arg", c"buf", c"load", c"win", c"tab", c"qf", c"none",
        ];
        let addr = ADDRESS_KINDS
            .iter()
            .position(|kind| *kind == ea.addr_type)
            .map_or(c"?", |i| addresses[i]);
        out.addr = borrowed(addr.as_ptr().cast());
        out.nextcmd = borrowed(ea.nextcmd);
        out.present |= CMD_BITS[9] | CMD_BITS[10];
        let mut mods = helpers::arena_dict(helper(), a, 20);
        let mut filter = helpers::arena_dict(helper(), a, 2);
        put(
            &mut filter,
            c"pattern",
            string_object(helpers::arena_string(
                helper(),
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
        let split = if info.modifiers.split & m_splits[2] != 0 {
            c"botright"
        } else if info.modifiers.split & m_splits[3] != 0 {
            c"topleft"
        } else if info.modifiers.split & m_splits[1] != 0 {
            c"belowright"
        } else if info.modifiers.split & m_splits[0] != 0 {
            c"aboveleft"
        } else {
            c""
        };
        put(
            &mut mods,
            c"split",
            string_object(borrowed(split.as_ptr().cast())),
        );
        out.mods = mods;
        out.present |= CMD_BITS[7];
        let mut magic = helpers::arena_dict(helper(), a, 2);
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
unsafe fn build(line: *mut *mut u8, ea: *mut Exarg, info: *const ParseInfo, args: Array) {
    unsafe {
        let e = &mut *ea;
        let cm = &(*info).modifiers;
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
        let alloc = crate::api::helpers::helpers_hf::allocation();
        e.argc = args.size;
        e.arglens = if args.size > 0 {
            allocation::reovim_xcalloc(args.size, mem::size_of::<usize>(), alloc).cast()
        } else {
            ptr::null_mut()
        };
        let arg_index = text.len();
        let mut extra = args.size + 1;
        for i in 0..args.size {
            extra += (*args.items.add(i)).data.string.size;
        }
        text.reserve(extra);
        for i in 0..args.size {
            let s = (*args.items.add(i)).data.string;
            *e.arglens.add(i) = s.size;
            text.push(b' ');
            if s.size > 0 {
                text.extend_from_slice(core::slice::from_raw_parts(s.data, s.size));
            }
        }
        text.push(0);
        let len = text.len();
        let storage = allocation::reovim_xmemdup(text.as_ptr().cast(), len, alloc).cast::<u8>();
        drop(text);
        e.cmd = storage.add(name_index);
        e.args = if args.size > 0 {
            allocation::reovim_xcalloc(args.size, mem::size_of::<*mut u8>(), alloc).cast()
        } else {
            ptr::null_mut()
        };
        let mut offset = arg_index;
        for i in 0..args.size {
            offset += 1;
            *e.args.add(i) = storage.add(offset);
            offset += *e.arglens.add(i);
        }
        e.arg = if args.size > 0 {
            *e.args
        } else {
            storage.add(len - 1)
        };
        *line = storage;
        let p = crate::command::filename::reovim_replace_makeprg(ea, e.arg, line);
        if p != e.arg {
            e.arg = p;
            allocation::reovim_xfree(e.args.cast(), alloc);
            allocation::reovim_xfree(e.arglens.cast(), alloc);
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
#[repr(C)]
pub struct FilterOptions {
    pub present: u64,
    pub pattern: String,
    pub force: bool,
}
use crate::ffi::libc_ext::strtol;
unsafe fn reject_modifier(e: *mut Error, valid: bool, kind: &[u8], name: *const u8) -> bool {
    unsafe {
        if valid {
            return false;
        }
        let mut text = b"Command cannot accept ".to_vec();
        text.extend_from_slice(kind);
        text.extend_from_slice(b": ");
        text.extend_from_slice(bytes(name));
        fail(e, 1, &text);
        true
    }
}
unsafe fn execute(
    id: u64,
    cmd: *const CommandOptions,
    opts: *const ExecuteOptions,
    a: *mut Arena,
    e: *mut Error,
) -> String {
    unsafe {
        use crate::command::{arguments, ranges};
        let cmd = &*cmd;
        let opts = &*opts;
        let mut ea = mem::zeroed::<Exarg>();
        let mut info = mem::zeroed::<ParseInfo>();
        let mut line = ptr::null_mut();
        let mut args = helpers::empty_array();
        let mut ret = helpers::empty_string();
        let range = &*dispatch_native::range();
        let lookup = &*range.lookup();
        let masks = &usercmd_retired::ATTRIBUTE_MASKS;
        let alloc = crate::api::helpers::helpers_hf::allocation();
        let present = |i: usize| cmd.present & CMD_BITS[i] != 0;
        'command: {
            if !present(0) {
                helpers::reovim_api_api_err_required(
                    crate::api::vim::vim_hf::helpers(),
                    e,
                    c"cmd".as_ptr().cast(),
                );
                break 'command;
            }
            if *cmd.cmd.data == 0 && !((present(1) && cmd.range.size > 0) || present(7)) {
                expect(e, c"cmd", c"non-empty String", ptr::null());
                break 'command;
            }
            let name = helpers::arena_string(helper(), a, cmd.cmd).data;
            ea.cmd = name;
            let mut found = lookup::reovim_cmd_find_ex_command(
                (&mut ea as *mut Exarg).cast(),
                ptr::null_mut(),
                range.lookup(),
            );
            if !found.is_null()
                && ea.cmdidx == usercmd_retired::CMD_SIZE
                && (*ea.cmd).is_ascii_uppercase()
                && crate::value::window::eval_retired::reovim_window_has_event(29i32)
            {
                let text = helpers::arena_string(helper(), a, cmd.cmd).data;
                let did = apply_autocmds_cast(29i32, text, text, true, ptr::null_mut());
                found = if did
                    && !crate::ex_eval::reovim_aborting(&raw const reovim_ex_exception_host)
                {
                    lookup::reovim_cmd_find_ex_command(
                        (&mut ea as *mut Exarg).cast(),
                        ptr::null_mut(),
                        range.lookup(),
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
            if !range_only && lookup::reovim_cmd_is_ni(ea.cmdidx, range.lookup()) {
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
                    (*lookup.commands().add(ea.cmdidx as usize)).name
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
                ea.argt = (*lookup.commands().add(ea.cmdidx as usize)).flags;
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
                        let mut end = ptr::null_mut();
                        let n = strtol(s.data, &mut end, 10);
                        if *end == 0 && s.size > 0 {
                            numeric = true;
                            count = n;
                        }
                    }
                    if numeric && count >= 0 {
                        count_arg = true;
                        ea.addr_count = 1;
                        ea.line1 = count as i32;
                        ea.line2 = count as i32;
                        args = helpers::arena_array(helper(), a, 0);
                    }
                }
                if !count_arg {
                    args = helpers::arena_array(helper(), a, cmd.args.size);
                    for i in 0..cmd.args.size {
                        let elem = *cmd.args.items.add(i);
                        let string = match elem.kind {
                            1 => {
                                let text = if elem.data.boolean { c"1" } else { c"0" };
                                string_object(helpers::arena_string(
                                    helper(),
                                    a,
                                    borrowed(text.as_ptr().cast()),
                                ))
                            }
                            2 | 8 | 9 | 10 => {
                                let mut number = [0; 20];
                                let text = decimal(elem.data.integer, &mut number);
                                let s = helpers::arena_string(
                                    helper(),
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
                    let bits = ea.argt & (masks[4] | masks[5] | masks[6]);
                    let valid = if bits == masks[4] | masks[5] | masks[6] {
                        args.size == 1
                    } else if bits == masks[4] | masks[5] {
                        args.size <= 1
                    } else if bits == masks[4] | masks[6] {
                        args.size >= 1
                    } else if bits == masks[4] {
                        true
                    } else {
                        args.size == 0
                    };
                    if !valid {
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
                    dispatch_native::range(),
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
                ea.addr_count = cmd.range.size as i32;
                for i in 0..cmd.range.size {
                    let item = *cmd.range.items.add(i);
                    if item.kind != 2 || item.data.integer < 0 {
                        expect(e, c"range element", c"non-negative Integer", ptr::null());
                        break 'command;
                    }
                }
                if cmd.range.size > 0 {
                    ea.line1 = (*cmd.range.items).data.integer as i32;
                    ea.line2 = (*cmd.range.items.add(cmd.range.size - 1)).data.integer as i32;
                }
                if !ranges::reovim_cmd_invalid_range(&mut ea, dispatch_native::range()).is_null() {
                    invalid(e, c"range", c"".as_ptr().cast(), 0);
                    break 'command;
                }
            }
            if ea.addr_count == 0 {
                if ea.argt & masks[8] != 0 {
                    ranges::reovim_cmd_all_range(&mut ea, dispatch_native::range());
                } else {
                    let n = ranges::reovim_cmd_default_range(&mut ea, dispatch_native::range());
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
                ranges::reovim_cmd_set_count(
                    &mut ea,
                    cmd.count as i32,
                    true,
                    dispatch_native::range(),
                );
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
                    crate::api::vim::vim_hf::registers(),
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
                let mut magic = mem::zeroed::<MagicOptions>();
                if !helpers::reovim_api_api_dict_to_keydict(
                    crate::api::vim::vim_hf::helpers(),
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
                let mut mods = mem::zeroed::<ModOptions>();
                if !helpers::reovim_api_api_dict_to_keydict(
                    crate::api::vim::vim_hf::helpers(),
                    (&mut mods as *mut ModOptions).cast(),
                    KeyDict_cmd_mods_get_field,
                    cmd.mods,
                    e,
                ) {
                    break 'command;
                }
                if mods.present & MOD_BITS[3] != 0 {
                    let mut filter = mem::zeroed::<FilterOptions>();
                    if !helpers::reovim_api_api_dict_to_keydict(
                        crate::api::vim::vim_hf::helpers(),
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
                            info.modifiers.filter_pattern = helpers::reovim_api_string_to_cstr(
                                crate::api::vim::vim_hf::helpers(),
                                filter.pattern,
                            );
                            (*info.modifiers.filter_match.as_mut_ptr()).prog =
                                crate::regex::reovim_vim_regcomp(
                                    info.modifiers.filter_pattern,
                                    1i32,
                                    &raw const crate::regex::reovim_regex_host,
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
                    let split = match bytes(mods.split.data) {
                        b"" => 0,
                        b"aboveleft" | b"leftabove" => m_splits[0],
                        b"belowright" | b"rightbelow" => m_splits[1],
                        b"topleft" => m_splits[3],
                        b"botright" => m_splits[2],
                        _ => {
                            invalid(e, c"mods.split", c"".as_ptr().cast(), 0);
                            break 'command;
                        }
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
                    let status = arguments::reovim_cmd_getargopt(
                        (&mut ea as *mut Exarg).cast(),
                        lookup.arguments(),
                    );
                    if status == 0 && !lookup::reovim_cmd_is_ni(ea.cmdidx, range.lookup()) {
                        invalid(e, c"argument ", old, 0);
                        break 'command;
                    }
                }
            }
            if ea.argt & EXTRA_FLAGS[2] != 0 && ea.usefilter == 0 {
                ea.do_ecmd_cmd = arguments::reovim_cmd_getargcmd(&mut ea.arg, lookup.arguments());
            }
            let messages = &*crate::api::vim::vim_hf::messages();
            let (mut capture, old_silent, old_redir, old_capture, old_col) = (
                GArray {
                    len: 0,
                    maxlen: 0,
                    itemsize: 1,
                    growsize: 80,
                    data: ptr::null_mut(),
                },
                *messages.silent(),
                *messages.redirect_off(),
                *messages.capture(),
                *messages.column(),
            );
            if opts.output {
                *messages.capture().cast_mut() = &mut capture;
            }
            let mut saved = mem::zeroed();
            helpers::reovim_api_try_enter(crate::api::vim::vim_hf::helpers(), &mut saved);
            if opts.output {
                *messages.silent() += 1;
                *messages.redirect_off() = false;
                *messages.column() = 0;
            }
            let context = helpers::reovim_api_api_set_sctx(crate::api::vim::vim_hf::helpers(), id);
            dispatch::reovim_execute_cmd(&mut ea, (&mut info as *mut ParseInfo).cast(), false);
            *crate::api::helpers::helpers_hf::script() = context;
            if opts.output {
                *messages.capture().cast_mut() = old_capture;
                *messages.silent() = old_silent;
                *messages.redirect_off() = old_redir;
                *messages.column() = old_col;
            }
            helpers::reovim_api_try_leave(crate::api::vim::vim_hf::helpers(), &saved, e);
            if (*e).kind == -1 && opts.output && capture.len > 1 {
                ret = helpers::arena_string(
                    helper(),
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
                crate::garray::reovim_ga_clear(
                    &raw const crate::foundations::garray_retired::reovim_array_host,
                    &mut capture,
                );
            }
        }
        allocation::reovim_xfree(line.cast(), alloc);
        allocation::reovim_xfree(ea.args.cast(), alloc);
        allocation::reovim_xfree(ea.arglens.cast(), alloc);
        ret
    }
}

// `api/command.c` is not compiled under REOVIM_RUST_CORE: its Host table and API entry
// points live here.
use crate::api::dispatch_retired::{
    KeyDict_cmd_magic_get_field, KeyDict_cmd_mods_filter_get_field, KeyDict_cmd_mods_get_field,
};
use crate::completion::user_context::usercmd_retired;
use crate::ex_eval::retired::reovim_ex_exception_host;
macro_rules! entry{($symbol:literal,$name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains Neovim's `api/command.c` C entry point contract.
 pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$kernel($($arg),*)}}
}}
macro_rules! entry_export{($symbol:literal,$name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains Neovim's `api/command.c` C entry point contract.
 #[unsafe(export_name=$symbol)]pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$kernel($($arg),*)}}
}}
entry!("nvim_parse_cmd",entry_nvim_parse_cmd,parse,(input:String,o:*const c_void,a:*mut Arena,e:*mut Error)->CommandOptions);
entry_export!("nvim_cmd",entry_nvim_cmd,execute,(id:u64,cmd:*const CommandOptions,opts:*const ExecuteOptions,a:*mut Arena,e:*mut Error)->String);
entry_export!("nvim_create_user_command",entry_nvim_create_user_command,create_global,(id:u64,name:String,cmd:Object,o:*mut UserOptions,e:*mut Error)->());
entry!("nvim_del_user_command",entry_nvim_del_user_command,delete_global,(name:String,e:*mut Error)->());
entry!("nvim_buf_create_user_command",entry_nvim_buf_create_user_command,create_buffer,(id:u64,bid:i32,name:String,cmd:Object,o:*mut UserOptions,e:*mut Error)->());
entry!("nvim_buf_del_user_command",entry_nvim_buf_del_user_command,delete_buffer,(id:i32,name:String,e:*mut Error)->());
entry!("create_user_command",entry_create_user_command,create,(id:u64,name:String,cmd:Object,o:*mut UserOptions,local:i32,e:*mut Error)->());
entry_export!("nvim_get_commands",entry_nvim_get_commands,get_global,(o:*const GetOptions,a:*mut Arena,e:*mut Error)->Dict);
entry!("nvim_buf_get_commands",entry_nvim_buf_get_commands,get_buffer,(id:i32,o:*const GetOptions,a:*mut Arena,e:*mut Error)->Dict);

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
unsafe fn apply_autocmds_cast(
    event: i32,
    fname: *const u8,
    fname_io: *const u8,
    force: bool,
    buf: *mut c_void,
) -> bool {
    unsafe {
        crate::autocmd::retired::apply_autocmds(
            event,
            fname.cast_mut(),
            fname_io.cast_mut(),
            force,
            buf,
        )
    }
}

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
}
