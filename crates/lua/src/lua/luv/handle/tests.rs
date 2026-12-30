use crate::lua::luv::{LuvStack, module};
use crate::lua::stack::OwnedLuaState;

const GLOBALS: i32 = -10002;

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
    assert_eq!(module::open_common_stack(s), 1);
    s.set_field(GLOBALS, c"uv");

    run(
        &vm,
        br#"
        local reg = debug.getregistry()
        assert(reg.uv_handle[reg.uv_timer])
        assert(rawget(reg.uv_timer.__index, 'close') ~= uv.close)
        assert(reg.uv_handle.__index == nil)
        local timer = assert(uv.new_timer())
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
        uv.run('default')
        assert(closed)
        collectgarbage('collect')
        collectgarbage('collect')
        assert(weak[1] == nil and next(reg.LUV_HANDLES) == nil)
    "#,
    );
}
