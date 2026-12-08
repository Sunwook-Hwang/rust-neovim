//! Source files, buffer ranges and strings under a nestable script context.
use super::{ScriptContext, reovim_estack_pop, reovim_estack_push, retired, scripts};
use crate::{
    allocation::{xfree, xstrdup},
    environment::expand::expand_env_save,
    filesystem::reovim_os_isdir,
    garray::{GArray, ga_clear_strings},
    options::{field, load, vimrc_found},
    upcalls::{nlua_exec_file, nlua_exec_ga},
    upcalls_l4_eval::reovim_upcall_l4e_do_cmdline as do_cmdline,
    value::{
        abi_types::Exarg,
        expr_types::SavedCall,
        mbyte::{Conversion, convert_setup, string_convert},
    },
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

#[repr(C)]
pub(super) struct Cookie {
    pub(super) file: *mut c_void,
    pub(super) next: *mut u8,
    pub(super) line: i32,
    pub(super) finished: bool,
    pub(super) from_memory: bool,
    pub(super) buffer_line: i32,
    pub(super) lines: GArray,
    #[cfg(windows)]
    pub(super) fileformat: i32,
    #[cfg(windows)]
    pub(super) format_error: bool,
    pub(super) breakpoint: i32,
    pub(super) filename: *mut u8,
    pub(super) tick: i32,
    pub(super) level: i32,
    pub(super) conversion: Conversion,
}

impl Cookie {
    fn cleanup(&mut self) {
        // SAFETY: `Cookie` is private and only constructed in `reovim_do_source_ext`; each
        // owned resource is cleared idempotently so `cleanup` can run before `SourcePost` and in `Drop`.
        unsafe {
            if !self.file.is_null() {
                crate::ffi::libc_ext::fclose(self.file);
                self.file = ptr::null_mut();
            }
            if self.from_memory {
                ga_clear_strings(&mut self.lines);
                self.from_memory = false;
            }
            if !self.next.is_null() {
                xfree(self.next.cast());
                self.next = ptr::null_mut();
            }
            convert_setup(&mut self.conversion, ptr::null_mut(), ptr::null_mut());
        }
    }
}

impl Drop for Cookie {
    fn drop(&mut self) {
        self.cleanup();
    }
}

/// RAII owner for an `xmalloc`/`xstrdup`-allocated NUL-terminated C string.
struct OwnedCString(*mut u8);

impl OwnedCString {
    fn from_raw(ptr: *mut u8) -> Option<Self> {
        (!ptr.is_null()).then_some(Self(ptr))
    }

    fn as_mut_ptr(&self) -> *mut u8 {
        self.0
    }

    fn into_raw(self) -> *mut u8 {
        let ptr = self.0;
        core::mem::forget(self);
        ptr
    }
}

impl Drop for OwnedCString {
    fn drop(&mut self) {
        // SAFETY: `self.0` was allocated via `xmalloc`/`xstrdup` and is still owned by `self`.
        unsafe {
            xfree(self.0.cast());
        }
    }
}

fn autocmd(event: i32, name: &CStr) -> bool {
    // SAFETY: `name` is a valid `CStr` and `curbuf` is valid on the main editor thread.
    unsafe {
        crate::autocmd::apply_autocmds(
            event,
            name.as_ptr().cast_mut().cast(),
            name.as_ptr().cast_mut().cast(),
            false,
            crate::value::window::host::curbuf_live().map_or(ptr::null_mut(), |b| b.as_ptr()),
        )
    }
}
fn verbose(kind: i32, name: Option<&CStr>) {
    // SAFETY: Main-thread read of `p_verbose` and verbose message bracket.
    unsafe {
        if *crate::startup::globals_retired::p_verbose
            .get()
            .cast::<i64>()
            > 1
        {
            crate::message::retired::msg::verbose_enter();
            retired::source_message(kind, name);
            crate::message::retired::msg::verbose_leave();
        }
    }
}

fn start_profile(item: *mut c_void, sid: i32) {
    // SAFETY: `item` points to a live script item on the main thread.
    unsafe {
        let mut force = false;
        if !load::<bool>(item, retired::SCRIPTITEM_SN_PROF_ON_OFF)
            && reovim_expr::value::expression::evaluator::debugger::retired::entry_has_profiling(
                true,
                scripts::name(sid),
                &mut force,
            )
        {
            crate::upcalls_features::reovim_upcall_feat_prof_init(item);
            field::<bool>(item, retired::SCRIPTITEM_SN_PR_FORCE_OFF).write(force);
        }
        if load::<bool>(item, retired::SCRIPTITEM_SN_PROF_ON_OFF) {
            *field::<i32>(item, retired::SCRIPTITEM_SN_PR_COUNT_OFF) += 1;
            field::<u64>(item, retired::SCRIPTITEM_SN_PR_START_OFF)
                .write(crate::upcalls_features::reovim_upcall_feat_prof_start());
            field::<u64>(item, retired::SCRIPTITEM_SN_PR_CHILDREN_OFF).write(0);
        }
    }
}
fn finish_profile(item: *mut c_void, wait: u64) {
    // SAFETY: `item` points to a live script item on the main thread.
    unsafe {
        if load::<bool>(item, retired::SCRIPTITEM_SN_PROF_ON_OFF) {
            let elapsed = crate::upcalls_features::reovim_upcall_feat_prof_sub_wait(
                wait,
                crate::upcalls_features::reovim_upcall_feat_prof_end(load(
                    item,
                    retired::SCRIPTITEM_SN_PR_START_OFF,
                )),
            );
            field::<u64>(item, retired::SCRIPTITEM_SN_PR_START_OFF).write(elapsed);
            field::<u64>(item, retired::SCRIPTITEM_SN_PR_TOTAL_OFF).write(
                crate::upcalls_features::reovim_upcall_feat_prof_add(
                    load(item, retired::SCRIPTITEM_SN_PR_TOTAL_OFF),
                    elapsed,
                ),
            );
            field::<u64>(item, retired::SCRIPTITEM_SN_PR_SELF_OFF).write(
                crate::upcalls_features::reovim_upcall_feat_prof_self(
                    load(item, retired::SCRIPTITEM_SN_PR_SELF_OFF),
                    elapsed,
                    load(item, retired::SCRIPTITEM_SN_PR_CHILDREN_OFF),
                ),
            );
        }
    }
}

fn buffer_is_lua() -> bool {
    // SAFETY: Reads `curbuf` filetype/filename on the main editor thread.
    unsafe {
        let Some(curbuf) = crate::value::window::host::curbuf_live() else {
            return false;
        };
        let ft = load::<*const u8>(curbuf.as_ptr(), crate::value::window::BUFFER_FILETYPE);
        let name = curbuf
            .read(reovim_base::typed_refs::buf::FNAME)
            .cast_const();
        (!ft.is_null() && CStr::from_ptr(ft.cast()) == c"lua")
            || (!name.is_null()
                && crate::paths::native::path_with_extension(name, c"lua".as_ptr().cast()))
    }
}

fn source_vim(cookie: &mut Cookie) -> *mut u8 {
    // SAFETY: `cookie` is a valid `Cookie` on the main editor thread.
    unsafe {
        let raw = ptr::from_mut(cookie).cast();
        let mut line = super::reader::reovim_getsourceline(0, raw, 0, true);
        if !line.is_null()
            && CStr::from_ptr(line.cast())
                .to_bytes()
                .starts_with(&[0xef, 0xbb, 0xbf])
        {
            let conversion = &raw mut cookie.conversion;
            convert_setup(
                conversion,
                c"utf-8".as_ptr().cast_mut().cast(),
                *crate::startup::globals_retired::p_enc
                    .get()
                    .cast::<*mut u8>(),
            );
            let text = line.add(3);
            let converted = string_convert(conversion.cast_const(), text, ptr::null_mut());
            let replacement = if converted.is_null() {
                xstrdup(text)
            } else {
                converted
            };
            xfree(line.cast());
            line = replacement;
        }
        // Nested Ex getters recognize scripts by the native callback's address.
        do_cmdline(line, Some(source_getter_fn()), raw, 0x01 | 0x02 | 0x04);
        line
    }
}

fn alternate_rc_tail(tail: &mut [u8]) -> bool {
    let Some((&first, rest)) = tail.split_first() else {
        return false;
    };
    if matches!(first, b'.' | b'_')
        && (rest.eq_ignore_ascii_case(b"nvimrc") || rest.eq_ignore_ascii_case(b"exrc"))
    {
        tail[0] = if first == b'.' { b'_' } else { b'.' };
        return true;
    }
    false
}

fn alternate_rc(name: &mut OwnedCString) -> bool {
    // SAFETY: `name` owns a valid mutable NUL-terminated path buffer.
    unsafe {
        let tail = crate::paths::native::tail(name.as_mut_ptr());
        let len = CStr::from_ptr(tail.cast()).to_bytes().len();
        alternate_rc_tail(core::slice::from_raw_parts_mut(tail, len))
    }
}

pub(crate) fn reovim_do_source_ext(
    fname: Option<&CStr>,
    check_other: bool,
    is_vimrc: i32,
    ret_sid: Option<&mut i32>,
    eap: Option<&Exarg>,
    ex_lua: bool,
    text: Option<&CStr>,
) -> i32 {
    // SAFETY: All sourcing globals and `Cookie` pointers run on the main thread.
    unsafe {
        let mut cookie: Cookie = core::mem::zeroed();
        let saved_break_level = reovim_base::editor_globals::debug_break_level();
        let Some(mut name) = (if let Some(fname) = fname {
            if let Some(text) = text {
                super::lines::reovim_do_source_str_init(&mut cookie, text);
                OwnedCString::from_raw(xstrdup(fname.as_ptr().cast()))
            } else {
                let Some(expanded) =
                    OwnedCString::from_raw(expand_env_save(fname.as_ptr().cast_mut().cast()))
                else {
                    return 0;
                };
                let name =
                    OwnedCString::from_raw(crate::paths::native::fix_name(expanded.as_mut_ptr()));
                drop(expanded);
                if let Some(ref resolved) = name
                    && reovim_os_isdir(resolved.as_mut_ptr())
                {
                    retired::source_message(0, Some(fname));
                    return 0;
                }
                name
            }
        } else {
            debug_assert!(text.is_none());
            OwnedCString::from_raw(super::commands::reovim_do_source_buffer_init(
                &mut cookie,
                eap,
                ex_lua,
            ))
        }) else {
            return 0;
        };
        let mut sid = if text.is_none() {
            scripts::reovim_find_script_by_name(name.as_mut_ptr())
        } else {
            -10
        };
        if sid > 0
            && let Some(out) = ret_sid
        {
            *out = sid;
            return 1;
        }
        if text.is_none() {
            if crate::autocmd::retired::has_autocmd(
                retired::EVENT_SOURCECMD,
                name.as_mut_ptr(),
                ptr::null_mut(),
            ) && autocmd(
                retired::EVENT_SOURCECMD,
                CStr::from_ptr(name.as_mut_ptr().cast()),
            ) {
                let ok = !crate::upcalls_features::reovim_upcall_feat_ex_aborting();
                if ok {
                    autocmd(
                        retired::EVENT_SOURCEPOST,
                        CStr::from_ptr(name.as_mut_ptr().cast()),
                    );
                }
                return i32::from(ok);
            }
            autocmd(
                retired::EVENT_SOURCEPRE,
                CStr::from_ptr(name.as_mut_ptr().cast()),
            );
        }
        if !cookie.from_memory {
            cookie.file =
                super::commands::reovim_open_script(CStr::from_ptr(name.as_mut_ptr().cast()));
        }
        if cookie.file.is_null() && check_other && alternate_rc(&mut name) {
            cookie.file =
                super::commands::reovim_open_script(CStr::from_ptr(name.as_mut_ptr().cast()));
        }
        if cookie.file.is_null() && !cookie.from_memory {
            verbose(1, fname);
            return 0;
        }
        verbose(2, fname);
        if is_vimrc == 1 {
            vimrc_found(name.as_mut_ptr(), c"MYVIMRC".as_ptr().cast_mut().cast());
        }
        #[cfg(windows)]
        {
            let p_ffs = *crate::startup::globals_retired::p_ffs
                .get()
                .cast::<*const u8>();
            cookie.fileformat = if *p_ffs == 0 { 1 } else { -1 };
        }
        cookie.breakpoint =
            reovim_expr::value::expression::evaluator::debugger::retired::entry_dbg_find_breakpoint(
                true,
                name.as_mut_ptr(),
                0,
            );
        cookie.filename = name.as_mut_ptr();
        cookie.tick = reovim_base::editor_globals::debug_tick();
        cookie.level = reovim_base::editor_globals::ex_nesting_level();

        let timed = !(*crate::startup::globals_retired::time_fd
            .get()
            .cast::<*mut c_void>())
        .is_null();
        let (mut relative, mut start, mut wait) = (0, 0, 0);
        if timed {
            crate::upcalls_features::reovim_upcall_feat_prof_time_push(&mut relative, &mut start);
        }
        let profiling = reovim_base::editor_globals::do_profiling() == 1;
        if profiling {
            crate::upcalls_features::reovim_upcall_feat_prof_child_enter(&mut wait);
        }
        let mut call = SavedCall {
            top: ptr::null_mut(),
            next: ptr::null_mut(),
        };
        reovim_expr::value::expression::evaluator::userfunc::retired::entry_save_funccal(
            ptr::addr_of_mut!(call).cast(),
        );
        let saved_context = *crate::startup::globals_retired::current_sctx
            .get()
            .cast::<ScriptContext>();
        let seq = retired::next_current_sid_seq();
        (*crate::startup::globals_retired::current_sctx
            .get()
            .cast::<ScriptContext>())
        .sequence = seq;
        let mut item = ptr::null_mut();
        if sid > 0 {
            item = scripts::script(sid);
        } else if text.is_none() {
            item = scripts::reovim_new_script_item(name.into_raw(), &mut sid);
            let owned_script_name = scripts::name(sid);
            field::<bool>(item, retired::SCRIPTITEM_SN_LUA_OFF).write(
                crate::paths::native::path_with_extension(
                    owned_script_name,
                    c"lua".as_ptr().cast(),
                ),
            );
            // The script now owns the original name. SourcePost needs a private copy.
            name = OwnedCString(xstrdup(owned_script_name));
            if let Some(out) = ret_sid {
                *out = sid;
            }
        }
        if text.is_none()
            || !scripts::reovim_script_is_lua(
                (*crate::startup::globals_retired::current_sctx
                    .get()
                    .cast::<ScriptContext>())
                .id,
            )
        {
            (*crate::startup::globals_retired::current_sctx
                .get()
                .cast::<ScriptContext>())
            .id = sid;
            (*crate::startup::globals_retired::current_sctx
                .get()
                .cast::<ScriptContext>())
            .line = 0;
        }
        reovim_estack_push(
            1,
            if item.is_null() {
                name.as_mut_ptr()
            } else {
                scripts::name(sid)
            },
            0,
        );
        struct SourceCleanup {
            timed: bool,
            relative: u64,
            profiling: bool,
            wait: *mut u64,
            saved_context: ScriptContext,
            armed: bool,
        }
        impl Drop for SourceCleanup {
            fn drop(&mut self) {
                if !self.armed {
                    return;
                }
                // SAFETY: Unwind-only cleanup popping `exestack` and unlinking the stack-local
                // `SavedCall` from `funccal_stack` before it leaves scope; `Cookie` and `name`
                // are freed by their own `Drop` impls.
                unsafe {
                    reovim_estack_pop();
                    if self.timed {
                        crate::upcalls_features::reovim_upcall_feat_prof_time_pop(self.relative);
                    }
                    *crate::startup::globals_retired::current_sctx
                        .get()
                        .cast::<ScriptContext>() = self.saved_context;
                    reovim_expr::value::expression::evaluator::userfunc::retired::entry_restore_funccal();
                    if self.profiling {
                        crate::upcalls_features::reovim_upcall_feat_prof_child_exit(self.wait);
                    }
                }
            }
        }
        let mut source_cleanup = SourceCleanup {
            timed,
            relative,
            profiling,
            wait: &mut wait,
            saved_context,
            armed: true,
        };
        if profiling && !item.is_null() {
            start_profile(item, sid);
        }
        let injected = fname.is_none()
            && !ex_lua
            && !buffer_is_lua()
            && eap.is_some_and(retired::source_range_is_lua);
        let mut firstline = None;
        if fname.is_none() && (ex_lua || injected || buffer_is_lua()) {
            nlua_exec_ga(&mut cookie.lines, name.as_mut_ptr());
        } else if !item.is_null() && load::<bool>(item, retired::SCRIPTITEM_SN_LUA_OFF) {
            nlua_exec_file(name.as_mut_ptr());
        } else {
            firstline = OwnedCString::from_raw(source_vim(&mut cookie));
        }
        source_cleanup.armed = false;

        if profiling && !item.is_null() {
            // A recursive source may grow the script table.
            finish_profile(
                scripts::script(
                    (*crate::startup::globals_retired::current_sctx
                        .get()
                        .cast::<ScriptContext>())
                    .id,
                ),
                wait,
            );
        }
        if *crate::startup::globals_retired::got_int
            .get()
            .cast::<bool>()
        {
            retired::source_message(4, None);
        }
        reovim_estack_pop();
        verbose(3, fname);
        if timed {
            retired::source_time_message(fname, &mut start);
            crate::upcalls_features::reovim_upcall_feat_prof_time_pop(relative);
        }
        let post = !*crate::startup::globals_retired::got_int
            .get()
            .cast::<bool>();
        if saved_break_level > reovim_base::editor_globals::ex_nesting_level()
            && reovim_base::editor_globals::debug_break_level()
                == reovim_base::editor_globals::ex_nesting_level()
        {
            reovim_base::editor_globals::set_debug_break_level(
                reovim_base::editor_globals::debug_break_level() + 1,
            );
        }
        *crate::startup::globals_retired::current_sctx
            .get()
            .cast::<ScriptContext>() = saved_context;
        reovim_expr::value::expression::evaluator::userfunc::retired::entry_restore_funccal();
        if profiling {
            crate::upcalls_features::reovim_upcall_feat_prof_child_exit(&mut wait);
        }
        cookie.cleanup();
        drop(firstline);
        if text.is_none() && post {
            autocmd(
                retired::EVENT_SOURCEPOST,
                CStr::from_ptr(name.as_mut_ptr().cast()),
            );
        }
        1
    }
}

/// `source_getter` as the `Getter` callback it is.
fn source_getter_fn() -> crate::upcalls_l4_eval::Getter {
    // SAFETY: reovim-command hands out the address of its `Getter`-typed source line reader.
    unsafe {
        core::mem::transmute::<*const core::ffi::c_void, crate::upcalls_l4_eval::Getter>(
            reovim_command::command::commandline::source_getter(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::alternate_rc_tail;

    #[test]
    fn alternate_rc_tail_toggles_dot_and_underscore_case_insensitively() {
        let mut nvimrc = *b".nvimrc";
        assert!(alternate_rc_tail(&mut nvimrc));
        assert_eq!(&nvimrc, b"_nvimrc");
        assert!(alternate_rc_tail(&mut nvimrc));
        assert_eq!(&nvimrc, b".nvimrc");

        let mut exrc = *b"_ExRc";
        assert!(alternate_rc_tail(&mut exrc));
        assert_eq!(&exrc, b".ExRc");

        let mut other = *b".vimrc";
        assert!(!alternate_rc_tail(&mut other));
        assert_eq!(&other, b".vimrc");

        let mut empty = [];
        assert!(!alternate_rc_tail(&mut empty));
    }
}
