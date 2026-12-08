use super::*;
use crate::lua::luv::{context, set_loop};
use crate::runtime_rs::uv::legacy;

const GLOBALS: i32 = -10002;

pub(in crate::lua::luv) unsafe extern "C-unwind" fn event_pcall(
    l: *mut State,
    nargs: i32,
    results: i32,
    _: i32,
) -> i32 {
    // SAFETY: call_callback left the function and arguments on this live test VM.
    unsafe {
        let status = lua::lua_pcall(l, nargs, results, 0);
        if status != 0 {
            lua::lua_setfield(l, GLOBALS, c"callback_error".as_ptr().cast());
        }
        -status
    }
}

pub(in crate::lua::luv) unsafe fn run(l: *mut State, chunk: &[u8]) {
    // SAFETY: the test owns l; the byte slice is live for the synchronous compilation.
    unsafe {
        assert_eq!(
            lua::luaL_loadbuffer(
                l,
                chunk.as_ptr(),
                chunk.len(),
                c"handle test".as_ptr().cast()
            ),
            0
        );
        if lua::lua_pcall(l, 0, 0, 0) != 0 {
            let error = lua::lua_tolstring(l, -1, ptr::null_mut());
            let msg = CStr::from_ptr(error.cast());
            panic!("Lua handle fixture: {msg:?}");
        }
    }
}

#[test]
fn close_keeps_callback_and_userdata_alive_until_dispatch() {
    // SAFETY: the test owns one Lua VM and loop, and finishes all closes before releasing either.
    unsafe {
        let l = lua::luaL_newstate();
        assert!(!l.is_null());
        lua::luaL_openlibs(l);
        let mut storage = vec![0u128; uv::loop_size().div_ceil(size_of::<u128>())];
        let loop_ = storage.as_mut_ptr().cast();
        assert_eq!(legacy::init_loop(loop_), 0);
        set_loop(l, loop_);
        let ctx = context(l);
        (*ctx).event_pcall = Some(event_pcall);

        lua::lua_createtable(l, 0, 3);
        lua::lua_setfield(l, REGISTRY, c"uv_handle".as_ptr().cast());
        let s = super::LuvStack::from_raw(l);
        register_metatable_with_safe(s, HandleKind::Handle, &[], &[]);
        register_metatable_with_safe(s, HandleKind::Stream, &[], &[]);
        register_metatable_with_safe(s, HandleKind::Timer, &[], &[]);
        lua::lua_createtable(l, 0, 10);
        s.register_safe_functions(METHODS);
        s.register_safe_functions(MODULE_FUNCTIONS);
        lua::lua_setfield(l, GLOBALS, c"uv".as_ptr().cast());
        let h = alloc(l, HandleKind::Timer);
        assert_eq!(legacy::init_timer(loop_, h), 0);
        setup(l, ctx, h, HandleKind::Timer);
        lua::lua_setfield(l, GLOBALS, c"timer".as_ptr().cast());

        run(
            l,
            br#"
            local reg = debug.getregistry()
            assert(reg.uv_handle[reg.uv_timer])
            assert(rawget(reg.uv_timer.__index, 'close') ~= uv.close)
            local n = 0
            for mt, yes in pairs(reg.uv_handle) do
                assert(type(mt) == 'table' and mt ~= reg.uv_handle and yes == true)
                n = n + 1
            end
            assert(n == 3 and reg.uv_handle.__index == nil)
            assert(tostring(timer):match('^uv_timer_t: 0x%x+$'))
            local name, id = timer:get_type()
            assert(name == 'timer' and id == 13)
            assert(not timer:is_active() and not timer:is_closing() and timer:has_ref())
            assert(select('#', timer:unref()) == 0 and not timer:has_ref())
            assert(select('#', timer:ref()) == 0 and timer:has_ref())
            local fd, msg, code = timer:fileno()
            assert(fd == nil and msg:match('^EINVAL:') and code == 'EINVAL')
            local ok, err = pcall(uv.close, {})
            assert(not ok and err:find('Expected uv_handle userdata', 1, true))
            weak = setmetatable({timer}, {__mode='v'})
            local callback = setmetatable({}, {__call=function(_, ...)
                assert(select('#', ...) == 0 and weak[1]:is_closing())
                assert(coroutine.running() == nil)
                closed = true
            end})
            local co = coroutine.create(function()
                assert(select('#', timer:close(callback)) == 0)
            end)
            assert(coroutine.resume(co))
            local ok2, err2 = pcall(timer.close, timer)
            assert(not ok2 and err2:match('is already closing$'))
            timer = nil
            collectgarbage('collect')
            assert(weak[1] and not closed and next(reg.LUV_HANDLES))
        "#,
        );
        assert_eq!(legacy::run_loop(loop_, 0), 0);
        run(
            l,
            br#"
            assert(not callback_error, callback_error)
            assert(closed)
            collectgarbage('collect')
            collectgarbage('collect')
            assert(weak[1] == nil and next(debug.getregistry().LUV_HANDLES) == nil)
        "#,
        );
        assert_eq!(legacy::close_loop(loop_), 0);
        lua::lua_close(l);
    }
}
