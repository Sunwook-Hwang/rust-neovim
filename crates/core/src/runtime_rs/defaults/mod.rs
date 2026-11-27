//! Native Rust replacement for `upstream/neovim/runtime/lua/vim/_core/defaults.lua`.
//!
//! All default commands, keymaps, popup menus, augroups/autocmds, terminal-response
//! parsers, and environment-probed options are defined as pure data tables and helpers,
//! wired through [`DefaultsHost`] so the module compiles and tests without C/libuv links.

pub(crate) mod autocmds;
pub(crate) mod commands;
pub(crate) mod keymaps;
pub(crate) mod menus;
pub(crate) mod options;
pub(crate) mod termresponse;

use autocmds::{
    AUGROUPS, AutocmdAction, AutocmdSpec, all_grouped_autocmds, apply_default_autocmds,
};
use commands::{USER_COMMANDS, UserCommandSpec};
use keymaps::{
    DELEGATE_KEYMAPS, KeymapSpec, STATIC_KEYMAPS, UNIMPAIRED_KEYMAPS, VISUAL_SEARCH_KEYMAPS,
    all_global_keymaps,
};
use menus::{CTX_MENU_ITEMS, POPUP_MENU_EX};
use options::{DEFAULT_OPTION_COUNT, apply_default_options};

/// Host boundary used by [`apply_defaults`] to register startup defaults.
pub(crate) trait DefaultsHost {
    fn create_user_command(&mut self, spec: &UserCommandSpec);
    fn set_keymap(&mut self, spec: &KeymapSpec);
    fn execute_menu_ex(&mut self, ex_cmd: &str);
    fn create_augroup(&mut self, name: &str);
    fn create_autocmd(&mut self, spec: &AutocmdSpec);
    fn is_executable(&self, name: &str) -> bool;
    fn set_string_option(&mut self, name: &str, value: &str);

    fn has_stdout_tty(&self) -> bool {
        false
    }

    fn tty_fast(&self) -> bool {
        true
    }

    fn vim_did_enter(&self) -> bool {
        false
    }

    /// `require('vim._core.log').check_log_file()` when defaults load after `VimEnter`.
    fn check_log_file(&mut self) {}
}

/// Summary counts of all startup defaults defined in this module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DefaultsInventory {
    pub(crate) commands: usize,
    pub(crate) keymaps: usize,
    pub(crate) keymap_mode_bindings: usize,
    pub(crate) static_keymaps: usize,
    pub(crate) visual_search_keymaps: usize,
    pub(crate) unimpaired_keymaps: usize,
    pub(crate) delegate_keymaps: usize,
    pub(crate) menus: usize,
    pub(crate) ctx_menu_items: usize,
    pub(crate) augroups: usize,
    pub(crate) options: usize,
}

/// Entry in the Lua/runtime delegation ledger for items not yet fully native.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LuaLedgerItem {
    pub(crate) kind: &'static str,
    pub(crate) name: &'static str,
    pub(crate) target: &'static str,
}

/// Registers all default commands, keymaps, popup menus, augroups/autocmds, and options.
pub(crate) fn apply_defaults<H: DefaultsHost>(host: &mut H) {
    for cmd in USER_COMMANDS {
        host.create_user_command(cmd);
    }

    for km in all_global_keymaps() {
        host.set_keymap(km);
    }

    for menu_ex in POPUP_MENU_EX {
        host.execute_menu_ex(menu_ex);
    }

    apply_default_autocmds(host);
    apply_default_options(host);
}

/// Returns the static inventory of default items matching `defaults.lua`.
pub(crate) fn default_summary() -> DefaultsInventory {
    let keymaps = VISUAL_SEARCH_KEYMAPS.len()
        + STATIC_KEYMAPS.len()
        + DELEGATE_KEYMAPS.len()
        + UNIMPAIRED_KEYMAPS.len();
    let keymap_mode_bindings = all_global_keymaps().map(|k| k.modes.len()).sum();

    DefaultsInventory {
        commands: USER_COMMANDS.len(),
        keymaps,
        keymap_mode_bindings,
        static_keymaps: STATIC_KEYMAPS.len(),
        visual_search_keymaps: VISUAL_SEARCH_KEYMAPS.len(),
        unimpaired_keymaps: UNIMPAIRED_KEYMAPS.len(),
        delegate_keymaps: DELEGATE_KEYMAPS.len(),
        menus: POPUP_MENU_EX.len(),
        ctx_menu_items: CTX_MENU_ITEMS.len(),
        augroups: AUGROUPS.len(),
        options: DEFAULT_OPTION_COUNT,
    }
}

/// Returns every default command, keymap, and autocmd that delegates to a Lua/runtime subsystem.
pub(crate) fn lua_ledger_items() -> Vec<LuaLedgerItem> {
    let mut items = Vec::new();

    for cmd in USER_COMMANDS {
        items.push(LuaLedgerItem {
            kind: "command",
            name: cmd.name,
            target: cmd.lua_target,
        });
    }

    for km in all_global_keymaps() {
        if let Some(target) = km.lua_target() {
            items.push(LuaLedgerItem {
                kind: "keymap",
                name: km.lhs,
                target,
            });
        }
    }

    if let AutocmdAction::Callback(target) = autocmds::VIMENTER_LOG_CHECK_AUTOCMD.action {
        items.push(LuaLedgerItem {
            kind: "autocmd",
            name: autocmds::VIMENTER_LOG_CHECK_AUTOCMD.event,
            target,
        });
    }

    for ac in all_grouped_autocmds() {
        if let AutocmdAction::Callback(target) = ac.action {
            items.push(LuaLedgerItem {
                kind: "autocmd",
                name: ac.event,
                target,
            });
        }
    }

    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use autocmds::{
        is_shell_exit_ok, osc_color_reply, terminal_exit_message, terminal_exit_message_for_channel,
    };
    use commands::{CommandComplete, CommandNargs};
    use keymaps::{escape_visual_search, strip_vim_error_prefix};
    use menus::{CtxMenuState, resolve_ctx_menu_ex};
    use options::{RG_GREPFORMAT, RG_GREPPRG};
    use termresponse::{
        DECRQSS_PROBE_RGB, DecrqssVerdict, OSC11_DSR_QUERY, decrqss_probe_query,
        decrqss_truecolor_verdict, format_osc_progress, is_dark_rgb, parse_color, parse_osc11,
        parse_xtgettcap_reply, xtgettcap_query,
    };

    #[derive(Default)]
    struct MockHost {
        commands: Vec<&'static str>,
        keymaps: Vec<(&'static [&'static str], &'static str, Option<&'static str>)>,
        menus: Vec<String>,
        augroups: Vec<String>,
        autocmds: Vec<(Option<&'static str>, &'static str)>,
        options: Vec<(String, String)>,
        has_rg: bool,
        stdout_tty: bool,
        ttyfast: bool,
        did_enter: bool,
    }

    impl DefaultsHost for MockHost {
        fn create_user_command(&mut self, spec: &UserCommandSpec) {
            self.commands.push(spec.name);
        }

        fn set_keymap(&mut self, spec: &KeymapSpec) {
            self.keymaps.push((spec.modes, spec.lhs, spec.rhs()));
        }

        fn execute_menu_ex(&mut self, ex_cmd: &str) {
            self.menus.push(ex_cmd.to_string());
        }

        fn create_augroup(&mut self, name: &str) {
            self.augroups.push(name.to_string());
        }

        fn create_autocmd(&mut self, spec: &AutocmdSpec) {
            self.autocmds.push((spec.group, spec.event));
        }

        fn is_executable(&self, name: &str) -> bool {
            name == "rg" && self.has_rg
        }

        fn set_string_option(&mut self, name: &str, value: &str) {
            self.options.push((name.to_string(), value.to_string()));
        }

        fn has_stdout_tty(&self) -> bool {
            self.stdout_tty
        }

        fn tty_fast(&self) -> bool {
            self.ttyfast
        }

        fn vim_did_enter(&self) -> bool {
            self.did_enter
        }
    }

    #[test]
    fn inventory_counts_match_defaults_lua() {
        let inv = default_summary();
        assert_eq!(inv.commands, 4);
        assert_eq!(inv.static_keymaps, 8);
        assert_eq!(inv.visual_search_keymaps, 2);
        assert_eq!(inv.unimpaired_keymaps, 28);
        assert_eq!(inv.delegate_keymaps, 26);
        assert_eq!(inv.keymaps, 64);
        assert_eq!(inv.keymap_mode_bindings, 71);
        assert_eq!(inv.menus, 17);
        assert_eq!(inv.ctx_menu_items, 5);
        assert_eq!(inv.augroups, 6);
        assert_eq!(inv.options, 2);
    }

    #[test]
    fn user_commands_match_upstream_flags() {
        assert_eq!(USER_COMMANDS[0].name, "Inspect");
        assert!(USER_COMMANDS[0].bang);
        assert!(!USER_COMMANDS[0].count);
        assert_eq!(USER_COMMANDS[0].nargs, CommandNargs::Zero);
        assert_eq!(USER_COMMANDS[0].complete, CommandComplete::None);

        assert_eq!(USER_COMMANDS[1].name, "InspectTree");
        assert!(!USER_COMMANDS[1].bang);
        assert!(USER_COMMANDS[1].count);
        assert_eq!(USER_COMMANDS[1].nargs, CommandNargs::Optional);

        assert_eq!(USER_COMMANDS[2].name, "EditQuery");
        assert_eq!(USER_COMMANDS[2].nargs, CommandNargs::Optional);
        assert_eq!(
            USER_COMMANDS[2].complete,
            CommandComplete::Custom("vim.treesitter.language._complete")
        );

        assert_eq!(USER_COMMANDS[3].name, "Open");
        assert_eq!(USER_COMMANDS[3].nargs, CommandNargs::One);
        assert_eq!(USER_COMMANDS[3].complete, CommandComplete::File);
    }

    #[test]
    fn static_keymaps_flags_and_rhs_are_exact() {
        assert_eq!(STATIC_KEYMAPS[0].lhs, "Y");
        assert_eq!(STATIC_KEYMAPS[0].rhs(), Some("y$"));
        assert!(STATIC_KEYMAPS[0].noremap);

        assert_eq!(STATIC_KEYMAPS[1].lhs, "<C-L>");
        assert_eq!(
            STATIC_KEYMAPS[1].rhs(),
            Some("<Cmd>nohlsearch<Bar>diffupdate<Bar>normal! <C-L><CR>")
        );

        assert_eq!(STATIC_KEYMAPS[5].lhs, "Q");
        assert!(STATIC_KEYMAPS[5].silent && STATIC_KEYMAPS[5].expr);

        assert_eq!(STATIC_KEYMAPS[6].lhs, "@");
        assert!(STATIC_KEYMAPS[6].silent && STATIC_KEYMAPS[6].expr);

        // <C-W><C-D> is explicitly `remap = true` (`noremap = false`).
        assert_eq!(STATIC_KEYMAPS[7].lhs, "<C-W><C-D>");
        assert_eq!(STATIC_KEYMAPS[7].rhs(), Some("<C-W>d"));
        assert!(!STATIC_KEYMAPS[7].noremap);
    }

    #[test]
    fn apply_defaults_registers_everything_in_order_with_tty_and_rg() {
        let mut host = MockHost {
            has_rg: true,
            stdout_tty: true,
            ttyfast: true,
            did_enter: false,
            ..Default::default()
        };
        apply_defaults(&mut host);

        assert_eq!(
            host.commands,
            vec!["Inspect", "InspectTree", "EditQuery", "Open"]
        );
        assert_eq!(host.keymaps.len(), 64);
        assert_eq!(host.keymaps[0].1, "*");
        assert_eq!(host.keymaps[1].1, "#");
        assert_eq!(host.keymaps[2].1, "Y");
        assert_eq!(host.keymaps[9].1, "<C-W><C-D>");
        assert_eq!(host.keymaps.last().unwrap().1, "]<Space>");

        assert_eq!(host.menus.len(), 17);
        assert_eq!(host.menus[0], POPUP_MENU_EX[0]);
        assert_eq!(host.menus[16], POPUP_MENU_EX[16]);

        assert_eq!(
            host.augroups,
            vec![
                "nvim.popupmenu",
                "nvim.terminal",
                "nvim.cmdwin",
                "nvim.swapfile",
                "nvim.tty",
                "nvim.progress",
            ]
        );
        // 1 popupmenu + 1 VimEnter log check + 6 terminal + 1 cmdwin + 1 swapfile + 3 tty + 1 progress = 14
        assert_eq!(host.autocmds.len(), 14);
        assert_eq!(host.autocmds[0], (Some("nvim.popupmenu"), "MenuPopup"));
        assert_eq!(host.autocmds[1], (None, "VimEnter"));
        assert_eq!(host.autocmds[13], (Some("nvim.progress"), "Progress"));

        assert_eq!(
            host.options,
            vec![
                ("grepprg".to_string(), RG_GREPPRG.to_string()),
                ("grepformat".to_string(), RG_GREPFORMAT.to_string()),
            ]
        );
    }

    #[test]
    fn apply_defaults_skips_tty_groups_and_rg_when_unavailable() {
        let mut host = MockHost {
            has_rg: false,
            stdout_tty: false,
            ttyfast: false,
            did_enter: true,
            ..Default::default()
        };
        apply_defaults(&mut host);

        assert_eq!(
            host.augroups,
            vec![
                "nvim.popupmenu",
                "nvim.terminal",
                "nvim.cmdwin",
                "nvim.swapfile"
            ]
        );
        // 1 popupmenu + 6 terminal + 1 cmdwin + 1 swapfile = 9 (no VimEnter since did_enter=true)
        assert_eq!(host.autocmds.len(), 9);
        assert!(host.options.is_empty());
    }

    #[test]
    fn lua_ledger_covers_all_delegates_and_callbacks() {
        let ledger = lua_ledger_items();
        // 4 commands + 26 delegate keymaps + 2 operatorfunc keymaps + 1 VimEnter + 11 grouped callbacks = 44
        assert_eq!(ledger.len(), 44);
        assert_eq!(ledger.iter().filter(|i| i.kind == "command").count(), 4);
        assert_eq!(ledger.iter().filter(|i| i.kind == "keymap").count(), 28);
        assert_eq!(ledger.iter().filter(|i| i.kind == "autocmd").count(), 12);
    }

    #[test]
    fn parse_color_scales_1_to_4_hex_digits() {
        assert_eq!(parse_color(""), None);
        assert_eq!(parse_color("12345"), None);
        assert_eq!(parse_color("zz"), None);
        assert_eq!(parse_color("+f"), None);

        assert!((parse_color("0").unwrap() - 0.0).abs() < 1e-12);
        assert!((parse_color("f").unwrap() - 1.0).abs() < 1e-12);
        assert!((parse_color("a").unwrap() - (10.0 / 15.0)).abs() < 1e-12);
        assert!((parse_color("aa").unwrap() - (170.0 / 255.0)).abs() < 1e-12);
        assert!((parse_color("fff").unwrap() - 1.0).abs() < 1e-12);
        assert!((parse_color("ffff").unwrap() - 1.0).abs() < 1e-12);
        assert!((parse_color("8000").unwrap() - (32768.0 / 65535.0)).abs() < 1e-12);
    }

    #[test]
    fn parse_osc11_handles_rgb_rgba_and_rejects_malformed() {
        assert_eq!(
            parse_osc11("\x1b]11;rgb:1/22/333"),
            Some(("1", "22", "333"))
        );
        assert_eq!(
            parse_osc11("\x1b]11;rgb:1234/abcd/FFFF"),
            Some(("1234", "abcd", "FFFF"))
        );
        assert_eq!(
            parse_osc11("\x1b]11;rgba:00/ff/80/ffff"),
            Some(("00", "ff", "80"))
        );
        // Malformed alpha (>4 hex digits or missing or non-hex)
        assert_eq!(parse_osc11("\x1b]11;rgba:00/ff/80/fffff"), None);
        assert_eq!(parse_osc11("\x1b]11;rgba:00/ff/80/"), None);
        assert_eq!(parse_osc11("\x1b]11;rgba:00/ff/80/zzzz"), None);
        assert_eq!(parse_osc11("\x1b]11;rgba:00/ff/80"), None);
        // Extra component or wrong prefix
        assert_eq!(parse_osc11("\x1b]11;rgb:00/ff/80/ff"), None);
        assert_eq!(parse_osc11("\x1b]10;rgb:00/ff/80"), None);
        assert_eq!(parse_osc11("\x1b]11;rgb:12345/00/00"), None);
    }

    #[test]
    fn is_dark_rgb_uses_rec601_luma_threshold() {
        assert!(is_dark_rgb(0.0, 0.0, 0.0));
        assert!(!is_dark_rgb(1.0, 1.0, 1.0));
        // Pure green has luma 0.587 >= 0.5 -> light
        assert!(!is_dark_rgb(0.0, 1.0, 0.0));
        // Pure red (0.299) and pure blue (0.114) -> dark
        assert!(is_dark_rgb(1.0, 0.0, 0.0));
        assert!(is_dark_rgb(0.0, 0.0, 1.0));
        // IEEE 754: (0.299 * 0.5) + (0.587 * 0.5) + (0.114 * 0.5) = 0.49999999999999994 < 0.5
        // matching Lua double arithmetic verbatim.
        assert!(is_dark_rgb(0.5, 0.5, 0.5));
        assert!(!is_dark_rgb(0.51, 0.51, 0.51));
        assert_eq!(OSC11_DSR_QUERY, "\x1b]11;?\x07\x1b[5n");
    }

    #[test]
    fn decrqss_verdict_matches_upstream_return_values() {
        use DecrqssVerdict::{Ignore, Mismatch, Truecolor};
        let (r, g, b) = DECRQSS_PROBE_RGB;
        let v = |resp: &str| decrqss_truecolor_verdict(resp, r, g, b);
        assert_eq!(v("\x1bP1$r48:2:1:2:3m"), Truecolor);
        assert_eq!(v("\x1bP1$r0;48:2:1:2:3m"), Truecolor);
        assert_eq!(v("\x1bP1$r48:2::1:2:3m"), Truecolor);
        assert_eq!(v("\x1bP1$r0;48:2:1:1:2:3m"), Truecolor);

        // Wrong color or bad colorspace param: Lua returns true (stop waiting).
        assert_eq!(v("\x1bP1$r48:2:1:2:4m"), Mismatch);
        assert_eq!(v("\x1bP1$r0;48:2:2:1:2:3m"), Mismatch);
        // Extra attrs, other SGR, or not DECRQSS: Lua keeps the autocmd.
        assert_eq!(v("\x1bP1$r1;48:2:1:2:3m"), Ignore);
        assert_eq!(v("\x1bP0$r48:2:1:2:3m"), Ignore);
        assert_eq!(v("\x1bP1$r38:2:1:2:3m"), Ignore);
        assert_eq!(v("\x1b[0n"), Ignore);
    }

    #[test]
    fn tty_queries_match_upstream_bytes() {
        assert_eq!(
            decrqss_probe_query(),
            "\x1b[0m\x1b[48;2;1;2;3m\x1bP$qm\x1b\\"
        );
        assert_eq!(xtgettcap_query(&["Tc", "RGB"]), "\x1bP+q5463;524742\x1b\\");
        assert_eq!(
            parse_xtgettcap_reply("\x1bP1+r524742=31\x1b\\").as_deref(),
            Some("RGB")
        );
        assert_eq!(parse_xtgettcap_reply("\x1bP0+r5463\x1b\\"), None);
        assert_eq!(parse_xtgettcap_reply("\x1bP1+r546\x1b\\"), None);
    }

    #[test]
    fn format_osc_progress_formats_running_and_cleared() {
        assert_eq!(format_osc_progress(Some(42)), "\x1b]9;4;1;42\x1b\\");
        assert_eq!(format_osc_progress(Some(0)), "\x1b]9;4;1;0\x1b\\");
        assert_eq!(format_osc_progress(None), "\x1b]9;4;0;0\x1b\\");
    }

    #[test]
    fn escape_visual_search_and_strip_vim_error_prefix() {
        assert_eq!(escape_visual_search("", true), "");
        assert_eq!(escape_visual_search("hello", true), r"\Vhello");
        assert_eq!(escape_visual_search(r"a\b/c?d", false), r"\Va\\b/c?d");
        assert_eq!(
            escape_visual_search("line1\nline2\\x", true),
            r"\Vline1\nline2\\x"
        );

        assert_eq!(
            strip_vim_error_prefix("Vim:E553: No more items"),
            "E553: No more items"
        );
        assert_eq!(strip_vim_error_prefix("plain error"), "plain error");
    }

    #[test]
    fn terminal_helpers_match_defaults_lua() {
        assert_eq!(terminal_exit_message(0), "[Process exited 0]");
        assert_eq!(terminal_exit_message(127), "[Process exited 127]");
        assert_eq!(terminal_exit_message_for_channel(0, 0), "[Terminal closed]");
        assert_eq!(
            terminal_exit_message_for_channel(3, 1),
            "[Process exited 1]"
        );

        assert_eq!(osc_color_reply(10, true), "\x1b]10;rgb:ffff/ffff/ffff");
        assert_eq!(osc_color_reply(10, false), "\x1b]10;rgb:0000/0000/0000");
        assert_eq!(osc_color_reply(11, true), "\x1b]11;rgb:0000/0000/0000");
        assert_eq!(osc_color_reply(11, false), "\x1b]11;rgb:ffff/ffff/ffff");
        assert_eq!(osc_color_reply(12, true), "");

        assert!(is_shell_exit_ok(0, &["/bin/zsh"], "/bin/zsh"));
        assert!(!is_shell_exit_ok(1, &["/bin/zsh"], "/bin/zsh"));
        assert!(!is_shell_exit_ok(0, &["/bin/zsh", "-c", "ls"], "/bin/zsh"));
    }

    #[test]
    fn ctx_menu_resolution_matches_priority_rules() {
        let cmds = resolve_ctx_menu_ex(CtxMenuState {
            has_http_url: true,
            has_lsp_client: true,
            has_line_diagnostic: true,
            has_buf_diagnostic: false,
        });
        assert!(cmds.contains(&r"amenu enable PopUp.Open\ in\ web\ browser"));
        // HTTP URL takes precedence over LSP Go to definition (`elseif` in defaults.lua).
        assert!(!cmds.contains(&r"anoremenu enable PopUp.Go\ to\ definition"));
        assert!(cmds.contains(&r"anoremenu enable PopUp.Show\ Diagnostics"));
        assert!(cmds.contains(&r"anoremenu enable PopUp.Show\ All\ Diagnostics"));
        assert!(cmds.contains(&r"anoremenu enable PopUp.Configure\ Diagnostics"));

        let lsp_only = resolve_ctx_menu_ex(CtxMenuState {
            has_http_url: false,
            has_lsp_client: true,
            has_line_diagnostic: false,
            has_buf_diagnostic: true,
        });
        assert!(lsp_only.contains(&r"anoremenu enable PopUp.Go\ to\ definition"));
        assert!(!lsp_only.contains(&r"anoremenu enable PopUp.Show\ Diagnostics"));
        assert!(lsp_only.contains(&r"anoremenu enable PopUp.Show\ All\ Diagnostics"));
    }
}
