//! Third API binding renderer for Steel (`BuiltInModule "rvim/api"`).
//!
//! Consumes the shared `ApiDispatchModel` and `DirectSymbolIndex` from `api_dispatch.rs`
//! to emit typed `#[context]` Steel builtins (`steel_api_<name>`) mirroring `nlua_api_*`
//! without intermediate `ApiArray`/`ApiObject` boxing.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::api_dispatch::{
    ApiDispatchModel, ApiFunction, c_api_type_to_rust, escape_rust_cstr,
    render_extern_header_with_resolver,
};
use super::c_grammar::real_type;
use super::symbol_resolver::DirectSymbolIndex;

/// Returns the ordered list of API function names emitted into `"rvim/api"`.
#[allow(dead_code)]
pub fn steel_api_function_names(model: &ApiDispatchModel) -> Vec<&str> {
    model
        .functions
        .iter()
        .filter(|f| f.lua || f.name.starts_with("_vim"))
        .map(|f| f.name.as_str())
        .collect()
}

/// Renders `steel_api_bindings.rs` without direct-symbol resolution (fallback/tests).
#[allow(dead_code)]
pub fn render_steel_api_bindings_rs(model: &ApiDispatchModel) -> String {
    render_steel_api_bindings_rs_with_resolver(model, &DirectSymbolIndex::empty())
}

/// Pure read-only leaf APIs that never re-enter script callbacks, so they can use
/// `BuiltInFunctionType::Reference` and skip `push_vm_core(ctx)` overhead.
fn is_non_reentrant_leaf(api_name: &str) -> bool {
    matches!(
        api_name,
        "nvim_get_current_buf"
            | "nvim_get_current_win"
            | "nvim_buf_line_count"
            | "nvim_buf_is_valid"
            | "nvim_buf_is_loaded"
            | "nvim_win_is_valid"
            | "nvim_win_get_buf"
            | "nvim_win_get_cursor"
            | "nvim_get_mode"
            | "nvim_strwidth"
            | "nvim_get_option_value"
            | "nvim_buf_get_lines"
    )
}

/// Renders `steel_api_bindings.rs` with `DirectSymbolIndex` direct Rust calls where available.
pub fn render_steel_api_bindings_rs_with_resolver(
    model: &ApiDispatchModel,
    resolver: &DirectSymbolIndex,
) -> String {
    let mut code = String::from(
        "#[cold]\n\
         #[inline(never)]\n\
         fn steel_api_arity_err(nargs: usize) -> SteelErr {\n\
         \x20   let plural = if nargs == 1 { \"\" } else { \"s\" };\n\
         \x20   SteelErr::new(ErrorKind::ArityMismatch, format!(\"Expected {nargs} argument{plural}\"))\n\
         }\n\
         #[cold]\n\
         #[inline(never)]\n\
         fn steel_api_fast_err(api_name: &'static str) -> SteelErr {\n\
         \x20   SteelErr::new(\n\
         \x20       ErrorKind::Generic,\n\
         \x20       format!(\"E5560: {api_name} must not be called in a fast event context\"),\n\
         \x20   )\n\
         }\n\
         #[cold]\n\
         #[inline(never)]\n\
         fn steel_api_panic_err(api_name: &'static str) -> SteelErr {\n\
         \x20   SteelErr::new(ErrorKind::Generic, format!(\"internal panic in {api_name}\"))\n\
         }\n\
         type SteelApiBody = unsafe fn(&[SteelVal], *mut Arena, &mut ApiError, &mut *const u8) -> SteelVal;\n\
         type SteelApiResBody = unsafe fn(&[SteelVal], *mut Arena, &mut ApiError, &mut *const u8) -> Result<SteelVal, SteelErr>;\n\
         #[inline(never)]\n\
         fn run_steel_api_inner(\n\
         \x20   api_name: &'static str,\n\
         \x20   args: &[SteelVal],\n\
         \x20   flags: u32,\n\
         \x20   body: Option<SteelApiBody>,\n\
         \x20   res_body: Option<SteelApiResBody>,\n\
         ) -> Result<SteelVal, SteelErr> {\n\
         \x20   let nargs = (flags & 0xff) as usize;\n\
         \x20   let fast = (flags & 0x100) != 0;\n\
         \x20   let textlock_mode = ((flags >> 9) & 0x3) as u8;\n\
         \x20   std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {\n\
         \x20       if args.len() != nargs {\n\
         \x20           return Err(steel_api_arity_err(nargs));\n\
         \x20       }\n\
         \x20       if !fast && !crate::steel::is_deferred_safe() {\n\
         \x20           return Err(steel_api_fast_err(api_name));\n\
         \x20       }\n\
         \x20       // SAFETY: Generated Neovim API wrapper runs on the main editor thread.\n\
         \x20       unsafe {\n\
         \x20           let mut err = ApiError {\n\
         \x20               kind: -1,\n\
         \x20               message: core::ptr::null_mut(),\n\
         \x20           };\n\
         \x20           let mut err_param: *const u8 = core::ptr::null();\n\
         \x20           if textlock_mode == 1 && text_locked() {\n\
         \x20               api_set_error(&mut err, 0, c\"%s\".as_ptr().cast(), get_text_locked_msg());\n\
         \x20               return Err(api_error_to_steel(&mut err, err_param));\n\
         \x20           } else if textlock_mode == 2\n\
         \x20               && (*(&raw const textlock).cast::<i32>() != 0 || expr_map_locked())\n\
         \x20           {\n\
         \x20               api_set_error(&mut err, 0, c\"%s\".as_ptr().cast(), (&raw const e_textlock).cast::<u8>());\n\
         \x20               return Err(api_error_to_steel(&mut err, err_param));\n\
         \x20           }\n\
         \x20           let mut arena = ArenaGuard::new();\n\
         \x20           if let Some(f) = body {\n\
         \x20               let val = f(args, arena.as_mut_ptr(), &mut err, &mut err_param);\n\
         \x20               if err.kind != -1 {\n\
         \x20                   return Err(api_error_to_steel(&mut err, err_param));\n\
         \x20               }\n\
         \x20               Ok(val)\n\
         \x20           } else if let Some(f) = res_body {\n\
         \x20               let out = f(args, arena.as_mut_ptr(), &mut err, &mut err_param);\n\
         \x20               if err.kind != -1 {\n\
         \x20                   return Err(api_error_to_steel(&mut err, err_param));\n\
         \x20               }\n\
         \x20               out\n\
         \x20           } else {\n\
         \x20               Ok(SteelVal::Void)\n\
         \x20           }\n\
         \x20       }\n\
         \x20   }))\n\
         \x20   .unwrap_or_else(|_| Err(steel_api_panic_err(api_name)))\n\
         }\n\
         #[inline(never)]\n\
         fn run_steel_api_ref(\n\
         \x20   api_name: &'static str,\n\
         \x20   args: &[SteelVal],\n\
         \x20   flags: u32,\n\
         \x20   body: SteelApiBody,\n\
         ) -> Result<SteelVal, SteelErr> {\n\
         \x20   run_steel_api_inner(api_name, args, flags, Some(body), None)\n\
         }\n\
         #[inline(never)]\n\
         fn run_steel_api_ctx(\n\
         \x20   ctx: &mut VmCore<'_>,\n\
         \x20   api_name: &'static str,\n\
         \x20   args: &[SteelVal],\n\
         \x20   flags: u32,\n\
         \x20   body: SteelApiBody,\n\
         ) -> Option<Result<SteelVal, SteelErr>> {\n\
         \x20   let _vm_guard = crate::steel::push_vm_core(ctx);\n\
         \x20   Some(run_steel_api_inner(api_name, args, flags, Some(body), None))\n\
         }\n\
         #[inline(never)]\n\
         fn run_steel_api_ctx_res(\n\
         \x20   ctx: &mut VmCore<'_>,\n\
         \x20   api_name: &'static str,\n\
         \x20   args: &[SteelVal],\n\
         \x20   flags: u32,\n\
         \x20   body: SteelApiResBody,\n\
         ) -> Option<Result<SteelVal, SteelErr>> {\n\
         \x20   let _vm_guard = crate::steel::push_vm_core(ctx);\n\
         \x20   Some(run_steel_api_inner(api_name, args, flags, None, Some(body)))\n\
         }\n",
    );
    let mut extern_fns: BTreeMap<String, (Vec<String>, String)> = BTreeMap::new();
    let mut registered: Vec<(String, String, usize, bool)> = Vec::new();

    for f in &model.functions {
        if !(f.lua || f.name.starts_with("_vim")) {
            continue;
        }
        let fn_name = format!("steel_api_{}", f.name);
        let is_ref = is_non_reentrant_leaf(&f.name);
        registered.push((fn_name.clone(), f.name.clone(), f.parameters.len(), is_ref));
        emit_steel_api_fn(&mut code, &fn_name, f, &mut extern_fns, is_ref);
    }

    writeln!(
        code,
        "pub(crate) fn build_api_module() -> BuiltInModule {{\n\
         \x20   const DEFS: &[(&str, BuiltInFunctionType, usize)] = &["
    )
    .unwrap();
    for (binding, api, nargs, is_ref) in &registered {
        let fn_kind = if *is_ref { "Reference" } else { "Context" };
        writeln!(
            code,
            "        (\"{api}\", BuiltInFunctionType::{fn_kind}({binding}), {nargs}),"
        )
        .unwrap();
    }
    code.push_str(
        "    ];\n\
         \x20   let mut module = BuiltInModule::new(\"rvim/api\");\n\
         \x20   for &(name, func, nargs) in DEFS {\n\
         \x20       module.register_native_fn_definition(NativeFunctionDefinition {\n\
         \x20           name,\n\
         \x20           aliases: &[],\n\
         \x20           func,\n\
         \x20           arity: Arity::Exact(nargs),\n\
         \x20           doc: None,\n\
         \x20           is_const: false,\n\
         \x20           signature: None,\n\
         \x20       });\n\
         \x20   }\n\
         \x20   module\n\
         }\n",
    );

    let header = render_extern_header_with_resolver(&extern_fns, resolver);
    format!("{header}{code}")
}

fn emit_steel_api_fn(
    code: &mut String,
    fn_name: &str,
    f: &ApiFunction,
    extern_fns: &mut BTreeMap<String, (Vec<String>, String)>,
    is_ref: bool,
) {
    let api_name = &f.name;
    let direct_buffer_lines = api_name == "nvim_buf_get_lines";
    let borrowed_buffer_lines = api_name == "nvim_buf_set_lines";
    let direct_context_call = matches!(api_name.as_str(), "nvim_buf_call" | "nvim_win_call");
    let nargs = f.parameters.len();

    enum ArgKind {
        KeyDict {
            idx: usize,
            kty: String,
        },
        Scalar {
            idx: usize,
            rust_ty: String,
            conv_fn: &'static str,
            takes_arena: bool,
            err_param: String,
        },
    }

    let mut arg_kinds = Vec::with_capacity(nargs);
    for (i, (raw_ty, param_name)) in f.parameters.iter().enumerate() {
        let pt = real_type(raw_ty, false);
        if pt.starts_with("KeyDict_") {
            arg_kinds.push(ArgKind::KeyDict { idx: i, kty: pt });
        } else {
            let (conv_fn, takes_arena) = match pt.as_str() {
                "Boolean" => ("steel_to_bool", false),
                "Integer" => ("steel_to_integer", false),
                "Float" => ("steel_to_float", false),
                "Buffer" | "Window" | "Tabpage" => ("steel_to_handle", false),
                "LuaRef" => ("steel_to_callback_ref", false),
                "String" => ("steel_to_string", true),
                "Array" if borrowed_buffer_lines && param_name == "replacement" => {
                    ("crate::steel::convert::steel_to_line_array", true)
                }
                "Array" => ("steel_to_array", true),
                "Dict" => ("steel_to_dict", true),
                "Object" => ("steel_to_object", true),
                other => {
                    panic!("unsupported Steel API parameter type: {other:?} (from {raw_ty:?})")
                }
            };
            arg_kinds.push(ArgKind::Scalar {
                idx: i,
                rust_ty: c_api_type_to_rust(raw_ty),
                conv_fn,
                takes_arena,
                err_param: param_name.clone(),
            });
        }
    }

    // Build extern signature & Rust call args (matches `nlua_api_*` ABI).
    let mut extern_params = Vec::new();
    let mut rust_call_args = Vec::new();
    if f.receives_channel_id {
        extern_params.push("u64".to_owned());
        rust_call_args.push(
            if api_name == "nvim_buf_attach" {
                "crate::api::buffer::STEEL_BUF_ATTACH_CHANNEL"
            } else {
                "LUA_INTERNAL_CALL"
            }
            .to_owned(),
        );
    }
    for (i, (raw_ty, _)) in f.parameters.iter().enumerate() {
        let pt = real_type(raw_ty, false);
        if pt.starts_with("KeyDict_") {
            extern_params.push(format!("*mut {pt}"));
            rust_call_args.push(format!("&mut arg{i}"));
        } else {
            extern_params.push(c_api_type_to_rust(raw_ty));
            rust_call_args.push(format!("arg{i}"));
        }
    }
    if f.receives_arena {
        extern_params.push("*mut Arena".to_owned());
        rust_call_args.push("arena".to_owned());
    }
    if f.has_lua_imp {
        extern_params.push("*mut State".to_owned());
        // Pass null `lstate`: `nvim_buf_get_lines`/`nvim_buf_get_text` populate the
        // `Arena`-backed `ApiArray` identically to RPC when `lstate` is null.
        rust_call_args.push("core::ptr::null_mut()".to_owned());
    }
    if f.can_fail {
        extern_params.push("*mut ApiError".to_owned());
        rust_call_args.push("err".to_owned());
    }

    let ret_rust_ty = c_api_type_to_rust(&f.return_type);
    if !direct_buffer_lines && !borrowed_buffer_lines && !direct_context_call {
        extern_fns
            .entry(api_name.clone())
            .or_insert((extern_params, ret_rust_ty.clone()));
    }

    let textlock_mode: u8 = if f.textlock {
        1
    } else if f.textlock_allow_cmdwin {
        2
    } else {
        0
    };
    let flags: u32 = (nargs as u32) | (u32::from(f.fast) << 8) | (u32::from(textlock_mode) << 9);
    let body_name = format!("body_{fn_name}");
    if is_ref {
        writeln!(
            code,
            "fn {fn_name}(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {{\n\
             \x20   run_steel_api_ref(\"{api_name}\", args, {flags}, {body_name})\n\
             }}\n\
             #[allow(unused_variables, unused_mut, unused_assignments)]\n\
             unsafe fn {body_name}(args: &[SteelVal], arena: *mut Arena, err: &mut ApiError, err_param: &mut *const u8) -> SteelVal {{\n\
             \x20   unsafe {{"
        )
        .unwrap();
    } else if direct_context_call {
        writeln!(
            code,
            "fn {fn_name}(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal, SteelErr>> {{\n\
             \x20   run_steel_api_ctx_res(ctx, \"{api_name}\", args, {flags}, {body_name})\n\
             }}\n\
             #[allow(unused_variables, unused_mut, unused_assignments)]\n\
             unsafe fn {body_name}(args: &[SteelVal], arena: *mut Arena, err: &mut ApiError, err_param: &mut *const u8) -> Result<SteelVal, SteelErr> {{\n\
             \x20   unsafe {{"
        )
        .unwrap();
    } else {
        writeln!(
            code,
            "fn {fn_name}(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal, SteelErr>> {{\n\
             \x20   run_steel_api_ctx(ctx, \"{api_name}\", args, {flags}, {body_name})\n\
             }}\n\
             #[allow(unused_variables, unused_mut, unused_assignments)]\n\
             unsafe fn {body_name}(args: &[SteelVal], arena: *mut Arena, err: &mut ApiError, err_param: &mut *const u8) -> SteelVal {{\n\
             \x20   unsafe {{"
        )
        .unwrap();
    }

    let early_ret = if direct_context_call {
        "Ok(SteelVal::Void)"
    } else {
        "SteelVal::Void"
    };

    for kind in &arg_kinds {
        match kind {
            ArgKind::KeyDict { idx, kty } => {
                let converter = match kty.as_str() {
                    "KeyDict_buf_attach" => "steel_to_buf_attach_keydict",
                    "KeyDict_keymap" => "steel_to_keymap_keydict",
                    _ => "steel_to_keydict",
                };
                writeln!(
                    code,
                    "        let mut arg{idx}: {kty} = core::mem::zeroed();\n\
                     \x20       {converter}(\n\
                     \x20           &args[{idx}],\n\
                     \x20           (&raw mut arg{idx}).cast(),\n\
                     \x20           {kty}_get_field,\n\
                     \x20           (err_param as *mut *const u8).cast(),\n\
                     \x20           arena,\n\
                     \x20           err,\n\
                     \x20       );\n\
                     \x20       if err.kind != -1 {{\n\
                     \x20           return {early_ret};\n\
                     \x20       }}"
                )
                .unwrap();
            }
            ArgKind::Scalar {
                idx,
                rust_ty,
                conv_fn,
                takes_arena,
                err_param,
            } => {
                if direct_context_call && *idx == 1 {
                    continue;
                }
                let arena_arg = if *takes_arena { "arena, " } else { "" };
                writeln!(
                    code,
                    "        let arg{idx}: {rust_ty} = {conv_fn}(&args[{idx}], {arena_arg}err);\n\
                     \x20       if err.kind != -1 {{\n\
                     \x20           *err_param = c\"{}\".as_ptr().cast();\n\
                     \x20           return {early_ret};\n\
                     \x20       }}",
                    escape_rust_cstr(err_param)
                )
                .unwrap();
                if matches!(
                    api_name.as_str(),
                    "nvim_create_user_command" | "nvim_buf_create_user_command"
                ) && *conv_fn == "steel_to_object"
                {
                    writeln!(
                        code,
                        "        let _command_callback = crate::script::api_object::script_ref_parts(&arg{idx})\n\
                         \x20           .map(|(_, id)| crate::script::ScriptFn::from_steel_ref(id));"
                    )
                    .unwrap();
                }
            }
        }
    }

    let callee = if borrowed_buffer_lines {
        "crate::api::buffer::entry_nvim_buf_set_lines"
    } else {
        api_name.as_str()
    };
    let call_expr = format!("{callee}({})", rust_call_args.join(", "));
    if direct_context_call {
        let helper = if api_name == "nvim_buf_call" {
            "buf_call_steel"
        } else {
            "win_call_steel"
        };
        writeln!(code, "        {helper}(arg0, &args[1])").unwrap();
    } else if direct_buffer_lines {
        code.push_str(
            "        crate::steel::buffer_lines::get_lines_steel(arg0, arg1, arg2, arg3, err)\n",
        );
    } else if ret_rust_ty == "()" {
        writeln!(code, "        {call_expr};\n        SteelVal::Void").unwrap();
    } else {
        writeln!(code, "        let ret = {call_expr};").unwrap();
        let ret_rt = real_type(&f.return_type, false);
        let convert_expr = if let Some(kname) = ret_rt.strip_prefix("KeyDict_") {
            format!(
                "keydict_to_steel((&raw const ret).cast(), (&raw const {kname}_table.0).cast::<Key>(), {kname}_table.0.len())"
            )
        } else {
            match ret_rt.as_str() {
                "Boolean" => "bool_to_steel(ret)".to_owned(),
                "Integer" => "integer_to_steel(ret)".to_owned(),
                "Float" => "float_to_steel(ret)".to_owned(),
                "Buffer" | "Window" | "Tabpage" => "handle_to_steel(ret)".to_owned(),
                "String" => "string_to_steel(ret)".to_owned(),
                "Array" => "array_to_steel(ret)".to_owned(),
                "Dict" => "dict_to_steel(ret)".to_owned(),
                "Object" => "object_to_steel(&ret)".to_owned(),
                other => panic!(
                    "unsupported Steel API return type: {other:?} (from {:?})",
                    f.return_type
                ),
            }
        };
        if f.ret_alloc {
            writeln!(
                code,
                "        if err.kind != -1 {{\n\
                 \x20           api_free_{}(ret);\n\
                 \x20           return SteelVal::Void;\n\
                 \x20       }}\n\
                 \x20       let out = {convert_expr};\n\
                 \x20       api_free_{}(ret);\n\
                 \x20       out",
                ret_rt.to_ascii_lowercase(),
                ret_rt.to_ascii_lowercase()
            )
            .unwrap();
        } else if matches!(
            api_name.as_str(),
            "nvim_get_keymap"
                | "nvim_buf_get_keymap"
                | "nvim_get_commands"
                | "nvim_buf_get_commands"
        ) {
            // These arena-backed results own their callback references.
            writeln!(
                code,
                "        if err.kind != -1 {{\n\
                 \x20           return SteelVal::Void;\n\
                 \x20       }}\n\
                 \x20       let out = {convert_expr};\n\
                 \x20       crate::api::helpers::entry_api_luarefs_free_{}(ret);\n\
                 \x20       out",
                ret_rt.to_ascii_lowercase()
            )
            .unwrap();
        } else {
            writeln!(
                code,
                "        if err.kind != -1 {{\n\
                 \x20           return SteelVal::Void;\n\
                 \x20       }}\n\
                 \x20       {convert_expr}"
            )
            .unwrap();
        }
    }

    code.push_str("    }\n}\n");
}
