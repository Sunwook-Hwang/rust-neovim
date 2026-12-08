//! Secure-file and trust-command Lua dispatch with exact stack restoration.
use super::*;
use crate::ffi::luajit::{lua_getfield, lua_settable};
use crate::value::expression::evaluator::userfunc::ExCommand;
use core::ffi::CStr;

const INVALID_ARG: *const u8 = c"E475: Invalid argument: %s".as_ptr().cast();
const TRUST_ERROR: *const u8 = c"E5570: Cannot update trust file: %s".as_ptr().cast();

/// Classified `:trust` action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrustAction {
    Allow,
    Deny,
    Remove,
}

impl TrustAction {
    /// Pure Safe Rust parser for `:trust` flag tokens (`""`, `"++deny"`, `"++remove"`).
    pub fn parse_ex_flag(token: &[u8]) -> Option<Self> {
        match token {
            b"" => Some(Self::Allow),
            b"++deny" => Some(Self::Deny),
            b"++remove" => Some(Self::Remove),
            _ => None,
        }
    }

    /// Pure Safe Rust parser for `vim.secure.trust` action names.
    pub fn parse_name(action: &[u8]) -> Option<Self> {
        match action {
            b"allow" => Some(Self::Allow),
            b"deny" => Some(Self::Deny),
            b"remove" => Some(Self::Remove),
            _ => None,
        }
    }

    pub const fn as_cstr(self) -> &'static CStr {
        match self {
            Self::Allow => c"allow",
            Self::Deny => c"deny",
            Self::Remove => c"remove",
        }
    }

    pub const fn success_message_fmt(self) -> &'static CStr {
        match self {
            Self::Allow => c"Allowed in trust database: \"%s\"",
            Self::Deny => c"Denied in trust database: \"%s\"",
            Self::Remove => c"Removed from trust database: \"%s\"",
        }
    }
}

/// # Safety
/// Action/path are borrowed C strings; Lua stack cleanup follows protected calls.
pub unsafe extern "C-unwind" fn reovim_lua_trust(action: *const u8, path: *const u8) -> bool {
    unsafe {
        let state = executor::reovim_lua_get_global();
        let top = lua_gettop(state);
        lua_getfield(state, -10002, c"vim".as_ptr().cast());
        lua_getfield(state, -1, c"secure".as_ptr().cast());
        lua_getfield(state, -1, c"trust".as_ptr().cast());
        lua_createtable(state, 0, 0);
        lua_pushstring(state, c"action".as_ptr().cast());
        lua_pushstring(state, action);
        lua_settable(state, -3);
        if path.is_null() {
            lua_pushstring(state, c"bufnr".as_ptr().cast());
            lua_pushnumber(state, 0.0);
        } else {
            lua_pushstring(state, c"path".as_ptr().cast());
            lua_pushstring(state, path);
        }
        lua_settable(state, -3);
        if executor::reovim_lua_pcall(state, 1, 2) != 0 {
            executor::reovim_lua_error(
                state,
                crate::os_shell::reovim_text_gettext(c"vim.secure.trust: %.*s".as_ptr().cast()),
            );
            lua_settop(state, top);
            return false;
        }
        let success = lua_toboolean(state, -2) != 0;
        let message = lua_tolstring(state, -1, ptr::null_mut());
        if !message.is_null() {
            if success {
                if let Some(parsed) =
                    TrustAction::parse_name(CStr::from_ptr(action.cast()).to_bytes())
                {
                    crate::message::smsg_fmt(
                        0,
                        parsed.success_message_fmt().as_ptr().cast(),
                        &[crate::message::FormatArg::Str(message)],
                    );
                }
            } else {
                crate::message::semsg_fmt(TRUST_ERROR, &[crate::message::FormatArg::Str(message)]);
            }
        }
        lua_settop(state, top);
        success
    }
}
/// # Safety
/// Retains Neovim's `ex_trust` C entry point contract.
#[unsafe(export_name = "ex_trust")]
pub unsafe extern "C-unwind" fn entry_ex_trust(command: *mut ExCommand) {
    // SAFETY: Caller supplies a valid `ExCommand` pointer whose `arg` is a NUL-terminated C string.
    unsafe {
        let start = (*command).arg;
        let end = crate::text::reovim_text_skiptowhite(start);
        let length = end.offset_from(start) as usize;
        let token = core::slice::from_raw_parts(start, length);
        if let Some(action) = TrustAction::parse_ex_flag(token) {
            let path = crate::text::reovim_text_skipwhite(end);
            reovim_lua_trust(
                action.as_cstr().as_ptr().cast(),
                if *path == 0 { ptr::null() } else { path },
            );
        } else {
            let mut first = Vec::with_capacity(length + 1);
            first.extend_from_slice(token);
            first.push(0);
            crate::message::semsg_fmt(
                INVALID_ARG,
                &[crate::message::FormatArg::Str(first.as_ptr())],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trust_action_parses_flags_and_names() {
        assert_eq!(TrustAction::parse_ex_flag(b""), Some(TrustAction::Allow));
        assert_eq!(
            TrustAction::parse_ex_flag(b"++deny"),
            Some(TrustAction::Deny)
        );
        assert_eq!(
            TrustAction::parse_ex_flag(b"++remove"),
            Some(TrustAction::Remove)
        );
        assert_eq!(TrustAction::parse_ex_flag(b"++unknown"), None);

        assert_eq!(TrustAction::parse_name(b"allow"), Some(TrustAction::Allow));
        assert_eq!(TrustAction::parse_name(b"deny"), Some(TrustAction::Deny));
        assert_eq!(
            TrustAction::parse_name(b"remove"),
            Some(TrustAction::Remove)
        );
        assert_eq!(TrustAction::parse_name(b"other"), None);
        assert_eq!(TrustAction::Allow.as_cstr(), c"allow");
        assert_eq!(TrustAction::Deny.as_cstr(), c"deny");
        assert_eq!(TrustAction::Remove.as_cstr(), c"remove");
    }
}
