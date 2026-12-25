//! Source files, buffer ranges and strings under a nestable script context.
use super::{ScriptContext, reovim_estack_pop, reovim_estack_push, retired, scripts};
use crate::{
    allocation::{xfree, xstrdup},
    environment::expand::expand_env_save,
    filesystem::os_isdir,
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
use reovim_base::line_source::BodyState;

pub(super) struct Cookie {
    pub(super) file: Option<super::script_bytes::ScriptReader>,
    pub(super) next: *mut u8,
    pub(super) line: i32,
    pub(super) from_memory: bool,
    pub(super) buffer_line: i32,
    pub(super) lines: GArray,
    #[cfg(windows)]
    pub(super) fileformat: i32,
    #[cfg(windows)]
    pub(super) format_error: bool,
    pub(super) filename: *mut u8,
    pub(super) state: BodyState,
    pub(super) conversion: Conversion,
}

impl Cookie {
    fn new(conversion: Conversion) -> Self {
        Self {
            file: None,
            next: ptr::null_mut(),
            line: 0,
            from_memory: false,
            buffer_line: 0,
            lines: GArray {
                len: 0,
                maxlen: 0,
                itemsize: 0,
                growsize: 0,
                data: ptr::null_mut(),
            },
            #[cfg(windows)]
            fileformat: 0,
            #[cfg(windows)]
            format_error: false,
            filename: ptr::null_mut(),
            state: BodyState::default(),
            conversion,
        }
    }

    fn cleanup(&mut self) {
        self.file = None;
        // SAFETY: `Cookie` is private and only constructed in `reovim_do_source_ext`; each
        // owned resource is cleared idempotently so `cleanup` can run before `SourcePost` and in `Drop`.
        unsafe {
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
    if retired::verbose_level() > 1 {
        crate::message::reovim_verbose_enter();
        retired::source_message(kind, name);
        crate::message::reovim_verbose_leave();
    }
}

fn start_profile(item: *mut c_void, sid: i32) {
    // SAFETY: `item` points to a live script item on the main thread.
    unsafe {
        let mut force = false;
        if !load::<bool>(item, retired::SCRIPTITEM_SN_PROF_ON_OFF)
            && reovim_expr::value::expression::evaluator::debugger::reovim_debug_has_profiling(
                true,
                CStr::from_ptr(scripts::name(sid).cast()),
                Some(&mut force),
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

fn has_lua_extension_bytes(path: &[u8], ignore_case: bool) -> bool {
    let Some(dot) = path.iter().rposition(|&c| c == b'.') else {
        return false;
    };
    let ext = &path[dot + 1..];
    if ignore_case {
        ext.eq_ignore_ascii_case(b"lua")
    } else {
        ext == b"lua"
    }
}

fn buffer_is_lua() -> bool {
    let Some(curbuf) = crate::value::window::host::curbuf_live() else {
        return false;
    };
    let ic = reovim_base::option_values::FILEIGNORECASE.get();
    curbuf.read_cstr(reovim_base::typed_refs::buf::FILETYPE) == Some(c"lua")
        || curbuf
            .read_cstr(reovim_base::typed_refs::buf::FNAME)
            .is_some_and(|name| has_lua_extension_bytes(name.to_bytes(), ic))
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
                reovim_base::option_values::ENCODING
                    .read()
                    .as_ptr()
                    .cast_mut()
                    .cast(),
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
        let mut cookie = Cookie::new(core::mem::zeroed());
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
                    && os_isdir(CStr::from_ptr(resolved.as_mut_ptr().cast()))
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
        if cookie.file.is_none() && check_other && alternate_rc(&mut name) {
            cookie.file =
                super::commands::reovim_open_script(CStr::from_ptr(name.as_mut_ptr().cast()));
        }
        if cookie.file.is_none() && !cookie.from_memory {
            verbose(1, fname);
            return 0;
        }
        verbose(2, fname);
        if is_vimrc == 1 {
            vimrc_found(name.as_mut_ptr(), c"MYVIMRC".as_ptr().cast_mut().cast());
        }
        #[cfg(windows)]
        {
            cookie.fileformat = if retired::ffs_is_empty() { 1 } else { -1 };
        }
        cookie.state = BodyState::start(
            reovim_expr::value::expression::evaluator::debugger::retired::dbg_find_breakpoint(
                true,
                name.as_mut_ptr(),
                0,
            ),
        );
        cookie.filename = name.as_mut_ptr();

        let timed = retired::time_fd_active();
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
        reovim_expr::value::expression::evaluator::userfunc::reovim_user_save_funccal(
            ptr::addr_of_mut!(call).cast(),
        );
        let saved_context = retired::current_sctx();
        let mut next_context = saved_context;
        next_context.sequence = retired::next_current_sid_seq();
        retired::set_current_sctx(next_context);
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
        if text.is_none() || !scripts::reovim_script_is_lua(next_context.id) {
            next_context.id = sid;
            next_context.line = 0;
            retired::set_current_sctx(next_context);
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
                reovim_estack_pop();
                if self.timed {
                    crate::upcalls_features::reovim_upcall_feat_prof_time_pop(self.relative);
                }
                retired::set_current_sctx(self.saved_context);
                reovim_expr::value::expression::evaluator::userfunc::reovim_user_restore_funccal();
                if self.profiling {
                    // SAFETY: `wait` is a local of the caller's frame, alive until this drop ends.
                    unsafe {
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
            finish_profile(scripts::script(retired::current_sctx().id), wait);
        }
        if reovim_base::editor_globals::got_int() {
            retired::source_message(4, None);
        }
        reovim_estack_pop();
        verbose(3, fname);
        if timed {
            retired::source_time_message(fname, &mut start);
            crate::upcalls_features::reovim_upcall_feat_prof_time_pop(relative);
        }
        let post = !reovim_base::editor_globals::got_int();
        if saved_break_level > reovim_base::editor_globals::ex_nesting_level()
            && reovim_base::editor_globals::debug_break_level()
                == reovim_base::editor_globals::ex_nesting_level()
        {
            reovim_base::editor_globals::set_debug_break_level(
                reovim_base::editor_globals::debug_break_level() + 1,
            );
        }
        retired::set_current_sctx(saved_context);
        reovim_expr::value::expression::evaluator::userfunc::reovim_user_restore_funccal();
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
    crate::upcall_exports::reovim_upcall_rt_getsourceline
}

#[cfg(test)]
mod tests {
    use super::{alternate_rc_tail, has_lua_extension_bytes};

    #[test]
    fn has_lua_extension_bytes_matches_exact_and_case_folded() {
        assert!(has_lua_extension_bytes(b"init.lua", false));
        assert!(has_lua_extension_bytes(b"/a/b/foo.bar.lua", false));
        assert!(!has_lua_extension_bytes(b"init.LUA", false));
        assert!(has_lua_extension_bytes(b"init.LUA", true));
        assert!(has_lua_extension_bytes(b"init.LuA", true));
        assert!(!has_lua_extension_bytes(b"lua", true));
        assert!(!has_lua_extension_bytes(b"init.lua.bak", true));
        assert!(!has_lua_extension_bytes(b"", true));
    }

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
