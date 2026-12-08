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
    },
    decoration::{
        ApiArray as Array, ApiDict as Dict, ApiError as Error, ApiObject as Object,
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
use super::helpers::{bytes, set_error as fail};

const fn bytes_to_api_string(bytes: &[u8]) -> String {
    String {
        data: bytes.as_ptr().cast_mut(),
        size: bytes.len(),
    }
}

const fn cstr_api_string(s: &'static CStr) -> String {
    bytes_to_api_string(s.to_bytes())
}

/// # Safety
/// `s.data` must be null or valid for reading `s.size` bytes.
unsafe fn api_str_bytes<'a>(s: String) -> &'a [u8] {
    if s.size == 0 || s.data.is_null() {
        &[]
    } else {
        // SAFETY: Caller guarantees `s.data` is valid for reading `s.size` bytes.
        unsafe { slice::from_raw_parts(s.data, s.size) }
    }
}

/// # Safety
/// `arr.items` must be null or valid for reading `arr.size` `Object` values.
unsafe fn api_array_slice<'a>(arr: Array) -> &'a [Object] {
    if arr.size == 0 || arr.items.is_null() {
        &[]
    } else {
        // SAFETY: Caller guarantees `arr.items` is valid for reading `arr.size` `Object`s.
        unsafe { slice::from_raw_parts(arr.items, arr.size) }
    }
}

fn builtin_commands() -> &'static [lookup::Definition] {
    // SAFETY: `lookup::commands()` points to the static `CMDNAMES` table of `CMD_SIZE` entries.
    unsafe { slice::from_raw_parts(lookup::commands(), usercmd_retired::CMD_SIZE as usize) }
}

/// # Safety
/// `array` must be null or point to a valid `GArray` of `Command` entries.
unsafe fn user_commands_slice<'a>(array: *const GArray) -> &'a [Command] {
    // SAFETY: Caller guarantees `array` is null or a live `GArray` of `Command` values.
    unsafe {
        if array.is_null() || (*array).len <= 0 || (*array).data.is_null() {
            &[]
        } else {
            slice::from_raw_parts((*array).data.cast::<Command>(), (*array).len as usize)
        }
    }
}

fn format_cmd_error(prefix: &[u8], name: &[u8], suffix: &[u8]) -> Vec<u8> {
    let mut message = Vec::with_capacity(prefix.len() + name.len() + suffix.len());
    message.extend_from_slice(prefix);
    message.extend_from_slice(name);
    message.extend_from_slice(suffix);
    message
}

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

fn split_map_objects(all: &[u8]) -> ([Object; 2], usize) {
    let (lhs, rhs) = split_map_lhs_rhs(all);
    let first = helpers::string(bytes_to_api_string(&all[..lhs]));
    if let Some(rhs_off) = rhs {
        let second = helpers::string(bytes_to_api_string(&all[rhs_off..]));
        ([first, second], 2)
    } else {
        ([first, helpers::nil()], 1)
    }
}

fn split_user_cmd_args_into(arg: &[u8], mut out_buf: &mut [u8], mut push_str: impl FnMut(&[u8])) {
    let mut end = 0;
    loop {
        let (next_end, len, done) = reovim_base::text::split_user_cmd_arg(arg, end, out_buf);
        if !done {
            end = next_end;
        }
        if len > 0 {
            let buf = mem::take(&mut out_buf);
            let (head, tail) = buf.split_at_mut(len + 1);
            push_str(&head[..len]);
            out_buf = tail;
        }
        if done {
            break;
        }
    }
}

fn is_ascii_blank(bytes: &[u8]) -> bool {
    bytes.iter().all(|b| matches!(b, b' ' | b'\t'))
}

/// Removes the user command matching `target` from `array` if present, returning `true` on match.
fn delete_user_command_in_array(array: *mut GArray, target: &[u8]) -> bool {
    // SAFETY: `array` points to a live `GArray` of `Command` entries on the main thread.
    unsafe {
        let commands = user_commands_slice(array);
        if commands.is_empty() {
            return false;
        }
        let i = commands.partition_point(|cmd| CStr::from_ptr(cmd.name.cast()).to_bytes() < target);
        if i < commands.len() && CStr::from_ptr(commands[i].name.cast()).to_bytes() == target {
            let old_len = commands.len();
            let cmds = slice::from_raw_parts_mut((*array).data.cast::<Command>(), old_len);
            registry::reovim_free_ucmd(&raw mut cmds[i]);
            cmds[i..].rotate_left(1);
            (*array).len = (old_len - 1) as i32;
            return true;
        }
        false
    }
}

fn delete_buffer(id: i32, name: &[u8], e: &mut Error) {
    let array = if id == -1 {
        // SAFETY: Global user-commands `GArray` pointer is initialized on the main thread.
        unsafe { usercmd_retired::ucmds_ptr() }
    } else {
        let Some(buf) = helpers::find_buffer_live(id, e) else {
            return;
        };
        if e.kind != -1 {
            return;
        }
        buf.field_ptr(reovim_state::typed_refs::buf::USER_COMMANDS)
            .cast::<GArray>()
    };
    let target = helpers::truncate_at_nul(name);
    if delete_user_command_in_array(array, target) {
        return;
    }
    fail(
        e,
        0,
        &format_cmd_error(b"Invalid command (not found): ", target, b""),
    );
}
fn delete_global(name: &[u8], e: &mut Error) {
    delete_buffer(-1, name, e)
}
fn get_buffer(id: i32, o: &GetOptions, a: *mut Arena, e: &mut Error) -> Dict {
    if e.kind != -1 {
        return helpers::empty_dict();
    }
    let buf_ptr = if id == -1 {
        if o.builtin {
            fail(e, 1, b"builtin=true not implemented");
            return helpers::empty_dict();
        }
        ptr::null_mut()
    } else {
        let Some(b) = helpers::find_buffer_live(id, e) else {
            return helpers::empty_dict();
        };
        if o.builtin {
            return helpers::empty_dict();
        }
        b.as_ptr()
    };
    // SAFETY: `a` is null or a valid `Arena`, and `buf_ptr` is null (global) or a live buffer pointer.
    unsafe { metadata::reovim_commands_array(buf_ptr, a.cast()) }
}
fn get_global(o: &GetOptions, a: *mut Arena, e: &mut Error) -> Dict {
    get_buffer(-1, o, a, e)
}
fn create_global(id: u64, name: &[u8], cmd: Object, o: &mut UserOptions, e: &mut Error) {
    create(id, name, cmd, o, 0, e)
}

fn set_curbuf_ptr(buf: *mut c_void) {
    let slot: *mut *mut c_void = crate::startup::globals_retired::curbuf.get().cast();
    // SAFETY: Main-thread `curbuf` global slot is always valid and aligned for `*mut c_void`.
    unsafe {
        *slot = buf;
    }
}

/// RAII guard that temporarily switches `curbuf` and restores it on drop/unwind.
struct CurbufGuard {
    saved: *mut c_void,
}

impl CurbufGuard {
    fn switch(buf: reovim_state::typed_refs::BufferRef) -> Self {
        let saved =
            crate::value::window::host::curbuf_live().map_or(ptr::null_mut(), |b| b.as_ptr());
        set_curbuf_ptr(buf.as_ptr());
        Self { saved }
    }
}

impl Drop for CurbufGuard {
    fn drop(&mut self) {
        set_curbuf_ptr(self.saved);
    }
}

fn create_buffer(
    id: u64,
    bid: i32,
    name: &[u8],
    cmd: Object,
    o: &mut UserOptions,
    e: &mut Error,
) {
    let Some(b) = helpers::find_buffer_live(bid, e) else {
        return;
    };
    if e.kind != -1 {
        return;
    }
    let _guard = CurbufGuard::switch(b.raw());
    create(id, name, cmd, o, usercmd_retired::UC_BUFFER, e);
}

#[derive(Clone, Copy)]
enum ApiScalar<'a> {
    Bool(bool),
    Int(i64),
    Str(&'a [u8]),
    Other,
}

fn validate_new_user_command_name(name: &[u8]) -> Result<(), &'static CStr> {
    if reovim_base::text::validate_user_cmd_name(name).is_none() {
        return Err(c"command name");
    }
    if name.first().is_some_and(u8::is_ascii_lowercase) {
        return Err(c"command name (must start with uppercase)");
    }
    Ok(())
}

fn parse_nargs_argt(
    present: bool,
    val: ApiScalar<'_>,
    masks: &[u32],
) -> Result<u32, (Option<Vec<u8>>, i64)> {
    match val {
        ApiScalar::Int(0) => Ok(0),
        ApiScalar::Int(1) => Ok(masks[4] | masks[5] | masks[6]),
        ApiScalar::Int(n) => Err((None, n)),
        ApiScalar::Str(b"*") => Ok(masks[4]),
        ApiScalar::Str(b"?") => Ok(masks[4] | masks[5]),
        ApiScalar::Str(b"+") => Ok(masks[4] | masks[6]),
        ApiScalar::Str(s) => Err((Some(helpers::truncate_at_nul(s).to_vec()), 0)),
        _ if present => Err((Some(Vec::new()), 0)),
        _ => Ok(0),
    }
}

fn parse_range_spec(
    present: bool,
    val: ApiScalar<'_>,
    masks: &[u32],
    contexts: &[i32],
) -> Result<(u32, Option<i32>, Option<i64>), ()> {
    match val {
        ApiScalar::Bool(true) => Ok((masks[7], Some(contexts[1]), None)),
        ApiScalar::Bool(false) => Ok((0, None, None)),
        ApiScalar::Str(b"%") => Ok((masks[7] | masks[8], Some(contexts[1]), None)),
        ApiScalar::Int(n) => Ok((masks[7] | masks[9], Some(contexts[1]), Some(n))),
        _ if present => Err(()),
        _ => Ok((0, None, None)),
    }
}

fn parse_count_spec(
    present: bool,
    val: ApiScalar<'_>,
    masks: &[u32],
    contexts: &[i32],
) -> Result<(u32, Option<i32>, Option<i64>), ()> {
    match val {
        ApiScalar::Bool(true) => Ok((masks[10] | masks[9] | masks[7], Some(contexts[2]), Some(0))),
        ApiScalar::Bool(false) => Ok((0, None, None)),
        ApiScalar::Int(n) => Ok((masks[10] | masks[9] | masks[7], Some(contexts[2]), Some(n))),
        _ if present => Err(()),
        _ => Ok((0, None, None)),
    }
}

#[derive(Debug, PartialEq, Eq)]
struct UserCommandAttrs {
    argt: u32,
    default: i64,
    address: i32,
}

#[derive(Debug, PartialEq, Eq)]
enum UserCmdAttrError {
    RangeAndCountConflict,
    InvalidNargs { text: Option<Vec<u8>>, num: i64 },
    CompleteWithoutNargs,
    InvalidRange,
    InvalidCount,
}

fn resolve_user_command_attrs(
    o: &UserOptions,
    nargs_scalar: ApiScalar<'_>,
    range_scalar: ApiScalar<'_>,
    count_scalar: ApiScalar<'_>,
) -> Result<UserCommandAttrs, UserCmdAttrError> {
    if has(o, RANGE) && has(o, COUNT) {
        return Err(UserCmdAttrError::RangeAndCountConflict);
    }
    let masks = &usercmd_retired::ATTRIBUTE_MASKS;
    let contexts = &usercmd_retired::ATTRIBUTE_CONTEXTS;
    let mut argt = 0u32;
    let mut default = -1i64;
    let mut address = contexts[0];

    match parse_nargs_argt(has(o, NARGS), nargs_scalar, masks) {
        Ok(bits) => argt |= bits,
        Err((text, num)) => return Err(UserCmdAttrError::InvalidNargs { text, num }),
    }
    if has(o, COMPLETE) && argt == 0 {
        return Err(UserCmdAttrError::CompleteWithoutNargs);
    }
    match parse_range_spec(has(o, RANGE), range_scalar, masks, contexts) {
        Ok((bits, addr, def)) => {
            argt |= bits;
            if let Some(a) = addr {
                address = a;
            }
            if let Some(d) = def {
                default = d;
            }
        }
        Err(()) => return Err(UserCmdAttrError::InvalidRange),
    }
    match parse_count_spec(has(o, COUNT), count_scalar, masks, contexts) {
        Ok((bits, addr, def)) => {
            argt |= bits;
            if let Some(a) = addr {
                address = a;
            }
            if let Some(d) = def {
                default = d;
            }
        }
        Err(()) => return Err(UserCmdAttrError::InvalidCount),
    }
    for (enabled, mask) in [
        (o.bang, masks[0]),
        (o.bar, masks[3]),
        (o.register_, masks[1]),
        (o.keepscript, masks[2]),
    ] {
        if enabled {
            argt |= mask;
        }
    }
    Ok(UserCommandAttrs {
        argt,
        default,
        address,
    })
}

fn create(id: u64, name: &[u8], cmd: Object, o: &mut UserOptions, local: i32, e: &mut Error) {
    let name_bytes = helpers::truncate_at_nul(name);
    if let Err(err_label) = validate_new_user_command_name(name_bytes) {
        helpers::invalid_cstr(e, err_label, Some(name_bytes), 0, true);
        return;
    }
    if has(o, RANGE) && has(o, COUNT) {
        fail(e, 1, b"Cannot use both 'range' and 'count'");
        return;
    }
    // SAFETY: Caller supplies valid API `cmd`/`o` objects and main-thread editor state is live.
    unsafe {
        let masks = &usercmd_retired::ATTRIBUTE_MASKS;
        let contexts = &usercmd_retired::ATTRIBUTE_CONTEXTS;
        let mut scalars = [ApiScalar::Other; 3];
        for (dst, obj) in scalars.iter_mut().zip([o.nargs, o.range, o.count]) {
            *dst = match obj.kind {
                1 => ApiScalar::Bool(obj.data.boolean),
                2 => ApiScalar::Int(obj.data.integer),
                4 => ApiScalar::Str(api_str_bytes(obj.data.string)),
                _ => ApiScalar::Other,
            };
        }
        let [nargs_scalar, range_scalar, count_scalar] = scalars;
        let attrs = match resolve_user_command_attrs(o, nargs_scalar, range_scalar, count_scalar) {
            Ok(attrs) => attrs,
            Err(err) => {
                match err {
                    UserCmdAttrError::RangeAndCountConflict => {
                        fail(e, 1, b"Cannot use both 'range' and 'count'");
                    }
                    UserCmdAttrError::InvalidNargs { text, num } => {
                        helpers::invalid_cstr(e, c"nargs", text.as_deref(), num, true);
                    }
                    UserCmdAttrError::CompleteWithoutNargs => {
                        fail(e, 1, b"'complete' used without 'nargs'");
                    }
                    UserCmdAttrError::InvalidRange => {
                        helpers::invalid_cstr(e, c"range", Some(b""), 0, true);
                    }
                    UserCmdAttrError::InvalidCount => {
                        helpers::invalid_cstr(e, c"count", Some(b""), 0, true);
                    }
                }
                return;
            }
        };
        let (mut argt, default, mut address, mut context) = (
            attrs.argt,
            attrs.default,
            attrs.address,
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
        let mut native_reference = 0;
        'validate: {
            if has(o, ADDR) {
                if o.addr.kind != 4 {
                    helpers::expect_cstr_kind(
                        e,
                        c"addr",
                        helpers::ApiObjectKind::String,
                        o.addr.kind,
                    );
                    break 'validate;
                }
                let s = o.addr.data.string;
                if attributes::reovim_parse_addr_type_arg(s.data, s.size as i32, &mut address) == 0
                {
                    let addr_text = helpers::truncate_at_nul(api_str_bytes(s));
                    helpers::invalid_cstr(e, c"addr", Some(addr_text), 0, true);
                    break 'validate;
                }
                argt |= masks[7];
                if address != contexts[1] {
                    argt |= masks[9];
                }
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
                        let compl_text = helpers::truncate_at_nul(api_str_bytes(s));
                        helpers::invalid_cstr(e, c"complete", Some(compl_text), 0, true);
                        break 'validate;
                    }
                }
                _ => {
                    if has(o, COMPLETE) {
                        helpers::expect_cstr_bytes(e, c"complete", b"Function or String", None);
                        break 'validate;
                    }
                }
            }
            if has(o, PREVIEW) {
                if o.preview.kind == 7 {
                    preview_reference = o.preview.data.lua_ref;
                    o.preview.data.lua_ref = usercmd_retired::LUA_NOREF;
                } else {
                    helpers::expect_cstr_kind(
                        e,
                        c"preview",
                        helpers::ApiObjectKind::LuaRef,
                        o.preview.kind,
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
                        helpers::expect_cstr_bytes(e, c"command", b"Function or String", None);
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
                    helpers::expect_cstr_bytes(e, c"command", b"Function or String", None);
                    break 'validate;
                }
            };
            let saved = helpers::sctx(id);
            let status = registry::reovim_uc_add_command(
                name.as_ptr(),
                name.len(),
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
fn put(d: &mut Dict, key: &CStr, v: Object) {
    assert!(!d.items.is_null() && d.size < d.capacity);
    // SAFETY: `d.items` is non-null and `d.size < d.capacity` is checked above.
    unsafe {
        d.items.add(d.size).write(crate::decoration::ApiPair {
            key: bytes_to_api_string(key.to_bytes()),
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

fn build_parse_mods_pairs(
    modifiers: &dispatch::NativeModifiers,
    filter: Dict,
) -> Vec<(&'static CStr, Object)> {
    const NAMES: [&CStr; 14] = [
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
    let m_flags = &usercmd_retired::MODIFIER_FLAGS;
    let m_splits = &usercmd_retired::MODIFIER_SPLITS;
    let mut pairs = Vec::with_capacity(20);
    pairs.push((c"filter", helpers::dictionary(filter)));
    // Keys are inserted in the order nvim_parse_cmd() uses in C. A Vimscript
    // caller observes that order through `echo`, `keys()` and `items()`.
    for i in [12, 13, 9, 11, 10] {
        pairs.push((
            NAMES[i],
            helpers::boolean(modifiers.flags & m_flags[i] != 0),
        ));
    }
    pairs.push((c"tab", helpers::integer(modifiers.tab as i64 - 1)));
    pairs.push((c"verbose", helpers::integer(modifiers.verbose as i64 - 1)));
    for (i, name) in NAMES.iter().enumerate().take(9) {
        pairs.push((
            *name,
            helpers::boolean(modifiers.flags & m_flags[i] != 0),
        ));
    }
    pairs.push((
        c"vertical",
        helpers::boolean(modifiers.split & m_splits[4] != 0),
    ));
    pairs.push((
        c"horizontal",
        helpers::boolean(modifiers.split & m_splits[5] != 0),
    ));
    let split = split_mod_name(modifiers.split, m_splits);
    pairs.push((c"split", helpers::string(cstr_api_string(split))));
    pairs
}

fn build_parse_magic_pairs(file: bool, bar: bool) -> [(&'static CStr, Object); 2] {
    [
        (c"file", helpers::boolean(file)),
        (c"bar", helpers::boolean(bar)),
    ]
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
        let arg_bytes = if ea.arg.is_null() { &[] } else { bytes(ea.arg) };
        let length = arg_bytes.len();
        let mut args = helpers::empty_array();
        if ea.cmdidx != usercmd_retired::CMD_SIZE
            && lookup::reovim_cmd_is_map(ea.cmdidx)
            && !arg_bytes.is_empty()
        {
            let (items, count) = split_map_objects(arg_bytes);
            args = helpers::arena_array_from_slice(a, &items[..count]);
        } else if ea.argt & masks[5] != 0 {
            if !arg_bytes.is_empty() {
                args = helpers::arena_array_from_slice(
                    a,
                    &[helpers::string(bytes_to_api_string(arg_bytes))],
                );
            }
        } else if !arg_bytes.is_empty() {
            let buf = allocation::reovim_arena_alloc(a, length + 1, false).cast::<u8>();
            let upper = reovim_base::text::uc_nargs_upper_bound_bytes(arg_bytes);
            let mut items = Vec::with_capacity(upper);
            if !buf.is_null() {
                let buf_slice = slice::from_raw_parts_mut(buf, length + 1);
                split_user_cmd_args_into(arg_bytes, buf_slice, |token| {
                    items.push(helpers::string(bytes_to_api_string(token)));
                });
            }
            args = helpers::arena_array_from_slice(a, &items);
        }
        let command = if ea.cmdidx == usercmd_retired::CMD_USER {
            usize::try_from(ea.useridx)
                .ok()
                .and_then(|idx| user_commands_slice(usercmd_retired::ucmds_ptr()).get(idx))
        } else if ea.cmdidx == usercmd_retired::CMD_USER_BUF {
            let ucmds = crate::value::window::host::curbuf_live()
                .expect("live curbuf")
                .field_ptr(reovim_state::typed_refs::buf::USER_COMMANDS)
                .cast::<GArray>();
            usize::try_from(ea.useridx)
                .ok()
                .and_then(|idx| user_commands_slice(ucmds).get(idx))
        } else {
            None
        };
        out.cmd = if ea.cmdidx == usercmd_retired::CMD_SIZE {
            cstr_api_string(c"")
        } else if let Some(cmd) = command {
            helpers::borrowed(cmd.name)
        } else {
            let name = usize::try_from(ea.cmdidx)
                .ok()
                .and_then(|idx| builtin_commands().get(idx))
                .map_or(ptr::null(), |def| def.name);
            helpers::borrowed(name)
        };
        out.present |= CMD_BITS[0];
        if ea.argt & masks[7] != 0 && ea.addr_count > 0 {
            out.range = if ea.addr_count > 1 {
                helpers::arena_array_from_slice(
                    a,
                    &[
                        helpers::integer(ea.line1 as i64),
                        helpers::integer(ea.line2 as i64),
                    ],
                )
            } else {
                helpers::arena_array_from_slice(a, &[helpers::integer(ea.line2 as i64)])
            };
            out.present |= CMD_BITS[1];
        }
        if ea.argt & masks[10] != 0 {
            let cmd_default = command.map_or(0, |c| c.default);
            let count = if ea.addr_count > 0 {
                ea.line2 as i64
            } else {
                cmd_default
            };
            if ea.addr_count > 0 || cmd_default != 0 || count != 0 {
                out.count = count;
                out.present |= CMD_BITS[2];
            }
        }
        if ea.argt & masks[1] != 0 {
            let reg = [ea.regname as u8];
            out.reg = helpers::arena_string(
                a,
                bytes_to_api_string(&reg[..usize::from(reg[0] != 0)]),
            );
            out.present |= CMD_BITS[3];
        }
        out.bang = ea.forceit != 0;
        out.args = args;
        out.present |= CMD_BITS[4] | CMD_BITS[5];
        let chars = [nargs_indicator(ea.argt, masks)];
        out.nargs = helpers::string(helpers::arena_string(a, bytes_to_api_string(&chars)));
        out.present |= CMD_BITS[8];
        out.addr = cstr_api_string(addr_type_name(ea.addr_type));
        out.nextcmd = helpers::borrowed(ea.nextcmd);
        out.present |= CMD_BITS[9] | CMD_BITS[10];
        let mut mods = helpers::arena_dict(a, 20);
        let mut filter = helpers::arena_dict(a, 2);
        let filter_pattern =
            helpers::arena_string(a, helpers::borrowed(info.modifiers.filter_pattern));
        put(&mut filter, c"pattern", helpers::string(filter_pattern));
        put(&mut filter, c"force", helpers::boolean(info.modifiers.filter_force));
        for (k, v) in build_parse_mods_pairs(&info.modifiers, filter) {
            put(&mut mods, k, v);
        }
        out.mods = mods;
        out.present |= CMD_BITS[7];
        let mut magic = helpers::arena_dict(a, 2);
        for (k, v) in build_parse_magic_pairs(info.file, info.bar) {
            put(&mut magic, k, v);
        }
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
struct BuiltCommandLine {
    bytes: Vec<u8>,
    name_index: usize,
    arg_index: usize,
    arg_lengths: Vec<usize>,
}

struct CommandLineSpec<'a> {
    cmd_name: &'a [u8],
    argt: u32,
    line1: i32,
    line2: i32,
    forceit: i32,
    regname: i32,
    cm: &'a dispatch::NativeModifiers,
    arg_slices: &'a [&'a [u8]],
}

fn format_command_line(spec: CommandLineSpec<'_>, addr_count: &mut i32) -> BuiltCommandLine {
    let CommandLineSpec {
        cmd_name,
        argt,
        line1,
        line2,
        forceit,
        regname,
        cm,
        arg_slices,
    } = spec;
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
    if argt & mask[7] != 0 {
        if *addr_count == 1 {
            text.extend_from_slice(decimal(line2 as i64, &mut number));
        } else if *addr_count > 1 {
            text.extend_from_slice(decimal(line1 as i64, &mut number));
            text.push(b',');
            text.extend_from_slice(decimal(line2 as i64, &mut number));
            *addr_count = 2;
        }
    }
    let name_index = text.len();
    text.extend_from_slice(cmd_name);
    if argt & mask[0] != 0 && forceit != 0 {
        text.push(b'!');
    }
    if argt & mask[1] != 0 && regname != 0 {
        text.push(b' ');
        text.push(regname as u8);
    }
    let arg_index = text.len();
    let extra: usize = arg_slices.len() + 1 + arg_slices.iter().map(|s| s.len()).sum::<usize>();
    text.reserve(extra);
    let mut arg_lengths = Vec::with_capacity(arg_slices.len());
    for &arg in arg_slices {
        arg_lengths.push(arg.len());
        text.push(b' ');
        text.extend_from_slice(arg);
    }
    text.push(0);
    BuiltCommandLine {
        bytes: text,
        name_index,
        arg_index,
        arg_lengths,
    }
}

fn build(line: &mut *mut u8, e: &mut Exarg, info: &ParseInfo, args: Array) {
    // SAFETY: `e.cmd` is NUL-terminated and `args` holds `args.size` initialized `String` objects.
    unsafe {
        let arg_items = api_array_slice(args);
        let mut arg_slices = Vec::with_capacity(arg_items.len());
        for item in arg_items {
            arg_slices.push(api_str_bytes(item.data.string));
        }
        let built = format_command_line(
            CommandLineSpec {
                cmd_name: bytes(e.cmd),
                argt: e.argt,
                line1: e.line1,
                line2: e.line2,
                forceit: e.forceit,
                regname: e.regname,
                cm: &info.modifiers,
                arg_slices: &arg_slices,
            },
            &mut e.addr_count,
        );
        let len = built.bytes.len();
        let storage = allocation::reovim_xmemdup(built.bytes.as_ptr().cast(), len).cast::<u8>();
        drop(built.bytes);
        e.cmd = storage.add(built.name_index);
        e.argc = built.arg_lengths.len();
        if !built.arg_lengths.is_empty() {
            e.arglens =
                allocation::reovim_xcalloc(built.arg_lengths.len(), mem::size_of::<usize>()).cast();
            e.args = allocation::reovim_xcalloc(built.arg_lengths.len(), mem::size_of::<*mut u8>())
                .cast();
            let arglens = slice::from_raw_parts_mut(e.arglens, built.arg_lengths.len());
            let arg_ptrs = slice::from_raw_parts_mut(e.args, built.arg_lengths.len());
            let mut offset = built.arg_index;
            for ((dst_len, dst_ptr), &arg_len) in arglens
                .iter_mut()
                .zip(arg_ptrs.iter_mut())
                .zip(&built.arg_lengths)
            {
                *dst_len = arg_len;
                offset += 1;
                *dst_ptr = storage.add(offset);
                offset += arg_len;
            }
            e.arg = *e.args;
        } else {
            e.arglens = ptr::null_mut();
            e.args = ptr::null_mut();
            e.arg = storage.add(len - 1);
        }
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
fn parse_nonneg_count_str(raw: &[u8]) -> Option<i64> {
    if raw.is_empty() {
        return None;
    }
    let cstr_len = helpers::truncate_at_nul(raw).len();
    let (n, consumed) = parse_c_strtol_base10(&raw[..cstr_len]);
    (consumed == cstr_len && n >= 0).then_some(n)
}

fn reject_modifier(e: &mut Error, valid: bool, kind: &[u8], name: &[u8]) -> bool {
    if valid {
        return false;
    }
    let mut text = format_cmd_error(b"Command cannot accept ", kind, b": ");
    text.extend_from_slice(name);
    fail(e, 1, &text);
    true
}
const MAGIC_BIT_FILE: u64 = 1 << 2;
const MAGIC_BIT_BAR: u64 = 1 << 1;

fn apply_magic_options(
    magic: Option<&MagicOptions>,
    ea: &mut Exarg,
    info: &mut ParseInfo,
    masks: &[u32],
) {
    if let Some(magic) = magic {
        info.file = if magic.present & MAGIC_BIT_FILE != 0 {
            magic.file
        } else {
            ea.argt & masks[12] != 0
        };
        info.bar = if magic.present & MAGIC_BIT_BAR != 0 {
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
}

#[derive(Debug, PartialEq, Eq)]
enum ModOptionError {
    InvalidSplit,
    SandboxNotAllowed,
}

fn apply_mod_options(
    mods: &ModOptions,
    split_bytes: Option<&[u8]>,
    argt: u32,
    modifiers: &mut dispatch::NativeModifiers,
) -> Result<(), ModOptionError> {
    if mods.present & MOD_BITS[16] != 0 && (mods.tab as i32) >= 0 {
        modifiers.tab = (mods.tab as i32).wrapping_add(1);
    }
    if mods.present & MOD_BITS[17] != 0 && (mods.verbose as i32) >= 0 {
        modifiers.verbose = (mods.verbose as i32).wrapping_add(1);
    }
    let m_flags = &usercmd_retired::MODIFIER_FLAGS;
    let m_splits = &usercmd_retired::MODIFIER_SPLITS;
    if mods.vertical {
        modifiers.split |= m_splits[4];
    }
    if mods.horizontal {
        modifiers.split |= m_splits[5];
    }
    if let Some(split_bytes) = split_bytes {
        let Some(split) = parse_mod_split(split_bytes, m_splits) else {
            return Err(ModOptionError::InvalidSplit);
        };
        modifiers.split |= split;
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
            modifiers.flags |= m_flags[i];
        }
    }
    if modifiers.flags & m_flags[13] != 0 {
        modifiers.flags |= m_flags[12];
    }
    if modifiers.flags & m_flags[11] != 0 && argt & EXTRA_FLAGS[0] == 0 {
        return Err(ModOptionError::SandboxNotAllowed);
    }
    Ok(())
}

fn execute(
    id: u64,
    cmd: &CommandOptions,
    opts: &ExecuteOptions,
    a: *mut Arena,
    e: &mut Error,
) -> String {
    let present = |i: usize| cmd.present & CMD_BITS[i] != 0;
    if !present(0) {
        helpers::set_required(e, c"cmd");
        return helpers::empty_string();
    }
    // SAFETY: Caller supplies valid API `cmd`/`opts` references, arena pointer, and main-thread editor state.
    unsafe {
        use crate::command::{arguments, ranges};
        let mut ea = empty_exarg();
        let mut info = empty_parse_info();
        let mut line = ptr::null_mut();
        let mut args = helpers::empty_array();
        let mut ret = helpers::empty_string();
        let masks = &usercmd_retired::ATTRIBUTE_MASKS;
        'command: {
            let cmd_bytes = helpers::truncate_at_nul(api_str_bytes(cmd.cmd));
            if cmd_bytes.is_empty() && !((present(1) && cmd.range.size > 0) || present(7)) {
                helpers::expect_cstr_bytes(e, c"cmd", b"non-empty String", None);
                break 'command;
            }
            let name = helpers::arena_string(a, cmd.cmd).data;
            ea.cmd = name;
            let mut found =
                lookup::reovim_cmd_find_ex_command((&mut ea as *mut Exarg).cast(), ptr::null_mut());
            if !found.is_null()
                && ea.cmdidx == usercmd_retired::CMD_SIZE
                && cmd_bytes.first().is_some_and(u8::is_ascii_uppercase)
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
                && cmd_bytes.is_empty()
                && present(1)
                && cmd.range.size > 0;
            if ea.cmdidx == usercmd_retired::CMD_SIZE
                && cmd_bytes.is_empty()
                && (!present(1) || cmd.range.size == 0)
                && present(7)
            {
                break 'command;
            }
            if !((!found.is_null() && ea.cmdidx != usercmd_retired::CMD_SIZE) || range_only) {
                fail(
                    e,
                    1,
                    &format_cmd_error(b"Command not found: ", cmd_bytes, b""),
                );
                break 'command;
            }
            if !range_only && lookup::reovim_cmd_is_ni(ea.cmdidx) {
                fail(
                    e,
                    1,
                    &format_cmd_error(b"Command not implemented: ", cmd_bytes, b""),
                );
                break 'command;
            }
            if !range_only {
                let full = if ea.cmdidx == usercmd_retired::CMD_USER
                    || ea.cmdidx == usercmd_retired::CMD_USER_BUF
                {
                    registry::reovim_get_user_command_name(ea.useridx, ea.cmdidx)
                } else {
                    usize::try_from(ea.cmdidx)
                        .ok()
                        .and_then(|idx| builtin_commands().get(idx))
                        .map_or(ptr::null(), |def| def.name)
                };
                if full.is_null() || !bytes(full).starts_with(cmd_bytes) {
                    fail(
                        e,
                        1,
                        &format_cmd_error(b"Invalid command: \"", cmd_bytes, b"\""),
                    );
                    break 'command;
                }
            }
            if range_only {
                ea.argt = masks[7] | EXTRA_FLAGS[0];
            } else if ea.cmdidx != usercmd_retired::CMD_USER
                && ea.cmdidx != usercmd_retired::CMD_USER_BUF
                && let Some(def) = usize::try_from(ea.cmdidx)
                    .ok()
                    .and_then(|idx| builtin_commands().get(idx))
            {
                ea.argt = def.flags;
            }
            let mut count_arg = false;
            if present(5) {
                let cmd_args = api_array_slice(cmd.args);
                if cmd_args.len() == 1 && ea.argt & masks[10] != 0 && ea.argt & masks[4] == 0 {
                    let first = cmd_args[0];
                    let maybe_count = match first.kind {
                        2 if first.data.integer >= 0 => Some(first.data.integer),
                        4 => parse_nonneg_count_str(api_str_bytes(first.data.string)),
                        _ => None,
                    };
                    if let Some(count) = maybe_count {
                        count_arg = true;
                        ea.addr_count = 1;
                        ea.line1 = count as i32;
                        ea.line2 = count as i32;
                        args = helpers::arena_array(a, 0);
                    }
                }
                if !count_arg {
                    let mut arg_objects = Vec::with_capacity(cmd_args.len());
                    for &elem in cmd_args {
                        let string = match elem.kind {
                            1 => {
                                let text = if elem.data.boolean { c"1" } else { c"0" };
                                helpers::string(helpers::arena_string(a, cstr_api_string(text)))
                            }
                            2 | 8 | 9 | 10 => {
                                let mut number = [0; 20];
                                let text = decimal(elem.data.integer, &mut number);
                                helpers::string(helpers::arena_string(
                                    a,
                                    bytes_to_api_string(text),
                                ))
                            }
                            4 => {
                                if is_ascii_blank(api_str_bytes(elem.data.string)) {
                                    helpers::expect_cstr_bytes(
                                        e,
                                        c"command arg",
                                        b"non-whitespace",
                                        None,
                                    );
                                    break 'command;
                                }
                                elem
                            }
                            _ => {
                                let actual = helpers::ApiObjectKind::from_raw(elem.kind)
                                    .map(|k| k.type_name().to_bytes());
                                helpers::expect_cstr_bytes(
                                    e,
                                    c"command arg",
                                    b"valid type",
                                    actual,
                                );
                                break 'command;
                            }
                        };
                        arg_objects.push(string);
                    }
                    if !validate_cmd_arg_count(ea.argt, arg_objects.len(), masks) {
                        fail(e, 1, b"Wrong number of arguments");
                        break 'command;
                    }
                    args = helpers::arena_array_from_slice(a, &arg_objects);
                }
            }
            if !range_only {
                let first_arg = if let Some(first) = api_array_slice(args).first() {
                    first.data.string.data
                } else {
                    ptr::null_mut()
                };
                ranges::reovim_cmd_set_address(&mut ea, first_arg);
            }
            if present(1) {
                if reject_modifier(e, ea.argt & masks[7] != 0, b"range", cmd_bytes) {
                    break 'command;
                }
                if cmd.range.size > 2 {
                    helpers::expect_cstr_bytes(e, c"range", b"<=2 elements", None);
                    break 'command;
                }
                let range_items = api_array_slice(cmd.range);
                ea.addr_count = range_items.len() as i32;
                for &item in range_items {
                    if item.kind != 2 || item.data.integer < 0 {
                        helpers::expect_cstr_bytes(
                            e,
                            c"range element",
                            b"non-negative Integer",
                            None,
                        );
                        break 'command;
                    }
                }
                if let (Some(&first), Some(&last)) = (range_items.first(), range_items.last()) {
                    ea.line1 = first.data.integer as i32;
                    ea.line2 = last.data.integer as i32;
                }
                if !ranges::reovim_cmd_invalid_range(&mut ea).is_null() {
                    helpers::invalid_cstr(e, c"range", Some(b""), 0, true);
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
                if reject_modifier(e, ea.argt & masks[10] != 0, b"count", cmd_bytes) {
                    break 'command;
                }
                if cmd.count < 0 {
                    helpers::expect_cstr_bytes(e, c"count", b"non-negative Integer", None);
                    break 'command;
                }
                ranges::reovim_cmd_set_count(&mut ea, cmd.count as i32, true);
            }
            if present(3) {
                if reject_modifier(e, ea.argt & masks[1] != 0, b"register", cmd_bytes) {
                    break 'command;
                }
                let reg_bytes = api_str_bytes(cmd.reg);
                if reg_bytes.len() != 1 {
                    let actual =
                        (!cmd.reg.data.is_null()).then(|| helpers::truncate_at_nul(reg_bytes));
                    helpers::expect_cstr_bytes(e, c"reg", b"single character", actual);
                    break 'command;
                }
                let reg = reg_bytes[0];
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
                    fail(
                        e,
                        1,
                        &format_cmd_error(b"Invalid register: \"", &[reg], b""),
                    );
                    break 'command;
                }
                ea.regname = reg as i32;
            }
            ea.forceit = i32::from(cmd.bang);
            if reject_modifier(
                e,
                ea.forceit == 0 || ea.argt & masks[0] != 0,
                b"bang",
                cmd_bytes,
            ) {
                break 'command;
            }
            let magic_opt = if present(6) {
                let mut magic = MagicOptions::default();
                if !helpers::dict_to_key(
                    (&mut magic as *mut MagicOptions).cast(),
                    KeyDict_cmd_magic_get_field,
                    cmd.magic,
                    e,
                ) {
                    break 'command;
                }
                Some(magic)
            } else {
                None
            };
            apply_magic_options(magic_opt.as_ref(), &mut ea, &mut info, masks);
            if present(7) {
                let mut mods = ModOptions::default();
                if !helpers::dict_to_key(
                    (&mut mods as *mut ModOptions).cast(),
                    KeyDict_cmd_mods_get_field,
                    cmd.mods,
                    e,
                ) {
                    break 'command;
                }
                if mods.present & MOD_BITS[3] != 0 {
                    let mut filter = FilterOptions::default();
                    if !helpers::dict_to_key(
                        (&mut filter as *mut FilterOptions).cast(),
                        KeyDict_cmd_mods_filter_get_field,
                        mods.filter,
                        e,
                    ) {
                        break 'command;
                    }
                    if filter.present & super::keydict_masks::cmd_mods_filter::BIT_PATTERN != 0 {
                        info.modifiers.filter_force = filter.force;
                        let pat_first = api_str_bytes(filter.pattern).first().copied().unwrap_or(0);
                        if pat_first != 0 || filter.force {
                            info.modifiers.filter_pattern = helpers::string_cstr(filter.pattern);
                            (*info.modifiers.filter_match.as_mut_ptr()).prog =
                                crate::regex::reovim_vim_regcomp(
                                    info.modifiers.filter_pattern,
                                    1i32,
                                );
                        }
                    }
                }
                let split_bytes = (mods.present & MOD_BITS[19] != 0)
                    .then(|| helpers::truncate_at_nul(api_str_bytes(mods.split)));
                if let Err(err) = apply_mod_options(&mods, split_bytes, ea.argt, &mut info.modifiers)
                {
                    match err {
                        ModOptionError::InvalidSplit => {
                            helpers::invalid_cstr(e, c"mods.split", Some(b""), 0, true);
                        }
                        ModOptionError::SandboxNotAllowed => {
                            fail(e, 1, b"Command cannot be run in sandbox");
                        }
                    }
                    break 'command;
                }
            }
            build(&mut line, &mut ea, &info, args);
            ea.cmdlinep = &mut line;
            if ea.argt & EXTRA_FLAGS[1] != 0 {
                while !ea.arg.is_null() && bytes(ea.arg).starts_with(b"++") {
                    let old = ea.arg;
                    let status = arguments::reovim_cmd_getargopt((&mut ea as *mut Exarg).cast());
                    if status == 0 && !lookup::reovim_cmd_is_ni(ea.cmdidx) {
                        helpers::invalid_cstr(e, c"argument ", Some(bytes(old)), 0, true);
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
            helpers::try_enter(&mut saved);
            if opts.output {
                reovim_base::editor_globals::add_msg_silent(1);
                *crate::message::host::redirect_off() = false;
                reovim_base::editor_globals::set_msg_col(0);
            }
            let context = helpers::sctx(id);
            dispatch::reovim_execute_cmd(&mut ea, (&mut info as *mut ParseInfo).cast(), false);
            *crate::api::helpers::helpers_hf::script() = context;
            if opts.output {
                *crate::message::host::capture().cast_mut() = old_capture;
                reovim_base::editor_globals::set_msg_silent(old_silent);
                *crate::message::host::redirect_off() = old_redir;
                reovim_base::editor_globals::set_msg_col(old_col);
            }
            helpers::try_leave(&saved, e);
            if e.kind == -1 && opts.output && capture.len > 1 && !capture.data.is_null() {
                let cap_bytes = slice::from_raw_parts(capture.data, capture.len as usize);
                let trimmed = cap_bytes.strip_prefix(b"\n").unwrap_or(cap_bytes);
                ret = helpers::arena_string(a, bytes_to_api_string(trimmed));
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
entry_export!("nvim_create_user_command",entry_nvim_create_user_command,(id:u64,name:String,cmd:Object,o:*mut UserOptions,e:*mut Error)->(),create_global(id,api_str_bytes(name),cmd,&mut *o,&mut *e));
entry!("nvim_del_user_command",entry_nvim_del_user_command,(name:String,e:*mut Error)->(),delete_global(api_str_bytes(name),&mut *e));
entry!("nvim_buf_create_user_command",entry_nvim_buf_create_user_command,(id:u64,bid:i32,name:String,cmd:Object,o:*mut UserOptions,e:*mut Error)->(),create_buffer(id,bid,api_str_bytes(name),cmd,&mut *o,&mut *e));
entry!("nvim_buf_del_user_command",entry_nvim_buf_del_user_command,(id:i32,name:String,e:*mut Error)->(),delete_buffer(id,api_str_bytes(name),&mut *e));
entry!("create_user_command",entry_create_user_command,(id:u64,name:String,cmd:Object,o:*mut UserOptions,local:i32,e:*mut Error)->(),create(id,api_str_bytes(name),cmd,&mut *o,local,&mut *e));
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

    #[test]
    fn user_cmd_validation_and_arg_splitting_without_unsafe() {
        assert_eq!(super::validate_new_user_command_name(b"Foo"), Ok(()));
        assert_eq!(
            super::validate_new_user_command_name(b"foo"),
            Err(c"command name (must start with uppercase)")
        );
        assert_eq!(
            super::validate_new_user_command_name(b"Bad-Name"),
            Err(c"command name")
        );

        let masks = [0u32, 0, 0, 0, 0x1, 0x2, 0x4, 0x8, 0x10, 0x20, 0x40];
        let contexts = [0, 1, 2];
        assert_eq!(
            super::parse_nargs_argt(true, super::ApiScalar::Int(1), &masks),
            Ok(0x1 | 0x2 | 0x4)
        );
        assert_eq!(
            super::parse_nargs_argt(true, super::ApiScalar::Str(b"?"), &masks),
            Ok(0x1 | 0x2)
        );
        assert_eq!(
            super::parse_nargs_argt(true, super::ApiScalar::Int(2), &masks),
            Err((None, 2))
        );
        assert_eq!(
            super::parse_range_spec(true, super::ApiScalar::Str(b"%"), &masks, &contexts),
            Ok((0x8 | 0x10, Some(1), None))
        );
        assert_eq!(
            super::parse_count_spec(true, super::ApiScalar::Bool(true), &masks, &contexts),
            Ok((0x40 | 0x20 | 0x8, Some(2), Some(0)))
        );

        let mut buf = [0u8; 32];
        let mut tokens: Vec<Vec<u8>> = Vec::new();
        super::split_user_cmd_args_into(b"one  two\\ b three", &mut buf, |tok| {
            tokens.push(tok.to_vec());
        });
        assert_eq!(
            tokens,
            vec![b"one".to_vec(), b"two b".to_vec(), b"three".to_vec()]
        );

        assert_eq!(super::parse_nonneg_count_str(b"42"), Some(42));
        assert_eq!(super::parse_nonneg_count_str(b"-1"), None);
        assert_eq!(super::parse_nonneg_count_str(b"12x"), None);
        assert_eq!(super::parse_nonneg_count_str(b""), None);
        assert_eq!(
            super::format_cmd_error(b"Command not found: ", b"Foo", b""),
            b"Command not found: Foo"
        );
    }

    #[test]
    fn format_command_line_without_unsafe() {
        let mut info = super::empty_parse_info();
        info.modifiers.tab = 3;
        info.modifiers.verbose = 2;
        let mut addr_count = 2;
        let built = super::format_command_line(
            super::CommandLineSpec {
                cmd_name: b"MyCmd",
                argt: u32::MAX,
                line1: 1,
                line2: 10,
                forceit: 1,
                regname: b'a' as i32,
                cm: &info.modifiers,
                arg_slices: &[b"first", b"second"],
            },
            &mut addr_count,
        );
        assert_eq!(addr_count, 2);
        assert_eq!(built.arg_lengths, vec![5, 6]);
        assert_eq!(built.bytes, b"2tab 1verbose 1,10MyCmd! a first second\0");
        assert_eq!(
            &built.bytes[built.name_index..built.name_index + 5],
            b"MyCmd"
        );
    }

    fn empty_user_options() -> super::UserOptions {
        super::UserOptions {
            present: 0,
            addr: super::helpers::nil(),
            bang: false,
            bar: false,
            complete: super::helpers::nil(),
            count: super::helpers::nil(),
            desc: super::helpers::nil(),
            force: false,
            keepscript: false,
            nargs: super::helpers::nil(),
            preview: super::helpers::nil(),
            range: super::helpers::nil(),
            register_: false,
        }
    }

    #[test]
    fn resolve_user_command_attrs_without_unsafe() {
        let mut opts = empty_user_options();
        opts.present = super::USER_BITS[super::RANGE] | super::USER_BITS[super::COUNT];
        assert_eq!(
            super::resolve_user_command_attrs(
                &opts,
                super::ApiScalar::Other,
                super::ApiScalar::Other,
                super::ApiScalar::Other,
            ),
            Err(super::UserCmdAttrError::RangeAndCountConflict)
        );

        opts.present = super::USER_BITS[super::COMPLETE];
        assert_eq!(
            super::resolve_user_command_attrs(
                &opts,
                super::ApiScalar::Other,
                super::ApiScalar::Other,
                super::ApiScalar::Other,
            ),
            Err(super::UserCmdAttrError::CompleteWithoutNargs)
        );

        opts.present = super::USER_BITS[super::NARGS] | super::USER_BITS[super::RANGE];
        opts.bang = true;
        opts.register_ = true;
        let attrs = super::resolve_user_command_attrs(
            &opts,
            super::ApiScalar::Str(b"+"),
            super::ApiScalar::Int(5),
            super::ApiScalar::Other,
        )
        .expect("valid user command attrs");
        let masks = &super::usercmd_retired::ATTRIBUTE_MASKS;
        assert_eq!(
            attrs.argt,
            masks[4] | masks[6] | masks[7] | masks[9] | masks[0] | masks[1]
        );
        assert_eq!(attrs.default, 5);
        assert_eq!(attrs.address, super::usercmd_retired::ATTRIBUTE_CONTEXTS[1]);
    }

    #[test]
    fn parse_mods_and_execute_helpers_without_unsafe() {
        let mut info = super::empty_parse_info();
        info.modifiers.tab = 2;
        info.modifiers.verbose = 1;
        info.modifiers.flags = super::usercmd_retired::MODIFIER_FLAGS[12];
        info.modifiers.split = super::usercmd_retired::MODIFIER_SPLITS[4];
        let pairs = super::build_parse_mods_pairs(&info.modifiers, super::helpers::empty_dict());
        assert_eq!(pairs.len(), 20);
        let keys: Vec<&core::ffi::CStr> = pairs.iter().map(|(k, _)| *k).collect();
        assert_eq!(
            keys,
            vec![
                c"filter",
                c"silent",
                c"emsg_silent",
                c"unsilent",
                c"sandbox",
                c"noautocmd",
                c"tab",
                c"verbose",
                c"browse",
                c"confirm",
                c"hide",
                c"keepalt",
                c"keepjumps",
                c"keepmarks",
                c"keeppatterns",
                c"lockmarks",
                c"noswapfile",
                c"vertical",
                c"horizontal",
                c"split",
            ]
        );
        let magic_pairs = super::build_parse_magic_pairs(true, false);
        assert_eq!(magic_pairs[0].0, c"file");
        assert_eq!(magic_pairs[1].0, c"bar");

        let mut ea = super::empty_exarg();
        let masks = &super::usercmd_retired::ATTRIBUTE_MASKS;
        ea.argt = masks[12];
        let magic = super::MagicOptions {
            present: super::MAGIC_BIT_BAR,
            bar: true,
            ..Default::default()
        };
        super::apply_magic_options(Some(&magic), &mut ea, &mut info, masks);
        assert!(info.file);
        assert!(info.bar);
        assert_ne!(ea.argt & masks[12], 0);

        let mods = super::ModOptions {
            emsg_silent: true,
            sandbox: true,
            ..Default::default()
        };
        let mut out_mods = super::empty_parse_info().modifiers;
        assert_eq!(
            super::apply_mod_options(&mods, Some(b"bad"), 0, &mut out_mods),
            Err(super::ModOptionError::InvalidSplit)
        );
        assert_eq!(
            super::apply_mod_options(&mods, Some(b"topleft"), 0, &mut out_mods),
            Err(super::ModOptionError::SandboxNotAllowed)
        );
        assert_eq!(
            super::apply_mod_options(
                &mods,
                Some(b"topleft"),
                super::EXTRA_FLAGS[0],
                &mut out_mods
            ),
            Ok(())
        );
        let m_flags = &super::usercmd_retired::MODIFIER_FLAGS;
        assert_ne!(out_mods.flags & m_flags[12], 0);
        assert_ne!(out_mods.flags & m_flags[13], 0);
    }
}
