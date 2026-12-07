//! Unified registration entry point for all `f1`-owned `luv` submodules.
//!
//! D's `crates/core/src/lua/luv/mod.rs` calls `f1::register(l)` once with the
//! `luv` module table on top of the Lua stack.

use crate::ffi::luajit;
use crate::lua::converter::State;

use super::{
    Method, SafeMethod, async_handle, check, constants, dns, idle, loop_api, misc, poll, prepare,
    register_functions, register_safe_functions, tcp, thread, timer, udp, work, wtf8,
};

const STATELESS_FUNCTIONS: &[Method] =
    &[(c"translate_sys_error", constants::luv_translate_sys_error)];

const STATELESS_SAFE_FUNCTIONS: &[SafeMethod] = &[
    (c"version", misc::luv_version),
    (c"version_string", misc::luv_version_string),
    (c"hrtime", misc::luv_hrtime),
    (c"sleep", misc::luv_sleep),
    (c"uptime", misc::luv_uptime),
    (c"get_total_memory", misc::luv_get_total_memory),
    (c"get_free_memory", misc::luv_get_free_memory),
    (c"get_constrained_memory", misc::luv_get_constrained_memory),
    (c"get_available_memory", misc::luv_get_available_memory),
    (c"resident_set_memory", misc::luv_resident_set_memory),
    (c"loadavg", misc::luv_loadavg),
    (c"cwd", misc::luv_cwd),
    (c"chdir", misc::luv_chdir),
    (c"exepath", misc::luv_exepath),
    (c"os_homedir", misc::luv_os_homedir),
    (c"os_tmpdir", misc::luv_os_tmpdir),
    (c"os_gethostname", misc::luv_os_gethostname),
    (c"os_getpid", misc::luv_os_getpid),
    (c"getpid", misc::luv_os_getpid),
    (c"os_getppid", misc::luv_os_getppid),
    #[cfg(unix)]
    (c"getuid", misc::luv_getuid),
    #[cfg(unix)]
    (c"getgid", misc::luv_getgid),
    #[cfg(unix)]
    (c"setuid", misc::luv_setuid),
    #[cfg(unix)]
    (c"setgid", misc::luv_setgid),
    (c"getrusage", misc::luv_getrusage),
    (c"getrusage_thread", misc::luv_getrusage_thread),
    (c"gettimeofday", misc::luv_gettimeofday),
    (c"clock_gettime", misc::luv_clock_gettime),
    (c"random", misc::luv_random),
    (c"os_getenv", misc::luv_os_getenv),
    (c"os_setenv", misc::luv_os_setenv),
    (c"os_unsetenv", misc::luv_os_unsetenv),
    (c"os_environ", misc::luv_os_environ),
    (c"os_uname", misc::luv_os_uname),
    (c"os_get_passwd", misc::luv_os_get_passwd),
    (c"os_getpriority", misc::luv_os_getpriority),
    (c"os_setpriority", misc::luv_os_setpriority),
    (c"cpu_info", misc::luv_cpu_info),
    (c"interface_addresses", misc::luv_interface_addresses),
    (c"available_parallelism", misc::luv_available_parallelism),
    (c"cpumask_size", misc::luv_cpumask_size),
    (
        c"disable_stdio_inheritance",
        misc::luv_disable_stdio_inheritance,
    ),
    (c"guess_handle", misc::luv_guess_handle),
    (c"get_process_title", misc::luv_get_process_title),
    (c"set_process_title", misc::luv_set_process_title),
    (c"if_indextoname", misc::luv_if_indextoname),
    (c"if_indextoiid", misc::luv_if_indextoiid),
    (c"wtf8_length_as_utf16", wtf8::luv_wtf8_length_as_utf16),
    (c"wtf8_to_utf16", wtf8::luv_wtf8_to_utf16),
    (c"utf16_length_as_wtf8", wtf8::luv_utf16_length_as_wtf8),
    (c"utf16_to_wtf8", wtf8::luv_utf16_to_wtf8),
];

/// Register all `f1`-owned `luv` tables, metatables, and module functions.
///
enum ModuleKind {
    Handle(super::HandleKind),
    Stream(super::HandleKind),
    Plain,
}

struct ModuleSpec {
    kind: ModuleKind,
    methods: &'static [Method],
    functions: &'static [Method],
}

const F1_MODULES: &[ModuleSpec] = &[
    ModuleSpec {
        kind: ModuleKind::Handle(super::HandleKind::Timer),
        methods: timer::METHODS,
        functions: timer::FUNCTIONS,
    },
    ModuleSpec {
        kind: ModuleKind::Handle(super::HandleKind::Idle),
        methods: idle::METHODS,
        functions: idle::FUNCTIONS,
    },
    ModuleSpec {
        kind: ModuleKind::Handle(super::HandleKind::Check),
        methods: check::METHODS,
        functions: check::FUNCTIONS,
    },
    ModuleSpec {
        kind: ModuleKind::Handle(super::HandleKind::Prepare),
        methods: prepare::METHODS,
        functions: prepare::FUNCTIONS,
    },
    ModuleSpec {
        kind: ModuleKind::Handle(super::HandleKind::Async),
        methods: async_handle::METHODS,
        functions: async_handle::FUNCTIONS,
    },
    ModuleSpec {
        kind: ModuleKind::Handle(super::HandleKind::Poll),
        methods: poll::METHODS,
        functions: poll::FUNCTIONS,
    },
    ModuleSpec {
        kind: ModuleKind::Plain,
        methods: &[],
        functions: loop_api::FUNCTIONS,
    },
    ModuleSpec {
        kind: ModuleKind::Stream(super::HandleKind::Tcp),
        methods: tcp::METHODS,
        functions: tcp::FUNCTIONS,
    },
    ModuleSpec {
        kind: ModuleKind::Plain,
        methods: &[],
        functions: dns::FUNCTIONS,
    },
];

pub(super) unsafe fn register(l: *mut State) {
    // SAFETY: Caller guarantees `l` is valid with module table at stack top.
    unsafe {
        constants::push_constants_table(l);
        luajit::lua_setfield(l, -2, c"constants".as_ptr().cast());
        constants::push_errno_table(l);
        luajit::lua_setfield(l, -2, c"errno".as_ptr().cast());

        register_functions(l, STATELESS_FUNCTIONS);
        register_safe_functions(l, STATELESS_SAFE_FUNCTIONS);
        for spec in F1_MODULES {
            match spec.kind {
                ModuleKind::Handle(kind) => {
                    super::handle::register_metatable(l, kind, spec.methods)
                }
                ModuleKind::Stream(kind) => {
                    super::stream::register_metatable(l, kind, spec.methods)
                }
                ModuleKind::Plain => {}
            }
            register_functions(l, spec.functions);
        }
        work::register(l);
        let s = super::LuvStack::from_raw(l);
        super::handle::register_metatable_with_safe(s, super::HandleKind::Udp, &[], udp::METHODS);
        register_safe_functions(l, udp::FUNCTIONS);
        thread::register(s);
    }
}

#[cfg(test)]
mod f1_module_spec_tests {
    use super::{F1_MODULES, ModuleKind};

    #[test]
    fn f1_module_specs_match_kind_invariants() {
        assert_eq!(F1_MODULES.len(), 9);
        for spec in F1_MODULES {
            assert!(!spec.functions.is_empty());
            match spec.kind {
                ModuleKind::Handle(_) | ModuleKind::Stream(_) => {
                    assert!(!spec.methods.is_empty());
                }
                ModuleKind::Plain => {
                    assert!(spec.methods.is_empty());
                }
            }
        }
    }
}
