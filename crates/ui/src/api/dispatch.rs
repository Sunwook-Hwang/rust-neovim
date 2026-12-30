//! Generated readonly length/discriminator buckets are interpreted directly in Rust.
use super::{
    dispatch_retired::{REOVIM_API_METHOD_POSITIONS, REOVIM_API_METHOD_RANGES, method_handlers},
    helpers,
};
use crate::decoration::ApiError as Error;
use crate::event::unpacker::Handler;

/// The handler of the request `name`. An unknown name is an error and gives a handler without a function.
pub fn lookup(name: &[u8], err: &mut Error) -> Handler {
    let position = REOVIM_API_METHOD_POSITIONS.get(name.len());
    if let Some(&byte) = position.and_then(|&position| name.get(position as usize))
        && let Some(&[low, high]) = REOVIM_API_METHOD_RANGES[name.len()].get(byte as usize)
        && let Some(method) = method_handlers[low as usize..high as usize]
            .iter()
            .find(|method| method.name == name)
    {
        return *method;
    }
    let text = if name.is_empty() {
        &b"<empty>"[..]
    } else {
        helpers::truncate_at_nul(name)
    };
    helpers::set_error(err, 0, &[b"Invalid method: ", text].concat());
    Handler::default()
}
