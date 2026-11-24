//! Retired `usercmd.c` (REOVIM_RUST_CORE): its 27 C entry points, the `ucmds` array, the
//! file-scope `command_complete` and `addr_type_complete` tables, the ten
//! `reovim_*_host` tables and the `static` callbacks the tables named now live here. Every
//! scalar host field is the value of the original C initializer and every pointer names
//! the same object or function (checked by `tests/misc2_retired_usercmd_verify.py`).
#![allow(non_upper_case_globals, non_snake_case)]
use crate::allocation::AllocationHost;
use crate::command::lines::Getter;
use crate::completion::attributes::{
    AddressName, AttributeHost, reovim_parse_addr_type_arg, reovim_parse_compl_arg,
};
use crate::completion::definition::{DefinitionHost, reovim_ex_command};
use crate::completion::execution::{ExecutionHost, reovim_do_ucmd};
use crate::completion::expansion::ExpansionHost;
use crate::completion::listing::reovim_uc_list;
use crate::completion::metadata::reovim_commands_array;
use crate::completion::modifiers::{
    CommandModifiers, ModifierHost, reovim_add_win_cmd_modifiers, reovim_uc_mods,
};
use crate::completion::registry::{
    Command, RegistryHost, reovim_ex_comclear, reovim_ex_delcommand,
    reovim_expand_user_command_name, reovim_free_ucmd, reovim_get_user_cmd_addr_type,
    reovim_get_user_command_name, reovim_get_user_commands, reovim_uc_add_command, reovim_uc_clear,
};
use crate::completion::user::{
    UserHost, reovim_cmdcomplete_str_to_type, reovim_cmdcomplete_type_to_str,
    reovim_get_user_cmd_complete, reovim_get_user_cmd_flags, reovim_get_user_cmd_nargs,
    reovim_uc_nargs_upper_bound, reovim_uc_split_args_iter, reovim_uc_validate_name,
};
use crate::completion::user_context::{
    ContextHost, reovim_find_ucmd, reovim_set_context_in_user_cmd,
    reovim_set_context_in_user_cmdarg,
};
use crate::decoration::{ApiDict, ApiString};
use crate::garray::{ArrayHost, GArray};
pub(in crate::completion) use crate::input::mapping::retired::set_context_in_map_cmd;
pub(in crate::completion) use crate::input::os::retired::line_breakcheck;
pub(in crate::completion) use crate::keycodes::retired::entry_replace_termcodes as replace_termcodes;
pub(in crate::completion) use crate::menu::retired::set_context_in_menu_cmd;
use crate::value::expression::evaluator::parser::ScriptContext;
use crate::value::expression::text::TextHost;
pub(in crate::completion) use crate::value::mbyte::retired::utfc_ptr2len;
use crate::value::window::WindowHost;
use crate::value::window::control::ControlHost;
use core::{
    ffi::{CStr, c_void},
    mem::size_of,
    ptr,
};

// C functions and globals the tables and callbacks name. Other modules declare some of
// them with other pointee types or the other unwind ABI.
#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    pub(in crate::completion) fn msg(text: *const u8, hl_id: i32) -> bool;
    pub(in crate::completion) fn msg_ext_set_kind(kind: *const u8);
    pub(in crate::completion) fn message_filtered(text: *const u8) -> bool;
    pub(in crate::completion) fn msg_puts_title(text: *const u8);
    pub(in crate::completion) fn msg_putchar(c: i32);
    pub(in crate::completion) fn msg_puts(text: *const u8);
    pub(in crate::completion) fn msg_outtrans(text: *const u8, hl_id: i32, hist: bool) -> i32;
    pub(in crate::completion) fn msg_puts_hl(text: *const u8, hl_id: i32, hist: bool);
    pub(in crate::completion) fn msg_outtrans_special(
        text: *const u8,
        from: bool,
        maxlen: i32,
    ) -> i32;
    pub(in crate::completion) fn nlua_funcref_str(reference: i32, arena: *mut c_void) -> *mut u8;
    pub(in crate::completion) fn last_set_msg(context: ScriptContext);
    pub(in crate::completion) fn nlua_set_sctx(context: *mut ScriptContext);
    pub(in crate::completion) fn api_free_luaref(reference: i32);
    pub(in crate::completion) fn api_new_luaref(reference: i32) -> i32;
    pub(in crate::completion) fn nlua_do_ucmd(
        cmd: *mut Command,
        eap: *mut c_void,
        preview: bool,
    ) -> i32;
    pub(in crate::completion) fn do_cmdline(
        text: *mut u8,
        getline: Getter,
        cookie: *mut c_void,
        flags: i32,
    ) -> i32;
}
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    pub(in crate::completion) fn emsg(text: *const u8) -> bool;
    pub(in crate::completion) fn snprintf(
        output: *mut u8,
        size: usize,
        format: *const u8,
        ...
    ) -> i32;
    pub(in crate::completion) fn arena_printf(
        arena: *mut c_void,
        format: *const u8,
        ...
    ) -> ApiString;
    pub(in crate::completion) fn strncasecmp(a: *const u8, b: *const u8, n: usize) -> i32;
    pub(in crate::completion) fn utf8proc_grapheme_break_stateful(
        a: i32,
        b: i32,
        state: *mut i32,
    ) -> bool;
    pub(in crate::completion) fn reovim_api_indirect_reovim_metadata_dictionary(
        arena: *mut c_void,
        size: usize,
    ) -> ApiDict;
    pub(in crate::completion) fn reovim_api_indirect_reovim_metadata_string(
        arena: *mut c_void,
        text: ApiString,
    ) -> ApiString;
    pub(in crate::completion) static reovim_window_host: WindowHost;
    pub(in crate::completion) static reovim_window_control_host: ControlHost;
    pub(in crate::completion) static reovim_text_host: TextHost;
    pub(in crate::completion) static reovim_array_host: ArrayHost;
    pub(in crate::completion) static reovim_allocation_host: AllocationHost;
    pub(in crate::completion) static mut curbuf: *mut c_void;
    pub(in crate::completion) static mut current_sctx: ScriptContext;
    pub(in crate::completion) static p_cpo: *const u8;
    pub(in crate::completion) static p_arshape: i32;
    pub(in crate::completion) static p_tbidi: i32;
    pub(in crate::completion) static p_verbose: i64;
    pub(in crate::completion) static got_int: bool;
    pub(in crate::completion) static Columns: i32;
    pub(in crate::completion) static mut IObuff: [u8; IOSIZE];
    /// `cmdmod_T`; only its address is used here.
    pub(in crate::completion) static mut cmdmod: u8;
    pub(in crate::completion) static exestack: GArray;
}

// Values of the original C expressions (the test checks each one against C).
/// `EXPAND_*` (cmdexpand_defs.h).
const EXPAND_NOTHING: i32 = 0;
const EXPAND_COMMANDS: i32 = 1;
const EXPAND_FILES: i32 = 2;
const EXPAND_DIRECTORIES: i32 = 3;
const EXPAND_BUFFERS: i32 = 9;
const EXPAND_MENUS: i32 = 11;
const EXPAND_MAPPINGS: i32 = 16;
const EXPAND_USER_COMMANDS: i32 = 22;
const EXPAND_USER_CMD_FLAGS: i32 = 23;
const EXPAND_USER_NARGS: i32 = 24;
const EXPAND_USER_COMPLETE: i32 = 25;
const EXPAND_USER_DEFINED: i32 = 30;
const EXPAND_USER_LIST: i32 = 31;
const EXPAND_USER_LUA: i32 = 32;
const EXPAND_USER_ADDR_TYPE: i32 = 43;
const EXPAND_SHELLCMDLINE: i32 = 57;
const EXPAND_UNSUCCESSFUL: i32 = -2;
/// `ADDR_*` (ex_cmds_defs.h).
const ADDR_LINES: i32 = 0;
const ADDR_WINDOWS: i32 = 1;
const ADDR_ARGUMENTS: i32 = 2;
const ADDR_LOADED_BUFFERS: i32 = 3;
const ADDR_BUFFERS: i32 = 4;
const ADDR_TABS: i32 = 5;
const ADDR_QUICKFIX: i32 = 8;
const ADDR_OTHER: i32 = 10;
const ADDR_NONE: i32 = 11;
/// `EX_*` (ex_cmds_defs.h).
const EX_RANGE: u32 = 1;
const EX_BANG: u32 = 2;
const EX_EXTRA: u32 = 4;
const EX_XFILE: u32 = 8;
const EX_NOSPC: u32 = 16;
const EX_DFLALL: u32 = 32;
const EX_NEEDARG: u32 = 128;
const EX_TRLBAR: u32 = 256;
const EX_REGSTR: u32 = 512;
const EX_COUNT: u32 = 1024;
const EX_ZEROR: u32 = 4096;
const EX_BUFNAME: u32 = 32768;
const EX_KEEPSCRIPT: u32 = 67108864;
/// `CMOD_*` (ex_cmds_defs.h).
const CMOD_SANDBOX: i32 = 1;
const CMOD_SILENT: i32 = 2;
const CMOD_ERRSILENT: i32 = 4;
const CMOD_UNSILENT: i32 = 8;
const CMOD_NOAUTOCMD: i32 = 16;
const CMOD_HIDE: i32 = 32;
const CMOD_BROWSE: i32 = 64;
const CMOD_CONFIRM: i32 = 128;
const CMOD_KEEPALT: i32 = 256;
const CMOD_KEEPMARKS: i32 = 512;
const CMOD_KEEPJUMPS: i32 = 1024;
const CMOD_LOCKMARKS: i32 = 2048;
const CMOD_KEEPPATTERNS: i32 = 4096;
const CMOD_NOSWAPFILE: i32 = 8192;
/// `WSP_*` (window.h).
const WSP_VERT: i32 = 2;
const WSP_HOR: i32 = 4;
const WSP_TOP: i32 = 8;
const WSP_BOT: i32 = 16;
const WSP_BELOW: i32 = 64;
const WSP_ABOVE: i32 = 128;
/// `UC_BUFFER` (usercmd.h), `LUA_NOREF`, `CMD_USER`, `CMD_USER_BUF`, `CMD_SIZE`, `CMD_map`.
const UC_BUFFER: i32 = 1;
const LUA_NOREF: i32 = -2;
const CMD_USER: i32 = -1;
const CMD_USER_BUF: i32 = -2;
const CMD_SIZE: i32 = 557;
const CMD_map: i32 = 275;
/// `K_SPECIAL`, `KS_SPECIAL`, `KE_FILLER`, `DOCMD_VERBOSE|DOCMD_NOWAIT|DOCMD_KEYTYPED`.
const K_SPECIAL: u8 = 128;
const KS_SPECIAL: u8 = 254;
const KE_FILLER: u8 = 88;
const DOCMD_FLAGS: i32 = 11;
/// `kObjectType{Nil,Boolean,Integer,String,Dict,LuaRef}`.
pub(in crate::completion) const OBJECT_KINDS: [i32; 6] = [0, 1, 2, 4, 6, 7];
/// `IOSIZE`, `HLF_D`, `HLF_8`.
pub(in crate::completion) const IOSIZE: usize = 1025;
pub(in crate::completion) const HLF_D: i32 = 5;
pub(in crate::completion) const HLF_8: i32 = 1;
/// `offsetof(buf_T,b_ucmds)`.
const BUF_UCMDS: usize = 7680;
/// `exarg_T` offsets: `arg`, `args`, `arglens`, `argc`, `cmd`, `cmdidx`, `argt`, `forceit`,
/// `addr_count`, `line1`, `line2`, `addr_type`, `regname`, `useridx`, `ea_getline`, `cookie`.
const EA_ARG: usize = 0;
const EA_ARGS: usize = 8;
const EA_ARGLENS: usize = 16;
const EA_ARGC: usize = 24;
const EA_CMD: usize = 40;
const EA_CMDIDX: usize = 64;
const EA_ARGT: usize = 68;
const EA_FORCEIT: usize = 76;
const EA_ADDR_COUNT: usize = 80;
const EA_LINE1: usize = 84;
const EA_LINE2: usize = 88;
const EA_ADDR_TYPE: usize = 92;
const EA_REGNAME: usize = 128;
const EA_USERIDX: usize = 156;
const EA_GETLINE: usize = 168;
const EA_COOKIE: usize = 176;
/// `expand_T` offsets: `xp_pattern`, `xp_context`, `xp_arg`, `xp_luaref`, `xp_script_ctx`.
const XP_PATTERN: usize = 0;
const XP_CONTEXT: usize = 8;
const XP_ARG: usize = 32;
const XP_LUAREF: usize = 40;
const XP_SCRIPT_CTX: usize = 48;
/// `cmdmod_T` offsets: `cmod_flags`, `cmod_split`, `cmod_tab`, `cmod_verbose`.
const CMOD_FLAGS_AT: usize = 0;
const CMOD_SPLIT_AT: usize = 4;
const CMOD_TAB_AT: usize = 8;
const CMOD_VERBOSE_AT: usize = 204;
/// `sizeof(estack_T)` and `offsetof(estack_T,es_lnum)` for `SOURCING_LNUM`.
const ESTACK_SIZE: usize = 32;
const ESTACK_LNUM: usize = 0;

const fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

#[repr(transparent)]
pub struct Address(*const ());
// SAFETY: the addresses name immutable code or statics.
unsafe impl Sync for Address {}

// File-scope data of the retired file.

/// `garray_T ucmds = { 0, 0, sizeof(ucmd_T), 4, NULL };`
#[unsafe(no_mangle)]
pub static mut ucmds: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: size_of::<Command>() as i32,
    growsize: 4,
    data: ptr::null_mut(),
};

/// `static const char *command_complete[]`, indexed by `EXPAND_*` (64 entries; NULL where
/// the C designated initializer left a gap, including `EXPAND_LOCALES` without libintl).
#[repr(transparent)]
pub struct Names([*const u8; COMPLETION_COUNT]);
// SAFETY: the array and the literals it points to are never written.
unsafe impl Sync for Names {}
const COMPLETION_COUNT: usize = 64;
static command_complete: Names = {
    let mut t = [ptr::null::<u8>(); COMPLETION_COUNT];
    t[47] = s(c"arglist");
    t[14] = s(c"augroup");
    t[9] = s(c"buffer");
    t[62] = s(c"checkhealth");
    t[28] = s(c"color");
    t[1] = s(c"command");
    t[29] = s(c"compiler");
    t[30] = s(c"custom");
    t[31] = s(c"customlist");
    t[32] = s(c"<Lua function>");
    t[48] = s(c"diff_buffer");
    t[3] = s(c"dir");
    t[26] = s(c"environment");
    t[10] = s(c"event");
    t[20] = s(c"expression");
    t[2] = s(c"file");
    t[37] = s(c"file_in_path");
    t[36] = s(c"filetype");
    t[59] = s(c"filetypecmd");
    t[18] = s(c"function");
    t[8] = s(c"help");
    t[13] = s(c"highlight");
    t[40] = s(c"history");
    t[55] = s(c"keymap");
    t[63] = s(c"lua");
    t[46] = s(c"mapclear");
    t[16] = s(c"mapping");
    t[11] = s(c"menu");
    t[45] = s(c"messages");
    t[38] = s(c"syntax");
    t[42] = s(c"syntime");
    t[4] = s(c"option");
    t[44] = s(c"packadd");
    t[61] = s(c"retab");
    t[51] = s(c"runtime");
    t[33] = s(c"shellcmd");
    t[57] = s(c"shellcmdline");
    t[34] = s(c"sign");
    t[6] = s(c"tag");
    t[17] = s(c"tag_listfiles");
    t[41] = s(c"user");
    t[15] = s(c"var");
    t[49] = s(c"breakpoint");
    t[50] = s(c"scriptnames");
    t[56] = s(c"dir_in_path");
    Names(t)
};

/// `static struct { cmd_addr_T expand; char *name; char *shortname; } addr_type_complete[]`.
#[repr(transparent)]
pub struct Addresses([AddressName; 9]);
// SAFETY: the array and the literals it points to are never written.
unsafe impl Sync for Addresses {}
const fn address(kind: i32, name: &CStr, short_name: &CStr) -> AddressName {
    AddressName {
        kind,
        name: s(name),
        short_name: s(short_name),
    }
}
static addr_type_complete: Addresses = Addresses([
    address(ADDR_ARGUMENTS, c"arguments", c"arg"),
    address(ADDR_LINES, c"lines", c"line"),
    address(ADDR_LOADED_BUFFERS, c"loaded_buffers", c"load"),
    address(ADDR_TABS, c"tabs", c"tab"),
    address(ADDR_BUFFERS, c"buffers", c"buf"),
    address(ADDR_WINDOWS, c"windows", c"win"),
    address(ADDR_QUICKFIX, c"quickfix", c"qf"),
    address(ADDR_OTHER, c"other", c"?"),
    AddressName {
        kind: ADDR_NONE,
        name: ptr::null(),
        short_name: ptr::null(),
    },
]);

// `static` C callbacks of the retired file, ported one to one. Callbacks that only
// forwarded to one function of the same ABI (`reovim_attribute_compare` ->
// `strncasecmp`, `reovim_user_context_menu` -> `set_context_in_menu_cmd`,
// `reovim_execution_lua` -> `nlua_do_ucmd`) are replaced by that function.

/// `static void reovim_attribute_error(int kind, const char *text)`
unsafe extern "C" fn reovim_usercmd_native_attribute_error(kind: i32, text: *const u8) {
    use crate::message::{FormatArg, semsg_fmt};
    unsafe {
        match kind {
            0 => {
                semsg_fmt(
                    s(c"E180: Invalid address type value: %s"),
                    &[FormatArg::Str(text)],
                );
            }
            1 => {
                semsg_fmt(
                    s(c"E180: Invalid complete value: %s"),
                    &[FormatArg::Str(text)],
                );
            }
            2 => {
                emsg(s(
                    c"E468: Completion argument only allowed for custom completion",
                ));
            }
            3 => {
                emsg(s(c"E467: Custom completion requires a function argument"));
            }
            4 => {
                emsg(s(c"E175: No attribute specified"));
            }
            5 => {
                emsg(s(c"E176: Invalid number of arguments"));
            }
            6 => {
                emsg(s(c"E177: Count cannot be specified twice"));
            }
            7 => {
                emsg(s(c"E178: Invalid default value for count"));
            }
            8 => {
                semsg_fmt(
                    s(c"E179: Argument required for %s"),
                    &[FormatArg::Str(text)],
                );
            }
            9 => {
                semsg_fmt(s(c"E181: Invalid attribute: %s"), &[FormatArg::Str(text)]);
            }
            _ => {}
        }
    }
}

/// `static bool reovim_expansion_arabic(void) { return p_arshape && !p_tbidi; }`
unsafe extern "C" fn reovim_usercmd_native_expansion_arabic() -> bool {
    unsafe { p_arshape != 0 && p_tbidi == 0 }
}

/// `static int reovim_registry_sourcing(void) { return SOURCING_LNUM; }`
unsafe extern "C" fn reovim_usercmd_native_registry_sourcing() -> i32 {
    unsafe {
        let entry = exestack
            .data
            .add((exestack.len - 1) as usize * ESTACK_SIZE + ESTACK_LNUM);
        entry.cast::<i32>().read()
    }
}

/// `static void reovim_registry_error(int kind, const char *name)`
unsafe extern "C" fn reovim_usercmd_native_registry_error(kind: i32, name: *const u8) {
    use crate::message::{FormatArg, semsg_fmt};
    unsafe {
        if kind == 0 {
            semsg_fmt(
                s(c"E174: Command already exists: add ! to replace it: %s"),
                &[FormatArg::Str(name)],
            );
        } else if kind == 2 {
            semsg_fmt(
                s(c"E1237: No such user-defined command in current buffer: %s"),
                &[FormatArg::Str(name)],
            );
        } else {
            semsg_fmt(
                s(c"E184: No such user-defined command: %s"),
                &[FormatArg::Str(name)],
            );
        }
    }
}

/// `set_context_in_map_cmd(xp,"map",(char *)arg,force,false,false,CMD_map)`
unsafe extern "C" fn reovim_usercmd_native_context_mapping(
    xp: *mut c_void,
    arg: *const u8,
    force: bool,
) -> *const u8 {
    unsafe {
        set_context_in_map_cmd(
            xp,
            s(c"map").cast_mut(),
            arg.cast_mut(),
            force,
            false,
            false,
            CMD_map,
        )
        .cast_const()
    }
}

/// `static void uc_list(char *name, size_t name_len)`
unsafe extern "C-unwind" fn reovim_usercmd_native_list(name: *mut u8, length: usize) {
    unsafe { reovim_uc_list(name, length) }
}

/// `static void reovim_definition_error(int kind)`
unsafe extern "C" fn reovim_usercmd_native_definition_error(kind: i32) {
    unsafe {
        match kind {
            0 => {
                emsg(s(c"E182: Invalid command name"));
            }
            1 => {
                emsg(s(
                    c"E183: User defined commands must start with an uppercase letter",
                ));
            }
            2 => {
                emsg(s(
                    c"E841: Reserved name, cannot be used for user defined command",
                ));
            }
            3 => {
                emsg(s(c"E1208: -complete used without allowing arguments"));
            }
            _ => {}
        }
    }
}

/// `do_cmdline(text,eap->ea_getline,eap->cookie,flags)`
unsafe extern "C-unwind" fn reovim_usercmd_native_execution_command(
    text: *mut u8,
    eap: *mut c_void,
    flags: i32,
) {
    // `ea_getline` may be NULL, which the non-nullable `Getter` of the shared declaration
    // cannot hold; call through the same symbol with a pointer-typed parameter.
    type Execute = unsafe extern "C-unwind" fn(*mut u8, *mut c_void, *mut c_void, i32) -> i32;
    unsafe {
        let execute = core::mem::transmute::<
            unsafe extern "C-unwind" fn(*mut u8, Getter, *mut c_void, i32) -> i32,
            Execute,
        >(do_cmdline);
        let eap = eap.cast::<u8>();
        execute(
            text,
            eap.add(EA_GETLINE).cast::<*mut c_void>().read(),
            eap.add(EA_COOKIE).cast::<*mut c_void>().read(),
            flags,
        );
    }
}

/// `arena_printf(arena,"%" PRId64,number)`
unsafe extern "C" fn reovim_usercmd_native_metadata_number(
    arena: *mut c_void,
    number: i64,
) -> ApiString {
    unsafe { arena_printf(arena, s(c"%lld"), number as core::ffi::c_longlong) }
}

pub(in crate::completion) unsafe extern "C-unwind" fn reovim_usercmd_native_listing_title() {
    unsafe {
        msg_puts_title(s(
            c"\n    Name              Args Address Complete    Definition",
        ))
    }
}

pub(in crate::completion) unsafe extern "C-unwind" fn reovim_usercmd_native_listing_none() {
    unsafe {
        msg(s(c"No user-defined commands found"), 0);
    }
}

/// `snprintf(output,size,count ? "%" PRId64 "c" : "%" PRId64,value)`; the C `assert(n>0)`
/// is compiled out (NDEBUG).
unsafe extern "C" fn reovim_usercmd_native_listing_number(
    output: *mut u8,
    size: usize,
    value: i64,
    count: bool,
) -> usize {
    let format = if count { s(c"%lldc") } else { s(c"%lld") };
    unsafe { snprintf(output, size, format, value as core::ffi::c_longlong) as usize }
}

/// `snprintf(output,size,"%s",text)`
unsafe extern "C" fn reovim_usercmd_native_listing_text(
    output: *mut u8,
    size: usize,
    text: *const u8,
) -> usize {
    unsafe { snprintf(output, size, s(c"%s"), text) as usize }
}

/// The ported `static` callbacks, in the order the test names them.
#[unsafe(no_mangle)]
pub static reovim_usercmd_native_callbacks: [Address; 13] = [
    Address(reovim_usercmd_native_attribute_error as *const ()),
    Address(reovim_usercmd_native_expansion_arabic as *const ()),
    Address(reovim_usercmd_native_registry_sourcing as *const ()),
    Address(reovim_usercmd_native_registry_error as *const ()),
    Address(reovim_usercmd_native_context_mapping as *const ()),
    Address(reovim_usercmd_native_list as *const ()),
    Address(reovim_usercmd_native_definition_error as *const ()),
    Address(reovim_usercmd_native_execution_command as *const ()),
    Address(reovim_usercmd_native_metadata_number as *const ()),
    Address(reovim_usercmd_native_listing_title as *const ()),
    Address(reovim_usercmd_native_listing_none as *const ()),
    Address(reovim_usercmd_native_listing_number as *const ()),
    Address(reovim_usercmd_native_listing_text as *const ()),
];
/// The file-scope tables the host tables point to: `command_complete`,
/// `addr_type_complete`.
#[unsafe(no_mangle)]
pub static reovim_usercmd_native_state: [Address; 2] = [
    Address((&raw const command_complete).cast()),
    Address((&raw const addr_type_complete).cast()),
];
/// Constants the ported callbacks and entry points use, in the order the test names them.
#[unsafe(no_mangle)]
pub static reovim_usercmd_native_constants: [usize; 12] = [
    EA_ARG,
    EA_FORCEIT,
    EA_GETLINE,
    EA_COOKIE,
    CMOD_FLAGS_AT,
    CMOD_SPLIT_AT,
    CMOD_TAB_AT,
    CMOD_VERBOSE_AT,
    ESTACK_SIZE,
    ESTACK_LNUM,
    CMD_map as usize,
    COMPLETION_COUNT,
];
// The `ucmd_T` the registry stores must keep the C size.
const _: () = assert!(size_of::<Command>() == 88);

// Host tables.

unsafe impl Sync for UserHost {}
unsafe impl Sync for ModifierHost {}
unsafe impl Sync for AttributeHost {}
unsafe impl Sync for ExpansionHost {}
unsafe impl Sync for RegistryHost {}
unsafe impl Sync for ContextHost {}
unsafe impl Sync for DefinitionHost {}
unsafe impl Sync for ExecutionHost {}

#[unsafe(no_mangle)]
pub static reovim_user_command_host: UserHost = UserHost {
    windows: &raw const reovim_window_host,
    completions: (&raw const command_complete).cast(),
    completion_count: COMPLETION_COUNT,
    lua: EXPAND_USER_LUA,
    custom_list: EXPAND_USER_LIST,
    custom: EXPAND_USER_DEFINED,
    nothing: EXPAND_NOTHING,
};

#[unsafe(no_mangle)]
pub static reovim_modifier_host: ModifierHost = ModifierHost {
    window_owner: &raw const reovim_window_host,
    flags: [
        CMOD_BROWSE,
        CMOD_CONFIRM,
        CMOD_HIDE,
        CMOD_KEEPALT,
        CMOD_KEEPJUMPS,
        CMOD_KEEPMARKS,
        CMOD_KEEPPATTERNS,
        CMOD_LOCKMARKS,
        CMOD_NOSWAPFILE,
        CMOD_UNSILENT,
        CMOD_NOAUTOCMD,
        CMOD_SANDBOX,
        CMOD_SILENT,
        CMOD_ERRSILENT,
    ],
    splits: [WSP_ABOVE, WSP_BELOW, WSP_BOT, WSP_TOP, WSP_VERT, WSP_HOR],
};

#[unsafe(no_mangle)]
pub static reovim_attribute_host: AttributeHost = AttributeHost {
    user: &raw const reovim_user_command_host,
    text: &raw const reovim_text_host,
    addresses: (&raw const addr_type_complete).cast(),
    address_count: 8,
    masks: [
        EX_BANG,
        EX_REGSTR,
        EX_KEEPSCRIPT,
        EX_TRLBAR,
        EX_EXTRA,
        EX_NOSPC,
        EX_NEEDARG,
        EX_RANGE,
        EX_DFLALL,
        EX_ZEROR,
        EX_COUNT,
        EX_BUFNAME,
        EX_XFILE,
    ],
    buffer_flag: UC_BUFFER,
    contexts: [
        ADDR_NONE,
        ADDR_LINES,
        ADDR_OTHER,
        EXPAND_BUFFERS,
        EXPAND_DIRECTORIES,
        EXPAND_FILES,
        EXPAND_SHELLCMDLINE,
    ],
    compare: strncasecmp,
    error: reovim_usercmd_native_attribute_error,
};

#[unsafe(no_mangle)]
pub static reovim_expansion_host: ExpansionHost = ExpansionHost {
    user: &raw const reovim_user_command_host,
    attributes: &raw const reovim_attribute_host,
    modifiers: &raw const reovim_modifier_host,
    breaks: utf8proc_grapheme_break_stateful,
    arabic: reovim_usercmd_native_expansion_arabic,
};

#[unsafe(no_mangle)]
pub static reovim_registry_host: RegistryHost = RegistryHost {
    window_control: &raw const reovim_window_control_host,
    global: &raw mut ucmds,
    current_buffer: &raw mut curbuf,
    buffer_commands: BUF_UCMDS,
    array: &raw const reovim_array_host,
    allocation: &raw const reovim_allocation_host,
    attributes: &raw const reovim_attribute_host,
    context: &raw mut current_sctx,
    sourcing_line: reovim_usercmd_native_registry_sourcing,
    set_context: nlua_set_sctx,
    lua_free: api_free_luaref,
    no_reference: LUA_NOREF,
    buffer_flag: UC_BUFFER,
    user: CMD_USER,
    user_buffer: CMD_USER_BUF,
    command_size: CMD_SIZE,
    cpo: &raw const p_cpo,
    termcodes: replace_termcodes,
    error: reovim_usercmd_native_registry_error,
};

#[unsafe(no_mangle)]
pub static reovim_user_context_host: ContextHost = ContextHost {
    registry: &raw const reovim_registry_host,
    command: EA_CMD,
    command_index: EA_CMDIDX,
    flags: EA_ARGT,
    user_index: EA_USERIDX,
    address: EA_ADDR_TYPE,
    expand_context: XP_CONTEXT,
    pattern: XP_PATTERN,
    lua_reference: XP_LUAREF,
    argument: XP_ARG,
    script_context: XP_SCRIPT_CTX,
    contexts: [
        EXPAND_UNSUCCESSFUL,
        EXPAND_USER_CMD_FLAGS,
        EXPAND_USER_COMPLETE,
        EXPAND_USER_NARGS,
        EXPAND_USER_ADDR_TYPE,
        EXPAND_USER_COMMANDS,
        EXPAND_MENUS,
        EXPAND_COMMANDS,
        EXPAND_MAPPINGS,
    ],
    file_flag: EX_XFILE,
    menu: unsafe {
        core::mem::transmute::<
            unsafe extern "C" fn(*mut c_void, *const u8, *mut u8, bool) -> *mut u8,
            unsafe extern "C" fn(*mut c_void, *const u8, *const u8, bool) -> *const u8,
        >(set_context_in_menu_cmd)
    },
    mapping: reovim_usercmd_native_context_mapping,
    cluster_length: utfc_ptr2len,
};

#[unsafe(no_mangle)]
pub static reovim_definition_host: DefinitionHost = DefinitionHost {
    registry: &raw const reovim_registry_host,
    list: reovim_usercmd_native_list,
    error: reovim_usercmd_native_definition_error,
};

#[unsafe(no_mangle)]
pub static reovim_execution_host: ExecutionHost = ExecutionHost {
    registry: &raw const reovim_registry_host,
    expansion: &raw const reovim_expansion_host,
    offsets: [
        EA_CMDIDX,
        EA_USERIDX,
        EA_ARG,
        EA_ARGS,
        EA_ARGLENS,
        EA_ARGC,
        EA_LINE1,
        EA_LINE2,
        EA_ADDR_COUNT,
        EA_REGNAME,
        EA_FORCEIT,
        EA_ARGT,
    ],
    modifiers: (&raw mut cmdmod).cast(),
    modifier_offsets: [CMOD_FLAGS_AT, CMOD_SPLIT_AT, CMOD_TAB_AT, CMOD_VERBOSE_AT],
    special: [K_SPECIAL, KS_SPECIAL, KE_FILLER],
    command_flags: DOCMD_FLAGS,
    lua: nlua_do_ucmd,
    execute: reovim_usercmd_native_execution_command,
};

#[unsafe(no_mangle)]
pub static reovim_metadata_host: u8 = 0;

#[unsafe(no_mangle)]
pub static reovim_listing_host: u8 = 0;

// C entry points of the retired file. Each forwards to its Rust implementation with the
// table the C wrapper passed.

unsafe fn load<T: Copy>(base: *const c_void, offset: usize) -> T {
    unsafe { base.cast::<u8>().add(offset).cast::<T>().read() }
}

/// `ReovimCommandModifiers` built from `cmod->cmod_{flags,split,tab,verbose}`.
unsafe fn modifiers(cmod: *const c_void) -> CommandModifiers {
    unsafe {
        CommandModifiers {
            flags: load(cmod, CMOD_FLAGS_AT),
            split: load(cmod, CMOD_SPLIT_AT),
            tab: load(cmod, CMOD_TAB_AT),
            verbose: load(cmod, CMOD_VERBOSE_AT),
        }
    }
}

/// `char *find_ucmd(exarg_T *eap, char *p, int *full, expand_T *xp, int *complp)`
///
/// # Safety
/// Arguments follow the C contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn find_ucmd(
    eap: *mut c_void,
    p: *mut u8,
    full: *mut i32,
    xp: *mut c_void,
    complp: *mut i32,
) -> *mut u8 {
    unsafe {
        reovim_find_ucmd(
            eap,
            p,
            full,
            xp,
            complp,
            &raw const reovim_user_context_host,
        )
    }
}

/// `const char *set_context_in_user_cmd(expand_T *xp, const char *arg_in)`
///
/// # Safety
/// Arguments follow the C contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn set_context_in_user_cmd(xp: *mut c_void, arg: *const u8) -> *const u8 {
    unsafe { reovim_set_context_in_user_cmd(xp, arg, &raw const reovim_user_context_host) }
}

/// `const char *set_context_in_user_cmdarg(const char *cmd, const char *arg, uint32_t argt,
/// int context, expand_T *xp, bool forceit)`
///
/// # Safety
/// Arguments follow the C contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn set_context_in_user_cmdarg(
    cmd: *const u8,
    arg: *const u8,
    argt: u32,
    context: i32,
    xp: *mut c_void,
    forceit: bool,
) -> *const u8 {
    unsafe {
        reovim_set_context_in_user_cmdarg(
            cmd,
            arg,
            argt,
            context,
            xp,
            forceit,
            &raw const reovim_user_context_host,
        )
    }
}

/// `char *expand_user_command_name(int idx)`
///
/// # Safety
/// The registry is initialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn expand_user_command_name(idx: i32) -> *mut u8 {
    unsafe { reovim_expand_user_command_name(idx, &raw const reovim_registry_host) }
}

/// `char *get_user_commands(expand_T *xp, int idx)`
///
/// # Safety
/// The registry is initialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_user_commands(_xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_get_user_commands(idx, &raw const reovim_registry_host) }
}

/// `char *get_user_command_name(int idx, int cmdidx)`
///
/// # Safety
/// The registry is initialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_user_command_name(idx: i32, cmdidx: i32) -> *mut u8 {
    unsafe { reovim_get_user_command_name(idx, cmdidx, &raw const reovim_registry_host) }
}

/// `char *get_user_cmd_addr_type(expand_T *xp, int idx)`
///
/// # Safety
/// The registry is initialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_user_cmd_addr_type(_xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_get_user_cmd_addr_type(idx, &raw const reovim_registry_host) }
}

/// `char *get_user_cmd_flags(expand_T *xp, int idx)`
#[unsafe(no_mangle)]
pub extern "C" fn get_user_cmd_flags(_xp: *mut c_void, idx: i32) -> *mut u8 {
    reovim_get_user_cmd_flags(idx)
}

/// `char *get_user_cmd_nargs(expand_T *xp, int idx)`
#[unsafe(no_mangle)]
pub extern "C" fn get_user_cmd_nargs(_xp: *mut c_void, idx: i32) -> *mut u8 {
    reovim_get_user_cmd_nargs(idx)
}

/// `char *get_user_cmd_complete(expand_T *xp, int idx)`
///
/// # Safety
/// Arguments follow the C contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_user_cmd_complete(_xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_get_user_cmd_complete(idx, &raw const reovim_user_command_host) }
}

/// `char *cmdcomplete_type_to_str(int expand, const char *compl_arg)`
///
/// # Safety
/// Arguments follow the C contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cmdcomplete_type_to_str(expand: i32, compl_arg: *const u8) -> *mut u8 {
    unsafe {
        reovim_cmdcomplete_type_to_str(expand, compl_arg, &raw const reovim_user_command_host)
    }
}

/// `int cmdcomplete_str_to_type(const char *complete_str)`
///
/// # Safety
/// Arguments follow the C contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cmdcomplete_str_to_type(complete_str: *const u8) -> i32 {
    unsafe { reovim_cmdcomplete_str_to_type(complete_str, &raw const reovim_user_command_host) }
}

/// `int parse_addr_type_arg(char *value, int vallen, cmd_addr_T *addr_type_arg)`
///
/// # Safety
/// Arguments follow the C contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn parse_addr_type_arg(
    value: *mut u8,
    vallen: i32,
    addr_type_arg: *mut i32,
) -> i32 {
    unsafe {
        reovim_parse_addr_type_arg(
            value,
            vallen,
            addr_type_arg,
            &raw const reovim_attribute_host,
        )
    }
}

/// `int parse_compl_arg(const char *value, int vallen, int *complp, uint32_t *argt,
/// char **compl_arg)`
///
/// # Safety
/// Arguments follow the C contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn parse_compl_arg(
    value: *const u8,
    vallen: i32,
    complp: *mut i32,
    argt: *mut u32,
    compl_arg: *mut *mut u8,
) -> i32 {
    unsafe {
        reovim_parse_compl_arg(
            value,
            vallen,
            complp,
            argt,
            compl_arg,
            &raw const reovim_attribute_host,
        )
    }
}

/// `char *uc_validate_name(char *name)`
///
/// # Safety
/// `name` is a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uc_validate_name(name: *mut u8) -> *mut u8 {
    unsafe { reovim_uc_validate_name(name) }
}

/// `int uc_add_command(char *name, size_t name_len, const char *rep, uint32_t argt,
/// int64_t def, int flags, int context, char *compl_arg, LuaRef compl_luaref,
/// LuaRef preview_luaref, cmd_addr_T addr_type, LuaRef luaref, bool force)`
///
/// # Safety
/// Arguments follow the C contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn uc_add_command(
    name: *mut u8,
    name_len: usize,
    rep: *const u8,
    argt: u32,
    def: i64,
    flags: i32,
    context: i32,
    compl_arg: *mut u8,
    compl_luaref: i32,
    preview_luaref: i32,
    addr_type: i32,
    luaref: i32,
    force: bool,
) -> i32 {
    unsafe {
        reovim_uc_add_command(
            name,
            name_len,
            rep,
            argt,
            def,
            flags,
            context,
            compl_arg,
            compl_luaref,
            preview_luaref,
            addr_type,
            luaref,
            force,
            &raw const reovim_registry_host,
        )
    }
}

/// `void ex_command(exarg_T *eap)`
///
/// # Safety
/// `eap` is a valid `exarg_T`.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_command(eap: *mut c_void) {
    unsafe {
        reovim_ex_command(
            load(eap, EA_ARG),
            load::<i32>(eap, EA_FORCEIT) != 0,
            &raw const reovim_definition_host,
        )
    }
}

/// `void ex_comclear(exarg_T *eap)`
///
/// # Safety
/// The registry is initialized.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_comclear(_eap: *mut c_void) {
    unsafe { reovim_ex_comclear(&raw const reovim_registry_host) }
}

/// `void free_ucmd(ucmd_T *cmd)`
///
/// # Safety
/// `cmd` is a valid `ucmd_T`.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn free_ucmd(cmd: *mut Command) {
    unsafe { reovim_free_ucmd(cmd, &raw const reovim_registry_host) }
}

/// `void uc_clear(garray_T *gap)`
///
/// # Safety
/// `gap` is a valid array of `ucmd_T`.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn uc_clear(gap: *mut GArray) {
    unsafe { reovim_uc_clear(gap, &raw const reovim_registry_host) }
}

/// `void ex_delcommand(exarg_T *eap)`
///
/// # Safety
/// `eap` is a valid `exarg_T`.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_delcommand(eap: *mut c_void) {
    unsafe { reovim_ex_delcommand(load(eap, EA_ARG), &raw const reovim_registry_host) }
}

/// `bool uc_split_args_iter(const char *arg, size_t arglen, size_t *end, char *buf,
/// size_t *len)`
///
/// # Safety
/// Arguments follow the C contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uc_split_args_iter(
    arg: *const u8,
    arglen: usize,
    end: *mut usize,
    buf: *mut u8,
    len: *mut usize,
) -> bool {
    unsafe { reovim_uc_split_args_iter(arg, arglen, end, buf, len) }
}

/// `size_t uc_nargs_upper_bound(const char *arg, size_t arglen)`
///
/// # Safety
/// `arg` points to `arglen` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uc_nargs_upper_bound(arg: *const u8, arglen: usize) -> usize {
    unsafe { reovim_uc_nargs_upper_bound(arg, arglen) }
}

/// `size_t add_win_cmd_modifiers(char *buf, const cmdmod_T *cmod, bool *multi_mods)`
///
/// # Safety
/// Arguments follow the C contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn add_win_cmd_modifiers(
    buf: *mut u8,
    cmod: *const c_void,
    multi_mods: *mut bool,
) -> usize {
    unsafe {
        let state = modifiers(cmod);
        reovim_add_win_cmd_modifiers(buf, &state, multi_mods, &raw const reovim_modifier_host)
    }
}

/// `size_t uc_mods(char *buf, const cmdmod_T *cmod, bool quote)`
///
/// # Safety
/// Arguments follow the C contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uc_mods(buf: *mut u8, cmod: *const c_void, quote: bool) -> usize {
    unsafe {
        let state = modifiers(cmod);
        reovim_uc_mods(buf, &state, quote, &raw const reovim_modifier_host)
    }
}

/// `int do_ucmd(exarg_T *eap, bool preview)`
///
/// # Safety
/// `eap` is a valid `exarg_T` naming a user command.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn do_ucmd(eap: *mut c_void, preview: bool) -> i32 {
    unsafe { reovim_do_ucmd(eap, preview, &raw const reovim_execution_host) }
}

/// `Dict commands_array(buf_T *buf, Arena *arena)`
///
/// # Safety
/// Arguments follow the C contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn commands_array(buf: *mut c_void, arena: *mut c_void) -> ApiDict {
    unsafe { reovim_commands_array(buf, arena) }
}
