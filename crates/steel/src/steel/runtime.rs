//! Owner A (3면): Steel engine lifecycle and the VmCore re-entrancy stack.
//!
//! One engine per process, on the main thread, created on first use. While Steel code
//! runs at depth 0 the engine is mutably borrowed; editor code reached from a host
//! builtin calls back into Steel through the builtin's `VmCore` (the top of
//! `VM_STACK`) instead of the engine.

use core::cell::{Cell, RefCell};
use core::marker::PhantomData;
use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};

use steel::compiler::program::Executable;
use steel::rerrs::ErrorKind;
use steel::steel_vm::VmCore;
use steel::steel_vm::engine::{CachedSourcedFile, Engine};
use steel::{SteelErr, SteelVal};
use xxhash_rust::xxh3::xxh3_128;

const MAX_FILE_EXEC_CACHE_ENTRIES: usize = 64;

#[derive(Clone)]
enum CachedFileExec {
    Executable(Executable),
    Sourced(CachedSourcedFile),
}

// Neither the engine nor rooted values may be dropped by thread-local teardown:
// dropping a root touches Steel's own thread-locals, which may already be gone
// ("thread local panicked on drop" abort). `shutdown` tears down in order instead.
thread_local! {
    static ENGINE: ManuallyDrop<RefCell<Option<Engine>>> =
        const { ManuallyDrop::new(RefCell::new(None)) };
    /// `VmCore` of each host builtin currently on the Rust stack, innermost last.
    static VM_STACK: RefCell<Vec<*mut VmCore<'static>>> = const { RefCell::new(Vec::new()) };
    static DISABLED: Cell<bool> = const { Cell::new(false) };
    /// Compiled `Executable` / `CachedSourcedFile` cache for repeatedly sourced runtime
    /// `.scm` files (such as `colors/*.scm`), keyed by `(path, xxh3_128(source))`.
    static FILE_EXEC_CACHE: RefCell<HashMap<PathBuf, ([u8; 16], CachedFileExec)>> =
        RefCell::new(HashMap::new());
}

/// Keeps a builtin's `VmCore` on the re-entrancy stack; pops on drop (also when the
/// builtin returns early or a panic is caught). Borrows the `VmCore`, so the builtin
/// cannot touch it while editor code may re-enter through the stack.
pub(crate) struct VmCoreGuard<'g> {
    _vm: PhantomData<&'g mut ()>,
}

pub(crate) fn push_vm_core<'g>(ctx: &'g mut VmCore<'_>) -> VmCoreGuard<'g> {
    let ptr: *mut VmCore<'static> = (ctx as *mut VmCore<'_>).cast();
    VM_STACK.with_borrow_mut(|s| s.push(ptr));
    VmCoreGuard { _vm: PhantomData }
}

impl Drop for VmCoreGuard<'_> {
    fn drop(&mut self) {
        VM_STACK.with_borrow_mut(|s| s.pop());
    }
}

/// Number of host builtins currently running (re-entrancy depth).
pub(crate) fn depth() -> usize {
    VM_STACK.with_borrow(|s| s.len())
}

pub(crate) fn generic(message: impl Into<String>) -> SteelErr {
    SteelErr::new(ErrorKind::Generic, message.into())
}

pub(super) fn caught<T>(
    what: &str,
    f: impl FnOnce() -> Result<T, SteelErr>,
) -> Result<T, SteelErr> {
    crate::script::catch_panic(f)
        .unwrap_or_else(|message| Err(generic(format!("panic in {what}: {message}"))))
}

/// Run `f` with the engine, creating it on first use. Fails while Steel already runs
/// at depth 0; callers that may be nested use [`call_value`].
pub(crate) fn with_engine<R>(
    f: impl FnOnce(&mut Engine) -> Result<R, SteelErr>,
) -> Result<R, SteelErr> {
    if DISABLED.get() {
        return Err(generic("Steel is disabled: engine creation failed"));
    }
    ENGINE.with(|cell| {
        let mut slot = cell
            .try_borrow_mut()
            .map_err(|_| generic("Steel engine is busy (nested evaluation)"))?;
        if slot.is_none() {
            match caught("engine creation", super::snapshot::create_engine) {
                Ok(engine) => *slot = Some(engine),
                Err(err) => {
                    DISABLED.set(true);
                    return Err(generic(format!("engine creation failed: {err}")));
                }
            }
        }
        f(slot.as_mut().expect("engine just created"))
    })
}

/// Whether the engine exists. Never creates it.
pub(crate) fn is_initialized() -> bool {
    ENGINE.with(|cell| cell.try_borrow().map(|e| e.is_some()).unwrap_or(true))
}

/// Call `func`: a native function directly, otherwise through the innermost running
/// builtin's `VmCore` when Steel is on the stack, otherwise through the engine. Never
/// unwinds.
pub(crate) fn call_value(func: SteelVal, args: Vec<SteelVal>) -> Result<SteelVal, SteelErr> {
    // A native function needs no VM: calling it directly leaves the engine unborrowed,
    // so the editor code it runs (`:steel`, a `<Cmd>steel` mapping) can evaluate Steel.
    if let SteelVal::FuncV(native) = func {
        return caught("Steel call", || native(&args));
    }
    match VM_STACK.with_borrow(|s| s.last().copied()) {
        // SAFETY: the pointer was pushed by `push_vm_core` from the `&mut VmCore` the VM
        // passed to a builtin that is still running further up this thread's stack; its
        // `VmCoreGuard` borrows that reference, so nothing else touches the VmCore until
        // the guard pops it. Builtins reached from this call push and pop their own
        // pointers before we resume, so accesses stay properly nested. The vendored
        // `call_function_reentrant` catches panics and restores the VM on error.
        Some(vm) => unsafe { (*vm).call_function_reentrant(&func, args) },
        None => with_engine(move |engine| {
            caught("Steel call", || engine.call_function_with_args(func, args))
        }),
    }
}

/// Slice-based fast path for [`call_value`] (avoids `Vec` allocation at depth 0).
pub(crate) fn call_value_slice(
    func: SteelVal,
    args: &mut [SteelVal],
) -> Result<SteelVal, SteelErr> {
    if let SteelVal::FuncV(native) = func {
        return caught("Steel call", || native(args));
    }
    match VM_STACK.with_borrow(|s| s.last().copied()) {
        // SAFETY: same nesting contract as `call_value`.
        Some(vm) => unsafe { (*vm).call_function_reentrant(&func, args.to_vec()) },
        None => with_engine(move |engine| {
            caught("Steel call", || {
                engine.call_function_with_args_from_mut_slice(func, args)
            })
        }),
    }
}

/// Zero-argument fast path for [`call_value`] (avoids `Vec` allocation at depth 0).
pub(crate) fn call_value_0(func: SteelVal) -> Result<SteelVal, SteelErr> {
    if let SteelVal::FuncV(native) = func {
        return caught("Steel call", || native(&[]));
    }
    match VM_STACK.with_borrow(|s| s.last().copied()) {
        // SAFETY: same nesting contract as `call_value`.
        Some(vm) => unsafe { (*vm).call_function_reentrant(&func, Vec::new()) },
        None => {
            with_engine(move |engine| caught("Steel call", || engine.call_function_zero_args(func)))
        }
    }
}

/// Single-argument fast path for [`call_value`] (avoids `Vec` allocation at depth 0).
pub(crate) fn call_value_1(func: SteelVal, arg: SteelVal) -> Result<SteelVal, SteelErr> {
    if let SteelVal::FuncV(native) = func {
        return caught("Steel call", || native(&[arg]));
    }
    match VM_STACK.with_borrow(|s| s.last().copied()) {
        // SAFETY: same nesting contract as `call_value`.
        Some(vm) => unsafe { (*vm).call_function_reentrant(&func, vec![arg]) },
        None => with_engine(move |engine| {
            caught("Steel call", || engine.call_function_one_arg(func, arg))
        }),
    }
}

/// Look up a global procedure by `name` and call it with zero arguments in a single
/// engine borrow (`v:steel.<name>()` fast path).
pub(crate) fn call_named_zero_args(name: &str) -> Result<SteelVal, SteelErr> {
    if let Some(vm) = VM_STACK.with_borrow(|s| s.last().copied()) {
        // SAFETY: the top entry belongs to the suspended builtin on this thread.
        let func = unsafe { (*vm).extract_global(name) }?;
        if !func.is_function() {
            return Err(generic(format!("v:steel.{name} is not a procedure")));
        }
        return call_value_0(func);
    }
    enum Target {
        Native(fn(&[SteelVal]) -> steel::rvals::Result<SteelVal>),
        Done(SteelVal),
    }
    match with_engine(|engine| {
        let func = engine.extract_value(name)?;
        if !func.is_function() {
            return Err(generic(format!("v:steel.{name} is not a procedure")));
        }
        // Release the engine borrow before invoking a plain native function so editor
        // code it triggers (`:steel`, autocmds) can re-enter Steel without hitting busy.
        if let SteelVal::FuncV(native) = func {
            return Ok(Target::Native(native));
        }
        caught("Steel call", || engine.call_function_zero_args(func)).map(Target::Done)
    })? {
        Target::Native(native) => caught("Steel call", || native(&[])),
        Target::Done(val) => Ok(val),
    }
}

/// Look up a global without compiling source or interrupting a running VM.
pub(crate) fn global(name: &str) -> Result<SteelVal, SteelErr> {
    match VM_STACK.with_borrow(|s| s.last().copied()) {
        // SAFETY: the top entry belongs to the suspended builtin on this thread.
        Some(vm) => unsafe { (*vm).extract_global(name) },
        None => with_engine(|engine| engine.extract_value(name)),
    }
}

/// Evaluate source and return the last value (`Void` when empty).
use core::sync::atomic::{AtomicU64, Ordering};

static STEEL_EVAL_COUNT: AtomicU64 = AtomicU64::new(0);

/// Total number of source-string `steel::eval` calls (compile + run) in this process.
pub(crate) fn eval_count() -> u64 {
    STEEL_EVAL_COUNT.load(Ordering::Relaxed)
}

/// Count a compile that does not go through [`eval`] (a module compiled into the `mods/` cache).
pub(super) fn count_eval() {
    STEEL_EVAL_COUNT.fetch_add(1, Ordering::Relaxed);
}

pub(crate) fn eval(src: &str, path: Option<&std::path::Path>) -> Result<SteelVal, SteelErr> {
    count_eval();
    if let Some(vm) = VM_STACK.with_borrow(|stack| stack.last().copied()) {
        if let Some(path) = path
            // SAFETY: the top VM_STACK entry belongs to the suspended builtin on this thread.
            && let Some(res) =
                unsafe { super::config_cache::try_eval_startup_sourced(vm, src, path) }
        {
            return caught("Steel evaluation", || res);
        }
        return caught("Steel evaluation", || {
            // SAFETY: the top entry belongs to the suspended builtin on this thread.
            // Its guard holds the exclusive borrow and nested builtins stack their own guards.
            unsafe { (*vm).eval_file_reentrant(src.to_owned(), path.map(|p| p.to_path_buf())) }
        });
    }
    let src = src.to_owned();
    let path = path.map(|p| p.to_path_buf());
    with_engine(move |engine| {
        caught("Steel evaluation", || {
            let values = match path {
                Some(path) => engine.compile_and_run_raw_program_with_path(src, path)?,
                None => engine.compile_and_run_raw_program(src)?,
            };
            Ok(values.into_iter().last().unwrap_or(SteelVal::Void))
        })
    })
}

fn insert_file_exec_cache(path: PathBuf, hash: [u8; 16], entry: CachedFileExec) {
    FILE_EXEC_CACHE.with_borrow_mut(|cache| {
        if cache.len() >= MAX_FILE_EXEC_CACHE_ENTRIES && !cache.contains_key(&path) {
            cache.clear();
        }
        cache.insert(path, (hash, entry));
    });
}

/// Evaluate a file whose compiled `Executable` can be safely reused across repeated
/// invocations when its content hash (`xxh3_128`) is unchanged (e.g. `colors/*.scm`).
pub(crate) fn eval_cached_file(path: &Path, src: &str) -> Result<SteelVal, SteelErr> {
    let hash = xxh3_128(src.as_bytes()).to_le_bytes();
    let cached = FILE_EXEC_CACHE.with_borrow(|cache| {
        cache
            .get(path)
            .filter(|(h, _)| *h == hash)
            .map(|(_, exec)| exec.clone())
    });

    if let Some(vm) = VM_STACK.with_borrow(|stack| stack.last().copied()) {
        // SAFETY: the top VM_STACK entry belongs to the suspended builtin on this thread.
        if let Some(res) = unsafe { super::config_cache::try_eval_startup_sourced(vm, src, path) } {
            return caught("Steel cached evaluation", || res);
        }
        return caught("Steel cached evaluation", || {
            if let Some(entry) = cached {
                return match entry {
                    CachedFileExec::Executable(exec) => {
                        // SAFETY: top VM_STACK entry is active on this thread.
                        unsafe { (*vm).run_executable_reentrant(&exec) }
                    }
                    CachedFileExec::Sourced(sourced) => {
                        // SAFETY: top VM_STACK entry is active on this thread.
                        unsafe { (*vm).run_cached_sourced_file_reentrant(&sourced) }
                    }
                };
            }
            // SAFETY: top VM_STACK entry is active on this thread.
            let (base_sym, base_const) = unsafe { (*vm).symbol_and_const_counts() };
            if let Some(mut sourced) =
                super::config_cache::read_sourced_disk_cache(path, hash, base_sym, base_const)
            {
                // SAFETY: top VM_STACK entry is active on this thread.
                let val = unsafe { (*vm).run_cached_sourced_file_reentrant(&sourced) }?;
                sourced.constant_adds.clear();
                sourced.file.symbol_map_adds.clear();
                insert_file_exec_cache(path.to_path_buf(), hash, CachedFileExec::Sourced(sourced));
                return Ok(val);
            }
            // SAFETY: top VM_STACK entry is active on this thread.
            let (exec, disk_entry) = unsafe {
                (*vm).compile_file_reentrant_for_disk_cache(
                    src.to_owned(),
                    path.to_path_buf(),
                    hash,
                )?
            };
            if let Some(ref entry) = disk_entry {
                super::config_cache::write_sourced_disk_cache(
                    path, hash, base_sym, base_const, entry,
                );
            }
            insert_file_exec_cache(
                path.to_path_buf(),
                hash,
                CachedFileExec::Executable(exec.clone()),
            );
            // SAFETY: top VM_STACK entry is active on this thread.
            unsafe { (*vm).run_executable_reentrant(&exec) }
        });
    }

    let path_buf = path.to_path_buf();
    let src_owned = if cached.is_none() {
        Some(src.to_owned())
    } else {
        None
    };
    with_engine(move |engine| {
        caught("Steel cached evaluation", || {
            if let Some(entry) = cached {
                return match entry {
                    CachedFileExec::Executable(exec) => {
                        let values = engine.run_compiled_executable(&exec)?;
                        Ok(values.into_iter().last().unwrap_or(SteelVal::Void))
                    }
                    CachedFileExec::Sourced(sourced) => engine.run_cached_sourced_file(&sourced),
                };
            }
            let (base_sym, base_const) = engine.symbol_and_const_counts();
            if let Some(mut sourced) =
                super::config_cache::read_sourced_disk_cache(&path_buf, hash, base_sym, base_const)
            {
                let val = engine.run_cached_sourced_file(&sourced)?;
                sourced.constant_adds.clear();
                sourced.file.symbol_map_adds.clear();
                insert_file_exec_cache(path_buf, hash, CachedFileExec::Sourced(sourced));
                return Ok(val);
            }
            let (exec, disk_entry) = engine.compile_file_for_disk_cache(
                src_owned.expect("source present on cache miss"),
                path_buf.clone(),
                hash,
            )?;
            if let Some(ref entry) = disk_entry {
                super::config_cache::write_sourced_disk_cache(
                    &path_buf, hash, base_sym, base_const, entry,
                );
            }
            insert_file_exec_cache(path_buf, hash, CachedFileExec::Executable(exec.clone()));
            let values = engine.run_compiled_executable(&exec)?;
            Ok(values.into_iter().last().unwrap_or(SteelVal::Void))
        })
    })
}

/// Render an error with Lua E5108-style `<file>:<line>:<col>` and `stack traceback:`
/// without ANSI escape codes.
pub(crate) fn error_text(err: &SteelErr) -> String {
    let rendered = ENGINE.with(|cell| {
        let slot = cell.try_borrow().ok()?;
        let engine = slot.as_ref()?;
        Some(super::error_format::format_steel_error_with_engine(
            engine, err,
        ))
    });
    rendered
        .unwrap_or_else(|| super::error_format::format_steel_error(err, |_| None))
        .trim_end()
        .to_owned()
}

/// Drop resident Steel compile-time scratch state after `init.scm` finishes and return
/// freed mimalloc pages to the OS.
#[cold]
#[inline(never)]
pub(super) fn drop_compiler_state_after_init() {
    let mut dropped = false;
    ENGINE.with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut()
            && let Some(engine) = slot.as_mut()
        {
            engine.drop_compiler_state();
            dropped = true;
        }
    });
    if dropped {
        crate::startup::trace_steel_startup(c"Steel compiler state dropped");
        crate::allocation::purge_freed_heap_immediately();
    }
}

/// Orderly teardown: refs first, then the engine. Idempotent.
pub(crate) fn shutdown() {
    FILE_EXEC_CACHE.with_borrow_mut(HashMap::clear);
    super::config_cache::flush_pending_write();
    super::commands::clear_exports();
    super::callbacks::clear_foreign_factory();
    super::refs::clear();
    let engine = ENGINE.with(|cell| cell.try_borrow_mut().ok().and_then(|mut e| e.take()));
    drop(engine);
}

#[cfg(test)]
mod tests {
    use core::cell::Cell;

    use steel::rvals::Result as SResult;

    use super::*;

    thread_local! {
        static CALLBACK: Cell<i32> = const { Cell::new(0) };
    }

    /// A host builtin as the API codegen will emit it: push the `VmCore`, then run
    /// editor code that calls a stored Steel callback, swallowing its error (what
    /// autocmd and keymap dispatch do after reporting).
    fn host_call_swallow(ctx: &mut VmCore, args: &[SteelVal]) -> Option<SResult<SteelVal>> {
        let _guard = push_vm_core(ctx);
        let arg = args.first().cloned().unwrap_or(SteelVal::IntV(0));
        let id = CALLBACK.get();
        Some(Ok(match super::super::call_ref(id, &[arg]) {
            Ok(value) => value,
            Err(_) => SteelVal::StringV("swallowed".into()),
        }))
    }

    fn setup() {
        shutdown();
        with_engine(|engine| {
            engine.register_value("host-call-swallow", SteelVal::BuiltIn(host_call_swallow));
            Ok(())
        })
        .expect("engine");
    }

    fn last(src: &str) -> String {
        match eval(src, None) {
            Ok(v) => v.to_string(),
            Err(e) => format!("ERR {e}"),
        }
    }

    fn set_callback(src: &str) {
        let f = eval(src, None).expect("callback");
        CALLBACK.set(super::super::register_ref(f).expect("ref"));
    }

    /// Regression test for the vendored unwinder fix in `call_function_reentrant`:
    /// upstream drops the builtin caller's frame when a re-entrant call fails, so the
    /// caller's locals are gone (non-tail) or the VM indexes out of bounds (tail).
    #[test]
    fn caller_frame_survives_a_failed_reentrant_call() {
        setup();
        set_callback("(lambda (x) (if (= x 2) (car '()) (* x 10)))");
        // Non-tail: locals around the failing call stay intact.
        assert_eq!(
            last("(let ([a 5] [b 6]) (define r (host-call-swallow 2)) (list a b r))"),
            "(5 6 \"swallowed\")"
        );
        // Tail position, repeated: crashed or corrupted the VM without the patch.
        assert_eq!(
            last(
                "(define (loop n acc) (if (= n 0) acc (loop (- n 1) (cons (host-call-swallow 2) acc)))) (length (loop 200 '()))"
            ),
            "200"
        );
        // Successful calls and plain code still work afterwards.
        assert_eq!(
            last("(list (host-call-swallow 1) (host-call-swallow 3))"),
            "(10 30)"
        );
        assert_eq!(last("(map (lambda (x) (+ x 1)) (list 1 2))"), "(2 3)");
        assert_eq!(depth(), 0);
        shutdown();
    }

    #[test]
    fn nested_three_levels_through_the_vm_stack() {
        setup();
        // The callback re-enters the host, which re-enters Steel, three levels deep.
        set_callback(
            "(lambda (level) (if (< level 3) (cons level (host-call-swallow (+ level 1))) (list level)))",
        );
        assert_eq!(last("(host-call-swallow 1)"), "(1 2 3)");
        assert_eq!(depth(), 0);
        shutdown();
    }

    #[test]
    fn panic_in_a_callback_becomes_an_error() {
        setup();
        fn host_panic(_ctx: &mut VmCore, _args: &[SteelVal]) -> Option<SResult<SteelVal>> {
            Some(crate::script::catch_panic(|| panic!("boom")).map_err(generic))
        }
        with_engine(|engine| {
            engine.register_value("host-panic", SteelVal::BuiltIn(host_panic));
            Ok(())
        })
        .unwrap();
        set_callback("(lambda (x) (host-panic))");
        assert_eq!(
            last("(list 1 (host-call-swallow 0) 2)"),
            "(1 \"swallowed\" 2)"
        );
        assert!(last("(host-panic)").contains("boom"));
        assert_eq!(last("(+ 40 2)"), "42");
        shutdown();
    }

    /// `:Inspect` shape: a native user-command callback runs `:steel` at depth 0.
    #[test]
    fn native_callback_evaluates_steel_at_depth_zero() {
        setup();
        fn native_eval(_args: &[SteelVal]) -> SResult<SteelVal> {
            eval("(+ 40 2)", None)
        }
        let id = super::super::register_ref(SteelVal::FuncV(native_eval)).unwrap();
        assert_eq!(super::super::call_ref(id, &[]).unwrap().to_string(), "42");
        super::super::free_ref(id);
        shutdown();
    }

    /// `(nvim_command "steel ...")` shape: pathless source evaluated from a builtin.
    #[test]
    fn builtin_evaluates_pathless_source() {
        setup();
        fn host_eval(ctx: &mut VmCore, args: &[SteelVal]) -> Option<SResult<SteelVal>> {
            let _guard = push_vm_core(ctx);
            let Some(SteelVal::StringV(src)) = args.first() else {
                return Some(Err(generic("host-eval: expected a string")));
            };
            Some(eval(src.as_str(), None))
        }
        with_engine(|engine| {
            engine.register_value("host-eval", SteelVal::BuiltIn(host_eval));
            Ok(())
        })
        .unwrap();
        assert_eq!(
            last("(list 1 (host-eval \"(define nested-x 7) (+ nested-x 1)\") 2)"),
            "(1 8 2)"
        );
        assert_eq!(last("nested-x"), "7");
        assert_eq!(depth(), 0);
        shutdown();
    }

    #[test]
    fn refs_root_values_and_free_cleanly() {
        setup();
        let before = super::super::live_ref_count();
        let f = eval(
            "(let ([b (box 0)]) (lambda () (set-box! b (+ (unbox b) 1)) (unbox b)))",
            None,
        )
        .unwrap();
        let id = super::super::register_ref(f).unwrap();
        let copy = super::super::copy_ref(id);
        eval(
            "(define junk (map (lambda (i) (box i)) (range 0 2000)))",
            None,
        )
        .unwrap();
        assert_eq!(super::super::call_ref(id, &[]).unwrap().to_string(), "1");
        assert_eq!(super::super::call_ref(copy, &[]).unwrap().to_string(), "2");
        super::super::free_ref(id);
        super::super::free_ref(copy);
        assert!(super::super::call_ref(id, &[]).is_err());
        assert_eq!(super::super::live_ref_count(), before);
        shutdown();
    }

    /// Regression: plain `(require-builtin ...)` in 2+ subsequent units triggers
    /// `GlobalSlotRecycler`, which must trace `RootedSteelVal` callbacks in
    /// `GLOBAL_ROOTS`/`ROOTS` and all global-referencing opcodes (`CALLPRIMITIVETAIL`,
    /// `SET`, `READLOCAL0/1CALLGLOBAL`) instead of wiping their slots to `#<void>`.
    #[test]
    fn rooted_closure_survives_repeated_plain_require_builtin() {
        setup();
        with_engine(|engine| {
            use steel::steel_vm::register_fn::RegisterFn as _;
            let mut m = steel::steel_vm::builtin::BuiltInModule::new("test/many");
            for i in 0..120 {
                let name: &'static str = Box::leak(format!("many_fn_{i}").into_boxed_str());
                m.register_fn(name, move || i as isize);
            }
            engine.register_module(m);
            Ok(())
        })
        .unwrap();

        let cb = eval(
            "(require-builtin test/many) (lambda () (+ (many_fn_0) (many_fn_119)))",
            None,
        )
        .unwrap();
        let id = super::super::register_ref(cb).unwrap();

        let tail_cb = eval("(lambda () (many_fn_42))", None).unwrap();
        let tail_id = super::super::register_ref(tail_cb).unwrap();

        let local_call_cb = eval("(lambda (x) (+ x (many_fn_7)))", None).unwrap();
        let local_call_id = super::super::register_ref(local_call_cb).unwrap();

        // Repeated plain requires shadow > 200 slots, crossing FreeList::threshold (100 -> 200)
        // and reusing recycled slots if any were wrongly freed.
        eval("(require-builtin test/many) (many_fn_1)", None).unwrap();
        eval("(require-builtin test/many) (many_fn_2)", None).unwrap();
        eval("(require-builtin test/many) (many_fn_3)", None).unwrap();

        assert_eq!(super::super::call_ref(id, &[]).unwrap().to_string(), "119");
        assert_eq!(
            super::super::call_ref(tail_id, &[]).unwrap().to_string(),
            "42"
        );
        assert_eq!(
            super::super::call_ref(local_call_id, &[SteelVal::IntV(3)])
                .unwrap()
                .to_string(),
            "10"
        );

        super::super::free_ref(id);
        super::super::free_ref(tail_id);
        super::super::free_ref(local_call_id);
        shutdown();
    }

    #[test]
    fn call_named_zero_args_releases_engine_for_funcv() {
        setup();
        fn reentrant_native(_args: &[SteelVal]) -> SResult<SteelVal> {
            eval("(+ 20 22)", None)
        }
        with_engine(|engine| {
            engine.register_value("reentrant-native", SteelVal::FuncV(reentrant_native));
            Ok(())
        })
        .expect("register");
        assert_eq!(
            call_named_zero_args("reentrant-native")
                .expect("FuncV must not hit engine busy on re-entry")
                .to_string(),
            "42"
        );
        shutdown();
    }
}
