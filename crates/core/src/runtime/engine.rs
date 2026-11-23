//! Source files, buffer ranges and strings under a nestable script context.
use super::{
    ScriptContext, exestack, reovim_allocation_host, reovim_array_host, reovim_estack_pop,
    reovim_estack_push, reovim_runtime_stack_fields, script_items, search::native_paths,
};
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    command::lines::Getter,
    filesystem::reovim_os_isdir,
    garray::{GArray, reovim_ga_clear_strings},
    options::{field, load},
    profile::{reovim_profile_add, reovim_profile_self},
    text::case_compare::strcasecmp,
    value::{expression::evaluator::parser::SavedCall, mbyte::Conversion},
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
struct Layout {
    cookie_size: usize,
    conv_offset: usize,
    ft: usize,
    fname: usize,
    lua: usize,
    prof: usize,
    force: usize,
    count: usize,
    total: usize,
    own: usize,
    start: usize,
    children: usize,
    source_cmd: i32,
    source_pre: i32,
    source_post: i32,
    sequence: *mut i32,
    range_is_lua: unsafe extern "C-unwind" fn(*const c_void) -> bool,
    message: unsafe extern "C-unwind" fn(i32, *const u8),
    time_message: unsafe extern "C-unwind" fn(*const u8, *mut u64),
    check_stack: unsafe extern "C" fn(i32),
}

unsafe extern "C" {
    static reovim_source_engine: Layout;
    static mut current_sctx: ScriptContext;
    static mut curbuf: *mut c_void;
    static mut ex_nesting_level: i32;
    static mut debug_break_level: i32;
    static mut debug_tick: i32;
    static mut got_int: bool;
    static mut do_profiling: i32;
    static mut time_fd: *mut c_void;
    static mut p_verbose: i64;
    static mut p_enc: *mut u8;
    #[cfg(windows)]
    static mut p_ffs: *const u8;

    fn expand_env_save(name: *mut u8) -> *mut u8;
    fn has_autocmd(event: i32, name: *mut u8, buffer: *mut c_void) -> bool;
    fn aborting() -> bool;
    fn vimrc_found(name: *mut u8, env: *const u8);
    fn verbose_enter();
    fn verbose_leave();
    fn dbg_find_breakpoint(file: bool, name: *mut u8, after: i32) -> i32;
    fn time_push(relative: *mut u64, start: *mut u64);
    fn time_pop(relative: u64);
    fn prof_child_enter(start: *mut u64);
    fn prof_child_exit(start: *mut u64);
    fn save_funccal(entry: *mut SavedCall);
    fn restore_funccal();
    fn has_profiling(file: bool, name: *mut u8, force: *mut bool) -> bool;
    fn profile_init(item: *mut c_void);
    fn profile_start() -> u64;
    fn profile_end(start: u64) -> u64;
    fn profile_sub_wait(wait: u64, total: u64) -> u64;
    fn convert_setup(conv: *mut Conversion, from: *const u8, to: *const u8) -> i32;
    fn string_convert(conv: *const Conversion, text: *mut u8, len: *mut usize) -> *mut u8;
    fn fclose(file: *mut c_void) -> i32;
}
unsafe extern "C-unwind" {
    fn apply_autocmds(
        event: i32,
        name: *const core::ffi::c_char,
        io: *const core::ffi::c_char,
        force: bool,
        buf: *mut c_void,
    ) -> bool;
    fn nlua_exec_ga(lines: *mut GArray, name: *mut u8);
    fn nlua_exec_file(name: *const core::ffi::c_char) -> bool;
    fn do_cmdline(line: *mut u8, get: Getter, cookie: *mut c_void, flags: i32) -> i32;
    fn getsourceline(c: i32, cookie: *mut c_void, indent: i32, concat: bool) -> *mut u8;
}

unsafe fn duplicate(name: *const u8) -> *mut u8 {
    unsafe { reovim_xstrdup(name, &raw const reovim_allocation_host) }
}
unsafe fn free(name: *mut u8) {
    unsafe { reovim_xfree(name.cast(), &raw const reovim_allocation_host) }
}
unsafe fn autocmd(event: i32, name: *mut u8) -> bool {
    unsafe { apply_autocmds(event, name.cast(), name.cast(), false, curbuf) }
}
unsafe fn verbose(kind: i32, name: *const u8) {
    unsafe {
        if p_verbose > 1 {
            verbose_enter();
            (reovim_source_engine.message)(kind, name);
            verbose_leave();
        }
    }
}
unsafe fn script(id: i32) -> *mut c_void {
    unsafe {
        *script_items
            .data
            .cast::<*mut c_void>()
            .add((id - 1) as usize)
    }
}
unsafe fn script_name(item: *mut c_void) -> *mut u8 {
    unsafe { load(item, reovim_runtime_stack_fields.script_name) }
}

unsafe fn start_profile(item: *mut c_void) {
    unsafe {
        let h = &reovim_source_engine;
        let mut force = false;
        if !load::<bool>(item, h.prof) && has_profiling(true, script_name(item), &mut force) {
            profile_init(item);
            field::<bool>(item, h.force).write(force);
        }
        if load::<bool>(item, h.prof) {
            *field::<i32>(item, h.count) += 1;
            field::<u64>(item, h.start).write(profile_start());
            field::<u64>(item, h.children).write(0);
        }
    }
}
unsafe fn finish_profile(item: *mut c_void, wait: u64) {
    unsafe {
        let h = &reovim_source_engine;
        if load::<bool>(item, h.prof) {
            let elapsed = profile_sub_wait(wait, profile_end(load(item, h.start)));
            field::<u64>(item, h.start).write(elapsed);
            field::<u64>(item, h.total).write(reovim_profile_add(load(item, h.total), elapsed));
            field::<u64>(item, h.own).write(reovim_profile_self(
                load(item, h.own),
                elapsed,
                load(item, h.children),
            ));
        }
    }
}

unsafe fn buffer_is_lua() -> bool {
    unsafe {
        let h = &reovim_source_engine;
        let ft = load::<*const u8>(curbuf, h.ft);
        let name = load::<*const u8>(curbuf, h.fname);
        (!ft.is_null() && CStr::from_ptr(ft.cast()) == c"lua")
            || (!name.is_null() && native_paths().path_with_extension(name, c"lua".as_ptr().cast()))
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
            convert_setup(conversion, c"utf-8".as_ptr().cast(), p_enc);
            let text = line.add(3);
            let converted = string_convert(conversion.cast_const(), text, ptr::null_mut());
            let replacement = if converted.is_null() {
                duplicate(text)
            } else {
                converted
            };
            free(line);
            line = replacement;
        }
        // Nested Ex getters recognize scripts by the native callback's address.
        do_cmdline(line, getsourceline, raw, 0x01 | 0x02 | 0x04);
        line
    }
}

unsafe fn alternate_rc(name: *mut u8) -> bool {
    unsafe {
        let tail = native_paths().tail(name);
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

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn reovim_do_source_ext(
    fname: *mut u8,
    check_other: bool,
    is_vimrc: i32,
    ret_sid: *mut i32,
    eap: *const c_void,
    ex_lua: bool,
    text: *const u8,
) -> i32 {
    unsafe {
        let h = &reovim_source_engine;
        assert_eq!(size_of::<Cookie>(), h.cookie_size);
        assert_eq!(offset_of!(Cookie, conversion), h.conv_offset);
        let mut cookie: Cookie = core::mem::zeroed();
        let saved_break_level = debug_break_level;
        let mut name = if fname.is_null() {
            debug_assert!(text.is_null());
            super::commands::reovim_do_source_buffer_init(
                ptr::from_mut(&mut cookie).cast(),
                eap.cast(),
                ex_lua,
            )
        } else if !text.is_null() {
            super::lines::reovim_do_source_str_init(ptr::from_mut(&mut cookie).cast(), text);
            duplicate(fname)
        } else {
            let expanded = expand_env_save(fname);
            if expanded.is_null() {
                return 0;
            }
            let name = native_paths().fix_name(expanded);
            free(expanded);
            if !name.is_null() && reovim_os_isdir(name) {
                (h.message)(0, fname);
                free(name);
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
            free(name);
            return 1;
        }
        if text.is_null() {
            if has_autocmd(h.source_cmd, name, ptr::null_mut()) && autocmd(h.source_cmd, name) {
                let ok = !aborting();
                if ok {
                    autocmd(h.source_post, name);
                }
                free(name);
                return i32::from(ok);
            }
            autocmd(h.source_pre, name);
        }
        if !cookie.from_memory {
            cookie.file = super::commands::reovim_fopen_noinh_readbin(name);
        }
        if cookie.file.is_null() && check_other && alternate_rc(name) {
            cookie.file = super::commands::reovim_fopen_noinh_readbin(name);
        }
        if cookie.file.is_null() && !cookie.from_memory {
            verbose(1, fname);
            free(name);
            return 0;
        }
        verbose(2, fname);
        if is_vimrc == 1 {
            vimrc_found(name, c"MYVIMRC".as_ptr().cast());
        }
        #[cfg(windows)]
        {
            cookie.fileformat = if *p_ffs == 0 { 1 } else { -1 };
        }
        cookie.breakpoint = dbg_find_breakpoint(true, name, 0);
        cookie.filename = name;
        cookie.tick = debug_tick;
        cookie.level = ex_nesting_level;

        let timed = !time_fd.is_null();
        let (mut relative, mut start, mut wait) = (0, 0, 0);
        if timed {
            time_push(&mut relative, &mut start);
        }
        let profiling = do_profiling == 1;
        if profiling {
            prof_child_enter(&mut wait);
        }
        let mut call = MaybeUninit::<SavedCall>::uninit();
        save_funccal(call.as_mut_ptr());
        let saved_context = current_sctx;
        *h.sequence += 1;
        current_sctx.sequence = *h.sequence;
        let mut item = ptr::null_mut();
        if sid > 0 {
            item = script(sid);
        } else if text.is_null() {
            item = super::scripts::reovim_new_script_item(name, &mut sid);
            field::<bool>(item, h.lua)
                .write(native_paths().path_with_extension(name, c"lua".as_ptr().cast()));
            // The script now owns the original name. SourcePost needs a private copy.
            name = duplicate(script_name(item));
            if !ret_sid.is_null() {
                *ret_sid = sid;
            }
        }
        if text.is_null() || !super::scripts::reovim_script_is_lua(current_sctx.id) {
            current_sctx.id = sid;
            current_sctx.line = 0;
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
        let stack_len = exestack.len;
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
            nlua_exec_file(name.cast());
        } else {
            firstline = source_vim(&raw mut cookie);
        }

        if profiling && !item.is_null() {
            // A recursive source may grow the script table.
            finish_profile(script(current_sctx.id), wait);
        }
        if got_int {
            (h.message)(4, ptr::null());
        }
        (h.check_stack)(stack_len);
        reovim_estack_pop();
        verbose(3, fname);
        if timed {
            (h.time_message)(fname, &mut start);
            time_pop(relative);
        }
        let post = !got_int;
        if saved_break_level > ex_nesting_level && debug_break_level == ex_nesting_level {
            debug_break_level += 1;
        }
        current_sctx = saved_context;
        restore_funccal();
        if profiling {
            prof_child_exit(&mut wait);
        }
        if !cookie.file.is_null() {
            fclose(cookie.file);
        }
        if cookie.from_memory {
            reovim_ga_clear_strings(&raw const reovim_array_host, &mut cookie.lines);
        }
        free(cookie.next);
        free(firstline);
        convert_setup(&mut cookie.conversion, ptr::null(), ptr::null());
        if text.is_null() && post {
            autocmd(h.source_post, name);
        }
        free(name);
        1
    }
}
