//! Generated readonly length/discriminator buckets are interpreted directly in Rust.
use super::helpers::{self, Host as HelpersHost};
use crate::decoration::ApiError as Error;
use crate::event::unpacker::Handler;
use core::ptr;
#[repr(C)]
pub struct Host {
    pub helpers: *const HelpersHost,
    pub methods: *const Handler,
    pub method_count: usize,
    pub positions: *const u8,
    pub ranges: *const [[u16; 2]; 128],
    pub lengths: usize,
}
unsafe fn lookup(h: &Host, name: *const u8, n: usize, err: *mut Error) -> Handler {
    unsafe {
        if n > 0 && n < h.lengths {
            let pos = *h.positions.add(n) as usize;
            assert!(pos < n);
            let character = *name.add(pos) as usize;
            if character < 128 {
                let [low, high] = (*h.ranges.add(n))[character];
                assert!(high as usize <= h.method_count);
                let query = core::slice::from_raw_parts(name, n);
                for i in low..high {
                    let method = *h.methods.add(i as usize);
                    if query == core::slice::from_raw_parts(method.name, n) {
                        return method;
                    }
                }
            }
        }
        let text = if n == 0 {
            &b"<empty>"[..]
        } else {
            let span = helpers::reovim_api_cstrn_as_string(name.cast_mut(), n);
            core::slice::from_raw_parts(span.data, span.size)
        };
        let mut message = Vec::with_capacity(b"Invalid method: ".len() + text.len());
        message.extend_from_slice(b"Invalid method: ");
        message.extend_from_slice(text);
        helpers::set_error(&*h.helpers, err, 0, &message);
        Handler {
            name: ptr::null(),
            function: None,
            fast: false,
            allocated: false,
        }
    }
}
/// # Safety
/// Host metadata and name/error pointers follow Native dispatch contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_api_msgpack_rpc_get_handler_for(
    h: *const Host,
    name: *const u8,
    n: usize,
    err: *mut Error,
) -> Handler {
    unsafe { lookup(&*h, name, n, err) }
}
/// # Safety
/// Same name/error ABI as the public Native dispatcher.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_api_dispatch_native(
    name: *const u8,
    n: usize,
    err: *mut Error,
) -> Handler {
    unsafe {
        lookup(
            &super::dispatch_retired::reovim_api_dispatch_host,
            name,
            n,
            err,
        )
    }
}
crate::foundations::layout!(
    reovim_api_dispatch_layout,
    Host {
        helpers,
        methods,
        method_count,
        positions,
        ranges,
        lengths
    }
);
