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

/// Parse `:trust` command arguments into a typed action and optional path,
/// or return the unrecognized leading flag token.
fn parse_ex_trust_args(arg: &CStr) -> Result<(TrustAction, Option<&CStr>), &[u8]> {
    let bytes = arg.to_bytes();
    let token_end = bytes
        .iter()
        .position(|&b| matches!(b, b' ' | b'\t'))
        .unwrap_or(bytes.len());
    let token = &bytes[..token_end];
    let action = TrustAction::parse_ex_flag(token).ok_or(token)?;
    let path_offset = bytes[token_end..]
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t'))
        .map_or(bytes.len(), |offset| token_end + offset);
    let path = (path_offset < bytes.len()).then(|| {
        CStr::from_bytes_with_nul(&arg.to_bytes_with_nul()[path_offset..])
            .expect("suffix of CStr retains trailing NUL")
    });
    Ok((action, path))
}

fn lua_trust(action: TrustAction, path: Option<&CStr>) -> bool {
    // SAFETY: `:trust` runs on the main thread after Lua initialization, so
    // `reovim_lua_get_global` returns the live main `lua_State*`.
    let (lua, top, failed) = unsafe {
        let state = executor::reovim_lua_get_global();
        let lua = LuaStack::from_raw(state);
        let top = lua.get_top();
        lua.get_field(-10002, c"vim");
        lua.get_field(-1, c"secure");
        lua.get_field(-1, c"trust");
        lua.create_table(0, 2);
        lua.push_cstr(action.as_cstr());
        lua.set_field(-2, c"action");
        match path {
            Some(path) => {
                lua.push_cstr(path);
                lua.set_field(-2, c"path");
            }
            None => {
                lua.push_number(0.0);
                lua.set_field(-2, c"bufnr");
            }
        }
        let failed = executor::reovim_lua_pcall(state, 1, 2) != 0;
        if failed {
            executor::reovim_lua_error(
                state,
                crate::os_shell::reovim_text_gettext(c"vim.secure.trust: %.*s".as_ptr().cast()),
            );
        }
        (lua, top, failed)
    };
    if failed {
        lua.set_top(top);
        return false;
    }
    let success = lua.to_bool(-2);
    if lua.is_string(-1) {
        let message = lua.bytes_at(-1);
        if success {
            crate::message::smsg_fmt(
                0,
                action.success_message_fmt(),
                &[crate::message::FormatArg::Bytes(message)],
            );
        } else {
            crate::message::semsg_fmt(TRUST_ERROR, &[crate::message::FormatArg::Bytes(message)]);
        }
    }
    lua.set_top(top);
    success
}

/// # Safety
/// Retains Neovim's `ex_trust` C entry point contract.
#[unsafe(export_name = "ex_trust")]
pub unsafe extern "C-unwind" fn entry_ex_trust(command: *mut crate::value::abi_types::Exarg) {
    let command = command.cast::<ExCommand>();
    // SAFETY: Caller supplies a valid `ExCommand` pointer whose `arg` is a NUL-terminated C string.
    let arg = unsafe { CStr::from_ptr((*command).arg.cast()) };
    match parse_ex_trust_args(arg) {
        Ok((action, path)) => {
            lua_trust(action, path);
        }
        Err(token) => {
            crate::message::semsg_fmt(INVALID_ARG, &[crate::message::FormatArg::Bytes(token)]);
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

    #[test]
    fn parse_ex_trust_args_handles_flags_paths_and_errors() {
        assert_eq!(parse_ex_trust_args(c""), Ok((TrustAction::Allow, None)));
        assert_eq!(
            parse_ex_trust_args(c" \t /tmp/a.vim"),
            Ok((TrustAction::Allow, Some(c"/tmp/a.vim")))
        );
        assert_eq!(
            parse_ex_trust_args(c"++deny\t/tmp/b.lua"),
            Ok((TrustAction::Deny, Some(c"/tmp/b.lua")))
        );
        assert_eq!(
            parse_ex_trust_args(c"++remove  \t"),
            Ok((TrustAction::Remove, None))
        );
        assert_eq!(
            parse_ex_trust_args(c"++bad /tmp/c.vim"),
            Err(b"++bad".as_slice())
        );
    }
}
