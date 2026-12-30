//! The lines `:global` has marked.

use crate::sum_tree::{Item, Path, SumTree};

/// A marked line, as its distance from the marked line in front of it (from line 0 for the first
/// one). Lines that are inserted or deleted change a single distance.
struct Gap(u32);

impl Item for Gap {
    type Total = u32;
    type Note = ();

    fn total(&self) -> u32 {
        self.0
    }
}

/// A set of 1-based line numbers. Every operation costs O(log marks).
#[derive(Default)]
pub(super) struct MarkedLines {
    gaps: SumTree<Gap>,
}

fn unsigned(lnum: i32) -> u32 {
    u32::try_from(lnum).unwrap_or(0)
}

impl MarkedLines {
    pub(super) fn clear(&mut self) {
        self.gaps = SumTree::default();
    }

    pub(super) fn insert(&mut self, lnum: i32) {
        let lnum = unsigned(lnum);
        let last = self.gaps.total();
        if lnum > last {
            self.gaps.push(Gap(lnum - last));
            return;
        }
        if lnum > 0
            && let Some((path, before, gap)) = self.find_from(lnum)
            && before + gap > lnum
        {
            let first = lnum - before;
            self.gaps.splice(&path, 1, [Gap(first), Gap(gap - first)]);
        }
    }

    pub(super) fn contains(&self, lnum: i32) -> bool {
        lnum > 0 && self.first_from(unsigned(lnum)) == unsigned(lnum)
    }

    pub(super) fn remove(&mut self, lnum: i32) {
        if self.contains(lnum) {
            self.pop_first_ge(lnum);
        }
    }

    /// The first marked line from `lnum` on, or 0.
    fn first_from(&self, lnum: u32) -> u32 {
        self.find_from(lnum)
            .map_or(0, |(_, before, gap)| before + gap)
    }

    /// The first marked line from `lnum` on, as the marked line in front of it and the distance.
    fn find_from(&self, lnum: u32) -> Option<(Path, u32, u32)> {
        let (path, inside) = self.gaps.find(|&gap| gap.into(), i64::from(lnum) - 1)?;
        let before = (i64::from(lnum) - 1 - inside) as u32;
        Some((path, before, self.gaps.get(&path)?.0))
    }

    /// Takes out the first marked line from `min_lnum` on; 0 if there is none.
    pub(super) fn pop_first_ge(&mut self, min_lnum: i32) -> i32 {
        let min = unsigned(min_lnum).max(1);
        let Some((path, before, gap)) = self.find_from(min) else {
            return 0;
        };
        if let Some(next) = self.gaps.next(&path) {
            self.gaps.update(&next, |next| next.0 += gap);
        }
        self.gaps.remove(&path, Some(&path.behind()));
        (before + gap) as i32
    }

    /// `count` lines were inserted after line `after_lnum`.
    pub(super) fn shift_insert(&mut self, after_lnum: i32, count: i32) {
        let after = unsigned(after_lnum);
        if after < self.gaps.total()
            && let Some((path, ..)) = self.find_from(after + 1)
        {
            self.gaps.update(&path, |gap| gap.0 += unsigned(count));
        }
    }

    /// Lines `start..=end` were deleted, with their marks.
    pub(super) fn shift_delete(&mut self, start: i32, end: i32) {
        let (start, end) = (unsigned(start), unsigned(end));
        if start > self.gaps.total() {
            return;
        }
        let Some((first, before, gap)) = self.find_from(start) else {
            return;
        };
        if before + gap > end {
            self.gaps.update(&first, |gap| gap.0 -= end - start + 1);
            return;
        }
        let behind = self.find_from(end + 1);
        if let Some((path, passed, _)) = &behind {
            let deleted = end - start + 1;
            self.gaps
                .update(path, |gap| gap.0 = passed + gap.0 - deleted - before);
        }
        self.gaps
            .remove(&first, behind.map(|(path, ..)| path).as_ref());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn all(marks: &MarkedLines) -> Vec<i32> {
        let mut found = Vec::new();
        let mut lnum = marks.first_from(1);
        while lnum > 0 {
            found.push(lnum as i32);
            lnum = marks.first_from(lnum + 1);
        }
        found
    }

    #[test]
    fn random_changes_match_a_set() {
        let mut seed = 11u32;
        let mut random = move |below: i32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            1 + (seed % below as u32) as i32
        };
        let mut marks = MarkedLines::default();
        let mut model = BTreeSet::new();
        for round in 0..20_000 {
            let lnum = random(3_000);
            match random(7) {
                1..=3 => {
                    marks.insert(lnum);
                    model.insert(lnum);
                }
                4 => {
                    marks.remove(lnum);
                    model.remove(&lnum);
                }
                5 => {
                    let first = model.range(lnum..).next().copied();
                    first.map(|first| model.remove(&first));
                    assert_eq!(marks.pop_first_ge(lnum), first.unwrap_or(0));
                }
                6 => {
                    let (after, count) = (lnum - 1, random(5));
                    marks.shift_insert(after, count);
                    model = model
                        .iter()
                        .map(|&m| if m > after { m + count } else { m })
                        .collect();
                }
                _ => {
                    let end = lnum + random(9) - 1;
                    marks.shift_delete(lnum, end);
                    model.retain(|m| !(lnum..=end).contains(m));
                    let shift = end - lnum + 1;
                    model = model
                        .iter()
                        .map(|&m| if m > end { m - shift } else { m })
                        .collect();
                }
            }
            assert_eq!(marks.contains(lnum), model.contains(&lnum));
            if round % 50 == 0 {
                assert_eq!(all(&marks), model.iter().copied().collect::<Vec<_>>());
            }
        }
        marks.clear();
        assert_eq!(all(&marks), []);
    }
}
