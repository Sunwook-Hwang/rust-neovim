//! Ex Normal execution, saved typeahead and debugger state on Native-owned storage.
use super::{
    arguments::reovim_cmd_check_nextcmd,
    filename::FilenameHost,
    lifecycle::{LifecycleHost, reovim_cmd_expression_locked},
    lines::{Getter, LineHost, reovim_cmd_getline_cookie, reovim_cmd_getline_equal},
    operations::{OperationHost, Operator, cursor},
    ranges::{Exarg, RangeHost, read},
    services::ServiceHost,
};
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc},
    ex_eval::lifecycle::LifecycleHost as ExceptionLifecycle,
    garray::string_len,
    input::buffer::{SavedTypeahead, TypeBuffer},
};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct SavedState {
    pub scroll: i32,
    pub restart: i32,
    pub did_out: bool,
    pub state: i32,
    pub finish: bool,
    pub count: i32,
    pub register: i32,
    pub pending_register: bool,
    pub typeahead: SavedTypeahead,
}
#[repr(C)]
pub struct DebugState {
    pub try_level: i32,
    pub force_abort: i32,
    pub caught: *mut c_void,
    pub exception: *mut u8,
    pub throwpoint: *mut u8,
    pub errors: i32,
    pub interrupted: i32,
    pub thrown: bool,
    pub rethrow: i32,
    pub check_stack: i32,
    pub current: *mut c_void,
}
#[repr(C)]
pub struct NormalCommandHost {
    pub range: *const RangeHost,
    pub operations: *const OperationHost,
    pub lifecycle: *const LifecycleHost,
    pub exceptions: *const ExceptionLifecycle,
    pub filename: *const FilenameHost,
    pub services: *const ServiceHost,
    pub lines: *const LineHost,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub scroll: *mut i32,
    pub restart: *mut i32,
    pub did_out: *mut bool,
    pub state: *mut i32,
    pub finish: *mut bool,
    pub count: *mut i32,
    pub register: *mut i32,
    pub pending_register: *mut bool,
    pub force_restart: *mut bool,
    pub type_buffer: *const TypeBuffer,
    pub from_register: *mut bool,
    pub normal_busy: *mut i32,
    pub maximum_depth: *const i64,
    pub postponed_flags: *mut i32,
    pub postponed_tab: *mut i32,
    pub modifier_split: *const i32,
    pub modifier_tab: *const i32,
    pub synced: *mut bool,
    pub check_stack: *mut bool,
    pub profiling: *const i32,
    pub save_typeahead: unsafe extern "C" fn(*mut SavedTypeahead),
    pub restore_typeahead: unsafe extern "C" fn(*mut SavedTypeahead),
    pub shape: unsafe extern "C" fn(),
    pub cursor_column: unsafe extern "C" fn(*mut c_void),
    pub execute_register: unsafe extern "C-unwind" fn(i32, i32, i32, i32) -> i32,
    pub beep: unsafe extern "C" fn(),
    pub stuff_empty: unsafe extern "C" fn() -> bool,
    pub ex_getter: Option<Getter>,
    pub typed: unsafe extern "C" fn() -> i32,
    pub peek: unsafe extern "C-unwind" fn() -> i32,
    pub update_cursor: unsafe extern "C-unwind" fn(),
    pub normal: unsafe extern "C-unwind" fn(*mut Operator, bool),
    pub insert: unsafe extern "C" fn(*mut u8, i32, i32, bool, bool) -> i32,
    pub cursor_moved: unsafe extern "C" fn(*mut c_void),
    pub mouse: unsafe extern "C" fn(),
    pub window_command: unsafe extern "C-unwind" fn(i32, i32, i32),
    pub virtual_topline: unsafe extern "C" fn(*mut c_void) -> i32,
    pub filled_lines: unsafe extern "C" fn(*mut c_void, i32, i32) -> i32,
    pub scrolloff: unsafe extern "C" fn(*mut c_void) -> i64,
    pub scroll_up: unsafe extern "C" fn(*mut c_void, i32, bool) -> bool,
    pub scroll_down: unsafe extern "C" fn(*mut c_void, i32, i32) -> bool,
    pub redraw: unsafe extern "C" fn(*mut c_void, i32),
    pub correct_cursor: unsafe extern "C" fn(*mut c_void),
    pub check_mark: unsafe extern "C" fn(),
    pub verbose_enter: unsafe extern "C" fn(),
    pub verbose_leave: unsafe extern "C" fn(),
    pub verbose_message: unsafe extern "C-unwind" fn(i32, *const u8),
    pub puts: unsafe extern "C" fn(*const u8),
    pub exception_variable: unsafe extern "C" fn(*mut u8) -> *mut u8,
    pub throwpoint_variable: unsafe extern "C" fn(*mut u8) -> *mut u8,
    pub function_getter: *const c_void,
    pub source_getter: *const c_void,
    pub function_line: unsafe extern "C" fn(*mut c_void),
    pub script_line: unsafe extern "C" fn(),
    pub estack_push: unsafe extern "C" fn(i32, *mut u8, i32) -> *mut c_void,
    pub estack_pop: unsafe extern "C" fn(),
    pub estack_check: unsafe extern "C" fn(i32),
    pub format_uncaught: unsafe extern "C" fn(*mut u8, usize, *const u8),
    pub multiline_error: unsafe extern "C-unwind" fn(*const u8, bool),
}
unsafe fn id(h: &NormalCommandHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
unsafe fn slot<T>(p: *mut c_void, i: usize, h: &NormalCommandHost) -> *mut T {
    unsafe { p.cast::<u8>().add(*h.offsets.add(i)).cast() }
}
unsafe fn win(h: &NormalCommandHost) -> *mut c_void {
    unsafe { *(*h.range).window }
}
/// # Safety
/// Saved storage is uninitialized but aligned; active fields are filled before typeahead service reads them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_save_current_state(
    saved: *mut SavedState,
    host: *const NormalCommandHost,
) -> bool {
    unsafe {
        let h = &*host;
        ptr::addr_of_mut!((*saved).scroll).write(*h.scroll);
        ptr::addr_of_mut!((*saved).restart).write(*h.restart);
        ptr::addr_of_mut!((*saved).did_out).write(*h.did_out);
        ptr::addr_of_mut!((*saved).state).write(*h.state);
        ptr::addr_of_mut!((*saved).finish).write(*h.finish);
        ptr::addr_of_mut!((*saved).count).write(*h.count);
        ptr::addr_of_mut!((*saved).register).write(*h.register);
        ptr::addr_of_mut!((*saved).pending_register).write(*h.pending_register);
        *h.scroll = 0;
        *h.restart = 0;
        (h.save_typeahead)(ptr::addr_of_mut!((*saved).typeahead));
        (*saved).typeahead.valid
    }
}
/// # Safety
/// Saved storage came from the matching Native/Rust save and retains owned typeahead buffers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_restore_current_state(
    saved: *mut SavedState,
    host: *const NormalCommandHost,
) {
    unsafe {
        let h = &*host;
        (h.restore_typeahead)(ptr::addr_of_mut!((*saved).typeahead));
        *h.scroll = (*saved).scroll;
        if *h.force_restart {
            *h.force_restart = false;
        } else {
            *h.restart = (*saved).restart;
        }
        *h.finish = (*saved).finish;
        *h.count = (*saved).count;
        *h.register = (*saved).register;
        *h.pending_register = (*saved).pending_register;
        *h.did_out |= (*saved).did_out;
        *h.state = (*saved).state;
        (h.shape)();
    }
}
/// # Safety
/// Debugger state stores each active global; Native variable setters transfer borrowed values as before.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_save_debug(saved: *mut DebugState, host: *const NormalCommandHost) {
    unsafe {
        let h = &*host;
        let life = &*h.exceptions;
        let e = &*life.primitive;
        ptr::addr_of_mut!((*saved).try_level).write(*e.try_level);
        *e.try_level = 0;
        ptr::addr_of_mut!((*saved).force_abort).write(i32::from(*e.force_abort));
        *e.force_abort = false;
        ptr::addr_of_mut!((*saved).caught).write((*life.caught).cast());
        *life.caught = ptr::null_mut();
        ptr::addr_of_mut!((*saved).exception).write((h.exception_variable)(ptr::null_mut()));
        ptr::addr_of_mut!((*saved).throwpoint).write((h.throwpoint_variable)(ptr::null_mut()));
        ptr::addr_of_mut!((*saved).errors).write(*e.errors);
        *e.errors = 0;
        ptr::addr_of_mut!((*saved).interrupted).write(i32::from(*e.interrupted));
        *e.interrupted.cast_mut() = false;
        ptr::addr_of_mut!((*saved).thrown).write(*e.thrown);
        *e.thrown = false;
        ptr::addr_of_mut!((*saved).rethrow).write(i32::from(*e.rethrow));
        *e.rethrow = false;
        ptr::addr_of_mut!((*saved).check_stack).write(i32::from(*h.check_stack));
        *h.check_stack = false;
        ptr::addr_of_mut!((*saved).current).write(*e.current);
        *e.current = ptr::null_mut();
    }
}
/// # Safety
/// Debugger storage follows the original struct dbg_stuff layout and matching save lifetime.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_restore_debug(
    saved: *mut DebugState,
    host: *const NormalCommandHost,
) {
    unsafe {
        let h = &*host;
        let life = &*h.exceptions;
        let e = &*life.primitive;
        *life.suppress = false;
        *e.try_level = (*saved).try_level;
        *e.force_abort = (*saved).force_abort != 0;
        *life.caught = (*saved).caught.cast();
        (h.exception_variable)((*saved).exception);
        (h.throwpoint_variable)((*saved).throwpoint);
        *e.errors = (*saved).errors;
        *e.interrupted.cast_mut() = (*saved).interrupted != 0;
        *e.thrown = (*saved).thrown;
        *e.rethrow = (*saved).rethrow != 0;
        *h.check_stack = (*saved).check_stack != 0;
        *e.current = (*saved).current;
    }
}
/// # Safety
/// Register/typeahead callbacks may execute nested commands; globals are refreshed on every loop iteration.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_at(e: *mut Exarg, host: *const NormalCommandHost) {
    unsafe {
        let h = &*host;
        let old_len = (*h.type_buffer).length;
        (*cursor(&*h.operations)).line = (*e).line2;
        (h.cursor_column)(win(h));
        let register = if *(*e).arg == 0 {
            i32::from(b'@')
        } else {
            i32::from(*(*e).arg)
        };
        let mut p = *(*h.filename).cpoptions;
        let mut option = false;
        while *p != 0 {
            if *p == id(h, 0) as u8 {
                option = true;
                break;
            }
            p = p.add(1);
        }
        if (h.execute_register)(register, 1, i32::from(option), 1) == 0 {
            (h.beep)();
            return;
        }
        let old = *h.from_register;
        *h.from_register = true;
        loop {
            if (h.stuff_empty)() && (*h.type_buffer).length <= old_len {
                break;
            }
            ((*h.services).command)(ptr::null_mut(), h.ex_getter, ptr::null_mut(), id(h, 1));
        }
        *h.from_register = old;
    }
}
/// # Safety
/// Operator storage is initialized including Native padding; every Normal service may update typeahead/interrupt.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_execute_normal(
    typed: bool,
    peek: bool,
    host: *const NormalCommandHost,
) {
    unsafe {
        let h = &*host;
        let mut op = mem::MaybeUninit::<Operator>::zeroed();
        *h.finish = false;
        loop {
            let available = !(h.stuff_empty)()
                || ((typed || (h.typed)() == 0) && (*h.type_buffer).length > 0)
                || (peek && {
                    let c = (h.peek)();
                    c != 0 && c != 3
                });
            if !available || *(*(*h.exceptions).primitive).interrupted {
                break;
            }
            (h.update_cursor)();
            (h.normal)(op.as_mut_ptr(), true);
        }
    }
}
/// # Safety
/// Command is terminated and Native typeahead owns its inserted copy.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_execute_normal_command(
    cmd: *mut u8,
    remap: i32,
    silent: bool,
    host: *const NormalCommandHost,
) {
    unsafe {
        let h = &*host;
        (h.insert)(cmd, remap, 0, true, silent);
        reovim_execute_normal(false, false, host);
    }
}
/// # Safety
/// Range and character callbacks retain Native cursor, trailing special-byte and recursive Normal semantics.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_normal(e: *mut Exarg, host: *const NormalCommandHost) {
    unsafe {
        let h = &*host;
        let file = &*h.filename;
        if !(*slot::<*mut c_void>(*(*h.range).buffer, 0, h)).is_null() && *h.state & id(h, 2) != 0 {
            (file.error)(
                c"Can't re-enter normal mode from terminal mode"
                    .as_ptr()
                    .cast(),
            );
            return;
        }
        if reovim_cmd_expression_locked(h.lifecycle) {
            (file.error)((file.error_text)(14));
            return;
        }
        if i64::from(*h.normal_busy) >= *h.maximum_depth {
            (file.error)((file.error_text)(15));
            return;
        }
        let mut extra = 0;
        let mut p = (*e).arg;
        while *p != 0 {
            let mut n = (file.character_length)(p) - 1;
            while n > 0 {
                p = p.add(1);
                if *p == id(h, 3) as u8 {
                    extra += 2;
                }
                n -= 1;
            }
            p = p.add(1);
        }
        let mut arg = ptr::null_mut();
        if extra > 0 {
            arg = reovim_xmalloc(
                string_len((*e).arg) + extra as usize + 1,
                (*(*(*h.range).lookup).arguments).allocation,
            )
            .cast::<u8>();
            let mut len = 0;
            p = (*e).arg;
            while *p != 0 {
                *arg.add(len) = *p;
                len += 1;
                let mut n = (file.character_length)(p) - 1;
                while n > 0 {
                    p = p.add(1);
                    *arg.add(len) = *p;
                    len += 1;
                    if *p == id(h, 3) as u8 {
                        *arg.add(len) = id(h, 4) as u8;
                        *arg.add(len + 1) = id(h, 5) as u8;
                        len += 2;
                    }
                    n -= 1;
                }
                *arg.add(len) = 0;
                p = p.add(1);
            }
        }
        *h.normal_busy += 1;
        let mut saved = mem::MaybeUninit::<SavedState>::uninit();
        if reovim_save_current_state(saved.as_mut_ptr(), host) {
            loop {
                if (*e).addr_count != 0 {
                    (*cursor(&*h.operations)).line = (*e).line1;
                    (*e).line1 += 1;
                    (*cursor(&*h.operations)).col = 0;
                    (h.cursor_moved)(win(h));
                }
                reovim_execute_normal_command(
                    if arg.is_null() { (*e).arg } else { arg },
                    if (*e).forceit != 0 {
                        id(h, 6)
                    } else {
                        id(h, 7)
                    },
                    false,
                    host,
                );
                if (*e).addr_count <= 0
                    || (*e).line1 > (*e).line2
                    || *(*(*h.exceptions).primitive).interrupted
                {
                    break;
                }
            }
        }
        (h.update_cursor)();
        reovim_restore_current_state(saved.as_mut_ptr(), host);
        *h.normal_busy -= 1;
        (h.mouse)();
        (h.shape)();
        reovim_xfree(arg.cast(), (*(*(*h.range).lookup).arguments).allocation);
    }
}
/// # Safety
/// Parser has ensured a command character; postponed modifiers remain shared globals across window dispatch.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_wincmd(e: *mut Exarg, host: *const NormalCommandHost) {
    unsafe {
        let h = &*host;
        let mut extra = 0;
        let p = if matches!(*(*e).arg, b'g' | 7) {
            if *(*e).arg.add(1) == 0 {
                ((*h.filename).error)(((*h.filename).error_text)(13));
                return;
            }
            extra = i32::from(*(*e).arg.add(1));
            (*e).arg.add(2)
        } else {
            (*e).arg.add(1)
        };
        (*e).nextcmd = reovim_cmd_check_nextcmd(p);
        let p = crate::text::reovim_text_skipwhite(p);
        if *p != 0 && *p != b'"' && (*e).nextcmd.is_null() {
            ((*h.filename).error)(((*h.filename).error_text)(13));
        } else if (*e).skip == 0 {
            *h.postponed_flags = *h.modifier_split;
            *h.postponed_tab = *h.modifier_tab;
            (h.window_command)(
                i32::from(*(*e).arg as i8),
                if (*e).addr_count > 0 { (*e).line2 } else { 0 },
                extra,
            );
            *h.postponed_flags = 0;
            *h.postponed_tab = 0;
        }
    }
}
/// # Safety
/// Scrollbind iteration follows live Native window lists and refreshes current-window options across callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ex_syncbind(host: *const NormalCommandHost) {
    unsafe {
        let h = &*host;
        let old = (*cursor(&*h.operations)).line;
        ((*h.operations).mark)();
        let mut top = 1;
        if *slot::<i32>(win(h), 1, h) != 0 {
            top = (h.virtual_topline)(win(h));
            let mut w = *(*h.range).first_window;
            while !w.is_null() {
                let b = *slot::<*mut c_void>(w, 3, h);
                if *slot::<i32>(w, 1, h) != 0 && !b.is_null() {
                    let y = (h.filled_lines)(w, 1, read(b, 4, &*h.range))
                        - (h.scrolloff)(win(h)) as i32;
                    top = top.min(y);
                }
                w = read(w, 5, &*h.range);
            }
            top = top.max(1);
        }
        let mut w = *(*h.range).first_window;
        while !w.is_null() {
            if *slot::<i32>(w, 1, h) != 0 {
                let y = top - (h.virtual_topline)(w);
                if y > 0 {
                    (h.scroll_up)(w, y, true);
                } else {
                    (h.scroll_down)(w, -y, 1);
                }
                *slot::<i32>(w, 4, h) = top;
                (h.redraw)(w, id(h, 8));
                (h.correct_cursor)(w);
                *slot::<bool>(w, 5, h) = true;
            }
            w = read(w, 5, &*h.range);
        }
        if *slot::<i32>(win(h), 1, h) != 0 {
            *h.synced = true;
            (h.check_mark)();
            if old != (*cursor(&*h.operations)).line {
                (h.insert)(c"\x0f".as_ptr().cast_mut().cast(), id(h, 6), 0, true, false);
            }
        }
    }
}
/// # Safety
/// Verbose callbacks borrow the original command and preserve scroll/no-wait accounting.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_verbose_command(
    line: i32,
    cmd: *mut u8,
    host: *const NormalCommandHost,
) {
    unsafe {
        let h = &*host;
        let life = &*h.exceptions;
        *life.no_wait += 1;
        (h.verbose_enter)();
        (h.verbose_message)(line, cmd);
        if *life.silent == 0 {
            (h.puts)(c"\n".as_ptr().cast());
        }
        (h.verbose_leave)();
        *life.no_wait -= 1;
    }
}
/// # Safety
/// Conditional-stack offsets and getter identities follow Native profiling lifecycle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ex_profile_command(
    e: *const Exarg,
    stack: *mut c_void,
    getter: Option<Getter>,
    cookie: *mut c_void,
    host: *const NormalCommandHost,
) {
    unsafe {
        let h = &*host;
        let index = *slot::<i32>(stack, 6, h);
        let flags = slot::<i32>(stack, 7, h);
        let active = |i: i32| *flags.offset(i as isize);
        if *h.profiling == id(h, 9)
            && ((*e).skip == 0 || index == 0 || (index > 0 && active(index - 1) & id(h, 10) != 0))
        {
            let ex = &*(*h.exceptions).primitive;
            let mut skip = *ex.errors != 0 || *ex.interrupted || *ex.thrown;
            if (*e).cmdidx == id(h, 11) {
                skip = !skip
                    && !(index >= 0
                        && active(index) & id(h, 12) != 0
                        && active(index) & id(h, 13) == 0);
            } else if (*e).cmdidx == id(h, 14) || (*e).cmdidx == id(h, 15) {
                skip = skip || !(index >= 0 && active(index) & (id(h, 10) | id(h, 16)) == 0);
            } else if (*e).cmdidx == id(h, 17) {
                skip = false;
            } else if !(18..22).any(|i| (*e).cmdidx == id(h, i)) {
                skip = (*e).skip != 0;
            }
            if !skip {
                let getter = getter.map_or(ptr::null(), |f| f as *const c_void);
                if reovim_cmd_getline_equal(getter, cookie, h.function_getter, h.lines) {
                    (h.function_line)(reovim_cmd_getline_cookie(getter, cookie, h.lines));
                } else if reovim_cmd_getline_equal(getter, cookie, h.source_getter, h.lines) {
                    (h.script_line)();
                }
            }
        }
    }
}

crate::foundations::layout!(
    reovim_ex_normal_savedstate_layout,
    SavedState {
        scroll,
        restart,
        did_out,
        state,
        finish,
        count,
        register,
        pending_register,
        typeahead
    }
);

crate::foundations::layout!(
    reovim_ex_normal_debugstate_layout,
    DebugState {
        try_level,
        force_abort,
        caught,
        exception,
        throwpoint,
        errors,
        interrupted,
        thrown,
        rethrow,
        check_stack,
        current
    }
);

crate::foundations::layout!(
    reovim_ex_normal_normalcommandhost_layout,
    NormalCommandHost {
        range,
        operations,
        lifecycle,
        exceptions,
        filename,
        services,
        lines,
        offsets,
        ids,
        scroll,
        restart,
        did_out,
        state,
        finish,
        count,
        register,
        pending_register,
        force_restart,
        type_buffer,
        from_register,
        normal_busy,
        maximum_depth,
        postponed_flags,
        postponed_tab,
        modifier_split,
        modifier_tab,
        synced,
        check_stack,
        profiling,
        save_typeahead,
        restore_typeahead,
        shape,
        cursor_column,
        execute_register,
        beep,
        stuff_empty,
        ex_getter,
        typed,
        peek,
        update_cursor,
        normal,
        insert,
        cursor_moved,
        mouse,
        window_command,
        virtual_topline,
        filled_lines,
        scrolloff,
        scroll_up,
        scroll_down,
        redraw,
        correct_cursor,
        check_mark,
        verbose_enter,
        verbose_leave,
        verbose_message,
        puts,
        exception_variable,
        throwpoint_variable,
        function_getter,
        source_getter,
        function_line,
        script_line,
        estack_push,
        estack_pop,
        estack_check,
        format_uncaught,
        multiline_error
    }
);

/// # Safety
/// Exception/message ownership transfers exactly once; diagnostics can reenter and change the live exception stack.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_handle_did_throw(host: *const NormalCommandHost) {
    unsafe {
        let h = &*host;
        let life = &*h.exceptions;
        let primitive = &*life.primitive;
        assert!(!(*primitive.current).is_null());
        let mut text = ptr::null_mut();
        let mut messages = ptr::null_mut();
        let exception = (*primitive.current).cast::<crate::ex_eval::lifecycle::Exception>();
        let file = &*h.filename;
        let allocation = (*(*(*h.range).lookup).arguments).allocation;
        match (*exception).kind {
            0 => {
                (h.format_uncaught)(file.io, file.io_size, (*exception).value);
                text = crate::allocation::reovim_xstrdup(file.io, allocation);
            }
            1 => {
                messages = (*exception).messages;
                (*exception).messages = ptr::null_mut();
            }
            _ => {}
        }
        crate::runtime::reovim_estack_push(
            id(h, 22),
            (*exception).throw_name,
            (*exception).throw_line,
        );
        let stack_len = (*(*h.lines).stack).len;
        (*(*primitive.current).cast::<crate::ex_eval::lifecycle::Exception>()).throw_name =
            ptr::null_mut();
        crate::ex_eval::lifecycle::reovim_discard_current_exception(h.exceptions);
        if *primitive.silent == 0 {
            *life.suppress = true;
            *primitive.force_abort = true;
        }
        if !messages.is_null() {
            loop {
                let next = (*messages).next;
                (h.multiline_error)((*messages).message, (*messages).multiline);
                reovim_xfree((*messages).message.cast(), allocation);
                reovim_xfree((*messages).source.cast(), allocation);
                reovim_xfree(messages.cast(), allocation);
                messages = next;
                if messages.is_null() {
                    break;
                }
            }
        } else if !text.is_null() {
            (file.error)(text);
            reovim_xfree(text.cast(), allocation);
        }
        reovim_xfree((file.sourcing_name)().cast_mut().cast(), allocation);
        (h.estack_check)(stack_len);
        crate::runtime::reovim_estack_pop();
    }
}
