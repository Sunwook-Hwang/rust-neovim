// Pure-Rust port of `upstream/neovim/src/xdiff/xpatience.c`.
//
// LibXDiff by Davide Libenzi ( File Differential Library )
// Copyright (C) 2003-2016 Davide Libenzi, Johannes E. Schindelin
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

use crate::{Params, XDF_DIFF_ALGORITHM_MASK, XdfEnv, prepare, utils::fall_back_diff};

const NON_UNIQUE: u32 = u32::MAX;
const NONE: u32 = 0; // 0 = none; valid entry index i is stored as (i + 1) as u32

#[derive(Clone, Copy, Default)]
struct Entry {
    hash: u64,
    line1: u32,
    line2: u32,
    next: u32,
    previous: u32,
    anchor: bool,
}

struct HashMap {
    nr: usize,
    alloc: usize,
    entries: Vec<Entry>,
    first: u32,
    last: u32,
    has_matches: bool,
}

fn is_anchor(xpp: &Params<'_>, line: &[u8]) -> bool {
    for &anchor in xpp.anchors {
        if line.starts_with(anchor) {
            return true;
        }
    }
    false
}

fn insert_record(xpp: &Params<'_>, env: &XdfEnv<'_>, line: usize, map: &mut HashMap, pass: u32) {
    let record = if pass == 1 {
        env.xdf1.recs[line - 1]
    } else {
        env.xdf2.recs[line - 1]
    };
    let mut index = ((record.ha << 1) as usize) % map.alloc;

    while map.entries[index].line1 != 0 {
        if map.entries[index].hash != record.ha {
            index += 1;
            if index >= map.alloc {
                index = 0;
            }
            continue;
        }
        if pass == 2 {
            map.has_matches = true;
        }
        if pass == 1 || map.entries[index].line2 != 0 {
            map.entries[index].line2 = NON_UNIQUE;
        } else {
            map.entries[index].line2 = line as u32;
        }
        return;
    }

    if pass == 2 {
        return;
    }

    let slot = (index + 1) as u32;
    map.entries[index].line1 = line as u32;
    map.entries[index].hash = record.ha;
    map.entries[index].anchor = is_anchor(xpp, env.xdf1.rec_bytes(line - 1));
    if map.first == NONE {
        map.first = slot;
    }
    if map.last != NONE {
        let last = (map.last - 1) as usize;
        map.entries[last].next = slot;
        map.entries[index].previous = map.last;
    }
    map.last = slot;
    map.nr += 1;
}

fn fill_hashmap(
    xpp: &Params<'_>,
    env: &XdfEnv<'_>,
    mut line1: usize,
    mut count1: usize,
    mut line2: usize,
    mut count2: usize,
) -> HashMap {
    let alloc = count1 * 2;
    let mut map = HashMap {
        nr: 0,
        alloc,
        entries: vec![Entry::default(); alloc],
        first: NONE,
        last: NONE,
        has_matches: false,
    };

    while count1 > 0 {
        insert_record(xpp, env, line1, &mut map, 1);
        line1 += 1;
        count1 -= 1;
    }
    while count2 > 0 {
        insert_record(xpp, env, line2, &mut map, 2);
        line2 += 1;
        count2 -= 1;
    }
    map
}

fn binary_search(entries: &[Entry], sequence: &[u32], longest: usize, line2: u32) -> isize {
    let mut left: isize = -1;
    let mut right: isize = longest as isize;
    while left + 1 < right {
        let middle = left + (right - left) / 2;
        if entries[(sequence[middle as usize] - 1) as usize].line2 > line2 {
            right = middle;
        } else {
            left = middle;
        }
    }
    left
}

fn find_longest_common_sequence(map: &mut HashMap) -> u32 {
    let mut sequence = vec![NONE; map.nr];
    let mut longest = 0usize;
    let mut anchor_i: isize = -1;

    let mut cur = map.first;
    while cur != NONE {
        let cur_idx = (cur - 1) as usize;
        let line2 = map.entries[cur_idx].line2;
        let next = map.entries[cur_idx].next;
        if line2 == 0 || line2 == NON_UNIQUE {
            cur = next;
            continue;
        }
        let i = binary_search(&map.entries, &sequence, longest, line2);
        map.entries[cur_idx].previous = if i < 0 { NONE } else { sequence[i as usize] };
        let i = i + 1;
        if i <= anchor_i {
            cur = next;
            continue;
        }
        sequence[i as usize] = cur;
        if map.entries[cur_idx].anchor {
            anchor_i = i;
            longest = (anchor_i + 1) as usize;
        } else if i as usize == longest {
            longest += 1;
        }
        cur = next;
    }

    if longest == 0 {
        return NONE;
    }

    let mut entry = sequence[longest - 1];
    map.entries[(entry - 1) as usize].next = NONE;
    while map.entries[(entry - 1) as usize].previous != NONE {
        let prev = map.entries[(entry - 1) as usize].previous;
        map.entries[(prev - 1) as usize].next = entry;
        entry = prev;
    }
    entry
}

#[inline]
fn lines_match(env: &XdfEnv<'_>, line1: usize, line2: usize) -> bool {
    env.xdf1.recs[line1 - 1].ha == env.xdf2.recs[line2 - 1].ha
}

#[allow(clippy::too_many_arguments)]
fn walk_common_sequence(
    xpp: &Params<'_>,
    env: &mut XdfEnv<'_>,
    map: &HashMap,
    mut first: u32,
    mut line1: usize,
    count1: usize,
    mut line2: usize,
    count2: usize,
) -> Result<(), ()> {
    let end1 = line1 + count1;
    let end2 = line2 + count2;

    loop {
        let (mut next1, mut next2) = if first != NONE {
            let e = map.entries[(first - 1) as usize];
            let mut n1 = e.line1 as usize;
            let mut n2 = e.line2 as usize;
            while n1 > line1 && n2 > line2 && lines_match(env, n1 - 1, n2 - 1) {
                n1 -= 1;
                n2 -= 1;
            }
            (n1, n2)
        } else {
            (end1, end2)
        };

        while line1 < next1 && line2 < next2 && lines_match(env, line1, line2) {
            line1 += 1;
            line2 += 1;
        }

        if next1 > line1 || next2 > line2 {
            patience_diff(xpp, env, line1, next1 - line1, line2, next2 - line2)?;
        }

        if first == NONE {
            return Ok(());
        }

        while map.entries[(first - 1) as usize].next != NONE {
            let cur_e = map.entries[(first - 1) as usize];
            let nxt = cur_e.next;
            let nxt_e = map.entries[(nxt - 1) as usize];
            if nxt_e.line1 == cur_e.line1 + 1 && nxt_e.line2 == cur_e.line2 + 1 {
                first = nxt;
            } else {
                break;
            }
        }

        let cur_e = map.entries[(first - 1) as usize];
        line1 = cur_e.line1 as usize + 1;
        line2 = cur_e.line2 as usize + 1;
        first = cur_e.next;
        let _ = (&mut next1, &mut next2);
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

fn patience_diff(
    xpp: &Params<'_>,
    env: &mut XdfEnv<'_>,
    mut line1: usize,
    mut count1: usize,
    mut line2: usize,
    mut count2: usize,
) -> Result<(), ()> {
    if count1 == 0 {
        while count2 > 0 {
            env.xdf2.set_changed(line2 as isize - 1, 1);
            line2 += 1;
            count2 -= 1;
        }
        return Ok(());
    } else if count2 == 0 {
        while count1 > 0 {
            env.xdf1.set_changed(line1 as isize - 1, 1);
            line1 += 1;
            count1 -= 1;
        }
        return Ok(());
    }

    let mut map = fill_hashmap(xpp, env, line1, count1, line2, count2);
    if !map.has_matches {
        while count1 > 0 {
            env.xdf1.set_changed(line1 as isize - 1, 1);
            line1 += 1;
            count1 -= 1;
        }
        while count2 > 0 {
            env.xdf2.set_changed(line2 as isize - 1, 1);
            line2 += 1;
            count2 -= 1;
        }
        return Ok(());
    }

    let first = find_longest_common_sequence(&mut map);
    if first != NONE {
        walk_common_sequence(xpp, env, &map, first, line1, count1, line2, count2)
    } else {
        fall_back_to_classic_diff(xpp, env, line1, count1, line2, count2)
    }
}

pub(crate) fn do_patience_diff<'a>(
    a: &'a [u8],
    b: &'a [u8],
    xpp: &Params<'_>,
) -> Result<XdfEnv<'a>, ()> {
    let mut env = prepare::prepare_env(a, b, xpp);
    let n1 = env.xdf1.nrec();
    let n2 = env.xdf2.nrec();
    patience_diff(xpp, &mut env, 1, n1, 1, n2)?;
    Ok(env)
}
