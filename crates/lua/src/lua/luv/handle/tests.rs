use super::*;
use crate::ffi::luajit as lua;
use crate::lua::converter::State;
use crate::lua::luv::{context, set_loop};
use crate::lua::stack::OwnedLuaState;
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

pub(in crate::lua::luv) fn run(vm: &OwnedLuaState, chunk: &[u8]) {
    if let Err(err) = vm.eval(chunk, c"handle test") {
        panic!("Lua handle fixture: {err}");
    }
}

#[test]
fn close_keeps_callback_and_userdata_alive_until_dispatch() {
    let vm = OwnedLuaState::new();
    vm.open_libs();
    let s = LuvStack::from_lua(vm.stack());
    let l = s.raw();
    // SAFETY: the test owns one Lua VM and loop, and finishes all closes before releasing either.
    unsafe {
        let mut storage = vec![0u128; uv::loop_size().div_ceil(size_of::<u128>())];
        let loop_ = storage.as_mut_ptr().cast();
        assert_eq!(legacy::init_loop(loop_), 0);
        set_loop(l, loop_);
        let ctx = context(l);
        (*ctx).event_pcall = Some(event_pcall);

        s.create_table(0, 3);
        s.set_field(REGISTRY, c"uv_handle");
        register_metatable(s, HandleKind::Handle, &[]);
        register_metatable(s, HandleKind::Stream, &[]);
        register_metatable(s, HandleKind::Timer, &[]);
        s.create_table(0, 10);
        s.register_safe_functions(METHODS);
        s.register_safe_functions(MODULE_FUNCTIONS);
        s.set_field(GLOBALS, c"uv");
        let h = alloc(s, HandleKind::Timer);
        assert_eq!(legacy::init_timer(loop_, h), 0);
        setup(s, ctx, h, HandleKind::Timer);
        s.set_field(GLOBALS, c"timer");

        run(
            &vm,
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
            &vm,
            br#"
            assert(not callback_error, callback_error)
            assert(closed)
            collectgarbage('collect')
            collectgarbage('collect')
            assert(weak[1] == nil and next(debug.getregistry().LUV_HANDLES) == nil)
        "#,
        );
        assert_eq!(legacy::close_loop(loop_), 0);
    }
}
