use super::*;
use crate::lua::stack::OwnedLuaState;
use core::mem::{align_of, offset_of};

const LUA_GLOBALSINDEX: i32 = -10002;

fn run_chunk(vm: &OwnedLuaState, chunk: &[u8]) {
    if let Err(err) = vm.eval(chunk, c"luv test") {
        panic!("{err}");
    }
}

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

fn push_context(s: LuvStack) -> i32 {
    // SAFETY: `s` wraps a live Lua state; the registry owns the context.
    let ctx = unsafe { context(s.raw()) };
    s.inner().push_lightuserdata(ctx.cast());
    1
}

#[test]
fn context_is_stack_neutral_and_shared_by_coroutines() {
    let vm = OwnedLuaState::new();
    vm.open_libs();
    let s = LuvStack::from_lua(vm.stack());
    s.push_integer(17);
    let initial_height = s.get_top();
    // SAFETY: `vm` owns a live Lua state whose registry holds `LuvCtx`.
    unsafe {
        let l = s.raw();
        let ctx = context(l);
        assert!(!ctx.is_null());
        assert!(ptr::eq(context(l), ctx));
        assert_eq!(s.get_top(), initial_height);
        assert!((*ctx).loop_.is_null());
        assert!((*ctx).event_pcall.is_none());

        set_loop(l, ptr::null_mut());
        assert!(ptr::eq((*ctx).state, l));
        assert_eq!((*ctx).mode, -1);
    }

    s.inner().push_value(LUA_GLOBALSINDEX);
    s.register_safe_functions(&[(c"get_context", push_context)]);
    s.pop(1);
    run_chunk(
        &vm,
        b"
          local context = get_context()
          local thread = coroutine.create(get_context)
          local ok, result = coroutine.resume(thread)
          assert(ok and result == context)
          assert(type(debug.getregistry().luv_context) == 'userdata')
          assert(type(debug.getregistry().LUV_HANDLES) == 'table')
        ",
    );
    assert_eq!(s.get_top(), initial_height);
    assert_eq!(s.to_integer(-1), 17);
}

#[test]
fn isolated_module_drains_its_loop_and_does_not_own_a_borrowed_loop() {
    let owner = OwnedLuaState::new();
    owner.open_libs();
    let owner_s = LuvStack::from_lua(owner.stack());
    assert_eq!(module::open_common_stack(owner_s), 1);
    owner_s.set_field(LUA_GLOBALSINDEX, c"native_uv");

    {
        let borrower = OwnedLuaState::new();
        borrower.open_libs();
        let borrower_s = LuvStack::from_lua(borrower.stack());
        // SAFETY: `owner` outlives `borrower`, which is dropped at the end of this block.
        unsafe {
            let loop_ = (*context(owner_s.raw())).loop_;
            assert!(!loop_.is_null());
            set_loop(borrower_s.raw(), loop_);
        }
        assert_eq!(module::open_common_stack(borrower_s), 1);
        borrower_s.set_field(LUA_GLOBALSINDEX, c"native_uv");
        run_chunk(&borrower, b"assert(native_uv._loop == nil)");
    }

    run_chunk(
        &owner,
        b"
          assert(type(native_uv._loop) == 'userdata')
          assert(getmetatable(native_uv._loop) == debug.getregistry()['uv_loop.meta'])
          local event = assert(native_uv.new_fs_event())
          closed = false
          event:close(function(...)
            closed = select('#', ...) == 0 and event:is_closing()
          end)
          native_uv.run('default')
          assert(closed)
        ",
    );
}

#[test]
fn filesystem_requests_preserve_arity_and_scandir_identity() {
    let vm = OwnedLuaState::new();
    vm.open_libs();
    let s = LuvStack::from_lua(vm.stack());
    assert_eq!(module::open_common_stack(s), 1);
    s.set_field(LUA_GLOBALSINDEX, c"native_uv");
    run_chunk(
        &vm,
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
          uv.run('default')
          assert(scanned)
          assert(uv.fs_unlink(dir .. '/input'))
          assert(uv.fs_rmdir(dir))
        "#,
    );
}
