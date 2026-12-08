use super::*;
use crate::lua::luv::{
    REGISTRY,
    handle::tests::{event_pcall, run},
    set_loop_stack,
};
use crate::lua::stack::OwnedLuaState;
use crate::runtime_rs::uv::{legacy, luv_handle};

#[test]
fn sparse_stdio_environment_exit_and_spawn_failure() {
    let vm = OwnedLuaState::new();
    vm.open_libs();
    let s = LuvStack::from_lua(vm.stack());
    let l = s.raw();
    // SAFETY: the test owns the VM, borrowed loop, and child through process exit and all closes.
    unsafe {
        let mut storage = vec![0u128; luv_handle::loop_size().div_ceil(size_of::<u128>())];
        let loop_ = storage.as_mut_ptr().cast();
        assert_eq!(legacy::init_loop(loop_), 0);
        set_loop_stack(s, loop_);
        let ctx = context(s);
        (*ctx).event_pcall = Some(event_pcall);

        for key in [c"uv_handle", c"uv_stream"] {
            s.create_table(0, 2);
            s.set_field(REGISTRY, key);
        }
        stream::register_metatable(s, HandleKind::Pipe, &[]);
        s.create_table(0, 5);
        s.register_safe_functions(FUNCTIONS);
        handle::register_metatable(s, KIND, METHODS);
        s.set_field(-10002, c"uv");
        let pipe = handle::alloc(LuvStack::from_raw(l), HandleKind::Pipe);
        assert_eq!(legacy::init_pipe(loop_, pipe, 0), 0);
        handle::setup(LuvStack::from_raw(l), ctx, pipe, HandleKind::Pipe);
        s.set_field(-10002, c"pipe");

        run(&vm, br#"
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
            &vm,
            br#"
            assert(not callback_error, callback_error)
            assert(seen_exit and eof and bytes == '123:value:/', bytes)
            child, pipe = nil, nil
            collectgarbage('collect'); collectgarbage('collect')
            assert(next(debug.getregistry().LUV_HANDLES) == nil)
        "#,
        );
        assert_eq!(legacy::close_loop(loop_), 0);
    }
}
