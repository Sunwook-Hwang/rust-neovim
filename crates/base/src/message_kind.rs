//! The kinds that the editor itself gives to its messages.
use core::ffi::CStr;

macro_rules! message_kinds {
    ($($(#[$doc:meta])* $kind:ident = $name:literal,)*) => {
        /// The kind of a message as `ext_messages` UIs and the message history name it.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #[repr(u8)]
        pub enum MessageKind {
            $($(#[$doc])* $kind,)*
        }
        impl MessageKind {
            /// Every kind, in the order of the discriminants.
            pub const ALL: &'static [Self] = &[$(Self::$kind,)*];

            /// The name that a UI receives.
            #[inline]
            pub const fn name(self) -> &'static CStr {
                match self {
                    $(Self::$kind => $name,)*
                }
            }
        }
    };
}
message_kinds! {
    Completion = c"completion",
    Confirm = c"confirm",
    Echo = c"echo",
    Echoerr = c"echoerr",
    Echomsg = c"echomsg",
    Emsg = c"emsg",
    ListCmd = c"list_cmd",
    LuaError = c"lua_error",
    LuaPrint = c"lua_print",
    Quickfix = c"quickfix",
    RpcError = c"rpc_error",
    SearchCmd = c"search_cmd",
    SearchCount = c"search_count",
    ShellCmd = c"shell_cmd",
    ShellErr = c"shell_err",
    ShellOut = c"shell_out",
    ShellRet = c"shell_ret",
    /// The trigger of the messages of a command that the user typed.
    TypedCmd = c"typed_cmd",
    Undo = c"undo",
    /// Messages that 'verbose' and `:verbose` cause.
    Verbose = c"verbose",
    Wildlist = c"wildlist",
    Wmsg = c"wmsg",
}

#[cfg(test)]
mod tests {
    use super::MessageKind;

    #[test]
    fn the_discriminant_of_a_kind_is_its_place_in_all() {
        for (place, kind) in MessageKind::ALL.iter().enumerate() {
            assert_eq!(*kind as usize, place);
        }
        assert_eq!(MessageKind::ListCmd.name(), c"list_cmd");
    }
}
