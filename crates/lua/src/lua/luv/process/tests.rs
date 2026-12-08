use super::*;
use crate::lua::luv::{
    REGISTRY,
    handle::tests::{event_pcall, run},
    set_loop,
};
use crate::runtime_rs::uv::{legacy, luv_handle};

#[test]
fn sparse_stdio_environment_exit_and_spawn_failure() {
    // SAFETY: the test owns the VM, borrowed loop, and child through process exit and all closes.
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
            lua::lua_createtable(l, 0, 2);
            lua::lua_setfield(l, REGISTRY, key.as_ptr().cast());
        }
        let s = super::LuvStack::from_raw(l);
        stream::register_metatable_with_safe(s, HandleKind::Pipe, &[], &[]);
        lua::lua_createtable(l, 0, 5);
        s.register_safe_functions(FUNCTIONS);
        handle::register_metatable_with_safe(s, KIND, &[], METHODS);
        lua::lua_setfield(l, -10002, c"uv".as_ptr().cast());
        let pipe = handle::alloc(l, HandleKind::Pipe);
        assert_eq!(legacy::init_pipe(loop_, pipe, 0), 0);
        handle::setup(l, ctx, pipe, HandleKind::Pipe);
        lua::lua_setfield(l, -10002, c"pipe".as_ptr().cast());

        run(l, br#"
            local bad, desc, code = uv.spawn('/nonexistent/rvi-luv-process-test', {})
            assert(bad == nil and code == 'ENOENT' and desc:match('^ENOENT:'))
            for _, badopt in ipairs({
              {{args=1}, '#3', 'args option must be table'},
              {{env=true}, '#2', 'env option must be table'},
              {{env={true}}, '#2', 'env table entries must be strings'},
              {{cwd=1}, '#2', 'cwd option must be string'},
              {{uid=false}, '#2', 'uid option must be number'},
              {{gid='5'}, '#2', 'gid option must be number'},
              {{stdio={false}}, '#2', 'stdio table entries must be nil, uv_stream_t, or integer'}
            }) do
                local ok, err = pcall(uv.spawn, '/bin/sh', badopt[1])
                assert(not ok and err:find(badopt[2], 1, true) and err:find(badopt[3], 1, true), err)
            end
            local function exited(...)
                assert(select('#', ...) == 2)
                local code, sig = ...
                assert(code == 7 and sig == 0)
                seen_exit = true
                child:close()
            end
            child, pid = uv.spawn('/bin/sh', {
                args = {'-c', 'printf "%s" "$1:$RVI_LUV_TEST:$PWD" >&3; exit 7', 'sh', 123},
                cwd = '/', env = {'RVI_LUV_TEST=value'}, stdio = {[4] = pipe},
                detached = false,
            }, exited)
            assert(type(child)=='userdata' and pid > 0 and pid == child:get_pid())
            assert(child:kill(0) == 0 and uv.kill(pid, '0') == 0)
            bytes = ''
            assert(pipe:read_start(function(...)
                if select('#', ...) == 0 then eof = true; pipe:close(); return end
                local err, s = ...
                assert(err == nil)
                bytes = bytes .. s
            end) == 0)
        "#);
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
            assert(seen_exit and eof and bytes == '123:value:/', bytes)
            child, pipe = nil, nil
            collectgarbage('collect'); collectgarbage('collect')
            assert(next(debug.getregistry().LUV_HANDLES) == nil)
        "#,
        );
        assert_eq!(legacy::close_loop(loop_), 0);
        lua::lua_close(l);
    }
}
