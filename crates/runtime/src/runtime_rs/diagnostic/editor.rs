//! Editor-integrated entry points for `runtime_rs::diagnostic` (E-13).
//!
//! Connects the pure-Rust store (`mod.rs`) and render planner (`render.rs`) to
//! live editor buffers: applies extmarks (signs, underlines, virtual text,
//! virtual lines) and emits the upstream `DiagnosticChanged` autocmd with
//! `{ diagnostics = [...] }`.

use std::cell::RefCell;
use std::collections::BTreeSet;
#[cfg(not(test))]
use std::ffi::{CString, c_void};
#[cfg(not(test))]
use std::ptr;

#[cfg(not(test))]
use super::render::{apply_render_plan_extmarks, show};
use super::{
    BufHandle, Diagnostic, DiagnosticConfig, EnableFilter, GetOpts, NamespaceId, get, reset,
    set_with_opts,
};

/// Upstream `EVENT_DIAGNOSTICCHANGED` enum value (`crates/core/src/autocmd/retired.rs:230`).
const EVENT_DIAGNOSTICCHANGED: i32 = 42;

/// Upstream `AUGROUP_ALL` sentinel (`-3`) used by `apply_autocmds_group`.
const AUGROUP_ALL: i32 = -3;

/// `ApiObject` type tags matching `ObjectType` in `api/private/defs.h`.
#[cfg(not(test))]
mod obj_kind {
    pub(super) const INTEGER: i32 = 2;
    pub(super) const STRING: i32 = 4;
    pub(super) const ARRAY: i32 = 5;
    pub(super) const DICT: i32 = 6;
}

/// Pure-Rust representation of a `DiagnosticChanged` autocmd emission (for testing).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticChangedEvent {
    pub bufnr: BufHandle,
    pub count: usize,
}

#[cfg(not(test))]
unsafe fn find_buffer_ptr(bufnr: BufHandle) -> *mut c_void {
    // SAFETY: `curbuf` is an 8-byte aligned pointer slot; null only in headless unit-test binaries.
    if unsafe { *(&raw const crate::startup::globals_retired::curbuf).cast::<*mut c_void>() }
        .is_null()
    {
        return ptr::null_mut();
    }
    let mut err = crate::decoration::ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: `reovim_api_helpers_host` is the process-lifetime API host; `err` is valid.
    unsafe {
        crate::api::helpers::reovim_api_find_buffer_by_handle(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            bufnr,
            (&raw mut err).cast(),
        )
    }
}

#[cfg(not(test))]
unsafe fn buffer_line_count(bufnr: BufHandle) -> u32 {
    let mut err = crate::decoration::ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: `err` is a valid stack `ApiError`; negative/error returns clamp to 0.
    let n = unsafe { crate::api::buffer::entry_nvim_buf_line_count(bufnr, (&raw mut err).cast()) };
    if err.kind != -1 || n <= 0 {
        0
    } else {
        u32::try_from(n).unwrap_or(u32::MAX)
    }
}

#[cfg(not(test))]
fn make_api_str(s: &CString) -> crate::decoration::ApiString {
    crate::decoration::ApiString {
        data: s.as_ptr().cast_mut().cast::<u8>(),
        size: s.as_bytes().len(),
    }
}

#[cfg(not(test))]
fn make_int_obj(v: i64) -> crate::decoration::ApiObject {
    crate::decoration::ApiObject {
        kind: obj_kind::INTEGER,
        data: crate::decoration::ApiData { integer: v },
    }
}

#[cfg(not(test))]
fn make_str_obj(s: &CString) -> crate::decoration::ApiObject {
    crate::decoration::ApiObject {
        kind: obj_kind::STRING,
        data: crate::decoration::ApiData {
            string: make_api_str(s),
        },
    }
}

/// Emits `DiagnosticChanged` on `buf_ptr` with stack-backed `data = { diagnostics = [...] }`.
///
/// Keeping all `CString`, `ApiPair`, and `ApiObject` buffers owned on the Rust stack
/// for the duration of `apply_autocmds_group` avoids heap leaks and avoids linking
/// Lua-coupled `api_free_object`.
#[cfg(not(test))]
unsafe fn emit_diagnostic_changed(buf_ptr: *mut c_void, items: &[Diagnostic]) {
    if buf_ptr.is_null() {
        return;
    }

    // Static key strings kept alive across the call.
    let k_diagnostics = CString::new("diagnostics").unwrap();
    let k_bufnr = CString::new("bufnr").unwrap();
    let k_lnum = CString::new("lnum").unwrap();
    let k_end_lnum = CString::new("end_lnum").unwrap();
    let k_col = CString::new("col").unwrap();
    let k_end_col = CString::new("end_col").unwrap();
    let k_severity = CString::new("severity").unwrap();
    let k_message = CString::new("message").unwrap();
    let k_source = CString::new("source").unwrap();
    let k_namespace = CString::new("namespace").unwrap();

    // Pre-allocate string storage so pointers remain stable while building dicts.
    let mut owned_strings: Vec<CString> = Vec::with_capacity(items.len() * 2);
    let mut per_item_pairs: Vec<Vec<crate::decoration::ApiPair>> = Vec::with_capacity(items.len());

    for d in items {
        let msg_idx = owned_strings.len();
        owned_strings.push(CString::new(d.message.replace('\0', "")).unwrap_or_default());
        let src_idx = d.source.as_deref().map(|s| {
            let idx = owned_strings.len();
            owned_strings.push(CString::new(s.replace('\0', "")).unwrap_or_default());
            idx
        });
        // Defer writing string pointers until `owned_strings` will no longer reallocate.
        let _ = (msg_idx, src_idx);
    }

    let mut str_cursor = 0usize;
    for d in items {
        let msg_c = &owned_strings[str_cursor];
        str_cursor += 1;
        let src_c = if d.source.is_some() {
            let s = &owned_strings[str_cursor];
            str_cursor += 1;
            Some(s)
        } else {
            None
        };

        let mut pairs = Vec::with_capacity(9);
        pairs.push(crate::decoration::ApiPair {
            key: make_api_str(&k_bufnr),
            value: make_int_obj(i64::from(d.bufnr)),
        });
        pairs.push(crate::decoration::ApiPair {
            key: make_api_str(&k_lnum),
            value: make_int_obj(i64::from(d.lnum)),
        });
        pairs.push(crate::decoration::ApiPair {
            key: make_api_str(&k_end_lnum),
            value: make_int_obj(i64::from(d.end_lnum)),
        });
        pairs.push(crate::decoration::ApiPair {
            key: make_api_str(&k_col),
            value: make_int_obj(i64::from(d.col)),
        });
        pairs.push(crate::decoration::ApiPair {
            key: make_api_str(&k_end_col),
            value: make_int_obj(i64::from(d.end_col)),
        });
        pairs.push(crate::decoration::ApiPair {
            key: make_api_str(&k_severity),
            value: make_int_obj(i64::from(d.severity as u8)),
        });
        pairs.push(crate::decoration::ApiPair {
            key: make_api_str(&k_message),
            value: make_str_obj(msg_c),
        });
        pairs.push(crate::decoration::ApiPair {
            key: make_api_str(&k_namespace),
            value: make_int_obj(i64::from(d.namespace)),
        });
        if let Some(sc) = src_c {
            pairs.push(crate::decoration::ApiPair {
                key: make_api_str(&k_source),
                value: make_str_obj(sc),
            });
        }
        per_item_pairs.push(pairs);
    }

    let mut diag_objs: Vec<crate::decoration::ApiObject> = per_item_pairs
        .iter_mut()
        .map(|pairs| crate::decoration::ApiObject {
            kind: obj_kind::DICT,
            data: crate::decoration::ApiData {
                dict: crate::decoration::ApiDict {
                    size: pairs.len(),
                    capacity: pairs.len(),
                    items: pairs.as_mut_ptr(),
                },
            },
        })
        .collect();

    let mut top_pair = [crate::decoration::ApiPair {
        key: make_api_str(&k_diagnostics),
        value: crate::decoration::ApiObject {
            kind: obj_kind::ARRAY,
            data: crate::decoration::ApiData {
                array: crate::decoration::ApiArray {
                    size: diag_objs.len(),
                    capacity: diag_objs.len(),
                    items: diag_objs.as_mut_ptr(),
                },
            },
        },
    }];

    let mut data = crate::decoration::ApiObject {
        kind: obj_kind::DICT,
        data: crate::decoration::ApiData {
            dict: crate::decoration::ApiDict {
                size: top_pair.len(),
                capacity: top_pair.len(),
                items: top_pair.as_mut_ptr(),
            },
        },
    };

    // SAFETY: `buf_ptr` is a live `buf_T`, and `data` (along with all backing slices
    // and `CString`s) stays pinned on the stack for the entire `apply_autocmds_group` call.
    unsafe {
        crate::autocmd::retired::apply_autocmds_group(
            EVENT_DIAGNOSTICCHANGED,
            ptr::null_mut(),
            ptr::null_mut(),
            true,
            AUGROUP_ALL,
            buf_ptr,
            ptr::null_mut(),
            &raw mut data,
        );
        // Mirror Neovim's `nvim.diagnostic.status` augroup (`nvim__redraw({buf, statusline=true})`):
        // redraw statuslines directly on windows displaying `buf_ptr` without calling
        // `reovim_status_redraw_buf`, so a focused floating window (`w_status_height == 0`)
        // never gets `redraw_cmdline` / `must_redraw` dirtied.
        let screen = crate::host_tables::screen();
        if !screen.is_null() {
            let s = &*screen;
            let saved_lazy = *s.lazyredraw();
            let saved_disabled = *s.redrawing_disabled();
            *s.redrawing_disabled() = 0;
            *s.lazyredraw().cast_mut() = 0;
            if crate::screen::redraw_buf_statuslines_now(buf_ptr, screen) {
                let ui = crate::host_tables::ui();
                if !ui.is_null() {
                    crate::ui::reovim_ui_flush(ui);
                }
            }
            *s.redrawing_disabled() = saved_disabled;
            *s.lazyredraw().cast_mut() = saved_lazy;
        }
    }
}

thread_local! {
    /// Diagnostics deferred during Insert mode when `update_in_insert` is `false`.
    static DEFERRED_INSERT_SHOWS: RefCell<BTreeSet<(NamespaceId, BufHandle)>> =
        const { RefCell::new(BTreeSet::new()) };
}

#[cfg(not(test))]
unsafe fn is_insert_mode() -> bool {
    // SAFETY: `curbuf` is an 8-byte aligned pointer slot; null only in headless unit-test binaries.
    if unsafe { *(&raw const crate::startup::globals_retired::curbuf).cast::<*mut c_void>() }
        .is_null()
    {
        return false;
    }
    let mut buf = [0u8; 16];
    // SAFETY: `host_tables::state` returns the process state host; `buf` has 16 bytes (>= `MODE_CAPACITY`).
    unsafe {
        let state = crate::input::hosts::state();
        if state.is_null() {
            return false;
        }
        crate::input::state::reovim_get_mode(buf.as_mut_ptr(), state);
    }
    buf[0] == b'i'
}

/// Flushes diagnostic displays deferred during Insert mode (called on `InsertLeave`).
pub fn flush_deferred_insert_shows() {
    let pending: Vec<(NamespaceId, BufHandle)> = DEFERRED_INSERT_SHOWS.with(|cell| {
        let mut set = cell.borrow_mut();
        let items: Vec<_> = set.iter().copied().collect();
        set.clear();
        items
    });
    for (namespace, bufnr) in pending {
        apply_show_in_editor(namespace, bufnr, None);
    }
}

fn apply_show_in_editor(namespace: NamespaceId, bufnr: BufHandle, opts: Option<&DiagnosticConfig>) {
    #[cfg(not(test))]
    // SAFETY: `find_buffer_ptr` returns null or a valid live `buf_T`; `apply_render_plan_extmarks`
    // is a no-op on null and requires initialized native hosts.
    unsafe {
        let buf_ptr = find_buffer_ptr(bufnr);
        if buf_ptr.is_null() {
            return;
        }
        let line_count = buffer_line_count(bufnr);
        let plan = show(namespace, bufnr, line_count, opts);
        apply_render_plan_extmarks(buf_ptr, namespace, &plan);
    }
    #[cfg(test)]
    {
        let _ = (namespace, bufnr, opts);
    }
}

/// Applies the diagnostic display plan for `(namespace, bufnr)` to the live editor buffer (E-13).
/// When `update_in_insert` is `false` (the default) and the editor is in Insert mode, display is
/// deferred until `InsertLeave`, matching Neovim's `vim.diagnostic.show`.
pub fn show_in_editor(namespace: NamespaceId, bufnr: BufHandle, opts: Option<&DiagnosticConfig>) {
    let update_in_insert = opts
        .map(|cfg| cfg.update_in_insert)
        .unwrap_or_else(|| super::config(None, Some(namespace)).update_in_insert);
    #[cfg(not(test))]
    // SAFETY: `is_insert_mode` checks for a non-null state host and writes into a stack buffer.
    if !update_in_insert && unsafe { is_insert_mode() } {
        DEFERRED_INSERT_SHOWS.with(|cell| {
            cell.borrow_mut().insert((namespace, bufnr));
        });
        return;
    }
    let _ = update_in_insert;
    DEFERRED_INSERT_SHOWS.with(|cell| {
        cell.borrow_mut().remove(&(namespace, bufnr));
    });
    apply_show_in_editor(namespace, bufnr, opts);
}

/// Stores diagnostics for `(namespace, bufnr)`, applies the display plan to the editor,
/// and emits `DiagnosticChanged` with the stored diagnostics (E-13).
pub fn set_in_editor(
    namespace: NamespaceId,
    bufnr: BufHandle,
    diagnostics: Vec<Diagnostic>,
    opts: Option<&DiagnosticConfig>,
) -> DiagnosticChangedEvent {
    set_with_opts(namespace, bufnr, diagnostics, opts);
    show_in_editor(namespace, bufnr, opts);

    let stored = get(
        Some(bufnr),
        &GetOpts {
            namespace: Some(namespace),
            ..GetOpts::default()
        },
    );

    #[cfg(not(test))]
    // SAFETY: `find_buffer_ptr` returns null or a live `buf_T`; `emit_diagnostic_changed`
    // is a no-op on null.
    unsafe {
        let buf_ptr = find_buffer_ptr(bufnr);
        emit_diagnostic_changed(buf_ptr, &stored);
    }

    DiagnosticChangedEvent {
        bufnr,
        count: stored.len(),
    }
}

/// Upstream `vim.diagnostic.enable`: sets the flag, then shows (`enabled`) or hides the
/// diagnostics `filter` covers, so the screen follows at once.
pub fn enable_in_editor(enabled: bool, filter: EnableFilter) {
    if !super::enable(enabled, filter) {
        return;
    }
    if enabled {
        for (ns, buf) in super::occupied_pairs(filter.ns_id, filter.bufnr) {
            show_in_editor(ns, buf, None);
        }
    } else {
        hide_in_editor(filter.ns_id, filter.bufnr);
    }
}

/// Clears diagnostic extmarks for `(namespace, bufnr)` without deleting stored diagnostics.
pub fn hide_in_editor(namespace: Option<NamespaceId>, bufnr: Option<BufHandle>) {
    let mut affected_pairs = super::occupied_pairs(namespace, bufnr);
    if let (Some(ns), Some(buf)) = (namespace, bufnr) {
        affected_pairs.insert((ns, buf));
    }

    DEFERRED_INSERT_SHOWS.with(|cell| {
        cell.borrow_mut().retain(|&(ns, buf)| {
            !(namespace.is_none_or(|n| n == ns) && bufnr.is_none_or(|b| b == buf))
        });
    });

    #[cfg(not(test))]
    // SAFETY: `find_buffer_ptr` returns null or a live `buf_T`; `extmark_clear` operates
    // only on non-null live buffers.
    unsafe {
        for &(ns, buf) in &affected_pairs {
            let buf_ptr = find_buffer_ptr(buf);
            if !buf_ptr.is_null() {
                crate::extmark::extmark_clear(buf_ptr, ns, 0, 0, i32::MAX, i32::MAX);
            }
        }
    }
    #[cfg(test)]
    {
        let _ = affected_pairs;
    }
}

/// Clears diagnostics matching `(namespace, bufnr)`, clears their extmarks in the editor,
/// and emits `DiagnosticChanged` with an empty list for each affected buffer (E-13).
pub fn reset_in_editor(
    namespace: Option<NamespaceId>,
    bufnr: Option<BufHandle>,
) -> Vec<DiagnosticChangedEvent> {
    let mut affected_pairs = super::occupied_pairs(namespace, bufnr);
    let mut affected_bufs: BTreeSet<BufHandle> =
        affected_pairs.iter().map(|&(_, buf)| buf).collect();
    if let (Some(ns), Some(buf)) = (namespace, bufnr) {
        affected_pairs.insert((ns, buf));
        affected_bufs.insert(buf);
    }

    reset(namespace, bufnr);

    #[cfg(not(test))]
    // SAFETY: `find_buffer_ptr` returns null or a live `buf_T`; `extmark_clear` and
    // `emit_diagnostic_changed` operate only on non-null live buffers.
    unsafe {
        for &(ns, buf) in &affected_pairs {
            let buf_ptr = find_buffer_ptr(buf);
            if !buf_ptr.is_null() {
                crate::extmark::extmark_clear(buf_ptr, ns, 0, 0, i32::MAX, i32::MAX);
            }
        }
        for &buf in &affected_bufs {
            let buf_ptr = find_buffer_ptr(buf);
            emit_diagnostic_changed(buf_ptr, &[]);
        }
    }

    affected_bufs
        .into_iter()
        .map(|buf| DiagnosticChangedEvent {
            bufnr: buf,
            count: 0,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime_rs::diagnostic::Severity;

    #[test]
    fn set_and_reset_in_editor_emit_expected_events() {
        let ns = 8801;
        let buf = 8802;
        reset(Some(ns), Some(buf));

        let ev = set_in_editor(
            ns,
            buf,
            vec![
                Diagnostic::new(buf, 2, 0, Severity::Warn, "w"),
                Diagnostic::new(buf, 1, 0, Severity::Error, "e"),
            ],
            None,
        );
        assert_eq!(
            ev,
            DiagnosticChangedEvent {
                bufnr: buf,
                count: 2
            }
        );

        let reset_evs = reset_in_editor(Some(ns), Some(buf));
        assert_eq!(
            reset_evs,
            vec![DiagnosticChangedEvent {
                bufnr: buf,
                count: 0
            }]
        );
        assert!(
            get(
                Some(buf),
                &GetOpts {
                    namespace: Some(ns),
                    ..GetOpts::default()
                },
            )
            .is_empty()
        );
    }
}
