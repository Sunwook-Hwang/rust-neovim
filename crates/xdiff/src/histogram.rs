// Pure-Rust port of `neovim/src/xdiff/xhistogram.c` (Git v2.33.0 + Neovim patches).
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
    Params, XDF_DIFF_ALGORITHM_MASK, XDF_WHITESPACE_FLAGS, XdFile, XdfEnv, prepare,
    utils::{fall_back_diff, hash_long, hashbits, recmatch},
};
use std::collections::HashMap;
use std::ops::Range;

const MAX_PTR: usize = i32::MAX as usize;
const MAX_CNT: u32 = i32::MAX as u32;
const MAX_CHAIN_LENGTH: u32 = 64;
const NONE: u32 = u32::MAX;

/// The occurrences of one line text in the first file of a region.
#[derive(Clone, Copy)]
struct HistRecord {
    ptr: u32,
    cnt: u32,
}

#[derive(Default)]
struct Region {
    begin1: usize,
    end1: usize,
    begin2: usize,
    end2: usize,
}

/// Which lines are equal. Lines get the same class when the flags of the diff make them equal, so
/// their text is compared once and not again for every region that contains them.
struct LineClasses {
    /// Class of a line, by its 1-based number. Lines outside the diffed ranges have none.
    side1: Vec<u32>,
    side2: Vec<u32>,
    /// Hash of the lines of a class.
    hashes: Vec<u64>,
}

impl LineClasses {
    fn new<'a>(env: &XdfEnv<'a>, flags: u64, lines1: Range<usize>, lines2: Range<usize>) -> Self {
        /// A class, and the class made before it for another text with the same hash.
        struct Class<'a> {
            text: &'a [u8],
            other: u32,
        }
        let mut classes: Vec<Class<'_>> = Vec::new();
        let mut hashes = Vec::new();
        let mut by_hash: HashMap<u64, u32> = HashMap::with_capacity(lines1.len());
        let mut classify = |file: &XdFile<'a>, lines: Range<usize>| {
            let mut side = vec![NONE; lines.end];
            for line in lines {
                let (hash, text) = (file.recs[line - 1].ha, file.rec_bytes(line - 1));
                let newest = by_hash.entry(hash).or_insert(NONE);
                let mut class = *newest;
                while class != NONE {
                    let known = classes[class as usize].text;
                    if known == text
                        || flags & XDF_WHITESPACE_FLAGS != 0 && recmatch(known, text, flags)
                    {
                        break;
                    }
                    class = classes[class as usize].other;
                }
                if class == NONE {
                    class = classes.len() as u32;
                    classes.push(Class {
                        text,
                        other: *newest,
                    });
                    hashes.push(hash);
                    *newest = class;
                }
                side[line] = class;
            }
            side
        };
        let side1 = classify(&env.xdf1, lines1);
        let side2 = classify(&env.xdf2, lines2);
        Self {
            side1,
            side2,
            hashes,
        }
    }

    #[inline]
    fn equal(&self, line1: usize, line2: usize) -> bool {
        self.side1[line1] == self.side2[line2]
    }
}

/// The lines of the first file in one region. Its memory is used again for the next region.
struct HistIndex {
    /// The record of each class, if the region of the first file has such a line.
    records: Vec<Option<HistRecord>>,
    /// Number of classes in each bucket of git's hash table, which gives up at `MAX_CHAIN_LENGTH`.
    buckets: Vec<u8>,
    /// Next line of the same class in the region, or 0, by line number.
    next_ptrs: Vec<u32>,
    cnt: u32,
    has_common: bool,
}

impl HistIndex {
    fn new(classes: &LineClasses) -> Self {
        Self {
            records: vec![None; classes.hashes.len()],
            buckets: Vec::new(),
            next_ptrs: vec![0; classes.side1.len()],
            cnt: 0,
            has_common: false,
        }
    }

    #[inline]
    fn line_cnt(&self, classes: &LineClasses, line1: usize) -> u32 {
        self.records[classes.side1[line1] as usize].map_or(0, |rec| rec.cnt)
    }

    /// Reads the lines `line1..line1 + count1` of the first file, last to first.
    fn scan_a(&mut self, classes: &LineClasses, line1: usize, count1: usize) -> Result<(), ()> {
        let table_bits = hashbits(count1);
        self.buckets.clear();
        self.buckets.resize(1 << table_bits, 0);
        for ptr in (line1..line1 + count1).rev() {
            let class = classes.side1[ptr] as usize;
            if let Some(rec) = &mut self.records[class] {
                self.next_ptrs[ptr] = rec.ptr;
                rec.ptr = ptr as u32;
                rec.cnt = MAX_CNT.min(rec.cnt + 1);
                continue;
            }
            let bucket = &mut self.buckets[hash_long(classes.hashes[class], table_bits)];
            if u32::from(*bucket) == MAX_CHAIN_LENGTH {
                return Err(());
            }
            *bucket += 1;
            self.next_ptrs[ptr] = 0;
            self.records[class] = Some(HistRecord {
                ptr: ptr as u32,
                cnt: 1,
            });
        }
        Ok(())
    }

    /// Forgets the lines that `scan_a` read.
    fn clear(&mut self, classes: &LineClasses, line1: usize, count1: usize) {
        for &class in &classes.side1[line1..line1 + count1] {
            self.records[class as usize] = None;
        }
    }

    /// Looks for a longer or rarer common range that contains line `b_ptr` of the second file.
    /// Returns the next line to look at.
    fn try_lcs(
        &mut self,
        classes: &LineClasses,
        lcs: &mut Region,
        b_ptr: usize,
        lines1: &Range<usize>,
        lines2: &Range<usize>,
    ) -> usize {
        let mut b_next = b_ptr + 1;
        let Some(rec) = self.records[classes.side2[b_ptr] as usize] else {
            return b_next;
        };
        self.has_common = true;
        if rec.cnt > self.cnt {
            return b_next;
        }
        let mut as_pos = rec.ptr as usize;
        loop {
            let mut np = self.next_ptrs[as_pos] as usize;
            let mut bs = b_ptr;
            let mut ae = as_pos;
            let mut be = bs;
            let mut rc = rec.cnt;

            while lines1.start < as_pos && lines2.start < bs && classes.equal(as_pos - 1, bs - 1) {
                as_pos -= 1;
                bs -= 1;
                if 1 < rc {
                    rc = rc.min(self.line_cnt(classes, as_pos));
                }
            }
            while ae + 1 < lines1.end && be + 1 < lines2.end && classes.equal(ae + 1, be + 1) {
                ae += 1;
                be += 1;
                if 1 < rc {
                    rc = rc.min(self.line_cnt(classes, ae));
                }
            }

            b_next = b_next.max(be + 1);
            if lcs.end1 - lcs.begin1 < ae - as_pos || rc < self.cnt {
                lcs.begin1 = as_pos;
                lcs.begin2 = bs;
                lcs.end1 = ae;
                lcs.end2 = be;
                self.cnt = rc;
            }

            while np != 0 && np <= ae {
                np = self.next_ptrs[np] as usize;
            }
            if np == 0 {
                return b_next;
            }
            as_pos = np;
        }
    }

    /// Finds the common range to split the region at. `true` when every common line is too
    /// frequent, so that another algorithm has to be used.
    fn find_lcs(
        &mut self,
        classes: &LineClasses,
        lcs: &mut Region,
        lines1: Range<usize>,
        lines2: Range<usize>,
    ) -> Result<bool, ()> {
        self.cnt = MAX_CHAIN_LENGTH + 1;
        self.has_common = false;
        self.scan_a(classes, lines1.start, lines1.len())?;
        let mut b_ptr = lines2.start;
        while b_ptr < lines2.end {
            b_ptr = self.try_lcs(classes, lcs, b_ptr, &lines1, &lines2);
        }
        self.clear(classes, lines1.start, lines1.len());
        Ok(self.has_common && MAX_CHAIN_LENGTH < self.cnt)
    }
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
    classes: &LineClasses,
    index: &mut HistIndex,
    mut lines1: Range<usize>,
    mut lines2: Range<usize>,
) -> Result<(), ()> {
    loop {
        if lines1.is_empty() && lines2.is_empty() {
            return Ok(());
        }
        if !lines1.is_empty() && lines1.end > MAX_PTR {
            return Err(());
        }

        let mut lcs = Region::default();
        if !lines1.is_empty() && !lines2.is_empty() {
            let fallback = index.find_lcs(classes, &mut lcs, lines1.clone(), lines2.clone())?;
            if fallback {
                let (count1, count2) = (lines1.len(), lines2.len());
                return fall_back_to_classic_diff(
                    xpp,
                    env,
                    lines1.start,
                    count1,
                    lines2.start,
                    count2,
                );
            }
        }
        if lcs.begin1 == 0 && lcs.begin2 == 0 {
            for line in lines1 {
                env.xdf1.set_changed(line as isize - 1, 1);
            }
            for line in lines2 {
                env.xdf2.set_changed(line as isize - 1, 1);
            }
            return Ok(());
        }

        histogram_diff(
            xpp,
            env,
            classes,
            index,
            lines1.start..lcs.begin1,
            lines2.start..lcs.begin2,
        )?;
        lines1.start = lcs.end1 + 1;
        lines2.start = lcs.end2 + 1;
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
    let classes = LineClasses::new(&env, xpp.flags, l1..l1 + c1, l2..l2 + c2);
    let mut index = HistIndex::new(&classes);
    histogram_diff(
        xpp,
        &mut env,
        &classes,
        &mut index,
        l1..l1 + c1,
        l2..l2 + c2,
    )?;
    Ok(env)
}

#[cfg(test)]
mod tests {
    use super::{HistIndex, LineClasses};
    use crate::{Params, XDF_HISTOGRAM_DIFF, XDF_IGNORE_WHITESPACE, prepare};

    fn classes(a: &str, b: &str, flags: u64) -> LineClasses {
        let xpp = Params {
            flags: flags | XDF_HISTOGRAM_DIFF,
            anchors: &[],
        };
        let env = prepare::prepare_env(a.as_bytes(), b.as_bytes(), &xpp);
        let (count1, count2) = (env.xdf1.recs.len(), env.xdf2.recs.len());
        LineClasses::new(&env, xpp.flags, 1..count1 + 1, 1..count2 + 1)
    }

    #[test]
    fn equal_lines_share_a_class() {
        let plain = classes("x y\nb\nx y\n", "xy\nx y\n", 0);
        assert_eq!(plain.side1[1], plain.side1[3]);
        assert!(!plain.equal(1, 1) && plain.equal(1, 2) && !plain.equal(2, 2));
        let blanks = classes("x y\nb\nx y\n", "xy\nx y\n", XDF_IGNORE_WHITESPACE);
        assert!(blanks.equal(1, 1) && blanks.equal(1, 2) && !blanks.equal(2, 1));
    }

    #[test]
    fn a_region_leaves_nothing_for_the_next_one() {
        let classes = classes("a\nb\na\nc\na\n", "a\n", 0);
        let mut index = HistIndex::new(&classes);
        assert_eq!(index.scan_a(&classes, 1, 5), Ok(()));
        assert_eq!(index.line_cnt(&classes, 1), 3);
        assert_eq!(
            (index.next_ptrs[1], index.next_ptrs[3], index.next_ptrs[5]),
            (3, 5, 0)
        );
        index.clear(&classes, 1, 5);
        assert_eq!(index.scan_a(&classes, 1, 4), Ok(()));
        assert_eq!(index.line_cnt(&classes, 1), 2);
        assert_eq!((index.next_ptrs[1], index.next_ptrs[3]), (3, 0));
    }
}
