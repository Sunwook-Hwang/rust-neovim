// The module `apple` is translated from qsort.c and heapsort.c of Apple's Libc, which come from BSD.
//
// qsort.c:
//
// Copyright (c) 1992, 1993
// 	The Regents of the University of California.  All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions
// are met:
// 1. Redistributions of source code must retain the above copyright
//    notice, this list of conditions and the following disclaimer.
// 2. Redistributions in binary form must reproduce the above copyright
//    notice, this list of conditions and the following disclaimer in the
//    documentation and/or other materials provided with the distribution.
// 3. Neither the name of the University nor the names of its contributors
//    may be used to endorse or promote products derived from this software
//    without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE REGENTS AND CONTRIBUTORS ``AS IS'' AND
// ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
// ARE DISCLAIMED.  IN NO EVENT SHALL THE REGENTS OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS
// OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION)
// HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT
// LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY
// OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF
// SUCH DAMAGE.
//
// heapsort.c:
//
// Copyright (c) 1991, 1993
// 	The Regents of the University of California.  All rights reserved.
//
// This code is derived from software contributed to Berkeley by
// Ronnie Kon at Mindcraft Inc., Kevin Lew and Elmer Yglesias.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions
// are met:
// 1. Redistributions of source code must retain the above copyright
//    notice, this list of conditions and the following disclaimer.
// 2. Redistributions in binary form must reproduce the above copyright
//    notice, this list of conditions and the following disclaimer in the
//    documentation and/or other materials provided with the distribution.
// 4. Neither the name of the University nor the names of its contributors
//    may be used to endorse or promote products derived from this software
//    without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE REGENTS AND CONTRIBUTORS ``AS IS'' AND
// ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
// ARE DISCLAIMED.  IN NO EVENT SHALL THE REGENTS OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS
// OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION)
// HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT
// LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY
// OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF
// SUCH DAMAGE.

//! A sort of indices that makes the comparisons of the C library's `qsort`, in its order: a script can see that
//! order in Neovim. It takes comparisons that contradict each other.
use crate::libc_ext::strcoll;
use core::cmp::Ordering;
use core::ffi::CStr;

/// Negative when the first item comes before the second one. Whether it is asked for `(a, b)` or for
/// `(b, a)` is a part of each sort below.
type Compare<'a> = &'a mut dyn FnMut(usize, usize) -> i32;

/// Sorts `indices` by `compare`, which is negative when its first index comes before the second one. It
/// may sort something else meanwhile.
pub fn sort_indices(indices: &mut [usize], mut compare: impl FnMut(usize, usize) -> i32) {
    #[cfg(target_vendor = "apple")]
    apple::sort(indices, &mut compare);
    #[cfg(not(target_vendor = "apple"))]
    merge::sort(indices, &mut compare);
}

/// `qsort()` of Apple's libc: Bentley and McIlroy's quicksort, a heapsort when it gets too deep, and an
/// insertion sort for few items or when nothing had to move. The notices of its sources are at the top.
#[cfg(any(test, target_vendor = "apple"))]
mod apple {
    use super::Compare;

    pub(super) fn sort(items: &mut [usize], compare: Compare<'_>) {
        if let Some(log) = items.len().checked_ilog2() {
            quick_sort(items, 2 * log, compare);
        }
    }

    fn median(items: &[usize], [a, b, c]: [usize; 3], compare: Compare<'_>) -> usize {
        let mut order = |a: usize, b: usize| compare(items[a], items[b]);
        if order(a, b) < 0 {
            if order(b, c) < 0 {
                b
            } else if order(a, c) < 0 {
                c
            } else {
                a
            }
        } else if order(b, c) > 0 {
            b
        } else if order(a, c) < 0 {
            a
        } else {
            c
        }
    }

    /// Whether it sorted them: it gives up after more than `limit` swaps.
    fn insertion_sort(items: &mut [usize], limit: usize, compare: Compare<'_>) -> bool {
        let mut swaps = 0;
        for end in 1..items.len() {
            let mut at = end;
            while at > 0 && compare(items[at - 1], items[at]) > 0 {
                items.swap(at, at - 1);
                at -= 1;
                swaps += 1;
                if swaps > limit {
                    return false;
                }
            }
        }
        true
    }

    fn quick_sort(mut items: &mut [usize], mut depth: u32, compare: Compare<'_>) {
        loop {
            let count = items.len();
            if depth == 0 {
                return heap_sort(items, compare);
            }
            depth -= 1;
            if count <= 7 {
                insertion_sort(items, usize::MAX, compare);
                return;
            }
            let (mut low, mut middle, mut high) = (0, count / 2, count - 1);
            if count > 40 {
                let step = count / 8;
                low = median(items, [low, low + step, low + 2 * step], compare);
                middle = median(items, [middle - step, middle, middle + step], compare);
                high = median(items, [high - 2 * step, high - step, high], compare);
            }
            middle = median(items, [low, middle, high], compare);
            items.swap(0, middle);
            let pivot = items[0];

            // The items equal to the pivot gather before `equal_low` and behind `equal_high`, the smaller
            // ones before `up` and the greater ones behind `down`.
            let (mut equal_low, mut up) = (1, 1);
            let (mut down, mut equal_high) = (count - 1, count - 1);
            let mut moved = false;
            loop {
                while up <= down {
                    let order = compare(items[up], pivot);
                    if order > 0 {
                        break;
                    }
                    if order == 0 {
                        moved = true;
                        items.swap(equal_low, up);
                        equal_low += 1;
                    }
                    up += 1;
                }
                while up <= down {
                    let order = compare(items[down], pivot);
                    if order < 0 {
                        break;
                    }
                    if order == 0 {
                        moved = true;
                        items.swap(down, equal_high);
                        equal_high -= 1;
                    }
                    down -= 1;
                }
                if up > down {
                    break;
                }
                items.swap(up, down);
                moved = true;
                up += 1;
                down -= 1;
            }

            let (smaller, greater) = (up - equal_low, equal_high - down);
            for at in 0..equal_low.min(smaller) {
                items.swap(at, up - equal_low.min(smaller) + at);
            }
            let equal = greater.min(count - 1 - equal_high);
            for at in 0..equal {
                items.swap(up + at, count - equal + at);
            }
            if !moved && insertion_sort(items, 1 + count / 4, compare) {
                return;
            }

            let (rest, high) = core::mem::take(&mut items).split_at_mut(count - greater);
            let low = &mut rest[..smaller];
            let (first, second) = if smaller <= greater {
                (low, high)
            } else {
                (high, low)
            };
            if first.len() > 1 {
                quick_sort(first, depth, compare);
            }
            if second.len() <= 1 {
                return;
            }
            items = second;
        }
    }

    /// The places of a heap count from 1.
    fn heap_sort(items: &mut [usize], compare: Compare<'_>) {
        let greater_child = |items: &[usize], child: usize, count, compare: Compare<'_>| {
            let second = child < count && compare(items[child - 1], items[child]) < 0;
            child + usize::from(second)
        };
        for top in (1..=items.len() / 2).rev() {
            let mut parent = top;
            while 2 * parent <= items.len() {
                let child = greater_child(items, 2 * parent, items.len(), compare);
                if compare(items[child - 1], items[parent - 1]) <= 0 {
                    break;
                }
                items.swap(parent - 1, child - 1);
                parent = child;
            }
        }
        for count in (1..items.len()).rev() {
            let item = items[count];
            items[count] = items[0];
            let mut place = 1;
            while 2 * place <= count {
                let child = greater_child(items, 2 * place, count, compare);
                items[place - 1] = items[child - 1];
                place = child;
            }
            while place > 1 && compare(item, items[place / 2 - 1]) >= 0 {
                items[place - 1] = items[place / 2 - 1];
                place /= 2;
            }
            items[place - 1] = item;
        }
    }
}

/// A merge sort from the top down. Of items that are equal, the one from the left comes first. `qsort()` of glibc
/// up to 2.42 makes the same comparisons in the same order.
#[cfg(any(test, not(target_vendor = "apple")))]
mod merge {
    use super::Compare;

    pub(super) fn sort(items: &mut [usize], compare: Compare<'_>) {
        halves(items, &mut Vec::with_capacity(items.len() / 2), compare);
    }

    /// `left` is room for the left half while both are put together.
    fn halves(items: &mut [usize], left: &mut Vec<usize>, compare: Compare<'_>) {
        let half = items.len() / 2;
        if half == 0 {
            return;
        }
        halves(&mut items[..half], left, compare);
        halves(&mut items[half..], left, compare);
        left.clear();
        left.extend_from_slice(&items[..half]);
        let (mut place, mut right) = (0, half);
        for &item in left.iter() {
            while right < items.len() && compare(item, items[right]) > 0 {
                items[place] = items[right];
                place += 1;
                right += 1;
            }
            items[place] = item;
            place += 1;
        }
    }
}

/// Sorts `items` like the C library sorts an array of them: `compare` decides, and items that are equal
/// to it end where Neovim has them.
pub fn sort_items<T>(items: &mut Vec<T>, mut compare: impl FnMut(&T, &T) -> i32) {
    let mut order: Vec<usize> = (0..items.len()).collect();
    sort_indices(&mut order, |a, b| compare(&items[a], &items[b]));
    let mut unsorted: Vec<Option<T>> = core::mem::take(items).into_iter().map(Some).collect();
    items.extend(order.into_iter().filter_map(|index| unsorted[index].take()));
}

/// Compares two texts in the order of the locale.
pub fn compare_in_locale(a: &CStr, b: &CStr) -> Ordering {
    strcoll(a.into(), b.into()).cmp(&0)
}

#[cfg(test)]
mod tests {
    use super::{Compare, apple, merge, sort_indices, sort_items};

    /// McIlroy's comparison that makes a quicksort slow: which item is small is decided as late as it can be.
    fn adversary(count: usize) -> impl FnMut(usize, usize) -> i32 {
        let mut decided = vec![usize::MAX; count];
        let (mut next, mut candidate) = (0, 0);
        move |a, b| {
            if decided[a] == usize::MAX && decided[b] == usize::MAX {
                decided[if a == candidate { a } else { b }] = next;
                next += 1;
            }
            if decided[a] == usize::MAX {
                candidate = a;
            } else if decided[b] == usize::MAX {
                candidate = b;
            }
            decided[a].cmp(&decided[b]) as i32
        }
    }

    /// The comparisons that `sort` makes of 1000 arrays, as a number, and how many they are.
    fn trace(sort: fn(&mut [usize], Compare<'_>)) -> (u32, u32) {
        let (mut hash, mut calls) = (7u32, 0);
        let mut note = |number: usize| hash = hash.wrapping_mul(31).wrapping_add(number as u32);
        for count in 0..200 {
            let mut run = |compare: Compare<'_>| {
                let mut items: Vec<usize> = (0..count).collect();
                sort(&mut items, &mut |a, b| {
                    note(a * 65537 + b);
                    calls += 1;
                    compare(a, b)
                });
                items.iter().for_each(|&item| note(item));
            };
            for kinds in [1000, 3, 1] {
                let key = |item| item * 7919 % kinds;
                run(&mut |a, b| key(a).cmp(&key(b)) as i32);
            }
            run(&mut |a, b| ((a * 31 + b * 17 + count) % 7 % 3) as i32 - 1);
            run(&mut adversary(count));
        }
        (hash, calls)
    }

    /// The numbers were taken from the C libraries (Apple's Libc, glibc 2.41).
    /// `tests/sort_sequence_parity.py` compares with the library that Neovim runs with.
    #[test]
    fn the_comparisons_are_those_of_the_c_libraries() {
        assert_eq!(trace(apple::sort), (1491188813, 563112));
        assert_eq!(trace(merge::sort), (146946060, 487349));
    }

    #[test]
    fn a_sort_inside_a_comparison_leaves_the_outer_one_as_it_is() {
        let values = [30, 10, 20];
        let mut order = [0, 1, 2];
        sort_indices(&mut order, |a, b| {
            let mut inner = [0, 1];
            sort_indices(&mut inner, |a, b| b.cmp(&a) as i32);
            assert_eq!(inner, [1, 0]);
            values[a] - values[b]
        });
        assert_eq!(order, [1, 2, 0]);
        sort_indices(&mut [], |_, _| unreachable!());
    }

    #[test]
    fn items_move_with_their_indices() {
        let mut words = ["pear", "fig", "apple", "date"].map(str::to_owned).to_vec();
        sort_items(&mut words, |a, b| a.len() as i32 - b.len() as i32);
        assert_eq!(words[0], "fig");
        assert_eq!(words[3], "apple");
        assert_eq!(words.len(), 4);
    }
}
