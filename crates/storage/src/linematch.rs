//! Byte-based line similarity for Neovim's multi-buffer diff alignment.
use core::slice;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct File {
    pub data: *mut u8,
    pub size: i32,
}

impl File {
    unsafe fn bytes(&self) -> &[u8] {
        if self.size == 0 {
            &[]
        } else {
            // SAFETY: Caller guarantees `self.data` is valid for `self.size` readable bytes.
            unsafe { slice::from_raw_parts(self.data, self.size as usize) }
        }
    }

    unsafe fn optional_bytes(&self) -> Option<&[u8]> {
        if self.data.is_null() {
            None
        } else {
            // SAFETY: Non-null `self.data` is valid for `self.size` readable bytes per caller contract.
            Some(unsafe { self.bytes() })
        }
    }
}

const ROW: usize = 800;
const MAX_BP_WORDS: usize = ROW.div_ceil(64);

fn line_len(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|&b| b == b'\n')
        .unwrap_or(bytes.len())
}

fn prefix(bytes: &[u8]) -> &[u8] {
    let bounded = &bytes[..bytes.len().min(ROW - 1)];
    &bounded[..line_len(bounded)]
}

fn push_without_white(bytes: &[u8], arena: &mut Vec<u8>) -> (usize, usize) {
    let start = arena.len();
    let mut used = 0usize;
    for &byte in bytes.iter().take(ROW) {
        if byte == b'\n' {
            return (start, arena.len());
        }
        if byte != b' ' && byte != b'\t' {
            if used < ROW - 1 {
                arena.push(byte);
            }
            used += 1;
        }
    }
    // The pinned whitespace scorer includes Lua's trailing NUL on a short
    // unterminated line. Supply it explicitly, without reading past mmfile.size.
    // `prefix` caps at `ROW - 1`, so only append when `used < ROW - 1`.
    if bytes.len() < ROW && used < ROW - 1 {
        arena.push(0);
    }
    (start, arena.len())
}

fn without_white<'a>(bytes: &[u8], out: &'a mut [u8; ROW]) -> &'a [u8] {
    let mut used = 0;
    for &byte in bytes.iter().take(ROW) {
        if byte == b'\n' {
            return &out[..used];
        }
        if byte != b' ' && byte != b'\t' {
            out[used] = byte;
            used += 1;
        }
    }
    if bytes.len() < ROW {
        out[used] = 0;
        used += 1;
    }
    &out[..used]
}

// Reusable bit-parallel LCS workspace (Allison-Dix / Crochemore-Iliopoulos-Pinzon-Reid).
// Stores the per-byte match bitmask for one target line `b` so it can be queried
// against many lines `a` without re-zeroing the full 256-entry table.
struct BpMatcher {
    peq64: [u64; 256],
    peq128: [[u64; 2]; 256],
    peq_wide: Vec<u64>,
}

impl BpMatcher {
    fn new() -> Self {
        Self {
            peq64: [0; 256],
            peq128: [[0; 2]; 256],
            peq_wide: Vec::new(),
        }
    }

    fn lcs_with_prepared_64(a: &[u8], b_len: usize, peq: &[u64; 256]) -> i32 {
        let mut s = !0u64;
        for &byte in a {
            let u = s & peq[usize::from(byte)];
            s = s.wrapping_add(u) | (s ^ u);
        }
        let mask = if b_len == 64 {
            !0u64
        } else {
            (1u64 << b_len) - 1
        };
        (b_len as u32 - (s & mask).count_ones()) as i32
    }

    fn lcs_with_prepared_128(a: &[u8], b_len: usize, peq: &[[u64; 2]; 256]) -> i32 {
        let mut s0 = !0u64;
        let mut s1 = !0u64;
        for &byte in a {
            let [x0, x1] = peq[usize::from(byte)];
            let u0 = s0 & x0;
            let (sum0, c0) = s0.overflowing_add(u0);
            s0 = sum0 | (s0 ^ u0);
            let u1 = s1 & x1;
            let sum1 = s1.wrapping_add(u1).wrapping_add(u64::from(c0));
            s1 = sum1 | (s1 ^ u1);
        }
        let rem = b_len - 64;
        let mask1 = if rem == 64 { !0u64 } else { (1u64 << rem) - 1 };
        (b_len as u32 - s0.count_ones() - (s1 & mask1).count_ones()) as i32
    }

    fn lcs_with_prepared_wide(a: &[u8], b_len: usize, words: usize, peq: &[u64]) -> i32 {
        let mut s = [!0u64; MAX_BP_WORDS];
        for &byte in a {
            let row = &peq[usize::from(byte) * words..][..words];
            let mut carry = false;
            for w in 0..words {
                let sw = s[w];
                let uw = sw & row[w];
                let (sum1, c1) = sw.overflowing_add(uw);
                let (sum2, c2) = sum1.overflowing_add(u64::from(carry));
                s[w] = sum2 | (sw ^ uw);
                carry = c1 || c2;
            }
        }
        let mut ones = 0u32;
        for &sw in &s[..words - 1] {
            ones += sw.count_ones();
        }
        let rem = b_len & 63;
        let last_mask = if rem == 0 { !0u64 } else { (1u64 << rem) - 1 };
        ones += (s[words - 1] & last_mask).count_ones();
        (b_len as u32 - ones) as i32
    }

    /// Populate bitmasks for `b`, invoke `f` with a closure that scores any `a` against `b`,
    /// then clear only the entries touched by `b`.
    fn with_target<F>(&mut self, b: &[u8], mut f: F)
    where
        F: FnMut(&mut dyn FnMut(&[u8]) -> i32),
    {
        let b_len = b.len();
        if b_len == 0 {
            let mut score = |_: &[u8]| 0i32;
            f(&mut score);
            return;
        }
        if b_len <= 64 {
            for (j, &byte) in b.iter().enumerate() {
                self.peq64[usize::from(byte)] |= 1u64 << j;
            }
            let peq = &self.peq64;
            let mut score = |a: &[u8]| {
                if a.is_empty() {
                    0
                } else if a == b {
                    b_len as i32
                } else {
                    Self::lcs_with_prepared_64(a, b_len, peq)
                }
            };
            f(&mut score);
            for &byte in b {
                self.peq64[usize::from(byte)] = 0;
            }
        } else if b_len <= 128 {
            for (j, &byte) in b[..64].iter().enumerate() {
                self.peq128[usize::from(byte)][0] |= 1u64 << j;
            }
            for (j, &byte) in b[64..].iter().enumerate() {
                self.peq128[usize::from(byte)][1] |= 1u64 << j;
            }
            let peq = &self.peq128;
            let mut score = |a: &[u8]| {
                if a.is_empty() {
                    0
                } else if a == b {
                    b_len as i32
                } else {
                    Self::lcs_with_prepared_128(a, b_len, peq)
                }
            };
            f(&mut score);
            for &byte in b {
                self.peq128[usize::from(byte)] = [0, 0];
            }
        } else {
            let words = b_len.div_ceil(64);
            let needed = 256 * words;
            if self.peq_wide.len() < needed {
                self.peq_wide.resize(needed, 0);
            }
            for (j, &byte) in b.iter().enumerate() {
                self.peq_wide[usize::from(byte) * words + (j >> 6)] |= 1u64 << (j & 63);
            }
            let peq = &self.peq_wide[..needed];
            let mut score = |a: &[u8]| {
                if a.is_empty() {
                    0
                } else if a == b {
                    b_len as i32
                } else {
                    Self::lcs_with_prepared_wide(a, b_len, words, peq)
                }
            };
            f(&mut score);
            for &byte in b {
                self.peq_wide[usize::from(byte) * words..][..words].fill(0);
            }
        }
    }
}

// Longest common subsequence on already-bounded (`<= ROW - 1`, no `\n`) slices.
fn lcs_prepared(a: &[u8], b: &[u8]) -> i32 {
    let common_prefix = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let a = &a[common_prefix..];
    let b = &b[common_prefix..];
    let common_suffix = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let a = &a[..a.len() - common_suffix];
    let b = &b[..b.len() - common_suffix];
    let matched = (common_prefix + common_suffix) as i32;
    if a.is_empty() || b.is_empty() {
        return matched;
    }
    let (a, b) = if a.len() < b.len() { (b, a) } else { (a, b) };
    if a.len() * b.len() <= 256 {
        let mut scores = [0u16; ROW];
        let row = &mut scores[..=b.len()];
        for &left in a {
            let mut diagonal = 0u16;
            for (j, &right) in b.iter().enumerate() {
                let above = row[j + 1];
                row[j + 1] = if left == right {
                    diagonal + 1
                } else {
                    above.max(row[j])
                };
                diagonal = above;
            }
        }
        return matched + i32::from(row[b.len()]);
    }
    let b_len = b.len();
    if b_len <= 64 {
        let mut peq = [0u64; 256];
        for (j, &byte) in b.iter().enumerate() {
            peq[usize::from(byte)] |= 1u64 << j;
        }
        matched + BpMatcher::lcs_with_prepared_64(a, b_len, &peq)
    } else if b_len <= 128 {
        let mut peq = [[0u64; 2]; 256];
        for (j, &byte) in b[..64].iter().enumerate() {
            peq[usize::from(byte)][0] |= 1u64 << j;
        }
        for (j, &byte) in b[64..].iter().enumerate() {
            peq[usize::from(byte)][1] |= 1u64 << j;
        }
        matched + BpMatcher::lcs_with_prepared_128(a, b_len, &peq)
    } else {
        let words = b_len.div_ceil(64);
        let mut peq = vec![0u64; 256 * words];
        for (j, &byte) in b.iter().enumerate() {
            peq[usize::from(byte) * words + (j >> 6)] |= 1u64 << (j & 63);
        }
        matched + BpMatcher::lcs_with_prepared_wide(a, b_len, words, &peq)
    }
}

// Longest common subsequence, in bytes.
fn matching_chars(a: &[u8], b: &[u8]) -> i32 {
    lcs_prepared(prefix(a), prefix(b))
}

fn matching_chars_iwhite(a: &[u8], b: &[u8]) -> i32 {
    let mut left = [0; ROW];
    let mut right = [0; ROW];
    let a = without_white(a, &mut left);
    let b = without_white(b, &mut right);
    lcs_prepared(&a[..a.len().min(ROW - 1)], &b[..b.len().min(ROW - 1)])
}

fn count_n_matched_chars(lines: &[Option<&[u8]>], white: bool) -> i32 {
    let score = if white {
        matching_chars_iwhite
    } else {
        matching_chars
    };
    let mut pairs = 0;
    let mut sum = 0;
    for (i, a) in lines.iter().enumerate() {
        if let Some(a) = a {
            for b in lines[i + 1..].iter().flatten() {
                sum += score(a, b);
                pairs += 1;
            }
        }
    }
    if pairs < 2 { sum } else { 2 * sum / pairs }
}

/// # Safety
/// The file descriptor and its indicated bytes must be readable for this call.
pub unsafe extern "C" fn reovim_linematch_line_len(file: *const File) -> usize {
    // SAFETY: Caller guarantees `file` and its indicated bytes are readable.
    let bytes = unsafe { (*file).bytes() };
    line_len(bytes)
}

/// # Safety
/// Both descriptors and their indicated bytes must be readable for this call.
pub unsafe extern "C" fn reovim_linematch_matching_chars(a: *const File, b: *const File) -> i32 {
    // SAFETY: Caller guarantees `a`, `b`, and their indicated bytes are readable.
    let (a_bytes, b_bytes) = unsafe { ((*a).bytes(), (*b).bytes()) };
    matching_chars(a_bytes, b_bytes)
}

/// # Safety
/// Both descriptors and their indicated bytes must be readable for this call.
pub unsafe extern "C" fn reovim_linematch_matching_chars_iwhite(
    a: *const File,
    b: *const File,
) -> i32 {
    // SAFETY: Caller guarantees `a`, `b`, and their indicated bytes are readable.
    let (a_bytes, b_bytes) = unsafe { ((*a).bytes(), (*b).bytes()) };
    matching_chars_iwhite(a_bytes, b_bytes)
}

/// # Safety
/// The array holds at most eight live descriptors. A null data pointer denotes an absent line.
pub unsafe extern "C" fn reovim_linematch_count_n_matched_chars(
    files: *const *const File,
    n: usize,
    white: bool,
) -> i32 {
    let mut lines = [None; 8];
    for (i, slot) in lines[..n].iter_mut().enumerate() {
        // SAFETY: Caller guarantees `files` has `n <= 8` valid pointers to `File` descriptors.
        *slot = unsafe { (**files.add(i)).optional_bytes() };
    }
    count_n_matched_chars(&lines[..n], white)
}

/// Computes the byte offset of 1-based `line` inside a newline-delimited byte buffer,
/// returning `None` if fewer than `line` lines exist.
fn fastforward_offset(bytes: &[u8], line: i32) -> Option<usize> {
    let mut offset = 0usize;
    for _ in 1..line {
        let rest = &bytes[offset..];
        let n = line_len(rest);
        if n == rest.len() {
            return None;
        }
        offset += n + 1;
    }
    Some(offset)
}

impl File {
    /// Advance through newline-terminated lines while retaining the remainder of the original file.
    pub unsafe fn fastforward_buf_to_lnum(self, line: i32) -> Self {
        if line <= 1 {
            return self;
        }
        // SAFETY: Caller guarantees `self.data` is valid for `self.size` readable bytes.
        let bytes = unsafe { self.bytes() };
        match fastforward_offset(bytes, line) {
            Some(offset) => Self {
                // SAFETY: `offset <= bytes.len() == self.size`, so `self.data.add(offset)` is in bounds.
                data: unsafe { self.data.add(offset) },
                size: self.size - offset as i32,
            },
            None => Self {
                data: core::ptr::null_mut(),
                size: 0,
            },
        }
    }
}

/// # Safety
/// The descriptor's data must be readable for its declared size.
pub unsafe extern "C" fn reovim_fastforward_buf_to_lnum(file: File, line: i32) -> File {
    // SAFETY: Caller guarantees `file` is valid for its declared size.
    unsafe { file.fastforward_buf_to_lnum(line) }
}

#[derive(Default, Clone, Copy)]
struct Cell {
    score: i32,
    choices_start: u32,
    choices_len: u8,
    optimal: u8,
}

struct Tensor {
    // A decision advances exactly the dimensions selected by its bits.
    offsets: Vec<usize>,
    cells: Vec<Cell>,
    choice_pool: Vec<u8>,
}

impl Tensor {
    fn try_new(lengths: &[i32]) -> Option<Self> {
        if lengths.len() > 8 {
            return None;
        }
        let width = 1usize.checked_shl(lengths.len() as u32)?;
        let mut strides = vec![1; lengths.len()];
        let mut cells = 1usize;
        for (stride, &len) in strides.iter_mut().zip(lengths).rev() {
            if len < 0 {
                return None;
            }
            *stride = cells;
            cells = cells.checked_mul((len as usize).checked_add(1)?)?;
        }
        // Ensure the path-cost cache (`cells * 2^n`) also fits in `usize`.
        cells.checked_mul(width)?;
        let mut cell_vec = Vec::new();
        cell_vec.try_reserve_exact(cells).ok()?;
        cell_vec.resize(cells, Cell::default());
        let mut choice_pool = Vec::new();
        let _ = choice_pool.try_reserve(cells.saturating_mul(2));
        let mut offsets = vec![0; width];
        for mask in 1..offsets.len() {
            offsets[mask] = offsets[mask & (mask - 1)] + strides[mask.trailing_zeros() as usize];
        }
        Some(Self {
            offsets,
            cells: cell_vec,
            choice_pool,
        })
    }

    fn populate_2buf(&mut self, buf0: &[Option<&[u8]>], buf1: &[Option<&[u8]>]) {
        let len0 = buf0.len();
        let len1 = buf1.len();
        let stride0 = len1 + 1;

        self.cells[0].score = -1;
        for j in 1..=len1 {
            let start = self.choice_pool.len() as u32;
            self.choice_pool.push(2);
            self.cells[j] = Cell {
                score: -1,
                choices_start: start,
                choices_len: 1,
                optimal: 0,
            };
        }

        let mut matcher = BpMatcher::new();
        for i in 1..=len0 {
            let row_base = i * stride0;
            let prev_row_base = row_base - stride0;
            let start = self.choice_pool.len() as u32;
            self.choice_pool.push(1);
            self.cells[row_base] = Cell {
                score: -1,
                choices_start: start,
                choices_len: 1,
                optimal: 0,
            };

            let Some(line0) = buf0[i - 1] else {
                for j in 1..=len1 {
                    let index = row_base + j;
                    let s3 = self.cells[prev_row_base + j - 1].score;
                    let s1 = self.cells[prev_row_base + j].score;
                    let s2 = self.cells[index - 1].score;
                    let best = s3.max(s1).max(s2);
                    let cstart = self.choice_pool.len() as u32;
                    if s3 == best {
                        self.choice_pool.push(3);
                    }
                    if s1 == best {
                        self.choice_pool.push(1);
                    }
                    if s2 == best {
                        self.choice_pool.push(2);
                    }
                    self.cells[index] = Cell {
                        score: best,
                        choices_start: cstart,
                        choices_len: (self.choice_pool.len() as u32 - cstart) as u8,
                        optimal: 0,
                    };
                }
                continue;
            };

            matcher.with_target(line0, |score_fn| {
                for j in 1..=len1 {
                    let index = row_base + j;
                    let pair_score = match buf1[j - 1] {
                        Some(line1) => score_fn(line1),
                        None => 0,
                    };
                    let s3 = self.cells[prev_row_base + j - 1].score + pair_score;
                    let s1 = self.cells[prev_row_base + j].score;
                    let s2 = self.cells[index - 1].score;
                    let best = s3.max(s1).max(s2);
                    let cstart = self.choice_pool.len() as u32;
                    // Canonical order for available = 0b11: [3, 1, 2].
                    if s3 == best {
                        self.choice_pool.push(3);
                    }
                    if s1 == best {
                        self.choice_pool.push(1);
                    }
                    if s2 == best {
                        self.choice_pool.push(2);
                    }
                    self.cells[index] = Cell {
                        score: best,
                        choices_start: cstart,
                        choices_len: (self.choice_pool.len() as u32 - cstart) as u8,
                        optimal: 0,
                    };
                }
            });
        }
    }

    fn populate_nbuf(&mut self, buffers: &[Vec<Option<&[u8]>>]) {
        let n = buffers.len();
        // Precompute pairwise LCS scores for every buffer pair (p < q) once.
        // Indexing: pair_tables[p * n + q][i * len_q + j].
        let mut pair_tables: Vec<Vec<i32>> = vec![Vec::new(); n * n];
        let mut matcher = BpMatcher::new();
        for p in 0..n {
            for q in (p + 1)..n {
                let len_p = buffers[p].len();
                let len_q = buffers[q].len();
                let mut table = vec![0i32; len_p * len_q];
                for (i, line_p) in buffers[p].iter().enumerate() {
                    let Some(lp) = *line_p else {
                        continue;
                    };
                    let row = &mut table[i * len_q..(i + 1) * len_q];
                    matcher.with_target(lp, |score_fn| {
                        for (j, line_q) in buffers[q].iter().enumerate() {
                            if let Some(lq) = *line_q {
                                row[j] = score_fn(lq);
                            }
                        }
                    });
                }
                pair_tables[p * n + q] = table;
            }
        }

        let mut positions = [0usize; 8];
        let mut index = 0usize;
        loop {
            let mut available = 0u8;
            for (i, &pos) in positions[..n].iter().enumerate() {
                if pos > 0 {
                    available |= 1 << i;
                }
            }
            // The original depth-first traversal takes the include branch first,
            // starting at buffer 0. Keep that order for ties.
            let reversed = available.reverse_bits();
            let mut subset = reversed;
            let mut best_score = -1i32;
            let cstart = self.choice_pool.len() as u32;
            while subset != 0 {
                let choice = subset.reverse_bits();
                let mut pairs = 0i32;
                let mut sum = 0i32;
                let mut m1 = choice;
                while m1 != 0 {
                    let p = m1.trailing_zeros() as usize;
                    m1 &= m1 - 1;
                    let idx_p = positions[p] - 1;
                    if buffers[p][idx_p].is_none() {
                        continue;
                    }
                    let mut m2 = m1;
                    while m2 != 0 {
                        let q = m2.trailing_zeros() as usize;
                        m2 &= m2 - 1;
                        let idx_q = positions[q] - 1;
                        if buffers[q][idx_q].is_none() {
                            continue;
                        }
                        let len_q = buffers[q].len();
                        sum += pair_tables[p * n + q][idx_p * len_q + idx_q];
                        pairs += 1;
                    }
                }
                let match_score = if pairs < 2 { sum } else { 2 * sum / pairs };
                let previous = index - self.offsets[usize::from(choice)];
                let score = self.cells[previous].score + match_score;
                if score > best_score {
                    best_score = score;
                    self.choice_pool.truncate(cstart as usize);
                }
                if score == best_score {
                    self.choice_pool.push(choice);
                }
                subset = subset.wrapping_sub(1) & reversed;
            }
            self.cells[index] = Cell {
                score: best_score,
                choices_start: cstart,
                choices_len: (self.choice_pool.len() as u32 - cstart) as u8,
                optimal: 0,
            };

            let Some(dim) = (0..n).rev().find(|&d| positions[d] < buffers[d].len()) else {
                break;
            };
            positions[dim] += 1;
            positions[dim + 1..n].fill(0);
            index += 1;
        }
    }

    fn test_charmatch_paths(&mut self) -> bool {
        // A node has one saved output choice, but one minimum-turn cost per incoming
        // decision. A cache hit must leave its saved choice untouched.
        struct Frame {
            index: usize,
            incoming: u8,
            next: u8,
            best: u32,
        }
        impl Frame {
            fn new(index: usize, incoming: u8) -> Self {
                Self {
                    index,
                    incoming,
                    next: 0,
                    best: u32::MAX,
                }
            }
        }
        let width = self.offsets.len();
        let Some(costs_len) = self.cells.len().checked_mul(width) else {
            return false;
        };
        let mut costs = Vec::new();
        if costs.try_reserve_exact(costs_len).is_err() {
            return false;
        }
        costs.resize(costs_len, u32::MAX);
        let mut stack = vec![Frame::new(self.cells.len() - 1, 0)];
        while let Some(frame) = stack.last_mut() {
            let index = frame.index;
            let cell = self.cells[index];
            if frame.next >= cell.choices_len {
                costs[index * width + usize::from(frame.incoming)] =
                    if cell.choices_len == 0 { 0 } else { frame.best };
                stack.pop();
                continue;
            }
            let choice = self.choice_pool[cell.choices_start as usize + usize::from(frame.next)];
            let previous = index - self.offsets[usize::from(choice)];
            let cost = costs[previous * width + usize::from(choice)];
            if cost == u32::MAX {
                stack.push(Frame::new(previous, choice));
                continue;
            }
            let turns = cost + u32::from(choice != frame.incoming);
            if turns < frame.best {
                frame.best = turns;
                self.cells[index].optimal = choice;
            }
            frame.next += 1;
        }
        true
    }
}

/// Pure Safe Rust multi-buffer line alignment over optional newline-delimited byte slices.
pub fn linematch_slices(buffers: &[Option<&[u8]>], lengths: &[i32], white: bool) -> Vec<i32> {
    debug_assert_eq!(buffers.len(), lengths.len());
    if buffers.len() != lengths.len() || lengths.len() > 8 || lengths.iter().any(|&n| n < 0) {
        return Vec::new();
    }
    let only = lengths.iter().enumerate().filter(|(_, n)| **n > 0);
    if only.clone().count() <= 1 {
        return only
            .map(|(i, n)| vec![1 << i; *n as usize])
            .next()
            .unwrap_or_default();
    }
    let Some(mut tensor) = Tensor::try_new(lengths) else {
        return Vec::new();
    };
    if white {
        let mut arena = Vec::new();
        let ranges: Vec<Vec<Option<(usize, usize)>>> = buffers
            .iter()
            .zip(lengths)
            .map(|(&bytes, &len)| {
                let mut remaining = bytes;
                (0..len)
                    .map(|_| {
                        let line = remaining;
                        remaining = line.and_then(|b| b.get(line_len(b) + 1..));
                        line.map(|b| push_without_white(b, &mut arena))
                    })
                    .collect()
            })
            .collect();
        let lines: Vec<Vec<Option<&[u8]>>> = ranges
            .iter()
            .map(|buf| buf.iter().map(|r| r.map(|(s, e)| &arena[s..e])).collect())
            .collect();
        if lines.len() == 2 {
            tensor.populate_2buf(&lines[0], &lines[1]);
        } else {
            tensor.populate_nbuf(&lines);
        }
    } else {
        let lines: Vec<Vec<Option<&[u8]>>> = buffers
            .iter()
            .zip(lengths)
            .map(|(&bytes, &len)| {
                let mut remaining = bytes;
                (0..len)
                    .map(|_| {
                        let line = remaining;
                        remaining = line.and_then(|b| b.get(line_len(b) + 1..));
                        line.map(prefix)
                    })
                    .collect()
            })
            .collect();
        if lines.len() == 2 {
            tensor.populate_2buf(&lines[0], &lines[1]);
        } else {
            tensor.populate_nbuf(&lines);
        }
    }
    if !tensor.test_charmatch_paths() {
        return Vec::new();
    }
    let mut index = tensor.cells.len() - 1;
    let mut decisions = Vec::new();
    while index != 0 {
        let choice = tensor.cells[index].optimal;
        decisions.push(i32::from(choice));
        index -= tensor.offsets[usize::from(choice)];
    }
    decisions.reverse();
    decisions
}

/// The descriptors borrow xdiff input storage for this invocation only.
pub unsafe fn linematch_nbuffers(files: &[File], lengths: &[i32], white: bool) -> Vec<i32> {
    if files.len() != lengths.len() || lengths.len() > 8 {
        return Vec::new();
    }
    let mut slices: [Option<&[u8]>; 8] = [None; 8];
    for (dst, file) in slices[..files.len()].iter_mut().zip(files) {
        // SAFETY: Caller guarantees each non-null descriptor in `files` is readable for `file.size` bytes.
        *dst = unsafe { file.optional_bytes() };
    }
    linematch_slices(&slices[..files.len()], lengths, white)
}

/// # Safety
/// Up to eight descriptors and their nonnegative line counts must be valid.
/// The returned decisions belong to the caller, which releases them with xfree.
pub unsafe extern "C" fn reovim_linematch_nbuffers(
    files: *const *const File,
    lengths: *const i32,
    n: usize,
    out: *mut *mut i32,
    white: bool,
) -> usize {
    if out.is_null() {
        return 0;
    }
    if n == 0 || n > 8 || files.is_null() || lengths.is_null() {
        // SAFETY: `out` was checked non-null above and points to caller-owned out-parameter storage.
        unsafe {
            *out = core::ptr::null_mut();
        }
        return 0;
    }
    let mut slices: [Option<&[u8]>; 8] = [None; 8];
    for (i, dst) in slices[..n].iter_mut().enumerate() {
        // SAFETY: Caller guarantees `files` has `n <= 8` valid pointers to `File` descriptors.
        *dst = unsafe { (**files.add(i)).optional_bytes() };
    }
    // SAFETY: `lengths` is non-null, `1 <= n <= 8`, and the C caller guarantees `n` valid `i32`s.
    let lengths = unsafe { slice::from_raw_parts(lengths, n) };
    let decisions = linematch_slices(&slices[..n], lengths, white);
    // SAFETY: `out` is non-null; `xmalloc` allocates `decisions.len() * size_of::<i32>()` bytes.
    unsafe {
        *out = crate::allocation::xmalloc(core::mem::size_of_val(decisions.as_slice())).cast();
        core::ptr::copy_nonoverlapping(decisions.as_ptr(), *out, decisions.len());
    }
    decisions.len()
}

/// # Safety
/// Retains Neovim's `fastforward_buf_to_lnum` C entry point contract.
pub unsafe extern "C" fn entry_fastforward_buf_to_lnum(file: File, line: i32) -> File {
    // SAFETY: Delegates directly to `reovim_fastforward_buf_to_lnum` with the same FFI contract.
    unsafe { reovim_fastforward_buf_to_lnum(file, line) }
}

/// # Safety
/// Retains Neovim's `linematch_nbuffers` C entry point contract.
pub unsafe extern "C" fn entry_linematch_nbuffers(
    files: *const *const File,
    lengths: *const i32,
    n: usize,
    out: *mut *mut i32,
    white: bool,
) -> usize {
    // SAFETY: Delegates directly to `reovim_linematch_nbuffers` with the same FFI contract.
    unsafe { reovim_linematch_nbuffers(files, lengths, n, out, white) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn naive_matching_chars(a: &[u8], b: &[u8]) -> i32 {
        let (a, b) = (prefix(a), prefix(b));
        let mut scores = [0u16; ROW];
        for &left in a {
            let mut diagonal = 0u16;
            for (j, &right) in b.iter().enumerate() {
                let above = scores[j + 1];
                scores[j + 1] = if left == right {
                    diagonal + 1
                } else {
                    above.max(scores[j])
                };
                diagonal = above;
            }
        }
        i32::from(scores[b.len()])
    }

    fn naive_matching_chars_iwhite(a: &[u8], b: &[u8]) -> i32 {
        let mut left = [0u8; ROW];
        let mut right = [0u8; ROW];
        naive_matching_chars(without_white(a, &mut left), without_white(b, &mut right))
    }

    fn naive_linematch_nbuffers(raw_buffers: &[Vec<Option<&[u8]>>], white: bool) -> Vec<i32> {
        let lengths: Vec<i32> = raw_buffers.iter().map(|b| b.len() as i32).collect();
        let n = raw_buffers.len();
        let mut strides = vec![1; n];
        let mut total = 1usize;
        for (stride, &len) in strides.iter_mut().zip(&lengths).rev() {
            *stride = total;
            total *= len as usize + 1;
        }
        let mut offsets = vec![0; 1 << n];
        for mask in 1..offsets.len() {
            offsets[mask] = offsets[mask & (mask - 1)] + strides[mask.trailing_zeros() as usize];
        }
        let mut scores = vec![0i32; total];
        let mut choices: Vec<Vec<u8>> = vec![Vec::new(); total];
        let mut optimal = vec![0u8; total];
        let mut positions = [0usize; 8];
        loop {
            let mut available = 0u8;
            let mut lines = [None; 8];
            for (i, buf) in raw_buffers.iter().enumerate() {
                if positions[i] > 0 {
                    available |= 1 << i;
                    lines[i] = buf[positions[i] - 1];
                }
            }
            let index: usize = positions[..n]
                .iter()
                .zip(&strides)
                .map(|(p, s)| p * s)
                .sum();
            let reversed = available.reverse_bits();
            let mut subset = reversed;
            scores[index] = -1;
            while subset != 0 {
                let choice = subset.reverse_bits();
                let mut participating = [None; 8];
                for (i, line) in lines[..n].iter().enumerate() {
                    if choice & (1 << i) != 0 {
                        participating[i] = *line;
                    }
                }
                let mut pairs = 0;
                let mut sum = 0;
                for (i, a) in participating[..n].iter().enumerate() {
                    if let Some(a) = a {
                        for b in participating[i + 1..n].iter().flatten() {
                            sum += if white {
                                naive_matching_chars_iwhite(a, b)
                            } else {
                                naive_matching_chars(a, b)
                            };
                            pairs += 1;
                        }
                    }
                }
                let m = if pairs < 2 { sum } else { 2 * sum / pairs };
                let prev = index - offsets[usize::from(choice)];
                let sc = scores[prev] + m;
                if sc > scores[index] {
                    scores[index] = sc;
                    choices[index].clear();
                }
                if sc == scores[index] {
                    choices[index].push(choice);
                }
                subset = subset.wrapping_sub(1) & reversed;
            }
            let Some(dim) = (0..n).rev().find(|&d| positions[d] < raw_buffers[d].len()) else {
                break;
            };
            positions[dim] += 1;
            positions[dim + 1..n].fill(0);
        }
        struct Frame {
            index: usize,
            incoming: u8,
            next: usize,
            best: usize,
        }
        let width = offsets.len();
        let mut costs = vec![usize::MAX; total * width];
        let mut stack = vec![Frame {
            index: total - 1,
            incoming: 0,
            next: 0,
            best: usize::MAX,
        }];
        while let Some(frame) = stack.last_mut() {
            let idx = frame.index;
            let Some(&choice) = choices[idx].get(frame.next) else {
                costs[idx * width + usize::from(frame.incoming)] = if choices[idx].is_empty() {
                    0
                } else {
                    frame.best
                };
                stack.pop();
                continue;
            };
            let prev = idx - offsets[usize::from(choice)];
            let cost = costs[prev * width + usize::from(choice)];
            if cost == usize::MAX {
                stack.push(Frame {
                    index: prev,
                    incoming: choice,
                    next: 0,
                    best: usize::MAX,
                });
                continue;
            }
            let turns = cost + usize::from(choice != frame.incoming);
            if turns < frame.best {
                frame.best = turns;
                optimal[idx] = choice;
            }
            frame.next += 1;
        }
        let mut idx = total - 1;
        let mut out = Vec::new();
        while idx != 0 {
            let c = optimal[idx];
            out.push(i32::from(c));
            idx -= offsets[usize::from(c)];
        }
        out.reverse();
        out
    }

    fn split_raw_lines(mut bytes: Option<&[u8]>, len: i32) -> Vec<Option<&[u8]>> {
        (0..len)
            .map(|_| {
                let line = bytes;
                bytes = line.and_then(|b| b.get(line_len(b) + 1..));
                line
            })
            .collect()
    }

    #[test]
    fn fastforward_offset_advances_lines_safely() {
        let data = b"one\ntwo\nthree";
        assert_eq!(fastforward_offset(data, 1), Some(0));
        assert_eq!(fastforward_offset(data, 2), Some(4));
        assert_eq!(fastforward_offset(data, 3), Some(8));
        assert_eq!(fastforward_offset(data, 4), None);
    }

    #[test]
    fn bitparallel_lcs_matches_naive_across_lengths_and_bytes() {
        let mut state = 0x1234_5678_9abc_def0u64;
        let mut next_u64 = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };

        let lengths = [
            0, 1, 7, 16, 31, 63, 64, 65, 96, 127, 128, 129, 200, 798, 799, 800, 820,
        ];
        let mut matcher = BpMatcher::new();
        for &la in &lengths {
            for &lb in &[0, 1, 15, 63, 64, 65, 127, 128, 129, 250, 799, 805] {
                let a: Vec<u8> = (0..la)
                    .map(|_| match (next_u64() % 12) as u8 {
                        0 => b' ',
                        1 => b'\t',
                        2 => 0,
                        3 => 0xff,
                        k => b'a' + k,
                    })
                    .collect();
                let b: Vec<u8> = (0..lb)
                    .map(|_| match (next_u64() % 12) as u8 {
                        0 => b' ',
                        1 => b'\t',
                        2 => 0,
                        3 => 0xff,
                        k => b'a' + k,
                    })
                    .collect();
                assert_eq!(matching_chars(&a, &b), naive_matching_chars(&a, &b));
                assert_eq!(
                    matching_chars_iwhite(&a, &b),
                    naive_matching_chars_iwhite(&a, &b)
                );
                let pa = prefix(&a);
                let pb = prefix(&b);
                matcher.with_target(pb, |score_fn| {
                    assert_eq!(score_fn(pa), naive_matching_chars(&a, &b));
                });
            }
        }
    }

    #[test]
    fn linematch_2buf_and_3buf_match_naive_oracle() {
        let b0 = b"    let alpha = 1;\n    let beta = 2;\n    let gamma = 3;\n    let delta = 4;\n    // trailing";
        let b1 = b"    let alpha = 10;\n        let gamma = 3;\n    let extra = 99;\n    let delta = 4;\n";
        let b2 = b"    let beta = 2;\n    let gamma = 30;\n    let delta = 4;\n";

        for white in [false, true] {
            // 2-buffer parity (including unterminated last line in b0)
            let files2 = [Some(&b0[..]), Some(&b1[..])];
            let lens2 = [5, 4];
            let raw2 = vec![split_raw_lines(Some(b0), 5), split_raw_lines(Some(b1), 4)];
            let got2 = linematch_slices(&files2, &lens2, white);
            let exp2 = naive_linematch_nbuffers(&raw2, white);
            assert_eq!(got2, exp2, "2-buf mismatch (white={white})");

            // 3-buffer parity
            let files3 = [Some(&b0[..]), Some(&b1[..]), Some(&b2[..])];
            let lens3 = [5, 4, 3];
            let raw3 = vec![
                split_raw_lines(Some(b0), 5),
                split_raw_lines(Some(b1), 4),
                split_raw_lines(Some(b2), 3),
            ];
            let got3 = linematch_slices(&files3, &lens3, white);
            let exp3 = naive_linematch_nbuffers(&raw3, white);
            assert_eq!(got3, exp3, "3-buf mismatch (white={white})");
        }
    }

    #[test]
    fn linematch_ties_and_long_lines_match_naive_oracle() {
        // Identical/empty/long lines (>64 and >128 bytes) to exercise all BpMatcher tiers & tie breaks.
        let long_a = format!(
            "{}\n{}\n{}\n",
            "x".repeat(90),
            "ab".repeat(100),
            "y".repeat(40)
        );
        let long_b = format!(
            "{}\n{}\n{}\n",
            "ab".repeat(100),
            "x".repeat(90),
            "z".repeat(40)
        );
        let a = long_a.into_bytes();
        let b = long_b.into_bytes();
        for white in [false, true] {
            let files = [Some(a.as_slice()), Some(b.as_slice())];
            let lens = [3, 3];
            let raw = vec![split_raw_lines(Some(&a), 3), split_raw_lines(Some(&b), 3)];
            let got = linematch_slices(&files, &lens, white);
            let exp = naive_linematch_nbuffers(&raw, white);
            assert_eq!(got, exp, "long-line mismatch (white={white})");
        }
    }

    #[test]
    fn fuzz_2_to_4_buffers_ties_whitespace_iwhite_exact_oracle_parity() {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next_u64 = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };

        // Pool engineered for heavy tie-breaking: repeated lines, whitespace-only
        // variations, empty lines, shared prefixes/suffixes, and >64B / >128B lines.
        let long70 = format!("    let {} = compute_score(x, y);", "a".repeat(50));
        let long70_ws = format!("\t\tlet   {}   =  compute_score(x, y);", "a".repeat(50));
        let long140 = format!("prefix_{}_suffix", "bcdef".repeat(26));
        let long140_alt = format!("prefix_{}_suffix", "bcdeg".repeat(26));
        let pool: Vec<&[u8]> = vec![
            b"",
            b"   ",
            b"\t\t",
            b"a",
            b" a ",
            b"\ta\t",
            b"ab",
            b"ba",
            b"  let x = 1;",
            b"    let x = 1;",
            b"\tlet x = 2;",
            b"  let y = 1;",
            b"  return ok;",
            b"  return err;",
            long70.as_bytes(),
            long70_ws.as_bytes(),
            long140.as_bytes(),
            long140_alt.as_bytes(),
        ];

        let configs: &[(usize, usize, usize)] = &[
            // (num_buffers, max_lines_per_buf, iterations)
            (2, 8, 120),
            (3, 5, 80),
            (4, 3, 50),
        ];

        for &(nbuf, max_len, iters) in configs {
            for iter in 0..iters {
                let mut raw_storage: Vec<Vec<u8>> = Vec::with_capacity(nbuf);
                let mut lens: Vec<i32> = Vec::with_capacity(nbuf);
                let mut is_null: Vec<bool> = Vec::with_capacity(nbuf);

                for _ in 0..nbuf {
                    let line_count = (next_u64() % (max_len as u64 + 1)) as usize;
                    let null_buf = (next_u64() % 19) == 0;
                    is_null.push(null_buf);
                    lens.push(line_count as i32);
                    let mut buf = Vec::new();
                    if !null_buf && line_count > 0 {
                        // Sometimes produce fewer newline-terminated lines than `line_count`
                        // to exercise `None` lines inside `populate_2buf`/`populate_nbuf`.
                        let actual_lines = if (next_u64() % 11) == 0 {
                            (next_u64() % line_count as u64) as usize + 1
                        } else {
                            line_count
                        };
                        for li in 0..actual_lines {
                            let line = pool[(next_u64() as usize) % pool.len()];
                            buf.extend_from_slice(line);
                            // Sometimes omit trailing newline on the last line to test
                            // `without_white` NUL-append parity.
                            let omit_nl = li + 1 == actual_lines && (next_u64() % 3 == 0);
                            if !omit_nl {
                                buf.push(b'\n');
                            }
                        }
                    }
                    raw_storage.push(buf);
                }

                let mut exps = [Vec::new(), Vec::new()];
                {
                    let raw_oracle: Vec<Vec<Option<&[u8]>>> = raw_storage
                        .iter()
                        .zip(&lens)
                        .zip(&is_null)
                        .map(|((buf, &len), &null_flag)| {
                            let start = if null_flag {
                                None
                            } else {
                                Some(buf.as_slice())
                            };
                            split_raw_lines(start, len)
                        })
                        .collect();
                    for (wi, white) in [false, true].into_iter().enumerate() {
                        exps[wi] = if lens.iter().filter(|&&l| l > 0).count() <= 1 {
                            lens.iter()
                                .enumerate()
                                .find(|(_, l)| **l > 0)
                                .map(|(i, l)| vec![1 << i; *l as usize])
                                .unwrap_or_default()
                        } else {
                            naive_linematch_nbuffers(&raw_oracle, white)
                        };
                    }
                }

                let slices: Vec<Option<&[u8]>> = raw_storage
                    .iter()
                    .zip(&is_null)
                    .map(|(buf, &null_flag)| {
                        if null_flag {
                            None
                        } else {
                            Some(buf.as_slice())
                        }
                    })
                    .collect();

                for (wi, white) in [false, true].into_iter().enumerate() {
                    let got = linematch_slices(&slices, &lens, white);
                    assert_eq!(
                        got, exps[wi],
                        "fuzz mismatch nbuf={nbuf} iter={iter} white={white} lens={lens:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn linematch_guards_tensor_overflow_and_invalid_counts() {
        // Multi-buffer tensor product overflowing usize must return None/empty without panicking.
        assert!(Tensor::try_new(&[100_000, 100_000, 100_000, 100_000]).is_none());
        assert!(Tensor::try_new(&[-1, 2]).is_none());
        assert!(Tensor::try_new(&[1; 9]).is_none());

        let overflow_lens = [100_000, 100_000, 100_000, 100_000];
        let got = linematch_slices(&[None; 4], &overflow_lens, false);
        assert!(got.is_empty());

        let mut out: *mut i32 = core::ptr::null_mut();
        // SAFETY: `out` is a valid local pointer; `n = 9` triggers the early guard before pointer reads.
        let count = unsafe {
            reovim_linematch_nbuffers(core::ptr::null(), core::ptr::null(), 9, &mut out, false)
        };
        assert_eq!(count, 0);
        assert!(out.is_null());
    }
}
