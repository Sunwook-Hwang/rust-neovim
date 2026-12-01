//! Built-in Neovim runtime plugins implemented in pure Rust.
//!
//! Replaces `upstream/neovim/runtime/plugin/*.lua` (`editorconfig`, `man`, `net`,
//! `osc52`, `shada`, `spellfile`) and tracks the 13 runtime `.vim` files that
//! invoke Lua hooks (`v:lua` / `luaeval`).

#![allow(dead_code)]

pub(crate) mod comment;
pub(crate) mod editorconfig;
pub(crate) mod man;
pub(crate) mod matchparen;
pub(crate) mod net;
pub(crate) mod osc52;
pub(crate) mod shada;
pub(crate) mod snippet;
#[cfg(feature = "steel")]
pub(crate) mod snippet_session;
pub(crate) mod spellfile;
#[cfg(feature = "steel")]
pub(crate) mod steel;
pub(crate) mod ui_open;
pub(crate) mod version;

/// Dynamically typed value exchanged with the editor host for variables and options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HostValue {
    Bool(bool),
    Int(i64),
    Str(String),
    Null,
}

impl HostValue {
    pub(crate) fn is_truthy(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            Self::Int(n) => *n != 0,
            Self::Str(s) => !s.is_empty(),
            Self::Null => false,
        }
    }

    pub(crate) fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub(crate) fn as_int(&self) -> Option<i64> {
        match self {
            Self::Int(n) => Some(*n),
            _ => None,
        }
    }

    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }
}

/// Severity level for host notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

/// Specification for registering an autocommand on a [`PluginHost`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AutocmdSpec {
    pub group: String,
    pub events: Vec<String>,
    pub patterns: Vec<String>,
    pub buffer: Option<i64>,
    pub nested: bool,
    pub once: bool,
    pub desc: Option<String>,
    pub callback_id: String,
}

/// Specification for registering a user command on a [`PluginHost`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UserCommandSpec {
    pub name: String,
    pub bang: bool,
    pub bar: bool,
    pub range: bool,
    pub addr: Option<String>,
    pub nargs: String,
    pub complete_id: Option<String>,
    pub callback_id: String,
}

/// Result of running an external command through [`PluginHost::exec_command`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CommandOutput {
    pub code: i32,
    pub signal: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Minimal UI metadata needed by built-in plugins (such as OSC 52 detection).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UiInfo {
    pub stdout_tty: bool,
}

/// Host abstraction used by built-in runtime plugins to interact with the editor.
pub(crate) trait PluginHost {
    fn create_augroup(&mut self, name: &str, clear: bool) -> u32;
    fn create_autocmd(&mut self, spec: AutocmdSpec) -> u32;
    fn clear_autocmds(&mut self, group: &str, event: Option<&str>, buffer: Option<i64>);
    fn create_user_command(&mut self, spec: UserCommandSpec);

    fn get_global_var(&self, name: &str) -> Option<HostValue>;
    fn set_global_var(&mut self, name: &str, value: HostValue);
    fn get_buf_var(&self, buf: i64, name: &str) -> Option<HostValue>;
    fn set_buf_var(&mut self, buf: i64, name: &str, value: HostValue);

    fn get_buf_option(&self, buf: i64, name: &str) -> Option<HostValue>;
    fn set_buf_option(&mut self, buf: i64, name: &str, value: HostValue);
    fn get_win_option(&self, win: i64, name: &str) -> Option<HostValue>;
    fn set_win_option(&mut self, win: i64, name: &str, value: HostValue);
    fn get_global_option(&self, name: &str) -> Option<HostValue>;
    fn set_global_option(&mut self, name: &str, value: HostValue);

    fn ui_send(&mut self, data: &str);
    fn list_uis(&self) -> Vec<UiInfo>;

    fn exec_command(
        &mut self,
        program: &str,
        args: &[String],
        env: &[(&str, &str)],
        timeout_ms: Option<u64>,
    ) -> Result<CommandOutput, String>;

    fn stdpath(&self, what: &str) -> String;
    fn runtimepath(&self) -> Vec<String>;
    fn notify(&mut self, level: LogLevel, msg: &str);
    fn executable(&self, name: &str) -> bool;
}

/// Registers all 6 built-in runtime plugins in alphabetical order, respecting
/// each plugin's `g:loaded_*` guard (`loaded_man`, `loaded_nvim_net_plugin`,
/// `loaded_shada_plugin`, `loaded_spellfile_plugin`).
pub(crate) fn register_builtin_plugins<H: PluginHost>(host: &mut H) {
    editorconfig::register(host);
    man::register(host);
    net::register(host);
    osc52::register(host);
    shada::register(host);
    spellfile::register(host);
}

/// Migration status for a runtime `.vim` script that invokes `v:lua` or `luaeval`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HookMigrationStatus {
    /// Rust replacement is implemented in `runtime_rs::plugins`.
    ReplacedByRust,
    /// Scheduled for a sibling `runtime_rs` subsystem replacement.
    PendingRustReplacement,
    /// Retained on the Lua-ledger (optional dist pack or interactive runtime).
    DeferredLuaLedger,
}

/// Registry entry for a runtime `.vim` file calling `v:lua` or `luaeval`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RuntimeVimLuaHook {
    pub runtime_path: &'static str,
    pub lua_hook: &'static str,
    pub target: &'static str,
    pub status: HookMigrationStatus,
}

/// Inventory of the 13 runtime `.vim` files that call `v:lua` / `luaeval` and
/// their Rust replacement target or Lua-ledger status.
pub(crate) const RUNTIME_VIM_LUA_HOOKS: [RuntimeVimLuaHook; 13] = [
    RuntimeVimLuaHook {
        runtime_path: "ftplugin/man.vim",
        lua_hook: "v:lua.require'man'.show_toc / goto_tag",
        target: "runtime_rs::plugins::man::{toc_entries, parse_ref, parse_path}",
        status: HookMigrationStatus::ReplacedByRust,
    },
    RuntimeVimLuaHook {
        runtime_path: "syntax/editorconfig.vim",
        lua_hook: "luaeval(\"vim.tbl_keys(require('editorconfig').properties)\")",
        target: "runtime_rs::plugins::editorconfig::property_names",
        status: HookMigrationStatus::ReplacedByRust,
    },
    RuntimeVimLuaHook {
        runtime_path: "autoload/provider/clipboard.vim",
        lua_hook: "v:lua.require'vim.ui.clipboard.osc52'",
        target: "runtime_rs::plugins::osc52",
        status: HookMigrationStatus::ReplacedByRust,
    },
    RuntimeVimLuaHook {
        runtime_path: "autoload/provider/node.vim",
        lua_hook: "luaeval('vim.system(...)') / provider probe",
        target: "runtime_rs::process",
        status: HookMigrationStatus::PendingRustReplacement,
    },
    RuntimeVimLuaHook {
        runtime_path: "autoload/provider/python3.vim",
        lua_hook: "luaeval('vim.system(...)') / provider probe",
        target: "runtime_rs::process",
        status: HookMigrationStatus::PendingRustReplacement,
    },
    RuntimeVimLuaHook {
        runtime_path: "autoload/provider/ruby.vim",
        lua_hook: "luaeval('vim.system(...)') / provider probe",
        target: "runtime_rs::process",
        status: HookMigrationStatus::PendingRustReplacement,
    },
    RuntimeVimLuaHook {
        runtime_path: "autoload/provider/perl.vim",
        lua_hook: "luaeval('vim.system(...)') / provider probe",
        target: "runtime_rs::process",
        status: HookMigrationStatus::PendingRustReplacement,
    },
    RuntimeVimLuaHook {
        runtime_path: "plugin/matchparen.vim",
        lua_hook: "v:lua.vim.treesitter / extmark highlight",
        target: "runtime_rs::plugins::matchparen",
        status: HookMigrationStatus::ReplacedByRust,
    },
    RuntimeVimLuaHook {
        runtime_path: "pack/dist/opt/matchit/autoload/matchit.vim",
        lua_hook: "luaeval (optional dist pack)",
        target: "lua-ledger:pack/dist/opt/matchit",
        status: HookMigrationStatus::DeferredLuaLedger,
    },
    RuntimeVimLuaHook {
        runtime_path: "autoload/tutor.vim",
        lua_hook: "v:lua.require'vim.tutor'",
        target: "lua-ledger:autoload/tutor.vim",
        status: HookMigrationStatus::DeferredLuaLedger,
    },
    RuntimeVimLuaHook {
        runtime_path: "pack/dist/opt/netrw/autoload/netrw/os.vim",
        lua_hook: "v:lua.vim.ui.open / vim.uv",
        target: "lua-ledger:pack/dist/opt/netrw",
        status: HookMigrationStatus::DeferredLuaLedger,
    },
    RuntimeVimLuaHook {
        runtime_path: "pack/dist/opt/netrw/autoload/netrw/msg.vim",
        lua_hook: "v:lua.vim.notify",
        target: "lua-ledger:pack/dist/opt/netrw",
        status: HookMigrationStatus::DeferredLuaLedger,
    },
    RuntimeVimLuaHook {
        runtime_path: "pack/dist/opt/termdebug/plugin/termdebug.vim",
        lua_hook: "v:lua.vim.fn / job hooks (optional dist pack)",
        target: "lua-ledger:pack/dist/opt/termdebug",
        status: HookMigrationStatus::DeferredLuaLedger,
    },
];

#[cfg(test)]
pub(crate) mod test_support {
    use std::collections::{BTreeMap, HashSet};

    use super::*;

    #[derive(Default)]
    pub(crate) struct MockPluginEnv {
        next_id: u32,
        pub augroups: Vec<(String, bool)>,
        pub autocmds: Vec<AutocmdSpec>,
        pub commands: Vec<UserCommandSpec>,
        pub global_vars: BTreeMap<String, HostValue>,
        pub buf_vars: BTreeMap<(i64, String), HostValue>,
        pub buf_options: BTreeMap<(i64, String), HostValue>,
        pub win_options: BTreeMap<(i64, String), HostValue>,
        pub global_options: BTreeMap<String, HostValue>,
        pub ui_sent: Vec<String>,
        pub uis: Vec<UiInfo>,
        pub notifications: Vec<(LogLevel, String)>,
        pub executables: HashSet<String>,
        pub stdpaths: BTreeMap<String, String>,
        pub rtp: Vec<String>,
    }

    impl PluginHost for MockPluginEnv {
        fn create_augroup(&mut self, name: &str, clear: bool) -> u32 {
            self.next_id += 1;
            self.augroups.push((name.to_string(), clear));
            self.next_id
        }

        fn create_autocmd(&mut self, spec: AutocmdSpec) -> u32 {
            self.next_id += 1;
            self.autocmds.push(spec);
            self.next_id
        }

        fn clear_autocmds(&mut self, group: &str, event: Option<&str>, buffer: Option<i64>) {
            self.autocmds.retain(|ac| {
                let group_match = ac.group == group;
                let event_match = event.is_none_or(|ev| ac.events.iter().any(|e| e == ev));
                let buf_match = buffer.is_none_or(|b| ac.buffer == Some(b));
                !(group_match && event_match && buf_match)
            });
        }

        fn create_user_command(&mut self, spec: UserCommandSpec) {
            self.commands.push(spec);
        }

        fn get_global_var(&self, name: &str) -> Option<HostValue> {
            self.global_vars.get(name).cloned()
        }

        fn set_global_var(&mut self, name: &str, value: HostValue) {
            self.global_vars.insert(name.to_string(), value);
        }

        fn get_buf_var(&self, buf: i64, name: &str) -> Option<HostValue> {
            self.buf_vars.get(&(buf, name.to_string())).cloned()
        }

        fn set_buf_var(&mut self, buf: i64, name: &str, value: HostValue) {
            self.buf_vars.insert((buf, name.to_string()), value);
        }

        fn get_buf_option(&self, buf: i64, name: &str) -> Option<HostValue> {
            self.buf_options.get(&(buf, name.to_string())).cloned()
        }

        fn set_buf_option(&mut self, buf: i64, name: &str, value: HostValue) {
            self.buf_options.insert((buf, name.to_string()), value);
        }

        fn get_win_option(&self, win: i64, name: &str) -> Option<HostValue> {
            self.win_options.get(&(win, name.to_string())).cloned()
        }

        fn set_win_option(&mut self, win: i64, name: &str, value: HostValue) {
            self.win_options.insert((win, name.to_string()), value);
        }

        fn get_global_option(&self, name: &str) -> Option<HostValue> {
            self.global_options.get(name).cloned()
        }

        fn set_global_option(&mut self, name: &str, value: HostValue) {
            self.global_options.insert(name.to_string(), value);
        }

        fn ui_send(&mut self, data: &str) {
            self.ui_sent.push(data.to_string());
        }

        fn list_uis(&self) -> Vec<UiInfo> {
            self.uis.clone()
        }

        fn exec_command(
            &mut self,
            program: &str,
            _args: &[String],
            _env: &[(&str, &str)],
            _timeout_ms: Option<u64>,
        ) -> Result<CommandOutput, String> {
            Err(format!("mock exec_command not configured for {program}"))
        }

        fn stdpath(&self, what: &str) -> String {
            self.stdpaths.get(what).cloned().unwrap_or_default()
        }

        fn runtimepath(&self) -> Vec<String> {
            self.rtp.clone()
        }

        fn notify(&mut self, level: LogLevel, msg: &str) {
            self.notifications.push((level, msg.to_string()));
        }

        fn executable(&self, name: &str) -> bool {
            self.executables.contains(name)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::MockPluginEnv;
    use super::*;

    #[test]
    fn register_builtin_plugins_registers_all_six_in_alphabetical_order() {
        let mut host = MockPluginEnv::default();
        register_builtin_plugins(&mut host);

        let augroup_names: Vec<&str> = host.augroups.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            augroup_names,
            vec![
                "nvim.editorconfig",
                "nvim.man",
                "nvim.net.remotefile",
                "nvim.osc52",
                "nvim.shada",
                "nvim.spellfile",
            ]
        );
        assert_eq!(host.commands.len(), 1);
        assert_eq!(host.commands[0].name, "Man");
        assert_eq!(
            host.get_global_var("loaded_man"),
            Some(HostValue::Bool(true))
        );
        assert_eq!(
            host.get_global_var("loaded_nvim_net_plugin"),
            Some(HostValue::Bool(true))
        );
        assert_eq!(
            host.get_global_var("loaded_shada_plugin"),
            Some(HostValue::Int(1))
        );
        assert_eq!(
            host.get_global_var("loaded_spellfile_plugin"),
            Some(HostValue::Bool(true))
        );
    }

    #[test]
    fn register_builtin_plugins_respects_loaded_guards() {
        let mut host = MockPluginEnv::default();
        host.set_global_var("loaded_man", HostValue::Bool(true));
        host.set_global_var("loaded_nvim_net_plugin", HostValue::Bool(true));
        host.set_global_var("loaded_shada_plugin", HostValue::Int(1));
        host.set_global_var("loaded_spellfile_plugin", HostValue::Bool(true));

        register_builtin_plugins(&mut host);

        let augroup_names: Vec<&str> = host.augroups.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(augroup_names, vec!["nvim.editorconfig", "nvim.osc52"]);
        assert!(host.commands.is_empty());
    }

    #[test]
    fn runtime_vim_lua_hooks_has_all_13_entries() {
        assert_eq!(RUNTIME_VIM_LUA_HOOKS.len(), 13);
        let paths: Vec<&str> = RUNTIME_VIM_LUA_HOOKS
            .iter()
            .map(|h| h.runtime_path)
            .collect();
        for expected in [
            "ftplugin/man.vim",
            "syntax/editorconfig.vim",
            "autoload/provider/clipboard.vim",
            "autoload/provider/node.vim",
            "autoload/provider/python3.vim",
            "autoload/provider/ruby.vim",
            "autoload/provider/perl.vim",
            "plugin/matchparen.vim",
            "pack/dist/opt/matchit/autoload/matchit.vim",
            "autoload/tutor.vim",
            "pack/dist/opt/netrw/autoload/netrw/os.vim",
            "pack/dist/opt/netrw/autoload/netrw/msg.vim",
            "pack/dist/opt/termdebug/plugin/termdebug.vim",
        ] {
            assert!(paths.contains(&expected), "missing hook for {expected}");
        }
    }
}
