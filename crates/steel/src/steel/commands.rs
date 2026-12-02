//! Vimscript entry points for the embedded Steel engine.

use core::ffi::c_void;
use std::ffi::CStr;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use crate::command::{ex_cmds_retired::retired_check_secure, ranges::Exarg};
use crate::storage::memline::native as memline;
use crate::value::Value;
use crate::value::expression::evaluator::funcs_retired::Data;

use super::convert::{bytes_to_steel_text, steel_str_to_bytes};
use super::{SteelErr, SteelVal, object_to_steel, runtime};

fn report_result(run: impl FnOnce() -> Result<(), SteelErr>) {
    if let Err(error) =
        crate::script::catch_panic(run).unwrap_or_else(|error| Err(runtime::generic(error)))
    {
        super::report(&error);
    }
}

fn source_text(bytes: &[u8]) -> Result<&str, SteelErr> {
    core::str::from_utf8(bytes).map_err(|_| runtime::generic("Steel source is not valid UTF-8"))
}

// SAFETY: called with a live Exarg on the main thread. The argument and getter
// remain valid while the shared script reader consumes the command or here-document.
pub(crate) unsafe extern "C-unwind" fn ex_steel(eap: *mut Exarg) {
    report_result(|| {
        // SAFETY: Ex dispatch owns eap and any live buffer throughout the read.
        let source = unsafe {
            if *(*eap).arg == 0 && (*eap).skip == 0 {
                if (*eap).addr_count == 0 {
                    return Err(runtime::generic("Argument required"));
                }
                let buffer = current_buffer();
                let mut code = Vec::new();
                for line in (*eap).line1.max(1)..=(*eap).line2 {
                    code.extend_from_slice(
                        CStr::from_ptr(memline::ml_get_buf(buffer, line).cast()).to_bytes(),
                    );
                    code.push(b'\n');
                }
                code
            } else {
                let mut length = 0;
                let code =
                    crate::completion::ex_getln_retired::c_script_get(eap.cast(), &raw mut length);
                if code.is_null() {
                    return Ok(());
                }
                let text = CStr::from_ptr(code.cast()).to_bytes().to_vec();
                crate::allocation::xfree(code.cast());
                text
            }
        };
        // SAFETY: the editor thread owns the sandbox and secure-mode state.
        if unsafe { retired_check_secure() } {
            return Ok(());
        }
        let text = source_text(&source)?;
        if let Some(expression) = text.strip_prefix('=') {
            let value = super::eval_str(expression)?;
            // SAFETY: the editor message API consumes the borrowed bytes synchronously.
            unsafe { crate::message::smsg_bytes(0, value.to_string().as_bytes()) };
        } else {
            super::eval_str(text)?;
        }
        Ok(())
    });
}

// SAFETY: called with a live Exarg and its NUL-terminated file argument.
pub(crate) unsafe extern "C-unwind" fn ex_steelfile(eap: *mut Exarg) {
    report_result(|| {
        // SAFETY: the editor thread owns secure-mode state and the live argument.
        let name = unsafe {
            if retired_check_secure() {
                return Ok(());
            }
            CStr::from_ptr((*eap).arg.cast()).to_bytes()
        };
        super::eval_file(Path::new(std::ffi::OsStr::from_bytes(name)))
    });
}

// SAFETY: read the current buffer pointer only on the editor thread.
unsafe fn current_buffer() -> *mut c_void {
    // SAFETY: curbuf is the editor's active buffer slot.
    unsafe { *(&raw const crate::startup::globals_retired::curbuf).cast::<*mut c_void>() }
}

// SAFETY: buffer must be the live current buffer or the original buffer when it
// still equals curbuf.
const BUFFER_LINE_COUNT: usize = 8;

unsafe fn line_count(buffer: *mut c_void) -> i32 {
    // SAFETY: the pinned buffer ABI places ml_line_count at this offset.
    unsafe { *buffer.byte_add(BUFFER_LINE_COUNT).cast::<i32>() }
}

// SAFETY: dispatch provides a validated Ex range and a live command argument.
pub(crate) unsafe extern "C-unwind" fn ex_steeldo(eap: *mut Exarg) {
    report_result(|| {
        // SAFETY: load the range and copy the command before entering Steel.
        let (first, last, code) = unsafe {
            if retired_check_secure() {
                return Ok(());
            }
            (
                (*eap).line1,
                (*eap).line2,
                CStr::from_ptr((*eap).arg.cast()).to_bytes().to_vec(),
            )
        };
        // SAFETY: this runs on the editor thread with a live buffer and validated Ex bounds.
        if unsafe { crate::storage::undo::retired::entry_u_save(first - 1, last + 1) } == 0 {
            return Err(runtime::generic("cannot save undo information"));
        }
        let body = source_text(&code)?;
        let function = super::eval_str(&format!("(lambda (line linenr)\n{body}\n)"))?;
        // SAFETY: this runs on the editor thread.
        let original = unsafe { current_buffer() };
        let result = (|| {
            for number in first.max(1)..=last {
                // SAFETY: buffers are checked after every call into Steel, and
                // this borrowed line is copied into an owned Steel value.
                let (line, old_len) = unsafe {
                    if current_buffer() != original || number > line_count(original) {
                        break;
                    }
                    let text = CStr::from_ptr(memline::ml_get_buf(original, number).cast());
                    let line = text
                        .to_str()
                        .map_err(|_| runtime::generic("buffer line is not valid UTF-8"))?;
                    (SteelVal::StringV(line.into()), text.to_bytes().len())
                };
                let value = runtime::call_value(
                    function.clone(),
                    vec![line, SteelVal::IntV(number as isize)],
                )?;
                let mut new = match value {
                    SteelVal::StringV(text) => text.as_bytes().to_vec(),
                    SteelVal::IntV(_) | SteelVal::NumV(_) => value.to_string().into_bytes(),
                    _ => continue,
                };
                // SAFETY: after Steel returns, verify the buffer and line again
                // before replacing memline storage. The replacement bytes stay live until copied.
                unsafe {
                    if current_buffer() != original || number > line_count(original) {
                        break;
                    }
                    for byte in &mut new {
                        if *byte == 0 {
                            *byte = b'\n';
                        }
                    }
                    let new_len = new.len();
                    if memline::ml_replace_len(number, new.as_mut_ptr(), new_len, true) == 0 {
                        return Err(runtime::generic("could not replace buffer line"));
                    }
                    crate::storage::change::retired::inserted_bytes(
                        number,
                        0,
                        old_len as i32,
                        new_len as i32,
                    );
                }
            }
            Ok(())
        })();
        // SAFETY: recursive editor calls have returned and curwin is live.
        unsafe {
            crate::cursor::reovim_check_cursor(
                *(&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>(),
                (&raw const crate::cursor::retired::reovim_cursor_host)
                    .cast::<crate::cursor::CursorHost>(),
            );
            crate::screen::retired::redraw_curbuf_later(crate::value::window::UPDATE_INVALID);
        }
        result
    });
}

// SAFETY: builtin dispatch passes two argument slots (UNKNOWN for omitted
// input) and an initialized return slot on the editor thread.
pub(crate) unsafe extern "C" fn f_steeleval(args: *mut Value, ret: *mut Value, _: Data) {
    report_result(|| {
        // SAFETY: parser-owned values are valid through this conversion.
        let (source, input) = unsafe {
            if retired_check_secure() {
                return Ok(());
            }
            let mut scratch = [0; 65];
            let text = crate::value::reovim_tv_get_string_buf_chk(
                &raw const crate::value::typval_retired::reovim_value_host,
                args,
                scratch.as_mut_ptr(),
            );
            if text.is_null() {
                return Ok(());
            }
            let source = source_text(CStr::from_ptr(text.cast()).to_bytes())?;
            let input = args.add(1);
            let input = if (*input).kind == 0 {
                SteelVal::Void
            } else {
                read_typval_arg(input)?
            };
            (source.to_owned(), input)
        };
        let function = super::eval_str(&format!("(lambda (_A)\n{source}\n)"))?;
        let value = runtime::call_value(function, vec![input])?;
        // SAFETY: the caller still owns the output slot.
        unsafe { write_typval_result(value, ret) }
    });
}

type Registry = std::thread::LocalKey<core::cell::RefCell<std::collections::HashMap<String, i32>>>;

thread_local! {
    static EXPORTS: core::cell::RefCell<std::collections::HashMap<String, i32>> =
        core::cell::RefCell::default();
    /// `v:lua.<name>` calls the runtime's built-in plugins answer in Steel mode.
    /// Kept apart from [`EXPORTS`] so a user's `v:steel` name never shadows Lua.
    static LUA_OVERRIDES: core::cell::RefCell<std::collections::HashMap<String, i32>> =
        core::cell::RefCell::default();
}

/// A module can expose a private closure as `v:steel.Name` without creating a
/// global Steel binding. Replacing a name releases the old root.
fn export(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    register(&EXPORTS, "steel-export!", args)
}

/// The runtime's built-in plugins answer `v:lua.<name>` with a Steel procedure.
fn lua_override(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    register(&LUA_OVERRIDES, "lua-override!", args)
}

fn register(table: &'static Registry, who: &str, args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let name = match &args[0] {
        SteelVal::StringV(s) | SteelVal::SymbolV(s) => s.as_str(),
        _ => {
            return Err(runtime::generic(format!(
                "{who}: expected a string or symbol"
            )));
        }
    };
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'\''))
    {
        return Err(runtime::generic(format!(
            "{who}: invalid Vimscript function name"
        )));
    }
    if !args[1].is_function() {
        return Err(runtime::generic(format!("{who}: expected a procedure")));
    }
    let id = super::register_ref(args[1].clone())?;
    if let Some(old) = table.with_borrow_mut(|names| names.insert(name.to_owned(), id)) {
        super::free_ref(old);
    }
    Ok(SteelVal::Void)
}

pub(super) fn clear_exports() {
    // Runtime shutdown clears the root table immediately after this.
    EXPORTS.with_borrow_mut(|exports| exports.clear());
    LUA_OVERRIDES.with_borrow_mut(|overrides| overrides.clear());
    NOTIFY_HANDLER.set(None);
}

thread_local! {
    /// Root of the procedure given to `set-notify-handler!` (`rvim/notify`).
    static NOTIFY_HANDLER: core::cell::Cell<Option<i32>> = const { core::cell::Cell::new(None) };
    static NOTIFY_RUNNING: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

/// `(steel-notify-handler! proc-or-#f)`: the procedure every `nvim_notify` call goes to.
fn set_notify_handler(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let new = if args[0].is_function() {
        Some(super::register_ref(args[0].clone())?)
    } else {
        None
    };
    if let Some(old) = NOTIFY_HANDLER.replace(new) {
        super::free_ref(old);
    }
    Ok(SteelVal::Void)
}

/// Calls the registered handler with `args` under the reentrancy flag. `None` when no
/// handler is set or one is already running, so a handler that notifies again gets the
/// default notify instead of recursing.
fn call_notify_handler_with(args: Vec<SteelVal>) -> Option<Result<SteelVal, SteelErr>> {
    let id = NOTIFY_HANDLER.get()?;
    if NOTIFY_RUNNING.replace(true) {
        return None;
    }
    struct Done;
    impl Drop for Done {
        fn drop(&mut self) {
            NOTIFY_RUNNING.set(false);
        }
    }
    let _done = Done;
    Some(super::call_ref_vec(id, args))
}

/// `nvim_notify` through the registered handler, called with `(msg level opts)`.
///
/// # Safety
/// `msg` and `opts` follow the API `String`/`Dict` contract for this call.
pub(crate) unsafe fn call_notify_handler(
    msg: crate::decoration::ApiString,
    level: i64,
    opts: crate::decoration::ApiDict,
) -> Option<Result<(), String>> {
    // SAFETY: the caller guarantees `msg` and `opts` are live API values.
    let args = unsafe {
        vec![
            super::convert::string_to_steel(msg),
            SteelVal::IntV(level as isize),
            super::convert::dict_to_steel(opts),
        ]
    };
    call_notify_handler_with(args)
        .map(|result| result.map(|_| ()).map_err(|err| runtime::error_text(&err)))
}

/// `(steel-notify-call msg level opts)`: Steel `notify` hands its arguments to the
/// handler unconverted (string levels, procedures in opts). `(list result)` when a
/// handler ran, `#f` otherwise.
fn notify_call(
    ctx: &mut steel::steel_vm::VmCore<'_>,
    args: &[SteelVal],
) -> Option<Result<SteelVal, SteelErr>> {
    // The handler runs on the suspended VM; without this the call is a nested evaluation.
    let _vm = super::push_vm_core(ctx);
    Some(match call_notify_handler_with(args.to_vec()) {
        Some(result) => result.map(|value| SteelVal::ListV(vec![value].into())),
        None => Ok(SteelVal::BoolV(false)),
    })
}

pub(super) fn module() -> steel::steel_vm::builtin::BuiltInModule {
    builtin_module("rvim/steel", "steel-export!", export)
}

/// Only `runtime/scm/rvim/builtin_plugins.scm` requires this module.
pub(super) fn lua_override_module() -> steel::steel_vm::builtin::BuiltInModule {
    builtin_module("rvim/%lua-override", "lua-override!", lua_override)
}

fn builtin_module(
    module_name: &'static str,
    name: &'static str,
    func: fn(&[SteelVal]) -> Result<SteelVal, SteelErr>,
) -> steel::steel_vm::builtin::BuiltInModule {
    use steel::steel_vm::builtin::{
        Arity, BuiltInFunctionType, BuiltInModule, NativeFunctionDefinition,
    };

    let mut module = BuiltInModule::new(module_name);
    module.register_native_fn_definition(NativeFunctionDefinition {
        name,
        aliases: &[],
        func: BuiltInFunctionType::Reference(func),
        arity: Arity::Exact(2),
        doc: None,
        is_const: false,
        signature: None,
    });
    crate::steel::api::register_native_rows(
        &mut module,
        &[
            (
                "steel-notify-handler!",
                &[],
                BuiltInFunctionType::Reference(set_notify_handler),
                Arity::Exact(1),
            ),
            (
                "steel-notify-call",
                &[],
                BuiltInFunctionType::Context(notify_call),
                Arity::Exact(3),
            ),
        ],
    );
    module
}

fn native_vsteel_dispatch(
    name: &str,
    args: &[crate::script::Object],
) -> Option<Result<crate::script::Object, String>> {
    match name {
        "rvim_lsp_tagfunc" => Some(crate::runtime_rs::lsp::buf::tagfunc(args)),
        "rvim_lsp_omnifunc" => Some(crate::runtime_rs::lsp::buf::omnifunc(args)),
        "rvim_lsp_formatexpr" => Some(crate::runtime_rs::lsp::buf::formatexpr(args)),
        _ => None,
    }
}

fn is_native_vsteel_function(name: &str) -> bool {
    matches!(
        name,
        "rvim_lsp_tagfunc" | "rvim_lsp_omnifunc" | "rvim_lsp_formatexpr"
    )
}

/// SAFETY: the dispatcher owns `argc` initialized arguments and the writable result.
pub(crate) unsafe fn call_named(name: &[u8], args: *mut Value, argc: i32, ret: *mut Value) {
    report_result(|| {
        // SAFETY: this dispatch runs on the editor thread.
        if unsafe { retired_check_secure() } {
            return Ok(());
        }
        let fn_name = source_text(name)?;
        if is_native_vsteel_function(fn_name) {
            // SAFETY: caller owns `argc` initialized arguments and writable `ret`.
            let objs: Vec<crate::script::Object> = (0..argc)
                .map(|i| unsafe { crate::api::converter::script_arg(args.add(i as usize)) })
                .collect();
            if let Some(res) = native_vsteel_dispatch(fn_name, &objs) {
                let obj = res.map_err(runtime::generic)?;
                // SAFETY: caller owns `ret`.
                unsafe { crate::api::converter::script_result(&obj, ret) };
                return Ok(());
            }
        }
        if fn_name.starts_with("rvim_ft_") {
            super::ensure_builtin_ftplugins_loaded();
        }
        if argc == 0 {
            let exported = EXPORTS
                .with_borrow(|exports| exports.get(fn_name).and_then(|&id| super::ref_value(id)));
            let result = match exported {
                Some(function) => {
                    if !function.is_function() {
                        return Err(runtime::generic(format!(
                            "v:steel.{fn_name} is not a procedure"
                        )));
                    }
                    runtime::call_value_0(function)?
                }
                None => runtime::call_named_zero_args(fn_name)?,
            };
            // SAFETY: caller owns writable `ret`.
            return unsafe { write_typval_result(result, ret) };
        }
        let function = named_function(fn_name)?;
        // SAFETY: arguments remain valid until the synchronous editor call returns.
        unsafe { call_typvals(function, args, argc, ret) }
    });
}

fn named_function(name: &str) -> Result<SteelVal, SteelErr> {
    let exported =
        EXPORTS.with_borrow(|exports| exports.get(name).and_then(|&id| super::ref_value(id)));
    let value = match exported {
        Some(value) => value,
        None => runtime::global(name)?,
    };
    if value.is_function() {
        Ok(value)
    } else {
        Err(runtime::generic(format!(
            "v:steel.{name} is not a procedure"
        )))
    }
}

/// The Steel procedure that answers `v:lua.<name>`, if a built-in plugin
/// registered one with `lua-override!`.
pub(crate) fn lua_override_for(name: &[u8]) -> Option<SteelVal> {
    if matches!(
        name,
        b"require'vim.ui.clipboard.osc52'.copy"
            | b"require'vim.ui.clipboard.osc52'.paste"
            | b"vim.version.parse"
            | b"vim.version.lt"
    ) {
        super::ensure_builtin_plugins_loaded();
    }
    let name = std::str::from_utf8(name).ok()?;
    LUA_OVERRIDES.with_borrow(|overrides| overrides.get(name).and_then(|&id| super::ref_value(id)))
}

/// SAFETY: the dispatcher owns `argc` initialized arguments and the writable result.
pub(crate) unsafe fn call_function(
    function: SteelVal,
    args: *mut Value,
    argc: i32,
    ret: *mut Value,
) {
    report_result(|| {
        // SAFETY: this dispatch runs on the editor thread.
        if unsafe { retired_check_secure() } {
            return Ok(());
        }
        // SAFETY: arguments remain valid until the synchronous editor call returns.
        unsafe { call_typvals(function, args, argc, ret) }
    });
}

pub(crate) fn function_exists(name: &[u8]) -> bool {
    if let Ok(fn_name) = source_text(name)
        && is_native_vsteel_function(fn_name)
    {
        return true;
    }
    runtime::is_initialized() && source_text(name).and_then(named_function).is_ok()
}

/// SAFETY: caller owns writable `ret`.
unsafe fn write_typval_result(result: SteelVal, ret: *mut Value) -> Result<(), SteelErr> {
    // SAFETY: caller owns writable `ret`.
    unsafe {
        if let SteelVal::StringV(text) = result {
            let bytes = steel_str_to_bytes(text.as_str());
            *ret = crate::value::decode::reovim_decode_string(
                crate::api::helpers::helpers_hf::decode(),
                bytes.as_ptr(),
                bytes.len(),
                false,
                false,
            );
        } else {
            let result = super::callbacks::steel_to_object_with_literals(&result, |text| {
                bytes_to_steel_text(text.as_bytes()).into_owned()
            })?;
            crate::api::converter::script_result_with_strings(&result, ret, steel_str_to_bytes);
        }
    }
    Ok(())
}

/// SAFETY: caller owns a live editor typval `arg` on the main thread.
unsafe fn read_typval_arg(arg: *mut Value) -> Result<SteelVal, SteelErr> {
    // SAFETY: caller keeps `arg` live through the copying conversion.
    let arg = unsafe {
        crate::api::converter::script_arg_with_strings(arg, |bytes| {
            bytes_to_steel_text(bytes).into_owned()
        })
    };
    object_to_steel(&arg)
}

/// SAFETY: arguments and result follow the Vimscript function call contract.
unsafe fn call_typvals(
    function: SteelVal,
    args: *mut Value,
    argc: i32,
    ret: *mut Value,
) -> Result<(), SteelErr> {
    // SAFETY: the caller owns all argument slots and the writable return slot.
    unsafe {
        let result = if argc == 0 {
            runtime::call_value_0(function)?
        } else {
            let values = (0..argc)
                .map(|i| read_typval_arg(args.add(i as usize)))
                .collect::<Result<Vec<_>, _>>()?;
            runtime::call_value(function, values)?
        };
        write_typval_result(result, ret)
    }
}
