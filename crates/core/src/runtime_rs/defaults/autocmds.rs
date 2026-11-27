//! Default augroups, autocmds, and terminal/OSC helpers from
//! `runtime/lua/vim/_core/defaults.lua` (L542-1107).

use super::DefaultsHost;

/// Action executed by a default autocommand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AutocmdAction {
    /// Static Vimscript Ex command string.
    Command(&'static str),
    /// Runtime/Lua callback identified by a stable ledger tag.
    Callback(&'static str),
}

/// Static specification of a default autocommand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AutocmdSpec {
    pub(crate) event: &'static str,
    pub(crate) pattern: Option<&'static str>,
    pub(crate) group: Option<&'static str>,
    pub(crate) desc: Option<&'static str>,
    pub(crate) nested: bool,
    pub(crate) once: bool,
    pub(crate) action: AutocmdAction,
}

/// The 6 default augroups defined by `defaults.lua`.
pub(crate) const AUGROUPS: &[&str] = &[
    "nvim.popupmenu",
    "nvim.terminal",
    "nvim.cmdwin",
    "nvim.swapfile",
    "nvim.tty",
    "nvim.progress",
];

/// Startup log-file accessibility check autocmd (`defaults.lua` L560-565).
pub(crate) const VIMENTER_LOG_CHECK_AUTOCMD: AutocmdSpec = AutocmdSpec {
    event: "VimEnter",
    pattern: None,
    group: None,
    desc: None,
    nested: false,
    once: true,
    action: AutocmdAction::Callback("vim._core.log.check_log_file"),
};

/// Popup-menu context autocmd (`nvim.popupmenu`, `defaults.lua` L542-551).
pub(crate) const POPUPMENU_AUTOCMDS: &[AutocmdSpec] = &[AutocmdSpec {
    event: "MenuPopup",
    pattern: Some("*"),
    group: Some("nvim.popupmenu"),
    desc: Some("Mouse popup menu"),
    nested: false,
    once: false,
    action: AutocmdAction::Callback("defaults.enable_ctx_menu"),
}];

/// Terminal buffer lifecycle autocmds (`nvim.terminal`, `defaults.lua` L568-760).
pub(crate) const TERMINAL_AUTOCMDS: &[AutocmdSpec] = &[
    AutocmdSpec {
        event: "BufReadCmd",
        pattern: Some("term://*"),
        group: Some("nvim.terminal"),
        desc: Some("Treat term:// buffers as terminal buffers"),
        nested: true,
        once: false,
        action: AutocmdAction::Command(
            r#"if !exists('b:term_title')|call jobstart(matchstr(expand("<amatch>"), '\c\mterm://\%(.\{-}//\%(\d\+:\)\?\)\?\zs.*'), {'term': v:true, 'cwd': expand(get(matchlist(expand("<amatch>"), '\c\mterm://\(.\{-}\)//'), 1, ''))})"#,
        ),
    },
    AutocmdSpec {
        event: "TermClose",
        pattern: None,
        group: Some("nvim.terminal"),
        desc: Some(
            "Automatically close terminal buffers when started with no arguments and exiting without an error",
        ),
        nested: true,
        once: false,
        action: AutocmdAction::Callback("defaults.terminal_autoclose"),
    },
    AutocmdSpec {
        event: "TermClose",
        pattern: None,
        group: Some("nvim.terminal"),
        desc: Some(r#"Displays the "[Process exited]" virtual text"#),
        nested: true,
        once: false,
        action: AutocmdAction::Callback("defaults.terminal_exitmsg"),
    },
    AutocmdSpec {
        event: "TermRequest",
        pattern: None,
        group: Some("nvim.terminal"),
        desc: Some("Handles OSC foreground/background color requests"),
        nested: false,
        once: false,
        action: AutocmdAction::Callback("defaults.terminal_osc_color"),
    },
    AutocmdSpec {
        event: "TermRequest",
        pattern: None,
        group: Some("nvim.terminal"),
        desc: Some("Mark shell prompts indicated by OSC 133 sequences for navigation"),
        nested: false,
        once: false,
        action: AutocmdAction::Callback("defaults.terminal_osc133_prompt"),
    },
    AutocmdSpec {
        event: "TermOpen",
        pattern: None,
        group: Some("nvim.terminal"),
        desc: Some("Default settings for :terminal buffers"),
        nested: false,
        once: false,
        action: AutocmdAction::Callback("defaults.terminal_open"),
    },
];

/// Command-window syntax sync autocmd (`nvim.cmdwin`, `defaults.lua` L762-767).
pub(crate) const CMDWIN_AUTOCMDS: &[AutocmdSpec] = &[AutocmdSpec {
    event: "CmdwinEnter",
    pattern: Some("[:>]"),
    group: Some("nvim.cmdwin"),
    desc: Some("Limit syntax sync to maxlines=1 in the command window"),
    nested: false,
    once: false,
    action: AutocmdAction::Command("syntax sync minlines=1 maxlines=1"),
}];

/// Swapfile prompt skip autocmd (`nvim.swapfile`, `defaults.lua` L769-788).
pub(crate) const SWAPFILE_AUTOCMDS: &[AutocmdSpec] = &[AutocmdSpec {
    event: "SwapExists",
    pattern: Some("*"),
    group: Some("nvim.swapfile"),
    desc: Some("Skip the swapfile prompt when the swapfile is owned by a running Nvim process"),
    nested: false,
    once: false,
    action: AutocmdAction::Callback("defaults.swapfile_exists"),
}];

/// Action of the truecolor ('termguicolors') detection entry in [`TTY_AUTOCMDS`].
pub(crate) const TTY_TRUECOLOR_ACTION: AutocmdAction =
    AutocmdAction::Callback("defaults.tty_decrqss_truecolor");

/// TTY capability detection autocmds (`nvim.tty`, `defaults.lua` L799-1091).
pub(crate) const TTY_AUTOCMDS: &[AutocmdSpec] = &[
    AutocmdSpec {
        event: "TermResponse",
        pattern: None,
        group: Some("nvim.tty"),
        desc: Some(
            "Update the value of 'background' automatically based on the terminal emulator's background color",
        ),
        nested: true,
        once: false,
        action: AutocmdAction::Callback("defaults.tty_osc11_background"),
    },
    AutocmdSpec {
        event: "VimEnter",
        pattern: None,
        group: Some("nvim.tty"),
        desc: None,
        nested: true,
        once: true,
        action: AutocmdAction::Callback("defaults.tty_osc11_cleanup"),
    },
    AutocmdSpec {
        event: "TermResponse",
        pattern: None,
        group: Some("nvim.tty"),
        desc: None,
        nested: true,
        once: false,
        action: TTY_TRUECOLOR_ACTION,
    },
];

/// Native terminal progress bar autocmd (`nvim.progress`, `defaults.lua` L1093-1106).
pub(crate) const PROGRESS_AUTOCMDS: &[AutocmdSpec] = &[AutocmdSpec {
    event: "Progress",
    pattern: None,
    group: Some("nvim.progress"),
    desc: Some("Display native progress bars"),
    nested: false,
    once: false,
    action: AutocmdAction::Callback("defaults.progress_osc9_4"),
}];

/// Registers default augroups and autocmds on `host`.
pub(crate) fn apply_default_autocmds<H: DefaultsHost>(host: &mut H) {
    host.create_augroup("nvim.popupmenu");
    for spec in POPUPMENU_AUTOCMDS {
        host.create_autocmd(spec);
    }

    if host.vim_did_enter() {
        host.check_log_file();
    } else {
        host.create_autocmd(&VIMENTER_LOG_CHECK_AUTOCMD);
    }

    host.create_augroup("nvim.terminal");
    for spec in TERMINAL_AUTOCMDS {
        host.create_autocmd(spec);
    }

    host.create_augroup("nvim.cmdwin");
    for spec in CMDWIN_AUTOCMDS {
        host.create_autocmd(spec);
    }

    host.create_augroup("nvim.swapfile");
    for spec in SWAPFILE_AUTOCMDS {
        host.create_autocmd(spec);
    }

    if host.has_stdout_tty() {
        host.create_augroup("nvim.tty");
        let tty_fast = host.tty_fast();
        for spec in TTY_AUTOCMDS {
            // Only the OSC 11 pair is gated on 'ttyfast'; the truecolor probe also covers
            // `tty.rgb` / $COLORTERM and checks 'ttyfast' itself (`defaults.lua` L1000-1010).
            if tty_fast || spec.action == TTY_TRUECOLOR_ACTION {
                host.create_autocmd(spec);
            }
        }

        host.create_augroup("nvim.progress");
        for spec in PROGRESS_AUTOCMDS {
            host.create_autocmd(spec);
        }
    }
}

/// Formats the terminal exit virtual-text message for a job exit status (`defaults.lua` L622).
pub(crate) fn terminal_exit_message(status: i32) -> String {
    format!("[Process exited {status}]")
}

/// Formats the terminal exit virtual-text message taking `nvim_open_term` (`channel == 0`)
/// into account (`defaults.lua` L621-622).
pub(crate) fn terminal_exit_message_for_channel(channel: u64, status: i32) -> String {
    if channel == 0 {
        "[Terminal closed]".to_string()
    } else {
        terminal_exit_message(status)
    }
}

/// Returns the OSC 10 (foreground) or OSC 11 (background) color reply body (without terminator)
/// for the given `'background'` polarity (`defaults.lua` L649-669).
///
/// Returns `""` for unsupported OSC numbers.
pub(crate) fn osc_color_reply(osc: u8, dark: bool) -> &'static str {
    match (osc, dark) {
        (10, true) => "\x1b]10;rgb:ffff/ffff/ffff",
        (10, false) => "\x1b]10;rgb:0000/0000/0000",
        (11, true) => "\x1b]11;rgb:0000/0000/0000",
        (11, false) => "\x1b]11;rgb:ffff/ffff/ffff",
        _ => "",
    }
}

/// Returns whether a terminal buffer started with `argv` and exiting with `status`
/// should be automatically closed (`defaults.lua` L582-589).
pub(crate) fn is_shell_exit_ok(status: i32, argv: &[&str], shell: &str) -> bool {
    status == 0 && argv.join(" ") == shell
}

/// Iterates all static autocmd definitions across all 6 augroups (excluding the ungrouped
/// `VimEnter` log check).
pub(crate) fn all_grouped_autocmds() -> impl Iterator<Item = &'static AutocmdSpec> {
    POPUPMENU_AUTOCMDS
        .iter()
        .chain(TERMINAL_AUTOCMDS.iter())
        .chain(CMDWIN_AUTOCMDS.iter())
        .chain(SWAPFILE_AUTOCMDS.iter())
        .chain(TTY_AUTOCMDS.iter())
        .chain(PROGRESS_AUTOCMDS.iter())
}
