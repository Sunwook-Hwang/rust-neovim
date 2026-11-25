// Pure-Rust port of `upstream/neovim/src/xdiff/xemit.c`.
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

use crate::{
    EmitConfig, XDL_EMIT_NO_HUNK_HDR, XdChange, XdFile, XdfEnv,
    utils::{emit_diffrec, emit_hunk_hdr},
};

fn emit_record<F>(xdf: &XdFile<'_>, ri: isize, pre: &[u8], on_line: &mut F) -> Result<(), ()>
where
    F: FnMut(&[&[u8]]) -> i32,
{
    emit_diffrec(xdf.rec_bytes(ri as usize), pre, on_line)
}

/// Mirror `xdl_get_hunk`: returns `Some((first_idx, last_idx))` (inclusive) in `script`.
pub(crate) fn get_hunk(
    script: &[XdChange],
    mut start: usize,
    cfg: &EmitConfig,
) -> Option<(usize, usize)> {
    let max_common = cfg
        .ctxlen
        .saturating_mul(2)
        .saturating_add(cfg.interhunkctxlen);
    let max_ignorable = cfg.ctxlen;
    let mut ignored: isize = 0;

    // Remove ignorable changes that are too far before other changes.
    let mut xchp = start;
    while xchp < script.len() && script[xchp].ignore {
        let next = xchp + 1;
        if next >= script.len()
            || script[next].i1 - (script[xchp].i1 + script[xchp].chg1) >= max_ignorable
        {
            start = next;
        }
        xchp = next;
    }

    if start >= script.len() {
        return None;
    }

    let mut lxch = start;
    let mut xchp = start;
    let mut xch = start + 1;
    while xch < script.len() {
        let distance = script[xch].i1 - (script[xchp].i1 + script[xchp].chg1);
        if distance > max_common {
            break;
        }
        if distance < max_ignorable && (!script[xch].ignore || lxch == xchp) {
            lxch = xch;
            ignored = 0;
        } else if distance < max_ignorable && script[xch].ignore {
            ignored += script[xch].chg2;
        } else if lxch != xchp
            && script[xch].i1 + ignored - (script[lxch].i1 + script[lxch].chg1) > max_common
        {
            break;
        } else if !script[xch].ignore {
            lxch = xch;
            ignored = 0;
        } else {
            ignored += script[xch].chg2;
        }
        xchp = xch;
        xch += 1;
    }

    Some((start, lxch))
}

pub(crate) fn emit_diff<F>(
    xe: &XdfEnv<'_>,
    script: &[XdChange],
    cfg: &EmitConfig,
    on_line: &mut F,
) -> Result<(), ()>
where
    F: FnMut(&[&[u8]]) -> i32,
{
    let mut idx = 0usize;
    while idx < script.len() {
        let Some((mut xch_i, xche_i)) = get_hunk(script, idx, cfg) else {
            break;
        };
        let xch_first = script[xch_i];
        let xche = script[xche_i];

        let mut s1 = (xch_first.i1 - cfg.ctxlen).max(0);
        let mut s2 = (xch_first.i2 - cfg.ctxlen).max(0);

        let mut lctx = cfg.ctxlen;
        lctx = lctx.min(xe.xdf1.nrec() as isize - (xche.i1 + xche.chg1));
        lctx = lctx.min(xe.xdf2.nrec() as isize - (xche.i2 + xche.chg2));

        let e1 = xche.i1 + xche.chg1 + lctx;
        let e2 = xche.i2 + xche.chg2 + lctx;

        if (cfg.flags & XDL_EMIT_NO_HUNK_HDR) == 0 {
            emit_hunk_hdr(s1 + 1, e1 - s1, s2 + 1, e2 - s2, on_line)?;
        }

        // Pre-context
        while s2 < xch_first.i2 {
            emit_record(&xe.xdf2, s2, b" ", on_line)?;
            s2 += 1;
        }

        s1 = xch_first.i1;
        s2 = xch_first.i2;
        loop {
            let xch = script[xch_i];
            while s1 < xch.i1 && s2 < xch.i2 {
                emit_record(&xe.xdf2, s2, b" ", on_line)?;
                s1 += 1;
                s2 += 1;
            }
            let mut k1 = xch.i1;
            while k1 < xch.i1 + xch.chg1 {
                emit_record(&xe.xdf1, k1, b"-", on_line)?;
                k1 += 1;
            }
            let mut k2 = xch.i2;
            while k2 < xch.i2 + xch.chg2 {
                emit_record(&xe.xdf2, k2, b"+", on_line)?;
                k2 += 1;
            }
            if xch_i == xche_i {
                break;
            }
            s1 = xch.i1 + xch.chg1;
            s2 = xch.i2 + xch.chg2;
            xch_i += 1;
        }

        // Post-context
        let mut p2 = xche.i2 + xche.chg2;
        while p2 < e2 {
            emit_record(&xe.xdf2, p2, b" ", on_line)?;
            p2 += 1;
        }

        idx = xche_i + 1;
    }
    Ok(())
}
