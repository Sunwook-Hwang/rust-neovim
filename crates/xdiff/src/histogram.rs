// Pure-Rust port of `upstream/neovim/src/xdiff/xhistogram.c` (Git v2.33.0 + Neovim patches).
// Intentionally preserves v2.33.0 behavior (does NOT adopt git master e417277ae).
//
// Copyright (C) 2010, Google Inc.
// and other copyright owners as documented in JGit's IP log.
//
// This program and the accompanying materials are made available
// under the terms of the Eclipse Distribution License v1.0 which
// accompanies this distribution, is reproduced below, and is
// available at http://www.eclipse.org/org/documents/edl-v10.php
//
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or
// without modification, are permitted provided that the following
// conditions are met:
//
// - Redistributions of source code must retain the above copyright
//   notice, this list of conditions and the following disclaimer.
//
// - Redistributions in binary form must reproduce the above
//   copyright notice, this list of conditions and the following
//   disclaimer in the documentation and/or other materials provided
//   with the distribution.
//
// - Neither the name of the Eclipse Foundation, Inc. nor the
//   names of its contributors may be used to endorse or promote
//   products derived from this software without specific prior
//   written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND
// CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES,
// INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES
// OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
// ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR
// CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
// SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT
// NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT,
// STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
// ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF
// ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

use crate::{
    Params, XDF_DIFF_ALGORITHM_MASK, XdfEnv, prepare,
    utils::{fall_back_diff, hash_long, hashbits, recmatch},
};

const MAX_PTR: usize = i32::MAX as usize;
const MAX_CNT: u32 = i32::MAX as u32;
const MAX_CHAIN_LENGTH: u32 = 64;
const NONE: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct HistRecord {
    ptr: u32,
    cnt: u32,
    next: u32,
}

#[derive(Default)]
struct Region {
    begin1: usize,
    end1: usize,
    begin2: usize,
    end2: usize,
}

struct HistIndex {
    records: Vec<u32>, // bucket head index into `pool`, or NONE
    pool: Vec<HistRecord>,
    line_map: Vec<u32>, // index into `pool`, or NONE
    next_ptrs: Vec<u32>,
    table_bits: u32,
    ptr_shift: usize,
    cnt: u32,
    has_common: bool,
}

impl HistIndex {
    #[inline]
    fn line_cnt(&self, ptr: usize) -> u32 {
        let rec_idx = self.line_map[ptr - self.ptr_shift] as usize;
        self.pool[rec_idx].cnt
    }

    #[inline]
    fn next_ptr(&self, ptr: usize) -> usize {
        self.next_ptrs[ptr - self.ptr_shift] as usize
    }
}

#[inline]
fn cmp_recs(xpp: &Params<'_>, env: &XdfEnv<'_>, s1: u8, l1: usize, s2: u8, l2: usize) -> bool {
    let f1 = if s1 == 1 { &env.xdf1 } else { &env.xdf2 };
    let f2 = if s2 == 1 { &env.xdf1 } else { &env.xdf2 };
    let r1 = f1.recs[l1 - 1];
    let r2 = f2.recs[l2 - 1];
    if r1.ha != r2.ha {
        return false;
    }
    let b1 = f1.rec_bytes(l1 - 1);
    let b2 = f2.rec_bytes(l2 - 1);
    if (xpp.flags & crate::XDF_WHITESPACE_FLAGS) == 0 {
        b1 == b2
    } else {
        recmatch(b1, b2, xpp.flags)
    }
}

#[inline]
fn table_hash(index: &HistIndex, env: &XdfEnv<'_>, side: u8, line: usize) -> usize {
    let f = if side == 1 { &env.xdf1 } else { &env.xdf2 };
    hash_long(f.recs[line - 1].ha, index.table_bits)
}

fn scan_a(
    index: &mut HistIndex,
    xpp: &Params<'_>,
    env: &XdfEnv<'_>,
    line1: usize,
    count1: usize,
) -> Result<(), ()> {
    let mut ptr = line1 + count1 - 1;
    loop {
        let tbl_idx = table_hash(index, env, 1, ptr);
        let rel = ptr - index.ptr_shift;
        let mut cur = index.records[tbl_idx];
        let mut chain_len = 0u32;
        let mut matched = false;

        while cur != NONE {
            let cur_u = cur as usize;
            let rec_ptr = index.pool[cur_u].ptr as usize;
            if cmp_recs(xpp, env, 1, rec_ptr, 1, ptr) {
                index.next_ptrs[rel] = rec_ptr as u32;
                index.pool[cur_u].ptr = ptr as u32;
                index.pool[cur_u].cnt = MAX_CNT.min(index.pool[cur_u].cnt.saturating_add(1));
                index.line_map[rel] = cur;
                matched = true;
                break;
            }
            cur = index.pool[cur_u].next;
            chain_len += 1;
        }

        if !matched {
            if chain_len == MAX_CHAIN_LENGTH {
                return Err(());
            }
            let new_idx = index.pool.len() as u32;
            let head = index.records[tbl_idx];
            index.pool.push(HistRecord {
                ptr: ptr as u32,
                cnt: 1,
                next: head,
            });
            index.records[tbl_idx] = new_idx;
            index.line_map[rel] = new_idx;
        }

        if ptr == line1 {
            break;
        }
        ptr -= 1;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn try_lcs(
    index: &mut HistIndex,
    xpp: &Params<'_>,
    env: &XdfEnv<'_>,
    lcs: &mut Region,
    b_ptr: usize,
    line1: usize,
    count1: usize,
    line2: usize,
    count2: usize,
) -> usize {
    let line_end1 = line1 + count1 - 1;
    let line_end2 = line2 + count2 - 1;
    let mut b_next = b_ptr + 1;
    let mut cur = index.records[table_hash(index, env, 2, b_ptr)];

    while cur != NONE {
        let rec = index.pool[cur as usize];
        if rec.cnt > index.cnt {
            if !index.has_common {
                index.has_common = cmp_recs(xpp, env, 1, rec.ptr as usize, 2, b_ptr);
            }
            cur = rec.next;
            continue;
        }

        let mut as_pos = rec.ptr as usize;
        if !cmp_recs(xpp, env, 1, as_pos, 2, b_ptr) {
            cur = rec.next;
            continue;
        }

        index.has_common = true;
        loop {
            let mut np = index.next_ptr(as_pos);
            let mut bs = b_ptr;
            let mut ae = as_pos;
            let mut be = bs;
            let mut rc = rec.cnt;

            while line1 < as_pos && line2 < bs && cmp_recs(xpp, env, 1, as_pos - 1, 2, bs - 1) {
                as_pos -= 1;
                bs -= 1;
                if 1 < rc {
                    rc = rc.min(index.line_cnt(as_pos));
                }
            }
            while ae < line_end1 && be < line_end2 && cmp_recs(xpp, env, 1, ae + 1, 2, be + 1) {
                ae += 1;
                be += 1;
                if 1 < rc {
                    rc = rc.min(index.line_cnt(ae));
                }
            }

            if b_next <= be {
                b_next = be + 1;
            }
            if lcs.end1 - lcs.begin1 < ae - as_pos || rc < index.cnt {
                lcs.begin1 = as_pos;
                lcs.begin2 = bs;
                lcs.end1 = ae;
                lcs.end2 = be;
                index.cnt = rc;
            }

            if np == 0 {
                break;
            }

            let mut should_break = false;
            while np <= ae {
                np = index.next_ptr(np);
                if np == 0 {
                    should_break = true;
                    break;
                }
            }
            if should_break {
                break;
            }
            as_pos = np;
        }

        cur = rec.next;
    }

    b_next
}

fn find_lcs(
    xpp: &Params<'_>,
    env: &XdfEnv<'_>,
    lcs: &mut Region,
    line1: usize,
    count1: usize,
    line2: usize,
    count2: usize,
) -> Result<bool, ()> {
    let table_bits = hashbits(count1);
    let records_size = 1usize << table_bits;
    let mut index = HistIndex {
        records: vec![NONE; records_size],
        pool: Vec::with_capacity(count1 / 4 + 1),
        line_map: vec![NONE; count1],
        next_ptrs: vec![0; count1],
        table_bits,
        ptr_shift: line1,
        cnt: MAX_CHAIN_LENGTH + 1,
        has_common: false,
    };

    scan_a(&mut index, xpp, env, line1, count1)?;

    let line_end2 = line2 + count2 - 1;
    let mut b_ptr = line2;
    while b_ptr <= line_end2 {
        b_ptr = try_lcs(
            &mut index, xpp, env, lcs, b_ptr, line1, count1, line2, count2,
        );
    }

    Ok(index.has_common && MAX_CHAIN_LENGTH < index.cnt)
}

fn fall_back_to_classic_diff(
    xpp: &Params<'_>,
    env: &mut XdfEnv<'_>,
    line1: usize,
    count1: usize,
    line2: usize,
    count2: usize,
) -> Result<(), ()> {
    let sub_xpp = Params {
        flags: xpp.flags & !XDF_DIFF_ALGORITHM_MASK,
        anchors: &[],
    };
    fall_back_diff(env, &sub_xpp, line1, count1, line2, count2)
}

fn histogram_diff(
    xpp: &Params<'_>,
    env: &mut XdfEnv<'_>,
    mut line1: usize,
    mut count1: usize,
    mut line2: usize,
    mut count2: usize,
) -> Result<(), ()> {
    loop {
        if count1 == 0 && count2 == 0 {
            return Ok(());
        }
        if count1 > 0 && line1 + count1 > MAX_PTR {
            return Err(());
        }
        if count1 == 0 {
            for k in 0..count2 {
                env.xdf2.set_changed((line2 + k) as isize - 1, 1);
            }
            return Ok(());
        }
        if count2 == 0 {
            for k in 0..count1 {
                env.xdf1.set_changed((line1 + k) as isize - 1, 1);
            }
            return Ok(());
        }

        let mut lcs = Region::default();
        let fallback = find_lcs(xpp, env, &mut lcs, line1, count1, line2, count2)?;
        if fallback {
            return fall_back_to_classic_diff(xpp, env, line1, count1, line2, count2);
        }
        if lcs.begin1 == 0 && lcs.begin2 == 0 {
            for k in 0..count1 {
                env.xdf1.set_changed((line1 + k) as isize - 1, 1);
            }
            for k in 0..count2 {
                env.xdf2.set_changed((line2 + k) as isize - 1, 1);
            }
            return Ok(());
        }

        histogram_diff(
            xpp,
            env,
            line1,
            lcs.begin1 - line1,
            line2,
            lcs.begin2 - line2,
        )?;

        let end1 = line1 + count1 - 1;
        let end2 = line2 + count2 - 1;
        count1 = end1 - lcs.end1;
        line1 = lcs.end1 + 1;
        count2 = end2 - lcs.end2;
        line2 = lcs.end2 + 1;
    }
}

pub(crate) fn do_histogram_diff<'a>(
    a: &'a [u8],
    b: &'a [u8],
    xpp: &Params<'_>,
) -> Result<XdfEnv<'a>, ()> {
    let mut env = prepare::prepare_env(a, b, xpp);
    let c1 = (env.xdf1.dend - env.xdf1.dstart as isize + 1).max(0) as usize;
    let c2 = (env.xdf2.dend - env.xdf2.dstart as isize + 1).max(0) as usize;
    let l1 = env.xdf1.dstart + 1;
    let l2 = env.xdf2.dstart + 1;
    histogram_diff(xpp, &mut env, l1, c1, l2, c2)?;
    Ok(env)
}
