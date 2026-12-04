// Pure-Rust port of `upstream/neovim/src/xdiff/xprepare.c`.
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
    Params, XDF_HISTOGRAM_DIFF, XDF_PATIENCE_DIFF, XRecord, XdFile, XdfEnv, diff_alg,
    utils::{bogosqrt, hash_long, hash_record, hashbits, recmatch},
};

const XDL_KPDIS_RUN: isize = 4;
const XDL_MAX_EQLIMIT: isize = 1024;
const XDL_SIMSCAN_WINDOW: isize = 100;
const XDL_GUESS_NLINES1: usize = 256;
const XDL_GUESS_NLINES2: usize = 20;

struct XdlClass<'a> {
    next: u32, // index + 1, or 0 for none
    ha: u64,
    line: &'a [u8],
    len1: u32,
    len2: u32,
}

struct XdlClassifier<'a> {
    hbits: u32,
    rchash: Vec<u32>, // head index + 1
    classes: Vec<XdlClass<'a>>,
    flags: u64,
}

impl<'a> XdlClassifier<'a> {
    fn new(size: usize, flags: u64) -> Self {
        let hbits = hashbits(size);
        let hsize = 1usize << hbits;
        Self {
            hbits,
            rchash: vec![0; hsize],
            classes: Vec::with_capacity(size.min(4096)),
            flags,
        }
    }

    fn classify_record(&mut self, pass: u32, line: &'a [u8], raw_ha: u64) -> u64 {
        let hi = hash_long(raw_ha, self.hbits);
        let mut cur = self.rchash[hi];
        let no_ws = (self.flags & crate::XDF_WHITESPACE_FLAGS) == 0;
        while cur != 0 {
            let idx = (cur - 1) as usize;
            let cls = &self.classes[idx];
            if cls.ha == raw_ha
                && (if no_ws {
                    cls.line == line
                } else {
                    recmatch(cls.line, line, self.flags)
                })
            {
                let cls_mut = &mut self.classes[idx];
                if pass == 1 {
                    cls_mut.len1 += 1;
                } else {
                    cls_mut.len2 += 1;
                }
                return idx as u64;
            }
            cur = cls.next;
        }
        let idx = self.classes.len();
        let (len1, len2) = if pass == 1 { (1, 0) } else { (0, 1) };
        self.classes.push(XdlClass {
            next: self.rchash[hi],
            ha: raw_ha,
            line,
            len1,
            len2,
        });
        self.rchash[hi] = (idx + 1) as u32;
        idx as u64
    }
}

fn guess_lines(data: &[u8], sample: usize) -> usize {
    let mut nl = 0usize;
    let mut pos = 0usize;
    let top = data.len();
    while nl < sample && pos < top {
        nl += 1;
        match data[pos..].iter().position(|&b| b == b'\n') {
            Some(off) => pos += off + 1,
            None => pos = top,
        }
    }
    let tsize = pos;
    if nl != 0
        && tsize != 0
        && let Some(est) = top.checked_div(tsize / nl)
    {
        nl = est;
    }
    nl + 1
}

fn prepare_ctx<'a>(
    pass: u32,
    data: &'a [u8],
    narec: usize,
    xpp: &Params<'_>,
    cf: Option<&mut XdlClassifier<'a>>,
) -> XdFile<'a> {
    let is_hist = diff_alg(xpp.flags) == XDF_HISTOGRAM_DIFF;
    let mut recs = Vec::with_capacity(narec.min(65536));
    let mut cf = cf;

    let mut cur = 0usize;
    let top = data.len();
    while cur < top {
        let prev = cur;
        let (raw_ha, next) = hash_record(data, cur, xpp.flags);
        cur = next;
        let size = cur - prev;
        let ha = if is_hist {
            raw_ha
        } else {
            cf.as_deref_mut()
                .expect("classifier required for non-histogram diff")
                .classify_record(pass, &data[prev..prev + size], raw_ha)
        };
        recs.push(XRecord {
            start: prev,
            size,
            ha,
        });
    }

    let nrec = recs.len();
    let need_myers_vecs = diff_alg(xpp.flags) != XDF_PATIENCE_DIFF && !is_hist;
    XdFile {
        data,
        recs,
        rchg: vec![0u8; nrec + 2],
        rindex: if need_myers_vecs {
            vec![0usize; nrec + 1]
        } else {
            Vec::new()
        },
        nreff: 0,
        ha: if need_myers_vecs {
            vec![0u64; nrec + 1]
        } else {
            Vec::new()
        },
        dstart: 0,
        dend: nrec as isize - 1,
    }
}

fn clean_mmatch(dis: &[u8], i: isize, mut s: isize, mut e: isize) -> bool {
    if i - s > XDL_SIMSCAN_WINDOW {
        s = i - XDL_SIMSCAN_WINDOW;
    }
    if e - i > XDL_SIMSCAN_WINDOW {
        e = i + XDL_SIMSCAN_WINDOW;
    }

    let mut r = 1isize;
    let mut rdis0 = 0isize;
    let mut rpdis0 = 1isize;
    while i - r >= s {
        match dis[(i - r) as usize] {
            0 => rdis0 += 1,
            2 => rpdis0 += 1,
            _ => break,
        }
        r += 1;
    }
    if rdis0 == 0 {
        return false;
    }

    r = 1;
    let mut rdis1 = 0isize;
    let mut rpdis1 = 1isize;
    while i + r <= e {
        match dis[(i + r) as usize] {
            0 => rdis1 += 1,
            2 => rpdis1 += 1,
            _ => break,
        }
        r += 1;
    }
    if rdis1 == 0 {
        return false;
    }

    rdis1 += rdis0;
    rpdis1 += rpdis0;
    rpdis1 * XDL_KPDIS_RUN < (rpdis1 + rdis1)
}

fn cleanup_records(cf: &XdlClassifier<'_>, xdf1: &mut XdFile<'_>, xdf2: &mut XdFile<'_>) {
    let n1 = xdf1.nrec();
    let n2 = xdf2.nrec();
    let len = n1 + n2 + 2;
    const INLINE_CAPACITY: usize = 256;
    let mut local;
    let mut heap;
    let discard = if len <= INLINE_CAPACITY {
        local = [0u8; INLINE_CAPACITY];
        &mut local[..len]
    } else {
        heap = vec![0; len];
        &mut heap[..]
    };
    let (dis1, dis2) = discard.split_at_mut(n1 + 1);

    let mlim1 = bogosqrt(n1 as isize).min(XDL_MAX_EQLIMIT) as u32;
    let mut i = xdf1.dstart as isize;
    while i <= xdf1.dend {
        let ha = xdf1.recs[i as usize].ha as usize;
        let nm = cf.classes[ha].len2;
        dis1[i as usize] = if nm == 0 {
            0
        } else if nm >= mlim1 {
            2
        } else {
            1
        };
        i += 1;
    }

    let mlim2 = bogosqrt(n2 as isize).min(XDL_MAX_EQLIMIT) as u32;
    let mut i = xdf2.dstart as isize;
    while i <= xdf2.dend {
        let ha = xdf2.recs[i as usize].ha as usize;
        let nm = cf.classes[ha].len1;
        dis2[i as usize] = if nm == 0 {
            0
        } else if nm >= mlim2 {
            2
        } else {
            1
        };
        i += 1;
    }

    let mut nreff = 0usize;
    let mut i = xdf1.dstart as isize;
    while i <= xdf1.dend {
        let iu = i as usize;
        if dis1[iu] == 1
            || (dis1[iu] == 2 && !clean_mmatch(dis1, i, xdf1.dstart as isize, xdf1.dend))
        {
            xdf1.rindex[nreff] = iu;
            xdf1.ha[nreff] = xdf1.recs[iu].ha;
            nreff += 1;
        } else {
            xdf1.set_changed(i, 1);
        }
        i += 1;
    }
    xdf1.nreff = nreff;

    let mut nreff = 0usize;
    let mut i = xdf2.dstart as isize;
    while i <= xdf2.dend {
        let iu = i as usize;
        if dis2[iu] == 1
            || (dis2[iu] == 2 && !clean_mmatch(dis2, i, xdf2.dstart as isize, xdf2.dend))
        {
            xdf2.rindex[nreff] = iu;
            xdf2.ha[nreff] = xdf2.recs[iu].ha;
            nreff += 1;
        } else {
            xdf2.set_changed(i, 1);
        }
        i += 1;
    }
    xdf2.nreff = nreff;
}

fn trim_ends(xdf1: &mut XdFile<'_>, xdf2: &mut XdFile<'_>) {
    let n1 = xdf1.nrec();
    let n2 = xdf2.nrec();
    let prefix = xdf1
        .recs
        .iter()
        .zip(&xdf2.recs)
        .take_while(|(a, b)| a.ha == b.ha)
        .count();
    xdf1.dstart = prefix;
    xdf2.dstart = prefix;

    let suffix = xdf1.recs[prefix..]
        .iter()
        .rev()
        .zip(xdf2.recs[prefix..].iter().rev())
        .take_while(|(a, b)| a.ha == b.ha)
        .count();
    xdf1.dend = n1 as isize - suffix as isize - 1;
    xdf2.dend = n2 as isize - suffix as isize - 1;
}

pub(crate) fn prepare_env<'a>(a: &'a [u8], b: &'a [u8], xpp: &Params<'_>) -> XdfEnv<'a> {
    let alg = diff_alg(xpp.flags);
    let sample = if alg == XDF_HISTOGRAM_DIFF {
        XDL_GUESS_NLINES2
    } else {
        XDL_GUESS_NLINES1
    };
    let enl1 = guess_lines(a, sample) + 1;
    let enl2 = guess_lines(b, sample) + 1;

    let mut cf = if alg != XDF_HISTOGRAM_DIFF {
        Some(XdlClassifier::new(enl1 + enl2 + 1, xpp.flags))
    } else {
        None
    };

    let mut xdf1 = prepare_ctx(1, a, enl1, xpp, cf.as_mut());
    let mut xdf2 = prepare_ctx(2, b, enl2, xpp, cf.as_mut());

    // Exact v2.33.0 parity: cleanup_records runs for both Myers and --minimal
    // (git master 03f291554 is intentionally NOT adopted).
    if alg != XDF_PATIENCE_DIFF && alg != XDF_HISTOGRAM_DIFF {
        trim_ends(&mut xdf1, &mut xdf2);
        if let Some(cf) = cf.as_ref() {
            cleanup_records(cf, &mut xdf1, &mut xdf2);
        }
    }

    XdfEnv { xdf1, xdf2 }
}
