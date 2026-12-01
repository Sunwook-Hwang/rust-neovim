//! User-command execution and substitution, preserving reentrant command lifetimes.
use super::expansion::{ExpansionState, reovim_uc_check_code};
use super::modifiers::CommandModifiers;
use super::registry::Command;
use super::user_context::usercmd_retired as retired;
use super::*;
use crate::ffi::libc_ext::strchr;
use crate::startup::globals_retired;
unsafe fn find(mut p: *mut u8, target: u8) -> *mut u8 {
    unsafe {
        for _ in 0..8 {
            let byte = *p;
            if byte == target {
                return p;
            }
            if byte == 0 {
                return ptr::null_mut();
            }
            p = p.add(1);
        }
        strchr(p, target as i32)
    }
}

unsafe fn state(eap: *mut c_void, cmd: *mut Command) -> ExpansionState {
    unsafe {
        let modifiers: *mut c_void = (&raw mut globals_retired::cmdmod).cast();
        ExpansionState {
            argument: load(eap, retired::EA_ARG),
            arguments: load(eap, retired::EA_ARGS),
            lengths: load(eap, retired::EA_ARGLENS),
            count: load(eap, retired::EA_ARGC),
            line1: load::<i32>(eap, retired::EA_LINE1) as i64,
            line2: load::<i32>(eap, retired::EA_LINE2) as i64,
            default: (*cmd).default,
            address_count: load(eap, retired::EA_ADDR_COUNT),
            register: load(eap, retired::EA_REGNAME),
            force: load::<i32>(eap, retired::EA_FORCEIT) != 0,
            single_argument: load::<u32>(eap, retired::EA_ARGT) & retired::ATTRIBUTE_MASKS[5] != 0,
            modifiers: CommandModifiers {
                flags: load(modifiers, retired::CMOD_FLAGS_AT),
                split: load(modifiers, retired::CMOD_SPLIT_AT),
                tab: load(modifiers, retired::CMOD_TAB_AT),
                verbose: load(modifiers, retired::CMOD_VERBOSE_AT),
            },
        }
    }
}
#[cfg(feature = "steel")]
fn steel_callback_modifiers(modifiers: &CommandModifiers) -> crate::script::Object {
    use crate::script::Object;

    let splits = retired::MODIFIER_SPLITS;
    let split = [
        ("aboveleft", splits[0]),
        ("belowright", splits[1]),
        ("topleft", splits[3]),
        ("botright", splits[2]),
    ]
    .into_iter()
    .find(|&(_, mask)| modifiers.split & mask != 0)
    .map_or("", |(name, _)| name);
    let names = [
        "browse",
        "confirm",
        "hide",
        "keepalt",
        "keepjumps",
        "keepmarks",
        "keeppatterns",
        "lockmarks",
        "noswapfile",
        "unsilent",
        "noautocmd",
        "sandbox",
        "silent",
        "emsg_silent",
    ];
    let mut values: Vec<_> = names
        .into_iter()
        .zip(retired::MODIFIER_FLAGS)
        .map(|(name, mask)| (name.to_owned(), Object::Bool(modifiers.flags & mask != 0)))
        .collect();
    values.extend([
        ("tab".into(), Object::Int(i64::from(modifiers.tab) - 1)),
        (
            "verbose".into(),
            Object::Int(i64::from(modifiers.verbose) - 1),
        ),
        ("split".into(), Object::Str(split.into())),
        (
            "vertical".into(),
            Object::Bool(modifiers.split & splits[4] != 0),
        ),
        (
            "horizontal".into(),
            Object::Bool(modifiers.split & splits[5] != 0),
        ),
    ]);
    Object::Dict(values)
}

#[cfg(feature = "steel")]
unsafe fn steel_options(
    name: *const u8,
    flags: u32,
    state: ExpansionState,
) -> crate::script::Object {
    use crate::script::Object;

    // SAFETY: the command parser owns the snapshot's strings and argument arrays.
    // Copy them before invoking a callback, which can delete or replace the command.
    unsafe {
        let text = |bytes: &[u8]| Object::Str(String::from_utf8_lossy(bytes).into_owned());
        let raw_args = bytes(state.argument);
        let extra = retired::ATTRIBUTE_MASKS[4];
        let single = retired::ATTRIBUTE_MASKS[5];
        let required = retired::ATTRIBUTE_MASKS[6];
        let fargs = if flags & single != 0 {
            if !raw_args.is_empty() || flags & required != 0 {
                vec![text(raw_args)]
            } else {
                Vec::new()
            }
        } else if !state.arguments.is_null() {
            (0..state.count)
                .map(|i| {
                    text(core::slice::from_raw_parts(
                        *state.arguments.add(i),
                        *state.lengths.add(i),
                    ))
                })
                .collect()
        } else {
            let mut fargs = Vec::new();
            let mut buffer = vec![0; raw_args.len()];
            let (mut end, mut size) = (0, 0);
            loop {
                let done = super::user::reovim_uc_split_args_iter(
                    state.argument,
                    raw_args.len(),
                    &mut end,
                    buffer.as_mut_ptr(),
                    &mut size,
                );
                if size != 0 {
                    fargs.push(text(&buffer[..size]));
                }
                if done {
                    break;
                }
            }
            fargs
        };
        let nargs = match (
            flags & extra != 0,
            flags & single != 0,
            flags & required != 0,
        ) {
            (false, _, _) => "0",
            (true, true, true) => "1",
            (true, true, false) => "?",
            (true, false, true) => "+",
            (true, false, false) => "*",
        };
        let mut mods = [0; 200];
        super::modifiers::reovim_uc_mods(mods.as_mut_ptr(), &state.modifiers, false);
        let register = [state.register as u8, 0];
        let count = if state.address_count > 0 {
            state.line2
        } else {
            state.default
        };
        Object::Dict(
            [
                ("name", text(bytes(name))),
                ("bang", Object::Bool(state.force)),
                ("line1", Object::Int(state.line1)),
                ("line2", Object::Int(state.line2)),
                ("args", text(raw_args)),
                ("fargs", Object::Array(fargs)),
                ("reg", text(bytes(register.as_ptr()))),
                ("range", Object::Int(i64::from(state.address_count))),
                ("count", Object::Int(count)),
                ("nargs", Object::Str(nargs.into())),
                ("mods", text(bytes(mods.as_ptr()))),
                ("smods", steel_callback_modifiers(&state.modifiers)),
            ]
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect(),
        )
    }
}

/// Run a Steel `preview(opts, ns, buf)` callback; like Lua, only 0, 1 or 2 count.
#[cfg(feature = "steel")]
unsafe fn steel_preview(id: i32, options: crate::script::Object) -> i32 {
    use crate::script::{Object, ScriptEngine};

    let buffer = unsafe { super::ex_getln_retired::c_cmdpreview_get_bufnr() };
    let arguments = [
        options,
        Object::Int(i64::from(unsafe {
            super::ex_getln_retired::c_cmdpreview_get_ns()
        })),
        if buffer == 0 {
            Object::Nil
        } else {
            Object::Int(i64::from(buffer))
        },
    ];
    match crate::script::call_ref(ScriptEngine::Steel, id, &arguments) {
        Ok(Object::Int(result @ 0..=2)) => result as i32,
        Ok(_) => 0,
        Err(error) => {
            crate::script::report_error("Steel preview callback", &error.message);
            0
        }
    }
}

/// # Safety
/// Native parser/command storage and services follow do_ucmd's original lifetime contract.
pub unsafe extern "C-unwind" fn reovim_do_ucmd(eap: *mut c_void, preview: bool) -> i32 {
    unsafe {
        let array = if load::<i32>(eap, retired::EA_CMDIDX) == retired::CMD_USER {
            &raw mut retired::ucmds
        } else {
            super::registry::local_commands()
        };
        let cmd = (*array)
            .data
            .cast::<Command>()
            .offset(load::<i32>(eap, retired::EA_USERIDX) as isize);
        if preview {
            #[cfg(feature = "steel")]
            if let Some(id) = crate::script::steel_keymap_ref((*cmd).preview_reference) {
                return steel_preview(
                    id,
                    steel_options((*cmd).name, (*cmd).flags, state(eap, cmd)),
                );
            }
            assert!((*cmd).preview_reference > 0);
            return retired::nlua_do_ucmd(cmd.cast(), eap, true);
        }
        if (*cmd).steel_reference < 0 {
            let id = -(*cmd).steel_reference;
            let _ = crate::script::native::call(
                crate::script::native::NativeRef(id),
                &crate::script::native::NativeEvent::Call(&[]),
            );
            return 0;
        }
        #[cfg(feature = "steel")]
        if (*cmd).steel_reference > 0 {
            // SAFETY: the live command owns these fields through argument construction.
            let options = steel_options((*cmd).name, (*cmd).flags, state(eap, cmd));
            crate::script::steel_hooks::call_ref_discard((*cmd).steel_reference, &[options]);
            return 0;
        }
        if (*cmd).lua_reference > 0 {
            retired::nlua_do_ucmd(cmd.cast(), eap, false);
            return 0;
        }
        let mut split_length = 0;
        let mut split_buffer = ptr::null_mut();
        let mut buffer: *mut u8 = ptr::null_mut();
        loop {
            let mut p = (*cmd).replacement;
            let mut q = buffer;
            let mut total = 0;
            loop {
                let start = find(p, b'<');
                let mut end = if start.is_null() {
                    ptr::null_mut()
                } else {
                    find(start.add(1), b'>')
                };
                if !buffer.is_null() {
                    let mut special = p;
                    while *special != 0 && *special != retired::K_SPECIAL {
                        special = special.add(1);
                        if special.offset_from(p) == 16 {
                            special = strchr(special, retired::K_SPECIAL as i32);
                            break;
                        }
                    }
                    if !special.is_null()
                        && *special == retired::K_SPECIAL
                        && (start.is_null() || special < start || end.is_null())
                        && *special.add(1) == retired::KS_SPECIAL
                        && *special.add(2) == retired::KE_FILLER
                    {
                        let length = special.offset_from(p) as usize;
                        if length != 0 {
                            ptr::copy(p, q, length);
                            q = q.add(length);
                        }
                        *q = retired::K_SPECIAL;
                        q = q.add(1);
                        p = special.add(3);
                        continue;
                    }
                }
                if start.is_null() || end.is_null() {
                    break;
                }
                end = end.add(1);
                let prefix = start.offset_from(p) as usize;
                if buffer.is_null() {
                    total += prefix;
                } else {
                    ptr::copy(p, q, prefix);
                    q = q.add(prefix);
                }
                // Snapshot each token at the original call site, without caching across services.
                let snapshot = state(eap, cmd);
                let mut length = reovim_uc_check_code(
                    start,
                    end.offset_from(start) as usize,
                    q,
                    &snapshot,
                    &mut split_buffer,
                    &mut split_length,
                );
                if length == usize::MAX {
                    p = start.add(1);
                    length = 1;
                } else {
                    p = end;
                }
                if buffer.is_null() {
                    total += length;
                } else {
                    q = q.add(length);
                }
            }
            if !buffer.is_null() {
                ptr::copy(p, q, bytes(p).len() + 1);
                break;
            }
            total += bytes(p).len();
            buffer = crate::foundations::memory_retired::reovim_allocation_host
                .malloc(total + 1)
                .cast::<u8>();
        }
        let restore = (*cmd).flags & retired::ATTRIBUTE_MASKS[2] == 0;
        let context = (&raw mut globals_retired::current_sctx)
            .cast::<crate::value::expression::evaluator::parser::ScriptContext>();
        let saved = ptr::read(context);
        if restore {
            (*context).id = (*cmd).context.id;
        }
        retired::reovim_usercmd_native_execution_command(buffer, eap, retired::DOCMD_FLAGS);
        // execute can redefine commands and invalidate cmd; do not dereference it again.
        if restore {
            ptr::write(context, saved);
        }
        crate::foundations::memory_retired::reovim_allocation_host.free(buffer.cast());
        crate::foundations::memory_retired::reovim_allocation_host.free(split_buffer.cast());
        0
    }
}
