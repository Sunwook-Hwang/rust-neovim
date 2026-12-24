//! Secure-file and trust-command Lua dispatch with exact stack restoration.
use super::*;
use crate::value::expression::evaluator::userfunc::ExCommand;
use core::ffi::CStr;

const INVALID_ARG: &core::ffi::CStr = c"E475: Invalid argument: %s";
const TRUST_ERROR: &core::ffi::CStr = c"E5570: Cannot update trust file: %s";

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
    // SAFETY: `action` (and non-null `path`) are valid NUL-terminated C strings;
    // `reovim_lua_get_global` returns the live main Lua state.
    unsafe {
        let state = executor::reovim_lua_get_global();
        let lua = LuaStack::from_raw(state);
        let top = lua.get_top();
        lua.get_field(-10002, c"vim");
        lua.get_field(-1, c"secure");
        lua.get_field(-1, c"trust");
        lua.create_table(0, 2);
        let action_cstr = CStr::from_ptr(action.cast());
        lua.push_cstr(action_cstr);
        lua.set_field(-2, c"action");
        if path.is_null() {
            lua.push_number(0.0);
            lua.set_field(-2, c"bufnr");
        } else {
            lua.push_cstr(CStr::from_ptr(path.cast()));
            lua.set_field(-2, c"path");
        }
        if executor::reovim_lua_pcall(state, 1, 2) != 0 {
            executor::reovim_lua_error(
                state,
                crate::os_shell::reovim_text_gettext(c"vim.secure.trust: %.*s".as_ptr().cast()),
            );
            lua.set_top(top);
            return false;
        }
        let success = lua.to_bool(-2);
        let message = if lua.is_string(-1) {
            lua.bytes_at(-1).as_ptr()
        } else {
            ptr::null()
        };
        if !message.is_null() {
            if success {
                if let Some(parsed) = TrustAction::parse_name(action_cstr.to_bytes()) {
                    crate::message::smsg_fmt(
                        0,
                        parsed.success_message_fmt(),
                        &[crate::message::FormatArg::from_ptr(message)],
                    );
                }
            } else {
                crate::message::semsg_fmt(
                    TRUST_ERROR,
                    &[crate::message::FormatArg::from_ptr(message)],
                );
            }
        }
        lua.set_top(top);
        success
    }
}
/// # Safety
/// Retains Neovim's `ex_trust` C entry point contract.
#[unsafe(export_name = "ex_trust")]
pub unsafe extern "C-unwind" fn entry_ex_trust(command: *mut crate::value::abi_types::Exarg) {
    let command = command.cast::<ExCommand>();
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
                &[crate::message::FormatArg::Str(
                    core::ffi::CStr::from_bytes_until_nul(&first).unwrap_or(c""),
                )],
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
