//! Default right-click popup menus from `runtime/lua/vim/_core/defaults.lua` (L488-552).

/// Static `PopUp.*` Ex menu definitions (17 lines, `defaults.lua` L492-508).
pub(crate) const POPUP_MENU_EX: &[&str] = &[
    r"amenu     PopUp.Open\ in\ web\ browser  gx",
    r"anoremenu PopUp.Inspect                 <Cmd>Inspect<CR>",
    r"anoremenu PopUp.Go\ to\ definition      <Cmd>lua vim.lsp.buf.definition()<CR>",
    r"anoremenu PopUp.Show\ Diagnostics       <Cmd>lua vim.diagnostic.open_float()<CR>",
    r"anoremenu PopUp.Show\ All\ Diagnostics  <Cmd>lua vim.diagnostic.setqflist()<CR>",
    r"anoremenu PopUp.Configure\ Diagnostics  <Cmd>help vim.diagnostic.config()<CR>",
    r"anoremenu PopUp.-1-                     <Nop>",
    r#"vnoremenu PopUp.Cut                     "+x"#,
    r#"vnoremenu PopUp.Copy                    "+y"#,
    r#"anoremenu PopUp.Paste                   "+gP"#,
    r#"vnoremenu PopUp.Paste                   "+P"#,
    r#"vnoremenu PopUp.Delete                  "_x"#,
    r"nnoremenu PopUp.Select\ All             ggVG",
    r"vnoremenu PopUp.Select\ All             gg0oG$",
    r"inoremenu PopUp.Select\ All             <C-Home><C-O>VG",
    r"anoremenu PopUp.-2-                     <Nop>",
    r"anoremenu PopUp.How-to\ disable\ mouse  <Cmd>help disable-mouse<CR>",
];

/// Condition under which a dynamic context-menu entry is enabled on `MenuPopup`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CtxMenuCondition {
    HttpUrlUnderCursor,
    LspClientAttachedWithoutHttpUrl,
    DiagnosticOnCursorLine,
    AnyDiagnosticInBuffer,
}

/// Specification of a dynamically toggled context-menu item (`defaults.lua` L511-540).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CtxMenuItem {
    pub(crate) path: &'static str,
    pub(crate) disable_ex: &'static str,
    pub(crate) enable_ex: &'static str,
    pub(crate) condition: CtxMenuCondition,
}

/// The 5 dynamic `PopUp.*` items toggled by `enable_ctx_menu()`.
pub(crate) const CTX_MENU_ITEMS: &[CtxMenuItem] = &[
    CtxMenuItem {
        path: r"PopUp.Go\ to\ definition",
        disable_ex: r"amenu disable PopUp.Go\ to\ definition",
        enable_ex: r"anoremenu enable PopUp.Go\ to\ definition",
        condition: CtxMenuCondition::LspClientAttachedWithoutHttpUrl,
    },
    CtxMenuItem {
        path: r"PopUp.Open\ in\ web\ browser",
        disable_ex: r"amenu disable PopUp.Open\ in\ web\ browser",
        enable_ex: r"amenu enable PopUp.Open\ in\ web\ browser",
        condition: CtxMenuCondition::HttpUrlUnderCursor,
    },
    CtxMenuItem {
        path: r"PopUp.Show\ Diagnostics",
        disable_ex: r"amenu disable PopUp.Show\ Diagnostics",
        enable_ex: r"anoremenu enable PopUp.Show\ Diagnostics",
        condition: CtxMenuCondition::DiagnosticOnCursorLine,
    },
    CtxMenuItem {
        path: r"PopUp.Show\ All\ Diagnostics",
        disable_ex: r"amenu disable PopUp.Show\ All\ Diagnostics",
        enable_ex: r"anoremenu enable PopUp.Show\ All\ Diagnostics",
        condition: CtxMenuCondition::AnyDiagnosticInBuffer,
    },
    CtxMenuItem {
        path: r"PopUp.Configure\ Diagnostics",
        disable_ex: r"amenu disable PopUp.Configure\ Diagnostics",
        enable_ex: r"anoremenu enable PopUp.Configure\ Diagnostics",
        condition: CtxMenuCondition::AnyDiagnosticInBuffer,
    },
];

/// Observable buffer/cursor state used to evaluate `enable_ctx_menu()`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct CtxMenuState {
    pub(crate) has_http_url: bool,
    pub(crate) has_lsp_client: bool,
    pub(crate) has_line_diagnostic: bool,
    pub(crate) has_buf_diagnostic: bool,
}

/// Computes the exact Ex commands `enable_ctx_menu()` emits for `state`.
pub(crate) fn resolve_ctx_menu_ex(state: CtxMenuState) -> Vec<&'static str> {
    let mut cmds: Vec<&'static str> = CTX_MENU_ITEMS.iter().map(|i| i.disable_ex).collect();
    let any_diag = state.has_line_diagnostic || state.has_buf_diagnostic;
    for item in CTX_MENU_ITEMS {
        let enabled = match item.condition {
            CtxMenuCondition::HttpUrlUnderCursor => state.has_http_url,
            CtxMenuCondition::LspClientAttachedWithoutHttpUrl => {
                !state.has_http_url && state.has_lsp_client
            }
            CtxMenuCondition::DiagnosticOnCursorLine => state.has_line_diagnostic,
            CtxMenuCondition::AnyDiagnosticInBuffer => any_diag,
        };
        if enabled {
            cmds.push(item.enable_ex);
        }
    }
    cmds
}
