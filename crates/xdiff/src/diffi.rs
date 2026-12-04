// Pure-Rust port of `upstream/neovim/src/xdiff/xdiffi.c`.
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
    EmitConfig, Params, XDF_HISTOGRAM_DIFF, XDF_IGNORE_BLANK_LINES, XDF_INDENT_HEURISTIC,
    XDF_NEED_MINIMAL, XDF_PATIENCE_DIFF, XdChange, XdFile, XdfEnv, diff_alg, emit, histogram,
    patience, prepare,
    utils::{blankline, bogosqrt, is_space, recmatch},
};

const XDL_MAX_COST_MIN: isize = 256;
const XDL_HEUR_MIN_COST: isize = 256;
const XDL_LINE_MAX: isize = isize::MAX;
const XDL_SNAKE_CNT: isize = 20;
const XDL_K_HEUR: isize = 4;

const MAX_INDENT: i32 = 200;
const MAX_BLANKS: i32 = 20;

const START_OF_FILE_PENALTY: i32 = 1;
const END_OF_FILE_PENALTY: i32 = 21;
const TOTAL_BLANK_WEIGHT: i32 = -30;
const POST_BLANK_WEIGHT: i32 = 6;
const RELATIVE_INDENT_PENALTY: i32 = -4;
const RELATIVE_INDENT_WITH_BLANK_PENALTY: i32 = 10;
const RELATIVE_OUTDENT_PENALTY: i32 = 24;
const RELATIVE_OUTDENT_WITH_BLANK_PENALTY: i32 = 17;
const RELATIVE_DEDENT_PENALTY: i32 = 23;
const RELATIVE_DEDENT_WITH_BLANK_PENALTY: i32 = 17;
const INDENT_WEIGHT: i32 = 60;
const INDENT_HEURISTIC_MAX_SLIDING: isize = 100;

struct XdAlgoEnv {
    mxcost: isize,
    snake_cnt: isize,
    heur_min: isize,
}

#[derive(Default)]
struct XdpSplit {
    i1: isize,
    i2: isize,
    min_lo: bool,
    min_hi: bool,
}

struct KVec<'a> {
    buf: &'a mut [isize],
    offset: isize,
}

impl KVec<'_> {
    #[inline]
    fn get(&self, d: isize) -> isize {
        self.buf[(d + self.offset) as usize]
    }

    #[inline]
    fn set(&mut self, d: isize, v: isize) {
        self.buf[(d + self.offset) as usize] = v;
    }
}

#[allow(clippy::too_many_arguments)]
fn xdl_split(
    ha1: &[u64],
    off1: isize,
    lim1: isize,
    ha2: &[u64],
    off2: isize,
    lim2: isize,
    kvdf: &mut KVec<'_>,
    kvdb: &mut KVec<'_>,
    need_min: bool,
    spl: &mut XdpSplit,
    xenv: &XdAlgoEnv,
) -> isize {
    let dmin = off1 - lim2;
    let dmax = lim1 - off2;
    let fmid = off1 - off2;
    let bmid = lim1 - lim2;
    let odd = ((fmid - bmid) & 1) != 0;
    let mut fmin = fmid;
    let mut fmax = fmid;
    let mut bmin = bmid;
    let mut bmax = bmid;

    kvdf.set(fmid, off1);
    kvdb.set(bmid, lim1);

    let mut ec: isize = 1;
    loop {
        let mut got_snake = false;

        if fmin > dmin {
            fmin -= 1;
            kvdf.set(fmin - 1, -1);
        } else {
            fmin += 1;
        }
        if fmax < dmax {
            fmax += 1;
            kvdf.set(fmax + 1, -1);
        } else {
            fmax -= 1;
        }

        let mut d = fmax;
        while d >= fmin {
            let mut i1 = if kvdf.get(d - 1) >= kvdf.get(d + 1) {
                kvdf.get(d - 1) + 1
            } else {
                kvdf.get(d + 1)
            };
            let prev1 = i1;
            let mut i2 = i1 - d;
            if i1 < lim1 && i2 < lim2 {
                let adv = ha1[i1 as usize..lim1 as usize]
                    .iter()
                    .zip(&ha2[i2 as usize..lim2 as usize])
                    .take_while(|(a, b)| a == b)
                    .count() as isize;
                i1 += adv;
                i2 += adv;
            }
            if i1 - prev1 > xenv.snake_cnt {
                got_snake = true;
            }
            kvdf.set(d, i1);
            if odd && bmin <= d && d <= bmax && kvdb.get(d) <= i1 {
                spl.i1 = i1;
                spl.i2 = i2;
                spl.min_lo = true;
                spl.min_hi = true;
                return ec;
            }
            d -= 2;
        }

        if bmin > dmin {
            bmin -= 1;
            kvdb.set(bmin - 1, XDL_LINE_MAX);
        } else {
            bmin += 1;
        }
        if bmax < dmax {
            bmax += 1;
            kvdb.set(bmax + 1, XDL_LINE_MAX);
        } else {
            bmax -= 1;
        }

        let mut d = bmax;
        while d >= bmin {
            let mut i1 = if kvdb.get(d - 1) < kvdb.get(d + 1) {
                kvdb.get(d - 1)
            } else {
                kvdb.get(d + 1) - 1
            };
            let prev1 = i1;
            let mut i2 = i1 - d;
            if i1 > off1 && i2 > off2 {
                let adv = ha1[off1 as usize..i1 as usize]
                    .iter()
                    .rev()
                    .zip(ha2[off2 as usize..i2 as usize].iter().rev())
                    .take_while(|(a, b)| a == b)
                    .count() as isize;
                i1 -= adv;
                i2 -= adv;
            }
            if prev1 - i1 > xenv.snake_cnt {
                got_snake = true;
            }
            kvdb.set(d, i1);
            if !odd && fmin <= d && d <= fmax && i1 <= kvdf.get(d) {
                spl.i1 = i1;
                spl.i2 = i2;
                spl.min_lo = true;
                spl.min_hi = true;
                return ec;
            }
            d -= 2;
        }

        if need_min {
            ec += 1;
            continue;
        }

        if got_snake && ec > xenv.heur_min {
            let mut best = 0isize;
            let mut d = fmax;
            while d >= fmin {
                let dd = if d > fmid { d - fmid } else { fmid - d };
                let i1 = kvdf.get(d);
                let i2 = i1 - d;
                let v = (i1 - off1) + (i2 - off2) - dd;
                if v > XDL_K_HEUR * ec
                    && v > best
                    && off1 + xenv.snake_cnt <= i1
                    && i1 < lim1
                    && off2 + xenv.snake_cnt <= i2
                    && i2 < lim2
                {
                    let mut k = 1isize;
                    while ha1[(i1 - k) as usize] == ha2[(i2 - k) as usize] {
                        if k == xenv.snake_cnt {
                            best = v;
                            spl.i1 = i1;
                            spl.i2 = i2;
                            break;
                        }
                        k += 1;
                    }
                }
                d -= 2;
            }
            if best > 0 {
                spl.min_lo = true;
                spl.min_hi = false;
                return ec;
            }

            let mut best = 0isize;
            let mut d = bmax;
            while d >= bmin {
                let dd = if d > bmid { d - bmid } else { bmid - d };
                let i1 = kvdb.get(d);
                let i2 = i1 - d;
                let v = (lim1 - i1) + (lim2 - i2) - dd;
                if v > XDL_K_HEUR * ec
                    && v > best
                    && off1 < i1
                    && i1 <= lim1 - xenv.snake_cnt
                    && off2 < i2
                    && i2 <= lim2 - xenv.snake_cnt
                {
                    let mut k = 0isize;
                    while ha1[(i1 + k) as usize] == ha2[(i2 + k) as usize] {
                        if k == xenv.snake_cnt - 1 {
                            best = v;
                            spl.i1 = i1;
                            spl.i2 = i2;
                            break;
                        }
                        k += 1;
                    }
                }
                d -= 2;
            }
            if best > 0 {
                spl.min_lo = false;
                spl.min_hi = true;
                return ec;
            }
        }

        if ec >= xenv.mxcost {
            let mut fbest = -1isize;
            let mut fbest1 = -1isize;
            let mut d = fmax;
            while d >= fmin {
                let mut i1 = kvdf.get(d).min(lim1);
                let mut i2 = i1 - d;
                if lim2 < i2 {
                    i1 = lim2 + d;
                    i2 = lim2;
                }
                if fbest < i1 + i2 {
                    fbest = i1 + i2;
                    fbest1 = i1;
                }
                d -= 2;
            }

            let mut bbest = XDL_LINE_MAX;
            let mut bbest1 = XDL_LINE_MAX;
            let mut d = bmax;
            while d >= bmin {
                let mut i1 = off1.max(kvdb.get(d));
                let mut i2 = i1 - d;
                if i2 < off2 {
                    i1 = off2 + d;
                    i2 = off2;
                }
                if i1 + i2 < bbest {
                    bbest = i1 + i2;
                    bbest1 = i1;
                }
                d -= 2;
            }

            if (lim1 + lim2) - bbest < fbest - (off1 + off2) {
                spl.i1 = fbest1;
                spl.i2 = fbest - fbest1;
                spl.min_lo = true;
                spl.min_hi = false;
            } else {
                spl.i1 = bbest1;
                spl.i2 = bbest - bbest1;
                spl.min_lo = false;
                spl.min_hi = true;
            }
            return ec;
        }

        ec += 1;
    }
}

#[allow(clippy::too_many_arguments)]
fn xdl_recs_cmp(
    xdf1: &mut XdFile<'_>,
    mut off1: isize,
    mut lim1: isize,
    xdf2: &mut XdFile<'_>,
    mut off2: isize,
    mut lim2: isize,
    kvdf: &mut KVec<'_>,
    kvdb: &mut KVec<'_>,
    need_min: bool,
    xenv: &XdAlgoEnv,
) {
    if off1 < lim1 && off2 < lim2 {
        let prefix = xdf1.ha[off1 as usize..lim1 as usize]
            .iter()
            .zip(&xdf2.ha[off2 as usize..lim2 as usize])
            .take_while(|(a, b)| a == b)
            .count() as isize;
        off1 += prefix;
        off2 += prefix;
    }
    if off1 < lim1 && off2 < lim2 {
        let suffix = xdf1.ha[off1 as usize..lim1 as usize]
            .iter()
            .rev()
            .zip(xdf2.ha[off2 as usize..lim2 as usize].iter().rev())
            .take_while(|(a, b)| a == b)
            .count() as isize;
        lim1 -= suffix;
        lim2 -= suffix;
    }

    if off1 == lim1 {
        while off2 < lim2 {
            let idx = xdf2.rindex[off2 as usize] as isize;
            xdf2.set_changed(idx, 1);
            off2 += 1;
        }
    } else if off2 == lim2 {
        while off1 < lim1 {
            let idx = xdf1.rindex[off1 as usize] as isize;
            xdf1.set_changed(idx, 1);
            off1 += 1;
        }
    } else {
        let mut spl = XdpSplit::default();
        let _ = xdl_split(
            &xdf1.ha, off1, lim1, &xdf2.ha, off2, lim2, kvdf, kvdb, need_min, &mut spl, xenv,
        );
        xdl_recs_cmp(
            xdf1, off1, spl.i1, xdf2, off2, spl.i2, kvdf, kvdb, spl.min_lo, xenv,
        );
        xdl_recs_cmp(
            xdf1, spl.i1, lim1, xdf2, spl.i2, lim2, kvdf, kvdb, spl.min_hi, xenv,
        );
    }
}

pub(crate) fn do_diff<'a>(a: &'a [u8], b: &'a [u8], xpp: &Params<'_>) -> Result<XdfEnv<'a>, ()> {
    if diff_alg(xpp.flags) == XDF_PATIENCE_DIFF {
        return patience::do_patience_diff(a, b, xpp);
    }
    if diff_alg(xpp.flags) == XDF_HISTOGRAM_DIFF {
        return histogram::do_histogram_diff(a, b, xpp);
    }

    let mut xe = prepare::prepare_env(a, b, xpp);
    let n1 = xe.xdf1.nreff;
    let n2 = xe.xdf2.nreff;
    let ndiags = n1 + n2 + 3;
    let offset = (n2 + 1) as isize;
    // Keep short diffs' diagonals on the stack. Larger diffs share one allocation.
    const INLINE_CAPACITY: usize = 192;
    let mut local;
    let mut heap;
    let diagonals = if 2 * ndiags <= INLINE_CAPACITY {
        local = [0isize; INLINE_CAPACITY];
        &mut local[..2 * ndiags]
    } else {
        heap = vec![0; 2 * ndiags];
        &mut heap[..]
    };
    let (forward, backward) = diagonals.split_at_mut(ndiags);
    let mut kvdf = KVec {
        buf: forward,
        offset,
    };
    let mut kvdb = KVec {
        buf: backward,
        offset,
    };

    let xenv = XdAlgoEnv {
        mxcost: bogosqrt(ndiags as isize).max(XDL_MAX_COST_MIN),
        snake_cnt: XDL_SNAKE_CNT,
        heur_min: XDL_HEUR_MIN_COST,
    };

    xdl_recs_cmp(
        &mut xe.xdf1,
        0,
        n1 as isize,
        &mut xe.xdf2,
        0,
        n2 as isize,
        &mut kvdf,
        &mut kvdb,
        (xpp.flags & XDF_NEED_MINIMAL) != 0,
        &xenv,
    );

    Ok(xe)
}

#[inline]
fn recs_match(xdf: &XdFile<'_>, idx1: usize, idx2: usize, flags: u64) -> bool {
    let r1 = xdf.recs[idx1];
    let r2 = xdf.recs[idx2];
    r1.ha == r2.ha && recmatch(xdf.rec_bytes(idx1), xdf.rec_bytes(idx2), flags)
}

fn xget_indent(line: &[u8]) -> i32 {
    let mut ret = 0i32;
    for &c in line {
        if !is_space(c) {
            return ret;
        } else if c == b' ' {
            ret += 1;
        } else if c == b'\t' {
            ret += 8 - ret % 8;
        }
        if ret >= MAX_INDENT {
            return MAX_INDENT;
        }
    }
    -1
}

struct SplitMeasurement {
    end_of_file: bool,
    indent: i32,
    pre_blank: i32,
    pre_indent: i32,
    post_blank: i32,
    post_indent: i32,
}

#[derive(Clone, Copy, Default)]
struct SplitScore {
    effective_indent: i32,
    penalty: i32,
}

fn measure_split(xdf: &XdFile<'_>, split: isize) -> SplitMeasurement {
    let nrec = xdf.nrec() as isize;
    let (end_of_file, indent) = if split >= nrec {
        (true, -1)
    } else {
        (false, xget_indent(xdf.rec_bytes(split as usize)))
    };

    let mut pre_blank = 0i32;
    let mut pre_indent = -1i32;
    let mut i = split - 1;
    while i >= 0 {
        pre_indent = xget_indent(xdf.rec_bytes(i as usize));
        if pre_indent != -1 {
            break;
        }
        pre_blank += 1;
        if pre_blank == MAX_BLANKS {
            pre_indent = 0;
            break;
        }
        i -= 1;
    }

    let mut post_blank = 0i32;
    let mut post_indent = -1i32;
    let mut i = split + 1;
    while i < nrec {
        post_indent = xget_indent(xdf.rec_bytes(i as usize));
        if post_indent != -1 {
            break;
        }
        post_blank += 1;
        if post_blank == MAX_BLANKS {
            post_indent = 0;
            break;
        }
        i += 1;
    }

    SplitMeasurement {
        end_of_file,
        indent,
        pre_blank,
        pre_indent,
        post_blank,
        post_indent,
    }
}

fn score_add_split(m: &SplitMeasurement, s: &mut SplitScore) {
    if m.pre_indent == -1 && m.pre_blank == 0 {
        s.penalty += START_OF_FILE_PENALTY;
    }
    if m.end_of_file {
        s.penalty += END_OF_FILE_PENALTY;
    }

    let post_blank = if m.indent == -1 { 1 + m.post_blank } else { 0 };
    let total_blank = m.pre_blank + post_blank;

    s.penalty += TOTAL_BLANK_WEIGHT * total_blank;
    s.penalty += POST_BLANK_WEIGHT * post_blank;

    let indent = if m.indent != -1 {
        m.indent
    } else {
        m.post_indent
    };
    let any_blanks = total_blank != 0;

    s.effective_indent += indent;

    if indent == -1 || m.pre_indent == -1 {
        // no additional adjustments
    } else if indent > m.pre_indent {
        s.penalty += if any_blanks {
            RELATIVE_INDENT_WITH_BLANK_PENALTY
        } else {
            RELATIVE_INDENT_PENALTY
        };
    } else if indent == m.pre_indent {
        // no additional adjustments
    } else if m.post_indent != -1 && m.post_indent > indent {
        s.penalty += if any_blanks {
            RELATIVE_OUTDENT_WITH_BLANK_PENALTY
        } else {
            RELATIVE_OUTDENT_PENALTY
        };
    } else {
        s.penalty += if any_blanks {
            RELATIVE_DEDENT_WITH_BLANK_PENALTY
        } else {
            RELATIVE_DEDENT_PENALTY
        };
    }
}

fn score_cmp(s1: &SplitScore, s2: &SplitScore) -> i32 {
    let cmp_indents = i32::from(s1.effective_indent > s2.effective_indent)
        - i32::from(s1.effective_indent < s2.effective_indent);
    INDENT_WEIGHT * cmp_indents + (s1.penalty - s2.penalty)
}

#[derive(Clone, Copy)]
struct XdlGroup {
    start: isize,
    end: isize,
}

fn group_init(xdf: &XdFile<'_>) -> XdlGroup {
    let mut end = 0isize;
    while xdf.is_changed(end) {
        end += 1;
    }
    XdlGroup { start: 0, end }
}

#[inline]
fn group_next(xdf: &XdFile<'_>, g: &mut XdlGroup) -> bool {
    if g.end == xdf.nrec() as isize {
        return false;
    }
    g.start = g.end + 1;
    g.end = g.start;
    while xdf.is_changed(g.end) {
        g.end += 1;
    }
    true
}

#[inline]
fn group_previous(xdf: &XdFile<'_>, g: &mut XdlGroup) -> bool {
    if g.start == 0 {
        return false;
    }
    g.end = g.start - 1;
    g.start = g.end;
    while xdf.is_changed(g.start - 1) {
        g.start -= 1;
    }
    true
}

fn group_slide_down(xdf: &mut XdFile<'_>, g: &mut XdlGroup, flags: u64) -> bool {
    if g.end < xdf.nrec() as isize && recs_match(xdf, g.start as usize, g.end as usize, flags) {
        xdf.set_changed(g.start, 0);
        g.start += 1;
        xdf.set_changed(g.end, 1);
        g.end += 1;
        while xdf.is_changed(g.end) {
            g.end += 1;
        }
        true
    } else {
        false
    }
}

fn group_slide_up(xdf: &mut XdFile<'_>, g: &mut XdlGroup, flags: u64) -> bool {
    if g.start > 0 && recs_match(xdf, (g.start - 1) as usize, (g.end - 1) as usize, flags) {
        g.start -= 1;
        xdf.set_changed(g.start, 1);
        g.end -= 1;
        xdf.set_changed(g.end, 0);
        while xdf.is_changed(g.start - 1) {
            g.start -= 1;
        }
        true
    } else {
        false
    }
}

fn change_compact(xdf: &mut XdFile<'_>, xdfo: &XdFile<'_>, flags: u64) {
    let mut g = group_init(xdf);
    let mut go = group_init(xdfo);

    loop {
        if g.end != g.start {
            let mut earliest_end: isize;
            let mut end_matching_other: isize;
            let mut groupsize: isize;

            loop {
                groupsize = g.end - g.start;
                end_matching_other = -1;

                while group_slide_up(xdf, &mut g, flags) {
                    assert!(
                        group_previous(xdfo, &mut go),
                        "group sync broken sliding up"
                    );
                }

                earliest_end = g.end;
                if go.end > go.start {
                    end_matching_other = g.end;
                }

                while group_slide_down(xdf, &mut g, flags) {
                    assert!(group_next(xdfo, &mut go), "group sync broken sliding down");
                    if go.end > go.start {
                        end_matching_other = g.end;
                    }
                }

                if groupsize == g.end - g.start {
                    break;
                }
            }

            if g.end == earliest_end {
                // no shifting was possible
            } else if end_matching_other != -1 {
                while go.end == go.start {
                    assert!(group_slide_up(xdf, &mut g, flags), "match disappeared");
                    assert!(
                        group_previous(xdfo, &mut go),
                        "group sync broken sliding to match"
                    );
                }
            } else if (flags & XDF_INDENT_HEURISTIC) != 0 {
                let mut best_shift = -1isize;
                let mut best_score = SplitScore::default();

                let mut shift = earliest_end;
                if g.end - groupsize - 1 > shift {
                    shift = g.end - groupsize - 1;
                }
                if g.end - INDENT_HEURISTIC_MAX_SLIDING > shift {
                    shift = g.end - INDENT_HEURISTIC_MAX_SLIDING;
                }
                while shift <= g.end {
                    let mut score = SplitScore::default();
                    let m1 = measure_split(xdf, shift);
                    score_add_split(&m1, &mut score);
                    let m2 = measure_split(xdf, shift - groupsize);
                    score_add_split(&m2, &mut score);
                    if best_shift == -1 || score_cmp(&score, &best_score) <= 0 {
                        best_score = score;
                        best_shift = shift;
                    }
                    shift += 1;
                }

                while g.end > best_shift {
                    assert!(group_slide_up(xdf, &mut g, flags), "best shift unreached");
                    assert!(
                        group_previous(xdfo, &mut go),
                        "group sync broken sliding to blank line"
                    );
                }
            }
        }

        if !group_next(xdf, &mut g) {
            break;
        }
        assert!(
            group_next(xdfo, &mut go),
            "group sync broken moving to next group"
        );
    }

    assert!(
        !group_next(xdfo, &mut go),
        "group sync broken at end of file"
    );
}

fn build_script(xe: &XdfEnv<'_>) -> Vec<XdChange> {
    let mut rev = Vec::new();
    let mut i1 = xe.xdf1.nrec() as isize;
    let mut i2 = xe.xdf2.nrec() as isize;
    while i1 >= 0 || i2 >= 0 {
        if (i1 > 0 && xe.xdf1.is_changed(i1 - 1)) || (i2 > 0 && xe.xdf2.is_changed(i2 - 1)) {
            let l1 = i1;
            while i1 > 0 && xe.xdf1.is_changed(i1 - 1) {
                i1 -= 1;
            }
            let l2 = i2;
            while i2 > 0 && xe.xdf2.is_changed(i2 - 1) {
                i2 -= 1;
            }
            rev.push(XdChange {
                i1,
                i2,
                chg1: l1 - i1,
                chg2: l2 - i2,
                ignore: false,
            });
        }
        i1 -= 1;
        i2 -= 1;
    }
    rev.reverse();
    rev
}

fn mark_ignorable_lines(script: &mut [XdChange], xe: &XdfEnv<'_>, flags: u64) {
    for xch in script.iter_mut() {
        let mut ignore = true;
        for i in 0..xch.chg1 {
            if !blankline(xe.xdf1.rec_bytes((xch.i1 + i) as usize), flags) {
                ignore = false;
                break;
            }
        }
        if ignore {
            for i in 0..xch.chg2 {
                if !blankline(xe.xdf2.rec_bytes((xch.i2 + i) as usize), flags) {
                    ignore = false;
                    break;
                }
            }
        }
        xch.ignore = ignore;
    }
}

pub(crate) fn compute_script<'a>(
    a: &'a [u8],
    b: &'a [u8],
    params: &Params<'_>,
) -> Result<(XdfEnv<'a>, Vec<XdChange>), ()> {
    let mut xe = do_diff(a, b, params)?;
    change_compact(&mut xe.xdf1, &xe.xdf2, params.flags);
    change_compact(&mut xe.xdf2, &xe.xdf1, params.flags);
    let mut script = build_script(&xe);
    if !script.is_empty() && (params.flags & XDF_IGNORE_BLANK_LINES) != 0 {
        mark_ignorable_lines(&mut script, &xe, params.flags);
    }
    Ok((xe, script))
}

pub(crate) fn call_hunk_func<F>(
    script: &[XdChange],
    cfg: &EmitConfig,
    on_hunk: &mut F,
) -> Result<(), ()>
where
    F: FnMut(i32, i32, i32, i32) -> i32,
{
    let mut idx = 0usize;
    while idx < script.len() {
        let Some((start, end)) = emit::get_hunk(script, idx, cfg) else {
            break;
        };
        let xch = &script[start];
        let xche = &script[end];
        let rc = on_hunk(
            xch.i1 as i32,
            (xche.i1 + xche.chg1 - xch.i1) as i32,
            xch.i2 as i32,
            (xche.i2 + xche.chg2 - xch.i2) as i32,
        );
        if rc < 0 {
            return Err(());
        }
        idx = end + 1;
    }
    Ok(())
}
