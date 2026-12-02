//! Core typed data model for the pure-Rust diagnostic subsystem.
//!
//! Frozen interface shared with Chunk E (LSP, requirements F1-F5) and Steel facades.

/// Plain `nvim_create_namespace` ID (F4: arbitrary namespace IDs accepted).
pub type NamespaceId = u32;

/// Neovim buffer handle (1-based; 0 resolves to current buffer at API edges).
pub type BufHandle = i32;

/// Engine-neutral owned `Object` shared with Chunk A (`crate::script::Object`) and Chunk E (LSP).
pub type OwnedObject = crate::script::Object;

/// Diagnostic severity matching `vim.diagnostic.severity` (1-based).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Error = 1,
    Warn = 2,
    Info = 3,
    Hint = 4,
}

impl Severity {
    pub const ALL: [Self; 4] = [Self::Error, Self::Warn, Self::Info, Self::Hint];

    pub const fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::Error),
            2 => Some(Self::Warn),
            3 => Some(Self::Info),
            4 => Some(Self::Hint),
            _ => None,
        }
    }

    pub const fn bit(self) -> u8 {
        1 << (self as u8)
    }

    pub const fn qf_type(self) -> char {
        match self {
            Self::Error => 'E',
            Self::Warn => 'W',
            Self::Info => 'I',
            Self::Hint => 'N',
        }
    }

    pub const fn sign_text(self) -> &'static str {
        match self {
            Self::Error => "E",
            Self::Warn => "W",
            Self::Info => "I",
            Self::Hint => "H",
        }
    }

    pub const fn hl_group(self) -> &'static str {
        match self {
            Self::Error => "DiagnosticError",
            Self::Warn => "DiagnosticWarn",
            Self::Info => "DiagnosticInfo",
            Self::Hint => "DiagnosticHint",
        }
    }

    pub const fn sign_hl_group(self) -> &'static str {
        match self {
            Self::Error => "DiagnosticSignError",
            Self::Warn => "DiagnosticSignWarn",
            Self::Info => "DiagnosticSignInfo",
            Self::Hint => "DiagnosticSignHint",
        }
    }

    pub const fn underline_hl_group(self) -> &'static str {
        match self {
            Self::Error => "DiagnosticUnderlineError",
            Self::Warn => "DiagnosticUnderlineWarn",
            Self::Info => "DiagnosticUnderlineInfo",
            Self::Hint => "DiagnosticUnderlineHint",
        }
    }

    pub const fn virtual_text_hl_group(self) -> &'static str {
        match self {
            Self::Error => "DiagnosticVirtualTextError",
            Self::Warn => "DiagnosticVirtualTextWarn",
            Self::Info => "DiagnosticVirtualTextInfo",
            Self::Hint => "DiagnosticVirtualTextHint",
        }
    }

    pub const fn virtual_lines_hl_group(self) -> &'static str {
        match self {
            Self::Error => "DiagnosticVirtualLinesError",
            Self::Warn => "DiagnosticVirtualLinesWarn",
            Self::Info => "DiagnosticVirtualLinesInfo",
            Self::Hint => "DiagnosticVirtualLinesHint",
        }
    }
}

/// Filter matching one, a range, or a bitmask of severities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeverityFilter {
    Exact(Severity),
    Range {
        /// Least severe bound (higher numeric value, e.g. `Warn` allows `Error` and `Warn`).
        min: Option<Severity>,
        /// Most severe bound (lower numeric value, e.g. `Warn` allows `Warn`, `Info`, `Hint`).
        max: Option<Severity>,
    },
    Set(u8),
}

impl SeverityFilter {
    pub fn matches(self, severity: Severity) -> bool {
        match self {
            Self::Exact(s) => severity == s,
            Self::Range { min, max } => {
                let ok_min = min.is_none_or(|m| (severity as u8) <= (m as u8));
                let ok_max = max.is_none_or(|m| (severity as u8) >= (m as u8));
                ok_min && ok_max
            }
            Self::Set(mask) => mask & severity.bit() != 0,
        }
    }
}

/// Optional diagnostic code (integer or string, matching LSP and Neovim).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiagnosticCode {
    Int(i64),
    Str(String),
}

/// Diagnostic tags matching LSP / `vim.diagnostic` (`DiagnosticUnnecessary` / `DiagnosticDeprecated`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiagnosticTags {
    pub unnecessary: bool,
    pub deprecated: bool,
}

/// Single diagnostic entry stored by `runtime_rs::diagnostic` (0-based line & byte col).
#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostic {
    pub bufnr: BufHandle,
    pub lnum: u32,
    pub end_lnum: u32,
    pub col: u32,
    pub end_col: u32,
    pub severity: Severity,
    pub message: String,
    pub source: Option<String>,
    pub code: Option<DiagnosticCode>,
    pub tags: DiagnosticTags,
    pub namespace: NamespaceId,
    /// Preserved opaque `Object` (F2/F3: e.g. `user_data.lsp` for `textDocument/codeAction`).
    pub user_data: Option<OwnedObject>,
}

impl Diagnostic {
    pub fn new(
        bufnr: BufHandle,
        lnum: u32,
        col: u32,
        severity: Severity,
        message: impl Into<String>,
    ) -> Self {
        Self {
            bufnr,
            lnum,
            end_lnum: lnum,
            col,
            end_col: col,
            severity,
            message: message.into(),
            source: None,
            code: None,
            tags: DiagnosticTags::default(),
            namespace: 0,
            user_data: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeveritySort {
    Disabled,
    Ascending,
    Descending,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnderlineConfig {
    pub severity: Option<SeverityFilter>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtualTextConfig {
    pub severity: Option<SeverityFilter>,
    pub spacing: u16,
    pub prefix: String,
    pub suffix: String,
    pub source: bool,
    pub current_line: bool,
}

impl Default for VirtualTextConfig {
    fn default() -> Self {
        Self {
            severity: None,
            spacing: 4,
            prefix: "■".to_string(),
            suffix: String::new(),
            source: false,
            current_line: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VirtualLinesConfig {
    pub severity: Option<SeverityFilter>,
    pub current_line: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignsConfig {
    pub severity: Option<SeverityFilter>,
    pub priority: u16,
    pub text: [String; 4],
}

impl Default for SignsConfig {
    fn default() -> Self {
        Self {
            severity: None,
            priority: 10,
            text: [
                "E".to_string(),
                "W".to_string(),
                "I".to_string(),
                "H".to_string(),
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticConfig {
    pub underline: Option<UnderlineConfig>,
    pub virtual_text: Option<VirtualTextConfig>,
    pub virtual_lines: Option<VirtualLinesConfig>,
    pub signs: Option<SignsConfig>,
    pub update_in_insert: bool,
    pub severity_sort: SeveritySort,
}

impl Default for DiagnosticConfig {
    fn default() -> Self {
        Self {
            underline: Some(UnderlineConfig { severity: None }),
            virtual_text: None,
            virtual_lines: None,
            signs: Some(SignsConfig::default()),
            update_in_insert: false,
            severity_sort: SeveritySort::Disabled,
        }
    }
}

/// Query filter for `get` and `count`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GetOpts {
    pub namespace: Option<NamespaceId>,
    pub lnum: Option<u32>,
    /// Inclusive 0-based `(start_lnum, end_lnum)` range filter (F3).
    pub line_range: Option<(u32, u32)>,
    pub severity: Option<SeverityFilter>,
}

/// Scope filter for `enable` and `is_enabled`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EnableFilter {
    pub bufnr: Option<BufHandle>,
    pub ns_id: Option<NamespaceId>,
}

/// Options for `next_diagnostic` and the Steel `jump` / `goto` / `get_next` / `get_prev`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JumpOpts {
    pub count: i32,
    pub bufnr: Option<BufHandle>,
    pub namespace: Option<NamespaceId>,
    pub severity: Option<SeverityFilter>,
    /// 0-based `(lnum, col)` to search from: upstream `pos` / the cursor with the row
    /// made 0-based, so `-1` when the caller passed row 0.
    pub pos: (i64, i64),
    pub wrap: bool,
}

impl Default for JumpOpts {
    fn default() -> Self {
        Self {
            count: 1,
            bufnr: None,
            namespace: None,
            severity: None,
            pos: (0, 0),
            wrap: true,
        }
    }
}

/// Quickfix/location-list entry produced by `toqflist` and consumed by `fromqflist`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QfItem {
    pub bufnr: BufHandle,
    pub lnum: u32,
    pub end_lnum: u32,
    pub col: u32,
    pub end_col: u32,
    pub text: String,
    pub kind: char,
    pub nr: Option<i64>,
    pub module: Option<String>,
}

/// Clamps a 0-based diagnostic line number to `[0, line_count - 1]` (F5).
#[inline]
pub const fn clamp_line(lnum: u32, line_count: u32) -> u32 {
    if line_count == 0 {
        0
    } else if lnum >= line_count {
        line_count - 1
    } else {
        lnum
    }
}
