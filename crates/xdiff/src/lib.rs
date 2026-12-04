// Pure-Rust port of LibXDiff (Git v2.33.0 + Neovim patches, `upstream/neovim/src/xdiff/`).
//
// LibXDiff by Davide Libenzi ( File Differential Library )
// Copyright (C) 2003  Davide Libenzi
//
// This library is free software; you can redistribute it and/or
// modify it under the terms of the GNU Lesser General Public
// License as published by the Free Software Foundation; either
// version 2.1 of the License, or (at your option) any later version.
//
// This library is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the GNU
// Lesser General Public License for more details.
//
// You should have received a copy of the GNU Lesser General Public
// License along with this library; if not, see
// <http://www.gnu.org/licenses/>.
//
// Davide Libenzi <davidel@xmailserver.org>

#![forbid(unsafe_code)]

mod diffi;
mod emit;
mod histogram;
mod patience;
mod prepare;
mod utils;

/// `xpparam_t.flags` constants matching `xdiff.h`.
pub const XDF_NEED_MINIMAL: u64 = 1 << 0;

pub const XDF_IGNORE_WHITESPACE: u64 = 1 << 1;
pub const XDF_IGNORE_WHITESPACE_CHANGE: u64 = 1 << 2;
pub const XDF_IGNORE_WHITESPACE_AT_EOL: u64 = 1 << 3;
pub const XDF_IGNORE_CR_AT_EOL: u64 = 1 << 4;
pub const XDF_WHITESPACE_FLAGS: u64 = XDF_IGNORE_WHITESPACE
    | XDF_IGNORE_WHITESPACE_CHANGE
    | XDF_IGNORE_WHITESPACE_AT_EOL
    | XDF_IGNORE_CR_AT_EOL;

pub const XDF_IGNORE_BLANK_LINES: u64 = 1 << 7;

pub const XDF_PATIENCE_DIFF: u64 = 1 << 14;
pub const XDF_HISTOGRAM_DIFF: u64 = 1 << 15;
pub const XDF_DIFF_ALGORITHM_MASK: u64 = XDF_PATIENCE_DIFF | XDF_HISTOGRAM_DIFF;

pub const XDF_INDENT_HEURISTIC: u64 = 1 << 23;

/// `xdemitconf_t.flags` constants matching `xdiff.h`.
pub const XDL_EMIT_FUNCNAMES: u64 = 1 << 0;
pub const XDL_EMIT_NO_HUNK_HDR: u64 = 1 << 1;
pub const XDL_EMIT_FUNCCONTEXT: u64 = 1 << 2;

#[inline]
pub(crate) fn diff_alg(flags: u64) -> u64 {
    flags & XDF_DIFF_ALGORITHM_MASK
}

/// Diff algorithm and comparison parameters (`xpparam_t`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Params<'a> {
    pub flags: u64,
    pub anchors: &'a [&'a [u8]],
}

/// Emission configuration (`xdemitconf_t`).
#[derive(Clone, Copy, Debug, Default)]
pub struct EmitConfig {
    pub ctxlen: isize,
    pub interhunkctxlen: isize,
    pub flags: u64,
}

#[derive(Clone, Copy)]
pub(crate) struct XRecord {
    pub start: usize,
    pub size: usize,
    pub ha: u64,
}

pub(crate) struct XdFile<'a> {
    pub data: &'a [u8],
    pub recs: Vec<XRecord>,
    /// Sentinel-padded change flags: length `nrec + 2`, valid line `i` lives at `rchg[(i + 1) as usize]`.
    pub rchg: Vec<u8>,
    pub rindex: Vec<usize>,
    pub nreff: usize,
    pub ha: Vec<u64>,
    pub dstart: usize,
    pub dend: isize,
}

impl<'a> XdFile<'a> {
    #[inline]
    pub fn nrec(&self) -> usize {
        self.recs.len()
    }

    #[inline]
    pub fn rec_bytes(&self, idx: usize) -> &'a [u8] {
        let r = self.recs[idx];
        &self.data[r.start..r.start + r.size]
    }

    #[inline]
    pub fn is_changed(&self, idx: isize) -> bool {
        self.rchg[(idx + 1) as usize] != 0
    }

    #[inline]
    pub fn set_changed(&mut self, idx: isize, val: u8) {
        self.rchg[(idx + 1) as usize] = val;
    }
}

pub(crate) struct XdfEnv<'a> {
    pub xdf1: XdFile<'a>,
    pub xdf2: XdFile<'a>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct XdChange {
    pub i1: isize,
    pub i2: isize,
    pub chg1: isize,
    pub chg2: isize,
    pub ignore: bool,
}

/// Error returned when diffing fails or a callback requests early termination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiffError;

/// Run xdiff and invoke `on_hunk(start_a, count_a, start_b, count_b)` for each hunk.
///
/// Mirrors `xdl_diff` with `xecfg->hunk_func != NULL`. Returning a negative value from
/// `on_hunk` aborts early and returns `Err(DiffError)`.
pub fn diff_hunks<F>(
    a: &[u8],
    b: &[u8],
    params: &Params<'_>,
    cfg: &EmitConfig,
    mut on_hunk: F,
) -> Result<(), DiffError>
where
    F: FnMut(i32, i32, i32, i32) -> i32,
{
    let (xe, script) = diffi::compute_script(a, b, params).map_err(|()| DiffError)?;
    let _ = xe;
    if !script.is_empty() {
        diffi::call_hunk_func(&script, cfg, &mut on_hunk).map_err(|()| DiffError)?;
    }
    Ok(())
}

/// Run xdiff and emit unified diff lines through `on_line(segments)`.
///
/// Mirrors `xdl_diff` with `xecfg->hunk_func == NULL` and `ecb->out_hunk == NULL`.
/// Returning a negative value from `on_line` aborts early and returns `Err(DiffError)`.
pub fn diff_unified<F>(
    a: &[u8],
    b: &[u8],
    params: &Params<'_>,
    cfg: &EmitConfig,
    mut on_line: F,
) -> Result<(), DiffError>
where
    F: FnMut(&[&[u8]]) -> i32,
{
    let (xe, script) = diffi::compute_script(a, b, params).map_err(|()| DiffError)?;
    if !script.is_empty() {
        emit::emit_diff(&xe, &script, cfg, &mut on_line).map_err(|()| DiffError)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_only_whitespace_preserves_utf8_continuation_0xa0() {
        // 'à' is UTF-8 0xC3 0xA0. Under macOS UTF-8 locales, libc isspace(0xA0) is true;
        // xdiff::is_space intentionally matches ASCII whitespace only (Git/glibc behavior).
        for flag in [
            XDF_IGNORE_WHITESPACE,
            XDF_IGNORE_WHITESPACE_CHANGE,
            XDF_IGNORE_WHITESPACE_AT_EOL,
        ] {
            let params = Params {
                flags: flag,
                anchors: &[],
            };
            let mut hunks = Vec::new();
            diff_hunks(
                b"a\xc3\xa0\n",
                b"a\xc3\n",
                &params,
                &EmitConfig::default(),
                |sa, ca, sb, cb| {
                    hunks.push((sa, ca, sb, cb));
                    0
                },
            )
            .unwrap();
            assert_eq!(hunks, vec![(0, 1, 0, 1)], "flag={flag:#x}");
        }
    }

    #[test]
    fn myers_small_and_large_scratch_emit_the_same_edge_changes() {
        for lines in [40, 256] {
            let mut a = String::from("before-first\n");
            let mut b = String::from("after-first\n");
            for i in 1..lines - 1 {
                let line = format!("unchanged-{i}\n");
                a.push_str(&line);
                b.push_str(&line);
            }
            a.push_str("before-last");
            b.push_str("after-last");

            for flags in [0, XDF_NEED_MINIMAL] {
                let params = Params {
                    flags,
                    anchors: &[],
                };
                let mut hunks = Vec::new();
                diff_hunks(
                    a.as_bytes(),
                    b.as_bytes(),
                    &params,
                    &EmitConfig::default(),
                    |sa, ca, sb, cb| {
                        hunks.push((sa, ca, sb, cb));
                        0
                    },
                )
                .unwrap();
                assert_eq!(hunks, [(0, 1, 0, 1), (lines - 1, 1, lines - 1, 1)]);
            }
        }
    }

    #[test]
    fn large_ctxlen_does_not_overflow() {
        let params = Params::default();
        let cfg = EmitConfig {
            ctxlen: isize::MAX / 2 + 1,
            interhunkctxlen: isize::MAX / 2,
            flags: 0,
        };
        let mut hunks = Vec::new();
        diff_hunks(b"a\n", b"b\n", &params, &cfg, |sa, ca, sb, cb| {
            hunks.push((sa, ca, sb, cb));
            0
        })
        .unwrap();
        assert_eq!(hunks, vec![(0, 1, 0, 1)]);
    }
}
