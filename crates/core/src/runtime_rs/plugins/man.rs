//! Manpage viewer runtime plugin (`plugin/man.lua` + `lua/man.lua`).

use super::{AutocmdSpec, HostValue, PluginHost, UserCommandSpec};

pub(crate) const LOADED_VAR: &str = "loaded_man";
pub(crate) const AUGROUP: &str = "nvim.man";

/// Highlight attribute extracted from manpage overstrike or ANSI SGR sequences.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ManAttr {
    None,
    Bold,
    Underline,
    Italic,
}

impl ManAttr {
    pub(crate) fn hl_group(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Bold => Some("manBold"),
            Self::Underline => Some("manUnderline"),
            Self::Italic => Some("manItalic"),
        }
    }
}

/// Highlight span on a rendered manpage line (byte offsets in the rendered string).
/// `end == None` means the highlight runs to the end of the line (equivalent to `-1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ManHighlight {
    pub attr: ManAttr,
    pub row: usize,
    pub start: usize,
    pub end: Option<usize>,
}

/// Table-of-contents entry for `ftplugin/man.vim` (`gO`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TocEntry {
    pub lnum: usize,
    pub text: String,
}

fn apply_sgr_code(
    hls: &mut Vec<ManHighlight>,
    row: usize,
    code: u32,
    byte_pos: usize,
    attr: &mut ManAttr,
) {
    let continue_hl;
    match code {
        0 => {
            *attr = ManAttr::None;
            continue_hl = false;
        }
        1 => {
            *attr = ManAttr::Bold;
            continue_hl = true;
        }
        22 => {
            *attr = ManAttr::Bold;
            continue_hl = false;
        }
        3 => {
            *attr = ManAttr::Italic;
            continue_hl = true;
        }
        23 => {
            *attr = ManAttr::Italic;
            continue_hl = false;
        }
        4 => {
            *attr = ManAttr::Underline;
            continue_hl = true;
        }
        24 => {
            *attr = ManAttr::Underline;
            continue_hl = false;
        }
        _ => {
            *attr = ManAttr::None;
            return;
        }
    }

    if continue_hl {
        hls.push(ManHighlight {
            attr: *attr,
            row,
            start: byte_pos,
            end: None,
        });
    } else {
        for hl in hls {
            if hl.end.is_none() && (*attr == ManAttr::None || hl.attr == *attr) {
                hl.end = Some(byte_pos);
            }
        }
    }
}

/// Renders a raw manpage line by resolving overstrike (`a\ba` bold, `_\bx` italic/underline,
/// `+\bo` bullet), ANSI SGR (`0`, `1`, `3`, `4`, `22`, `23`, `24`), and stripping OSC 8
/// hyperlinks. Returns the cleaned text and byte-indexed highlight spans.
pub(crate) fn render_line(line: &str, row: usize) -> (String, Vec<ManHighlight>) {
    let mut chars: Vec<char> = Vec::new();
    let mut hls: Vec<ManHighlight> = Vec::new();
    let mut prev_char = String::new();
    let mut overstrike = false;
    let mut escape = false;
    let mut osc8 = false;
    let mut attr = ManAttr::None;
    let mut byte: usize = 0;

    for mut ch in line.chars() {
        if overstrike {
            let mut ch_len = ch.len_utf8();
            let last_end_matches = hls.last().is_some_and(|h| h.end == Some(byte));
            if prev_char.len() == ch_len && prev_char.starts_with(ch) {
                if ch == '_' && attr == ManAttr::Italic && last_end_matches {
                    attr = ManAttr::Italic;
                } else {
                    attr = ManAttr::Bold;
                }
            } else if prev_char == "_" {
                // nroff uses `_\bx` for italics/underline; upstream `man.lua` maps it to Italic.
                attr = ManAttr::Italic;
            } else if (prev_char == "+" || prev_char == "·") && ch == 'o' {
                attr = ManAttr::Bold;
                ch = '·';
                ch_len = ch.len_utf8();
            } else {
                attr = ManAttr::None;
            }

            if let Some(last) = hls.last_mut()
                && last.attr == attr
                && last.end == Some(byte)
            {
                last.end = Some(byte + ch_len);
            } else {
                hls.push(ManHighlight {
                    attr,
                    row,
                    start: byte,
                    end: Some(byte + ch_len),
                });
            }

            overstrike = false;
            prev_char.clear();
            byte += ch_len;
            chars.push(ch);
        } else if osc8 {
            if (prev_char == "\x1b" && ch == '\\') || ch == '\x07' {
                osc8 = false;
            }
            prev_char.clear();
            prev_char.push(ch);
        } else if escape {
            prev_char.push(ch);
            if prev_char.starts_with('[')
                && prev_char.ends_with('m')
                && prev_char[1..prev_char.len() - 1]
                    .bytes()
                    .all(|b| (0x20..=0x3f).contains(&b))
            {
                let params = &prev_char[1..prev_char.len() - 1];
                if !params.contains(':') {
                    if params.is_empty() {
                        apply_sgr_code(&mut hls, row, 0, byte, &mut attr);
                    } else {
                        for part in params.split(';') {
                            let code = if part.is_empty() {
                                0
                            } else {
                                part.parse::<u32>().unwrap_or(0)
                            };
                            apply_sgr_code(&mut hls, row, code, byte, &mut attr);
                        }
                    }
                }
                escape = false;
            } else if prev_char == "]8;" {
                osc8 = true;
                escape = false;
            } else {
                let valid_partial = (prev_char.starts_with('[') || prev_char.starts_with(']'))
                    && prev_char[1..].bytes().all(|b| (0x20..=0x3f).contains(&b));
                if !valid_partial {
                    escape = false;
                }
            }
        } else if ch == '\x1b' {
            escape = true;
            prev_char.clear();
        } else if ch == '\x08' {
            if let Some(prev) = chars.pop() {
                overstrike = true;
                prev_char.clear();
                prev_char.push(prev);
                byte -= prev.len_utf8();
            }
        } else {
            byte += ch.len_utf8();
            chars.push(ch);
        }
    }

    hls.retain(|hl| hl.attr != ManAttr::None);
    (chars.into_iter().collect(), hls)
}

/// Extracts `(name, Option<sect>)` from a manpage reference such as `"printf(3)"`
/// or `"strlen"`. Rejects empty strings and references starting with `'-'`.
pub(crate) fn parse_ref(ref_str: &str) -> Result<(String, Option<String>), String> {
    if ref_str.is_empty() || ref_str.starts_with('-') {
        return Err(format!("invalid manpage reference \"{ref_str}\""));
    }

    if let Some(open) = ref_str.find('(') {
        let name = &ref_str[..open];
        if !name.is_empty()
            && !name.contains(')')
            && let Some(close_rel) = ref_str[open + 1..].find(')')
        {
            let sect = &ref_str[open + 1..open + 1 + close_rel];
            if !sect.is_empty() && !sect.contains('(') {
                return Ok((name.to_string(), Some(sect.to_ascii_lowercase())));
            }
        }
    }

    let name: String = ref_str
        .chars()
        .skip_while(|c| *c == '(' || *c == ')')
        .take_while(|c| *c != '(' && *c != ')')
        .collect();
    if name.is_empty() {
        return Err(format!("invalid manpage reference \"{ref_str}\""));
    }
    Ok((name, None))
}

/// Extracts `(name, sect)` from a manpage file path such as
/// `/usr/share/man/man3/printf.3.gz` -> `("printf", "3")`.
pub(crate) fn parse_path(path: &str) -> Option<(String, String)> {
    let mut tail = path.rsplit(['/', '\\']).next().unwrap_or(path);
    for suffix in [".gz", ".lz", ".xz", ".bz2", ".lzma", ".Z"] {
        if let Some(stripped) = tail.strip_suffix(suffix) {
            tail = stripped;
            break;
        }
    }
    let dot = tail.rfind('.')?;
    let name = &tail[..dot];
    let sect = &tail[dot + 1..];
    if name.is_empty() || sect.is_empty() {
        return None;
    }
    Some((name.to_string(), sect.to_string()))
}

fn path_has_extension(path: &str, sect: &str) -> bool {
    let mut current = path;
    for _ in 0..3 {
        let Some(dot) = current.rfind('.') else {
            return false;
        };
        let ext = &current[dot + 1..];
        if ext == sect {
            return true;
        }
        if ext.is_empty() {
            return false;
        }
        current = &current[..dot];
    }
    false
}

/// Selects the best matching manpage path from candidates returned by `man -w`,
/// matching upstream `man.lua:_match_manpage_path`.
pub(crate) fn match_manpage_path(paths: &[String], name: &str, sect: &str) -> Option<String> {
    if paths.is_empty() {
        return None;
    }
    if sect.is_empty() && paths.len() == 1 && paths[0] == name {
        return None;
    }

    let namematches: Vec<&String> = paths
        .iter()
        .filter(|p| {
            let tail = p.rsplit(['/', '\\']).next().unwrap_or(p.as_str());
            tail.contains(name)
        })
        .collect();

    let sectmatches: Vec<&String> = if !namematches.is_empty() && !sect.is_empty() {
        namematches
            .iter()
            .copied()
            .filter(|p| path_has_extension(p, sect))
            .collect()
    } else {
        Vec::new()
    };

    let chosen = sectmatches
        .first()
        .or_else(|| namematches.first())
        .copied()
        .unwrap_or(&paths[0]);
    Some(chosen.trim_end_matches('\n').to_string())
}

/// Extracts Table of Contents entries for a rendered manpage buffer (`gO` in `ftplugin/man.vim`).
/// Uses 1-indexed line numbers from line 2 through `lines.len() - 1`.
pub(crate) fn toc_entries(lines: &[&str]) -> Vec<TocEntry> {
    if lines.len() < 3 {
        return Vec::new();
    }
    let mut toc = Vec::new();
    for (idx, line) in lines.iter().enumerate().take(lines.len() - 1).skip(1) {
        if line.trim().is_empty() {
            continue;
        }
        let is_heading = is_toc_heading(line);
        if is_heading {
            toc.push(TocEntry {
                lnum: idx + 1,
                text: line.trim().to_string(),
            });
        }
    }
    toc
}

fn is_toc_heading(line: &str) -> bool {
    // Matches Lua patterns: `^%S`, `^   %S`, `^%s+[-+]%S`
    if let Some(first) = line.chars().next()
        && !first.is_whitespace()
    {
        return true;
    }
    if let Some(rest) = line.strip_prefix("   ")
        && rest.chars().next().is_some_and(|c| !c.is_whitespace())
    {
        return true;
    }
    let trimmed = line.trim_start();
    if trimmed.len() < line.len() {
        let mut chars = trimmed.chars();
        if let (Some(sign), Some(next)) = (chars.next(), chars.next())
            && (sign == '-' || sign == '+')
            && !next.is_whitespace()
        {
            return true;
        }
    }
    false
}

/// Registers `:Man` and the `nvim.man` augroup (`BufReadCmd`/`BufWinEnter` on
/// `man://*`) unless `g:loaded_man` is already set.
pub(crate) fn register<H: PluginHost>(host: &mut H) -> bool {
    if host.get_global_var(LOADED_VAR).is_some() {
        return false;
    }
    host.set_global_var(LOADED_VAR, HostValue::Bool(true));

    host.create_user_command(UserCommandSpec {
        name: "Man".to_string(),
        bang: true,
        bar: true,
        range: true,
        addr: Some("other".to_string()),
        nargs: "*".to_string(),
        complete_id: Some("man.man_complete".to_string()),
        callback_id: "man.command".to_string(),
    });

    host.create_augroup(AUGROUP, true);
    host.create_autocmd(AutocmdSpec {
        group: AUGROUP.to_string(),
        events: vec!["BufReadCmd".to_string()],
        patterns: vec!["man://*".to_string()],
        buffer: None,
        nested: true,
        once: false,
        desc: None,
        callback_id: "man.read_page".to_string(),
    });
    host.create_autocmd(AutocmdSpec {
        group: AUGROUP.to_string(),
        events: vec!["BufWinEnter".to_string()],
        patterns: vec!["man://*".to_string()],
        buffer: None,
        nested: false,
        once: false,
        desc: None,
        callback_id: "man.refresh_page".to_string(),
    });

    true
}

#[cfg(test)]
mod tests {
    use super::super::test_support::MockPluginHost;
    use super::*;

    #[test]
    fn register_respects_guard_and_creates_command_and_autocmds() {
        let mut host = MockPluginHost::default();
        assert!(register(&mut host));
        assert_eq!(host.get_global_var(LOADED_VAR), Some(HostValue::Bool(true)));
        assert_eq!(host.commands.len(), 1);
        assert_eq!(host.commands[0].name, "Man");
        assert!(host.commands[0].bang);
        assert!(host.commands[0].bar);
        assert!(host.commands[0].range);
        assert_eq!(host.commands[0].addr.as_deref(), Some("other"));
        assert_eq!(host.commands[0].nargs, "*");

        assert_eq!(host.augroups, vec![(AUGROUP.to_string(), true)]);
        assert_eq!(host.autocmds.len(), 2);
        assert_eq!(host.autocmds[0].events, vec!["BufReadCmd"]);
        assert!(host.autocmds[0].nested);
        assert_eq!(host.autocmds[1].events, vec!["BufWinEnter"]);

        assert!(!register(&mut host));
        assert_eq!(host.commands.len(), 1);
    }

    #[test]
    fn render_line_overstrike_bold_italic_and_bullet() {
        let (text, hls) = render_line("N\x08NA\x08AM\x08ME\x08E _\x08a_\x08b +\x08o", 0);
        assert_eq!(text, "NAME ab ·");
        assert_eq!(
            hls,
            vec![
                ManHighlight {
                    attr: ManAttr::Bold,
                    row: 0,
                    start: 0,
                    end: Some(4),
                },
                ManHighlight {
                    attr: ManAttr::Italic,
                    row: 0,
                    start: 5,
                    end: Some(7),
                },
                ManHighlight {
                    attr: ManAttr::Bold,
                    row: 0,
                    start: 8,
                    end: Some(8 + '·'.len_utf8()),
                },
            ]
        );
    }

    #[test]
    fn render_line_ansi_sgr_and_osc8_stripping() {
        let input = "\x1b[1mbold\x1b[22m \x1b[4munder\x1b[24m \x1b]8;;https://example.com\x1b\\link\x1b]8;;\x1b\\ \x1b[3mital\x1b[0m";
        let (text, hls) = render_line(input, 2);
        assert_eq!(text, "bold under link ital");
        assert_eq!(
            hls,
            vec![
                ManHighlight {
                    attr: ManAttr::Bold,
                    row: 2,
                    start: 0,
                    end: Some(4),
                },
                ManHighlight {
                    attr: ManAttr::Underline,
                    row: 2,
                    start: 5,
                    end: Some(10),
                },
                ManHighlight {
                    attr: ManAttr::Italic,
                    row: 2,
                    start: 16,
                    end: Some(20),
                },
            ]
        );
    }

    #[test]
    fn parse_ref_and_parse_path() {
        assert_eq!(
            parse_ref("printf(3X)"),
            Ok(("printf".to_string(), Some("3x".to_string())))
        );
        assert_eq!(parse_ref("strlen"), Ok(("strlen".to_string(), None)));
        assert!(parse_ref("").is_err());
        assert!(parse_ref("-bad").is_err());

        assert_eq!(
            parse_path("/usr/share/man/man3/printf.3.gz"),
            Some(("printf".to_string(), "3".to_string()))
        );
        assert_eq!(
            parse_path("/usr/share/man/man3/App::CLI.3pm.xz"),
            Some(("App::CLI".to_string(), "3pm".to_string()))
        );
    }

    #[test]
    fn match_manpage_path_prefers_name_and_section() {
        let paths = vec![
            "/usr/share/man/man3/string.3.gz".to_string(),
            "/usr/share/man/man3/strlen.3.gz".to_string(),
        ];
        assert_eq!(
            match_manpage_path(&paths, "strlen", "3"),
            Some("/usr/share/man/man3/strlen.3.gz".to_string())
        );

        // Single exact-path echo is rejected when sect is empty
        assert_eq!(
            match_manpage_path(&["/etc/hosts".to_string()], "/etc/hosts", ""),
            None
        );

        // Fallback to first entry when name isn't in basename (e.g., clock_gettime -> clock_getres.2)
        assert_eq!(
            match_manpage_path(
                &["/usr/share/man/man2/clock_getres.2.gz".to_string()],
                "clock_gettime",
                "2"
            ),
            Some("/usr/share/man/man2/clock_getres.2.gz".to_string())
        );
    }

    #[test]
    fn toc_entries_extracts_headings_subheadings_and_flags() {
        let lines = [
            "LS(1) User Commands LS(1)",
            "NAME",
            "       ls - list directory contents",
            "   Subheading",
            "       -a, --all",
            "              do not ignore entries starting with .",
            "GNU coreutils 9.0",
        ];
        let toc = toc_entries(&lines);
        assert_eq!(
            toc,
            vec![
                TocEntry {
                    lnum: 2,
                    text: "NAME".to_string(),
                },
                TocEntry {
                    lnum: 4,
                    text: "Subheading".to_string(),
                },
                TocEntry {
                    lnum: 5,
                    text: "-a, --all".to_string(),
                },
            ]
        );
    }
}
