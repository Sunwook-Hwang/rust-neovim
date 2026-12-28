//! Environment snapshots, completion names, and delimited path lists.
pub mod access;
pub mod expand;
pub mod home;
pub use home::{home_replace_into, home_replaced};
pub use reovim_base::environment_identity as identity;
pub mod locale;
pub mod runtime;
pub mod stdpaths;
pub use access::{os_unsetenv, reovim_env_init};
pub use identity::reovim_os_get_pid;
pub use reovim_base::environment_users as users;
pub use runtime::{exepath_prefix, vim_getenv};
pub use stdpaths::appname_bytes;

use core::ptr;

fn os_str_bytes(s: &std::ffi::OsStr) -> Vec<u8> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        s.as_bytes().to_vec()
    }
    #[cfg(not(unix))]
    {
        s.to_string_lossy().into_owned().into_bytes()
    }
}

fn env_name(index: i32) -> Option<std::ffi::OsString> {
    let (name, _) = std::env::vars_os().nth(usize::try_from(index).ok()?)?;
    Some(name)
}

pub fn get_env_name(xp: &reovim_base::expand::Expand, index: i32) -> *mut u8 {
    env_name(index).map_or(ptr::null_mut(), |name| {
        xp.write_name([&os_str_bytes(&name), b""])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_name_rejects_negative_and_out_of_range_indices() {
        assert!(env_name(-1).is_none());
        assert!(env_name(i32::MAX).is_none());
    }
}
