use super::*;
use crate::lua::luv::{
    handle::tests::{event_pcall, run},
    set_loop,
};
use crate::runtime_rs::uv::{legacy, luv_handle};

unsafe extern "C-unwind" fn unused_scandir_gc(_: *mut State) -> i32 {
    0
}

#[test]
fn binary_pipe_write_roots_bytes_and_exposes_request_during_callback() {
    // SAFETY: the test owns the loop, Lua state and both pipe ends through the last close.
    unsafe {
        let l = lua::luaL_newstate();
        assert!(!l.is_null());
        lua::luaL_openlibs(l);
        let mut storage = vec![0u128; luv_handle::loop_size().div_ceil(size_of::<u128>())];
        let loop_ = storage.as_mut_ptr().cast();
        assert_eq!(legacy::init_loop(loop_), 0);
        set_loop(l, loop_);
        let ctx = context(l);
        (*ctx).event_pcall = Some(event_pcall);

        for key in [c"uv_handle", c"uv_stream"] {
            lua::lua_createtable(l, 0, 1);
            lua::lua_setfield(l, REGISTRY, key.as_ptr().cast());
        }
        req::register_metatables(l, unused_scandir_gc);
        let s = super::LuvStack::from_raw(l);
        register_metatable_with_safe(s, HandleKind::Pipe, &[], &[]);
        lua::lua_createtable(l, 0, 14);
        s.register_safe_functions(METHODS);
        s.register_safe_functions(MODULE_FUNCTIONS);
        lua::lua_setfield(l, -10002, c"uv".as_ptr().cast());

        let mut fds = [-1; 2];
        assert_eq!(legacy::make_pipe(fds.as_mut_ptr(), 0, 0), 0);
        for (fd, name) in fds.into_iter().zip([c"reader", c"writer"]) {
            let h = handle::alloc(l, HandleKind::Pipe);
            assert_eq!(legacy::init_pipe(loop_, h, 0), 0);
            handle::setup(l, ctx, h, HandleKind::Pipe);
            assert_eq!(legacy::open_pipe(h, fd), 0);
            lua::lua_setfield(l, -10002, name.as_ptr().cast());
        }
        run(l, br#"
            assert(debug.getregistry().uv_stream[getmetatable(reader)])
            assert(rawget(getmetatable(reader).__index, 'write') ~= uv.write)
            assert(type(uv.stream_set_blocking) == 'function' and uv.set_blocking == nil)
            assert(type(reader.set_blocking) == 'function' and reader.stream_set_blocking == nil)
            assert(reader:is_readable() and writer:is_writable())
            assert(reader:get_write_queue_size() == 0)
            local ok, msg = pcall(writer.write, writer, {'s', false})
            assert(not ok and msg:find('expected table of strings, found boolean in the table', 1, true))
            local ok2, msg2 = pcall(writer.try_write, writer, {})
            assert(not ok2 and msg2:find('expected non-empty table of strings', 1, true))
            local invalid, descr, code = reader:write('bad')
            assert(invalid == nil and type(code) == 'string' and descr:find(code, 1, true) == 1)
            bytes = ''
            assert(reader:read_start(function(...)
                local n = select('#', ...)
                if n == 0 then eof = true; reader:close(); return end
                local err, data = ...
                assert(n == 2 and err == nil and type(data) == 'string')
                bytes = bytes .. data
            end) == 0)
            assert(writer:try_write('Q') == 1)
            local parts = {'a\000b', 321, string.rep('x', 13)}
            pending = writer:write(parts, function(...)
                writer:close()
                assert(select('#', ...) == 1 and (...) == nil)
                assert(pending:get_type() == 'write')
                wrote = true
            end)
            parts[1] = 'changed'; parts[2] = 'changed'; parts[3] = 'changed'
            collectgarbage('collect')
        "#);
        // Bound polling so a read or completion regression produces a failing test.
        for _ in 0..2000 {
            if legacy::run_loop(loop_, 2) == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        run(
            l,
            br#"
            assert(not callback_error, callback_error)
            assert(wrote and eof and bytes == 'Qa\000b321' .. string.rep('x', 13))
            assert(not pcall(pending.get_type, pending))
        "#,
        );
        assert_eq!(legacy::close_loop(loop_), 0);
        lua::lua_close(l);
    }
}
