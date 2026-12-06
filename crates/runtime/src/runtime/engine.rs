//! Source files, buffer ranges and strings under a nestable script context.
use super::{ScriptContext, exestack, reovim_estack_pop, reovim_estack_push, script_items};
use crate::{
    allocation::{xfree, xstrdup},
    environment::expand::expand_env_save,
    filesystem::reovim_os_isdir,
    garray::{GArray, ga_clear_strings},
    options::{field, load, vimrc_found},
    text::case_compare::strcasecmp,
    upcalls::{nlua_exec_file, nlua_exec_ga},
    upcalls_l4_eval::{
        reovim_upcall_l4e_cmd_source_getter, reovim_upcall_l4e_do_cmdline as do_cmdline,
    },
    upcalls_l4_eval::{
        reovim_upcall_l4e_x_restore_funccal as restore_funccal,
        reovim_upcall_l4e_x_save_funccal as save_funccal,
    },
    value::{
        expr_types::SavedCall,
        mbyte::{Conversion, convert_setup, string_convert},
    },
};
use core::{
    ffi::{CStr, c_void},
    mem::{MaybeUninit, offset_of},
    ptr,
};

#[repr(C)]
struct Cookie {
    file: *mut c_void,
    next: *mut u8,
    line: i32,
    finished: bool,
    from_memory: bool,
    buffer_line: i32,
    lines: GArray,
    #[cfg(windows)]
    fileformat: i32,
    #[cfg(windows)]
    format_error: bool,
    breakpoint: i32,
    filename: *mut u8,
    tick: i32,
    level: i32,
    conversion: Conversion,
}

#[repr(C)]
pub(super) struct Layout {
    pub(super) cookie_size: usize,
    pub(super) conv_offset: usize,
    pub(super) ft: usize,
    pub(super) fname: usize,
    pub(super) lua: usize,
    pub(super) prof: usize,
    pub(super) force: usize,
    pub(super) count: usize,
    pub(super) total: usize,
    pub(super) own: usize,
    pub(super) start: usize,
    pub(super) children: usize,
    pub(super) source_cmd: i32,
    pub(super) source_pre: i32,
    pub(super) source_post: i32,
    pub(super) sequence: *mut i32,
    pub(super) range_is_lua: unsafe fn(*const c_void) -> bool,
    pub(super) message: unsafe fn(i32, *const u8),
    pub(super) time_message: unsafe fn(*const u8, *mut u64),
}

use crate::{
    autocmd::retired::has_autocmd,
    message::retired::msg::{verbose_enter, verbose_leave},
    upcalls_l4_eval::{
        reovim_upcall_l4e_x_dbg_find_breakpoint as dbg_find_breakpoint,
        reovim_upcall_l4e_x_has_profiling as has_profiling,
    },
};

unsafe fn autocmd(event: i32, name: *mut u8) -> bool {
    unsafe {
        crate::autocmd::apply_autocmds(
            event,
            name,
            name,
            false,
            *crate::startup::globals_retired::curbuf
                .get()
                .cast::<*mut c_void>(),
        )
    }
}
unsafe fn verbose(kind: i32, name: *const u8) {
    unsafe {
        if *crate::startup::globals_retired::p_verbose
            .get()
            .cast::<i64>()
            > 1
        {
            verbose_enter();
            (super::retired::engine_host().message)(kind, name);
            verbose_leave();
        }
    }
}
unsafe fn script(id: i32) -> *mut c_void {
    unsafe {
        *(*script_items.get())
            .data
            .cast::<*mut c_void>()
            .add((id - 1) as usize)
    }
}
unsafe fn script_name(item: *mut c_void) -> *mut u8 {
    unsafe { load(item, super::retired::stack_fields().script_name) }
}

unsafe fn start_profile(item: *mut c_void) {
    unsafe {
        let h = super::retired::engine_host();
        let mut force = false;
        if !load::<bool>(item, h.prof) && has_profiling(true, script_name(item), &mut force) {
            crate::upcalls_features::reovim_upcall_feat_prof_init(item);
            field::<bool>(item, h.force).write(force);
        }
        if load::<bool>(item, h.prof) {
            *field::<i32>(item, h.count) += 1;
            field::<u64>(item, h.start)
                .write(crate::upcalls_features::reovim_upcall_feat_prof_start());
            field::<u64>(item, h.children).write(0);
        }
    }
}
unsafe fn finish_profile(item: *mut c_void, wait: u64) {
    unsafe {
        let h = super::retired::engine_host();
        if load::<bool>(item, h.prof) {
            let elapsed = crate::upcalls_features::reovim_upcall_feat_prof_sub_wait(
                wait,
                crate::upcalls_features::reovim_upcall_feat_prof_end(load(item, h.start)),
            );
            field::<u64>(item, h.start).write(elapsed);
            field::<u64>(item, h.total).write(
                crate::upcalls_features::reovim_upcall_feat_prof_add(load(item, h.total), elapsed),
            );
            field::<u64>(item, h.own).write(crate::upcalls_features::reovim_upcall_feat_prof_self(
                load(item, h.own),
                elapsed,
                load(item, h.children),
            ));
        }
    }
}

unsafe fn buffer_is_lua() -> bool {
    unsafe {
        let h = super::retired::engine_host();
        let ft = load::<*const u8>(
            *crate::startup::globals_retired::curbuf
                .get()
                .cast::<*mut c_void>(),
            h.ft,
        );
        let name = load::<*const u8>(
            *crate::startup::globals_retired::curbuf
                .get()
                .cast::<*mut c_void>(),
            h.fname,
        );
        (!ft.is_null() && CStr::from_ptr(ft.cast()) == c"lua")
            || (!name.is_null()
                && crate::paths::native::path_with_extension(name, c"lua".as_ptr().cast()))
    }
}

unsafe fn source_vim(cookie: *mut Cookie) -> *mut u8 {
    unsafe {
        let raw = cookie.cast();
        let mut line = super::reader::reovim_getsourceline(0, raw, 0, true);
        if !line.is_null()
            && CStr::from_ptr(line.cast())
                .to_bytes()
                .starts_with(&[0xef, 0xbb, 0xbf])
        {
            let conversion = &raw mut (*cookie).conversion;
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

unsafe fn alternate_rc(name: *mut u8) -> bool {
    unsafe {
        let tail = crate::paths::native::tail(name);
        if matches!(*tail, b'.' | b'_')
            && (strcasecmp(tail.add(1), c"nvimrc".as_ptr().cast()) == 0
                || strcasecmp(tail.add(1), c"exrc".as_ptr().cast()) == 0)
        {
            *tail = if *tail == b'.' { b'_' } else { b'.' };
            return true;
        }
        false
    }
}

pub(crate) unsafe fn reovim_do_source_ext(
    fname: *mut u8,
    check_other: bool,
    is_vimrc: i32,
    ret_sid: *mut i32,
    eap: *const c_void,
    ex_lua: bool,
    text: *const u8,
) -> i32 {
    // SAFETY: Caller supplies valid C strings/pointers for sourcing on the main thread.
    unsafe {
        let h = super::retired::engine_host();
        assert_eq!(size_of::<Cookie>(), h.cookie_size);
        assert_eq!(offset_of!(Cookie, conversion), h.conv_offset);
        let mut cookie: Cookie = core::mem::zeroed();
        let saved_break_level = *crate::startup::globals_retired::debug_break_level
            .get()
            .cast::<i32>();
        let mut name = if fname.is_null() {
            debug_assert!(text.is_null());
            super::commands::reovim_do_source_buffer_init(
                ptr::from_mut(&mut cookie).cast(),
                eap.cast(),
                ex_lua,
            )
        } else if !text.is_null() {
            super::lines::reovim_do_source_str_init(ptr::from_mut(&mut cookie).cast(), text);
            xstrdup(fname)
        } else {
            let expanded = expand_env_save(fname);
            if expanded.is_null() {
                return 0;
            }
            let name = crate::paths::native::fix_name(expanded);
            xfree(expanded.cast());
            if !name.is_null() && reovim_os_isdir(name) {
                (h.message)(0, fname);
                xfree(name.cast());
                return 0;
            }
            name
        };
        if name.is_null() {
            return 0;
        }
        let mut sid = if text.is_null() {
            super::scripts::reovim_find_script_by_name(name)
        } else {
            -10
        };
        if sid > 0 && !ret_sid.is_null() {
            *ret_sid = sid;
            xfree(name.cast());
            return 1;
        }
        if text.is_null() {
            if has_autocmd(h.source_cmd, name, ptr::null_mut()) && autocmd(h.source_cmd, name) {
                let ok = !crate::upcalls_features::reovim_upcall_feat_ex_aborting();
                if ok {
                    autocmd(h.source_post, name);
                }
                xfree(name.cast());
                return i32::from(ok);
            }
            autocmd(h.source_pre, name);
        }
        if !cookie.from_memory {
            cookie.file = super::commands::reovim_open_script(name);
        }
        if cookie.file.is_null() && check_other && alternate_rc(name) {
            cookie.file = super::commands::reovim_open_script(name);
        }
        if cookie.file.is_null() && !cookie.from_memory {
            verbose(1, fname);
            xfree(name.cast());
            return 0;
        }
        verbose(2, fname);
        if is_vimrc == 1 {
            vimrc_found(name, c"MYVIMRC".as_ptr().cast_mut().cast());
        }
        #[cfg(windows)]
        {
            let p_ffs = *crate::startup::globals_retired::p_ffs
                .get()
                .cast::<*const u8>();
            cookie.fileformat = if *p_ffs == 0 { 1 } else { -1 };
        }
        cookie.breakpoint = dbg_find_breakpoint(true, name, 0);
        cookie.filename = name;
        cookie.tick = *crate::startup::globals_retired::debug_tick
            .get()
            .cast::<i32>();
        cookie.level = *crate::startup::globals_retired::ex_nesting_level
            .get()
            .cast::<i32>();

        let timed = !(*crate::startup::globals_retired::time_fd
            .get()
            .cast::<*mut c_void>())
        .is_null();
        let (mut relative, mut start, mut wait) = (0, 0, 0);
        if timed {
            crate::upcalls_features::reovim_upcall_feat_prof_time_push(&mut relative, &mut start);
        }
        let profiling = *crate::startup::globals_retired::do_profiling
            .get()
            .cast::<i32>()
            == 1;
        if profiling {
            crate::upcalls_features::reovim_upcall_feat_prof_child_enter(&mut wait);
        }
        let mut call = MaybeUninit::<SavedCall>::uninit();
        save_funccal(call.as_mut_ptr());
        let saved_context = *crate::startup::globals_retired::current_sctx
            .get()
            .cast::<ScriptContext>();
        *h.sequence += 1;
        (*crate::startup::globals_retired::current_sctx
            .get()
            .cast::<ScriptContext>())
        .sequence = *h.sequence;
        let mut item = ptr::null_mut();
        if sid > 0 {
            item = script(sid);
        } else if text.is_null() {
            item = super::scripts::reovim_new_script_item(name, &mut sid);
            field::<bool>(item, h.lua).write(crate::paths::native::path_with_extension(
                name,
                c"lua".as_ptr().cast(),
            ));
            // The script now owns the original name. SourcePost needs a private copy.
            name = xstrdup(script_name(item));
            if !ret_sid.is_null() {
                *ret_sid = sid;
            }
        }
        if text.is_null()
            || !super::scripts::reovim_script_is_lua(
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
                name
            } else {
                script_name(item)
            },
            0,
        );
        struct SourceCleanup {
            timed: bool,
            relative: u64,
            profiling: bool,
            wait: *mut u64,
            saved_context: ScriptContext,
            cookie: *mut Cookie,
            name: *mut u8,
            armed: bool,
        }
        impl Drop for SourceCleanup {
            fn drop(&mut self) {
                if !self.armed {
                    return;
                }
                // SAFETY: Unwind-only cleanup popping `exestack`, unlinking the stack-local
                // `SavedCall` from `funccal_stack` before it leaves scope, and freeing source state.
                unsafe {
                    reovim_estack_pop();
                    if self.timed {
                        crate::upcalls_features::reovim_upcall_feat_prof_time_pop(self.relative);
                    }
                    *crate::startup::globals_retired::current_sctx
                        .get()
                        .cast::<ScriptContext>() = self.saved_context;
                    restore_funccal();
                    if self.profiling {
                        crate::upcalls_features::reovim_upcall_feat_prof_child_exit(self.wait);
                    }
                    let cookie = &mut *self.cookie;
                    if !cookie.file.is_null() {
                        crate::ffi::libc_ext::fclose(cookie.file);
                    }
                    if cookie.from_memory {
                        ga_clear_strings(&mut cookie.lines);
                    }
                    xfree(cookie.next.cast());
                    convert_setup(&mut cookie.conversion, ptr::null_mut(), ptr::null_mut());
                    xfree(self.name.cast());
                }
            }
        }
        let mut source_cleanup = SourceCleanup {
            timed,
            relative,
            profiling,
            wait: &mut wait,
            saved_context,
            cookie: &raw mut cookie,
            name,
            armed: true,
        };
        if profiling && !item.is_null() {
            start_profile(item);
        }
        let injected = fname.is_null()
            && !eap.is_null()
            && !ex_lua
            && !buffer_is_lua()
            && (h.range_is_lua)(eap);
        let mut firstline = ptr::null_mut();
        if fname.is_null() && (ex_lua || injected || buffer_is_lua()) {
            nlua_exec_ga(&mut cookie.lines, name);
        } else if !item.is_null() && load::<bool>(item, h.lua) {
            nlua_exec_file(name);
        } else {
            firstline = source_vim(&raw mut cookie);
        }
        source_cleanup.armed = false;

        if profiling && !item.is_null() {
            // A recursive source may grow the script table.
            finish_profile(
                script(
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
            (h.message)(4, ptr::null());
        }
        reovim_estack_pop();
        verbose(3, fname);
        if timed {
            (h.time_message)(fname, &mut start);
            crate::upcalls_features::reovim_upcall_feat_prof_time_pop(relative);
        }
        let post = !*crate::startup::globals_retired::got_int
            .get()
            .cast::<bool>();
        if saved_break_level
            > *crate::startup::globals_retired::ex_nesting_level
                .get()
                .cast::<i32>()
            && *crate::startup::globals_retired::debug_break_level
                .get()
                .cast::<i32>()
                == *crate::startup::globals_retired::ex_nesting_level
                    .get()
                    .cast::<i32>()
        {
            *crate::startup::globals_retired::debug_break_level
                .get()
                .cast::<i32>() += 1;
        }
        *crate::startup::globals_retired::current_sctx
            .get()
            .cast::<ScriptContext>() = saved_context;
        restore_funccal();
        if profiling {
            crate::upcalls_features::reovim_upcall_feat_prof_child_exit(&mut wait);
        }
        if !cookie.file.is_null() {
            crate::ffi::libc_ext::fclose(cookie.file);
        }
        if cookie.from_memory {
            ga_clear_strings(&mut cookie.lines);
        }
        xfree(cookie.next.cast());
        xfree(firstline.cast());
        convert_setup(&mut cookie.conversion, ptr::null_mut(), ptr::null_mut());
        if text.is_null() && post {
            autocmd(h.source_post, name);
        }
        xfree(name.cast());
        1
    }
}

/// `source_getter` as the `Getter` callback it is.
unsafe fn source_getter_fn() -> crate::upcalls_l4_eval::Getter {
    // SAFETY: reovim-command hands out the address of its `Getter`-typed source line reader.
    unsafe {
        core::mem::transmute::<*const core::ffi::c_void, crate::upcalls_l4_eval::Getter>(
            reovim_upcall_l4e_cmd_source_getter(),
        )
    }
}
