//! Lua invocation and reference ownership, without Rust destructors across Lua errors.
use super::*;
const REGISTRY: i32 = -10000;
const GLOBALS: i32 = -10002;
#[repr(C)]
pub struct RefState {
    nil: i32,
    empty_dict: i32,
    count: i32,
}
#[repr(C)]
pub struct Module {
    name: *const u8,
    data: *const u8,
    size: usize,
}
#[repr(C)]
pub struct RuntimeHost {
    pub cursor_owner: *const crate::cursor::CursorHost,
    converter: *const ConverterHost,
    global: *mut *mut State,
    refs: *mut *mut RefState,
    fast: *mut i32,
    script: *mut bool,
    ref_size: usize,
    track_ref: unsafe extern "C-unwind" fn(*mut RefState, i32, bool),
    message: unsafe extern "C-unwind" fn(*const u8, usize, *const u8, bool),
    translate: unsafe extern "C-unwind" fn(*const u8) -> *const u8,
    api_error: unsafe extern "C-unwind" fn(*mut ApiError, i32, usize, *const u8),
    secure: unsafe extern "C-unwind" fn() -> bool,
    clear_error: unsafe extern "C-unwind" fn(*mut ApiError),
    io_buffer: *mut u8,
    io_size: usize,
    memory_error: i32,
    callback_noexit: i32,
    out_of_memory: unsafe extern "C-unwind" fn(),
    thread_out_of_memory: unsafe extern "C-unwind" fn(*mut State),
    queue_error: unsafe extern "C-unwind" fn(*mut u8, i32, bool),
    closing: *const bool,
    namespace: *const u32,
    queue_schedule: unsafe extern "C-unwind" fn(i32, u32),
    textlock: *mut i32,
    expr_lock: *mut i32,
    remove_ui: unsafe extern "C-unwind" fn(u32, bool),
    callable_ok: i32,
    callable_error: i32,
    modules: *const Module,
    module_count: usize,
    disable_preload: *const bool,
    module_loader: unsafe extern "C-unwind" fn(*mut State) -> i32,
    stderr_error: unsafe extern "C-unwind" fn(*const u8),
    getenv: unsafe extern "C-unwind" fn(*const u8) -> *mut u8,
    interrupted: *mut bool,
    fast_error: *const u8,
    timer_size: usize,
    timer_events_offset: usize,
    timer_init: unsafe extern "C-unwind" fn(*mut c_void),
    timer_start: unsafe extern "C-unwind" fn(*mut c_void, u64),
    timer_stop: unsafe extern "C-unwind" fn(*mut c_void),
    timer_close: unsafe extern "C-unwind" fn(*mut c_void),
    events: *const *mut c_void,
    fast_events: *const *mut c_void,
    queue_empty: unsafe extern "C-unwind" fn(*mut c_void) -> bool,
    process_events: unsafe extern "C-unwind" fn(*mut c_void),
    poll_events: unsafe extern "C-unwind" fn(i64) -> bool,
    hrtime: unsafe extern "C-unwind" fn() -> u64,
    ui_flush: unsafe extern "C-unwind" fn(),
    get_char: unsafe extern "C-unwind" fn() -> i32,
    array: *const crate::garray::ArrayHost,
    queue_print: unsafe extern "C-unwind" fn(*mut u8, i32, bool),
    display_print: unsafe extern "C-unwind" fn(*mut PrintMessage, *mut bool),
    format_print_error: unsafe extern "C-unwind" fn(*mut u8, usize, i32, usize, *const u8) -> usize,
    require_ref: *mut i32,
    time_file: *const *mut c_void,
    require_wrapper: unsafe extern "C-unwind" fn(*mut State) -> i32,
    time_push: unsafe extern "C-unwind" fn(*mut u64, *mut u64),
    time_pop: unsafe extern "C-unwind" fn(u64),
    require_message: unsafe extern "C-unwind" fn(*const u8, *const u64),
    stdin_open: unsafe extern "C-unwind" fn(*mut c_void) -> i32,
    stdin_read: unsafe extern "C-unwind" fn(*mut c_void, *mut u8, usize) -> isize,
    file_close: unsafe extern "C-unwind" fn(*mut c_void, bool) -> i32,
    source_buffer: unsafe extern "C-unwind" fn(*const c_void, bool),
    script_get: unsafe extern "C-unwind" fn(*mut c_void, *mut usize) -> *mut u8,
    argument_required: unsafe extern "C-unwind" fn(),
    format_print_expression: unsafe extern "C-unwind" fn(*mut u8, usize, *const u8),
    equal_command: i32,
    expansion_ref: usize,
    expansion_pattern: usize,
    expansion_line: usize,
    expansion_column: usize,
    expansion_results: *mut crate::garray::GArray,
    rpc_call: unsafe extern "C-unwind" fn(
        u64,
        *const u8,
        ApiArray,
        *mut *mut allocation::Block,
        *mut ApiError,
    ) -> ApiObject,
    rpc_event: unsafe extern "C-unwind" fn(u64, *const u8, ApiArray) -> bool,
    invalid_channel: unsafe extern "C-unwind" fn(*mut ApiError, u64),
    key_recursive: *mut bool,
    modifiers: *const i32,
    special_key: unsafe extern "C-unwind" fn(i32, i32, bool, *mut u8) -> u32,
    unescape_key: unsafe extern "C-unwind" fn(*mut u8),
    values: *const crate::value::ValueHost,
    find_function: unsafe extern "C-unwind" fn(*const u8) -> *const c_void,
    fast_function_offset: usize,
    format_function_name: unsafe extern "C-unwind" fn(*mut u8, usize, *const u8),
    argument_conversion_error: unsafe extern "C-unwind" fn(*mut ApiError, i32),
    force_abort: *mut bool,
    suppress_errthrow: *mut bool,
    did_throw: *mut bool,
    did_emsg: *mut i32,
    script_context: *mut crate::value::expression::evaluator::parser::ScriptContext,
    lua_context:
        unsafe extern "C-unwind" fn() -> crate::value::expression::evaluator::parser::ScriptContext,
    cursor_line: unsafe extern "C-unwind" fn() -> i32,
    try_enter: unsafe extern "C-unwind" fn(*mut c_void),
    try_leave: unsafe extern "C-unwind" fn(*mut c_void, *mut ApiError),
    state_functions: [unsafe extern "C-unwind" fn(*mut State) -> i32; 13],
    common_functions: [unsafe extern "C-unwind" fn(*mut State) -> i32; 4],
    add_api: unsafe extern "C-unwind" fn(*mut State),
    init_types: unsafe extern "C-unwind" fn(*mut State),
    init_treesitter: unsafe extern "C-unwind" fn(*mut State),
    free_treesitter: unsafe extern "C-unwind" fn(),
    stdlib: *const super::stdlib::StdlibHost,
    open_luv: unsafe extern "C-unwind" fn(*mut State) -> i32,
    luv_main: unsafe extern "C-unwind" fn(*mut State),
    luv_thread: unsafe extern "C-unwind" fn(*mut State),
    windows: bool,
    main_thread_current: unsafe extern "C-unwind" fn() -> bool,
    active: *mut *mut State,
    set_thread_callbacks: unsafe extern "C-unwind" fn(),
    record_main_thread: unsafe extern "C-unwind" fn(),
    track_refs: *mut bool,
    environment_exists: unsafe extern "C-unwind" fn(*const u8, bool) -> bool,
    stderr_write: unsafe extern "C-unwind" fn(*const u8),
    os_exit: unsafe extern "C-unwind" fn(i32) -> !,
    finish_ref_tracking: unsafe extern "C-unwind" fn(*mut RefState),
    exit_free: bool,
    script_is_lua: unsafe extern "C-unwind" fn(i32) -> bool,
    verbose: *const i64,
    debug_size: usize,
    debug_what: usize,
    debug_source: usize,
    debug_line: usize,
    fix_filename: unsafe extern "C-unwind" fn(*const u8) -> *mut u8,
    find_script: unsafe extern "C-unwind" fn(*mut u8) -> i32,
    new_script: unsafe extern "C-unwind" fn(*mut u8, *mut i32) -> *mut c_void,
    script_lua_flag: usize,
    namespace_initialized: unsafe extern "C-unwind" fn(u32) -> bool,
    widget_names: *const *const u8,
    refresh_cmdheight: *mut bool,
    add_ui: unsafe extern "C-unwind" fn(u32, i32, *mut bool),
    warn_ref_leaks: unsafe extern "C-unwind" fn(i32),
    plain_lua_error: unsafe extern "C-unwind" fn(*const u8, *const u8),
    exit_process: unsafe extern "C-unwind" fn(i32) -> !,
    debug_defined: usize,
    home_path: unsafe extern "C-unwind" fn(*const u8) -> *mut u8,
    plain_function_ref: unsafe extern "C-unwind" fn(*mut Arena, i32) -> *mut u8,
    source_function_ref: unsafe extern "C-unwind" fn(*mut Arena, i32, *const u8, i32) -> *mut u8,
    undo_save: unsafe extern "C-unwind" fn(i32, i32) -> i32,
    undo_failure: unsafe extern "C-unwind" fn(),
    current_buffer: *mut *mut c_void,
    buffer_line_count: usize,
    buffer_line: unsafe extern "C-unwind" fn(*mut c_void, i32) -> *mut u8,
    buffer_line_length: unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32,
    replace_line: unsafe extern "C-unwind" fn(i32, *mut u8, bool) -> i32,
    inserted_bytes: unsafe extern "C-unwind" fn(i32, i32, i32, i32),

    redraw_buffer: unsafe extern "C-unwind" fn(i32),
    redraw_code: i32,
    user_input: unsafe extern "C-unwind" fn(*const Value, *mut Value),
    command_ui: unsafe extern "C-unwind" fn() -> bool,
    debug_input_line: unsafe extern "C-unwind" fn(*const u8),
    debug_input_leave: unsafe extern "C-unwind" fn(),
    putchar: unsafe extern "C-unwind" fn(i32),
    user_command_offsets: [usize; 5],
    argument_flags: [u32; 3],
    command_modifiers: *mut c_void,
    modifier_offsets: [usize; 4],
    split_flags: [i32; 6],
    modifier_flags: [i32; 14],
    split_args:
        unsafe extern "C-unwind" fn(*const u8, usize, *mut usize, *mut u8, *mut usize) -> bool,
    format_modifiers: unsafe extern "C-unwind" fn(*mut u8),
    preview_namespace: unsafe extern "C-unwind" fn() -> i32,
    preview_buffer: unsafe extern "C-unwind" fn() -> i32,
}
unsafe extern "C-unwind" {
    fn lua_getfield(state: *mut State, index: i32, key: *const u8);
    fn lua_setfield(state: *mut State, index: i32, key: *const u8);
    fn lua_remove(state: *mut State, index: i32);
    fn lua_insert(state: *mut State, index: i32);
    fn lua_replace(state: *mut State, index: i32);
    fn lua_pcall(state: *mut State, nargs: i32, nresults: i32, handler: i32) -> i32;
    fn luaL_getmetafield(state: *mut State, index: i32, key: *const u8) -> i32;
    fn luaL_callmeta(state: *mut State, index: i32, key: *const u8) -> i32;
    fn luaL_loadbuffer(state: *mut State, text: *const u8, length: usize, name: *const u8) -> i32;
    fn luaL_ref(state: *mut State, index: i32) -> i32;
    fn luaL_unref(state: *mut State, index: i32, reference: i32);
    fn lua_error(state: *mut State) -> i32;
    fn luaL_error(state: *mut State, message: *const u8, ...) -> i32;
    fn lua_newuserdata(state: *mut State, size: usize) -> *mut c_void;
    fn lua_touserdata(state: *mut State, index: i32) -> *mut c_void;
    fn lua_pushcclosure(
        state: *mut State,
        function: unsafe extern "C-unwind" fn(*mut State) -> i32,
        upvalues: i32,
    );
    fn lua_pushlightuserdata(state: *mut State, value: *mut c_void);
    fn luaL_checklstring(state: *mut State, index: i32, size: *mut usize) -> *const u8;
    fn luaL_checkinteger(state: *mut State, index: i32) -> isize;
    fn luaL_checknumber(state: *mut State, index: i32) -> f64;
    fn lua_tointeger(state: *mut State, index: i32) -> isize;
    fn luaL_checktype(state: *mut State, index: i32, kind: i32);
    fn luaL_newstate() -> *mut State;
    fn luaL_openlibs(state: *mut State);
    fn lua_close(state: *mut State);
    fn lua_setmetatable(state: *mut State, index: i32) -> i32;
    fn lua_getstack(state: *mut State, level: i32, info: *mut c_void) -> i32;
    fn lua_getinfo(state: *mut State, what: *const u8, info: *mut c_void) -> i32;
    fn luaL_where(state: *mut State, level: i32);
    fn lua_concat(state: *mut State, count: i32);
    fn lua_isstring(state: *mut State, index: i32) -> i32;
    fn lua_isnumber(state: *mut State, index: i32) -> i32;
    fn lua_call(state: *mut State, args: i32, results: i32);
    fn lua_iscfunction(state: *mut State, index: i32) -> i32;
    fn lua_tocfunction(
        state: *mut State,
        index: i32,
    ) -> Option<unsafe extern "C-unwind" fn(*mut State) -> i32>;

}
macro_rules! runtime {
    ($name:ident,($h:ident $(,$arg:ident:$ty:ty)*)->$ret:ty,$body:block)=>{
        /// # Safety
        /// Native pointers, Lua state, host layouts and callbacks must remain valid.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $name($($arg:$ty,)* host:*const RuntimeHost)->$ret{
            unsafe {let $h=&*host;$body}
        }
    };
}
unsafe fn get_error(state: *mut State, length: *mut usize) -> *const u8 {
    unsafe {
        if luaL_getmetafield(state, -1, c"__tostring".as_ptr().cast()) != 0 {
            if lua_type(state, -1) == 6
                && luaL_callmeta(state, -2, c"__tostring".as_ptr().cast()) != 0
            {
                lua_replace(state, -3);
            }
            pop(state, 1);
        }
        lua_tolstring(state, -1, length)
    }
}
unsafe fn report(state: *mut State, message: *const u8, h: &RuntimeHost) {
    unsafe {
        let mut length = 0;
        let text = get_error(state, &mut length);
        (h.message)(message, length, text, *h.script);
        pop(state, 1);
    }
}
unsafe fn pcall(state: *mut State, nargs: i32, mut nresults: i32) -> i32 {
    unsafe {
        lua_getfield(state, GLOBALS, c"debug".as_ptr().cast());
        lua_getfield(state, -1, c"traceback".as_ptr().cast());
        lua_remove(state, -2);
        lua_insert(state, -2 - nargs);
        let before = lua_gettop(state);
        let status = lua_pcall(state, nargs, nresults, -2 - nargs);
        if status != 0 {
            lua_remove(state, -2);
        } else {
            if nresults == -1 {
                nresults = lua_gettop(state) - (before - nargs - 1);
            }
            lua_remove(state, -1 - nresults);
        }
        status
    }
}
unsafe fn reference(state: *mut State, refs: *mut RefState, index: i32, h: &RuntimeHost) -> i32 {
    unsafe {
        lua_pushvalue(state, index);
        let reference = luaL_ref(state, REGISTRY);
        if reference > 0 {
            (*refs).count = (*refs).count.wrapping_add(1);
            (h.track_ref)(refs, reference, true);
        }
        reference
    }
}
unsafe fn unreference(state: *mut State, refs: *mut RefState, reference: i32, h: &RuntimeHost) {
    unsafe {
        if reference > 0 {
            (*refs).count = (*refs).count.wrapping_sub(1);
            (h.track_ref)(refs, reference, false);
            luaL_unref(state, REGISTRY, reference);
        }
    }
}
unsafe fn duplicate_error(text: *const u8, h: &RuntimeHost) -> *mut u8 {
    unsafe {
        if text.is_null() {
            return ptr::null_mut();
        }
        let allocator = (*h.converter).allocator;
        let length = crate::garray::string_len(text);
        let copy = allocation::reovim_xmalloc(length + 1, allocator).cast::<u8>();
        ptr::copy_nonoverlapping(text, copy, length + 1);
        copy
    }
}
unsafe fn fast_call(
    state: *mut State,
    nargs: i32,
    mut nresults: i32,
    flags: i32,
    h: &RuntimeHost,
) -> i32 {
    unsafe {
        *h.fast = (*h.fast).wrapping_add(1);
        let before = lua_gettop(state);
        let status = pcall(state, nargs, nresults);
        let result = if status != 0 {
            if status == h.memory_error && flags & h.callback_noexit == 0 {
                (h.out_of_memory)();
            }
            let mut length = 0;
            let text = get_error(state, &mut length);
            (h.queue_error)(duplicate_error(text, h), 0, false);
            pop(state, 1);
            -status
        } else {
            if nresults == -1 {
                nresults = lua_gettop(state) - before + nargs + 1;
            }
            nresults
        };
        *h.fast = (*h.fast).wrapping_sub(1);
        result
    }
}
unsafe fn thread_call(
    state: *mut State,
    nargs: i32,
    mut nresults: i32,
    flags: i32,
    callback: bool,
    h: &RuntimeHost,
) -> i32 {
    unsafe {
        let before = lua_gettop(state);
        let status = lua_pcall(state, nargs, nresults, 0);
        if status != 0 {
            if status == h.memory_error && flags & h.callback_noexit == 0 {
                (h.thread_out_of_memory)(state);
            }
            let text = lua_tolstring(state, -1, ptr::null_mut());
            (h.queue_error)(duplicate_error(text, h), if callback { 2 } else { 1 }, true);
            pop(state, 1);
            -status
        } else {
            if nresults == -1 {
                nresults = lua_gettop(state) - before + nargs + 1;
            }
            nresults
        }
    }
}
unsafe fn push_values(
    state: *mut State,
    args: *mut Value,
    count: i32,
    special: bool,
    h: &RuntimeHost,
) {
    unsafe {
        for index in 0..count {
            let argument = args.add(index as usize);
            if (*argument).kind == 0 {
                lua_pushnil(state);
            } else {
                encode::reovim_lua_push_value(state, argument, i32::from(special), h.converter);
            }
        }
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn exec_values(
    text: *const u8,
    length: usize,
    name: *const u8,
    args: *mut Value,
    count: i32,
    special: bool,
    result: *mut Value,
    h: &RuntimeHost,
) {
    unsafe {
        if (h.secure)() {
            if !result.is_null() {
                (*result).kind = 1;
                (*result).data.number = 0;
            }
            return;
        }
        let state = *h.global;
        if luaL_loadbuffer(state, text, length, name) != 0 {
            report(state, (h.translate)(c"E5107: Lua: %.*s".as_ptr().cast()), h);
            return;
        }
        push_values(state, args, count, special, h);
        if pcall(state, count, i32::from(!result.is_null())) != 0 {
            report(state, (h.translate)(c"E5108: Lua: %.*s".as_ptr().cast()), h);
            return;
        }
        if !result.is_null() {
            reovim_lua_pop_value(state, result, h.converter);
        }
    }
}
unsafe fn command(
    text: *const u8,
    length: usize,
    prefix: &[u8],
    suffix: &[u8],
    h: &RuntimeHost,
) -> (*mut u8, usize) {
    unsafe {
        let total = prefix.len() + length + suffix.len();
        let output = if total < h.io_size {
            h.io_buffer
        } else {
            allocation::reovim_xmalloc(total, (*h.converter).allocator).cast()
        };
        ptr::copy_nonoverlapping(prefix.as_ptr(), output, prefix.len());
        if length != 0 {
            ptr::copy_nonoverlapping(text, output.add(prefix.len()), length);
        }
        ptr::copy_nonoverlapping(
            suffix.as_ptr(),
            output.add(prefix.len() + length),
            suffix.len(),
        );
        (output, total)
    }
}
unsafe fn pop_result(
    state: *mut State,
    mode: i32,
    arena: *mut Arena,
    before: i32,
    error: *mut ApiError,
    h: &RuntimeHost,
) -> ApiObject {
    unsafe {
        if mode != 3 && lua_type(state, -1) == NIL {
            pop(state, 1);
            return nil_object();
        }
        let c = &*h.converter;
        let mut dummy = ApiError {
            kind: c.no_error,
            message: ptr::null_mut(),
        };
        let error = if error.is_null() { &mut dummy } else { error };
        match mode {
            0 => pop_object(state, false, arena, error, c),
            1 => {
                let truth = lua_toboolean(state, -1) != 0;
                pop(state, 1);
                ApiObject {
                    kind: 1,
                    data: ApiData { boolean: truth },
                }
            }
            2 => {
                let reference = reference(state, *h.refs, -1, h);
                pop(state, 1);
                ApiObject {
                    kind: 7,
                    data: ApiData { lua_ref: reference },
                }
            }
            3 => {
                let count = (lua_gettop(state) - before) as usize;
                let items = allocation::reovim_arena_alloc(
                    arena,
                    count * core::mem::size_of::<ApiObject>(),
                    true,
                    c.allocator,
                )
                .cast::<ApiObject>();
                for index in (0..count).rev() {
                    ptr::write(items.add(index), pop_object(state, false, arena, error, c));
                    if (*error).kind != c.no_error {
                        return nil_object();
                    }
                }
                ApiObject {
                    kind: ARRAY_OBJECT,
                    data: ApiData {
                        array: ApiArray {
                            size: count,
                            capacity: count,
                            items,
                        },
                    },
                }
            }
            _ => std::process::abort(),
        }
    }
}
runtime!(reovim_lua_get_global,(h)->*mut State,{
    *h.global
});
runtime!(reovim_lua_get_error,(h,state:*mut State,length:*mut usize)->*const u8,{
    let _ = h;
    get_error(state, length)
});
runtime!(reovim_lua_error,(h,state:*mut State,message:*const u8)->(),{
    report(state, message, h)
});
runtime!(reovim_lua_pcall,(h,state:*mut State,nargs:i32,nresults:i32)->i32,{
    let _ = h;
    pcall(state, nargs, nresults)
});
runtime!(reovim_lua_fast_call,(h,state:*mut State,nargs:i32,nresults:i32,flags:i32)->i32,{
    fast_call(state, nargs, nresults, flags, h)
});
runtime!(reovim_lua_thread_common_call,(h,state:*mut State,nargs:i32,nresults:i32,flags:i32,callback:bool)->i32,{
    thread_call(state, nargs, nresults, flags, callback, h)
});
runtime!(reovim_lua_thread_call,(h,state:*mut State,nargs:i32,nresults:i32,flags:i32)->i32,{
    thread_call(state, nargs, nresults, flags, false, h)
});
runtime!(reovim_lua_thread_callback_call,(h,state:*mut State,nargs:i32,nresults:i32,flags:i32)->i32,{
    thread_call(state, nargs, nresults, flags, true, h)
});
runtime!(reovim_lua_thread_c_call,(h,state:*mut State,function:unsafe extern "C-unwind" fn(*mut State)->i32,data:*mut c_void,flags:i32)->i32,{
    lua_pushcclosure(state, function, 0);
    lua_pushlightuserdata(state, data);
    thread_call(state, 1, 0, flags, false, h)
});
runtime!(reovim_lua_ref,(h,state:*mut State,refs:*mut RefState,index:i32)->i32,{
    reference(state, refs, index, h)
});
runtime!(reovim_lua_ref_global,(h,state:*mut State,index:i32)->i32,{
    reference(state, *h.refs, index, h)
});
runtime!(reovim_lua_unref,(h,state:*mut State,refs:*mut RefState,ref_:i32)->(),{
    unreference(state, refs, ref_, h)
});
runtime!(reovim_lua_unref_global,(h,state:*mut State,ref_:i32)->(),{
    unreference(state, *h.refs, ref_, h)
});
runtime!(reovim_lua_free_ref,(h,ref_:i32)->(),{
    unreference(*h.global, *h.refs, ref_, h)
});
runtime!(reovim_lua_push_ref,(h,state:*mut State,ref_:i32)->(),{
    let _ = h;
    lua_rawgeti(state, REGISTRY, ref_)
});
runtime!(reovim_lua_copy_ref,(h,original:i32)->i32,{
    if original == -2 {
        return -2;
    }
    let state = *h.global;
    lua_rawgeti(state, REGISTRY, original);
    let copy = reference(state, *h.refs, -1, h);
    pop(state, 1);
    copy
});
runtime!(reovim_lua_new_ref_state,(h,state:*mut State,thread:bool)->*mut RefState,{
    let refs = lua_newuserdata(state, h.ref_size).cast::<RefState>();
    ptr::write_bytes(refs.cast::<u8>(), 0, h.ref_size);
    (*refs).nil = -2;
    (*refs).empty_dict = -2;
    if !thread {
        *h.refs = refs;
    }
    refs
});
unsafe fn ref_state(state: *mut State) -> *mut RefState {
    unsafe {
        lua_getfield(state, REGISTRY, c"nlua.ref_state".as_ptr().cast());
        let refs = lua_touserdata(state, -1).cast();
        pop(state, 1);
        refs
    }
}
runtime!(reovim_lua_get_ref_state,(h,state:*mut State)->*mut RefState,{
    let _ = h;
    ref_state(state)
});
runtime!(reovim_lua_get_nil_ref,(h,state:*mut State)->i32,{
    let _ = h;
    (*ref_state(state)).nil
});
runtime!(reovim_lua_get_empty_dict_ref,(h,state:*mut State)->i32,{
    let _ = h;
    (*ref_state(state)).empty_dict
});
runtime!(reovim_lua_ref_count,(h)->i32,{
    (**h.refs).count
});
runtime!(reovim_lua_init_argv,(h,state:*mut State,argv:*mut *mut u8,argc:i32,start:i32)->i32,{
    let _ = h;
    let mut count = 0;
    lua_createtable(state, 0, 0);
    if start > 0 {
        lua_pushstring(state, *argv.add((start - 1) as usize));
        lua_rawseti(state, -2, 0);
        while count + start < argc {
            lua_pushstring(state, *argv.add((count + start) as usize));
            lua_rawseti(state, -2, count + 1);
            count += 1;
        }
    }
    lua_setfield(state, GLOBALS, c"arg".as_ptr().cast());
    count
});
runtime!(reovim_lua_in_fast_event,(h,state:*mut State)->i32,{
    lua_pushboolean(state, i32::from(*h.fast > 0));
    1
});
runtime!(reovim_lua_deferred_safe,(h)->bool,{
    *h.fast == 0
});
runtime!(reovim_lua_is_thread,(h,state:*mut State)->i32,{
    let _ = h;
    lua_getfield(state, REGISTRY, c"nvim.thread".as_ptr().cast());
    1
});
runtime!(reovim_lua_is_table,(h,value:*const Value)->bool,{
    let _ = h;
    match (*value).kind {
        4 => (*(*value).data.list).lua_ref != -2,
        5 => (*(*value).data.dict).lua_ref != -2,
        _ => false,
    }
});
runtime!(reovim_lua_table_callable,(h,value:*const Value)->*mut u8,{
    let ref_ = match (*value).kind {
        4 => (*(*value).data.list).lua_ref,
        5 => (*(*value).data.dict).lua_ref,
        _ => -2,
    };
    if ref_ == -2 {
        return ptr::null_mut();
    }
    let state = *h.global;
    let top = lua_gettop(state);
    lua_rawgeti(state, REGISTRY, ref_);
    if lua_getmetatable(state, -1) == 0 {
        pop(state, 1);
        debug_assert_eq!(top, lua_gettop(state));
        return ptr::null_mut();
    }
    lua_getfield(state, -1, c"__call".as_ptr().cast());
    if lua_type(state, -1) != 6 {
        pop(state, 3);
        debug_assert_eq!(top, lua_gettop(state));
        return ptr::null_mut();
    }
    pop(state, 2);
    let ref_ = reference(state, *h.refs, -1, h);
    let name = userfunc::reovim_user_register_luafunc((*h.converter).user, ref_);
    pop(state, 1);
    debug_assert_eq!(top, lua_gettop(state));
    name
});
runtime!(reovim_lua_ref_is_function,(h,ref_:i32)->bool,{
    let state = *h.global;
    lua_rawgeti(state, REGISTRY, ref_);
    let result = lua_type(state, -1) == 6;
    pop(state, 1);
    result
});
runtime!(reovim_lua_nil_tostring,(h,state:*mut State)->i32,{
    let _ = h;
    lua_pushstring(state, c"vim.NIL".as_ptr().cast());
    1
});
runtime!(reovim_lua_empty_dict_tostring,(h,state:*mut State)->i32,{
    let _ = h;
    lua_pushstring(state, c"vim.empty_dict()".as_ptr().cast());
    1
});
runtime!(reovim_lua_nil_index,(h,state:*mut State)->i32,{
    let _ = h;
    luaL_error(state, c"attempt to index vim.NIL".as_ptr().cast())
});
runtime!(reovim_lua_typval_exec,(h,text:*const u8,length:usize,name:*const u8,args:*mut Value,count:i32,special:bool,result:*mut Value)->(),{
    exec_values(text, length, name, args, count, special, result, h)
});
runtime!(reovim_lua_typval_eval,(h,text:ApiString,arg:*mut Value,result:*mut Value)->(),{
    let (output, length) = command(
        text.data,
        text.size,
        b"local _A=select(1,...) return (",
        b")",
        h,
    );
    exec_values(
        output,
        length,
        c"luaeval()".as_ptr().cast(),
        arg,
        1,
        true,
        result,
        h,
    );
    if output != h.io_buffer {
        ((*(*h.converter).allocator).free)(output.cast());
    }
});
runtime!(reovim_lua_typval_call,(h,text:*const u8,length:usize,args:*mut Value,count:i32,result:*mut Value)->(),{
    let (output, length) = command(text, length, b"return ", b"(...)", h);
    exec_values(
        output,
        length,
        c"v:lua".as_ptr().cast(),
        args,
        count,
        false,
        result,
        h,
    );
    if output != h.io_buffer {
        ((*(*h.converter).allocator).free)(output.cast());
    }
});
runtime!(reovim_lua_typval_callable,(h,ref_:i32,count:i32,args:*mut Value,result:*mut Value)->i32,{
    let state = *h.global;
    lua_rawgeti(state, REGISTRY, ref_);
    push_values(state, args, count, false, h);
    if pcall(state, count, 1) != 0 {
        report(
            state,
            (h.translate)(c"Lua callback: %.*s".as_ptr().cast()),
            h,
        );
        return h.callable_error;
    }
    reovim_lua_pop_value(state, result, h.converter);
    h.callable_ok
});
runtime!(reovim_lua_pop_retval,(h,state:*mut State,mode:i32,arena:*mut Arena,before:i32,error:*mut ApiError)->ApiObject,{
    pop_result(state, mode, arena, before, error, h)
});
runtime!(reovim_lua_mode_ret,(h,mode:i32)->i32,{
    let _ = h;
    if mode == 3 { -1 } else { 1 }
});
runtime!(reovim_lua_exec,(h,text:ApiString,name:*const u8,args:ApiArray,mode:i32,arena:*mut Arena,error:*mut ApiError)->ApiObject,{
    let state = *h.global;
    let top = lua_gettop(state);
    let name = if name.is_null() || *name == 0 {
        c"<nvim>".as_ptr().cast()
    } else {
        name
    };
    let c = &*h.converter;
    if luaL_loadbuffer(state, text.data, text.size, name) != 0 {
        let mut length = 0;
        let text = lua_tolstring(state, -1, &mut length);
        (h.api_error)(error, c.validation, length, text);
        return nil_object();
    }
    for index in 0..args.size {
        push_object(state, args.items.add(index), 0, c);
    }
    if pcall(state, args.size as i32, 1) != 0 {
        let mut length = 0;
        let text = lua_tolstring(state, -1, &mut length);
        (h.api_error)(error, c.exception, length, text);
        return nil_object();
    }
    pop_result(state, mode, arena, top, error, h)
});
runtime!(reovim_lua_call_ref_ctx,(h,fast:bool,ref_:i32,name:*const u8,args:ApiArray,mode:i32,arena:*mut Arena,error:*mut ApiError)->ApiObject,{
    let state = *h.global;
    let top = lua_gettop(state);
    lua_rawgeti(state, REGISTRY, ref_);
    let mut nargs = args.size as i32;
    if !name.is_null() {
        lua_pushstring(state, name);
        nargs += 1;
    }
    let c = &*h.converter;
    for index in 0..args.size {
        push_object(state, args.items.add(index), 0, c);
    }
    let nresults = if mode == 3 { -1 } else { 1 };
    if fast {
        if fast_call(state, nargs, nresults, -1, h) < 0 {
            (c.error)(error, c.exception, c"fast context failure".as_ptr().cast());
            return nil_object();
        }
    } else if pcall(state, nargs, nresults) != 0 {
        if !error.is_null() {
            let mut length = 0;
            let text = lua_tolstring(state, -1, &mut length);
            (h.api_error)(error, c.exception, length, text);
        } else {
            report(
                state,
                (h.translate)(c"Lua callback: %.*s".as_ptr().cast()),
                h,
            );
        }
        return nil_object();
    }
    pop_result(state, mode, arena, top, error, h)
});
runtime!(reovim_lua_call_ref,(h,ref_:i32,name:*const u8,args:ApiArray,mode:i32,arena:*mut Arena,error:*mut ApiError)->ApiObject,{
    reovim_lua_call_ref_ctx(false, ref_, name, args, mode, arena, error, h)
});
runtime!(reovim_lua_schedule,(h,state:*mut State)->i32,{
    if lua_type(state, 1) != 6 {
        lua_pushstring(state, c"vim.schedule: expected function".as_ptr().cast());
        return lua_error(state);
    }
    lua_pushnil(state);
    if *h.closing {
        lua_pushstring(state, c"main loop is closing".as_ptr().cast());
        return 2;
    }
    let callback = reference(state, *h.refs, 1, h);
    (h.queue_schedule)(callback, *h.namespace);
    lua_pushnil(state);
    2
});
runtime!(reovim_lua_schedule_event,(h,args:*mut *mut c_void)->(),{
    let callback = *args as isize as i32;
    let namespace = *args.add(1) as usize as u32;
    let state = *h.global;
    lua_rawgeti(state, REGISTRY, callback);
    unreference(state, *h.refs, callback, h);
    let expression = *h.expr_lock;
    let textlock = *h.textlock;
    if namespace > 0 {
        *h.expr_lock = 0;
        *h.textlock = 0;
    }
    if pcall(state, 0, 0) != 0 {
        report(
            state,
            (h.translate)(c"vim.schedule callback: %.*s".as_ptr().cast()),
            h,
        );
        (h.remove_ui)(namespace, true);
    }
    *h.expr_lock = expression;
    *h.textlock = textlock;
});
crate::foundations::layout!(
    reovim_lua_runtime_layout,
    RuntimeHost {
        cursor_owner,
        converter,
        global,
        refs,
        fast,
        script,
        ref_size,
        track_ref,
        message,
        translate,
        api_error,
        secure,
        clear_error,
        io_buffer,
        io_size,
        memory_error,
        callback_noexit,
        out_of_memory,
        thread_out_of_memory,
        queue_error,
        closing,
        namespace,
        queue_schedule,
        textlock,
        expr_lock,
        remove_ui,
        callable_ok,
        callable_error,
        modules,
        module_count,
        disable_preload,
        module_loader,
        stderr_error,
        getenv,
        interrupted,
        fast_error,
        timer_size,
        timer_events_offset,
        timer_init,
        timer_start,
        timer_stop,
        timer_close,
        events,
        fast_events,
        queue_empty,
        process_events,
        poll_events,
        hrtime,
        ui_flush,
        get_char,
        array,
        queue_print,
        display_print,
        format_print_error,
        require_ref,
        time_file,
        require_wrapper,
        time_push,
        time_pop,
        require_message,
        stdin_open,
        stdin_read,
        file_close,
        source_buffer,
        script_get,
        argument_required,
        format_print_expression,
        equal_command,
        expansion_ref,
        expansion_pattern,
        expansion_line,
        expansion_column,
        expansion_results,
        rpc_call,
        rpc_event,
        invalid_channel,
        key_recursive,
        modifiers,
        special_key,
        unescape_key,
        values,
        find_function,
        fast_function_offset,
        format_function_name,
        argument_conversion_error,
        force_abort,
        suppress_errthrow,
        did_throw,
        did_emsg,
        script_context,
        lua_context,
        cursor_line,
        try_enter,
        try_leave,
        state_functions,
        common_functions,
        add_api,
        init_types,
        init_treesitter,
        free_treesitter,
        stdlib,
        open_luv,
        luv_main,
        luv_thread,
        windows,
        main_thread_current,
        active,
        set_thread_callbacks,
        record_main_thread,
        track_refs,
        environment_exists,
        stderr_write,
        os_exit,
        finish_ref_tracking,
        exit_free,
        script_is_lua,
        verbose,
        debug_size,
        debug_what,
        debug_source,
        debug_line,
        fix_filename,
        find_script,
        new_script,
        script_lua_flag,
        namespace_initialized,
        widget_names,
        refresh_cmdheight,
        add_ui,
        warn_ref_leaks,
        plain_lua_error,
        exit_process,
        debug_defined,
        home_path,
        plain_function_ref,
        source_function_ref,
        undo_save,
        undo_failure,
        current_buffer,
        buffer_line_count,
        buffer_line,
        buffer_line_length,
        replace_line,
        inserted_bytes,
        redraw_buffer,
        redraw_code,
        user_input,
        command_ui,
        debug_input_line,
        debug_input_leave,
        putchar,
        user_command_offsets,
        argument_flags,
        command_modifiers,
        modifier_offsets,
        split_flags,
        modifier_flags,
        split_args,
        format_modifiers,
        preview_namespace,
        preview_buffer
    },
    RefState {
        nil,
        empty_dict,
        count
    }
);

crate::foundations::layout!(reovim_lua_module_layout, Module { name, data, size });
runtime!(reovim_lua_module_preloader,(h,state:*mut State)->i32,{
    let index = lua_tointeger(state, GLOBALS - 1) as usize;
    let module = &*h.modules.add(index);
    if luaL_loadbuffer(state, module.data, module.size - 1, ptr::null()) != 0 {
        return lua_error(state);
    }
    lua_call(state, 0, 1);
    1
});
runtime!(reovim_lua_init_packages,(h,state:*mut State,standalone:bool)->bool,{
    lua_getfield(state, GLOBALS, c"package".as_ptr().cast());
    lua_getfield(state, -1, c"preload".as_ptr().cast());
    for index in 0..h.module_count {
        let module = &*h.modules.add(index);
        lua_pushinteger(state, index as isize);
        lua_pushcclosure(state, h.module_loader, 1);
        lua_setfield(state, -2, module.name);
        if *h.disable_preload
            && !standalone
            && std::ffi::CStr::from_ptr(module.name.cast()).to_bytes() == b"vim.inspect"
        {
            break;
        }
    }
    pop(state, 2);
    lua_getfield(state, GLOBALS, c"require".as_ptr().cast());
    lua_pushstring(state, c"vim._init_packages".as_ptr().cast());
    if pcall(state, 1, 0) != 0 {
        (h.stderr_error)(lua_tolstring(state, -1, ptr::null_mut()));
        return false;
    }
    true
});
runtime!(reovim_lua_getenv,(h,state:*mut State)->i32,{
    let name = luaL_checklstring(state, 1, ptr::null_mut());
    lua_pushstring(state, (h.getenv)(name));
    1
});
runtime!(reovim_lua_wait_condition,(h,state:*mut State,status:*mut i32,result:*mut bool,results:*mut i32)->bool,{
    let _ = h;
    let top = lua_gettop(state);
    lua_pushvalue(state, 2);
    *status = pcall(state, 0, -1);
    if *status != 0 {
        return true;
    }
    *results = lua_gettop(state) - top;
    if *results == 0 {
        *result = false;
        return false;
    }
    *result = lua_toboolean(state, top + 1) != 0;
    if !*result {
        lua_settop(state, top);
        return false;
    }
    lua_remove(state, top + 1);
    *results -= 1;
    true
});
runtime!(reovim_lua_wait,(h,state:*mut State)->i32,{
    if *h.fast != 0 {
        return luaL_error(state, h.fast_error, c"vim.wait".as_ptr());
    }
    let number = luaL_checknumber(state, 1);
    if number < 0.0 {
        return luaL_error(state, c"timeout must be >= 0".as_ptr().cast());
    }
    let timeout = if number.is_nan() || number > i64::MAX as f64 {
        i64::MAX
    } else {
        number as i64
    };
    let top = lua_gettop(state);
    let mut callable = false;
    if top >= 2 && lua_type(state, 2) != NIL {
        callable = lua_type(state, 2) == 6;
        if !callable && luaL_getmetafield(state, 2, c"__call".as_ptr().cast()) != 0 {
            callable = lua_type(state, -1) == 6;
            pop(state, 1);
        }
        if !callable {
            lua_pushstring(
                state,
                c"vim.wait: callback must be callable".as_ptr().cast(),
            );
            return lua_error(state);
        }
    }
    let mut interval = 200isize;
    if top >= 3 && lua_type(state, 3) != NIL {
        interval = luaL_checkinteger(state, 3);
        if interval < 0 {
            return luaL_error(state, c"interval must be >= 0".as_ptr().cast());
        }
    }
    let fast_only = top >= 4 && lua_toboolean(state, 4) != 0;
    let events = if fast_only { *h.fast_events } else { *h.events };
    let allocator = (*h.converter).allocator;
    let timer = ((*allocator).malloc)(h.timer_size);
    (h.timer_init)(timer);
    *timer.byte_add(h.timer_events_offset).cast::<*mut c_void>() = ptr::null_mut();
    (h.timer_start)(timer, interval as u64);
    let mut status = 0;
    let mut callback = false;
    let mut results = 0;
    (h.ui_flush)();
    let mut remaining = timeout;
    let mut before = if remaining > 0 { (h.hrtime)() } else { 0 };
    while !(*h.interrupted
        || (callable
            && reovim_lua_wait_condition(state, &mut status, &mut callback, &mut results, h)))
    {
        if !events.is_null() && !(h.queue_empty)(events) {
            (h.process_events)(events);
        } else {
            (h.poll_events)(remaining);
        }
        if remaining == 0 {
            break;
        }
        if remaining > 0 {
            let now = (h.hrtime)();
            remaining = remaining.wrapping_sub((now.wrapping_sub(before) / 1_000_000) as i64);
            before = now;
            if remaining <= 0 {
                break;
            }
        }
    }
    (h.timer_stop)(timer);
    (h.timer_close)(timer);
    if status != 0 {
        return lua_error(state);
    }
    if callback {
        lua_pushboolean(state, 1);
        if results == 0 {
            lua_pushnil(state);
            results = 1;
        } else {
            lua_insert(state, -1 - results);
        }
        return results + 1;
    }
    lua_pushboolean(state, 0);
    if *h.interrupted {
        *h.interrupted = false;
        (h.get_char)();
        lua_pushinteger(state, -2);
    } else {
        lua_pushinteger(state, -1);
    }
    2
});
runtime!(reovim_lua_timer_close,(h,timer:*mut c_void,_data:*mut c_void)->(),{
    ((*(*h.converter).allocator).free)(timer);
});
runtime!(reovim_lua_timer_due,(h,timer:*mut c_void,_data:*mut c_void)->(),{
    if *h.closing {
        (h.timer_stop)(timer);
        (h.timer_close)(timer);
    }
});

#[repr(C)]
pub struct PrintChunk {
    text: ApiString,
    highlight: i32,
}
#[repr(C)]
pub struct PrintMessage {
    size: usize,
    capacity: usize,
    items: *mut PrintChunk,
}
crate::foundations::layout!(
    reovim_lua_print_layout,
    PrintMessage {
        size,
        capacity,
        items
    },
    PrintChunk { text, highlight }
);
runtime!(reovim_lua_print_event,(h,args:*mut *mut c_void)->(),{
    let allocator = (*h.converter).allocator;
    let items = allocation::reovim_xrealloc(
        ptr::null_mut(),
        8 * core::mem::size_of::<PrintChunk>(),
        allocator,
    )
    .cast::<PrintChunk>();
    ptr::write(
        items,
        PrintChunk {
            text: ApiString {
                data: *args as *mut u8,
                size: (*args.add(1) as usize).wrapping_sub(1),
            },
            highlight: 0,
        },
    );
    let mut message = PrintMessage {
        size: 1,
        capacity: 8,
        items,
    };
    let mut clear = false;
    (h.display_print)(&mut message, &mut clear);
});
runtime!(reovim_lua_print,(h,state:*mut State)->i32,{
    let count = lua_gettop(state);
    lua_getfield(state, GLOBALS, c"tostring".as_ptr().cast());
    let mut error = ptr::null();
    let mut error_length = 0;
    let mut message = core::mem::MaybeUninit::<crate::garray::GArray>::uninit();
    crate::garray::reovim_ga_init(h.array, message.as_mut_ptr(), 1, 80);
    let message = message.as_mut_ptr();
    let mut index = 1;
    while index <= count {
        lua_pushvalue(state, -1);
        lua_pushvalue(state, index);
        if lua_pcall(state, 1, 1, 0) != 0 {
            error = lua_tolstring(state, -1, &mut error_length);
            break;
        }
        let mut length = 0;
        let text = lua_tolstring(state, -1, &mut length);
        if text.is_null() {
            let literal = c"<Unknown error: lua_tolstring returned NULL for tostring result>";
            error = literal.as_ptr().cast();
            error_length = literal.to_bytes().len();
            break;
        }
        crate::garray::reovim_ga_concat_len(h.array, message, text, length);
        if index < count {
            crate::garray::reovim_ga_append(h.array, message, b' ');
        }
        pop(state, 1);
        index += 1;
    }
    if index <= count {
        crate::garray::reovim_ga_clear(h.array, message);
        let allocator = (*h.converter).allocator;
        let buffer = allocation::reovim_xmalloc(h.io_size, allocator).cast::<u8>();
        let length = (h.format_print_error)(buffer, h.io_size, index, error_length, error);
        lua_pushlstring(state, buffer, length);
        ((*allocator).free)(buffer.cast());
        return lua_error(state);
    }
    crate::garray::reovim_ga_append(h.array, message, 0);
    lua_getfield(state, REGISTRY, c"nvim.thread".as_ptr().cast());
    let thread = lua_toboolean(state, -1) != 0;
    pop(state, 1);
    if thread || *h.fast != 0 {
        (h.queue_print)((*message).data, (*message).len, thread);
    } else {
        let mut args = [
            (*message).data.cast(),
            (*message).len as isize as *mut c_void,
        ];
        reovim_lua_print_event(args.as_mut_ptr(), h);
    }
    0
});
runtime!(reovim_lua_require,(h,state:*mut State)->i32,{
    let name = luaL_checklstring(state, 1, ptr::null_mut());
    lua_settop(state, 1);
    lua_getfield(state, REGISTRY, c"_LOADED".as_ptr().cast());
    lua_getfield(state, 2, name);
    if lua_toboolean(state, -1) != 0 {
        return 1;
    }
    pop(state, 2);
    reovim_lua_push_ref(state, *h.require_ref, h);
    lua_insert(state, 1);
    if (*h.time_file).is_null() {
        lua_getfield(state, GLOBALS, c"require".as_ptr().cast());
        if lua_iscfunction(state, -1) != 0
            && lua_tocfunction(state, -1).map(|function| function as usize)
                == Some(h.require_wrapper as usize)
        {
            lua_pushvalue(state, 1);
            lua_setfield(state, GLOBALS, c"require".as_ptr().cast());
        }
        pop(state, 1);
        lua_call(state, 1, 1);
        return 1;
    }
    let mut relative = 0;
    let mut start = 0;
    (h.time_push)(&mut relative, &mut start);
    let status = lua_pcall(state, 1, 1, 0);
    if status == 0 {
        (h.require_message)(name, &start);
    }
    (h.time_pop)(relative);
    if status == 0 { 1 } else { lua_error(state) }
});

#[repr(C, align(16))]
struct StreamStorage([core::mem::MaybeUninit<u8>; 256]);
runtime!(reovim_lua_exec_file,(h,path:*const u8)->bool,{
    let state = *h.global;
    let allocator = (*h.converter).allocator;
    if std::ffi::CStr::from_ptr(path.cast()).to_bytes() != b"-" {
        lua_getfield(state, GLOBALS, c"loadfile".as_ptr().cast());
        lua_pushstring(state, path);
    } else {
        let mut stream = StreamStorage([core::mem::MaybeUninit::uninit(); 256]);
        let file = stream.0.as_mut_ptr().cast();
        if (h.stdin_open)(file) != 0 {
            return false;
        }
        let mut capacity = 64;
        let mut length = 0;
        let mut data =
            allocation::reovim_xrealloc(ptr::null_mut(), capacity, allocator).cast::<u8>();
        loop {
            if *h.interrupted {
                (h.file_close)(file, false);
                ((*allocator).free)(data.cast());
                return false;
            }
            let read = (h.stdin_read)(file, h.io_buffer, 64);
            if read < 0 {
                (h.file_close)(file, false);
                ((*allocator).free)(data.cast());
                return false;
            }
            if read > 0 {
                let read = read as usize;
                if length + read > capacity {
                    capacity = (length + read).next_power_of_two();
                    data = allocation::reovim_xrealloc(data.cast(), capacity, allocator).cast();
                }
                ptr::copy_nonoverlapping(h.io_buffer, data.add(length), read);
                length += read;
            }
            if read < 64 {
                break;
            }
        }
        if length == capacity {
            capacity *= 2;
            data = allocation::reovim_xrealloc(data.cast(), capacity, allocator).cast();
        }
        *data.add(length) = 0;
        (h.file_close)(file, false);
        lua_getfield(state, GLOBALS, c"loadstring".as_ptr().cast());
        lua_pushstring(state, data);
        ((*allocator).free)(data.cast());
    }
    if pcall(state, 1, 2) != 0 {
        reovim_lua_error(state, (h.translate)(c"E5111: Lua: %.*s".as_ptr().cast()), h);
        return false;
    }
    if lua_type(state, -2) == NIL {
        reovim_lua_error(
            state,
            (h.translate)(c"E5112: Lua chunk: %.*s".as_ptr().cast()),
            h,
        );
        pop(state, 1);
        return false;
    }
    pop(state, 1);
    if pcall(state, 0, 0) != 0 {
        reovim_lua_error(
            state,
            (h.translate)(c"E5113: Lua chunk: %.*s".as_ptr().cast()),
            h,
        );
        return false;
    }
    true
});
runtime!(reovim_lua_exec_ga,(h,array:*mut crate::garray::GArray,name:*const u8)->(),{
    let code = crate::garray::reovim_ga_concat_strings(h.array, array, c"\n".as_ptr().cast());
    reovim_lua_typval_exec(
        code,
        crate::garray::string_len(code),
        name,
        ptr::null_mut(),
        0,
        false,
        ptr::null_mut(),
        h,
    );
    ((*(*h.converter).allocator).free)(code.cast());
});
runtime!(reovim_lua_ex_lua,(h,command:*mut crate::value::expression::evaluator::userfunc::ExCommand)->(),{
    let allocator = (*h.converter).allocator;
    if *(*command).arg == 0 {
        if (*command).address_count > 0 {
            (h.source_buffer)(command.cast(), true);
        } else {
            (h.argument_required)();
        }
        return;
    }
    let mut length = 0;
    let mut code = (h.script_get)(command.cast(), &mut length);
    if (*command).skip != 0 || code.is_null() {
        ((*allocator).free)(code.cast());
        return;
    }
    if (*command).index == h.equal_command || *code == b'=' {
        let off = usize::from((*command).index != h.equal_command);
        length += c"vim._print(true, )".to_bytes().len() - off;
        let replacement = allocation::reovim_xmallocz(length, allocator).cast::<u8>();
        (h.format_print_expression)(replacement, length + 1, code.add(off));
        ((*allocator).free)(code.cast());
        code = replacement;
    }
    reovim_lua_typval_exec(
        code,
        length,
        c":lua".as_ptr().cast(),
        ptr::null_mut(),
        0,
        false,
        ptr::null_mut(),
        h,
    );
    ((*allocator).free)(code.cast());
});
runtime!(reovim_lua_ex_luafile,(h,command:*mut crate::value::expression::evaluator::userfunc::ExCommand)->(),{
    reovim_lua_exec_file((*command).arg, h);
});
runtime!(reovim_lua_user_expand,(h,expansion:*mut c_void,result:*mut Value)->(),{
    let state = *h.global;
    reovim_lua_push_ref(state, *expansion.byte_add(h.expansion_ref).cast::<i32>(), h);
    lua_pushstring(
        state,
        *expansion.byte_add(h.expansion_pattern).cast::<*const u8>(),
    );
    lua_pushstring(
        state,
        *expansion.byte_add(h.expansion_line).cast::<*const u8>(),
    );
    lua_pushinteger(
        state,
        *expansion.byte_add(h.expansion_column).cast::<i32>() as isize,
    );
    if pcall(state, 3, 1) != 0 {
        reovim_lua_error(
            state,
            (h.translate)(c"E5108: Lua function: %.*s".as_ptr().cast()),
            h,
        );
        return;
    }
    reovim_lua_pop_value(state, result, h.converter);
});
runtime!(reovim_lua_expand_pat,(h,expansion:*mut c_void)->(),{
    let state = *h.global;
    lua_getfield(state, GLOBALS, c"vim".as_ptr().cast());
    lua_getfield(state, -1, c"_expand_pat".as_ptr().cast());
    luaL_checktype(state, -1, 6);
    let pattern = expansion.byte_add(h.expansion_pattern).cast::<*mut u8>();
    let line = *expansion.byte_add(h.expansion_line).cast::<*mut u8>();
    let column = *expansion.byte_add(h.expansion_column).cast::<i32>();
    let length = line.offset(column as isize).offset_from(*pattern);
    lua_pushlstring(state, *pattern, length as usize);
    if pcall(state, 1, 2) != 0 {
        reovim_lua_error(
            state,
            (h.translate)(c"vim._expand_pat: %.*s".as_ptr().cast()),
            h,
        );
        return;
    }
    let mut error = ApiError {
        kind: (*h.converter).no_error,
        message: ptr::null_mut(),
    };
    let mut arena = Arena {
        block: ptr::null_mut(),
        position: 0,
        size: 0,
    };
    let prefix = reovim_lua_pop_integer(state, &mut arena, &mut error, h.converter) as isize;
    let mut success = false;
    if error.kind == (*h.converter).no_error && prefix <= length {
        let completions = reovim_lua_pop_array(state, &mut arena, &mut error, h.converter);
        if error.kind == (*h.converter).no_error {
            crate::garray::reovim_ga_clear(h.array, h.expansion_results);
            crate::garray::reovim_ga_init(
                h.array,
                h.expansion_results,
                core::mem::size_of::<*mut u8>() as i32,
                80,
            );
            success = true;
            for index in 0..completions.size {
                let value = *completions.items.add(index);
                if value.kind != 4 {
                    success = false;
                    break;
                }
                let text = value.data.string;
                let allocation =
                    allocation::reovim_xmallocz(text.size, (*h.converter).allocator).cast::<u8>();
                ptr::copy_nonoverlapping(text.data, allocation, text.size);
                crate::garray::reovim_ga_grow(h.array, h.expansion_results, 1);
                let array = &mut *h.expansion_results;
                *array.data.cast::<*mut u8>().add(array.len as usize) = allocation;
                array.len += 1;
            }
            if success {
                *pattern = (*pattern).offset(prefix);
            }
        }
        let allocator = (*h.converter).allocator;
        let memory = allocation::reovim_arena_finish(&mut arena, allocator);
        allocation::reovim_arena_mem_free(memory, allocator);
    }
    if !success {
        crate::garray::reovim_ga_clear(h.array, h.expansion_results);
    }
});
runtime!(reovim_lua_expand_get_matches,(h,count:*mut i32,results:*mut *mut *mut u8)->i32,{
    *results = (*h.expansion_results).data.cast();
    *count = (*h.expansion_results).len;
    ptr::write(
        h.expansion_results,
        crate::garray::GArray {
            len: 0,
            maxlen: 0,
            itemsize: 0,
            growsize: 0,
            data: ptr::null_mut(),
        },
    );
    i32::from(*count > 0)
});

runtime!(reovim_lua_rpc,(h,state:*mut State,request:bool)->i32,{
    let channel = luaL_checkinteger(state, 1) as u64;
    let mut length = 0;
    let name = luaL_checklstring(state, 2, &mut length);
    let count = lua_gettop(state) - 2;
    let converter = &*h.converter;
    let allocator = converter.allocator;
    let mut error = ApiError {
        kind: converter.no_error,
        message: ptr::null_mut(),
    };
    let mut arena = Arena {
        block: ptr::null_mut(),
        position: 0,
        size: 0,
    };
    let mut args = ApiArray {
        size: 0,
        capacity: count as usize,
        items: if count == 0 {
            ptr::null_mut()
        } else {
            allocation::reovim_arena_alloc(
                &mut arena,
                count as usize * core::mem::size_of::<ApiObject>(),
                true,
                allocator,
            )
            .cast()
        },
    };
    for index in 0..count {
        lua_pushvalue(state, index + 3);
        let value = reovim_lua_pop_object(state, false, &mut arena, &mut error, converter);
        ptr::write(args.items.add(args.size), value);
        args.size += 1;
        if error.kind != converter.no_error {
            break;
        }
    }
    if error.kind == converter.no_error {
        if request {
            let mut memory = ptr::null_mut();
            let mut result = (h.rpc_call)(channel, name, args, &mut memory, &mut error);
            if error.kind == converter.no_error {
                reovim_lua_push_object(state, &mut result, 0, converter);
                allocation::reovim_arena_mem_free(memory, allocator);
            }
        } else if !(h.rpc_event)(channel, name, args) {
            (h.invalid_channel)(&mut error, channel);
        }
    }
    let memory = allocation::reovim_arena_finish(&mut arena, allocator);
    allocation::reovim_arena_mem_free(memory, allocator);
    if error.kind != converter.no_error {
        lua_pushstring(state, error.message);
        (h.clear_error)(&mut error);
        return lua_error(state);
    }
    i32::from(request)
});
runtime!(reovim_lua_rpcnotify,(h,state:*mut State)->i32,{
    reovim_lua_rpc(state, false, h)
});
runtime!(reovim_lua_rpcrequest,(h,state:*mut State)->i32,{
    if !reovim_lua_deferred_safe(h) {
        return luaL_error(state, h.fast_error, c"rpcrequest".as_ptr());
    }
    reovim_lua_rpc(state, true, h)
});
runtime!(reovim_lua_execute_on_key,(h,key:i32,typed:*mut u8)->bool,{
    if *h.key_recursive {
        return false;
    }
    *h.key_recursive = true;
    let mut buffer = [0u8; 67];
    let length = (h.special_key)(key, *h.modifiers, false, buffer.as_mut_ptr()) as usize;
    (h.unescape_key)(typed);
    let state = *h.global;
    lua_getfield(state, GLOBALS, c"vim".as_ptr().cast());
    lua_getfield(state, -1, c"_on_key".as_ptr().cast());
    luaL_checktype(state, -1, 6);
    lua_pushlstring(state, buffer.as_ptr(), length);
    lua_pushstring(state, typed);
    let interrupted = *h.interrupted;
    *h.interrupted = false;
    let mut discard = false;
    if lua_pcall(state, 2, 1, 0) != 0 {
        reovim_lua_error(
            state,
            (h.translate)(c"vim.on_key() callbacks: %.*s".as_ptr().cast()),
            h,
        );
    } else {
        if lua_type(state, -1) == BOOLEAN {
            discard = lua_toboolean(state, -1) != 0;
        }
        pop(state, 1);
    }
    *h.interrupted |= interrupted;
    pop(state, 1);
    *h.key_recursive = false;
    discard
});
runtime!(reovim_lua_init_defaults,(h)->(),{
    let state = *h.global;
    lua_getfield(state, GLOBALS, c"require".as_ptr().cast());
    lua_pushstring(state, c"vim._core.defaults".as_ptr().cast());
    if pcall(state, 1, 0) != 0 {
        (h.stderr_error)(lua_tolstring(state, -1, ptr::null_mut()));
    }
});

runtime!(reovim_lua_viml_fast,(h,name:*const u8)->bool,{
    let definition = (h.find_function)(name);
    !definition.is_null() && *definition.byte_add(h.fast_function_offset).cast::<bool>()
});
#[repr(C, align(16))]
struct TryStorage([core::mem::MaybeUninit<u8>; 128]);
runtime!(reovim_lua_call,(h,state:*mut State)->i32,{
    let c = &*h.converter;
    let mut error = ApiError {
        kind: c.no_error,
        message: ptr::null_mut(),
    };
    let mut length = 0;
    let name = luaL_checklstring(state, 1, &mut length);
    if !reovim_lua_deferred_safe(h) && !reovim_lua_viml_fast(name, h) {
        let capacity = crate::garray::string_len(name).min(100)
            + c"Vimscript function \"\"".to_bytes().len()
            + 1;
        (h.format_function_name)(h.io_buffer, capacity, name);
        return luaL_error(state, h.fast_error, h.io_buffer);
    }
    let count = lua_gettop(state) - 1;
    if count > 20 {
        return luaL_error(
            state,
            c"Function called with too many arguments".as_ptr().cast(),
        );
    }
    let mut args = core::mem::MaybeUninit::<[Value; 21]>::uninit();
    let args = args.as_mut_ptr().cast::<Value>();
    let mut converted = 0;
    while converted < count {
        lua_pushvalue(state, converted + 2);
        if !reovim_lua_pop_value(state, args.add(converted as usize), c) {
            (h.argument_conversion_error)(&mut error, converted + 1);
            break;
        }
        converted += 1;
    }
    if error.kind == c.no_error {
        *h.force_abort = false;
        *h.suppress_errthrow = false;
        *h.did_throw = false;
        *h.did_emsg = 0;
        let mut result = core::mem::MaybeUninit::<Value>::uninit();
        let mut execution = crate::value::expression::evaluator::FuncExec::evaluated();
        execution.firstline = (h.cursor_line)();
        execution.lastline = execution.firstline;
        let saved = (h.lua_context)();
        let mut tried = TryStorage([core::mem::MaybeUninit::uninit(); 128]);
        (h.try_enter)(tried.0.as_mut_ptr().cast());
        userfunc::reovim_user_call_func(
            c.user,
            name,
            length as i32,
            result.as_mut_ptr(),
            count,
            args,
            &mut execution,
        );
        (h.try_leave)(tried.0.as_mut_ptr().cast(), &mut error);
        ptr::write(h.script_context, saved);
        if error.kind == c.no_error {
            encode::reovim_lua_push_value(state, result.as_mut_ptr(), 0, c);
        }
        ((*h.values).clear)(result.as_mut_ptr());
    }
    while converted > 0 {
        converted -= 1;
        ((*h.values).clear)(args.add(converted as usize));
    }
    if error.kind != c.no_error {
        lua_pushstring(state, error.message);
        (h.clear_error)(&mut error);
        return lua_error(state);
    }
    1
});

unsafe fn register_function(
    state: *mut State,
    index: i32,
    name: *const u8,
    function: unsafe extern "C-unwind" fn(*mut State) -> i32,
) {
    unsafe {
        lua_pushcclosure(state, function, 0);
        lua_setfield(state, index, name);
    }
}
runtime!(reovim_lua_common_vim_init,(h,state:*mut State,thread:bool,standalone:bool)->(),{
    let refs = reovim_lua_new_ref_state(state, thread, h);
    lua_setfield(state, REGISTRY, c"nlua.ref_state".as_ptr().cast());
    lua_pushboolean(state, i32::from(thread));
    lua_setfield(state, REGISTRY, c"nvim.thread".as_ptr().cast());
    register_function(
        state,
        -2,
        c"is_thread".as_ptr().cast(),
        h.common_functions[0],
    );
    lua_newuserdata(state, 0);
    lua_createtable(state, 0, 0);
    register_function(
        state,
        -2,
        c"__tostring".as_ptr().cast(),
        h.common_functions[1],
    );
    register_function(state, -2, c"__index".as_ptr().cast(), h.common_functions[2]);
    register_function(
        state,
        -2,
        c"__newindex".as_ptr().cast(),
        h.common_functions[2],
    );
    lua_setmetatable(state, -2);
    (*refs).nil = reference(state, refs, -1, h);
    lua_pushvalue(state, -1);
    lua_setfield(state, REGISTRY, c"mpack.NIL".as_ptr().cast());
    lua_setfield(state, -2, c"NIL".as_ptr().cast());
    lua_createtable(state, 0, 0);
    register_function(
        state,
        -2,
        c"__tostring".as_ptr().cast(),
        h.common_functions[3],
    );
    (*refs).empty_dict = reference(state, refs, -1, h);
    lua_pushvalue(state, -1);
    lua_setfield(state, REGISTRY, c"mpack.empty_dict".as_ptr().cast());
    lua_setfield(state, -2, c"_empty_dict_mt".as_ptr().cast());
    if !standalone {
        if thread {
            (h.luv_thread)(state);
        } else {
            (h.luv_main)(state);
        }
    }
    (h.open_luv)(state);
    lua_pushvalue(state, -1);
    lua_setfield(state, -3, c"uv".as_ptr().cast());
    lua_pushvalue(state, -1);
    lua_setfield(state, -3, c"loop".as_ptr().cast());
    lua_getfield(state, GLOBALS, c"package".as_ptr().cast());
    lua_getfield(state, -1, c"loaded".as_ptr().cast());
    lua_pushvalue(state, -3);
    lua_setfield(state, -2, c"luv".as_ptr().cast());
    pop(state, 3);
});
runtime!(reovim_lua_state_init,(h,state:*mut State)->bool,{
    register_function(
        state,
        GLOBALS,
        c"print".as_ptr().cast(),
        h.state_functions[0],
    );
    lua_getfield(state, GLOBALS, c"debug".as_ptr().cast());
    register_function(state, -2, c"debug".as_ptr().cast(), h.state_functions[1]);
    pop(state, 1);
    if h.windows {
        lua_getfield(state, GLOBALS, c"os".as_ptr().cast());
        register_function(state, -2, c"getenv".as_ptr().cast(), h.state_functions[2]);
        pop(state, 1);
    }
    lua_createtable(state, 0, 0);
    (h.add_api)(state);
    (h.init_types)(state);
    let names = [
        c"schedule",
        c"in_fast_event",
        c"call",
        c"rpcrequest",
        c"rpcnotify",
        c"wait",
        c"ui_attach",
        c"ui_detach",
    ];
    for (index, name) in names.into_iter().enumerate() {
        register_function(
            state,
            -2,
            name.as_ptr().cast(),
            h.state_functions[index + 3],
        );
    }
    reovim_lua_common_vim_init(state, false, false, h);
    if !(*h.time_file).is_null() {
        lua_getfield(state, GLOBALS, c"require".as_ptr().cast());
        *h.require_ref = reovim_lua_ref_global(state, -1, h);
        pop(state, 1);
        register_function(
            state,
            GLOBALS,
            c"require".as_ptr().cast(),
            h.require_wrapper,
        );
    }
    (h.init_treesitter)(state);
    super::stdlib::reovim_lua_std_add_stdlib(state, false, h.stdlib);
    lua_setfield(state, GLOBALS, c"vim".as_ptr().cast());
    reovim_lua_init_packages(state, false, h)
});
runtime!(reovim_lua_init_state,(h,thread:bool)->*mut State,{
    if !*h.script && (h.main_thread_current)() {
        crate::runtime::reovim_runtime_search_path_validate();
    }
    let state = luaL_newstate();
    luaL_openlibs(state);
    if !*h.script {
        register_function(
            state,
            GLOBALS,
            c"print".as_ptr().cast(),
            h.state_functions[0],
        );
    }
    lua_pushinteger(state, 0);
    lua_setfield(state, REGISTRY, c"nlua.refcount".as_ptr().cast());
    lua_createtable(state, 0, 0);
    reovim_lua_common_vim_init(state, thread, *h.script, h);
    super::stdlib::reovim_lua_std_add_stdlib(state, true, h.stdlib);
    if !*h.script {
        lua_createtable(state, 0, 0);
        register_function(
            state,
            -2,
            c"nvim__get_runtime".as_ptr().cast(),
            h.state_functions[11],
        );
        lua_setfield(state, -2, c"api".as_ptr().cast());
    }
    lua_setfield(state, GLOBALS, c"vim".as_ptr().cast());
    reovim_lua_init_packages(state, *h.script, h);
    lua_getfield(state, GLOBALS, c"package".as_ptr().cast());
    lua_getfield(state, -1, c"loaded".as_ptr().cast());
    lua_getfield(state, GLOBALS, c"vim".as_ptr().cast());
    lua_setfield(state, -2, c"vim".as_ptr().cast());
    pop(state, 2);
    state
});
runtime!(reovim_lua_thread_acquire_vm,(h)->*mut State,{
    reovim_lua_init_state(true, h)
});
runtime!(reovim_lua_common_free_all_mem,(h,state:*mut State)->(),{
    let refs = reovim_lua_get_ref_state(state, h);
    unreference(state, refs, (*refs).nil, h);
    unreference(state, refs, (*refs).empty_dict, h);
    if !h.track_refs.is_null() {
        if (*refs).count != 0 {
            (h.warn_ref_leaks)((*refs).count);
        }
        if *h.track_refs {
            (h.finish_ref_tracking)(refs);
        }
    }
    lua_close(state);
});
runtime!(reovim_lua_free_all_mem,(h)->(),{
    if (*h.global).is_null() {
        return;
    }
    let state = *h.global;
    reovim_lua_unref_global(state, *h.require_ref, h);
    reovim_lua_common_free_all_mem(state, h);
    (h.free_treesitter)();
});
runtime!(reovim_lua_init,(h,args:*mut *mut u8,count:i32,arg0:i32)->(),{
    if !h.track_refs.is_null() && (h.environment_exists)(c"NVIM_LUA_NOTRACK".as_ptr().cast(), true)
    {
        *h.track_refs = true;
    }
    let state = luaL_newstate();
    if state.is_null() {
        (h.stderr_write)((h.translate)(
            c"E970: Failed to initialize Lua interpreter\n"
                .as_ptr()
                .cast(),
        ));
        (h.os_exit)(1);
    }
    luaL_openlibs(state);
    if !reovim_lua_state_init(state, h) {
        (h.stderr_write)((h.translate)(
            c"E970: Failed to initialize builtin Lua modules\n"
                .as_ptr()
                .cast(),
        ));
        if h.exit_free {
            reovim_lua_common_free_all_mem(state, h);
        }
        (h.os_exit)(1);
    }
    (h.set_thread_callbacks)();
    *h.global = state;
    *h.active = state;
    (h.record_main_thread)();
    reovim_lua_init_argv(state, args, count, arg0, h);
});

runtime!(reovim_lua_set_sctx,(h,current:*mut crate::value::expression::evaluator::parser::ScriptContext)->(),{
    if !(h.script_is_lua)((*current).id) {
        return;
    }
    (*current).line = 0;
    if *h.verbose <= 0 {
        return;
    }
    let state = *h.active;
    let allocator = (*h.converter).allocator;
    let info = allocation::reovim_xmalloc(h.debug_size, allocator);
    let mut level = 1;
    loop {
        if lua_getstack(state, level, info) != 1
            || lua_getinfo(state, c"nSl".as_ptr().cast(), info) == 0
        {
            ((*allocator).free)(info);
            return;
        }
        let what = *info.byte_add(h.debug_what).cast::<*const u8>();
        let source = *info.byte_add(h.debug_source).cast::<*const u8>();
        if *what != b'C' && *source == b'@' {
            break;
        }
        level += 1;
    }
    let source = *info.byte_add(h.debug_source).cast::<*const u8>();
    let path = (h.fix_filename)(source.add(1));
    let mut id = (h.find_script)(path);
    if id > 0 {
        ((*allocator).free)(path.cast());
    } else {
        let script = (h.new_script)(path, &mut id);
        *script.byte_add(h.script_lua_flag).cast::<bool>() = true;
    }
    (*current).id = id;
    (*current).sequence = -1;
    (*current).line = *info.byte_add(h.debug_line).cast::<i32>();
    ((*allocator).free)(info);
});
runtime!(reovim_lua_ui_attach,(h,state:*mut State)->i32,{
    let namespace = luaL_checkinteger(state, 1) as u32;
    if !(h.namespace_initialized)(namespace) {
        return luaL_error(state, c"invalid ns_id".as_ptr().cast());
    }
    if lua_type(state, 2) != TABLE {
        return luaL_error(state, c"opts must be a table".as_ptr().cast());
    }
    if lua_type(state, 3) != 6 {
        return luaL_error(state, c"callback must be a Lua function".as_ptr().cast());
    }
    let mut widgets = [false; 5];
    let mut any = false;
    lua_pushvalue(state, 2);
    lua_pushnil(state);
    while lua_next(state, -2) != 0 {
        let mut length = 0;
        let key = lua_tolstring(state, -2, &mut length);
        let enabled = lua_toboolean(state, -1) != 0;
        let bytes = std::ffi::CStr::from_ptr(key.cast()).to_bytes();
        let mut found = false;
        if bytes == b"set_cmdheight" {
            *h.refresh_cmdheight = enabled;
            found = true;
        } else {
            for (index, widget) in widgets.iter_mut().enumerate() {
                if bytes == std::ffi::CStr::from_ptr((*h.widget_names.add(index)).cast()).to_bytes()
                {
                    if enabled {
                        any = true;
                    }
                    *widget = enabled;
                    found = true;
                    break;
                }
            }
        }
        if !found {
            return luaL_error(state, c"Unexpected key: %s".as_ptr().cast(), key);
        }
        pop(state, 1);
    }
    if !any {
        return luaL_error(
            state,
            c"opts table must contain at least one 'true' ext_widget"
                .as_ptr()
                .cast(),
        );
    }
    let callback = reovim_lua_ref_global(state, 3, h);
    (h.add_ui)(namespace, callback, widgets.as_mut_ptr());
    *h.refresh_cmdheight = true;
    0
});
runtime!(reovim_lua_ui_detach,(h,state:*mut State)->i32,{
    let namespace = luaL_checkinteger(state, 1) as u32;
    if !(h.namespace_initialized)(namespace) {
        return luaL_error(state, c"invalid ns_id".as_ptr().cast());
    }
    (h.remove_ui)(namespace, false);
    0
});
runtime!(reovim_lua_thread_runtime,(h,state:*mut State)->i32,{
    if lua_gettop(state) != 3 {
        return luaL_error(state, c"Expected 3 arguments".as_ptr().cast());
    }
    luaL_checktype(state, -1, TABLE);
    lua_getfield(state, -1, c"is_lua".as_ptr().cast());
    if lua_type(state, -1) != BOOLEAN {
        return luaL_error(state, c"is_lua is not a boolean".as_ptr().cast());
    }
    let is_lua = lua_toboolean(state, -1) != 0;
    pop(state, 2);
    luaL_checktype(state, -1, BOOLEAN);
    let all = lua_toboolean(state, -1) != 0;
    pop(state, 1);
    let c = &*h.converter;
    let mut error = ApiError {
        kind: c.no_error,
        message: ptr::null_mut(),
    };
    let pattern = reovim_lua_pop_array(state, ptr::null_mut(), &mut error, c);
    if error.kind != c.no_error {
        luaL_where(state, 1);
        lua_pushstring(state, error.message);
        (h.clear_error)(&mut error);
        lua_concat(state, 2);
        return lua_error(state);
    }
    let result = crate::runtime::named::reovim_runtime_get_named_thread(is_lua, pattern, all);
    reovim_lua_push_array(state, result, 1, c);
    (c.free_array)(result);
    (c.free_array)(pattern);
    1
});

runtime!(reovim_lua_luv_error_event,(h,args:*mut *mut c_void)->(),{
    let text = (*args).cast::<u8>();
    let kind = *args.add(1) as isize;
    let format = match kind {
        0 => Some(c"Lua callback:\n%s"),
        1 => Some(c"Luv thread:\n%s"),
        2 => Some(c"Luv callback, thread:\n%s"),
        _ => None,
    };
    if let Some(format) = format {
        (h.plain_lua_error)(format.as_ptr().cast(), text);
    }
    ((*(*h.converter).allocator).free)(text.cast());
});
runtime!(reovim_lua_run_script,(h,args:*mut *mut u8,count:i32,arg0:i32)->!,{
    *h.script = true;
    *h.global = reovim_lua_init_state(false, h);
    (h.set_thread_callbacks)();
    reovim_lua_init_argv(*h.global, args, count, arg0, h);
    let success = reovim_lua_exec_file(*args.offset(arg0 as isize - 1), h);
    if h.exit_free {
        reovim_lua_free_all_mem(h);
    }
    (h.exit_process)(if success { 0 } else { 1 })
});
runtime!(reovim_lua_func_exists,(h,name:*const u8)->bool,{
    let allocator = (*h.converter).allocator;
    let length = crate::garray::string_len(name) + 8;
    let source = allocation::reovim_xmalloc(length, allocator).cast::<u8>();
    ptr::copy_nonoverlapping(b"return ".as_ptr(), source, 7);
    ptr::copy_nonoverlapping(name, source.add(7), length - 7);
    let mut value = ApiObject {
        kind: 4,
        data: ApiData {
            string: ApiString {
                data: source,
                size: length - 1,
            },
        },
    };
    let args = ApiArray {
        size: 1,
        capacity: 1,
        items: &mut value,
    };
    let c = &*h.converter;
    let mut error = ApiError {
        kind: c.no_error,
        message: ptr::null_mut(),
    };
    let code = c"return type(loadstring(...)()) == 'function'";
    let result = reovim_lua_exec(
        ApiString {
            data: code.as_ptr().cast_mut().cast(),
            size: code.to_bytes().len(),
        },
        ptr::null(),
        args,
        1,
        ptr::null_mut(),
        &mut error,
        h,
    );
    ((*allocator).free)(source.cast());
    (h.clear_error)(&mut error);
    result.kind == 1 && result.data.boolean
});

#[repr(C, align(16))]
struct DebugStorage([core::mem::MaybeUninit<u8>; 512]);
runtime!(reovim_lua_funcref_str,(h,reference:i32,arena:*mut Arena)->*mut u8,{
    let state = *h.global;
    if lua_checkstack(state, 1) != 0 {
        reovim_lua_push_ref(state, reference, h);
        if lua_type(state, -1) != 6 {
            pop(state, 1);
        } else {
            let mut storage = DebugStorage([core::mem::MaybeUninit::uninit(); 512]);
            let info = storage.0.as_mut_ptr().cast::<c_void>();
            if lua_getinfo(state, c">S".as_ptr().cast(), info) != 0 {
                let source = *info.byte_add(h.debug_source).cast::<*const u8>();
                let line = *info.byte_add(h.debug_defined).cast::<i32>();
                if *source == b'@' && line >= 0 {
                    let source = (h.home_path)(source.add(1));
                    let result = (h.source_function_ref)(arena, reference, source, line);
                    ((*(*h.converter).allocator).free)(source.cast());
                    return result;
                }
            }
        }
    }
    (h.plain_function_ref)(arena, reference)
});

runtime!(reovim_lua_ex_luado,(h,command:*mut crate::value::expression::evaluator::userfunc::ExCommand)->(),{
    if (h.undo_save)(
        (*command).firstline.wrapping_sub(1),
        (*command).lastline.wrapping_add(1),
    ) == 0
    {
        (h.undo_failure)();
        return;
    }
    let code = (*command).arg;
    let command_length = crate::garray::string_len(code);
    let begin = b"return function(line, linenr) ";
    let end = b" end";
    let length = command_length + begin.len() + end.len();
    let allocator = (*h.converter).allocator;
    let output = if length < h.io_size {
        h.io_buffer
    } else {
        allocation::reovim_xmalloc(length + 1, allocator).cast::<u8>()
    };
    ptr::copy_nonoverlapping(begin.as_ptr(), output, begin.len());
    ptr::copy_nonoverlapping(code, output.add(begin.len()), command_length);
    ptr::copy_nonoverlapping(
        end.as_ptr(),
        output.add(begin.len() + command_length),
        end.len(),
    );
    let state = *h.global;
    if luaL_loadbuffer(state, output, length, c":luado".as_ptr().cast()) != 0 {
        reovim_lua_error(state, (h.translate)(c"E5109: Lua: %.*s".as_ptr().cast()), h);
        if length >= h.io_size {
            ((*allocator).free)(output.cast());
        }
        return;
    }
    if length >= h.io_size {
        ((*allocator).free)(output.cast());
    }
    if pcall(state, 0, 1) != 0 {
        reovim_lua_error(state, (h.translate)(c"E5110: Lua: %.*s".as_ptr().cast()), h);
        return;
    }
    let previous = *h.current_buffer;
    let mut line = (*command).firstline;
    while line <= (*command).lastline {
        let buffer = *h.current_buffer;
        if line > *buffer.byte_add(h.buffer_line_count).cast::<i32>() {
            break;
        }
        lua_pushvalue(state, -1);
        let old = (h.buffer_line)(buffer, line);
        let old_length = (h.buffer_line_length)(buffer, line);
        lua_pushstring(state, old);
        lua_pushnumber(state, f64::from(line));
        if pcall(state, 2, 1) != 0 {
            reovim_lua_error(state, (h.translate)(c"E5111: Lua: %.*s".as_ptr().cast()), h);
            break;
        }
        let buffer = *h.current_buffer;
        if buffer != previous || line > *buffer.byte_add(h.buffer_line_count).cast::<i32>() {
            break;
        }
        if lua_isstring(state, -1) != 0 {
            let mut new_length = 0;
            let new = lua_tolstring(state, -1, &mut new_length);
            let transformed = allocation::reovim_xmallocz(new_length, allocator).cast::<u8>();
            if new_length > 0 {
                ptr::copy_nonoverlapping(new, transformed, new_length);
            }
            for index in 0..new_length {
                if *transformed.add(index) == 0 {
                    *transformed.add(index) = b'\n';
                }
            }
            (h.replace_line)(line, transformed, false);
            (h.inserted_bytes)(line, 0, old_length, new_length as i32);
        }
        pop(state, 1);
        line = line.wrapping_add(1);
    }
    pop(state, 1);
    h.check_cursor();
    (h.redraw_buffer)(h.redraw_code);
});
runtime!(reovim_lua_debug,(h,state:*mut State)->i32,{
    let args = [
        Value {
            kind: 2,
            lock: 2,
            data: Payload {
                string: c"lua_debug> ".as_ptr().cast_mut().cast(),
            },
        },
        Value {
            kind: 0,
            lock: 0,
            data: Payload { number: 0 },
        },
    ];
    loop {
        lua_settop(state, 0);
        let mut input = core::mem::MaybeUninit::<Value>::uninit();
        (h.user_input)(args.as_ptr(), input.as_mut_ptr());
        let input = input.as_mut_ptr();
        if (h.command_ui)() {
            (h.debug_input_line)((*input).data.string);
        } else {
            (h.putchar)(10);
        }
        let text = (*input).data.string;
        if (*input).kind != 2
            || text.is_null()
            || *text == 0
            || std::ffi::CStr::from_ptr(text.cast()).to_bytes() == b"cont"
        {
            ((*h.values).clear)(input);
            if (h.command_ui)() {
                (h.debug_input_leave)();
            }
            return 0;
        }
        if luaL_loadbuffer(
            state,
            text,
            crate::garray::string_len(text),
            c"=(debug command)".as_ptr().cast(),
        ) != 0
        {
            reovim_lua_error(
                state,
                (h.translate)(c"E5115: Loading Lua debug string: %.*s".as_ptr().cast()),
                h,
            );
        } else if pcall(state, 0, 0) != 0 {
            reovim_lua_error(
                state,
                (h.translate)(c"E5116: Calling Lua debug string: %.*s".as_ptr().cast()),
                h,
            );
        }
        ((*h.values).clear)(input);
    }
});
unsafe fn modifier(h: &RuntimeHost, index: usize) -> i32 {
    unsafe {
        *h.command_modifiers
            .byte_add(h.modifier_offsets[index])
            .cast::<i32>()
    }
}
runtime!(reovim_lua_do_ucmd,(h,user:*mut c_void,command:*mut crate::value::expression::evaluator::userfunc::ExCommand,preview:bool)->i32,{
    let state = *h.global;
    let allocator = (*h.converter).allocator;
    let reference = *user
        .byte_add(h.user_command_offsets[if preview { 3 } else { 4 }])
        .cast::<i32>();
    reovim_lua_push_ref(state, reference, h);
    lua_createtable(state, 0, 0);
    lua_pushstring(
        state,
        *user.byte_add(h.user_command_offsets[0]).cast::<*const u8>(),
    );
    lua_setfield(state, -2, c"name".as_ptr().cast());
    lua_pushboolean(state, i32::from((*command).force == 1));
    lua_setfield(state, -2, c"bang".as_ptr().cast());
    lua_pushinteger(state, (*command).firstline as isize);
    lua_setfield(state, -2, c"line1".as_ptr().cast());
    lua_pushinteger(state, (*command).lastline as isize);
    lua_setfield(state, -2, c"line2".as_ptr().cast());
    lua_createtable(state, 0, 0);
    lua_pushstring(state, (*command).arg);
    lua_pushvalue(state, -1);
    lua_setfield(state, -4, c"args".as_ptr().cast());
    let flags = *user.byte_add(h.user_command_offsets[1]).cast::<u32>();
    if flags & h.argument_flags[0] != 0 {
        if flags & h.argument_flags[1] != 0 || crate::garray::string_len((*command).arg) != 0 {
            lua_rawseti(state, -2, 1);
        } else {
            pop(state, 1);
        }
    } else if (*command).args.is_null() {
        pop(state, 1);
        let length = crate::garray::string_len((*command).arg);
        let mut end = 0;
        let mut size = 0;
        let buffer = allocation::reovim_xcalloc(length, 1, allocator).cast::<u8>();
        let mut done = false;
        let mut index = 1;
        while !done {
            done = (h.split_args)((*command).arg, length, &mut end, buffer, &mut size);
            if size > 0 {
                lua_pushlstring(state, buffer, size);
                lua_rawseti(state, -2, index);
                index += 1;
            }
        }
        ((*allocator).free)(buffer.cast());
    } else {
        pop(state, 1);
        for index in 0..(*command).argc {
            lua_pushlstring(
                state,
                *(*command).args.add(index),
                *(*command).arg_lengths.add(index),
            );
            lua_rawseti(state, -2, index as i32 + 1);
        }
    }
    lua_setfield(state, -2, c"fargs".as_ptr().cast());
    let reg = [(*command).register as u8, 0];
    lua_pushstring(state, reg.as_ptr());
    lua_setfield(state, -2, c"reg".as_ptr().cast());
    lua_pushinteger(state, (*command).address_count as isize);
    lua_setfield(state, -2, c"range".as_ptr().cast());
    lua_pushinteger(
        state,
        if (*command).address_count > 0 {
            (*command).lastline as isize
        } else {
            *user.byte_add(h.user_command_offsets[2]).cast::<i64>() as isize
        },
    );
    lua_setfield(state, -2, c"count".as_ptr().cast());
    let flags = *user.byte_add(h.user_command_offsets[1]).cast::<u32>();
    let nargs = if flags & h.argument_flags[2] != 0 {
        if flags & h.argument_flags[0] != 0 {
            if flags & h.argument_flags[1] != 0 {
                b'1'
            } else {
                b'?'
            }
        } else if flags & h.argument_flags[1] != 0 {
            b'+'
        } else {
            b'*'
        }
    } else {
        b'0'
    };
    lua_pushstring(state, [nargs, 0].as_ptr());
    lua_setfield(state, -2, c"nargs".as_ptr().cast());
    let mut buffer = [0u8; 200];
    (h.format_modifiers)(buffer.as_mut_ptr());
    lua_pushstring(state, buffer.as_ptr());
    lua_setfield(state, -2, c"mods".as_ptr().cast());
    lua_createtable(state, 0, 0);
    lua_pushinteger(state, modifier(h, 2).wrapping_sub(1) as isize);
    lua_setfield(state, -2, c"tab".as_ptr().cast());
    lua_pushinteger(state, modifier(h, 3).wrapping_sub(1) as isize);
    lua_setfield(state, -2, c"verbose".as_ptr().cast());
    let split = modifier(h, 1);
    let names = [c"aboveleft", c"belowright", c"topleft", c"botright"];
    let mut name = c"";
    for (index, candidate) in names.into_iter().enumerate() {
        if split & h.split_flags[index] != 0 {
            name = candidate;
            break;
        }
    }
    lua_pushstring(state, name.as_ptr().cast());
    lua_setfield(state, -2, c"split".as_ptr().cast());
    for (index, name) in [c"vertical", c"horizontal"].into_iter().enumerate() {
        lua_pushboolean(state, modifier(h, 1) & h.split_flags[index + 4]);
        lua_setfield(state, -2, name.as_ptr().cast());
    }
    let names = [
        c"silent",
        c"emsg_silent",
        c"unsilent",
        c"sandbox",
        c"noautocmd",
        c"browse",
        c"confirm",
        c"hide",
        c"keepalt",
        c"keepjumps",
        c"keepmarks",
        c"keeppatterns",
        c"lockmarks",
        c"noswapfile",
    ];
    for (index, name) in names.into_iter().enumerate() {
        lua_pushboolean(state, modifier(h, 0) & h.modifier_flags[index]);
        lua_setfield(state, -2, name.as_ptr().cast());
    }
    lua_setfield(state, -2, c"smods".as_ptr().cast());
    if preview {
        lua_pushinteger(state, (h.preview_namespace)() as isize);
        let buffer = (h.preview_buffer)();
        if buffer != 0 {
            lua_pushinteger(state, buffer as isize);
        } else {
            lua_pushnil(state);
        }
    }
    if pcall(
        state,
        if preview { 3 } else { 1 },
        if preview { 1 } else { 0 },
    ) != 0
    {
        reovim_lua_error(
            state,
            (h.translate)(c"Lua :command callback: %.*s".as_ptr().cast()),
            h,
        );
        return 0;
    }
    let mut result = 0;
    if preview
        && lua_isnumber(state, -1) != 0 {
            result = lua_tointeger(state, -1) as i32;
            if (0..=2).contains(&result) {
                pop(state, 1);
            } else {
                result = 0;
            }
        }
    result
});

impl RuntimeHost {
    #[inline]
    pub(crate) unsafe fn check_cursor(&self) {
        unsafe {
            crate::cursor::reovim_check_cursor(*(*self.cursor_owner).current_win, self.cursor_owner)
        }
    }
}

pub(crate) unsafe fn nlua_exec(
    text: ApiString,
    name: *const u8,
    args: ApiArray,
    mode: i32,
    arena: *mut Arena,
    error: *mut ApiError,
) -> ApiObject {
    unsafe {
        reovim_lua_exec(
            text,
            name,
            args,
            mode,
            arena,
            error,
            crate::host_tables::lua_runtime(),
        )
    }
}

pub(crate) unsafe fn nlua_exec_file(path: *const u8) -> bool {
    unsafe { reovim_lua_exec_file(path, crate::host_tables::lua_runtime()) }
}

pub(crate) unsafe fn nlua_exec_ga(array: *mut crate::garray::GArray, name: *const u8) {
    unsafe { reovim_lua_exec_ga(array, name, crate::host_tables::lua_runtime()) }
}

pub(crate) unsafe fn nlua_init(args: *mut *mut u8, count: i32, arg0: i32) {
    unsafe { reovim_lua_init(args, count, arg0, crate::host_tables::lua_runtime()) }
}

pub(crate) unsafe fn nlua_init_defaults() {
    unsafe { reovim_lua_init_defaults(crate::host_tables::lua_runtime()) }
}

pub(crate) unsafe fn nlua_pcall(state: *mut State, nargs: i32, nresults: i32) -> i32 {
    unsafe { reovim_lua_pcall(state, nargs, nresults, crate::host_tables::lua_runtime()) }
}

pub(crate) unsafe fn nlua_run_script(args: *mut *mut u8, count: i32, arg0: i32) -> ! {
    unsafe { reovim_lua_run_script(args, count, arg0, crate::host_tables::lua_runtime()) }
}
#[path = "executor_retired.rs"]
mod retired;
