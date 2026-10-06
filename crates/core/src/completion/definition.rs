//! Ex user-command definition controller, including failure ownership.
use super::attributes::reovim_uc_scan_attr;
use super::registry::{RegistryHost, reovim_uc_add_command};
use super::user::reovim_uc_validate_name;
use super::*;
#[repr(C)]
pub struct DefinitionHost {
    pub registry: *const RegistryHost,
    pub list: unsafe extern "C-unwind" fn(*mut u8, usize),
    pub error: unsafe extern "C" fn(i32),
}
/// # Safety
/// Argument, callbacks and registration storage obey the original ex_command contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_command(
    argument: *mut u8,
    force: bool,
    host: *const DefinitionHost,
) {
    unsafe {
        let h = &*host;
        let registry = &*h.registry;
        let attributes = &*registry.attributes;
        let mut flags = 0;
        let mut default = -1;
        let mut local = 0;
        let mut completion = (*attributes.user).nothing;
        let mut completion_argument = ptr::null_mut();
        let mut address = attributes.contexts[0];
        let has_attributes = *argument == b'-';
        let mut p = argument;
        while *p == b'-' {
            p = p.add(1);
            let end = crate::text::reovim_text_skiptowhite(p);
            if reovim_uc_scan_attr(
                p,
                end.offset_from(p) as usize,
                &mut flags,
                &mut default,
                &mut local,
                &mut completion,
                &mut completion_argument,
                &mut address,
                attributes,
            ) == 0
            {
                ((*registry.allocation).free)(completion_argument.cast());
                return;
            }
            p = skipwhite(end).cast_mut();
        }
        let name = p;
        let end = reovim_uc_validate_name(name);
        if end.is_null() {
            (h.error)(0);
            ((*registry.allocation).free)(completion_argument.cast());
            return;
        }
        let length = end.offset_from(name) as usize;
        p = skipwhite(end).cast_mut();
        if !has_attributes && matches!(*p, 0 | b'|' | b'"' | b'\n') {
            (h.list)(name, length);
        } else if !(*name).is_ascii_uppercase() {
            (h.error)(1);
        } else if length <= 4 && core::slice::from_raw_parts(name, length) == &b"Next"[..length] {
            (h.error)(2);
        } else if completion > 0 && flags & attributes.masks[4] == 0 {
            (h.error)(3);
        } else {
            reovim_uc_add_command(
                name,
                length,
                p,
                flags,
                default as i64,
                local,
                completion,
                completion_argument,
                registry.no_reference,
                registry.no_reference,
                address,
                registry.no_reference,
                force,
                registry,
            );
            return;
        }
        ((*registry.allocation).free)(completion_argument.cast());
    }
}
crate::foundations::layout!(
    reovim_definition_host_layout,
    DefinitionHost {
        registry,
        list,
        error
    }
);
