use super::*;
use core::mem::{align_of, offset_of};

#[test]
fn context_has_the_pinned_c_layout() {
    let pointer = size_of::<*const c_void>();
    assert_eq!(align_of::<LuvCtx>(), pointer);
    assert_eq!(size_of::<LuvCtx>(), 7 * pointer);
    assert_eq!(offset_of!(LuvCtx, loop_), 0);
    assert_eq!(offset_of!(LuvCtx, state), pointer);
    assert_eq!(offset_of!(LuvCtx, event_pcall), 2 * pointer);
    assert_eq!(offset_of!(LuvCtx, thread_pcall), 3 * pointer);
    assert_eq!(offset_of!(LuvCtx, thread_cpcall), 4 * pointer);
    assert_eq!(offset_of!(LuvCtx, mode), 5 * pointer);
    assert_eq!(offset_of!(LuvCtx, extra), 6 * pointer);
}

unsafe extern "C-unwind" fn push_context(l: *mut State) -> i32 {
    // SAFETY: Lua calls this function with a live stack; the registry owns the context.
    unsafe {
        let ctx = context(l);
        lua::lua_pushlightuserdata(l, ctx.cast());
    }
    1
}

#[test]
fn context_is_stack_neutral_and_shared_by_coroutines() {
    // SAFETY: This owns an isolated Lua state and closes it after its protected chunk.
    unsafe {
        let l = lua::luaL_newstate();
        assert!(!l.is_null());
        lua::luaL_openlibs(l);
        lua::lua_pushinteger(l, 17);
        let initial_height = lua::lua_gettop(l);
        let ctx = context(l);
        assert!(!ctx.is_null());
        assert!(ptr::eq(context(l), ctx));
        assert_eq!(lua::lua_gettop(l), initial_height);
        assert!((*ctx).loop_.is_null());
        assert!((*ctx).event_pcall.is_none());

        set_loop(l, ptr::null_mut());
        assert!(ptr::eq((*ctx).state, l));
        assert_eq!((*ctx).mode, -1);

        lua::lua_pushcclosure(l, push_context, 0);
        lua::lua_setfield(l, -10002, c"get_context".as_ptr().cast());
        let chunk = b"
          local context = get_context()
          local thread = coroutine.create(get_context)
          local ok, result = coroutine.resume(thread)
          assert(ok and result == context)
          assert(type(debug.getregistry().luv_context) == 'userdata')
          assert(type(debug.getregistry().LUV_HANDLES) == 'table')
        ";
        assert_eq!(
            lua::luaL_loadbuffer(
                l,
                chunk.as_ptr(),
                chunk.len(),
                c"luv context".as_ptr().cast()
            ),
            0
        );
        assert_eq!(lua::lua_pcall(l, 0, 0, 0), 0);
        assert_eq!(lua::lua_gettop(l), initial_height);
        assert_eq!(lua::lua_tointeger(l, -1), 17);
        lua::lua_close(l);
    }
}

unsafe fn run_chunk(l: *mut State, chunk: &[u8]) {
    // SAFETY: The caller supplies the live state; the chunk is executed protected.
    unsafe {
        assert_eq!(
            lua::luaL_loadbuffer(l, chunk.as_ptr(), chunk.len(), c"luv test".as_ptr().cast()),
            0
        );
        assert_eq!(lua::lua_pcall(l, 0, 0, 0), 0);
    }
}

#[test]
fn isolated_module_drains_its_loop_and_does_not_own_a_borrowed_loop() {
    // SAFETY: The test owns both Lua states and closes the borrowed user first.
    unsafe {
        let owner = lua::luaL_newstate();
        assert!(!owner.is_null());
        lua::luaL_openlibs(owner);
        assert_eq!(module::open_common(owner), 1);
        lua::lua_setfield(owner, -10002, c"native_uv".as_ptr().cast());
        let ctx = context(owner);
        let loop_ = (*ctx).loop_;
        assert!(!loop_.is_null());

        let borrower = lua::luaL_newstate();
        assert!(!borrower.is_null());
        lua::luaL_openlibs(borrower);
        set_loop(borrower, loop_);
        assert_eq!(module::open_common(borrower), 1);
        lua::lua_setfield(borrower, -10002, c"native_uv".as_ptr().cast());
        run_chunk(borrower, b"assert(native_uv._loop == nil)");
        lua::lua_close(borrower);

        run_chunk(
            owner,
            b"
          assert(type(native_uv._loop) == 'userdata')
          assert(getmetatable(native_uv._loop) == debug.getregistry()['uv_loop.meta'])
          local event = assert(native_uv.new_fs_event())
          closed = false
          event:close(function(...)
            closed = select('#', ...) == 0 and event:is_closing()
          end)
        ",
        );
        crate::runtime_rs::uv::luv_loop::run(loop_, 0);
        run_chunk(owner, b"assert(closed)");
        lua::lua_close(owner);
    }
}

#[test]
fn filesystem_requests_preserve_arity_and_scandir_identity() {
    // SAFETY: This test owns the Lua VM and runs its loop on the same thread.
    unsafe {
        let l = lua::luaL_newstate();
        assert!(!l.is_null());
        lua::luaL_openlibs(l);
        assert_eq!(module::open_common(l), 1);
        lua::lua_setfield(l, -10002, c"native_uv".as_ptr().cast());
        run_chunk(
            l,
            br#"
          local uv = native_uv
          local template = os.tmpname()
          os.remove(template)
          dir = assert(uv.fs_mkdtemp(template .. '-XXXXXX'))
          local file = dir .. '/input'
          local fd = assert(uv.fs_open(file, 'w+', 384))
          assert(uv.fs_write(fd, { 'ab', '\0cd' }, 0) == 5)
          assert(uv.fs_read(fd, 8, 0) == 'ab\0cd')
          assert(uv.fs_close(fd))

          local function pack(...)
            return { n = select('#', ...), ... }
          end
          local absent = pack(uv.fs_stat(dir .. '/absent'))
          assert(absent.n == 3 and absent[1] == nil and absent[3] == 'ENOENT')
          assert(absent[2] == 'ENOENT: no such file or directory: ' .. dir .. '/absent')

          local scan
          scan = assert(uv.fs_scandir(dir, function(...)
            local result = pack(...)
            assert(result.n == 2 and result[1] == nil and rawequal(result[2], scan))
            local entry = pack(uv.fs_scandir_next(scan))
            assert(entry.n == 2 and entry[1] == 'input' and entry[2] == 'file')
            assert(uv.fs_scandir_next(scan) == nil)
            scanned = true
          end))
          assert(type(scan) == 'userdata' and not scanned)
        "#,
        );
        let loop_ = (*context(l)).loop_;
        crate::runtime_rs::uv::luv_loop::run(loop_, 0);
        run_chunk(
            l,
            b"assert(scanned)
              assert(native_uv.fs_unlink(dir .. '/input'))
              assert(native_uv.fs_rmdir(dir))",
        );
        lua::lua_close(l);
    }
}
