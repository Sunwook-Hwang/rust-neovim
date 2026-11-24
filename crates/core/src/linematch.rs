//! Byte-based line similarity for Neovim's multi-buffer diff alignment.
use core::slice;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct File {
    pub(crate) data: *mut u8,
    pub(crate) size: i32,
}

impl File {
    unsafe fn bytes(&self) -> &[u8] {
        if self.size == 0 {
            &[]
        } else {
            unsafe { slice::from_raw_parts(self.data, self.size as usize) }
        }
    }
}

const ROW: usize = 800;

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

// Longest common subsequence, in bytes. The diagonal belongs to the previous row.
fn matching_chars(a: &[u8], b: &[u8]) -> i32 {
    let (a, b) = (prefix(a), prefix(b));
    let mut scores = [0u16; ROW];
    for &left in a {
        let mut diagonal = 0;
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
    // The pinned whitespace scorer includes Lua's trailing NUL on a short
    // unterminated line. Supply it explicitly, without reading past mmfile.size.
    if bytes.len() < ROW {
        out[used] = 0;
        used += 1;
    }
    &out[..used]
}

fn matching_chars_iwhite(a: &[u8], b: &[u8]) -> i32 {
    let mut left = [0; ROW];
    let mut right = [0; ROW];
    matching_chars(without_white(a, &mut left), without_white(b, &mut right))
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_linematch_line_len(file: *const File) -> usize {
    unsafe { line_len((*file).bytes()) }
}

/// # Safety
/// Both descriptors and their indicated bytes must be readable for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_linematch_matching_chars(a: *const File, b: *const File) -> i32 {
    unsafe { matching_chars((*a).bytes(), (*b).bytes()) }
}

/// # Safety
/// Both descriptors and their indicated bytes must be readable for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_linematch_matching_chars_iwhite(
    a: *const File,
    b: *const File,
) -> i32 {
    unsafe { matching_chars_iwhite((*a).bytes(), (*b).bytes()) }
}

/// # Safety
/// The array holds at most eight live descriptors. A null data pointer denotes an absent line.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_linematch_count_n_matched_chars(
    files: *const *const File,
    n: usize,
    white: bool,
) -> i32 {
    let mut lines = [None; 8];
    for (i, slot) in lines[..n].iter_mut().enumerate() {
        let f = unsafe { &**files.add(i) };
        if !f.data.is_null() {
            *slot = Some(unsafe { f.bytes() });
        }
    }
    count_n_matched_chars(&lines[..n], white)
}

impl File {
    /// Advance through newline-terminated lines while retaining the remainder of the original file.
    pub(crate) unsafe fn fastforward_buf_to_lnum(mut self, line: i32) -> Self {
        for _ in 1..line {
            let bytes = unsafe { self.bytes() };
            let n = line_len(bytes);
            if n == bytes.len() {
                return Self {
                    data: core::ptr::null_mut(),
                    size: 0,
                };
            }
            self.data = unsafe { self.data.add(n + 1) };
            self.size -= (n + 1) as i32;
        }
        self
    }
}

/// # Safety
/// The descriptor's data must be readable for its declared size.
pub unsafe extern "C" fn reovim_fastforward_buf_to_lnum(file: File, line: i32) -> File {
    unsafe { file.fastforward_buf_to_lnum(line) }
}

#[derive(Default)]
struct Cell {
    score: i32,
    choices: Vec<u8>,
    optimal: u8,
}

struct Tensor {
    strides: Vec<usize>,
    // A decision advances exactly the dimensions selected by its bits.
    offsets: Vec<usize>,
    cells: Vec<Cell>,
}

impl Tensor {
    fn new(lengths: &[i32]) -> Self {
        let mut strides = vec![1; lengths.len()];
        let mut cells = 1usize;
        for (stride, &len) in strides.iter_mut().zip(lengths).rev() {
            *stride = cells;
            cells = cells
                .checked_mul(len as usize + 1)
                .expect("linematch tensor too large");
        }
        let mut offsets = vec![0; 1 << lengths.len()];
        for mask in 1..offsets.len() {
            offsets[mask] = offsets[mask & (mask - 1)] + strides[mask.trailing_zeros() as usize];
        }
        Self {
            strides,
            offsets,
            cells: (0..cells).map(|_| Cell::default()).collect(),
        }
    }

    fn unwrap_indexes(&self, positions: &[usize]) -> usize {
        positions
            .iter()
            .zip(&self.strides)
            .map(|(p, stride)| p * stride)
            .sum()
    }

    fn try_possible_paths(
        &mut self,
        index: usize,
        lines: &[Option<&[u8]>],
        available: u8,
        white: bool,
    ) {
        // The original depth-first traversal takes the include branch first,
        // starting at buffer 0. Keep that order for ties.
        let reversed = available.reverse_bits();
        let mut subset = reversed;
        self.cells[index].score = -1;
        while subset != 0 {
            let choice = subset.reverse_bits();
            let mut participating = [None; 8];
            for (i, line) in lines.iter().enumerate() {
                if choice & (1 << i) != 0 {
                    participating[i] = *line;
                }
            }
            let previous = index - self.offsets[usize::from(choice)];
            let score = self.cells[previous].score
                + count_n_matched_chars(&participating[..lines.len()], white);
            let cell = &mut self.cells[index];
            if score > cell.score {
                cell.score = score;
                cell.choices.clear();
            }
            if score == cell.score {
                cell.choices.push(choice);
            }
            subset = subset.wrapping_sub(1) & reversed;
        }
    }

    fn populate_tensor(&mut self, buffers: &[Vec<Option<&[u8]>>], white: bool) {
        let n = buffers.len();
        let mut positions = [0; 8];
        let mut lines = [None; 8];
        loop {
            let mut available = 0;
            for (i, buf) in buffers.iter().enumerate() {
                if positions[i] > 0 {
                    available |= 1 << i;
                    lines[i] = buf[positions[i] - 1];
                }
            }
            let index = self.unwrap_indexes(&positions[..n]);
            self.try_possible_paths(index, &lines[..n], available, white);
            let Some(dim) = (0..n).rev().find(|&d| positions[d] < buffers[d].len()) else {
                break;
            };
            positions[dim] += 1;
            positions[dim + 1..n].fill(0);
        }
    }

    fn test_charmatch_paths(&mut self) {
        // A node has one saved output choice, but one minimum-turn cost per incoming
        // decision. A cache hit must leave its saved choice untouched.
        struct Frame {
            index: usize,
            incoming: u8,
            next: usize,
            best: usize,
        }
        impl Frame {
            fn new(index: usize, incoming: u8) -> Self {
                Self {
                    index,
                    incoming,
                    next: 0,
                    best: usize::MAX,
                }
            }
        }
        let width = self.offsets.len();
        let mut costs = vec![
            usize::MAX;
            self.cells
                .len()
                .checked_mul(width)
                .expect("linematch path cache too large")
        ];
        let mut stack = vec![Frame::new(self.cells.len() - 1, 0)];
        while let Some(frame) = stack.last_mut() {
            let index = frame.index;
            let cell = &mut self.cells[index];
            let Some(&choice) = cell.choices.get(frame.next) else {
                costs[index * width + usize::from(frame.incoming)] = if cell.choices.is_empty() {
                    0
                } else {
                    frame.best
                };
                stack.pop();
                continue;
            };
            let previous = index - self.offsets[usize::from(choice)];
            let cost = costs[previous * width + usize::from(choice)];
            if cost == usize::MAX {
                stack.push(Frame::new(previous, choice));
                continue;
            }
            let turns = cost + usize::from(choice != frame.incoming);
            if turns < frame.best {
                frame.best = turns;
                cell.optimal = choice;
            }
            frame.next += 1;
        }
    }
}

/// The descriptors borrow xdiff input storage for this invocation only.
pub(crate) unsafe fn linematch_nbuffers(files: &[File], lengths: &[i32], white: bool) -> Vec<i32> {
    debug_assert_eq!(files.len(), lengths.len());
    let only = lengths.iter().enumerate().filter(|(_, n)| **n > 0);
    if only.clone().count() <= 1 {
        return only
            .map(|(i, n)| vec![1 << i; *n as usize])
            .next()
            .unwrap_or_default();
    }
    let buffers: Vec<_> = files
        .iter()
        .zip(lengths)
        .map(|(file, &len)| {
            let mut remaining = if file.data.is_null() {
                None
            } else {
                Some(unsafe { file.bytes() })
            };
            (0..len)
                .map(|_| {
                    let line = remaining;
                    remaining = line.and_then(|b| b.get(line_len(b) + 1..));
                    line
                })
                .collect()
        })
        .collect();
    let mut tensor = Tensor::new(lengths);
    tensor.populate_tensor(&buffers, white);
    tensor.test_charmatch_paths();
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
    let mut input = [File {
        data: core::ptr::null_mut(),
        size: 0,
    }; 8];
    for (i, dst) in input[..n].iter_mut().enumerate() {
        *dst = unsafe { **files.add(i) };
    }
    let lengths = if n == 0 {
        &[]
    } else {
        unsafe { slice::from_raw_parts(lengths, n) }
    };
    let decisions = unsafe { linematch_nbuffers(&input[..n], lengths, white) };
    unsafe {
        *out = crate::allocation::xmalloc(core::mem::size_of_val(decisions.as_slice())).cast();
        core::ptr::copy_nonoverlapping(decisions.as_ptr(), *out, decisions.len());
    }
    decisions.len()
}

/// # Safety
/// Retains Neovim's `fastforward_buf_to_lnum` C entry point contract.
#[unsafe(export_name = "fastforward_buf_to_lnum")]
pub unsafe extern "C" fn entry_fastforward_buf_to_lnum(file: File, line: i32) -> File {
    unsafe { reovim_fastforward_buf_to_lnum(file, line) }
}

/// # Safety
/// Retains Neovim's `linematch_nbuffers` C entry point contract.
#[unsafe(export_name = "linematch_nbuffers")]
pub unsafe extern "C" fn entry_linematch_nbuffers(
    files: *const *const File,
    lengths: *const i32,
    n: usize,
    out: *mut *mut i32,
    white: bool,
) -> usize {
    unsafe { reovim_linematch_nbuffers(files, lengths, n, out, white) }
}
