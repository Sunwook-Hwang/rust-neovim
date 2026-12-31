//! Compiled terminfo reader, a pure-Rust port of unibilium 2.1.4's
//! `unibi_from_term` and `unibi_from_mem`, including their quirks: numbers above
//! the format's signed range read as -1, a table's last byte is forced to NUL,
//! files are read up to 32 KiB, and an extended section with overlapping string
//! values rejects the whole entry. Capability indices are unibilium enum values.
//! Self-contained (std only) so `tests/terminfo_reader_verify.py` can build it
//! with `rustc --test` and diff it against libunibilium.
// The notice of unibilium.c, which has `unibi_from_mem`. uniutil.c, which has `unibi_from_term`, has the same one with
// "Copyright 2008, 2010, 2012 Lukas Mai.". The licences are in third_party/unibilium.
//
// Copyright 2008, 2010, 2012, 2013, 2015 Lukas Mai.
//
// This file is part of unibilium.
//
// Unibilium is free software: you can redistribute it and/or modify
// it under the terms of the GNU Lesser General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// Unibilium is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Lesser General Public License for more details.
//
// You should have received a copy of the GNU Lesser General Public License
// along with unibilium.  If not, see <http://www.gnu.org/licenses/>.
use std::{
    ffi::{CStr, OsString},
    fs::File,
    io::{ErrorKind, Read},
    path::PathBuf,
};

const BOOLS: usize = 44;
const NUMS: usize = 39;
const STRS: usize = 414;
// Each following enum starts at the preceding enum's end sentinel; its first value comes next.
const NUM_BASE: i32 = BOOLS as i32 + 2;
const STR_BASE: i32 = NUM_BASE + NUMS as i32 + 1;
const MAX_BUF: u64 = 32768;
const MAGIC_16BIT: u16 = 0o432;
const MAGIC_32BIT: u16 = 0o1036;

/// The directories nvim's bundled unibilium searches last, on every platform. They are part of the
/// behaviour, not of the build machine: another package's database (Homebrew's ncurses) names keys
/// and styles that nvim's own data does not.
const TERMINFO_DIRS: &[u8] = b"/etc/terminfo:/lib/terminfo:/usr/share/terminfo:/usr/lib/terminfo:/usr/local/share/terminfo:/usr/local/lib/terminfo";

pub(crate) struct Terminfo {
    bools: [bool; BOOLS],
    nums: [i32; NUMS],
    /// Offsets into `table`.
    strs: [Option<usize>; STRS],
    table: Vec<u8>,
    ext_bools: Vec<bool>,
    ext_nums: Vec<i32>,
    /// Offsets into `ext_table`.
    ext_strs: Vec<Option<usize>>,
    /// Offsets into `ext_table`: bool names, then num names, then str names.
    ext_names: Vec<usize>,
    ext_table: Vec<u8>,
}

/// Why a lookup step failed, in the errno classes `unibi_from_term` branches on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Miss {
    /// ENOENT
    Absent,
    /// EPERM or EACCES
    Denied,
    /// Any other errno, including parse errors; stops the search.
    Fatal,
}

struct Env {
    terminfo: Option<Vec<u8>>,
    home: Option<Vec<u8>>,
    terminfo_dirs: Option<Vec<u8>>,
}

impl Terminfo {
    /// `unibi_from_term`: `$TERMINFO`, `$HOME/.terminfo`, then `$TERMINFO_DIRS` or, when that is
    /// not set, the compiled-in directories.
    pub(crate) fn from_term(term: &[u8]) -> Option<Self> {
        let var = |name| std::env::var_os(name).map(OsString::into_encoded_bytes);
        let env = Env {
            terminfo: var("TERMINFO"),
            home: var("HOME"),
            terminfo_dirs: var("TERMINFO_DIRS"),
        };
        lookup(term, &env, TERMINFO_DIRS).ok()
    }

    pub(crate) fn get_bool(&self, v: i32) -> bool {
        index(v, 1, BOOLS).is_some_and(|i| self.bools[i])
    }

    pub(crate) fn get_num(&self, v: i32) -> i32 {
        index(v, NUM_BASE, NUMS).map_or(-2, |i| self.nums[i])
    }

    pub(crate) fn get_str(&self, v: i32) -> Option<&CStr> {
        let off = self.strs[index(v, STR_BASE, STRS)?]?;
        cstr_at(&self.table, off)
    }

    pub(crate) fn ext_bool_names(&self) -> impl Iterator<Item = &CStr> {
        self.ext_names[..self.ext_bools.len()]
            .iter()
            .filter_map(|&off| cstr_at(&self.ext_table, off))
    }

    /// `(name, value)` for each extended string capability, in file order.
    pub(crate) fn ext_strs(&self) -> impl Iterator<Item = (&CStr, Option<&CStr>)> {
        let names = &self.ext_names[self.ext_bools.len() + self.ext_nums.len()..];
        names
            .iter()
            .zip(&self.ext_strs)
            .filter_map(|(&name, &value)| {
                let value = value.and_then(|off| cstr_at(&self.ext_table, off));
                Some((cstr_at(&self.ext_table, name)?, value))
            })
    }

    /// `unibi_from_mem`.
    fn parse(mut p: &[u8]) -> Option<Self> {
        let header = take(&mut p, 12)?;
        let magic = u16_at(header, 0);
        if magic != MAGIC_16BIT && magic != MAGIC_32BIT {
            return None;
        }
        let numsize = if magic == MAGIC_16BIT { 2 } else { 4 };
        let [namlen, boollen, numlen, strslen, tablsz] =
            [2, 4, 6, 8, 10].map(|at| usize::from(u16_at(header, at)));

        take(&mut p, namlen)?;
        let mut bools = [false; BOOLS];
        for (slot, &b) in bools.iter_mut().zip(take(&mut p, boollen)?) {
            *slot = b != 0;
        }
        if (namlen + boollen) % 2 == 1 && !p.is_empty() {
            p = &p[1..];
        }
        let mut nums = [-1; NUMS];
        let raw = take(&mut p, numlen * numsize)?;
        for (i, slot) in nums.iter_mut().enumerate().take(numlen) {
            *slot = num_at(raw, i, numsize);
        }
        let mut strs = [None; STRS];
        let raw = take(&mut p, strslen * 2)?;
        for (i, slot) in strs.iter_mut().enumerate().take(strslen) {
            *slot = usize::try_from(short_at(raw, i * 2))
                .ok()
                .filter(|&off| off < tablsz);
        }
        let table = nul_terminated(take(&mut p, tablsz)?);
        if tablsz % 2 == 1 && !p.is_empty() {
            p = &p[1..];
        }
        let mut term = Terminfo {
            bools,
            nums,
            strs,
            table,
            ext_bools: Vec::new(),
            ext_nums: Vec::new(),
            ext_strs: Vec::new(),
            ext_names: Vec::new(),
            ext_table: Vec::new(),
        };
        if p.len() >= 10 {
            let lens = [0, 2, 4, 6, 8].map(|at| u16_at(p, at));
            if lens.iter().all(|&n| n <= 0x7fff) {
                p = &p[10..];
                term.parse_ext(p, lens.map(usize::from), numsize)?;
            }
        }
        Some(term)
    }

    fn parse_ext(&mut self, mut p: &[u8], lens: [usize; 5], numsize: usize) -> Option<()> {
        let [boollen, numlen, strslen, _offlen, tablsz] = lens;
        let alllen = boollen + numlen + strslen;
        let need = boollen + boollen % 2 + numlen * numsize + strslen * 2 + alllen * 2 + tablsz;
        if p.len() < need {
            return None;
        }
        self.ext_bools = take(&mut p, boollen)?.iter().map(|&b| b != 0).collect();
        if boollen % 2 == 1 {
            p = &p[1..];
        }
        let raw = take(&mut p, numlen * numsize)?;
        self.ext_nums = (0..numlen).map(|i| num_at(raw, i, numsize)).collect();
        let str_offs = take(&mut p, strslen * 2)?;
        let name_offs = take(&mut p, alllen * 2)?;
        let raw_table = &p[..tablsz];

        let (mut s_max, mut s_sum) = (0, 0);
        self.ext_strs = (0..strslen)
            .map(|i| {
                let off = usize::try_from(short_at(str_offs, i * 2))
                    .ok()
                    .filter(|&off| off < tablsz)?;
                let end = raw_table[off..]
                    .iter()
                    .position(|&b| b == 0)
                    .map_or(tablsz, |nul| off + nul + 1);
                s_sum += end - off;
                s_max = s_max.max(end);
                Some(off)
            })
            .collect();
        if s_max != s_sum {
            return None;
        }
        self.ext_names = (0..alllen)
            .map(|i| {
                usize::try_from(short_at(name_offs, i * 2))
                    .ok()
                    .filter(|&off| off < tablsz - s_sum)
                    .map(|off| s_sum + off)
            })
            .collect::<Option<_>>()?;
        self.ext_table = nul_terminated(raw_table);
        Some(())
    }
}

fn index(v: i32, base: i32, len: usize) -> Option<usize> {
    usize::try_from(v - base).ok().filter(|&i| i < len)
}

fn cstr_at(table: &[u8], off: usize) -> Option<&CStr> {
    CStr::from_bytes_until_nul(table.get(off..)?).ok()
}

fn take<'a>(p: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (head, rest) = p.split_at_checked(n)?;
    *p = rest;
    Some(head)
}

fn u16_at(p: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([p[at], p[at + 1]])
}

/// `get_short16`: values above 0x7fff (absent, cancelled) read as -1.
fn short_at(p: &[u8], at: usize) -> i32 {
    let n = u16_at(p, at);
    if n <= 0x7fff { i32::from(n) } else { -1 }
}

fn num_at(p: &[u8], i: usize, numsize: usize) -> i32 {
    if numsize == 2 {
        return short_at(p, i * 2);
    }
    let n = u32::from_le_bytes([p[i * 4], p[i * 4 + 1], p[i * 4 + 2], p[i * 4 + 3]]);
    i32::try_from(n).unwrap_or(-1)
}

fn nul_terminated(raw: &[u8]) -> Vec<u8> {
    let mut table = raw.to_vec();
    if let Some(last) = table.last_mut() {
        *last = 0;
    }
    table
}

fn path(bytes: Vec<u8>) -> PathBuf {
    #[cfg(unix)]
    {
        <OsString as std::os::unix::ffi::OsStringExt>::from_vec(bytes).into()
    }
    #[cfg(not(unix))]
    {
        String::from_utf8_lossy(&bytes).into_owned().into()
    }
}

/// `unibi_from_file`: read at most 32 KiB, then parse.
fn from_file(path: PathBuf) -> Result<Terminfo, Miss> {
    let miss = |e: std::io::Error| match e.kind() {
        ErrorKind::NotFound => Miss::Absent,
        ErrorKind::PermissionDenied => Miss::Denied,
        _ => Miss::Fatal,
    };
    let mut buf = Vec::new();
    File::open(path)
        .map_err(miss)?
        .take(MAX_BUF)
        .read_to_end(&mut buf)
        .map_err(miss)?;
    Terminfo::parse(&buf).ok_or(Miss::Fatal)
}

/// `from_dir`: `<dir>[/<mid>]/<c>/<term>`, then `<dir>[/<mid>]/<hex of c>/<term>`
/// when the first path does not exist.
fn from_dir(dir: &[u8], mid: Option<&[u8]>, term: &[u8]) -> Result<Terminfo, Miss> {
    let candidate = |bucket: &[u8]| {
        let mut p = dir.to_vec();
        p.push(b'/');
        if let Some(mid) = mid {
            p.extend_from_slice(mid);
            p.push(b'/');
        }
        p.extend_from_slice(bucket);
        p.push(b'/');
        p.extend_from_slice(term);
        path(p)
    };
    match from_file(candidate(&term[..1])) {
        Err(Miss::Absent) => from_file(candidate(format!("{:02x}", term[0]).as_bytes())),
        found => found,
    }
}

/// `from_dirs`: a `:`-separated list; empty entries are skipped.
fn from_dirs(list: &[u8], term: &[u8]) -> Result<Terminfo, Miss> {
    for dir in list.split(|&b| b == b':').filter(|dir| !dir.is_empty()) {
        match from_dir(dir, None, term) {
            Err(Miss::Absent | Miss::Denied) => {}
            done => return done,
        }
    }
    Err(Miss::Absent)
}

fn lookup(term: &[u8], env: &Env, default_dirs: &[u8]) -> Result<Terminfo, Miss> {
    if term.is_empty() || term[0] == b'.' || term.contains(&b'/') {
        return Err(Miss::Fatal);
    }
    if let Some(dir) = &env.terminfo
        && let Ok(found) = from_dir(dir, None, term)
    {
        return Ok(found);
    }
    if let Some(home) = &env.home {
        match from_dir(home, Some(b".terminfo"), term) {
            Err(Miss::Absent | Miss::Denied) => {}
            done => return done,
        }
    }
    from_dirs(env.terminfo_dirs.as_deref().unwrap_or(default_dirs), term)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write;

    /// Same format as `tests/fixtures/terminfo/unibi_dump.c`.
    fn dump(label: &str, term: Option<&Terminfo>) -> String {
        let hex = |s: Option<&CStr>| match s {
            None => "-".to_owned(),
            Some(s) if s.is_empty() => "\"\"".to_owned(),
            Some(s) => s.to_bytes().iter().map(|b| format!("{b:02x}")).collect(),
        };
        let mut out = format!("== {label}\n");
        let Some(t) = term else {
            out.push_str("fail\n");
            return out;
        };
        out.push_str("b ");
        out.extend(t.bools.iter().map(|&b| if b { '1' } else { '0' }));
        out.push_str("\nn");
        for n in t.nums {
            write!(out, " {n}").unwrap();
        }
        out.push('\n');
        for i in 0..STRS {
            if let Some(s) = t.get_str(STR_BASE + i as i32) {
                writeln!(out, "s {i} {}", hex(Some(s))).unwrap();
            }
        }
        let name = |i: usize| hex(cstr_at(&t.ext_table, t.ext_names[i]));
        for (i, b) in t.ext_bools.iter().enumerate() {
            writeln!(out, "xb {} {}", name(i), u8::from(*b)).unwrap();
        }
        for (i, n) in t.ext_nums.iter().enumerate() {
            writeln!(out, "xn {} {n}", name(t.ext_bools.len() + i)).unwrap();
        }
        for (name, value) in t.ext_strs() {
            writeln!(out, "xs {} {}", hex(Some(name)), hex(value)).unwrap();
        }
        out
    }

    macro_rules! fixtures {
        ($($name:literal),*) => {
            [$(($name, &include_bytes!(concat!(
                "../../../../tests/fixtures/terminfo/", $name))[..])),*]
        };
    }

    /// Compiled entries and their libunibilium dump, recorded while rvi still
    /// linked unibilium (regenerate with `tests/terminfo_reader_verify.py --record`).
    #[test]
    fn recorded_fixtures_match_unibilium() {
        let files = fixtures!(
            "xterm-256color",
            "screen-256color",
            "tmux-256color",
            "alacritty",
            "wezterm",
            "vt100",
            "dumb",
            "xterm-direct",
            "ghostty",
            "legacy-xterm-256color"
        );
        let mut got = String::new();
        for (name, bytes) in files {
            got += &dump(name, Terminfo::parse(bytes).as_ref());
        }
        let want = include_str!("../../../../tests/fixtures/terminfo/unibilium.dump");
        assert_eq!(got, want);
    }

    #[test]
    fn absolute_unibilium_ids_select_the_expected_capabilities() {
        let entry = include_bytes!("../../../../tests/fixtures/terminfo/xterm-256color");
        let term = Terminfo::parse(entry).unwrap();
        // These are unibilium's public enum values, including gaps between enum ranges.
        assert_eq!(term.get_num(46), 80); // columns
        assert_eq!(term.get_num(48), 24); // lines
        assert_eq!(term.get_num(59), 256); // max_colors
        assert_eq!(term.get_num(45), -2); // numeric range sentinel
        assert_eq!(term.get_str(85), None); // string range sentinel
        assert_eq!(term.get_str(91), Some(c"\x1b[H\x1b[2J")); // clear_screen
        assert_eq!(term.get_str(114), Some(c"\x1b[?1049h\x1b[22;0;0t")); // enter_ca_mode
        assert_eq!(term.get_str(125), Some(c"\x1b(B\x1b[m")); // exit_attribute_mode
    }

    #[test]
    fn every_numeric_and_string_id_matches_unibilium() {
        let entry = include_bytes!("../../../../tests/fixtures/terminfo/absolute-ids");
        let term = Terminfo::parse(entry).unwrap();
        let map = include_str!("../../../../tests/fixtures/terminfo/absolute-ids.dump");
        let mut numeric_count = 0;
        let mut string_count = 0;
        for line in map.lines() {
            let fields: Vec<_> = line.split_ascii_whitespace().collect();
            let [kind, id, name, value] = fields.as_slice() else {
                panic!("invalid capability row {line:?}");
            };
            let id = id.parse::<i32>().unwrap();
            match *kind {
                "n" => {
                    assert_eq!(
                        term.get_num(id),
                        value.parse::<i32>().unwrap(),
                        "{name} ({id})"
                    );
                    numeric_count += 1;
                }
                "s" => {
                    assert_eq!(
                        term.get_str(id).map(CStr::to_bytes),
                        Some(value.as_bytes()),
                        "{name} ({id})",
                    );
                    string_count += 1;
                }
                _ => panic!("unknown capability kind {kind:?}"),
            }
        }
        assert_eq!((numeric_count, string_count), (NUMS, STRS));
    }

    /// Full differential: `RVI_TERMINFO_DUMP` names a `unibi_dump` output whose
    /// labels are file paths (parsed with `from_file`) or terminal names (looked
    /// up with `from_term` in the live environment).
    #[test]
    #[ignore]
    fn differential_against_unibilium_dump() {
        let path = std::env::var("RVI_TERMINFO_DUMP").expect("RVI_TERMINFO_DUMP");
        let want = std::fs::read_to_string(path).unwrap();
        let mut count = 0;
        for record in want.split("== ").skip(1) {
            let label = record.lines().next().unwrap();
            let term = if label.contains('/') {
                from_file(PathBuf::from(label)).ok()
            } else {
                Terminfo::from_term(label.as_bytes())
            };
            assert_eq!(
                dump(label, term.as_ref()),
                format!("== {record}"),
                "{label}"
            );
            count += 1;
        }
        println!("terminfo differential: {count} entries match");
    }

    fn write_entry(dir: &std::path::Path, bucket: &str, name: &str, bytes: &[u8]) {
        std::fs::create_dir_all(dir.join(bucket)).unwrap();
        std::fs::write(dir.join(bucket).join(name), bytes).unwrap();
    }

    #[test]
    fn lookup_order_matches_unibilium() {
        let entry = include_bytes!("../../../../tests/fixtures/terminfo/vt100");
        let root = std::env::temp_dir().join(format!("rvi-terminfo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bytes = |p: &std::path::Path| p.to_str().unwrap().as_bytes().to_vec();
        let (hexdir, letter, bad) = (root.join("hex"), root.join("letter"), root.join("bad"));
        write_entry(&hexdir, "72", "rvi-test", entry);
        write_entry(&letter, "r", "rvi-test", entry);
        write_entry(&bad, "r", "rvi-test", b"not terminfo");
        let env = |terminfo: Option<&std::path::Path>, dirs: &[u8]| Env {
            terminfo: terminfo.map(bytes),
            home: Some(bytes(&root.join("nohome"))),
            terminfo_dirs: Some(dirs.to_vec()),
        };
        let none = b"/nonexistent".as_slice();
        // macOS-style hex buckets and first-letter buckets.
        assert!(lookup(b"rvi-test", &env(Some(&hexdir), b""), none).is_ok());
        assert!(lookup(b"rvi-test", &env(None, &bytes(&letter)), none).is_ok());
        // A broken $TERMINFO entry is skipped; a broken TERMINFO_DIRS entry stops the search.
        assert!(lookup(b"rvi-test", &env(Some(&bad), &bytes(&letter)), none).is_ok());
        let list = [bytes(&bad), bytes(&letter)].join(&b':');
        assert_eq!(
            lookup(b"rvi-test", &env(None, &list), none).err(),
            Some(Miss::Fatal)
        );
        // Empty TERMINFO_DIRS entries are skipped.
        let list = [b"".to_vec(), b"".to_vec(), bytes(&letter)].join(&b':');
        assert!(lookup(b"rvi-test", &env(None, &list), none).is_ok());
        // $TERMINFO_DIRS replaces the compiled-in list, even when it is empty.
        for dirs in [&b"/nonexistent"[..], b""] {
            assert!(lookup(b"rvi-test", &env(None, dirs), &bytes(&letter)).is_err());
        }
        let unset = Env {
            terminfo_dirs: None,
            ..env(None, b"")
        };
        assert!(lookup(b"rvi-test", &unset, &bytes(&letter)).is_ok());
        for bad_name in [&b""[..], b".x", b"a/b"] {
            assert!(lookup(bad_name, &env(Some(&letter), b""), none).is_err());
        }
        std::fs::remove_dir_all(&root).unwrap();
    }
}
