//! Direct C entry points, globals and host structs for retired `runtime.c`.
use super::{cache, complete, script_info, source};
use crate::script::api_own::clear_error as api_clear_error;
use crate::{
    decoration::{ApiArray, ApiData, ApiError, ApiObject, ApiString},
    message::{FormatArg, emsg_cstr, semsg_fmt, smsg_fmt},
    message::{reovim_verbose_enter as verbose_enter, reovim_verbose_leave as verbose_leave},
    script::{Call, Keep, api_object::integer, api_own::OwnedError},
    value::Value,
    value::abi_types::{Exarg, ScriptContext},
    value::execution_stack,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
    sync::atomic::{AtomicI32, Ordering},
};
use reovim_base::found_names::FoundNames;
use reovim_base::options_consts::{OptionError, OptionSet};

pub(super) use reovim_base::paths::MAXPATHL;

pub(super) const IOBUFF_SIZE: usize = 1025;
pub(super) const NAMEBUFF_SIZE: usize = 4096;
pub(super) use crate::options::ids::K_OPT_RUNTIMEPATH;
pub(super) const EVENT_SOURCECMD: i32 = 103;
pub(super) const EVENT_SOURCEPOST: i32 = 104;
pub(super) const EVENT_SOURCEPRE: i32 = 105;
const EXPAND_RUNTIME: i32 = 51;

#[cfg(unix)]
pub(super) const OPEN_FLAGS: i32 = 0; // O_RDONLY
#[cfg(windows)]
pub(super) const OPEN_FLAGS: i32 = 0x8080; // O_RDONLY | O_BINARY | O_NOINHERIT

static LAST_CURRENT_SID_SEQ: AtomicI32 = AtomicI32::new(0);
static RUNTIME_EXPAND_FLAGS: AtomicI32 = AtomicI32::new(0);

#[inline]
pub(super) fn verbose_level() -> i64 {
    reovim_base::option_values::VERBOSE.get()
}

#[inline]
pub(super) fn ignore_case_file() -> bool {
    reovim_base::option_values::FILEIGNORECASE.get()
}

#[inline]
pub(super) fn ignore_case_pattern() -> bool {
    reovim_base::option_values::IGNORECASE.get()
}

#[inline]
pub(super) fn load_plugins() -> bool {
    reovim_base::option_values::LOADPLUGINS.get()
}

#[inline]
pub(super) fn time_fd_active() -> bool {
    reovim_base::editor_globals::startup_is_timed()
}

#[inline]
pub(super) fn wildignore_is_empty() -> bool {
    reovim_base::option_values::WILDIGNORE.first_byte() == 0
}

#[inline]
pub(super) fn cpo_has_c() -> bool {
    reovim_base::option_values::CPOPTIONS.has_flag(b'C')
}

#[inline]
pub(super) fn with_rtp<R>(f: impl FnOnce(&CStr) -> R) -> R {
    f(&reovim_base::option_values::RUNTIMEPATH.read())
}

#[inline]
pub(super) fn with_pp<R>(f: impl FnOnce(&CStr) -> R) -> R {
    f(&reovim_base::option_values::PACKPATH.read())
}

#[inline]
pub(super) fn rtp_cstring() -> std::ffi::CString {
    with_rtp(CStr::to_owned)
}

#[cfg(windows)]
#[inline]
pub(super) fn ffs_is_empty() -> bool {
    reovim_base::option_values::FILEFORMATS.read().is_empty()
}

#[inline]
pub(super) fn next_current_sid_seq() -> i32 {
    LAST_CURRENT_SID_SEQ.fetch_add(1, Ordering::Relaxed) + 1
}

pub(super) fn source_command_error(kind: i32, filename: Option<&CStr>) {
    match kind {
        0 => {
            emsg_cstr(c"E481: No range allowed");
        }
        1 => {
            emsg_cstr(c"E471: Argument required");
        }
        2 => {
            semsg_fmt(c"E484: Can't open file %s", &[filename.into()]);
        }
        3 => {
            emsg_cstr(c"E167: :scriptencoding used outside of a sourced file");
        }
        4 => {
            emsg_cstr(c"E168: :finish used outside of a sourced file");
        }
        _ => {}
    }
}

pub(super) fn script_id_error(value: Option<&CStr>) {
    match value {
        None => {
            let _ = emsg_cstr(c"E474: Invalid argument");
        }
        Some(value) => {
            semsg_fmt(
                c"E475: Invalid value for argument %s: %s",
                &[FormatArg::Str(c"sid"), FormatArg::Str(value)],
            );
        }
    }
}

pub(super) fn runtime_path_message(
    kind: i32,
    first: Option<&CStr>,
    second: Option<&CStr>,
    third: Option<&CStr>,
) {
    if kind == 3 {
        let label = first.unwrap_or(c"runtime path");
        semsg_fmt(
            c"E919: Directory not found in '%s': \"%s\"",
            &[FormatArg::Str(label), second.into()],
        );
        return;
    }
    verbose_enter();
    match kind {
        0 => {
            if second.is_some_and(|s| !s.is_empty()) {
                smsg_fmt(
                    0,
                    c"Searching for \"%s\" under \"%s\" in \"%s\"",
                    &[first.into(), second.into(), third.into()],
                );
            } else {
                smsg_fmt(
                    0,
                    c"Searching for \"%s\" in \"%s\"",
                    &[first.into(), third.into()],
                );
            }
        }
        1 => {
            smsg_fmt(0, c"Searching for \"%s\" in runtime path", &[first.into()]);
        }
        2 => {
            smsg_fmt(0, c"Searching for \"%s\"", &[first.into()]);
        }
        4 => {
            smsg_fmt(
                0,
                c"not found in '%s': \"%s\"",
                &[first.into(), second.into()],
            );
        }
        5 => {
            smsg_fmt(0, c"not found in runtime path: \"%s\"", &[second.into()]);
        }
        _ => {}
    }
    verbose_leave();
}

pub(super) fn source_range_is_lua(e: &Exarg) -> bool {
    let handle = crate::value::window::host::curbuf_live()
        .expect("live curbuf")
        .read(reovim_base::typed_refs::buf::NUMBER);
    let args = [handle, e.line1, e.line2].map(|number| integer(number.into()));
    let mut error = OwnedError::default();
    let lua = Call::named(c"source_is_lua", &args, Keep::Truth).chunk(
        b"return require('vim._core.util').source_is_lua(...)",
        error.slot(),
    );
    !error.has_error() && lua.is_true()
}

pub(super) fn source_message(kind: i32, name: Option<&CStr>) {
    let in_script = execution_stack::has_name();
    let line = FormatArg::Unsigned(i64::from(execution_stack::line()) as u64);
    match kind {
        0 => {
            smsg_fmt(0, c"Cannot source a directory: \"%s\"", &[name.into()]);
        }
        1 => {
            if !in_script {
                smsg_fmt(0, c"could not source \"%s\"", &[name.into()]);
            } else {
                smsg_fmt(
                    0,
                    c"line %llu: could not source \"%s\"",
                    &[line, name.into()],
                );
            }
        }
        2 => {
            if !in_script {
                smsg_fmt(0, c"sourcing \"%s\"", &[name.into()]);
            } else {
                smsg_fmt(0, c"line %llu: sourcing \"%s\"", &[line, name.into()]);
            }
        }
        3 => {
            smsg_fmt(0, c"finished sourcing %s", &[name.into()]);
            if let Some(outer) = execution_stack::name() {
                smsg_fmt(0, c"continuing in %s", &[FormatArg::Str(&outer)]);
            }
        }
        4 => {
            crate::message::emsg_interrupted();
        }
        _ => {}
    }
}

pub(super) fn source_time_message(name: Option<&CStr>, start: u64) {
    let name = name.map_or(&[][..], CStr::to_bytes);
    let mut text = [b"sourcing ", name].concat();
    text.truncate(IOBUFF_SIZE - 1);
    let text = std::ffi::CString::new(text).expect("a name has no NUL");
    crate::upcalls_features::reovim_upcall_feat_prof_time_msg(&text, Some(start));
}

#[unsafe(export_name = "reovim_upcall_opt_did_set_runtimepackpath")]
pub fn did_set_runtimepackpath(_args: &mut OptionSet<'_>) -> Option<OptionError> {
    cache::invalidate();
    None
}

pub(crate) fn expand_runtime_cmd(pattern: &CStr) -> Option<FoundNames> {
    complete::expand_runtime_cmd(pattern, RUNTIME_EXPAND_FLAGS.load(Ordering::Relaxed))
}

/// `getscriptinfo()`.
pub fn f_getscriptinfo(args: &[Value], ret: &mut Value) {
    script_info::reovim_f_getscriptinfo(args, ret);
}

pub(crate) fn set_context_in_runtime_cmd(xp: &reovim_base::expand::Expand, argument: &CStr) {
    source::reovim_set_context_in_runtime_cmd(xp, argument, &RUNTIME_EXPAND_FLAGS, EXPAND_RUNTIME);
}
