//! Generated readonly length/discriminator buckets are interpreted directly in Rust.
use super::helpers;
use crate::decoration::ApiError as Error;
use crate::event::unpacker::Handler;
use core::ptr;
pub type Host = u8;
unsafe fn lookup(_h: &Host, name: *const u8, n: usize, err: *mut Error) -> Handler {
    unsafe {
        let positions = &super::dispatch_retired::REOVIM_API_METHOD_POSITIONS;
        let ranges = &super::dispatch_retired::REOVIM_API_METHOD_RANGES;
        let methods = &super::dispatch_retired::method_handlers.0;
        if n > 0 && n < positions.len() {
            let pos = positions[n] as usize;
            assert!(pos < n);
            let character = *name.add(pos) as usize;
            if character < 128 {
                let [low, high] = ranges[n][character];
                assert!(high as usize <= methods.len());
                let query = core::slice::from_raw_parts(name, n);
                for i in low..high {
                    let method = methods[i as usize];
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
        helpers::set_error(&super::helpers::reovim_api_helpers_host, err, 0, &message);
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
