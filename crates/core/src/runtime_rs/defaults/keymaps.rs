//! Default global keymaps from `runtime/lua/vim/_core/defaults.lua` (L45-486).

/// How a default keymap executes when triggered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeymapAction {
    /// Static Vimscript/keyseq RHS string.
    Rhs(&'static str),
    /// Visual-mode `*` / `#` search helper (`forward = true` for `*`, `false` for `#`).
    VisualSearch { forward: bool },
    /// Unimpaired-style Ex command dispatch with count/range semantics.
    Unimpaired(UnimpairedAction),
    /// Delegates to a runtime/Lua subsystem identified by `lua_target`.
    Delegate { lua_target: &'static str },
}

/// Execution strategy for `vim-unimpaired`-style default mappings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnimpairedAction {
    /// `nvim_cmd({ cmd, count = v:count1 })`
    Count1 { cmd: &'static str },
    /// `nvim_cmd({ cmd, count = v:count ~= 0 and v:count or nil })`
    OptionalCount { cmd: &'static str },
    /// `nvim_cmd({ cmd, range = { v:count1 } })`
    RangeCount1 { cmd: &'static str },
    /// `nvim_cmd({ cmd, range = v:count ~= 0 and { v:count } or nil })`
    OptionalRangeCount { cmd: &'static str },
    /// When `v:count ~= 0`, run `count_cmd` with `count = v:count`; otherwise run `zero_cmd`.
    CountOrCmd {
        count_cmd: &'static str,
        zero_cmd: &'static str,
    },
    /// When `v:count ~= 0`, run `count_cmd` with `range = { v:count }`; otherwise run `zero_cmd`.
    RangeOrCmd {
        count_cmd: &'static str,
        zero_cmd: &'static str,
    },
    /// Sets `operatorfunc` and returns `"g@l"`.
    OperatorFunc { func: &'static str },
}

/// Static specification of a default global keymap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KeymapSpec {
    pub(crate) modes: &'static [&'static str],
    pub(crate) lhs: &'static str,
    pub(crate) action: KeymapAction,
    pub(crate) noremap: bool,
    pub(crate) silent: bool,
    pub(crate) expr: bool,
    pub(crate) desc: &'static str,
}

impl KeymapSpec {
    /// Returns the static RHS string if this keymap uses [`KeymapAction::Rhs`].
    pub(crate) const fn rhs(&self) -> Option<&'static str> {
        match self.action {
            KeymapAction::Rhs(rhs) => Some(rhs),
            _ => None,
        }
    }

    /// Returns the Lua/runtime subsystem tag if this keymap delegates to one.
    pub(crate) const fn lua_target(&self) -> Option<&'static str> {
        match self.action {
            KeymapAction::Delegate { lua_target } => Some(lua_target),
            KeymapAction::Unimpaired(UnimpairedAction::OperatorFunc { func }) => Some(func),
            _ => None,
        }
    }
}

/// Visual-mode `*` and `#` mappings (`defaults.lua` L92-97).
pub(crate) const VISUAL_SEARCH_KEYMAPS: &[KeymapSpec] = &[
    KeymapSpec {
        modes: &["x"],
        lhs: "*",
        action: KeymapAction::VisualSearch { forward: true },
        noremap: true,
        silent: false,
        expr: true,
        desc: ":help v_star-default",
    },
    KeymapSpec {
        modes: &["x"],
        lhs: "#",
        action: KeymapAction::VisualSearch { forward: false },
        noremap: true,
        silent: false,
        expr: true,
        desc: ":help v_#-default",
    },
];

/// The 8 static-RHS mappings (`defaults.lua` L101-138 and L283-288).
pub(crate) const STATIC_KEYMAPS: &[KeymapSpec] = &[
    KeymapSpec {
        modes: &["n"],
        lhs: "Y",
        action: KeymapAction::Rhs("y$"),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":help Y-default",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "<C-L>",
        action: KeymapAction::Rhs("<Cmd>nohlsearch<Bar>diffupdate<Bar>normal! <C-L><CR>"),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":help CTRL-L-default",
    },
    KeymapSpec {
        modes: &["i"],
        lhs: "<C-U>",
        action: KeymapAction::Rhs("<C-G>u<C-U>"),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":help i_CTRL-U-default",
    },
    KeymapSpec {
        modes: &["i"],
        lhs: "<C-W>",
        action: KeymapAction::Rhs("<C-G>u<C-W>"),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":help i_CTRL-W-default",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "&",
        action: KeymapAction::Rhs(":&&<CR>"),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":help &-default",
    },
    KeymapSpec {
        modes: &["x"],
        lhs: "Q",
        action: KeymapAction::Rhs(
            "mode() ==# 'V' ? ':normal! @<C-R>=reg_recorded()<CR><CR>' : 'Q'",
        ),
        noremap: true,
        silent: true,
        expr: true,
        desc: ":help v_Q-default",
    },
    KeymapSpec {
        modes: &["x"],
        lhs: "@",
        action: KeymapAction::Rhs("mode() ==# 'V' ? ':normal! @'.getcharstr().'<CR>' : '@'"),
        noremap: true,
        silent: true,
        expr: true,
        desc: ":help v_@-default",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "<C-W><C-D>",
        action: KeymapAction::Rhs("<C-W>d"),
        noremap: false,
        silent: false,
        expr: false,
        desc: "Show diagnostics under the cursor",
    },
];

/// All 28 `vim-unimpaired`-style mappings (`defaults.lua` L301-450).
pub(crate) const UNIMPAIRED_KEYMAPS: &[KeymapSpec] = &[
    // Quickfix (6)
    KeymapSpec {
        modes: &["n"],
        lhs: "[q",
        action: KeymapAction::Unimpaired(UnimpairedAction::Count1 { cmd: "cprevious" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":cprevious",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "]q",
        action: KeymapAction::Unimpaired(UnimpairedAction::Count1 { cmd: "cnext" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":cnext",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "[Q",
        action: KeymapAction::Unimpaired(UnimpairedAction::OptionalCount { cmd: "crewind" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":crewind",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "]Q",
        action: KeymapAction::Unimpaired(UnimpairedAction::OptionalCount { cmd: "clast" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":clast",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "[<C-Q>",
        action: KeymapAction::Unimpaired(UnimpairedAction::Count1 { cmd: "cpfile" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":cpfile",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "]<C-Q>",
        action: KeymapAction::Unimpaired(UnimpairedAction::Count1 { cmd: "cnfile" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":cnfile",
    },
    // Location list (6)
    KeymapSpec {
        modes: &["n"],
        lhs: "[l",
        action: KeymapAction::Unimpaired(UnimpairedAction::Count1 { cmd: "lprevious" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":lprevious",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "]l",
        action: KeymapAction::Unimpaired(UnimpairedAction::Count1 { cmd: "lnext" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":lnext",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "[L",
        action: KeymapAction::Unimpaired(UnimpairedAction::OptionalCount { cmd: "lrewind" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":lrewind",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "]L",
        action: KeymapAction::Unimpaired(UnimpairedAction::OptionalCount { cmd: "llast" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":llast",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "[<C-L>",
        action: KeymapAction::Unimpaired(UnimpairedAction::Count1 { cmd: "lpfile" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":lpfile",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "]<C-L>",
        action: KeymapAction::Unimpaired(UnimpairedAction::Count1 { cmd: "lnfile" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":lnfile",
    },
    // Argument list (4)
    KeymapSpec {
        modes: &["n"],
        lhs: "[a",
        action: KeymapAction::Unimpaired(UnimpairedAction::Count1 { cmd: "previous" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":previous",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "]a",
        action: KeymapAction::Unimpaired(UnimpairedAction::RangeCount1 { cmd: "next" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":next",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "[A",
        action: KeymapAction::Unimpaired(UnimpairedAction::CountOrCmd {
            count_cmd: "argument",
            zero_cmd: "rewind",
        }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":rewind",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "]A",
        action: KeymapAction::Unimpaired(UnimpairedAction::CountOrCmd {
            count_cmd: "argument",
            zero_cmd: "last",
        }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":last",
    },
    // Tags (6)
    KeymapSpec {
        modes: &["n"],
        lhs: "[t",
        action: KeymapAction::Unimpaired(UnimpairedAction::RangeCount1 { cmd: "tprevious" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":tprevious",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "]t",
        action: KeymapAction::Unimpaired(UnimpairedAction::RangeCount1 { cmd: "tnext" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":tnext",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "[T",
        action: KeymapAction::Unimpaired(UnimpairedAction::OptionalRangeCount { cmd: "trewind" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":trewind",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "]T",
        action: KeymapAction::Unimpaired(UnimpairedAction::RangeOrCmd {
            count_cmd: "trewind",
            zero_cmd: "tlast",
        }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":tlast",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "[<C-T>",
        action: KeymapAction::Unimpaired(UnimpairedAction::RangeCount1 { cmd: "ptprevious" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":ptprevious",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "]<C-T>",
        action: KeymapAction::Unimpaired(UnimpairedAction::RangeCount1 { cmd: "ptnext" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":ptnext",
    },
    // Buffers (4)
    KeymapSpec {
        modes: &["n"],
        lhs: "[b",
        action: KeymapAction::Unimpaired(UnimpairedAction::Count1 { cmd: "bprevious" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":bprevious",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "]b",
        action: KeymapAction::Unimpaired(UnimpairedAction::Count1 { cmd: "bnext" }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":bnext",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "[B",
        action: KeymapAction::Unimpaired(UnimpairedAction::CountOrCmd {
            count_cmd: "buffer",
            zero_cmd: "brewind",
        }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":brewind",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "]B",
        action: KeymapAction::Unimpaired(UnimpairedAction::CountOrCmd {
            count_cmd: "buffer",
            zero_cmd: "blast",
        }),
        noremap: true,
        silent: false,
        expr: false,
        desc: ":blast",
    },
    // Blank lines (2)
    KeymapSpec {
        modes: &["n"],
        lhs: "[<Space>",
        action: KeymapAction::Unimpaired(UnimpairedAction::OperatorFunc {
            func: "v:lua.require'vim._core.util'.space_above",
        }),
        noremap: true,
        silent: false,
        expr: true,
        desc: "Add empty line above cursor",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "]<Space>",
        action: KeymapAction::Unimpaired(UnimpairedAction::OperatorFunc {
            func: "v:lua.require'vim._core.util'.space_below",
        }),
        noremap: true,
        silent: false,
        expr: true,
        desc: "Add empty line below cursor",
    },
];

const GX_DESC: &str =
    "Opens filepath or URI under cursor with the system handler (file explorer, web browser, …)";

/// All 26 subsystem-delegate mappings (`defaults.lua` L157-281 and L454-484).
///
/// Covers `gx` (2), commenting (3), LSP (8), snippets (2), diagnostics (5), and
/// incremental selection (6).
pub(crate) const DELEGATE_KEYMAPS: &[KeymapSpec] = &[
    // gx (2)
    KeymapSpec {
        modes: &["n"],
        lhs: "gx",
        action: KeymapAction::Delegate {
            lua_target: "vim.ui.open",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: GX_DESC,
    },
    KeymapSpec {
        modes: &["x"],
        lhs: "gx",
        action: KeymapAction::Delegate {
            lua_target: "vim.ui.open",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: GX_DESC,
    },
    // Commenting (3)
    KeymapSpec {
        modes: &["n", "x"],
        lhs: "gc",
        action: KeymapAction::Delegate {
            lua_target: "vim._comment.operator",
        },
        noremap: true,
        silent: false,
        expr: true,
        desc: "Toggle comment",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "gcc",
        action: KeymapAction::Delegate {
            lua_target: "vim._comment.operator_line",
        },
        noremap: true,
        silent: false,
        expr: true,
        desc: "Toggle comment line",
    },
    KeymapSpec {
        modes: &["o"],
        lhs: "gc",
        action: KeymapAction::Delegate {
            lua_target: "vim._comment.textobject",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "Comment textobject",
    },
    // LSP (8)
    KeymapSpec {
        modes: &["n"],
        lhs: "grn",
        action: KeymapAction::Delegate {
            lua_target: "vim.lsp.buf.rename",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "vim.lsp.buf.rename()",
    },
    KeymapSpec {
        modes: &["n", "x"],
        lhs: "gra",
        action: KeymapAction::Delegate {
            lua_target: "vim.lsp.buf.code_action",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "vim.lsp.buf.code_action()",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "grx",
        action: KeymapAction::Delegate {
            lua_target: "vim.lsp.codelens.run",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "vim.lsp.codelens.run()",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "grr",
        action: KeymapAction::Delegate {
            lua_target: "vim.lsp.buf.references",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "vim.lsp.buf.references()",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "gri",
        action: KeymapAction::Delegate {
            lua_target: "vim.lsp.buf.implementation",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "vim.lsp.buf.implementation()",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "grt",
        action: KeymapAction::Delegate {
            lua_target: "vim.lsp.buf.type_definition",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "vim.lsp.buf.type_definition()",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "gO",
        action: KeymapAction::Delegate {
            lua_target: "vim.lsp.buf.document_symbol",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "vim.lsp.buf.document_symbol()",
    },
    KeymapSpec {
        modes: &["i", "s"],
        lhs: "<C-S>",
        action: KeymapAction::Delegate {
            lua_target: "vim.lsp.buf.signature_help",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "vim.lsp.buf.signature_help()",
    },
    // Snippets (2)
    KeymapSpec {
        modes: &["i", "s"],
        lhs: "<Tab>",
        action: KeymapAction::Delegate {
            lua_target: "vim.snippet.jump(1)",
        },
        noremap: true,
        silent: true,
        expr: true,
        desc: "vim.snippet.jump if active, otherwise <Tab>",
    },
    KeymapSpec {
        modes: &["i", "s"],
        lhs: "<S-Tab>",
        action: KeymapAction::Delegate {
            lua_target: "vim.snippet.jump(-1)",
        },
        noremap: true,
        silent: true,
        expr: true,
        desc: "vim.snippet.jump if active, otherwise <S-Tab>",
    },
    // Diagnostics (5)
    KeymapSpec {
        modes: &["n"],
        lhs: "]d",
        action: KeymapAction::Delegate {
            lua_target: "vim.diagnostic.jump(+count1)",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "Jump to the next diagnostic in the current buffer",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "[d",
        action: KeymapAction::Delegate {
            lua_target: "vim.diagnostic.jump(-count1)",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "Jump to the previous diagnostic in the current buffer",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "]D",
        action: KeymapAction::Delegate {
            lua_target: "vim.diagnostic.jump(+maxint, wrap=false)",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "Jump to the last diagnostic in the current buffer",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "[D",
        action: KeymapAction::Delegate {
            lua_target: "vim.diagnostic.jump(-maxint, wrap=false)",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "Jump to the first diagnostic in the current buffer",
    },
    KeymapSpec {
        modes: &["n"],
        lhs: "<C-W>d",
        action: KeymapAction::Delegate {
            lua_target: "vim.diagnostic.open_float",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "Show diagnostics under the cursor",
    },
    // Incremental selection (6)
    KeymapSpec {
        modes: &["x"],
        lhs: "[n",
        action: KeymapAction::Delegate {
            lua_target: "vim.treesitter._select.select_prev",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "Select previous node",
    },
    KeymapSpec {
        modes: &["x"],
        lhs: "]n",
        action: KeymapAction::Delegate {
            lua_target: "vim.treesitter._select.select_next",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "Select next node",
    },
    KeymapSpec {
        modes: &["x"],
        lhs: "[N",
        action: KeymapAction::Delegate {
            lua_target: "vim.treesitter._select.select_grow_prev",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "Select previous sibling node",
    },
    KeymapSpec {
        modes: &["x"],
        lhs: "]N",
        action: KeymapAction::Delegate {
            lua_target: "vim.treesitter._select.select_grow_next",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "Select next sibling node",
    },
    KeymapSpec {
        modes: &["x", "o"],
        lhs: "an",
        action: KeymapAction::Delegate {
            lua_target: "vim.treesitter._select.select_parent / vim.lsp.buf.selection_range",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "Select parent (outer) node",
    },
    KeymapSpec {
        modes: &["x", "o"],
        lhs: "in",
        action: KeymapAction::Delegate {
            lua_target: "vim.treesitter._select.select_child / vim.lsp.buf.selection_range",
        },
        noremap: true,
        silent: false,
        expr: false,
        desc: "Select child (inner) node",
    },
];

/// Strips the leading `"Vim:"` prefix from an `nvim_cmd` error string (`defaults.lua` L296).
pub(crate) fn strip_vim_error_prefix(err: &str) -> &str {
    err.strip_prefix("Vim:").unwrap_or(err)
}

/// Escapes a visual selection into a `\V` search register pattern (`defaults.lua` L56-68).
///
/// Escapes backslashes within each line, joins lines with literal `\n`, and prefixes with `\V`.
/// Returns an empty string when `text` is empty (matching the `E348` guard in `defaults.lua`).
/// Because `defaults.lua` writes the pattern directly to register `/` via `setreg`, the
/// escaping does not depend on `forward`.
pub(crate) fn escape_visual_search(text: &str, _forward: bool) -> String {
    if text.is_empty() {
        return String::new();
    }

    let mut out = String::with_capacity(text.len() + 2);
    out.push_str(r"\V");
    for (idx, line) in text.split('\n').enumerate() {
        if idx > 0 {
            out.push_str(r"\n");
        }
        for ch in line.chars() {
            if ch == '\\' {
                out.push_str(r"\\");
            } else {
                out.push(ch);
            }
        }
    }
    out
}

/// Iterates all global default keymaps in registration order.
pub(crate) fn all_global_keymaps() -> impl Iterator<Item = &'static KeymapSpec> {
    VISUAL_SEARCH_KEYMAPS
        .iter()
        .chain(STATIC_KEYMAPS.iter())
        .chain(DELEGATE_KEYMAPS.iter())
        .chain(UNIMPAIRED_KEYMAPS.iter())
}
