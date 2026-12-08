//! Generated readonly length/discriminator buckets are interpreted directly in Rust.
use super::helpers;
use crate::decoration::ApiError as Error;
use crate::event::unpacker::Handler;
use core::ptr;
/// # Safety
/// Pointers and host state satisfy the corresponding editor ABI contract.
pub unsafe extern "C" fn lookup(name: *const u8, n: usize, err: *mut Error) -> Handler {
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
        helpers::set_error(&mut *err, 0, &message);
        Handler {
            name: ptr::null(),
            function: None,
            fast: false,
            allocated: false,
        }
    }
}
pub use self::lookup as reovim_api_dispatch_native;
/// # Safety
/// Host metadata and name/error pointers follow Native dispatch contracts.
pub use lookup as reovim_api_msgpack_rpc_get_handler_for;
