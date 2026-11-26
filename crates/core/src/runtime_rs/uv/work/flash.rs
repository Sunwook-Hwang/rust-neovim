//! Native worker routines used by FLASH. Callers publish results on the editor thread.

use std::{
    borrow::Cow,
    collections::HashSet,
    fs::File,
    io::{self, BufRead, BufReader, BufWriter, Write},
    path::Path,
};

const TAG_HEADER: &[u8] = b"!_TAG_FILE_SORTED\t1\t/0=unsorted, 1=sorted/";
#[cfg(windows)]
const TAG_EOL: &[u8] = b"\r\n";
#[cfg(not(windows))]
const TAG_EOL: &[u8] = b"\n";

/// Write the merged tag index to the caller's temporary target.
/// A full index is already sorted by ctags and keeps the producer's order.
pub(crate) fn merge_tags(
    content: &[u8],
    path: &Path,
    target: &Path,
    replaced_files: &[u8],
    replace_all: bool,
) -> io::Result<()> {
    let mut lines: Vec<_> = content
        .split(|&byte| byte == b'\n')
        .filter(|line| !line.is_empty() && !line.starts_with(b"!_TAG_"))
        .map(Cow::Borrowed)
        .collect();

    if !replace_all {
        let replaced: HashSet<_> = replaced_files
            .split(|&byte| byte == 0)
            .filter(|file| !file.is_empty())
            .collect();
        if let Ok(file) = File::open(path) {
            let mut input = BufReader::new(file);
            let mut line = Vec::new();
            while input.read_until(b'\n', &mut line)? != 0 {
                if line.last() == Some(&b'\n') {
                    line.pop();
                    #[cfg(windows)]
                    if line.last() == Some(&b'\r') {
                        line.pop();
                    }
                }
                if !line.starts_with(b"!_TAG_") && !replaced.contains(tag_filename(&line).as_ref())
                {
                    lines.push(Cow::Owned(std::mem::take(&mut line)));
                } else {
                    line.clear();
                }
            }
        }
        lines.sort_unstable();
    }

    let mut output = BufWriter::new(File::create(target)?);
    output.write_all(TAG_HEADER)?;
    output.write_all(TAG_EOL)?;
    for line in lines {
        output.write_all(&line)?;
        output.write_all(TAG_EOL)?;
    }
    output.flush()
}

fn tag_filename(line: &[u8]) -> Cow<'_, [u8]> {
    let mut fields = line.splitn(3, |&byte| byte == b'\t');
    let Some([_, ..]) = fields.next() else {
        return Cow::Borrowed(b"");
    };
    let filename = fields.next().unwrap_or_default();
    if !filename.contains(&b'\\') {
        return Cow::Borrowed(filename);
    }
    let mut decoded = Vec::with_capacity(filename.len());
    let mut bytes = filename.iter().copied();
    while let Some(byte) = bytes.next() {
        if byte != b'\\' {
            decoded.push(byte);
            continue;
        }
        match bytes.next() {
            Some(b't') => decoded.push(b'\t'),
            Some(b'r') => decoded.push(b'\r'),
            Some(b'n') => decoded.push(b'\n'),
            Some(b'\\') | None => decoded.push(b'\\'),
            Some(other) => decoded.extend([b'\\', other]),
        }
    }
    Cow::Owned(decoded)
}

#[derive(Default)]
pub(crate) struct GitMarks {
    pub(crate) marks: Vec<(usize, &'static str, &'static str)>,
    pub(crate) hunks: Vec<[usize; 4]>,
}

/// Compute zero-based sign rows and vim.text.diff-style hunk indices.
pub(crate) fn compute_git_marks(
    base: &[u8],
    current: &[u8],
    count: usize,
    dos: bool,
    bom: bool,
) -> Result<GitMarks, xdiff::DiffError> {
    let base = if dos && base.windows(2).any(|window| window == b"\r\n") {
        Cow::Owned(
            base.iter()
                .copied()
                .enumerate()
                .filter_map(|(index, byte)| {
                    (byte != b'\r' || base.get(index + 1) != Some(&b'\n')).then_some(byte)
                })
                .collect(),
        )
    } else {
        Cow::Borrowed(base)
    };
    let base = if bom {
        base.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&base)
    } else {
        &base
    };
    let old: Vec<_> = base.split(|&byte| byte == b'\n').take(20_002).collect();
    if old.len() > 20_001 {
        return Ok(GitMarks::default());
    }

    let mut hunks = Vec::new();
    let params = xdiff::Params {
        flags: xdiff::XDF_HISTOGRAM_DIFF,
        ..Default::default()
    };
    xdiff::diff_hunks(
        base,
        current,
        &params,
        &xdiff::EmitConfig::default(),
        |old_start, removed, new_start, added| {
            hunks.push([
                old_start as usize,
                removed as usize,
                new_start as usize,
                added as usize,
            ]);
            0
        },
    )?;
    if hunks.iter().map(|hunk| hunk[3].max(1)).sum::<usize>() > 2_000 {
        return Ok(GitMarks::default());
    }

    let new: Vec<_> = current.split(|&byte| byte == b'\n').collect();
    let mut result = GitMarks::default();
    let mut budget = 4_096;
    for [start_old, removed, start_new, added] in hunks {
        let changed = changed_lines(
            &old[start_old..start_old + removed],
            &new[start_new..start_new + added],
            &mut budget,
        );
        let display_start = start_new + usize::from(added > 0);
        for offset in 0..added.max(1) {
            let (mut text, highlight) = match changed.get(offset) {
                None => ("-", "DiffDelete"),
                Some(true) => ("~", "DiffChange"),
                Some(false) => ("+", "DiffAdd"),
            };
            if added > 0 && removed > added && offset == added - 1 {
                text = "~-";
            }
            let row = (display_start + offset).min(count).saturating_sub(1);
            result.marks.push((row, text, highlight));
        }
        result.hunks.push([
            start_old + usize::from(removed > 0),
            removed,
            display_start,
            added,
        ]);
    }
    Ok(result)
}

#[derive(Clone, Copy)]
enum Step {
    Pair,
    Add,
    Delete,
}

fn changed_lines(old: &[&[u8]], new: &[&[u8]], budget: &mut usize) -> Vec<bool> {
    let (removed, added) = (old.len(), new.len());
    if removed == 0 || added == 0 {
        return vec![false; added];
    }
    if removed == added
        || removed > *budget / added
        || old.iter().chain(new).any(|line| line.len() > 256)
    {
        return vec![true; added];
    }
    *budget -= removed * added;

    let width = added + 1;
    let size = (removed + 1) * width;
    let mut costs = vec![0.0; size];
    let mut steps = vec![Step::Pair; size];
    for (j, cost) in costs[..width].iter_mut().enumerate() {
        *cost = j as f64;
    }
    for (i, left) in old.iter().enumerate() {
        let row = (i + 1) * width;
        costs[row] = (i + 1) as f64;
        for (j, right) in new.iter().enumerate() {
            let position = row + j + 1;
            let pair = costs[position - width - 1] + pair_cost(left, right);
            let add = costs[position - 1] + 1.0;
            let delete = costs[position - width] + 1.0;
            let (mut best, mut step) = (pair, Step::Pair);
            if add < best {
                (best, step) = (add, Step::Add);
            }
            if delete < best {
                (best, step) = (delete, Step::Delete);
            }
            costs[position] = best;
            steps[position] = step;
        }
    }

    let (mut i, mut j) = (removed, added);
    let mut changed = vec![false; added];
    while i > 0 && j > 0 {
        match steps[i * width + j] {
            Step::Pair => {
                changed[j - 1] = true;
                i -= 1;
                j -= 1;
            }
            Step::Add => j -= 1,
            Step::Delete => i -= 1,
        }
    }
    changed
}

fn pair_cost(left: &[u8], right: &[u8]) -> f64 {
    fn blank(line: &[u8]) -> bool {
        line.iter()
            .all(|byte| byte.is_ascii_whitespace() || *byte == b'\x0b')
    }

    if left == right {
        return 0.0;
    }
    if blank(left) != blank(right) {
        return 1.95;
    }
    let prefix = left.iter().zip(right).take_while(|(a, b)| a == b).count();
    let suffix = left
        .iter()
        .rev()
        .zip(right.iter().rev())
        .take(left.len().min(right.len()) - prefix)
        .take_while(|(a, b)| a == b)
        .count();
    1.8 - (prefix + suffix) as f64 / left.len().max(right.len()).max(1) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_fields_preserve_bytes_and_decode_ctags_escapes() {
        assert_eq!(
            tag_filename(b"tag\t\xff/a\\tb\\nc\\rd\\\\e\\xf\\\t1").as_ref(),
            b"\xff/a\tb\nc\rd\\e\\xf\\"
        );
        assert_eq!(tag_filename(b"\tfile\t1").as_ref(), b"");
    }

    #[test]
    fn tag_merge_filters_replaced_files_and_preserves_full_build_order() {
        use std::fs;
        let dir = std::env::temp_dir().join(format!("rvi-tags-work-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let index = dir.join("tags");
        let target = dir.join("tags.tmp");
        fs::write(
            &index,
            b"!_TAG_PROGRAM_NAME\tctags\nold\twith\\ttab\t1\nzeta\traw\xff\t2\n\tmalformed\t3\n",
        )
        .unwrap();

        merge_tags(
            b"!_TAG_OUTPUT_MODE\tu-ctags\nalpha\tchanged\t1\n\n",
            &index,
            &target,
            b"missing\0with\ttab",
            false,
        )
        .unwrap();
        let incremental = fs::read(&target).unwrap();
        merge_tags(
            b"zeta\traw\xff\t2\nalpha\tchanged\t1\n",
            &index,
            &target,
            b"",
            true,
        )
        .unwrap();
        let full = fs::read(&target).unwrap();
        fs::remove_dir_all(&dir).unwrap();

        assert_eq!(
            incremental,
            [
                TAG_HEADER,
                TAG_EOL,
                b"\tmalformed\t3",
                TAG_EOL,
                b"alpha\tchanged\t1",
                TAG_EOL,
                b"zeta\traw\xff\t2",
                TAG_EOL,
            ]
            .concat()
        );
        assert_eq!(
            full,
            [
                TAG_HEADER,
                TAG_EOL,
                b"zeta\traw\xff\t2",
                TAG_EOL,
                b"alpha\tchanged\t1",
                TAG_EOL,
            ]
            .concat()
        );
    }

    #[test]
    fn git_index_normalization_and_hunk_coordinates() {
        let result =
            compute_git_marks(b"\xef\xbb\xbfa\r\nold\r\n", b"a\nnew\n", 2, true, true).unwrap();
        assert_eq!(result.hunks, [[2, 1, 2, 1]]);
        assert_eq!(result.marks, [(1, "~", "DiffChange")]);

        let result = compute_git_marks(b"a\nold\n", b"a\n", 1, false, false).unwrap();
        assert_eq!(result.hunks, [[2, 1, 1, 0]]);
        assert_eq!(result.marks, [(0, "-", "DiffDelete")]);
    }

    #[test]
    fn git_aligns_an_added_line_and_bounds_the_sign_count() {
        let result = compute_git_marks(
            b"function old()\n",
            b"import A\nfunction new()\n",
            2,
            false,
            false,
        )
        .unwrap();
        assert_eq!(result.marks, [(0, "+", "DiffAdd"), (1, "~", "DiffChange")]);
        let result =
            compute_git_marks(b"", &b"added\n".repeat(2_001), 2_001, false, false).unwrap();
        assert!(result.marks.is_empty() && result.hunks.is_empty());
    }
}
