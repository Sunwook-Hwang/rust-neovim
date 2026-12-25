//! Profile reports traverse Native script/function objects without C control loops.
use super::*;
use crate::ffi::libc_ext::{fclose, fwrite};
use crate::profile_retired::{
    IOSIZE, add_profile_wait_time, ex_breakadd, expand_env_save_opt, func_tbl_get, get_scriptname,
    hash_removed, os_fopen, os_hrtime, profile_fname, reovim_profile_error,
    reovim_profile_not_open, reovim_profile_set_flag, script_items, set_profile_fname,
    set_profile_wait_time, vim_fgets, xfree,
};
use crate::value::abi_types::ExCommand;
use core::{ffi::CStr, mem::offset_of};
use std::io::Write as _;

/// Typed `:profile` subcommand parsed from command arguments.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ProfileCommand<'a> {
    Start(&'a [u8]),
    Stop,
    Pause,
    Continue,
    Dump,
    BreakAdd,
}

impl<'a> ProfileCommand<'a> {
    /// Parses the `:profile` argument byte slice into a typed subcommand.
    pub(crate) fn parse(arg: &'a [u8]) -> Self {
        let word_end = arg
            .iter()
            .position(|&b| matches!(b, b' ' | b'\t'))
            .unwrap_or(arg.len());
        let word = &arg[..word_end];
        let mut tail_start = word_end;
        while tail_start < arg.len() && matches!(arg[tail_start], b' ' | b'\t') {
            tail_start += 1;
        }
        let tail = &arg[tail_start..];
        if word == b"start" && !tail.is_empty() {
            return Self::Start(tail);
        }
        match arg {
            b"stop" => Self::Stop,
            b"pause" => Self::Pause,
            b"continue" => Self::Continue,
            b"dump" => Self::Dump,
            _ => Self::BreakAdd,
        }
    }
}

/// Pure Safe Rust formatter for the 28-column profile count/total/self prefix.
pub(crate) fn format_profile_report_prefix(
    count: i32,
    total: u64,
    own: u64,
    prefer_self: bool,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(32);
    append_profile_report_prefix(count, total, own, prefer_self, &mut out);
    out
}

fn append_profile_report_prefix(
    count: i32,
    total: u64,
    own: u64,
    prefer_self: bool,
    out: &mut Vec<u8>,
) {
    if count <= 0 {
        out.extend_from_slice(b"                            ");
        return;
    }
    let _ = write!(out, "{count:5} ");
    let mut tbuf = [0u8; 50];
    if prefer_self && total == own {
        out.extend_from_slice(b"           ");
    } else {
        let len = format_profile_time(total, &mut tbuf);
        out.extend_from_slice(&tbuf[..len]);
        out.push(b' ');
    }
    if !prefer_self && total == own {
        out.extend_from_slice(b"           ");
    } else {
        let len = format_profile_time(own, &mut tbuf);
        out.extend_from_slice(&tbuf[..len]);
        out.push(b' ');
    }
}

/// Appends a formatted Vim function name (`<SNR>...()` or `name()`) to `out`.
pub(crate) fn append_func_display_name(raw: &[u8], out: &mut Vec<u8>) {
    if raw.first() == Some(&128) && raw.len() >= 3 {
        out.extend_from_slice(b"<SNR>");
        out.extend_from_slice(&raw[3..]);
    } else {
        out.extend_from_slice(raw);
    }
    out.extend_from_slice(b"()");
}

/// Appends a single function's full profile report block to `out`.
pub(crate) fn format_function_section(
    raw_name: &[u8],
    defined: Option<(&[u8], i32)>,
    time_count: i32,
    time_total: u64,
    time_self: u64,
    lines: &[(i32, u64, u64, &[u8])],
    out: &mut Vec<u8>,
) {
    out.extend_from_slice(b"FUNCTION  ");
    append_func_display_name(raw_name, out);
    out.push(b'\n');
    if let Some((script_name, line)) = defined {
        out.extend_from_slice(b"    Defined: ");
        out.extend_from_slice(script_name);
        let _ = writeln!(out, ":{line}");
    }
    if time_count == 1 {
        out.extend_from_slice(b"Called 1 time\n");
    } else {
        let _ = writeln!(out, "Called {time_count} times");
    }
    let mut tbuf = [0u8; 50];
    let total_len = format_profile_time(time_total, &mut tbuf);
    out.extend_from_slice(b"Total time: ");
    out.extend_from_slice(&tbuf[..total_len]);
    out.push(b'\n');
    let self_len = format_profile_time(time_self, &mut tbuf);
    out.extend_from_slice(b" Self time: ");
    out.extend_from_slice(&tbuf[..self_len]);
    out.extend_from_slice(b"\n\ncount  total (s)   self (s)\n");
    for &(cnt, tot, own, text) in lines {
        append_profile_report_prefix(cnt, tot, own, true, out);
        out.extend_from_slice(text);
        out.push(b'\n');
    }
    out.push(b'\n');
}

/// Appends the `FUNCTIONS SORTED ON {title} TIME` summary table (top 20 entries) to `out`.
pub(crate) fn format_sorted_table(
    title: &str,
    rows: &[(i32, u64, u64, &[u8])],
    prefer_self: bool,
    out: &mut Vec<u8>,
) {
    let _ = writeln!(out, "FUNCTIONS SORTED ON {title} TIME");
    out.extend_from_slice(b"count  total (s)   self (s)  function\n");
    for &(cnt, tot, own, raw_name) in rows.iter().take(20) {
        append_profile_report_prefix(cnt, tot, own, prefer_self, out);
        out.push(b' ');
        append_func_display_name(raw_name, out);
        out.push(b'\n');
    }
    out.push(b'\n');
}

/// Appends the `SCRIPT ...` profile report header to `out`.
pub(crate) fn format_script_header(
    name: &[u8],
    count: i32,
    total: u64,
    own: u64,
    out: &mut Vec<u8>,
) {
    out.extend_from_slice(b"SCRIPT  ");
    out.extend_from_slice(name);
    out.push(b'\n');
    if count == 1 {
        out.extend_from_slice(b"Sourced 1 time\n");
    } else {
        let _ = writeln!(out, "Sourced {count} times");
    }
    let mut tbuf = [0u8; 50];
    let total_len = format_profile_time(total, &mut tbuf);
    out.extend_from_slice(b"Total time: ");
    out.extend_from_slice(&tbuf[..total_len]);
    out.push(b'\n');
    let self_len = format_profile_time(own, &mut tbuf);
    out.extend_from_slice(b" Self time: ");
    out.extend_from_slice(&tbuf[..self_len]);
    out.extend_from_slice(b"\n\ncount  total (s)   self (s)\n");
}

/// Pure Safe Rust UTF-8-aware line-tail truncation for fixed `IOSIZE` script-line buffers.
pub(crate) fn truncate_utf8_io_line(buf: &mut [u8]) {
    if buf.len() < 2 {
        return;
    }
    let mut n = buf.len() - 2;
    if buf[n] != 0 && buf[n] != b'\n' {
        while n > 0 && (buf[n] & 0xc0) == 0x80 {
            n -= 1;
        }
        buf[n] = b'\n';
        buf[n + 1] = 0;
    }
}

#[inline]
fn write_c_stream(file: *mut c_void, bytes: &[u8]) {
    if !bytes.is_empty() {
        // SAFETY: `file` is a valid open `FILE*` and `bytes` is readable for `bytes.len()`.
        unsafe {
            let _ = fwrite(bytes.as_ptr().cast(), 1, bytes.len(), file);
        }
    }
}

struct FuncSummary {
    name: Vec<u8>,
    time_count: i32,
    time_total: u64,
    time_self: u64,
}

fn append_sorted_summaries(summaries: &mut [FuncSummary], out: &mut Vec<u8>) {
    if summaries.is_empty() {
        return;
    }
    summaries.sort_by(|a, b| reovim_profile_cmp(a.time_total, b.time_total).cmp(&0));
    let total_rows: Vec<(i32, u64, u64, &[u8])> = summaries
        .iter()
        .take(20)
        .map(|f| (f.time_count, f.time_total, f.time_self, f.name.as_slice()))
        .collect();
    format_sorted_table("TOTAL", &total_rows, false, out);

    summaries.sort_by(|a, b| reovim_profile_cmp(a.time_self, b.time_self).cmp(&0));
    let self_rows: Vec<(i32, u64, u64, &[u8])> = summaries
        .iter()
        .take(20)
        .map(|f| (f.time_count, f.time_total, f.time_self, f.name.as_slice()))
        .collect();
    format_sorted_table("SELF", &self_rows, true, out);
}

fn append_profile_report_functions(out: &mut Vec<u8>) {
    let mut summaries: Vec<FuncSummary> = Vec::new();
    // SAFETY: The function hash table and its `Function` entries are live on the main thread.
    unsafe {
        let table = func_tbl_get();
        if table.is_null() || (*table).used == 0 || (*table).array.is_null() {
            return;
        }
        summaries.reserve((*table).used);
        let removed = &raw const hash_removed;
        let slots = core::slice::from_raw_parts((*table).array, (*table).mask + 1);
        for slot in slots {
            if !slot.is_live(removed) {
                continue;
            }
            let fp = &*slot.key.sub(offset_of!(Function, name)).cast::<Function>();
            if fp.profile_initialized == 0 {
                continue;
            }
            let raw_name = CStr::from_ptr(slot.key.cast()).to_bytes();
            summaries.push(FuncSummary {
                name: raw_name.to_vec(),
                time_count: fp.time_count,
                time_total: fp.time_total,
                time_self: fp.time_self,
            });
            let mut owned_script = false;
            let script_ptr = if fp.script.id != 0 {
                get_scriptname(fp.script, &mut owned_script)
            } else {
                core::ptr::null_mut()
            };
            let defined = (!script_ptr.is_null())
                .then(|| (CStr::from_ptr(script_ptr.cast()).to_bytes(), fp.script.line));
            let n_lines = fp.lines.len.max(0) as usize;
            let mut line_rows = Vec::with_capacity(n_lines);
            if n_lines > 0
                && !fp.lines.data.is_null()
                && !fp.line_count.is_null()
                && !fp.line_total.is_null()
                && !fp.line_self.is_null()
            {
                let ptrs = core::slice::from_raw_parts(fp.lines.data.cast::<*mut u8>(), n_lines);
                let counts = core::slice::from_raw_parts(fp.line_count, n_lines);
                let totals = core::slice::from_raw_parts(fp.line_total, n_lines);
                let selves = core::slice::from_raw_parts(fp.line_self, n_lines);
                for i in 0..n_lines {
                    if !ptrs[i].is_null() {
                        let text = CStr::from_ptr(ptrs[i].cast()).to_bytes();
                        line_rows.push((counts[i], totals[i], selves[i], text));
                    }
                }
            }
            format_function_section(
                raw_name,
                defined,
                fp.time_count,
                fp.time_total,
                fp.time_self,
                &line_rows,
                out,
            );
            if owned_script {
                xfree(script_ptr.cast());
            }
        }
    }
    append_sorted_summaries(&mut summaries, out);
}

fn append_profile_report_scripts(out: &mut Vec<u8>) {
    // SAFETY: `script_items` and its `Script` entries are live on the editor thread.
    unsafe {
        let items = &*script_items.get();
        if items.len <= 0 || items.data.is_null() {
            return;
        }
        let scripts =
            core::slice::from_raw_parts(items.data.cast::<*mut Script>(), items.len as usize);
        let mut io_buf = vec![0u8; IOSIZE as usize];
        for &si_ptr in scripts {
            if si_ptr.is_null() {
                continue;
            }
            let si = &*si_ptr;
            if !si.profiling || si.name.is_null() {
                continue;
            }
            let name_bytes = CStr::from_ptr(si.name.cast()).to_bytes();
            format_script_header(name_bytes, si.count, si.total, si.own, out);
            let source = os_fopen(si.name, c"r".as_ptr().cast());
            if source.is_null() {
                out.extend_from_slice(b"Cannot open file!\n");
            } else {
                let lines = if si.lines.len <= 0 || si.lines.data.is_null() {
                    &[]
                } else {
                    core::slice::from_raw_parts(
                        si.lines.data.cast::<ScriptLine>(),
                        si.lines.len as usize,
                    )
                };
                let mut i = 0usize;
                loop {
                    if vim_fgets(io_buf.as_mut_ptr(), IOSIZE, source) {
                        break;
                    }
                    truncate_utf8_io_line(&mut io_buf);
                    let (cnt, tot, own) = lines
                        .get(i)
                        .map_or((0, 0, 0), |l| (l.count, l.total, l.own));
                    append_profile_report_prefix(cnt, tot, own, true, out);
                    let line_bytes =
                        CStr::from_bytes_until_nul(&io_buf).map_or(&io_buf[..], |c| c.to_bytes());
                    out.extend_from_slice(line_bytes);
                    i = i.wrapping_add(1);
                }
                fclose(source);
            }
            out.push(b'\n');
        }
    }
}

/// Dumps collected script and function profiling reports to the configured output file.
pub extern "C" fn reovim_profile_dump() {
    let fname = profile_fname();
    if fname.is_null() {
        return;
    }
    let mut out = Vec::with_capacity(4096);
    // SAFETY: `fname` is editor-thread owned and `os_fopen`/`fclose` pair cleanly.
    unsafe {
        let file = os_fopen(fname, c"w".as_ptr().cast());
        if file.is_null() {
            reovim_profile_not_open(fname);
        } else {
            append_profile_report_scripts(&mut out);
            append_profile_report_functions(&mut out);
            write_c_stream(file, &out);
            fclose(file);
        }
    }
}
/// # Safety
/// Command and pause timer follow Native Ex and profiling-state layouts.
pub unsafe extern "C" fn reovim_profile_command(command: *mut ExCommand, pause: *mut u64) {
    if command.is_null() || pause.is_null() {
        return;
    }
    // SAFETY: `command` is a valid `ExCommand` and `pause` is writable on the editor thread.
    unsafe {
        let arg = (*command).arg;
        let arg_bytes = CStr::from_ptr(arg.cast()).to_bytes();
        let parsed = ProfileCommand::parse(arg_bytes);
        if let ProfileCommand::Start(tail) = parsed {
            let tail_offset = tail.as_ptr().offset_from(arg_bytes.as_ptr()) as usize;
            xfree(profile_fname().cast());
            set_profile_fname(expand_env_save_opt(arg.add(tail_offset), true));
            reovim_base::editor_globals::set_do_profiling(1);
            set_profile_wait_time(0);
            reovim_profile_set_flag(1);
        } else if reovim_base::editor_globals::do_profiling() == 0 {
            reovim_profile_error(
                c"E750: First use \":profile start {fname}\""
                    .as_ptr()
                    .cast(),
            );
        } else {
            match parsed {
                ProfileCommand::Stop => {
                    reovim_profile_dump();
                    reovim_base::editor_globals::set_do_profiling(0);
                    reovim_profile_set_flag(0);
                    reovim_profile_reset();
                }
                ProfileCommand::Pause => {
                    if reovim_base::editor_globals::do_profiling() == 1 {
                        *pause = os_hrtime();
                    }
                    reovim_base::editor_globals::set_do_profiling(2);
                }
                ProfileCommand::Continue => {
                    if reovim_base::editor_globals::do_profiling() == 2 {
                        *pause = os_hrtime().wrapping_sub(*pause);
                        add_profile_wait_time(*pause);
                    }
                    reovim_base::editor_globals::set_do_profiling(1);
                }
                ProfileCommand::Dump => reovim_profile_dump(),
                ProfileCommand::Start(_) | ProfileCommand::BreakAdd => ex_breakadd(command),
            }
        }
    }
}

#[cfg(test)]
mod profile_report_safe_tests {
    use super::{
        FuncSummary, ProfileCommand, append_func_display_name, append_sorted_summaries,
        format_function_section, format_profile_report_prefix, format_script_header,
        format_sorted_table, truncate_utf8_io_line,
    };

    #[test]
    fn format_profile_report_prefix_handles_zero_equal_and_distinct_times() {
        assert_eq!(
            format_profile_report_prefix(0, 100, 100, true),
            b"                            "
        );
        let equal_self = format_profile_report_prefix(3, 1_000_000_000, 1_000_000_000, true);
        assert_eq!(equal_self, b"    3              1.000000 ");
        let equal_total = format_profile_report_prefix(3, 1_000_000_000, 1_000_000_000, false);
        assert_eq!(equal_total, b"    3   1.000000            ");
    }

    #[test]
    fn truncate_utf8_io_line_backs_up_to_char_boundary() {
        let mut buf = [b'a', b'b', 0xe2, 0x82, 0xac, 0];
        // Index 4 is continuation byte 0xac; backing up lands on 0xe2 at index 2.
        truncate_utf8_io_line(&mut buf);
        assert_eq!(&buf[..4], &[b'a', b'b', b'\n', 0]);
    }

    #[test]
    fn profile_command_parses_all_variants() {
        assert_eq!(
            ProfileCommand::parse(b"start /tmp/p.log"),
            ProfileCommand::Start(b"/tmp/p.log")
        );
        assert_eq!(
            ProfileCommand::parse(b"start\t  out.txt"),
            ProfileCommand::Start(b"out.txt")
        );
        assert_eq!(ProfileCommand::parse(b"start"), ProfileCommand::BreakAdd);
        assert_eq!(ProfileCommand::parse(b"stop"), ProfileCommand::Stop);
        assert_eq!(ProfileCommand::parse(b"pause"), ProfileCommand::Pause);
        assert_eq!(ProfileCommand::parse(b"continue"), ProfileCommand::Continue);
        assert_eq!(ProfileCommand::parse(b"dump"), ProfileCommand::Dump);
        assert_eq!(ProfileCommand::parse(b"func *"), ProfileCommand::BreakAdd);
    }

    #[test]
    fn format_function_and_sorted_and_script_reports_match_neovim_layout() {
        let mut name = Vec::new();
        append_func_display_name(b"MyFunc", &mut name);
        assert_eq!(name, b"MyFunc()");

        name.clear();
        append_func_display_name(&[128, 253, 82, b'7', b'_', b'f'], &mut name);
        assert_eq!(name, b"<SNR>7_f()");

        let mut func_out = Vec::new();
        format_function_section(
            b"Foo",
            Some((b"init.vim", 12)),
            1,
            2_000_000_000,
            500_000_000,
            &[(1, 2_000_000_000, 500_000_000, b"let x = 1")],
            &mut func_out,
        );
        let text = String::from_utf8(func_out).unwrap();
        assert!(text.contains("FUNCTION  Foo()\n    Defined: init.vim:12\nCalled 1 time\n"));
        assert!(text.contains("Total time:   2.000000\n Self time:   0.500000\n"));
        assert!(text.contains("    1   2.000000   0.500000 let x = 1\n\n"));

        let mut table_out = Vec::new();
        format_sorted_table(
            "TOTAL",
            &[(2, 1_000_000_000, 1_000_000_000, b"Bar")],
            false,
            &mut table_out,
        );
        let table = String::from_utf8(table_out).unwrap();
        assert!(table.contains("FUNCTIONS SORTED ON TOTAL TIME\n"));
        assert!(table.contains("    2   1.000000             Bar()\n\n"));

        let mut script_out = Vec::new();
        format_script_header(
            b"/tmp/s.vim",
            2,
            1_000_000_000,
            250_000_000,
            &mut script_out,
        );
        let script = String::from_utf8(script_out).unwrap();
        assert!(script.contains("SCRIPT  /tmp/s.vim\nSourced 2 times\n"));
        assert!(script.contains("Total time:   1.000000\n Self time:   0.250000\n"));
    }

    #[test]
    fn append_sorted_summaries_orders_total_and_self_descending() {
        let mut summaries = vec![
            FuncSummary {
                name: b"LowTotalHighSelf".to_vec(),
                time_count: 1,
                time_total: 1_000_000_000,
                time_self: 900_000_000,
            },
            FuncSummary {
                name: b"HighTotalLowSelf".to_vec(),
                time_count: 2,
                time_total: 3_000_000_000,
                time_self: 100_000_000,
            },
        ];
        let mut out = Vec::new();
        append_sorted_summaries(&mut summaries, &mut out);
        let text = String::from_utf8(out).unwrap();
        let total_pos = text.find("FUNCTIONS SORTED ON TOTAL TIME").unwrap();
        let self_pos = text.find("FUNCTIONS SORTED ON SELF TIME").unwrap();
        let total_section = &text[total_pos..self_pos];
        let self_section = &text[self_pos..];
        assert!(
            total_section.find("HighTotalLowSelf()").unwrap()
                < total_section.find("LowTotalHighSelf()").unwrap()
        );
        assert!(
            self_section.find("LowTotalHighSelf()").unwrap()
                < self_section.find("HighTotalLowSelf()").unwrap()
        );
    }
}
