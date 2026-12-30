//! libuv callback entry points for inline editor objects.

use std::panic::{AssertUnwindSafe, catch_unwind};

pub(in crate::runtime_rs::uv) fn run_trampoline(f: impl FnOnce()) {
    if catch_unwind(AssertUnwindSafe(f)).is_err() {
        // This legacy C ABI aborts on a panic already. Returning is unsafe for e.g.
        // a buffer allocation callback whose output may be uninitialized.
        std::process::abort();
    }
}
