//! Default user commands from `runtime/lua/vim/_core/defaults.lua` (L4-43).

/// Argument count specification for a user command (`:help :command-nargs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommandNargs {
    /// No arguments (`nargs = 0`, default).
    Zero,
    /// Zero or one argument (`nargs = '?'`).
    Optional,
    /// Exactly one argument (`nargs = 1`).
    One,
}

/// Completion strategy for a user command (`:help :command-complete`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommandComplete {
    None,
    File,
    Custom(&'static str),
}

/// Static specification of a default user command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UserCommandSpec {
    pub(crate) name: &'static str,
    pub(crate) bang: bool,
    pub(crate) count: bool,
    pub(crate) nargs: CommandNargs,
    pub(crate) complete: CommandComplete,
    pub(crate) desc: &'static str,
    pub(crate) lua_target: &'static str,
}

/// The 4 default user commands registered at startup.
pub(crate) const USER_COMMANDS: &[UserCommandSpec] = &[
    UserCommandSpec {
        name: "Inspect",
        bang: true,
        count: false,
        nargs: CommandNargs::Zero,
        complete: CommandComplete::None,
        desc: "Inspect highlights and extmarks at the cursor",
        lua_target: "vim.inspect_pos / vim.show_pos",
    },
    UserCommandSpec {
        name: "InspectTree",
        bang: false,
        count: true,
        nargs: CommandNargs::Optional,
        complete: CommandComplete::None,
        desc: "Inspect treesitter language tree for buffer",
        lua_target: "vim.treesitter.inspect_tree",
    },
    UserCommandSpec {
        name: "EditQuery",
        bang: false,
        count: false,
        nargs: CommandNargs::Optional,
        complete: CommandComplete::Custom("vim.treesitter.language._complete"),
        desc: "Edit treesitter query",
        lua_target: "vim.treesitter.query.edit",
    },
    UserCommandSpec {
        name: "Open",
        bang: false,
        count: false,
        nargs: CommandNargs::One,
        complete: CommandComplete::File,
        desc: "Open file with system default handler. See :help vim.ui.open()",
        lua_target: "vim.ui.open",
    },
];
