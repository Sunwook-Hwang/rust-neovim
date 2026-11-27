//! Pure-Rust diagnostic render planner and thin extmark FFI shell.

use core::ffi::c_void;
use core::mem;
use core::ptr;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};

use super::types::{
    BufHandle, Diagnostic, DiagnosticConfig, EnableFilter, GetOpts, NamespaceId, Severity,
    SeveritySort, clamp_line,
};

/// Single gutter sign to place on a clamped 0-based buffer line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignPlacement {
    pub lnum: u32,
    pub text: String,
    pub hl_group: &'static str,
    pub priority: u16,
    pub severity: Severity,
}

/// Single underline or diagnostic-tag highlight span (0-based, clamped lines).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnderlineSpan {
    pub lnum: u32,
    pub col: u32,
    pub end_lnum: u32,
    pub end_col: u32,
    pub hl_group: &'static str,
    pub severity: Severity,
}

/// Highlighted text fragment inside a virtual-text extmark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtTextChunk {
    pub text: String,
    pub hl_group: &'static str,
}

/// Grouped end-of-line virtual text for a single clamped buffer line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtTextLine {
    pub lnum: u32,
    pub chunks: Vec<VirtTextChunk>,
}

/// Single virtual-line entry rendered below a clamped buffer line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtLineEntry {
    pub lnum: u32,
    pub col: u32,
    pub text: String,
    pub hl_group: &'static str,
    pub severity: Severity,
}

/// Pure-Rust rendering plan produced from diagnostics, buffer line count, and config.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenderPlan {
    pub signs: Vec<SignPlacement>,
    pub underlines: Vec<UnderlineSpan>,
    pub virtual_text: Vec<VirtTextLine>,
    pub virtual_lines: Vec<VirtLineEntry>,
}

impl RenderPlan {
    pub fn is_empty(&self) -> bool {
        self.signs.is_empty()
            && self.underlines.is_empty()
            && self.virtual_text.is_empty()
            && self.virtual_lines.is_empty()
    }
}

thread_local! {
    static HIDDEN: RefCell<HashSet<(Option<NamespaceId>, Option<BufHandle>)>> =
        RefCell::new(HashSet::new());
}

fn clamp_span(d: &Diagnostic, line_count: u32) -> (u32, u32, u32, u32) {
    let lnum = clamp_line(d.lnum, line_count);
    let end_lnum = clamp_line(d.end_lnum, line_count).max(lnum);
    let col = d.col;
    let end_col = if end_lnum == lnum && d.end_col < col {
        col
    } else {
        d.end_col
    };
    (lnum, col, end_lnum, end_col)
}

/// Computes the extmark priority for a diagnostic severity, matching Neovim's
/// `severity_to_extmark_priority` in `runtime/lua/vim/diagnostic.lua`.
///
/// - `SeveritySort::Disabled`: all severities use `base_priority` (later extmarks win ties).
/// - `SeveritySort::Ascending` (`severity_sort = true`): `base_priority + (HINT - severity)`.
/// - `SeveritySort::Descending` (`severity_sort = { reverse = true }`): `base_priority + (severity - ERROR)`.
pub const fn severity_to_extmark_priority(
    base_priority: u16,
    severity: Severity,
    severity_sort: SeveritySort,
) -> u16 {
    match severity_sort {
        SeveritySort::Disabled => base_priority,
        SeveritySort::Ascending => {
            base_priority.saturating_add(Severity::Hint as u16 - severity as u16)
        }
        SeveritySort::Descending => {
            base_priority.saturating_add(severity as u16 - Severity::Error as u16)
        }
    }
}

/// Builds a deterministic, pure-Rust [`RenderPlan`] with all line numbers clamped to `line_count` (F5).
pub fn build_render_plan(
    diagnostics: &[Diagnostic],
    line_count: u32,
    cfg: &DiagnosticConfig,
) -> RenderPlan {
    let mut plan = RenderPlan::default();
    if diagnostics.is_empty() {
        return plan;
    }

    // Match Neovim's `vim.diagnostic.show`: preserve input order when `severity_sort` is false;
    // when true, sort descending by `(severity, lnum, col, end_lnum, end_col)` so ERROR is last;
    // when `{ reverse = true }`, sort ascending so HINT is last.
    let mut ordered: Vec<&Diagnostic> = diagnostics.iter().collect();
    match cfg.severity_sort {
        SeveritySort::Disabled => {}
        SeveritySort::Ascending => {
            ordered.sort_by(|a, b| {
                (b.severity, b.lnum, b.col, b.end_lnum, b.end_col)
                    .cmp(&(a.severity, a.lnum, a.col, a.end_lnum, a.end_col))
            });
        }
        SeveritySort::Descending => {
            ordered.sort_by(|a, b| {
                (a.severity, a.lnum, a.col, a.end_lnum, a.end_col)
                    .cmp(&(b.severity, b.lnum, b.col, b.end_lnum, b.end_col))
            });
        }
    }

    // 1. Signs: emit one sign extmark per matching diagnostic in `ordered` order with
    //    `severity_to_extmark_priority(signs_cfg.priority, d.severity, cfg.severity_sort)`,
    //    matching Neovim's `M.handlers.signs.show`.
    if let Some(signs_cfg) = &cfg.signs {
        for d in &ordered {
            if let Some(filter) = signs_cfg.severity
                && !filter.matches(d.severity)
            {
                continue;
            }
            let lnum = clamp_line(d.lnum, line_count);
            let idx = (d.severity as usize).saturating_sub(1).min(3);
            plan.signs.push(SignPlacement {
                lnum,
                text: signs_cfg.text[idx].clone(),
                hl_group: d.severity.sign_hl_group(),
                priority: severity_to_extmark_priority(
                    signs_cfg.priority,
                    d.severity,
                    cfg.severity_sort,
                ),
                severity: d.severity,
            });
        }
    }

    // 2. Underlines: one span per matching diagnostic plus Unnecessary / Deprecated tag spans.
    if let Some(ul_cfg) = &cfg.underline {
        for d in &ordered {
            if let Some(filter) = ul_cfg.severity
                && !filter.matches(d.severity)
            {
                continue;
            }
            let (lnum, col, end_lnum, end_col) = clamp_span(d, line_count);
            plan.underlines.push(UnderlineSpan {
                lnum,
                col,
                end_lnum,
                end_col,
                hl_group: d.severity.underline_hl_group(),
                severity: d.severity,
            });
            if d.tags.unnecessary {
                plan.underlines.push(UnderlineSpan {
                    lnum,
                    col,
                    end_lnum,
                    end_col,
                    hl_group: "DiagnosticUnnecessary",
                    severity: d.severity,
                });
            }
            if d.tags.deprecated {
                plan.underlines.push(UnderlineSpan {
                    lnum,
                    col,
                    end_lnum,
                    end_col,
                    hl_group: "DiagnosticDeprecated",
                    severity: d.severity,
                });
            }
        }
    }

    // 3. Virtual text: grouped per clamped line, formatted with spacing/prefix/suffix/source.
    if let Some(vt_cfg) = &cfg.virtual_text {
        let mut per_line: BTreeMap<u32, Vec<&Diagnostic>> = BTreeMap::new();
        for d in &ordered {
            if let Some(filter) = vt_cfg.severity
                && !filter.matches(d.severity)
            {
                continue;
            }
            let lnum = clamp_line(d.lnum, line_count);
            per_line.entry(lnum).or_default().push(d);
        }
        plan.virtual_text.reserve(per_line.len());
        for (lnum, group) in per_line {
            let mut chunks = Vec::with_capacity(group.len() + usize::from(vt_cfg.spacing > 0));
            if vt_cfg.spacing > 0 {
                chunks.push(VirtTextChunk {
                    text: " ".repeat(vt_cfg.spacing as usize),
                    hl_group: "",
                });
            }
            for (idx, d) in group.iter().enumerate() {
                let first_line = d.message.lines().next().unwrap_or("");
                let mut text = String::new();
                if idx > 0 {
                    text.push(' ');
                }
                if !vt_cfg.prefix.is_empty() {
                    text.push_str(&vt_cfg.prefix);
                    if !vt_cfg.prefix.ends_with(char::is_whitespace) {
                        text.push(' ');
                    }
                }
                if vt_cfg.source
                    && let Some(src) = &d.source
                    && !src.is_empty()
                {
                    text.push_str(src);
                    text.push_str(": ");
                }
                text.push_str(first_line);
                if !vt_cfg.suffix.is_empty() {
                    text.push_str(&vt_cfg.suffix);
                }
                chunks.push(VirtTextChunk {
                    text,
                    hl_group: d.severity.virtual_text_hl_group(),
                });
            }
            plan.virtual_text.push(VirtTextLine { lnum, chunks });
        }
    }

    // 4. Virtual lines: one entry per matching diagnostic.
    if let Some(vl_cfg) = &cfg.virtual_lines {
        for d in &ordered {
            if let Some(filter) = vl_cfg.severity
                && !filter.matches(d.severity)
            {
                continue;
            }
            let lnum = clamp_line(d.lnum, line_count);
            plan.virtual_lines.push(VirtLineEntry {
                lnum,
                col: d.col,
                text: d.message.clone(),
                hl_group: d.severity.virtual_lines_hl_group(),
                severity: d.severity,
            });
        }
    }

    plan
}

/// Computes the [`RenderPlan`] for `(namespace, bufnr)` if diagnostics are enabled.
///
/// Clears any hidden marker for `(namespace, bufnr)` and returns an empty plan when disabled.
pub fn show(
    namespace: NamespaceId,
    bufnr: BufHandle,
    line_count: u32,
    opts: Option<&DiagnosticConfig>,
) -> RenderPlan {
    HIDDEN.with(|cell| {
        let mut hidden = cell.borrow_mut();
        hidden.remove(&(Some(namespace), Some(bufnr)));
    });
    if !super::is_enabled(EnableFilter {
        bufnr: Some(bufnr),
        ns_id: Some(namespace),
    }) {
        return RenderPlan::default();
    }
    let cfg = opts
        .cloned()
        .unwrap_or_else(|| super::config(None, Some(namespace)));
    let diags = super::get(
        Some(bufnr),
        &GetOpts {
            namespace: Some(namespace),
            lnum: None,
            line_range: None,
            severity: None,
        },
    );
    build_render_plan(&diags, line_count, &cfg)
}

/// Marks diagnostics for `(namespace, bufnr)` as hidden without removing them from the store.
pub fn hide(namespace: Option<NamespaceId>, bufnr: Option<BufHandle>) {
    HIDDEN.with(|cell| {
        cell.borrow_mut().insert((namespace, bufnr));
    });
}

/// Reports whether `(namespace, bufnr)` is currently marked hidden via [`hide`].
pub fn is_hidden(namespace: NamespaceId, bufnr: BufHandle) -> bool {
    HIDDEN.with(|cell| {
        let hidden = cell.borrow();
        hidden.contains(&(None, None))
            || hidden.contains(&(Some(namespace), None))
            || hidden.contains(&(None, Some(bufnr)))
            || hidden.contains(&(Some(namespace), Some(bufnr)))
    })
}

/// Resolves a highlight group name to its native highlight ID (0 if empty or unknown).
///
/// # Safety
/// Must be called with the native highlight group host initialized.
unsafe fn resolve_hl_id(name: &str) -> i32 {
    if name.is_empty() {
        return 0;
    }
    // SAFETY: `name` is valid UTF-8 for `name.len()` bytes and `reovim_highlight_group_host`
    // is the process-lifetime highlight group host.
    unsafe {
        crate::highlight_group::reovim_syn_name2id_len(
            name.as_ptr(),
            name.len(),
            &raw const crate::highlight_group::retired::reovim_highlight_group_host,
        )
    }
}

/// Allocates a NUL-terminated copy of `s` with the editor allocator.
///
/// # Safety
/// Must be called with the editor allocation host initialized.
unsafe fn alloc_cstr(s: &str) -> *mut u8 {
    let alloc = &raw const crate::foundations::memory_retired::reovim_allocation_host;
    let bytes = s.as_bytes();
    // SAFETY: `alloc` is the process-lifetime allocation host; allocation is `bytes.len() + 1`
    // bytes so copying `bytes` and writing the trailing NUL stays strictly in bounds.
    unsafe {
        let buf = crate::allocation::reovim_xmalloc(bytes.len() + 1, alloc).cast::<u8>();
        if !bytes.is_empty() {
            ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len());
        }
        *buf.add(bytes.len()) = 0;
        buf
    }
}

/// Applies a pure-Rust [`RenderPlan`] to a live Neovim buffer via native extmarks.
///
/// Clears all existing extmarks in `ns_id` first, then emits signs, underlines,
/// virtual text, and virtual lines.
///
/// # Safety
/// `buf_ptr` must be null (no-op) or a valid pointer to a live native `buf_T` with
/// initialized extmark, decoration, highlight-group, sign, and allocation hosts.
pub unsafe fn apply_render_plan_extmarks(
    buf_ptr: *mut c_void,
    ns_id: NamespaceId,
    plan: &RenderPlan,
) {
    if buf_ptr.is_null() {
        return;
    }

    // SAFETY: Caller guarantees `buf_ptr` is a live `buf_T` with initialized extmark host.
    unsafe {
        crate::extmark::extmark_clear(buf_ptr, ns_id, 0, 0, i32::MAX, i32::MAX);
    }

    let decor_host = (&raw const crate::decoration_retired::reovim_decoration_host)
        .cast::<crate::decoration::DecorationHost>();
    let alloc_host = &raw const crate::foundations::memory_retired::reovim_allocation_host;

    // 1. Signs
    for sign in &plan.signs {
        // SAFETY: `decor_host` and `buf_ptr` are valid live native hosts per function contract.
        unsafe {
            let mut sh = crate::decoration::SignHighlight {
                flags: 1,
                priority: sign.priority,
                highlight: resolve_hl_id(sign.hl_group),
                text: [0; 2],
                sign_name: ptr::null_mut(),
                sign_add_id: 0,
                number_highlight: 0,
                line_highlight: 0,
                cursorline_highlight: 0,
                next: u32::MAX,
                url: ptr::null(),
            };
            let mut text_buf = Vec::with_capacity(sign.text.len() + 1);
            text_buf.extend_from_slice(sign.text.as_bytes());
            text_buf.push(0);
            let _ = crate::signs::abi::reovim_sign_init_sign_text(
                ptr::null_mut(),
                sh.text.as_mut_ptr(),
                text_buf.as_mut_ptr(),
                (*decor_host).signs(),
            );
            let flags: u16 = if sh.text[0] != 0 { 1 << 9 } else { 0 };
            let index = crate::decoration::reovim_decor_put_sh(sh, decor_host);
            let decor = crate::decoration::InlineDecoration {
                ext: true,
                data: crate::decoration::InlineData {
                    ext: crate::decoration::ExtDecoration {
                        sign_index: index,
                        virtual_text: ptr::null_mut(),
                    },
                },
            };
            crate::extmark::extmark_set(
                buf_ptr,
                ns_id,
                ptr::null_mut(),
                sign.lnum as i32,
                0,
                -1,
                -1,
                decor,
                flags,
                true,
                false,
                true,
                false,
                ptr::null_mut(),
            );
        }
    }

    // 2. Underlines & tag highlights
    for span in &plan.underlines {
        // SAFETY: `buf_ptr` and highlight host are live per function contract.
        unsafe {
            let hl = resolve_hl_id(span.hl_group);
            if hl <= 0 {
                continue;
            }
            let decor = crate::decoration::InlineDecoration {
                ext: false,
                data: crate::decoration::InlineData {
                    highlight: crate::decoration::InlineHighlight {
                        flags: 0,
                        priority: 0x1000,
                        highlight: hl,
                        conceal_char: 0,
                    },
                },
            };
            // Mirror Neovim's `vim.hl.range` on zero-width diagnostic spans (e.g. `lua_ls`
            // `miss-name` where `lnum == end_lnum && col == end_col`): widen by 1 byte so the
            // underline extmark covers the character at `col` instead of being invisible.
            let end_col = if span.end_lnum == span.lnum && span.end_col <= span.col {
                span.col.saturating_add(1)
            } else {
                span.end_col
            };
            crate::extmark::extmark_set(
                buf_ptr,
                ns_id,
                ptr::null_mut(),
                span.lnum as i32,
                span.col as i32,
                span.end_lnum as i32,
                end_col as i32,
                decor,
                1 << 8,
                true,
                false,
                true,
                false,
                ptr::null_mut(),
            );
        }
    }

    // 3. Virtual text (EOL)
    for vt_line in &plan.virtual_text {
        if vt_line.chunks.is_empty() {
            continue;
        }
        // SAFETY: `buf_ptr`, `alloc_host`, and `decor_host` are live; allocated `VirtChunk`
        // array and strings transfer ownership into the native extmark decoration.
        unsafe {
            let count = vt_line.chunks.len();
            let items = crate::allocation::reovim_xmalloc(
                count * mem::size_of::<crate::decoration::VirtChunk>(),
                alloc_host,
            )
            .cast::<crate::decoration::VirtChunk>();
            for (i, chunk) in vt_line.chunks.iter().enumerate() {
                let hl = resolve_hl_id(chunk.hl_group);
                items.add(i).write(crate::decoration::VirtChunk {
                    text: alloc_cstr(&chunk.text),
                    highlight: if hl > 0 { hl } else { -1 },
                });
            }
            let mut vt: crate::decoration::VirtText = mem::zeroed();
            vt.priority = 0x1000;
            vt.position = 0; // eol
            vt.data = crate::decoration::VirtData {
                text: crate::decoration::NativeVec {
                    size: count,
                    capacity: count,
                    items,
                },
            };
            let vt_ptr = crate::decoration_lifecycle::reovim_decor_put_vt(vt, ptr::null_mut());
            let decor = crate::decoration::InlineDecoration {
                ext: true,
                data: crate::decoration::InlineData {
                    ext: crate::decoration::ExtDecoration {
                        sign_index: u32::MAX,
                        virtual_text: vt_ptr,
                    },
                },
            };
            crate::extmark::extmark_set(
                buf_ptr,
                ns_id,
                ptr::null_mut(),
                vt_line.lnum as i32,
                0,
                -1,
                -1,
                decor,
                0,
                true,
                false,
                true,
                false,
                ptr::null_mut(),
            );
        }
    }

    // 4. Virtual lines
    for vl_entry in &plan.virtual_lines {
        // SAFETY: `buf_ptr`, `alloc_host`, and `decor_host` are live; allocated `VirtLine`
        // and `VirtChunk` buffers transfer ownership into the native extmark decoration.
        unsafe {
            let chunk_ptr = crate::allocation::reovim_xmalloc(
                mem::size_of::<crate::decoration::VirtChunk>(),
                alloc_host,
            )
            .cast::<crate::decoration::VirtChunk>();
            let hl = resolve_hl_id(vl_entry.hl_group);
            chunk_ptr.write(crate::decoration::VirtChunk {
                text: alloc_cstr(&vl_entry.text),
                highlight: if hl > 0 { hl } else { -1 },
            });
            let line_ptr = crate::allocation::reovim_xmalloc(
                mem::size_of::<crate::decoration::VirtLine>(),
                alloc_host,
            )
            .cast::<crate::decoration::VirtLine>();
            line_ptr.write(crate::decoration::VirtLine {
                line: crate::decoration::NativeVec {
                    size: 1,
                    capacity: 1,
                    items: chunk_ptr,
                },
                flags: 0,
            });
            let mut vl: crate::decoration::VirtText = mem::zeroed();
            vl.flags = 1; // virtual lines
            vl.priority = 0x1000;
            vl.data = crate::decoration::VirtData {
                lines: crate::decoration::NativeVec {
                    size: 1,
                    capacity: 1,
                    items: line_ptr,
                },
            };
            let vl_ptr = crate::decoration_lifecycle::reovim_decor_put_vt(vl, ptr::null_mut());
            let decor = crate::decoration::InlineDecoration {
                ext: true,
                data: crate::decoration::InlineData {
                    ext: crate::decoration::ExtDecoration {
                        sign_index: u32::MAX,
                        virtual_text: vl_ptr,
                    },
                },
            };
            crate::extmark::extmark_set(
                buf_ptr,
                ns_id,
                ptr::null_mut(),
                vl_entry.lnum as i32,
                0,
                -1,
                -1,
                decor,
                1 << 11,
                true,
                false,
                true,
                false,
                ptr::null_mut(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime_rs::diagnostic::{
        self, SeverityFilter, SignsConfig, UnderlineConfig, VirtualLinesConfig, VirtualTextConfig,
    };

    #[test]
    fn clamps_out_of_range_lines_f5() {
        let mut d = Diagnostic::new(1, 50, 3, Severity::Error, "stale line");
        d.end_lnum = 60;
        d.end_col = 8;
        let cfg = DiagnosticConfig {
            virtual_text: Some(VirtualTextConfig::default()),
            virtual_lines: Some(VirtualLinesConfig::default()),
            ..DiagnosticConfig::default()
        };

        let plan = build_render_plan(&[d], 10, &cfg);
        assert_eq!(plan.signs.len(), 1);
        assert_eq!(plan.signs[0].lnum, 9);
        assert_eq!(plan.underlines.len(), 1);
        assert_eq!(plan.underlines[0].lnum, 9);
        assert_eq!(plan.underlines[0].end_lnum, 9);
        assert_eq!(plan.underlines[0].col, 3);
        assert_eq!(plan.underlines[0].end_col, 8);
        assert_eq!(plan.virtual_text[0].lnum, 9);
        assert_eq!(plan.virtual_lines[0].lnum, 9);

        // Empty buffer clamps to line 0 without panicking.
        let zero_plan = build_render_plan(
            &[Diagnostic::new(1, 7, 0, Severity::Warn, "empty buf")],
            0,
            &cfg,
        );
        assert_eq!(zero_plan.signs[0].lnum, 0);
        assert_eq!(zero_plan.underlines[0].lnum, 0);
    }

    #[test]
    fn signs_preserve_order_and_respect_severity_sort_and_priority() {
        let diags = vec![
            Diagnostic::new(1, 2, 0, Severity::Error, "error"),
            Diagnostic::new(1, 2, 4, Severity::Warn, "warn"),
            Diagnostic::new(1, 5, 0, Severity::Info, "info"),
            Diagnostic::new(1, 5, 2, Severity::Hint, "hint"),
        ];
        let signs_cfg = SignsConfig {
            priority: 25,
            text: ["!".into(), "?".into(), "i".into(), "h".into()],
            ..SignsConfig::default()
        };

        // 1. Default (`severity_sort = Disabled`): input order preserved, uniform base priority.
        //    Extmark IDs increase in emission order, so the last diagnostic on line 2 (Warn) wins.
        let cfg_default = DiagnosticConfig {
            signs: Some(signs_cfg.clone()),
            underline: None,
            severity_sort: SeveritySort::Disabled,
            ..DiagnosticConfig::default()
        };
        let plan = build_render_plan(&diags, 20, &cfg_default);
        assert_eq!(plan.signs.len(), 4);
        assert_eq!(
            plan.signs
                .iter()
                .map(|s| (s.lnum, s.severity, s.text.as_str(), s.priority))
                .collect::<Vec<_>>(),
            vec![
                (2, Severity::Error, "!", 25),
                (2, Severity::Warn, "?", 25),
                (5, Severity::Info, "i", 25),
                (5, Severity::Hint, "h", 25),
            ]
        );

        // 2. `severity_sort = Ascending` (`true`): Error gets highest priority (base + 3).
        let cfg_asc = DiagnosticConfig {
            signs: Some(signs_cfg.clone()),
            underline: None,
            severity_sort: SeveritySort::Ascending,
            ..DiagnosticConfig::default()
        };
        let plan_asc = build_render_plan(&diags, 20, &cfg_asc);
        assert_eq!(
            plan_asc
                .signs
                .iter()
                .map(|s| (s.lnum, s.severity, s.priority))
                .collect::<Vec<_>>(),
            vec![
                (5, Severity::Hint, 25),
                (5, Severity::Info, 26),
                (2, Severity::Warn, 27),
                (2, Severity::Error, 28),
            ]
        );

        // 3. `severity_sort = Descending` (`{ reverse = true }`): Hint gets highest priority (base + 3).
        let cfg_desc = DiagnosticConfig {
            signs: Some(signs_cfg),
            underline: None,
            severity_sort: SeveritySort::Descending,
            ..DiagnosticConfig::default()
        };
        let plan_desc = build_render_plan(&diags, 20, &cfg_desc);
        assert_eq!(
            plan_desc
                .signs
                .iter()
                .map(|s| (s.lnum, s.severity, s.priority))
                .collect::<Vec<_>>(),
            vec![
                (2, Severity::Error, 25),
                (2, Severity::Warn, 26),
                (5, Severity::Info, 27),
                (5, Severity::Hint, 28),
            ]
        );
    }

    #[test]
    fn underline_emits_unnecessary_and_deprecated_tag_spans() {
        let mut d = Diagnostic::new(1, 3, 2, Severity::Warn, "unused deprecated");
        d.end_col = 10;
        d.tags.unnecessary = true;
        d.tags.deprecated = true;

        let cfg = DiagnosticConfig {
            signs: None,
            underline: Some(UnderlineConfig { severity: None }),
            ..DiagnosticConfig::default()
        };

        let plan = build_render_plan(&[d], 10, &cfg);
        assert_eq!(plan.underlines.len(), 3);
        assert_eq!(plan.underlines[0].hl_group, "DiagnosticUnderlineWarn");
        assert_eq!(plan.underlines[1].hl_group, "DiagnosticUnnecessary");
        assert_eq!(plan.underlines[2].hl_group, "DiagnosticDeprecated");
        for span in &plan.underlines {
            assert_eq!(
                (span.lnum, span.col, span.end_lnum, span.end_col),
                (3, 2, 3, 10)
            );
        }
    }

    #[test]
    fn virtual_text_groups_per_line_and_formats_options() {
        let mut d1 = Diagnostic::new(1, 4, 0, Severity::Error, "first line\nsecond line");
        d1.source = Some("rustc".into());
        let mut d2 = Diagnostic::new(1, 4, 5, Severity::Warn, "shadowed");
        d2.source = Some("clippy".into());
        let d3 = Diagnostic::new(1, 1, 0, Severity::Info, "earlier");

        let cfg = DiagnosticConfig {
            signs: None,
            underline: None,
            virtual_text: Some(VirtualTextConfig {
                severity: None,
                spacing: 2,
                prefix: "●".into(),
                suffix: "!".into(),
                source: true,
                current_line: false,
            }),
            ..DiagnosticConfig::default()
        };

        let plan = build_render_plan(&[d1, d2, d3], 10, &cfg);
        assert_eq!(plan.virtual_text.len(), 2);

        // Line 1 (BTreeMap order)
        assert_eq!(plan.virtual_text[0].lnum, 1);
        assert_eq!(plan.virtual_text[0].chunks.len(), 2);
        assert_eq!(plan.virtual_text[0].chunks[0].text, "  ");
        assert_eq!(plan.virtual_text[0].chunks[0].hl_group, "");
        assert_eq!(plan.virtual_text[0].chunks[1].text, "● earlier!");
        assert_eq!(
            plan.virtual_text[0].chunks[1].hl_group,
            "DiagnosticVirtualTextInfo"
        );

        // Line 4 (two grouped diagnostics)
        assert_eq!(plan.virtual_text[1].lnum, 4);
        assert_eq!(plan.virtual_text[1].chunks.len(), 3);
        assert_eq!(plan.virtual_text[1].chunks[0].text, "  ");
        assert_eq!(plan.virtual_text[1].chunks[1].text, "● rustc: first line!");
        assert_eq!(
            plan.virtual_text[1].chunks[1].hl_group,
            "DiagnosticVirtualTextError"
        );
        assert_eq!(plan.virtual_text[1].chunks[2].text, " ● clippy: shadowed!");
        assert_eq!(
            plan.virtual_text[1].chunks[2].hl_group,
            "DiagnosticVirtualTextWarn"
        );
    }

    #[test]
    fn virtual_lines_and_severity_filtering() {
        let diags = vec![
            Diagnostic::new(1, 0, 1, Severity::Error, "err"),
            Diagnostic::new(1, 1, 2, Severity::Warn, "warn"),
            Diagnostic::new(1, 2, 3, Severity::Hint, "hint"),
        ];
        let min_warn = Some(SeverityFilter::Range {
            min: Some(Severity::Warn),
            max: None,
        });
        let cfg = DiagnosticConfig {
            signs: Some(SignsConfig {
                severity: Some(SeverityFilter::Exact(Severity::Error)),
                ..SignsConfig::default()
            }),
            underline: Some(UnderlineConfig { severity: min_warn }),
            virtual_text: Some(VirtualTextConfig {
                severity: min_warn,
                ..VirtualTextConfig::default()
            }),
            virtual_lines: Some(VirtualLinesConfig {
                severity: min_warn,
                current_line: false,
            }),
            ..DiagnosticConfig::default()
        };

        let plan = build_render_plan(&diags, 10, &cfg);
        assert_eq!(plan.signs.len(), 1);
        assert_eq!(plan.signs[0].severity, Severity::Error);
        assert_eq!(plan.underlines.len(), 2);
        assert_eq!(plan.virtual_text.len(), 2);
        assert_eq!(plan.virtual_lines.len(), 2);
        assert_eq!(
            plan.virtual_lines[0].hl_group,
            "DiagnosticVirtualLinesError"
        );
        assert_eq!(plan.virtual_lines[1].hl_group, "DiagnosticVirtualLinesWarn");
    }

    #[test]
    fn show_respects_disabled_state_and_hide() {
        diagnostic::reset(None, None);
        diagnostic::enable(true, EnableFilter::default());
        let ns = 500;
        let buf = 9;
        diagnostic::set(
            ns,
            buf,
            vec![Diagnostic::new(buf, 1, 0, Severity::Error, "boom")],
        );

        let active = show(ns, buf, 10, None);
        assert!(!active.is_empty());
        assert!(!is_hidden(ns, buf));

        hide(Some(ns), Some(buf));
        assert!(is_hidden(ns, buf));

        // show un-hides when enabled
        let shown_again = show(ns, buf, 10, None);
        assert!(!shown_again.is_empty());
        assert!(!is_hidden(ns, buf));

        // Disabled state returns empty plan
        diagnostic::enable(
            false,
            EnableFilter {
                bufnr: Some(buf),
                ns_id: Some(ns),
            },
        );
        let disabled_plan = show(ns, buf, 10, None);
        assert!(disabled_plan.is_empty());

        diagnostic::enable(true, EnableFilter::default());
        diagnostic::reset(None, None);
    }
}
